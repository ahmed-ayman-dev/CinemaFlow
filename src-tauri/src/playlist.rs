use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_PLAYLIST_BYTES: u64 = 10 * 1024 * 1024; // 10 MB safety cap

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistFileEntry {
    pub file_path: String,
    pub title: String,
    pub duration_sec: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RejectedPlaylistEntry {
    pub raw_entry: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ParsedPlaylist {
    pub playlist_path: String,
    pub entries: Vec<PlaylistFileEntry>,
    pub rejected: Vec<RejectedPlaylistEntry>,
}

/// Reject remote URIs (`http://`, `https://`, `file://`, arbitrary `scheme://`)
/// and UNC network paths (`\\server\share`, `//server/share`, `\\?\UNC\...`).
pub fn check_entry_scheme_or_unc(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim().trim_matches('"');
    let lower = trimmed.to_ascii_lowercase();

    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some("Remote HTTP/HTTPS URLs are blocked by default in local playlists.");
    }
    if lower.starts_with("file://") {
        return Some("file:// URIs are blocked in local playlists.");
    }
    if lower.starts_with("rtsp://")
        || lower.starts_with("rtmp://")
        || lower.starts_with("ftp://")
        || lower.starts_with("mms://")
        || lower.starts_with("data:")
    {
        return Some("Unsupported network or data URI scheme blocked in local playlists.");
    }
    // Block any generic RFC-3986 scheme except Windows single-letter drive paths (`C:\` / `C:/`).
    if let Some(colon) = trimmed.find(':') {
        let is_windows_drive =
            colon == 1 && trimmed.as_bytes()[0].is_ascii_alphabetic();
        if !is_windows_drive && trimmed[colon..].starts_with("://") {
            return Some("External URI schemes are blocked in local playlists.");
        }
    }
    if trimmed.starts_with(r"\\?\UNC\") || lower.starts_with(r"\\?\unc\") {
        return Some("UNC network paths are blocked in local playlists.");
    }
    if (trimmed.starts_with(r"\\") && !trimmed.starts_with(r"\\?\")) || trimmed.starts_with("//") {
        return Some("UNC network paths are blocked in local playlists.");
    }
    None
}

/// Strictly parse a local `.m3u` / `.m3u8` playlist file.
///
/// Relative paths are resolved against the playlist's parent directory.
/// Every accepted entry is canonicalized and verified to reside within `allowed_roots`
/// (preventing `..` path traversal escapes). Remote URLs, `file://` URIs, and `\\UNC`
/// network paths are rejected by default.
pub fn parse_m3u_file(
    playlist_path: &Path,
    allowed_roots: Option<&[PathBuf]>,
) -> Result<ParsedPlaylist, String> {
    let ext = playlist_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if ext != "m3u" && ext != "m3u8" {
        return Err(format!(
            "Unsupported playlist extension '.{ext}'; expected .m3u or .m3u8."
        ));
    }

    let raw_str = playlist_path.to_string_lossy();
    if let Some(reason) = check_entry_scheme_or_unc(&raw_str) {
        return Err(reason.to_string());
    }

    let canonical_pl = std::fs::canonicalize(playlist_path)
        .map_err(|e| format!("Failed to resolve playlist '{}': {e}", playlist_path.display()))?;
    if !canonical_pl.is_file() {
        return Err("Playlist path is not a regular file.".to_string());
    }

    let meta = std::fs::metadata(&canonical_pl)
        .map_err(|e| format!("Failed to stat playlist: {e}"))?;
    if meta.len() > MAX_PLAYLIST_BYTES {
        return Err("Playlist exceeds the 10 MB safety limit.".to_string());
    }

    let content = std::fs::read_to_string(&canonical_pl)
        .map_err(|e| format!("Failed to read UTF-8 playlist: {e}"))?;
    let base_dir = canonical_pl
        .parent()
        .ok_or_else(|| "Playlist has no parent directory.".to_string())?;

    let default_roots = vec![base_dir.to_path_buf()];
    let roots: Vec<PathBuf> = allowed_roots
        .map(|slice| {
            slice
                .iter()
                .filter_map(|p| std::fs::canonicalize(p).ok())
                .collect()
        })
        .unwrap_or(default_roots);

    let (entries, rejected) = parse_m3u_content(&content, base_dir, &roots);
    Ok(ParsedPlaylist {
        playlist_path: strip_verbatim(&canonical_pl),
        entries,
        rejected,
    })
}

/// Core line-by-line parser exposed for deterministic unit testing.
pub fn parse_m3u_content(
    content: &str,
    base_dir: &Path,
    allowed_roots: &[PathBuf],
) -> (Vec<PlaylistFileEntry>, Vec<RejectedPlaylistEntry>) {
    let mut entries = Vec::new();
    let mut rejected = Vec::new();
    let mut pending_title: Option<String> = None;
    let mut pending_duration: Option<f64> = None;

    let canonical_roots: Vec<PathBuf> = allowed_roots
        .iter()
        .map(|r| std::fs::canonicalize(r).unwrap_or_else(|_| r.clone()))
        .collect();

    for raw_line in content.trim_start_matches('\u{FEFF}').lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('#') {
            if let Some(extinf) = line.strip_prefix("#EXTINF:") {
                if let Some((dur_part, title_part)) = extinf.split_once(',') {
                    let dur = dur_part.trim().parse::<f64>().ok().filter(|d| *d >= 0.0);
                    let title = title_part.trim();
                    pending_duration = dur;
                    pending_title = (!title.is_empty()).then(|| title.to_string());
                }
            }
            continue;
        }

        if let Some(reason) = check_entry_scheme_or_unc(line) {
            rejected.push(RejectedPlaylistEntry {
                raw_entry: line.to_string(),
                reason: reason.to_string(),
            });
            pending_title = None;
            pending_duration = None;
            continue;
        }

        let candidate_path = {
            let p = Path::new(line.trim_matches('"'));
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                base_dir.join(p)
            }
        };

        let canonical = match std::fs::canonicalize(&candidate_path) {
            Ok(c) => c,
            Err(_) => {
                rejected.push(RejectedPlaylistEntry {
                    raw_entry: line.to_string(),
                    reason: "Entry does not exist or cannot be resolved locally.".to_string(),
                });
                pending_title = None;
                pending_duration = None;
                continue;
            }
        };

        if !is_within_allowed_roots(&canonical, &canonical_roots) {
            rejected.push(RejectedPlaylistEntry {
                raw_entry: line.to_string(),
                reason: "Path traversal outside allowed playlist directories is blocked."
                    .to_string(),
            });
            pending_title = None;
            pending_duration = None;
            continue;
        }

        if !canonical.is_file() {
            rejected.push(RejectedPlaylistEntry {
                raw_entry: line.to_string(),
                reason: "Entry is not a regular file.".to_string(),
            });
            pending_title = None;
            pending_duration = None;
            continue;
        }

        let clean = strip_verbatim(&canonical);
        let fallback_title = Path::new(&clean)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| clean.clone());

        entries.push(PlaylistFileEntry {
            file_path: clean,
            title: pending_title.take().unwrap_or(fallback_title),
            duration_sec: pending_duration.take(),
        });
    }

    (entries, rejected)
}

