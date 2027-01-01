use core::ffi::{c_char, c_double, c_int, c_ulong, c_void};
use libloading::Library;
use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::Arc;
use thiserror::Error;

use crate::platform::describe_win32_error;

/// Opaque C handle representing an `mpv_handle`.
#[repr(C)]
pub struct MpvHandle {
    _private: [u8; 0],
}

/// `mpv_format` enum values matching `mpv/client.h`.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MpvFormat {
    None = 0,
    String = 1,
    OsdString = 2,
    Flag = 3,
    Int64 = 4,
    Double = 5,
    Node = 6,
}

/// `mpv_event_id` values matching `mpv/client.h`.
pub mod event_id {
    pub const NONE: i32 = 0;
    pub const SHUTDOWN: i32 = 1;
    pub const LOG_MESSAGE: i32 = 2;
    pub const GET_PROPERTY_REPLY: i32 = 3;
    pub const SET_PROPERTY_REPLY: i32 = 4;
    pub const COMMAND_REPLY: i32 = 5;
    pub const START_FILE: i32 = 6;
    pub const END_FILE: i32 = 7;
    pub const FILE_LOADED: i32 = 8;
    pub const VIDEO_RECONFIG: i32 = 17;
    pub const AUDIO_RECONFIG: i32 = 18;
    pub const SEEK: i32 = 20;
    pub const PLAYBACK_RESTART: i32 = 21;
    pub const PROPERTY_CHANGE: i32 = 22;
    pub const QUEUE_OVERFLOW: i32 = 24;
}

#[repr(C)]
pub struct RawMpvEvent {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct RawMpvEventProperty {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct RawMpvEventLogMessage {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}

/// Safe, owned snapshot of an `mpv_event` returned by [`MpvContext::wait_event`].
#[derive(Debug, Clone)]
pub enum MpvEvent {
    None,
    Shutdown,
    LogMessage {
        prefix: String,
        level: String,
        text: String,
    },
    StartFile,
    EndFile { error: i32 },
    FileLoaded,
    VideoReconfig,
    AudioReconfig,
    Seek,
    PlaybackRestart,
    PropertyChange {
        name: String,
        value: MpvPropertyValue,
    },
    Other {
        event_id: i32,
        error: i32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum MpvPropertyValue {
    None,
    String(String),
    Flag(bool),
    Int64(i64),
    Double(f64),
}

#[derive(Debug, Error)]
pub enum MpvError {
    #[error("libmpv-2.dll was not found at '{path}'")]
    MissingDll { path: String },
    #[error("Invalid DLL path '{path}': {reason}")]
    InvalidPath { path: String, reason: String },
    #[error("Failed to load '{path}': {message}")]
    LoadFailed {
        path: String,
        os_code: Option<i32>,
        message: String,
    },
    #[error("Missing required symbol '{symbol}' in '{path}': {message}")]
    MissingSymbol {
        path: String,
        symbol: String,
        message: String,
    },
    #[error("mpv_create returned null")]
    NullHandle,
    #[error("String argument contains an interior NUL byte")]
    NulInterior,
    #[error("libmpv API error ({code}): {message}")]
    ApiError { code: i32, message: String },
}

impl MpvError {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::MissingDll { .. } => "missing_dll",
            Self::InvalidPath { .. } => "invalid_path",
            Self::LoadFailed { .. } => "load_failed",
            Self::MissingSymbol { .. } => "missing_symbol",
            Self::NullHandle => "null_handle",
            Self::NulInterior => "invalid_argument",
            Self::ApiError { .. } => "init_failed",
        }
    }

