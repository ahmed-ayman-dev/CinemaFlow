# Third-Party Notices

CinemaFlow's own source code is licensed under the [MIT License](LICENSE). When building installers or running the app, CinemaFlow uses or bundles the following third-party software under their respective licenses.

## Dynamically Loaded / Bundled Native Binaries

These binaries are **not** committed to the Git repository; `scripts/fetch-mpv.ps1` retrieves them from upstream releases when building from source or packaging installers.

- **libmpv / mpv** (`libmpv-2.dll`, built by `shinchiro/mpv-winbuild-cmake`)
  - Upstream: https://github.com/mpv-player/mpv and https://github.com/shinchiro/mpv-winbuild-cmake
  - License: GPLv2+ or LGPLv2.1+ depending on the linked FFmpeg/library build configuration (`shinchiro` default `mpv-dev` builds include GPL components and are distributed as a separate dynamically loaded DLL).
- **FFmpeg** (statically linked inside `libmpv-2.dll`)
  - Upstream: https://ffmpeg.org/
  - License: LGPLv2.1+ / GPLv2+ depending on build configuration.
- **Khronos / LunarG Vulkan Loader** (`vulkan-1.dll`, signed by LunarG, Inc.)
  - Upstream: https://github.com/KhronosGroup/Vulkan-Loader / https://vulkan.lunarg.com/
  - License: Apache License 2.0.

## Rust & JavaScript Dependencies

- **Tauri v2** (`tauri`, `tauri-build`, `tauri-plugin-dialog`, `@tauri-apps/api`, `@tauri-apps/plugin-dialog`) — MIT OR Apache-2.0
- **rusqlite** — MIT (bundles **SQLite**, which is in the Public Domain)
- **libloading** — ISC
- **windows-sys** — MIT OR Apache-2.0
- **serde / serde_json / thiserror / sha2 / raw-window-handle** — MIT OR Apache-2.0
- **React 19 / React DOM** — MIT
- **Lucide Icons** (`lucide-react`) — ISC
- **Tailwind CSS v4** — MIT
- **Vite / TypeScript** — MIT / Apache-2.0

For full license texts of Cargo and npm packages, inspect the upstream repositories or run `cargo metadata` / review `package-lock.json`.
