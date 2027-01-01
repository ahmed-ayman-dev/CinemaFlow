use tauri::{PhysicalSize, WebviewWindow};

/// Compute exact integer client-area bounds for the Win32 video host HWND (GUARD-04).
/// Clamps to at least `1x1` to avoid zero-sized swapchain errors during minimize/transitions.
pub fn compute_child_bounds(size: PhysicalSize<u32>) -> (i32, i32, i32, i32) {
    let w = size.width.max(1).min(i32::MAX as u32) as i32;
    let h = size.height.max(1).min(i32::MAX as u32) as i32;
    (0, 0, w, h)
}

/// Extract the native Win32 parent `HWND` integer value from a Tauri `WebviewWindow`.
#[cfg(windows)]
pub fn extract_parent_hwnd(window: &WebviewWindow) -> Result<isize, String> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let handle = window
        .window_handle()
        .map_err(|e| format!("Failed to get window handle: {e}"))?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Ok(win32.hwnd.get()),
        other => Err(format!("Expected Win32 window handle, got {other:?}")),
    }
}

#[cfg(not(windows))]
pub fn extract_parent_hwnd(_window: &WebviewWindow) -> Result<isize, String> {
    Err("Win32 video host HWND is only supported on Windows".to_string())
}

/// Borderless opaque-black Win32 companion video window (`WS_POPUP`) positioned directly
/// behind the transparent frameless Tauri WebView2 overlay window.
///
/// Using an unowned `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` popup synchronized immediately
/// below `overlay_hwnd` avoids DWM redirection occlusion caused by `WS_CHILD` windows
/// inside transparent `WS_EX_NOREDIRECTIONBITMAP` WebView2 top-level windows, while
/// keeping `libmpv`'s `d3d11-flip=yes` swapchain crisp and tear-free.
#[derive(Debug)]
pub struct VideoHostWindow {
    hwnd: isize,
    parent_hwnd: isize,
}

impl VideoHostWindow {
    pub fn hwnd(&self) -> isize {
        self.hwnd
    }

    pub fn parent_hwnd(&self) -> isize {
        self.parent_hwnd
    }

    pub fn wid_string(&self) -> String {
        self.hwnd.to_string()
    }

    #[cfg(windows)]
    pub fn attach(window: &WebviewWindow) -> Result<Self, String> {
        let overlay_hwnd = extract_parent_hwnd(window)?;
        let initial_size = window
            .inner_size()
            .unwrap_or_else(|_| PhysicalSize::new(1280, 760));
        let host = Self::create_companion_popup(overlay_hwnd, initial_size)?;
        let _ = host.sync_to_overlay();
        Ok(host)
    }

    #[cfg(not(windows))]
    pub fn attach(_window: &WebviewWindow) -> Result<Self, String> {
        Err("Win32 video host HWND is only supported on Windows".to_string())
    }

    #[cfg(windows)]
    fn create_companion_popup(
        overlay_hwnd: isize,
        initial_size: PhysicalSize<u32>,
    ) -> Result<Self, String> {
        use core::ptr::null_mut;
        use std::sync::Once;
        use windows_sys::Win32::Foundation::{GetLastError, HWND};
        use windows_sys::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, RegisterClassExW, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, WNDCLASSEXW,
            WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
            WS_VISIBLE,
        };

        static REGISTER: Once = Once::new();
        static mut REGISTER_ERROR: Option<u32> = None;

        let class_name: Vec<u16> = "CinemaFlowVideoHost\0".encode_utf16().collect();
        let window_name: Vec<u16> = "CinemaFlowVideoSurface\0".encode_utf16().collect();

