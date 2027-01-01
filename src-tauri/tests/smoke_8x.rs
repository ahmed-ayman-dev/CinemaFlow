use std::path::PathBuf;
use std::time::{Duration, Instant};

use cinemaflow::mpv::audio::{apply_audio_filter_chain, AudioFilterConfig, SCALETEMPO_FILTER};
use cinemaflow::mpv::engine::{
    apply_startup_options, check_ffmpeg_security, switch_file_zero_flash,
};
use cinemaflow::mpv::loader::{MpvApi, MpvContext, MpvEvent};
use cinemaflow::mpv::tracks::{parse_chapter_list_json, parse_track_list_json};

/// Live end-to-end 30-second 1080p60 8x smoke test against real `resources/libmpv-2.dll`.
/// Run with:
/// `CINEMAFLOW_SMOKE_VIDEO=<path> cargo test --test smoke_8x -- --ignored --nocapture`
#[test]
#[ignore]
fn real_libmpv_30s_8x_coherence_smoke_test() {
    let video_path = std::env::var("CINEMAFLOW_SMOKE_VIDEO")
        .expect("Set CINEMAFLOW_SMOKE_VIDEO to the generated 30s 1080p60 MP4 path");
    let dll_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("libmpv-2.dll");
    assert!(dll_path.is_file(), "libmpv-2.dll missing at {:?}", dll_path);

    let api = MpvApi::load_from_path(&dll_path).expect("load real libmpv-2.dll");
    let api_ver = api.client_api_version();
    println!("Loaded libmpv client API version: {:?}", api_ver);

    let ctx = MpvContext::create(api).expect("mpv_create");
    apply_startup_options(&ctx, "0", 100.0, false).expect("apply mandatory startup options");
    // Headless smoke mode: use vo=null? Keep real GPU/d3d11 config intact OR allow overriding
    // via CINEMAFLOW_SMOKE_HEADLESS=1 if no HWND is provided.
    if std::env::var("CINEMAFLOW_SMOKE_HEADLESS").as_deref() == Ok("1") {
        ctx.set_option_string("vo", "null").expect("set vo=null");
        ctx.set_option_string("ao", "null").expect("set ao=null");
    }
    ctx.initialize().expect("mpv_initialize");

    let ffmpeg_raw = ctx.get_property_string("ffmpeg-version").ok().flatten();
    let ff_sec = check_ffmpeg_security(ffmpeg_raw.as_deref());
    println!("FFmpeg runtime version: {:?}", ff_sec);

    let framedrop = ctx
        .get_property_string("framedrop")
        .ok()
        .flatten()
        .unwrap_or_default();
    assert_eq!(framedrop, "vo", "framedrop MUST be vo, never decoder");

    let initial_af = ctx
        .get_property_string("af")
        .ok()
        .flatten()
        .unwrap_or_default();
    assert!(
        initial_af.contains(SCALETEMPO_FILTER),
        "initial af must contain {SCALETEMPO_FILTER}, got '{initial_af}'"
    );

    let vol_max: f64 = ctx
        .get_property_string("volume-max")
        .ok()
        .flatten()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    assert!((vol_max - 200.0).abs() < 0.01, "expected volume-max=200, got {vol_max}");

    // Load 30s 1080p60 clip via zero-flash switch
    switch_file_zero_flash(&ctx, &video_path, None, Some(1.0)).expect("load smoke clip");

    // Wait briefly for FILE_LOADED
    let load_deadline = Instant::now() + Duration::from_secs(10);
    let mut loaded = false;
    while Instant::now() < load_deadline {
        match ctx.wait_event(0.1) {
            MpvEvent::FileLoaded => {
                loaded = true;
                break;
            }
            MpvEvent::EndFile { error } if error < 0 => {
                panic!("mpv EndFile error during load: {error}");
            }
            _ => {}
        }
    }
    assert!(loaded, "Timed out waiting for FILE_LOADED");

    // Verify chapters & bilingual tracks parsed cleanly
    let ch_json = ctx.get_property_string("chapter-list").ok().flatten().unwrap_or_default();
    let chapters = parse_chapter_list_json(&ch_json);
    let tr_json = ctx.get_property_string("track-list").ok().flatten().unwrap_or_default();
    let tracks = parse_track_list_json(&tr_json);
    println!("Discovered {} chapters, {} tracks", chapters.len(), tracks.len());
    assert!(chapters.len() >= 3, "Expected 3 chapters in smoke clip");
    let sub_count = tracks.iter().filter(|t| t.track_type == "sub").count();
    assert!(sub_count >= 2, "Expected EN+AR subtitle tracks");

    // Phase A: 1.0x warmup (~1.5s)
    pump_events(&ctx, Duration::from_millis(1500));
    let pos_1x: f64 = get_f64(&ctx, "time-pos");
    let hwdec_current = ctx.get_property_string("hwdec-current").ok().flatten();
    println!("1x pos={pos_1x:.2}s hwdec-current={:?}", hwdec_current);

    // Phase B: Ramp to 4.0x (~2.0s)
    ctx.set_property_string("speed", "4.0").expect("set 4x");
    pump_events(&ctx, Duration::from_millis(2000));
    let pos_4x = get_f64(&ctx, "time-pos");
    println!("4x pos={pos_4x:.2}s");
    assert!(pos_4x > pos_1x + 2.0, "Playback did not advance properly at 4x");

    // Phase C: Ramp to 8.0x AND toggle Voice Clarity 200% on!
    let vc_chain = apply_audio_filter_chain(
        &ctx,
        AudioFilterConfig {
            voice_clarity: true,
            silence_detect: false,
            channels: 2,
        },
    )
    .expect("enable Voice Clarity");
    assert!(vc_chain.contains(SCALETEMPO_FILTER));
    assert!(vc_chain.contains("dynaudnorm"));

    ctx.set_property_string("volume", "200").expect("set 200% volume");
    ctx.set_property_string("speed", "8.0").expect("set 8x");

    let eof_deadline = Instant::now() + Duration::from_secs(45);
    let mut reached_eof = false;
    while Instant::now() < eof_deadline {
        let ev = ctx.wait_event(0.1);
        if matches!(ev, MpvEvent::EndFile { .. }) {
            reached_eof = true;
            break;
        }
        if ctx.get_property_string("eof-reached").ok().flatten().as_deref() == Some("yes") {
            reached_eof = true;
            break;
        }
    }

    let final_pos = get_f64(&ctx, "time-pos");
    let duration = get_f64(&ctx, "duration");
    let vo_drops = get_i64(&ctx, "frame-drop-count");
    let dec_drops = get_i64(&ctx, "decoder-frame-drop-count");
    let active_af = ctx.get_property_string("af").ok().flatten().unwrap_or_default();
    let final_framedrop = ctx.get_property_string("framedrop").ok().flatten().unwrap_or_default();
    let final_hwdec = ctx.get_property_string("hwdec-current").ok().flatten();

    println!(
        "SMOKE SUMMARY: reached_eof={reached_eof} pos={final_pos:.2}/{duration:.2}s \
         vo_drops={vo_drops} decoder_drops={dec_drops} framedrop={final_framedrop} \
         hwdec_current={final_hwdec:?} active_af={active_af}"
    );

    assert!(reached_eof, "Clip did not reach EOF at 8x (final_pos={final_pos:.2}/{duration:.2})");
    assert_eq!(final_framedrop, "vo");
    assert!(active_af.contains(SCALETEMPO_FILTER));
    assert_eq!(dec_drops, 0, "decoder-frame-drop-count must be 0");
}

fn pump_events(ctx: &MpvContext, duration: Duration) {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        let _ = ctx.wait_event(0.05);
    }
}

fn get_f64(ctx: &MpvContext, name: &str) -> f64 {
    ctx.get_property_string(name)
        .ok()
        .flatten()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0)
}

fn get_i64(ctx: &MpvContext, name: &str) -> i64 {
    ctx.get_property_string(name)
        .ok()
        .flatten()
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0)
}
