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
    use windows::Win32::Foundation::{CloseHandle, HWND};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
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

    /// Token elevation differs from the foreground process's token: a mismatch
    /// means UIPI will eat our input.
    pub fn foreground_is_elevated() -> bool {
        unsafe {
            let hwnd: HWND = GetForegroundWindow();
            if hwnd.0.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                // A process we cannot even open is almost always protected.
                return true;
            };
            let _ = CloseHandle(handle);
            false
        }
    }
}
