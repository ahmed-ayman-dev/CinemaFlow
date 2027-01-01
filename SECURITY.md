# Security Policy

## Supported Versions

| Version | Supported |
| ------- | --------- |
| `0.1.x` | Yes       |

## Built-In Hardening & Mitigations

CinemaFlow treats local media files, playlists, and dynamically loaded libraries as untrusted input by default:

1. **CVE-2026-8461 (PixelSmash) & CVE-2026-90816:**
   - Explicitly passes `vd=-magicyuv` before `mpv_initialize`.
   - Sandboxes `libmpv` with `config=no`, `load-scripts=no`, `load-auto-profiles=no`, and `ytdl=no` so arbitrary Lua/JS scripts, user configs, and unauthorized network/HLS handlers cannot execute.
   - Reads the runtime `ffmpeg-version` property from `libmpv-2.dll` and surfaces a diagnostic warning when it cannot be verified as `>= 8.1.2`.
2. **Local Playlist & Path Traversal Protection (`src-tauri/src/playlist.rs`):**
   - Strictly parses `.m3u` and `.m3u8` files up to a 10 MB cap.
   - Resolves relative entries against the playlist directory, canonicalizes them, and rejects `..` escapes outside the allowed root directory.
   - Rejects `http://`, `https://`, `file://`, arbitrary URI schemes, and `\\UNC` / `//UNC` network paths by default.
3. **DLL Hijacking Defense:**
   - Calls `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)` at process startup before initializing Tauri or loading plugins.
   - Loads `resources/libmpv-2.dll` via `LoadLibraryExW` with `LOAD_LIBRARY_SEARCH_APPLICATION_DIR | LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32` (never searches CWD or untrusted `PATH` directories).
   - Verifies PE machine type (`0x8664`) and LunarG Authenticode signature in `scripts/fetch-mpv.ps1`.
4. **Least-Privilege Tauri Capabilities (`src-tauri/capabilities/default.json`):**
   - No shell execution plugin, no wildcard filesystem access, and no outbound HTTP plugin.
   - Hover thumbnails are extracted natively via the sandboxed bundled `libmpv-2.dll` (`vo=image`, `config=no`, `load-scripts=no`, `ytdl=no`, `vd=-magicyuv`) on a `THREAD_PRIORITY_BELOW_NORMAL` background worker with zero external `ffmpeg.exe` dependency.

## Reporting a Vulnerability

Please report security issues privately through **GitHub Security Advisories** on the repository (`ahmed-ayman-dev/CinemaFlow` → *Security* → *Report a vulnerability*).

Do not open a public issue containing exploit samples or crash reproducers for unpatched vulnerabilities. Include:
- CinemaFlow version and Windows version (`winver`).
- Steps to reproduce or minimal sample description.
- Output from the in-app **Diagnostics** panel (no personal file paths required).
