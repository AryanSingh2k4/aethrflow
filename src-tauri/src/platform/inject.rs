//! Text insertion.
//!
//! Default path is `SendInput` with `KEYEVENTF_UNICODE`, per PLAN D4: it works in
//! every text field without touching the clipboard. Long text is chunked here
//! (`type_text_chunked`) so Electron/Chromium apps get a chance to settle; the
//! allocation/policy of how long is "long" stays with the caller.
//!
//! `paste_text` is the fallback for fields that swallow synthetic typing. It
//! puts the text on the clipboard, sends Ctrl+V, then restores the previous
//! clipboard *text*. Caveat: only text is saved. Images, files and other
//! non-text clipboard payloads cannot be restored and are lost — that is why
//! paste is a fallback, not the default.
//!
//! Known limits (documented in the UI, not fought in 0.1.0):
//! * elevated (admin) foreground windows — UIPI blocks the event;
//! * some games / remote-desktop surfaces ignore synthetic input;
//! * password fields must be rejected by the caller before calling here
//!   (`is_password_field`), per the §5 guardrail.

/// Tag written into `dwExtraInfo` on every event Aethr synthesises.
///
/// The push-to-talk hook ignores only events carrying this tag, so our own
/// typing can never re-trigger recording — while AutoHotkey, on-screen
/// keyboards and accessibility tools keep working. Blanket-ignoring all
/// injected input looked safer and quietly broke those users.
pub const INJECT_TAG: usize = 0x4145_5448; // "AETH"

#[cfg(target_os = "windows")]
pub fn type_text(text: &str) -> Result<(), String> {
    imp::type_text(text)
}

#[cfg(not(target_os = "windows"))]
pub fn type_text(_text: &str) -> Result<(), String> {
    Err("text injection is only implemented on Windows".into())
}

/// Clipboard-paste fallback: save the current clipboard, set ours, send Ctrl+V,
/// wait briefly, restore the previous clipboard. Restores even on failure.
///
/// Only Unicode text can be restored. Any non-text payload that was on the
/// clipboard before this call is gone afterwards.
#[cfg(target_os = "windows")]
pub fn paste_text(text: &str) -> Result<(), String> {
    imp::paste_text(text)
}

#[cfg(not(target_os = "windows"))]
pub fn paste_text(_text: &str) -> Result<(), String> {
    Err("text injection is only implemented on Windows".into())
}

/// Put the transcript on the clipboard without sending any keystrokes — the
/// safety net when injection is blocked (elevated window, UIPI, a target app
/// that refuses input). Losing a finished take is never acceptable.
#[cfg(target_os = "windows")]
pub fn copy_text(text: &str) -> Result<(), String> {
    imp::copy_text(text)
}

#[cfg(not(target_os = "windows"))]
pub fn copy_text(_text: &str) -> Result<(), String> {
    Err("the clipboard is only implemented on Windows".into())
}

/// Dispatch by mode string: `"type"` (`SendInput` typing) or `"paste"`
/// (clipboard fallback).
pub fn inject(text: &str, mode: &str) -> Result<(), String> {
    match mode {
        "type" => {
            // Long text: chunk it so Chromium/Electron apps don't drop events.
            // Short text is typed in one pass to keep the sub-100 ms feel.
            if text.chars().count() > 220 {
                type_text_chunked(text, 110, 6)
            } else {
                type_text(text)
            }
        }
        "paste" => paste_text(text),
        other => Err(format!(
            "unknown injection mode {other:?} (expected \"type\" or \"paste\")"
        )),
    }
}

/// True if the focused control is a password field.
///
/// Best effort and bounded: returns `false` (never blocks, never panics) when
/// UI Automation is unavailable, when there is no focused element, or when the
/// check does not finish within 120 ms. Callers must treat `false` as "not
/// known to be a password field", not as a guarantee.
pub fn is_password_field() -> bool {
    crate::platform::uia::is_password_field()
}

