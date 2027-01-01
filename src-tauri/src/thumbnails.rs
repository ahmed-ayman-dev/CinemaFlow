use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

pub const EVENT_THUMBNAIL_READY: &str = "thumbnail://ready";
pub const THUMB_BUCKET_SECS: u64 = 5;
pub const THUMB_WIDTH: u32 = 160;
pub const THUMB_HEIGHT: u32 = 90;
pub const DEFAULT_MAX_CACHE_BYTES: u64 = 250 * 1024 * 1024; // 250 MB LRU cap

/// Snap a hovered timestamp down to a deterministic 5-second bucket boundary.
pub fn snap_to_bucket(timestamp_sec: f64) -> u64 {
    if !timestamp_sec.is_finite() || timestamp_sec <= 0.0 {
        return 0;
    }
    ((timestamp_sec / THUMB_BUCKET_SECS as f64).floor() as u64) * THUMB_BUCKET_SECS
}

/// Default thumbnail cache directory: `%LOCALAPPDATA%\CinemaFlow\thumb_cache`.
pub fn default_cache_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|base| PathBuf::from(base).join("CinemaFlow").join("thumb_cache"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailReadyPayload {
    pub path_hash: String,
    pub bucket_sec: u64,
    pub timestamp_sec: f64,
    pub cache_path: String,
    pub data_url: Option<String>,
    pub generation: u64,
    pub cached: bool,
}

#[derive(Debug, Clone)]
struct LruEntry {
    size_bytes: u64,
    last_access_seq: u64,
}

/// On-disk LRU cache manager strictly capped at `max_bytes` (default 250 MB).
#[derive(Debug)]
pub struct LruDiskCache {
    dir: PathBuf,
    max_bytes: u64,
    entries: HashMap<PathBuf, LruEntry>,
    total_bytes: u64,
    next_seq: u64,
}

impl LruDiskCache {
    pub fn open(dir: PathBuf, max_bytes: u64) -> std::io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        let mut cache = Self {
            dir,
            max_bytes,
            entries: HashMap::new(),
            total_bytes: 0,
            next_seq: 1,
        };
        cache.scan_existing();
        cache.evict_over_cap();
        Ok(cache)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    pub fn total_bytes(&self) -> u64 {
        self.total_bytes
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn path_for(&self, path_hash: &str, bucket_sec: u64) -> PathBuf {
        self.dir.join(format!("{path_hash}_{bucket_sec}.jpg"))
    }

    /// Touch an existing cached file and bump its LRU recency rank.
    pub fn touch_if_exists(&mut self, path: &Path) -> bool {
        if !path.is_file() {
            if let Some(removed) = self.entries.remove(path) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.size_bytes);
            }
            return false;
        }
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let seq = self.bump_seq();
        match self.entries.get_mut(path) {
            Some(entry) => {
                self.total_bytes = self.total_bytes.saturating_sub(entry.size_bytes);
                entry.size_bytes = size;
                entry.last_access_seq = seq;
                self.total_bytes += size;
            }
            None => {
                self.entries.insert(
                    path.to_path_buf(),
                    LruEntry {
                        size_bytes: size,
                        last_access_seq: seq,
                    },
                );
                self.total_bytes += size;
            }
        }
        true
    }

    /// Record a newly written file and evict least-recently-used files until under `max_bytes`.
    pub fn record_written(&mut self, path: PathBuf, size_bytes: u64) -> Vec<PathBuf> {
        let seq = self.bump_seq();
        if let Some(prev) = self.entries.insert(
            path,
            LruEntry {
                size_bytes,
                last_access_seq: seq,
            },
        ) {
            self.total_bytes = self.total_bytes.saturating_sub(prev.size_bytes);
        }
        self.total_bytes += size_bytes;
        self.evict_over_cap()
    }

    /// Evict oldest entries by `last_access_seq` until `total_bytes <= max_bytes`.
    pub fn evict_over_cap(&mut self) -> Vec<PathBuf> {
        let mut evicted = Vec::new();
        while self.total_bytes > self.max_bytes {
            let Some(oldest_path) = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.last_access_seq)
                .map(|(p, _)| p.clone())
            else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest_path) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.size_bytes);
                let _ = std::fs::remove_file(&oldest_path);
                evicted.push(oldest_path);
            }
        }
        evicted
    }

    fn scan_existing(&mut self) {
        let Ok(read_dir) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut found: Vec<(u128, PathBuf, u64)> = Vec::new();
        for item in read_dir.flatten() {
            let path = item.path();
            if path.extension().and_then(|s| s.to_str()) != Some("jpg") {
                continue;
            }
            let Ok(meta) = item.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let mtime_ns = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            found.push((mtime_ns, path, meta.len()));
        }
        found.sort_by_key(|(mtime, _, _)| *mtime);
        for (_, path, size) in found {
            let seq = self.bump_seq();
            self.total_bytes += size;
            self.entries.insert(
                path,
                LruEntry {
                    size_bytes: size,
                    last_access_seq: seq,
                },
            );
        }
    }

    fn bump_seq(&mut self) -> u64 {
        let s = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        s
    }
}