fn is_within_allowed_roots(target: &Path, roots: &[PathBuf]) -> bool {
    if roots.is_empty() {
        return false;
    }
    #[cfg(windows)]
    {
        let t = strip_verbatim(target).to_ascii_lowercase();
        roots.iter().any(|root| {
            let r = strip_verbatim(root).to_ascii_lowercase();
            let r_trim = r.trim_end_matches('\\');
            t == r_trim || t.starts_with(&format!("{r_trim}\\"))
        })
    }
    #[cfg(not(windows))]
    {
        roots.iter().any(|root| target.starts_with(root))
    }
}

fn strip_verbatim(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw.into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn parses_valid_relative_entries_and_blocks_traversal_urls_and_unc() {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "cinemaflow_m3u_test_{}_{id}",
            std::process::id()
        ));
        let pl_dir = root.join("playlist");
        let sub_dir = pl_dir.join("clips");
        let outside_dir = root.join("secret");
        std::fs::create_dir_all(&sub_dir).expect("create sub_dir");
        std::fs::create_dir_all(&outside_dir).expect("create outside_dir");

        let ok_file = sub_dir.join("ep1.mp4");
        let secret_file = outside_dir.join("private.mp4");
        std::fs::write(&ok_file, b"ok").expect("write ok");
        std::fs::write(&secret_file, b"secret").expect("write secret");

        let pl_path = pl_dir.join("show.m3u8");
        let body = format!(
            "\u{FEFF}#EXTM3U\n\
             #EXTINF:120,Episode One\n\
             clips/ep1.mp4\n\
             http://evil.example/stream.m3u8\n\
             https://evil.example/video.mp4\n\
             file:///C:/Windows/System32/cmd.exe\n\
             \\\\server\\share\\video.mkv\n\
             //server/share/video.mkv\n\
             ../secret/private.mp4\n\
             {}\n",
            secret_file.display()
        );
        std::fs::write(&pl_path, body).expect("write playlist");

        let parsed = parse_m3u_file(&pl_path, None).expect("parse playlist");
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.entries[0].title, "Episode One");
        assert_eq!(parsed.entries[0].duration_sec, Some(120.0));
        assert!(parsed.entries[0].file_path.ends_with("ep1.mp4"));

        // 7 blocked entries: http, https, file://, \\UNC, //UNC, relative .., absolute outside root
        assert_eq!(parsed.rejected.len(), 7);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_non_m3u_extension() {
        let p = std::env::temp_dir().join("not_a_playlist.txt");
        assert!(parse_m3u_file(&p, None).is_err());
    }
}
