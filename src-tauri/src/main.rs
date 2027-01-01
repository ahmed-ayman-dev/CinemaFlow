// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // GUARD-03: Must be configured before WebView2 / Tauri builder initialization
    // so WebView2 renders with a transparent background over the Win32 child HWND.
    std::env::set_var("WEBVIEW2_DEFAULT_BACKGROUND_COLOR", "00FFFFFF");

    // GUARD-09 & GUARD-05: Harden DLL search directories and opt out of Windows EcoQoS.
    let guards = cinemaflow::platform::initialize_process_guards();

    cinemaflow::run(guards);
}
