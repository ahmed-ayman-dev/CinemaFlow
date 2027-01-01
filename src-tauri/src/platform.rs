use serde::{Deserialize, Serialize};

/// Startup security and power-management guard telemetry reported in diagnostics.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformGuardsStatus {
    pub dll_security_enabled: bool,
    pub dll_security_error: Option<String>,
    pub ecoqos_opt_out: bool,
    pub ecoqos_error: Option<String>,
    pub webview2_background_env: Option<String>,
}

/// Apply Windows process-level startup guards before initializing Tauri or loading DLLs:
/// - `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)` (GUARD-09)
/// - Opt out of Windows EcoQoS power throttling via `SetProcessInformation` (GUARD-05)
pub fn initialize_process_guards() -> PlatformGuardsStatus {
    let webview2_background_env = std::env::var("WEBVIEW2_DEFAULT_BACKGROUND_COLOR").ok();

    #[cfg(windows)]
    {
        let (dll_security_enabled, dll_security_error) = enable_safe_dll_search();
        let (ecoqos_opt_out, ecoqos_error) = disable_eco_qos();
        PlatformGuardsStatus {
            dll_security_enabled,
            dll_security_error,
            ecoqos_opt_out,
            ecoqos_error,
            webview2_background_env,
        }
    }

    #[cfg(not(windows))]
    {
        PlatformGuardsStatus {
            dll_security_enabled: false,
            dll_security_error: Some("Not running on Windows".to_string()),
            ecoqos_opt_out: false,
            ecoqos_error: Some("Not running on Windows".to_string()),
            webview2_background_env,
        }
    }
}

#[cfg(windows)]
fn enable_safe_dll_search() -> (bool, Option<String>) {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::{
        SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
    };

    // SAFETY: Process-global Win32 API with a constant bitmask flag; called at startup
    // before spawning worker threads or loading external libraries.
    let ok = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) };
    if ok != 0 {
        (true, None)
    } else {
        let code = unsafe { GetLastError() };
        (
            false,
            Some(format!(
                "SetDefaultDllDirectories failed (Win32 error {code}): {}",
                describe_win32_error(code)
            )),
        )
    }
}

#[cfg(windows)]
fn disable_eco_qos() -> (bool, Option<String>) {
    use core::ffi::c_void;
    use core::mem::size_of;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, ProcessPowerThrottling, SetProcessInformation,
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_STATE,
    };

    // StateMask = 0 with ControlMask = EXECUTION_SPEED explicitly disables EcoQoS
    // efficiency-mode throttling so real-time video decoding stays responsive.
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };

    // SAFETY: `state` is initialized, lives across the synchronous Win32 call, and its
    // exact byte size matches `PROCESS_POWER_THROTTLING_STATE`.
    let ok = unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            (&state as *const PROCESS_POWER_THROTTLING_STATE).cast::<c_void>(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    };

    if ok != 0 {
        (true, None)
    } else {
        let code = unsafe { GetLastError() };
        (
            false,
            Some(format!(
                "SetProcessInformation(ProcessPowerThrottling) failed (Win32 error {code}): {}",
                describe_win32_error(code)
            )),
        )
    }
}

/// Provide human-readable hints for common Win32 dynamic-loader and API errors.
pub fn describe_win32_error(code: u32) -> &'static str {
    match code {
        2 => "The specified file was not found.",
        3 => "The specified path was not found.",
        5 => "Access was denied.",
        87 => "Invalid parameter (API may be unsupported on this Windows build).",
        126 => "The specified module or one of its DLL dependencies could not be found.",
        127 => "The specified procedure/symbol was not found in the DLL.",
        193 => "File is not a valid Win32 x86_64 DLL (corrupt file or architecture mismatch).",
        1114 => "A DLL initialization routine failed.",
        _ => "See Windows system error reference for details.",
    }
}
