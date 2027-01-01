use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChapterInfo {
    pub index: usize,
    pub title: String,
    pub time_sec: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TrackInfo {
    pub id: i64,
    pub track_type: String,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub codec: Option<String>,
    pub selected: bool,
    pub external: bool,
    pub external_filename: Option<String>,
    pub demux_channel_count: Option<i64>,
    pub demux_w: Option<i64>,
    pub demux_h: Option<i64>,
}

/// Parse mpv's JSON `chapter-list` property string into typed [`ChapterInfo`] entries.
pub fn parse_chapter_list_json(raw_json: &str) -> Vec<ChapterInfo> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw_json) else {
        return Vec::new();
    };

    items
        .into_iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let time_sec = item.get("time")?.as_f64()?;
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Chapter {}", index + 1));
            Some(ChapterInfo {
                index,
                title,
                time_sec: time_sec.max(0.0),
            })
        })
        .collect()
}

/// Parse mpv's JSON `track-list` property string into typed [`TrackInfo`] entries.
pub fn parse_track_list_json(raw_json: &str) -> Vec<TrackInfo> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw_json) else {
        return Vec::new();
    };

    items
        .into_iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_i64()?;
            let track_type = item.get("type")?.as_str()?.to_string();
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let lang = item
                .get("lang")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let codec = item
                .get("codec")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let selected = item
                .get("selected")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let external = item
                .get("external")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let external_filename = item
                .get("external-filename")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let demux_channel_count = item.get("demux-channel-count").and_then(|v| v.as_i64());
            let demux_w = item.get("demux-w").and_then(|v| v.as_i64());
            let demux_h = item.get("demux-h").and_then(|v| v.as_i64());

            Some(TrackInfo {
                id,
                track_type,
                title,
                lang,
                codec,
                selected,
                external,
                external_filename,
                demux_channel_count,
                demux_w,
                demux_h,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chapter_list_and_provides_fallback_titles() {
        let json = r#"[
            {"title": "Opening", "time": 0.0},
            {"time": 125.5}
        ]"#;
        let chapters = parse_chapter_list_json(json);
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].title, "Opening");
        assert_eq!(chapters[1].title, "Chapter 2");
        assert_eq!(chapters[1].time_sec, 125.5);
    }

    #[test]
    fn parses_video_audio_and_external_subtitle_tracks() {
        let json = r#"[
            {"id": 1, "type": "video", "codec": "hevc", "selected": true, "demux-w": 3840, "demux-h": 2160},
            {"id": 1, "type": "audio", "lang": "eng", "codec": "eac3", "selected": true, "demux-channel-count": 6},
            {"id": 1, "type": "sub", "lang": "ara", "codec": "subrip", "external": true, "external-filename": "movie.ar.srt", "selected": false}
        ]"#;
        let tracks = parse_track_list_json(json);
        assert_eq!(tracks.len(), 3);
        assert_eq!(tracks[0].demux_w, Some(3840));
        assert_eq!(tracks[1].demux_channel_count, Some(6));
        assert!(tracks[2].external);
        assert_eq!(tracks[2].external_filename.as_deref(), Some("movie.ar.srt"));
    }
}
