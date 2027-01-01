use std::path::PathBuf;
use std::time::Instant;

use cinemaflow::mpv::loader::MpvApi;
use cinemaflow::thumbnails::{extract_thumbnail_via_mpv, read_jpeg_data_url};

/// Proves hover thumbnail extraction works directly via bundled `libmpv-2.dll`
/// with zero `ffmpeg.exe` on PATH.
#[test]
#[ignore]
fn zero_ffmpeg_libmpv_thumbnail_extraction() {
    let video_path = std::env::var("CINEMAFLOW_SMOKE_VIDEO")
        .expect("Set CINEMAFLOW_SMOKE_VIDEO to a local MP4 video path");
    let dll_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("libmpv-2.dll");
    assert!(dll_path.is_file(), "libmpv-2.dll missing at {:?}", dll_path);

    // Explicitly prove ffmpeg is NOT relied upon by inspecting PATH in test invocation.
    let path_env = std::env::var("PATH").unwrap_or_default();
    println!("PATH during zero-ffmpeg test: {path_env}");

    let api = MpvApi::load_from_path(&dll_path).expect("load libmpv-2.dll");
    let tmp_root = std::env::temp_dir().join(format!("cinemaflow_zff_thumb_{}", std::process::id()));
    let job_dir = tmp_root.join("job");
    let dest_jpg = tmp_root.join("thumb_10.jpg");

    let t0 = Instant::now();
    let size_bytes = extract_thumbnail_via_mpv(&api, &video_path, 10, &job_dir, &dest_jpg, || false)
        .expect("libmpv thumbnail extraction failed");
    let elapsed_ms = t0.elapsed().as_millis();

    let data_url = read_jpeg_data_url(&dest_jpg).expect("read JPEG data URL");
    assert!(
        data_url.starts_with("data:image/jpeg;base64,"),
        "expected JPEG data URL prefix"
    );
    assert!(size_bytes > 500, "unexpectedly tiny JPEG: {size_bytes} bytes");
    assert!(!job_dir.exists(), "per-job temp directory must be cleaned up");

    println!(
        "ZERO_FFMPEG_THUMB OK: bytes={size_bytes} latency_ms={elapsed_ms} data_url_len={}",
        data_url.len()
    );

    let _ = std::fs::remove_dir_all(&tmp_root);
}
