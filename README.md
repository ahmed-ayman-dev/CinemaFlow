# CinemaFlow

Fast, offline Windows 10/11 video player built with Tauri v2, Rust, and dynamically loaded `libmpv-2.dll`. Plays local 1080p/4K files cleanly up to `8×` speed with pitch-corrected audio, instant Arabic/English (`RTL`/`LTR`) switching, and a low memory footprint (`32.1 MB` idle).

![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8D8?logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-Backend-000000?logo=rust&logoColor=white)
![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D6?logo=windows&logoColor=white)
![Languages](https://img.shields.io/badge/UI-AR%20%E2%86%94%20EN-E11D48)

---

## Key Features

- **Coherent playback up to `8×`:** Continuous speed control (`0.25×`–`8.0×`) with presets (`0.5, 1, 1.25, 1.5, 2, 3, 4, 6, 8`), `scaletempo2=max-speed=16` pitch correction, `video-sync=audio`, and `framedrop=vo` (never drops decoder reference frames).
- **Adaptive hardware fallback:** Starts on `vo=gpu`, `gpu-api=d3d11`, `d3d11-flip=yes`, `hwdec=d3d11va-copy` (2 GB+ VRAM safe). A 2-second sliding monitor drops to `hwdec=no` with `vd-lavc-threads=0` if hardware decode fails on 10-bit/AV1 or frame drops exceed 15% at `>= 2×`.
- **200% Voice Clarity:** Raises headroom to `volume-max=200`. On surround (5.1/7.1) files it boosts the center dialogue channel into stereo (`pan=stereo|...`) and applies `dynaudnorm=f=150:g=15:p=0.92` while keeping `scaletempo2=max-speed=16` active.
- **Smart Silence Skip:** Optional hysteresis-guarded filter (`silencedetect=n=-35dB:d=0.35`) that waits `350ms` of continuous silence before jumping to `4×`/`6×`, and waits `120ms` of speech onset before restoring your target speed so words do not clip.
- **YouTube-style controls & shortcuts:**
  - Click video to play/pause, double-click for fullscreen, scroll wheel for volume `±5%`, hold `Space` (`>250ms`) for temporary `2×`/`4×` boost.
  - Keys: `Space`/`K` (play/pause), `J`/`L` (`-10s`/`+10s`), `←`/`→` (`-5s`/`+5s`), `↑`/`↓` (volume), `0`–`9` (0%–90%), `<`/`>` or `[`/`]` (speed step), `F` (fullscreen), `H` (Zen Mode: hide all UI), `M` (mute), `C` (subtitles), `P` (borderless PiP), `B` (bookmark), `N`/`Shift+P` (next/prev).
- **Zero-FFmpeg hover seek thumbnails:** Extracts `160px`-wide JPEG frames snapped to 5-second buckets directly via the bundled `libmpv-2.dll` (`vo=image`, no external `ffmpeg.exe` required) on a single `BELOW_NORMAL` background worker, cached in `%LOCALAPPDATA%\CinemaFlow\thumb_cache\` with a 250 MB LRU cap and instant cancellation on rapid scrubbing.
- **Chapters, dual subtitles & resume history:** Parses embedded chapters and track lists (video, audio, primary subtitle, secondary `secondary-sid`, `±50ms` sync offset). Auto-loads sibling folder videos into a 300px docked drawer with bookmarks and SQLite WAL resume timestamps.
- **Borderless PiP (`Always on Top`):** Compact floating mode with status and error toasts rendered directly inside WebView2 so they are never hidden behind the `ontop` video window.
- **Instant `AR ↔ EN` & `RTL ↔ LTR`:** Zero hardcoded UI strings in TSX (verified by `npm run test:i18n`, 152 keys at 100% parity). Flips `<html lang dir>` live and persists in SQLite while keeping the seekbar and `tabular-nums` timecodes strictly `dir="ltr"`.

---

## Engineering & Security Highlights

- **32.1 MB idle RAM** on the Windows release build (measured via `WorkingSet64`).
- **Dynamic `libmpv-2.dll` loader:** Uses `libloading` + `LoadLibraryExW` (`LOAD_LIBRARY_SEARCH_APPLICATION_DIR | LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32`) with no brittle static MSVC linking. Ships the baseline `x86_64` (non-AVX2 / non-v3) DLL plus the signed LunarG `vulkan-1.dll` loader so it runs on older CPUs and clean Windows installs alike.
- **DWM-safe video host:** Pairs a frameless transparent WebView2 overlay (`WEBVIEW2_DEFAULT_BACKGROUND_COLOR=00FFFFFF`) with an unowned opaque-black `WS_POPUP` companion HWND (`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`) synchronized in exact physical integer pixels behind the HUD.
- **EcoQoS opt-out:** Disables Windows execution-speed power throttling via `SetProcessInformation(ProcessPowerThrottling)`.
- **CVE-2026 mitigations & sandboxing:** Passes `vd=-magicyuv` (CVE-2026-8461 PixelSmash), `config=no`, `load-scripts=no`, `load-auto-profiles=no`, and `ytdl=no` (CVE-2026-90816) before `mpv_initialize`, and checks the runtime `ffmpeg-version` string.
- **Strict local `.m3u` / `.m3u8` parser:** Resolves entries relative to the playlist folder, canonicalizes paths, blocks `..` directory traversal escapes, and rejects `http://`, `https://`, `file://`, arbitrary URI schemes, and `\\UNC` network entries by default.
- **Minimal Tauri capabilities:** No shell plugin, no filesystem wildcard scope, and no outbound network plugin. See [SECURITY.md](SECURITY.md) and [PRIVACY.md](PRIVACY.md).

---

## Quick Install

1. Download `CinemaFlow_0.1.0_x64-setup.exe` and `SHA256SUMS.txt` from [GitHub Releases](https://github.com/ahmed-ayman-dev/CinemaFlow/releases).
2. Verify the download hash in PowerShell:
   ```powershell
   Get-FileHash .\CinemaFlow_0.1.0_x64-setup.exe -Algorithm SHA256
   ```
   Compare it against `SHA256SUMS.txt`.
3. Run the installer. WebView2 uses an embedded bootstrapper if the runtime is not already installed.

---

## Build From Source

**Prerequisites:** Windows 10/11 (x64), Node.js 20+, Rust (MSVC or MinGW-W64 GNU toolchain), and PowerShell 5.1+. No external `ffmpeg` binary is required for playback or hover thumbnails.

```powershell
# 1. Install frontend dependencies
npm install

# 2. Fetch standard x86_64 (non-v3) libmpv-2.dll + signed LunarG vulkan-1.dll
powershell -ExecutionPolicy Bypass -File .\scripts\fetch-mpv.ps1

# 3. Verify i18n parity, frontend build, and Rust tests
npm run test:i18n
npm run build
cd src-tauri
cargo check
cargo test --lib
cd ..

# 4. Build the Windows NSIS installer
npm run tauri build
```

> **Note:** On `x86_64-pc-windows-gnu`, if your repo path contains spaces, GNU `windres` may fail on the `-I` include path. You can keep a local gitignored `src-tauri/.cargo/config.toml` pointing `target-dir` to a path without spaces (or its 8.3 short path). Do not commit machine-specific paths.

---

## Project Layout

```
src/                  React 19 + TypeScript + Tailwind v4 transparent overlay UI
src/i18n/             en.json & ar.json (100% key parity enforced)
src-tauri/src/mpv/    Dynamic libmpv loader, 8x engine, audio, silence skip, Win32 host
src-tauri/src/        SQLite WAL db, strict .m3u parser, thumbnailer, IPC commands
scripts/              check-i18n.mjs (AST verifier), fetch-mpv.ps1
```

## License

CinemaFlow source code is released under the [MIT License](LICENSE). Bundled native runtime binaries (`libmpv-2.dll` and `vulkan-1.dll`) remain under their respective upstream licenses; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