        // SAFETY: `hinstance` belongs to the current executable module. Class registration
        // runs once on the UI thread before creating the companion window.
        let hinstance = unsafe { GetModuleHandleW(null_mut()) };
        REGISTER.call_once(|| unsafe {
            let wc = WNDCLASSEXW {
                cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
                lpfnWndProc: Some(video_host_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: GetStockObject(BLACK_BRUSH) as HBRUSH,
                lpszMenuName: null_mut(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: null_mut(),
            };
            let atom = RegisterClassExW(&wc);
            if atom == 0 {
                let code = GetLastError();
                if code != 1410 {
                    REGISTER_ERROR = Some(code);
                }
            }
        });

        if let Some(code) = unsafe { REGISTER_ERROR } {
            return Err(format!(
                "RegisterClassExW(CinemaFlowVideoHost) failed (Win32 error {code})"
            ));
        }

        let (sx, sy, w, h) = client_rect_on_screen(overlay_hwnd)
            .unwrap_or_else(|| {
                let (x, y, cw, ch) = compute_child_bounds(initial_size);
                (x, y, cw, ch)
            });

        let ex_style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let style = WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;

        // SAFETY: Unowned companion popup (`hWndParent = null`) so Windows allows placing it
        // directly BELOW `overlay_hwnd` in global Z-order (owned windows are forced above owners).
        let video_hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name.as_ptr(),
                window_name.as_ptr(),
                style,
                sx,
                sy,
                w,
                h,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            )
        };

        if video_hwnd.is_null() {
            let code = unsafe { GetLastError() };
            return Err(format!(
                "CreateWindowExW(CinemaFlowVideoHost) failed (Win32 error {code})"
            ));
        }