    pub fn os_code(&self) -> Option<i32> {
        match self {
            Self::LoadFailed { os_code, .. } => *os_code,
            _ => None,
        }
    }
}

/// Structured self-diagnostic status emitted to the UI instead of panicking.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvDiagnostic {
    pub loaded: bool,
    pub dll_path: Option<String>,
    pub attempted_paths: Vec<String>,
    pub api_version: Option<String>,
    pub error_kind: String,
    pub error_message: Option<String>,
    pub os_error_code: Option<i32>,
    pub recommendations: Vec<String>,
}

impl MpvDiagnostic {
    pub fn ok(dll_path: PathBuf, attempted_paths: Vec<String>, api_version: Option<String>) -> Self {
        Self {
            loaded: true,
            dll_path: Some(dll_path.display().to_string()),
            attempted_paths,
            api_version,
            error_kind: "ok".to_string(),
            error_message: None,
            os_error_code: None,
            recommendations: Vec::new(),
        }
    }

    pub fn from_error(attempted_paths: Vec<String>, err: &MpvError) -> Self {
        let mut recommendations = vec![
            "Place a standard x86_64 (non-AVX2) build of libmpv-2.dll in resources/libmpv-2.dll (GUARD-01 / GUARD-02).".to_string(),
        ];

        match err {
            MpvError::LoadFailed {
                os_code: Some(126), ..
            } => {
                recommendations.push(
                    "Win32 error 126 means libmpv-2.dll or one of its runtime DLL dependencies is missing from resources/ or System32.".to_string(),
                );
            }
            MpvError::LoadFailed {
                os_code: Some(193), ..
            } => {
                recommendations.push(
                    "Win32 error 193 indicates a corrupt DLL or 32-bit/64-bit architecture mismatch; use an x86_64 Windows DLL.".to_string(),
                );
            }
            MpvError::MissingSymbol { symbol, .. } => {
                recommendations.push(format!(
                    "Ensure the DLL exports the libmpv client API v2 symbols (missing: {symbol})."
                ));
            }
            MpvError::InvalidPath { .. } => {
                recommendations.push(
                    "Verify the configured DLL path points to an existing regular file named libmpv-2.dll.".to_string(),
                );
            }
            _ => {}
        }

        let dll_path = match err {
            MpvError::MissingDll { path }
            | MpvError::InvalidPath { path, .. }
            | MpvError::LoadFailed { path, .. }
            | MpvError::MissingSymbol { path, .. } => Some(path.clone()),
            _ => None,
        };

        Self {
            loaded: false,
            dll_path,
            attempted_paths,
            api_version: None,
            error_kind: err.kind().to_string(),
            error_message: Some(err.to_string()),
            os_error_code: err.os_code(),
            recommendations,
        }
    }
}

type FnMpvCreate = unsafe extern "C" fn() -> *mut MpvHandle;
type FnMpvInitialize = unsafe extern "C" fn(*mut MpvHandle) -> c_int;
type FnMpvSetOptionString =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type FnMpvSetPropertyString =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type FnMpvGetPropertyString = unsafe extern "C" fn(*mut MpvHandle, *const c_char) -> *mut c_char;
type FnMpvFree = unsafe extern "C" fn(*mut c_void);
type FnMpvCommand = unsafe extern "C" fn(*mut MpvHandle, *const *const c_char) -> c_int;
type FnMpvWaitEvent = unsafe extern "C" fn(*mut MpvHandle, c_double) -> *mut RawMpvEvent;
type FnMpvTerminateDestroy = unsafe extern "C" fn(*mut MpvHandle);
type FnMpvObserveProperty =
    unsafe extern "C" fn(*mut MpvHandle, u64, *const c_char, c_int) -> c_int;
type FnMpvRequestLogMessages = unsafe extern "C" fn(*mut MpvHandle, *const c_char) -> c_int;
type FnMpvErrorString = unsafe extern "C" fn(c_int) -> *const c_char;
type FnMpvClientApiVersion = unsafe extern "C" fn() -> c_ulong;

/// Dynamically loaded `libmpv-2.dll` symbol table.
///
/// The underlying `libloading::Library` stays alive inside this struct for as long as
/// any `Arc<MpvApi>` (and therefore any [`MpvContext`]) exists.
pub struct MpvApi {
    mpv_create: FnMpvCreate,
    mpv_initialize: FnMpvInitialize,
    mpv_set_option_string: FnMpvSetOptionString,
    mpv_set_property_string: FnMpvSetPropertyString,
    mpv_get_property_string: FnMpvGetPropertyString,
    mpv_free: FnMpvFree,
    mpv_command: FnMpvCommand,
    mpv_wait_event: FnMpvWaitEvent,
    mpv_terminate_destroy: FnMpvTerminateDestroy,
    mpv_observe_property: FnMpvObserveProperty,
    mpv_request_log_messages: Option<FnMpvRequestLogMessages>,
    mpv_error_string: Option<FnMpvErrorString>,
    mpv_client_api_version: Option<FnMpvClientApiVersion>,
    pub dll_path: PathBuf,
    // Kept last so the DLL remains mapped until after all symbol users drop.
    _library: Library,
}

// SAFETY: All libmpv client API function pointers remain valid for the lifetime of `_library`
// and are safe to invoke concurrently across threads per libmpv's documented contract.
unsafe impl Send for MpvApi {}
unsafe impl Sync for MpvApi {}

impl MpvApi {
    /// Load `libmpv-2.dll` from an explicit path via `LoadLibraryExW` with
    /// `LOAD_LIBRARY_SEARCH_APPLICATION_DIR` (GUARD-01, GUARD-02, GUARD-09).
    pub fn load_from_path(path: &Path) -> Result<Arc<Self>, MpvError> {
        let display_path = path.display().to_string();
        if path.as_os_str().is_empty() {
            return Err(MpvError::InvalidPath {
                path: display_path,
                reason: "DLL path is empty".to_string(),
            });
        }
        if !path.exists() {
            return Err(MpvError::MissingDll { path: display_path });
        }
        if !path.is_file() {
            return Err(MpvError::InvalidPath {
                path: display_path,
                reason: "Path is not a regular file".to_string(),
            });
        }

        let abs_path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let abs_display = abs_path.display().to_string();

        #[cfg(windows)]
        let library = load_windows_library(&abs_path, &abs_display)?;

        #[cfg(not(windows))]
        let library = unsafe { Library::new(&abs_path) }.map_err(|err| MpvError::LoadFailed {
            path: abs_display.clone(),
            os_code: None,
            message: err.to_string(),
        })?;

        let mpv_create = unsafe { load_symbol::<FnMpvCreate>(&library, b"mpv_create\0", &abs_display)? };
        let mpv_initialize =
            unsafe { load_symbol::<FnMpvInitialize>(&library, b"mpv_initialize\0", &abs_display)? };
        let mpv_set_option_string = unsafe {
            load_symbol::<FnMpvSetOptionString>(&library, b"mpv_set_option_string\0", &abs_display)?
        };
        let mpv_set_property_string = unsafe {
            load_symbol::<FnMpvSetPropertyString>(
                &library,
                b"mpv_set_property_string\0",
                &abs_display,
            )?
        };
        let mpv_get_property_string = unsafe {
            load_symbol::<FnMpvGetPropertyString>(
                &library,
                b"mpv_get_property_string\0",
                &abs_display,
            )?
        };
        let mpv_free = unsafe { load_symbol::<FnMpvFree>(&library, b"mpv_free\0", &abs_display)? };
        let mpv_command =
            unsafe { load_symbol::<FnMpvCommand>(&library, b"mpv_command\0", &abs_display)? };
        let mpv_wait_event =
            unsafe { load_symbol::<FnMpvWaitEvent>(&library, b"mpv_wait_event\0", &abs_display)? };
        let mpv_terminate_destroy = unsafe {
            load_symbol::<FnMpvTerminateDestroy>(
                &library,
                b"mpv_terminate_destroy\0",
                &abs_display,
            )?
        };
        let mpv_observe_property = unsafe {
            load_symbol::<FnMpvObserveProperty>(
                &library,
                b"mpv_observe_property\0",
                &abs_display,
            )?
        };

        let mpv_request_log_messages = unsafe {
            library
                .get::<FnMpvRequestLogMessages>(b"mpv_request_log_messages\0")
                .ok()
                .map(|s| *s)
        };
        let mpv_error_string = unsafe {
            library
                .get::<FnMpvErrorString>(b"mpv_error_string\0")
                .ok()
                .map(|s| *s)
        };
        let mpv_client_api_version = unsafe {
            library
                .get::<FnMpvClientApiVersion>(b"mpv_client_api_version\0")
                .ok()
                .map(|s| *s)
        };

        Ok(Arc::new(Self {
            mpv_create,
            mpv_initialize,
            mpv_set_option_string,
            mpv_set_property_string,
            mpv_get_property_string,
            mpv_free,
            mpv_command,
            mpv_wait_event,
            mpv_terminate_destroy,
            mpv_observe_property,
            mpv_request_log_messages,
            mpv_error_string,
            mpv_client_api_version,
            dll_path: abs_path,
            _library: library,
        }))
    }