/// Chunked typing with a settle delay, for long text.
///
/// Chunks are split on `char` boundaries, so a surrogate pair is never cut in
/// half. `settle_ms` is slept after every chunk, including the last. Empty text
/// is a no-op. `chunk_chars` is clamped to at least 1.
pub fn type_text_chunked(text: &str, chunk_chars: usize, settle_ms: u64) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        imp::type_text_chunked(text, chunk_chars, settle_ms)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (chunk_chars, settle_ms);
        Err("text injection is only implemented on Windows".into())
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::INJECT_TAG;

    use std::mem::size_of;
    use std::ptr;
    use std::thread;
    use std::time::Duration;

    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
        OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
        KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_CONTROL, VK_V,
    };

    /// Clipboard managers hold the clipboard briefly; retry instead of failing.
    const CLIPBOARD_OPEN_ATTEMPTS: u32 = 10;
    const CLIPBOARD_RETRY_DELAY: Duration = Duration::from_millis(10);
    /// Time between Ctrl+V and restoring the previous clipboard. Long enough
    /// for the target to read the clipboard, short enough to stay invisible.
    const PASTE_SETTLE: Duration = Duration::from_millis(120);
    /// Sanity cap when scanning NUL-terminated clipboard text.
    const MAX_CLIPBOARD_CHARS: usize = 16 * 1024 * 1024;

    /// Type `text` at the current cursor.
    pub fn type_text(text: &str) -> Result<(), String> {
        for ch in text.chars() {
            let mut buf = [0u16; 2];
            for unit in ch.encode_utf16(&mut buf) {
                send_unicode(*unit, false)?;
                send_unicode(*unit, true)?;
            }
        }
        Ok(())
    }

    /// Chunked typing. `text.char_indices()` guarantees every slice boundary is
    /// a valid UTF-8 boundary (and therefore never inside a surrogate pair).
    pub fn type_text_chunked(text: &str, chunk_chars: usize, settle_ms: u64) -> Result<(), String> {
        if text.is_empty() {
            return Ok(());
        }

        let chunk = chunk_chars.max(1);
        let mut start = 0usize;
        let mut in_chunk = 0usize;

        for (idx, _) in text.char_indices() {
            if in_chunk == chunk {
                type_text(&text[start..idx])?;
                thread::sleep(Duration::from_millis(settle_ms));
                start = idx;
                in_chunk = 0;
            }
            in_chunk += 1;
        }

        if start < text.len() {
            type_text(&text[start..])?;
            thread::sleep(Duration::from_millis(settle_ms));
        }
        Ok(())
    }

    pub fn copy_text(text: &str) -> Result<(), String> {
        if text.is_empty() {
            return Ok(());
        }
        write_clipboard_text(text)
    }

    pub fn paste_text(text: &str) -> Result<(), String> {
        if text.is_empty() {
            return Ok(());
        }
        // Read the old text (if any) while holding the clipboard, then close it
        // before Ctrl+V so the target app can open it.
        let previous = {
            let _guard = open_clipboard()?;
            clipboard_text()
        };

        if let Err(err) = write_clipboard_text(text) {
            // The write may have emptied the clipboard before failing.
            let _ = restore_clipboard(previous.as_deref());
            return Err(err);
        }

        let send_result = send_ctrl_v();
        thread::sleep(PASTE_SETTLE);
        let restore_result = restore_clipboard(previous.as_deref());

        send_result?;
        restore_result?;
        Ok(())
    }

    fn send_unicode(unit: u16, up: bool) -> Result<(), String> {
        let mut flags: KEYBD_EVENT_FLAGS = KEYEVENTF_UNICODE;
        if up {
            flags |= KEYEVENTF_KEYUP;
        }

        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: INJECT_TAG,
                },
            },
        };

        let sent = unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
        if sent == 0 {
            return Err("SendInput was blocked — is the target window elevated?".into());
        }
        Ok(())
    }

    fn send_ctrl_v() -> Result<(), String> {
        let inputs = [
            key_input(VK_CONTROL, false),
            key_input(VK_V, false),
            key_input(VK_V, true),
            key_input(VK_CONTROL, true),
        ];

        let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
        if sent != inputs.len() as u32 {
            return Err("SendInput was blocked for Ctrl+V — is the target window elevated?".into());
        }
        Ok(())
    }

    fn key_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
        let mut flags: KEYBD_EVENT_FLAGS = KEYBD_EVENT_FLAGS(0);
        if up {
            flags |= KEYEVENTF_KEYUP;
        }

        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: INJECT_TAG,
                },
            },
        }
    }

    /// RAII close: every open path — including early returns and `?` — releases
    /// the clipboard before returning to the caller.
    struct ClipboardGuard;

    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    fn open_clipboard() -> Result<ClipboardGuard, String> {
        let mut last_error = String::from("unknown error");
        for attempt in 0..CLIPBOARD_OPEN_ATTEMPTS {
            match unsafe { OpenClipboard(None) } {
                Ok(()) => return Ok(ClipboardGuard),
                Err(err) => {
                    last_error = err.to_string();
                    if attempt + 1 < CLIPBOARD_OPEN_ATTEMPTS {
                        thread::sleep(CLIPBOARD_RETRY_DELAY);
                    }
                }
            }
        }

        Err(format!(
            "could not open the clipboard after {CLIPBOARD_OPEN_ATTEMPTS} attempts: {last_error}"
        ))
    }

    /// Read the current clipboard text. Requires the clipboard to be open.
    /// `None` covers both "no text on the clipboard" and "could not read it".
    fn clipboard_text() -> Option<String> {
        if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32) }.is_err() {
            return None;
        }

        let handle = unsafe { GetClipboardData(CF_UNICODETEXT.0 as u32) }.ok()?;
        if handle.is_invalid() {
            return None;
        }
        let hmem = HGLOBAL(handle.0);

        let ptr = unsafe { GlobalLock(hmem) } as *const u16;
        if ptr.is_null() {
            return None;
        }

        let mut len = 0usize;
        unsafe {
            while len < MAX_CLIPBOARD_CHARS && *ptr.add(len) != 0 {
                len += 1;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            let _ = GlobalUnlock(hmem);
            Some(text)
        }
    }

    /// Replace the clipboard with `text`. Opens and closes the clipboard.
    fn write_clipboard_text(text: &str) -> Result<(), String> {
        let _guard = open_clipboard()?;

        unsafe { EmptyClipboard() }
            .map_err(|err| format!("could not empty the clipboard: {err}"))?;

        let mut units: Vec<u16> = text.encode_utf16().collect();
        units.push(0); // CF_UNICODETEXT is NUL-terminated
        let bytes = units.len() * size_of::<u16>();

        let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) }
            .map_err(|err| format!("could not allocate clipboard memory: {err}"))?;

        let dst = unsafe { GlobalLock(hmem) } as *mut u16;
        if dst.is_null() {
            unsafe {
                let _ = GlobalFree(hmem);
            }
            return Err("could not lock the allocated clipboard memory".into());
        }

        unsafe {
            ptr::copy_nonoverlapping(units.as_ptr(), dst, units.len());
            // GlobalUnlock reports FALSE when the lock count reaches zero, so
            // its Result is not meaningful here.
            let _ = GlobalUnlock(hmem);
        }

        match unsafe { SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(hmem.0)) } {
            // On success the clipboard owns `hmem`; freeing it would corrupt it.
            Ok(_) => Ok(()),
            Err(err) => {
                unsafe {
                    let _ = GlobalFree(hmem);
                }
                Err(format!("could not set the clipboard text: {err}"))
            }
        }
    }

    fn clear_clipboard() -> Result<(), String> {
        let _guard = open_clipboard()?;
        unsafe { EmptyClipboard() }.map_err(|err| format!("could not empty the clipboard: {err}"))
    }

    /// Restore the previous clipboard. `Some` rewrites the text; `None` leaves
    /// the clipboard empty. Non-text payloads were never captured, so they
    /// cannot be restored.
    fn restore_clipboard(previous: Option<&str>) -> Result<(), String> {
        match previous {
            Some(text) => write_clipboard_text(text),
            None => clear_clipboard(),
        }
    }
}