        let host = Self {
            hwnd: video_hwnd as isize,
            parent_hwnd: overlay_hwnd,
        };
        let _ = host.place_behind_overlay(sx, sy, w, h, overlay_hwnd as HWND);
        Ok(host)
    }

    /// Synchronize exact screen-space integer bounds and Z-order directly behind `overlay_hwnd`.
    #[cfg(windows)]
    pub fn sync_to_overlay(&self) -> Result<(), String> {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindow, ShowWindow, SW_HIDE};

        let video_hwnd = self.hwnd as HWND;
        let overlay_hwnd = self.parent_hwnd as HWND;
        if unsafe { IsWindow(video_hwnd) } == 0 || unsafe { IsWindow(overlay_hwnd) } == 0 {
            return Err("Video host or overlay HWND is no longer valid".to_string());
        }

        if unsafe { IsIconic(overlay_hwnd) } != 0 {
            unsafe {
                ShowWindow(video_hwnd, SW_HIDE);
            }
            return Ok(());
        }

        if let Some((sx, sy, w, h)) = client_rect_on_screen(self.parent_hwnd) {
            self.place_behind_overlay(sx, sy, w, h, overlay_hwnd)
        } else {
            Ok(())
        }
    }

    /// Update bounds using exact integer `PhysicalSize` coordinates (GUARD-04).
    #[cfg(windows)]
    pub fn sync_bounds(&self, physical_size: PhysicalSize<u32>) -> Result<(), String> {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindow, ShowWindow, SW_HIDE};

        let video_hwnd = self.hwnd as HWND;
        let overlay_hwnd = self.parent_hwnd as HWND;
        if unsafe { IsWindow(video_hwnd) } == 0 || unsafe { IsWindow(overlay_hwnd) } == 0 {
            return Err("Video host or overlay HWND is no longer valid".to_string());
        }

        if unsafe { IsIconic(overlay_hwnd) } != 0 {
            unsafe {
                ShowWindow(video_hwnd, SW_HIDE);
            }
            return Ok(());
        }

        let (sx, sy) = client_origin_on_screen(self.parent_hwnd).unwrap_or((0, 0));
        let (_, _, w, h) = compute_child_bounds(physical_size);
        self.place_behind_overlay(sx, sy, w, h, overlay_hwnd)
    }

    #[cfg(windows)]
    fn place_behind_overlay(
        &self,
        sx: i32,
        sy: i32,
        w: i32,
        h: i32,
        overlay_hwnd: windows_sys::Win32::Foundation::HWND,
    ) -> Result<(), String> {
        use windows_sys::Win32::Foundation::{GetLastError, HWND};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST,
            SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, WS_EX_TOPMOST,
        };

        let video_hwnd = self.hwnd as HWND;

        // Match topmost band when overlay enters or exits PiP Always-on-Top mode.
        let overlay_topmost =
            (unsafe { GetWindowLongPtrW(overlay_hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST) != 0;
        let video_topmost =
            (unsafe { GetWindowLongPtrW(video_hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST) != 0;
        if overlay_topmost && !video_topmost {
            unsafe {
                SetWindowPos(
                    video_hwnd,
                    HWND_TOPMOST,
                    sx,
                    sy,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                );
            }
        } else if !overlay_topmost && video_topmost {
            unsafe {
                SetWindowPos(
                    video_hwnd,
                    HWND_NOTOPMOST,
                    sx,
                    sy,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                );
            }
        }

        // Insert video_hwnd immediately BELOW overlay_hwnd in Z-order.
        let ok = unsafe {
            SetWindowPos(
                video_hwnd,
                overlay_hwnd,
                sx,
                sy,
                w,
                h,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
            )
        };
        unsafe {
            ShowWindow(video_hwnd, SW_SHOWNOACTIVATE);
        }

        if ok == 0 {
            let code = unsafe { GetLastError() };
            Err(format!(
                "SetWindowPos(CinemaFlowVideoHost) failed (Win32 error {code})"
            ))
        } else {
            Ok(())
        }
    }

    #[cfg(not(windows))]
    pub fn sync_to_overlay(&self) -> Result<(), String> {
        Ok(())
    }

    #[cfg(not(windows))]
    pub fn sync_bounds(&self, _physical_size: PhysicalSize<u32>) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(windows)]
fn client_origin_on_screen(hwnd: isize) -> Option<(i32, i32)> {
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;

    let mut pt = POINT { x: 0, y: 0 };
    if unsafe { ClientToScreen(hwnd as HWND, &mut pt) } != 0 {
        Some((pt.x, pt.y))
    } else {
        None
    }
}

#[cfg(windows)]
fn client_rect_on_screen(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetClientRect(hwnd as HWND, &mut rect) } == 0 {
        return None;
    }
    let (sx, sy) = client_origin_on_screen(hwnd)?;
    let w = (rect.right - rect.left).max(1);
    let h = (rect.bottom - rect.top).max(1);
    Some((sx, sy, w, h))
}

impl Drop for VideoHostWindow {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::Foundation::HWND;
            use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, IsWindow};

            let hwnd = self.hwnd as HWND;
            if !hwnd.is_null() && IsWindow(hwnd) != 0 {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

#[cfg(windows)]
unsafe extern "system" fn video_host_wnd_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, EndPaint, FillRect, GetStockObject, BLACK_BRUSH, HBRUSH, PAINTSTRUCT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, GetClientRect, WM_ERASEBKGND, WM_PAINT,
    };

    match msg {
        WM_ERASEBKGND => {
            let hdc = wparam as windows_sys::Win32::Graphics::Gdi::HDC;
            let mut rect = windows_sys::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetClientRect(hwnd, &mut rect) != 0 {
                FillRect(hdc, &rect, GetStockObject(BLACK_BRUSH) as HBRUSH);
            }
            1
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = core::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            FillRect(hdc, &ps.rcPaint, GetStockObject(BLACK_BRUSH) as HBRUSH);
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_child_bounds_preserves_exact_physical_integers() {
        assert_eq!(
            compute_child_bounds(PhysicalSize::new(1919, 1079)),
            (0, 0, 1919, 1079)
        );
        assert_eq!(
            compute_child_bounds(PhysicalSize::new(3840, 2160)),
            (0, 0, 3840, 2160)
        );
    }

    #[test]
    fn compute_child_bounds_clamps_zero_dimensions_to_one() {
        assert_eq!(
            compute_child_bounds(PhysicalSize::new(0, 0)),
            (0, 0, 1, 1)
        );
    }
}