    pub fn client_api_version(&self) -> Option<String> {
        let f = self.mpv_client_api_version?;
        let raw = unsafe { f() };
        let major = (raw >> 16) & 0xFFFF;
        let minor = raw & 0xFFFF;
        Some(format!("{major}.{minor}"))
    }

    pub fn error_string(&self, code: i32) -> String {
        if let Some(f) = self.mpv_error_string {
            let ptr = unsafe { f(code) };
            if !ptr.is_null() {
                if let Ok(s) = unsafe { CStr::from_ptr(ptr) }.to_str() {
                    return s.to_string();
                }
            }
        }
        format!("libmpv error code {code}")
    }
}

#[cfg(windows)]
fn load_windows_library(abs_path: &Path, display_path: &str) -> Result<Library, MpvError> {
    use libloading::os::windows::Library as WinLibrary;
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_SEARCH_APPLICATION_DIR, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
        LOAD_LIBRARY_SEARCH_SYSTEM32,
    };

    // Strip extended verbatim prefix `\\?\` for LoadLibraryExW compatibility on older builds.
    let load_path = strip_windows_verbatim(abs_path);
    let flags = LOAD_LIBRARY_SEARCH_APPLICATION_DIR
        | LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR
        | LOAD_LIBRARY_SEARCH_SYSTEM32;