#[derive(Debug, Clone)]
struct ThumbnailRequest {
    generation: u64,
    file_path: String,
    path_hash: String,
    bucket_sec: u64,
    requested_sec: f64,
}

struct SharedQueue {
    pending: Mutex<Option<ThumbnailRequest>>,
    cv: Condvar,
    latest_generation: AtomicU64,
    stop: AtomicBool,
}

/// Single-worker throttled thumbnail extractor (GUARD-12: `BELOW_NORMAL_PRIORITY_CLASS`).
/// Rapid scrubbing overwrites the pending request and kills stale in-flight extractions.
pub struct ThumbnailService {
    queue: Arc<SharedQueue>,
    cache: Arc<Mutex<LruDiskCache>>,
    worker: Option<JoinHandle<()>>,
}

impl ThumbnailService {
    pub fn start(app_handle: AppHandle) -> Result<Self, String> {
        let cache_dir = default_cache_dir()
            .ok_or_else(|| "LOCALAPPDATA is unavailable for thumb_cache".to_string())?;
        let cache = LruDiskCache::open(cache_dir, DEFAULT_MAX_CACHE_BYTES)
            .map_err(|e| format!("Failed to initialize thumbnail cache: {e}"))?;

        let cache = Arc::new(Mutex::new(cache));
        let queue = Arc::new(SharedQueue {
            pending: Mutex::new(None),
            cv: Condvar::new(),
            latest_generation: AtomicU64::new(0),
            stop: AtomicBool::new(false),
        });

        let w_queue = Arc::clone(&queue);
        let w_cache = Arc::clone(&cache);
        let worker = thread::Builder::new()
            .name("cinemaflow-thumb-worker".to_string())
            .spawn(move || run_worker(w_queue, w_cache, app_handle))
            .map_err(|e| format!("Failed to spawn thumbnail worker: {e}"))?;

        Ok(Self {
            queue,
            cache,
            worker: Some(worker),
        })
    }

    /// Schedule a thumbnail extraction snapped to 5s buckets. Returns the request generation
    /// and any immediate cache-hit payload.
    pub fn request(
        &self,
        file_path: String,
        path_hash: String,
        timestamp_sec: f64,
    ) -> (u64, Option<ThumbnailReadyPayload>) {
        let bucket_sec = snap_to_bucket(timestamp_sec);
        let generation = self.queue.latest_generation.fetch_add(1, Ordering::SeqCst) + 1;

        // Fast path: return cached frame immediately without spawning ffmpeg.
        if let Ok(mut cache) = self.cache.lock() {
            let target = cache.path_for(&path_hash, bucket_sec);
            if cache.touch_if_exists(&target) {
                return (
                    generation,
                    Some(ThumbnailReadyPayload {
                        path_hash,
                        bucket_sec,
                        timestamp_sec: timestamp_sec.max(0.0),
                        cache_path: target.display().to_string(),
                        data_url: read_jpeg_data_url(&target),
                        generation,
                        cached: true,
                    }),
                );
            }
        }

        if let Ok(mut slot) = self.queue.pending.lock() {
            *slot = Some(ThumbnailRequest {
                generation,
                file_path,
                path_hash,
                bucket_sec,
                requested_sec: timestamp_sec.max(0.0),
            });
            self.queue.cv.notify_one();
        }
        (generation, None)
    }

