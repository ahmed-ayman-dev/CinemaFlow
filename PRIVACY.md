# Privacy Policy

CinemaFlow is built to work **100% offline**.

## Data Collection

- **Zero analytics.**
- **Zero telemetry or crash reporting.**
- **Zero accounts, sign-ins, or cloud sync.**
- **Zero outbound network requests** during normal playback (`ytdl=no`, no remote playlist fetching by default).

## Local Storage

All app state stays strictly on your own computer under `%LOCALAPPDATA%\CinemaFlow\`:

- `cinemaflow.db` (SQLite WAL database): stores local watch history (file path hash, title, resume position, speed, track selections), bookmarks, and UI settings (`language`, volume, mute, boost target).
- `thumb_cache\`: stores `160px`-wide JPEG seek-bar preview frames extracted locally by the bundled `libmpv-2.dll`, capped automatically at `250 MB` with LRU eviction.

You can clear all stored data at any time by closing CinemaFlow and deleting `%LOCALAPPDATA%\CinemaFlow\`.

## Updates & Build Scripts

CinemaFlow does not auto-update or phone home. Running `scripts/fetch-mpv.ps1` when building from source contacts GitHub Releases (`shinchiro/mpv-winbuild-cmake`), `7-zip.org` (only if `7z` is not already installed), and `vulkan.lunarg.com` solely to download runtime binaries.