    // SAFETY: Caller verified `abs_path` exists and is a regular file; `flags` restricts
    // transitive dependency resolution to the app dir, the DLL's own `resources/` dir, and
    // System32 (never CWD or untrusted PATH entries).
    let win_lib = unsafe { WinLibrary::load_with_flags(&load_path, flags) }.map_err(|err| {
        let os_code = extract_os_error_code(&err);
        let detail = std::error::Error::source(&err)
            .map(|s| s.to_string())
            .unwrap_or_else(|| err.to_string());
        let hint = os_code
            .map(|c| format!(" ({})", describe_win32_error(c as u32)))
            .unwrap_or_default();
        MpvError::LoadFailed {
            path: display_path.to_string(),
            os_code,
            message: format!("{detail}{hint}"),
        }
    })?;

    Ok(win_lib.into())
}

#[cfg(windows)]
fn extract_os_error_code(err: &libloading::Error) -> Option<i32> {
    std::error::Error::source(err)
        .and_then(|source| source.downcast_ref::<std::io::Error>())
        .and_then(|io_err| io_err.raw_os_error())
}

#[cfg(windows)]
fn strip_windows_verbatim(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

unsafe fn load_symbol<T: Copy>(
    library: &Library,
    name: &[u8],
    dll_path: &str,
) -> Result<T, MpvError> {
    let symbol = library.get::<T>(name).map_err(|err| MpvError::MissingSymbol {
        path: dll_path.to_string(),
        symbol: String::from_utf8_lossy(name)
            .trim_end_matches('\0')
            .to_string(),
        message: err.to_string(),
    })?;
    Ok(*symbol)
}

/// Build the ordered list of candidate `resources/libmpv-2.dll` paths checked at startup.
pub fn candidate_dll_paths(resource_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut paths = Vec::new();

    if let Some(dir) = resource_dir {
        paths.push(dir.join("resources").join("libmpv-2.dll"));
        paths.push(dir.join("libmpv-2.dll"));
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let p = exe_dir.join("resources").join("libmpv-2.dll");
            if !paths.contains(&p) {
                paths.push(p);
            }
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        let dev_a = cwd.join("resources").join("libmpv-2.dll");
        let dev_b = cwd.join("src-tauri").join("resources").join("libmpv-2.dll");
        if !paths.contains(&dev_a) {
            paths.push(dev_a);
        }
        if !paths.contains(&dev_b) {
            paths.push(dev_b);
        }
    }

    paths
}

/// Attempt to load `libmpv-2.dll` from candidate paths without panicking.
/// Returns `(Some(api), ok_diagnostic)` on success or `(None, structured_error_diagnostic)`.
pub fn diagnose_and_load(candidates: &[PathBuf]) -> (Option<Arc<MpvApi>>, MpvDiagnostic) {
    let attempted: Vec<String> = candidates.iter().map(|p| p.display().to_string()).collect();

    if candidates.is_empty() {
        let err = MpvError::InvalidPath {
            path: String::new(),
            reason: "No candidate paths provided for libmpv-2.dll".to_string(),
        };
        return (None, MpvDiagnostic::from_error(attempted, &err));
    }

    let mut first_load_error: Option<MpvError> = None;

    for candidate in candidates {
        match MpvApi::load_from_path(candidate) {
            Ok(api) => {
                let version = api.client_api_version();
                let dll_path = api.dll_path.clone();
                return (Some(api), MpvDiagnostic::ok(dll_path, attempted, version));
            }
            Err(MpvError::MissingDll { .. }) => continue,
            Err(err) => {
                // Prioritize surfacing real load/symbol errors over missing-file fallback.
                if first_load_error.is_none() {
                    first_load_error = Some(err);
                }
            }
        }
    }

    let final_err = first_load_error.unwrap_or_else(|| MpvError::MissingDll {
        path: candidates[0].display().to_string(),
    });
    (None, MpvDiagnostic::from_error(attempted, &final_err))
}

/// Safe RAII wrapper around an `mpv_handle`.
///
/// `mpv_terminate_destroy` is guaranteed to run exactly once on drop while the
/// owning `Arc<MpvApi>` (and its DLL mapping) is still alive.
pub struct MpvContext {
    handle: NonNull<MpvHandle>,
    api: Arc<MpvApi>,
}

// SAFETY: libmpv client API handles are documented thread-safe for concurrent
// property, option, command, observe, and destroy calls. `wait_event` must only
// be called from a single dedicated event-loop thread.
unsafe impl Send for MpvContext {}
unsafe impl Sync for MpvContext {}

impl MpvContext {
    pub fn create(api: Arc<MpvApi>) -> Result<Self, MpvError> {
        let raw = unsafe { (api.mpv_create)() };
        let handle = NonNull::new(raw).ok_or(MpvError::NullHandle)?;
        Ok(Self { handle, api })
    }

    pub fn initialize(&self) -> Result<(), MpvError> {
        let code = unsafe { (self.api.mpv_initialize)(self.handle.as_ptr()) };
        self.check_rc(code)
    }

    pub fn set_option_string(&self, name: &str, value: &str) -> Result<(), MpvError> {
        let c_name = CString::new(name).map_err(|_| MpvError::NulInterior)?;
        let c_val = CString::new(value).map_err(|_| MpvError::NulInterior)?;
        let code = unsafe {
            (self.api.mpv_set_option_string)(self.handle.as_ptr(), c_name.as_ptr(), c_val.as_ptr())
        };
        self.check_rc(code)
    }

    pub fn set_property_string(&self, name: &str, value: &str) -> Result<(), MpvError> {
        let c_name = CString::new(name).map_err(|_| MpvError::NulInterior)?;
        let c_val = CString::new(value).map_err(|_| MpvError::NulInterior)?;
        let code = unsafe {
            (self.api.mpv_set_property_string)(
                self.handle.as_ptr(),
                c_name.as_ptr(),
                c_val.as_ptr(),
            )
        };
        self.check_rc(code)
    }

    pub fn get_property_string(&self, name: &str) -> Result<Option<String>, MpvError> {
        let c_name = CString::new(name).map_err(|_| MpvError::NulInterior)?;
        let raw =
            unsafe { (self.api.mpv_get_property_string)(self.handle.as_ptr(), c_name.as_ptr()) };
        if raw.is_null() {
            return Ok(None);
        }
        let value = unsafe { CStr::from_ptr(raw) }
            .to_string_lossy()
            .into_owned();
        unsafe { (self.api.mpv_free)(raw.cast::<c_void>()) };
        Ok(Some(value))
    }

    pub fn command(&self, args: &[&str]) -> Result<(), MpvError> {
        let c_args: Result<Vec<CString>, _> = args.iter().map(|s| CString::new(*s)).collect();
        let c_args = c_args.map_err(|_| MpvError::NulInterior)?;
        let mut ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());

        let code = unsafe { (self.api.mpv_command)(self.handle.as_ptr(), ptrs.as_ptr()) };
        self.check_rc(code)
    }

    pub fn observe_property(
        &self,
        reply_userdata: u64,
        name: &str,
        format: MpvFormat,
    ) -> Result<(), MpvError> {
        let c_name = CString::new(name).map_err(|_| MpvError::NulInterior)?;
        let code = unsafe {
            (self.api.mpv_observe_property)(
                self.handle.as_ptr(),
                reply_userdata,
                c_name.as_ptr(),
                format as c_int,
            )
        };
        self.check_rc(code)
    }

    pub fn request_log_messages(&self, min_level: &str) -> Result<(), MpvError> {
        let Some(func) = self.api.mpv_request_log_messages else {
            return Ok(());
        };
        let c_level = CString::new(min_level).map_err(|_| MpvError::NulInterior)?;
        let code = unsafe { func(self.handle.as_ptr(), c_level.as_ptr()) };
        self.check_rc(code)
    }

    /// Block up to `timeout_secs` for the next event and convert it into an owned snapshot.
    /// Must be invoked exclusively from a single dedicated event-loop thread.
    pub fn wait_event(&self, timeout_secs: f64) -> MpvEvent {
        let raw_ptr = unsafe { (self.api.mpv_wait_event)(self.handle.as_ptr(), timeout_secs) };
        if raw_ptr.is_null() {
            return MpvEvent::None;
        }

        let ev = unsafe { &*raw_ptr };
        match ev.event_id {
            event_id::NONE => MpvEvent::None,
            event_id::SHUTDOWN => MpvEvent::Shutdown,
            event_id::LOG_MESSAGE => {
                if ev.data.is_null() {
                    return MpvEvent::None;
                }
                let msg = unsafe { &*(ev.data.cast::<RawMpvEventLogMessage>()) };
                let prefix = unsafe { cstr_to_string(msg.prefix) };
                let level = unsafe { cstr_to_string(msg.level) };
                let text = unsafe { cstr_to_string(msg.text) };
                MpvEvent::LogMessage {
                    prefix,
                    level,
                    text,
                }
            }
            event_id::START_FILE => MpvEvent::StartFile,
            event_id::END_FILE => MpvEvent::EndFile { error: ev.error },
            event_id::FILE_LOADED => MpvEvent::FileLoaded,
            event_id::VIDEO_RECONFIG => MpvEvent::VideoReconfig,
            event_id::AUDIO_RECONFIG => MpvEvent::AudioReconfig,
            event_id::SEEK => MpvEvent::Seek,
            event_id::PLAYBACK_RESTART => MpvEvent::PlaybackRestart,
            event_id::PROPERTY_CHANGE => {
                if ev.data.is_null() {
                    return MpvEvent::None;
                }
                let prop = unsafe { &*(ev.data.cast::<RawMpvEventProperty>()) };
                let name = if prop.name.is_null() {
                    String::new()
                } else {
                    unsafe { CStr::from_ptr(prop.name) }
                        .to_string_lossy()
                        .into_owned()
                };
                let value = unsafe { read_property_value(prop.format, prop.data) };
                MpvEvent::PropertyChange { name, value }
            }
            other => MpvEvent::Other {
                event_id: other,
                error: ev.error,
            },
        }
    }

    fn check_rc(&self, code: c_int) -> Result<(), MpvError> {
        if code < 0 {
            Err(MpvError::ApiError {
                code,
                message: self.api.error_string(code),
            })
        } else {
            Ok(())
        }
    }
}