    /// Cancel any pending or in-flight thumbnail extraction.
    pub fn cancel_pending(&self) {
        self.queue.latest_generation.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut slot) = self.queue.pending.lock() {
            *slot = None;
        }
    }

    pub fn shutdown(&mut self) {
        self.queue.stop.store(true, Ordering::SeqCst);
        self.queue.latest_generation.fetch_add(1, Ordering::SeqCst);
        self.queue.cv.notify_all();
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ThumbnailService {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run_worker(queue: Arc<SharedQueue>, cache: Arc<Mutex<LruDiskCache>>, app_handle: AppHandle) {
    lower_current_thread_priority();

    let Some(ffmpeg_bin) = locate_ffmpeg() else {
        return;
    };

    loop {
        let req = {
            let Ok(mut pending) = queue.pending.lock() else {
                break;
            };
            while pending.is_none() && !queue.stop.load(Ordering::SeqCst) {
                pending = match queue.cv.wait(pending) {
                    Ok(guard) => guard,
                    Err(_) => return,
                };
            }
            if queue.stop.load(Ordering::SeqCst) {
                break;
            }
            pending.take()
        };

        let Some(req) = req else {
            continue;
        };

        // Drop stale request immediately if user scrubbed past it.
        if req.generation != queue.latest_generation.load(Ordering::SeqCst) {
            continue;
        }

        let (final_path, tmp_path) = {
            let Ok(mut guard) = cache.lock() else {
                continue;
            };
            let target = guard.path_for(&req.path_hash, req.bucket_sec);
            if guard.touch_if_exists(&target) {
                let _ = app_handle.emit(
                    EVENT_THUMBNAIL_READY,
                    &ThumbnailReadyPayload {
                        path_hash: req.path_hash,
                        bucket_sec: req.bucket_sec,
                        timestamp_sec: req.requested_sec,
                        cache_path: target.display().to_string(),
                        data_url: read_jpeg_data_url(&target),
                        generation: req.generation,
                        cached: true,
                    },
                );
                continue;
            }
            let tmp = target.with_extension(format!("tmp.{}.jpg", req.generation));
            (target, tmp)
        };

        if extract_frame_cancellable(&ffmpeg_bin, &req, &tmp_path, &queue) {
            if let Ok(meta) = std::fs::metadata(&tmp_path) {
                if meta.len() > 0 && std::fs::rename(&tmp_path, &final_path).is_ok() {
                    if let Ok(mut guard) = cache.lock() {
                        let _ = guard.record_written(final_path.clone(), meta.len());
                    }
                    let _ = app_handle.emit(
                        EVENT_THUMBNAIL_READY,
                        &ThumbnailReadyPayload {
                            path_hash: req.path_hash,
                            bucket_sec: req.bucket_sec,
                            timestamp_sec: req.requested_sec,
                            cache_path: final_path.display().to_string(),
                            data_url: read_jpeg_data_url(&final_path),
                            generation: req.generation,
                            cached: false,
                        },
                    );
                } else {
                    let _ = std::fs::remove_file(&tmp_path);
                }
            } else {
                let _ = std::fs::remove_file(&tmp_path);
            }
        } else {
            let _ = std::fs::remove_file(&tmp_path);
        }
    }
}

fn extract_frame_cancellable(
    ffmpeg_bin: &Path,
    req: &ThumbnailRequest,
    out_path: &Path,
    queue: &SharedQueue,
) -> bool {
    let mut cmd = Command::new(ffmpeg_bin);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-ss",
        &req.bucket_sec.to_string(),
        "-i",
        &req.file_path,
        "-frames:v",
        "1",
        "-vf",
        &format!("scale={THUMB_WIDTH}:{THUMB_HEIGHT}:force_original_aspect_ratio=decrease,pad={THUMB_WIDTH}:{THUMB_HEIGHT}:(ow-iw)/2:(oh-ih)/2"),
        "-q:v",
        "6",
        "-y",
    ])
    .arg(out_path)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};
        cmd.creation_flags(BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW);
    }

    let Ok(mut child) = cmd.spawn() else {
        return false;
    };

    loop {
        if queue.stop.load(Ordering::SeqCst)
            || queue.latest_generation.load(Ordering::SeqCst) != req.generation
        {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => thread::sleep(Duration::from_millis(15)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

/// Locate `ffmpeg` strictly from `<exe_dir>/resources/ffmpeg.exe` or system `PATH`.
/// Returns `None` gracefully if unavailable so hover thumbnails degrade without panicking.
fn locate_ffmpeg() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bundled = dir.join("resources").join(if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            });
            if bundled.is_file() {
                return Some(bundled);
            }
        }
    }

    let path_var = std::env::var_os("PATH")?;
    let exe_name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn read_jpeg_data_url(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() > 256 * 1024 {
        return None;
    }
    Some(format!("data:image/jpeg;base64,{}", encode_base64(&bytes)))
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i] as u32;
        let b1 = if i + 1 < input.len() {
            input[i + 1] as u32
        } else {
            0
        };
        let b2 = if i + 2 < input.len() {
            input[i + 2] as u32
        } else {
            0
        };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if i + 1 < input.len() {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < input.len() {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

#[cfg(windows)]
fn lower_current_thread_priority() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    // SAFETY: Process-local Win32 call lowering only this background thumbnail worker thread.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

#[cfg(not(windows))]
fn lower_current_thread_priority() {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_cache_dir(name: &str) -> PathBuf {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "cinemaflow_thumb_test_{}_{id}_{name}",
            std::process::id()
        ))
    }

    #[test]
    fn default_cap_is_250_mib() {
        assert_eq!(DEFAULT_MAX_CACHE_BYTES, 250 * 1024 * 1024);
    }

    #[test]
    fn snaps_timestamps_to_5s_buckets() {
        assert_eq!(snap_to_bucket(-3.0), 0);
        assert_eq!(snap_to_bucket(0.0), 0);
        assert_eq!(snap_to_bucket(4.99), 0);
        assert_eq!(snap_to_bucket(5.0), 5);
        assert_eq!(snap_to_bucket(17.8), 15);
    }

    #[test]
    fn lru_cache_evicts_least_recently_used_entries_under_cap() {
        let dir = temp_cache_dir("lru_evict");
        let _ = std::fs::remove_dir_all(&dir);

        // Cap at 1000 bytes; write 3 files of 400 bytes each -> oldest evicted.
        let mut cache = LruDiskCache::open(dir.clone(), 1000).expect("open cache");

        let p1 = cache.path_for("vid", 0);
        let p2 = cache.path_for("vid", 5);
        let p3 = cache.path_for("vid", 10);

        std::fs::write(&p1, vec![1u8; 400]).expect("write p1");
        assert!(cache.record_written(p1.clone(), 400).is_empty());

        std::fs::write(&p2, vec![2u8; 400]).expect("write p2");
        assert!(cache.record_written(p2.clone(), 400).is_empty());

        // Touch p1 so p2 becomes least recently used!
        assert!(cache.touch_if_exists(&p1));

        std::fs::write(&p3, vec![3u8; 400]).expect("write p3");
        let evicted = cache.record_written(p3.clone(), 400);

        assert_eq!(evicted, vec![p2.clone()]);
        assert!(p1.exists());
        assert!(!p2.exists());
        assert!(p3.exists());
        assert_eq!(cache.total_bytes(), 800);
        assert!(cache.total_bytes() <= cache.max_bytes());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn encodes_base64_for_thumbnail_data_urls() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
    }
}
