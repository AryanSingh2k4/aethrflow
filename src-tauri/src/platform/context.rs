//! Foreground context — which app is the user typing into (PLAN §5, L0).
//!
//! Only the executable path is read: no window titles, no field contents, no
//! clipboard. That is enough to pick a profile and is cheap enough to run on
//! every key press.

/// Full path of the foreground window's executable, if it can be read.
pub fn foreground_exe() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        imp::foreground_exe()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Best-effort check for "this window is elevated", used to explain why
/// injection silently did nothing instead of failing mysteriously.
pub fn foreground_is_elevated() -> bool {
    #[cfg(target_os = "windows")]
    {
        imp::foreground_is_elevated()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// True when Aethr's own settings window currently owns the foreground.
/// Re-paste from History hides Settings first so text lands in the user's app.
pub fn foreground_is_self() -> bool {
    #[cfg(target_os = "windows")]
    {
        imp::foreground_is_self()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Work area of the monitor containing the foreground application window.
/// Coordinates are physical screen pixels and may be negative.
pub fn foreground_work_area() -> Option<WorkArea> {
    #[cfg(target_os = "windows")]
    {
        imp::foreground_work_area()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[cfg(target_os = "windows")]
mod imp {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
        QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    use windows::core::PWSTR;

    pub fn foreground_exe() -> Option<String> {
        unsafe {
            let hwnd: HWND = GetForegroundWindow();
            if hwnd.0.is_null() {
                return None;
            }

            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return None;
            }

            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let res = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(handle);

            if res.is_err() {
                return None;
            }
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    pub fn foreground_work_area() -> Option<super::WorkArea> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return None;
            }
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if monitor.0.is_null() {
                return None;
            }
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return None;
            }
            Some(super::WorkArea {
                left: info.rcWork.left,
                top: info.rcWork.top,
                right: info.rcWork.right,
                bottom: info.rcWork.bottom,
            })
        }
    }

    /// `Some(true)` when this process token is elevated, `Some(false)` when it
    /// is not, and `None` when the token cannot be opened or queried.
    fn token_is_elevated(process: HANDLE) -> Option<bool> {
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(process, TOKEN_QUERY, &mut token).is_err() {
                return None;
            }

            let mut elevation = TOKEN_ELEVATION::default();
            let mut returned = 0u32;
            let res = GetTokenInformation(
                token,
                TokenElevation,
                Some(&mut elevation as *mut _ as *mut std::ffi::c_void),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut returned,
            );
            let _ = CloseHandle(token);

            res.ok().map(|_| elevation.TokenIsElevated != 0)
        }
    }

    pub fn foreground_is_self() -> bool {
        unsafe {
            let hwnd: HWND = GetForegroundWindow();
            if hwnd.0.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            pid != 0 && pid == GetCurrentProcessId()
        }
    }

    /// True when the foreground process runs at a higher integrity level than
    /// Aethr, i.e. UIPI will silently eat our synthetic input.
    ///
    /// Comparing token elevation (rather than assuming that an openable
    /// process is fine) is what actually predicts the block: an admin window
    /// and an unelevated Aethr have different tokens even though both can be
    /// opened with `PROCESS_QUERY_LIMITED_INFORMATION`.
    pub fn foreground_is_elevated() -> bool {
        unsafe {
            let hwnd: HWND = GetForegroundWindow();
            if hwnd.0.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return false;
            }

            let process = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                Ok(handle) => handle,
                // A process we cannot even open is almost always protected.
                Err(_) => return true,
            };
            let foreground = token_is_elevated(process);
            let _ = CloseHandle(process);

            let current = token_is_elevated(GetCurrentProcess());

            match (foreground, current) {
                // Only a mismatch blocks us: an elevated Aethr can type into
                // an elevated window, and two normal processes are fine.
                (Some(fg), Some(us)) => fg && !us,
                // Our own token is unreadable: fall back to the foreground's
                // elevation alone, which is the conservative reading.
                (Some(fg), None) => fg,
                // Never warn when the foreground token cannot be inspected.
                (None, _) => false,
            }
        }
    }
}