unsafe fn cstr_to_string(ptr: *const c_char) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        CStr::from_ptr(ptr).to_string_lossy().into_owned()
    }
}

unsafe fn read_property_value(format: c_int, data: *mut c_void) -> MpvPropertyValue {
    if data.is_null() {
        return MpvPropertyValue::None;
    }
    match format {
        x if x == MpvFormat::String as c_int || x == MpvFormat::OsdString as c_int => {
            let str_ptr = *(data.cast::<*const c_char>());
            if str_ptr.is_null() {
                MpvPropertyValue::None
            } else {
                MpvPropertyValue::String(CStr::from_ptr(str_ptr).to_string_lossy().into_owned())
            }
        }
        x if x == MpvFormat::Flag as c_int => {
            let flag = *(data.cast::<c_int>());
            MpvPropertyValue::Flag(flag != 0)
        }
        x if x == MpvFormat::Int64 as c_int => {
            let val = *(data.cast::<i64>());
            MpvPropertyValue::Int64(val)
        }
        x if x == MpvFormat::Double as c_int => {
            let val = *(data.cast::<c_double>());
            MpvPropertyValue::Double(val)
        }
        _ => MpvPropertyValue::None,
    }
}

impl Drop for MpvContext {
    fn drop(&mut self) {
        // SAFETY: `handle` is non-null, initialized by `mpv_create`, and `_library` inside
        // `self.api` outlives this call.
        unsafe { (self.api.mpv_terminate_destroy)(self.handle.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_missing_dll_diagnostic_without_panicking() {
        let missing = std::env::temp_dir()
            .join("cinemaflow_nonexistent_dir_xyz")
            .join("libmpv-2.dll");
        let (api, diag) = diagnose_and_load(&[missing.clone()]);
        assert!(api.is_none());
        assert!(!diag.loaded);
        assert_eq!(diag.error_kind, "missing_dll");
        assert!(diag.error_message.unwrap_or_default().contains("libmpv-2.dll"));
        assert_eq!(diag.attempted_paths, vec![missing.display().to_string()]);
        assert!(!diag.recommendations.is_empty());
    }

    #[test]
    fn reports_invalid_directory_path_without_panicking() {
        let dir = std::env::temp_dir();
        let (api, diag) = diagnose_and_load(&[dir]);
        assert!(api.is_none());
        assert!(!diag.loaded);
        assert_eq!(diag.error_kind, "invalid_path");
    }

    #[test]
    fn reports_corrupt_dll_load_failure_without_panicking() {
        let tmp = std::env::temp_dir().join(format!(
            "cinemaflow_fake_dll_{}.dll",
            std::process::id()
        ));
        std::fs::write(&tmp, b"not a valid PE binary").expect("write fake dll");

        let (api, diag) = diagnose_and_load(&[tmp.clone()]);
        let _ = std::fs::remove_file(&tmp);

        assert!(api.is_none());
        assert!(!diag.loaded);
        assert_eq!(diag.error_kind, "load_failed");
        assert!(diag.error_message.is_some());
        if cfg!(windows) {
            assert!(diag.os_error_code.is_some());
        }
    }

    #[test]
    fn reports_empty_candidate_list_without_panicking() {
        let (api, diag) = diagnose_and_load(&[]);
        assert!(api.is_none());
        assert!(!diag.loaded);
        assert_eq!(diag.error_kind, "invalid_path");
    }
}
