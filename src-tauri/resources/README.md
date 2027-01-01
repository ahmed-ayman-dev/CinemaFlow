# CinemaFlow Native Resources

Native runtime DLLs are **not** committed to Git (GitHub enforces a 100 MB file limit and `libmpv-2.dll` is ~123 MB).

To fetch the required binaries automatically into this directory, run from the repository root:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\fetch-mpv.ps1
```

This installs:
- `libmpv-2.dll` — standard `x86_64` (non-AVX2 / non-v3) build from `shinchiro/mpv-winbuild-cmake`.
- `vulkan-1.dll` — official Authenticode-signed LunarG Vulkan Loader (`x64`).

If `libmpv-2.dll` is missing, CinemaFlow still launches cleanly without panicking and surfaces a structured diagnostic payload via `diagnostics://status` and the `get_diagnostics` IPC command.
