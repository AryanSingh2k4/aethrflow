//! Push-to-talk global hook and the shared hotkey event channel.
//!
//! The *toggle* hotkey is owned by [`crate::hotkeys::HotkeyController`], which
//! keeps a `RegisterHotKey` registration alive and can change it at runtime.
//! This module keeps what that controller cannot do: a low-level keyboard hook,
//! because modifier keys and key-up events are invisible to `RegisterHotKey`.
//!
//! The watched key is configurable at runtime ([`configure_ptt`]) and can be
//! disabled entirely, so only the active trigger mode listens. Hooks are
//! flagged by some endpoint-security products; the setting is documented
//! in-app for that reason (PLAN D5).

use std::sync::mpsc::Sender;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyEvent {
    Toggle,
    PasteLast,
    PushDown(std::time::Instant),
    PushUp(std::time::Instant),
    RegistrationFailed(String),
}

/// Global Ctrl+Alt+V: re-insert the newest dictation.
pub fn spawn_paste_last_listener(tx: Sender<HotkeyEvent>) {
    #[cfg(target_os = "windows")]
    imp::spawn_paste_last(tx);

    #[cfg(not(target_os = "windows"))]
    {
        let _ = tx;
    }
}

pub fn spawn_push_to_talk_listener(tx: Sender<HotkeyEvent>) {
    #[cfg(target_os = "windows")]
    imp::spawn_ptt(tx);

    #[cfg(not(target_os = "windows"))]
    {
        let _ = tx;
    }
}

/// Choose the push-to-talk key and whether the hook should react at all.
pub fn configure_ptt(vk: u32, enabled: bool) {
    #[cfg(target_os = "windows")]
    imp::configure(vk, enabled);

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (vk, enabled);
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::Arc;

    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, KBDLLHOOKSTRUCT, MSG, SetWindowsHookExW, UnhookWindowsHookEx,
        HC_ACTION, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    /// Global Ctrl+Alt+V re-pastes the last dictation. It lives on its own
    /// thread and message loop so it never competes with the Caps Lock hook.
    pub fn spawn_paste_last(tx: Sender<HotkeyEvent>) {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
        };
        use windows::Win32::UI::WindowsAndMessaging::WM_HOTKEY;

        const PASTE_LAST_ID: i32 = 0xA38;
        // MOD_ALT = 1, MOD_CONTROL = 2, key "V" = 0x56.
        const MOD_ALT_CONTROL: u32 = 0x0001 | 0x0002;

        std::thread::spawn(move || unsafe {
            let hwnd = HWND(std::ptr::null_mut());
            if RegisterHotKey(
                hwnd,
                PASTE_LAST_ID,
                HOT_KEY_MODIFIERS(MOD_ALT_CONTROL),
                0x56,
            )
            .is_err()
            {
                let _ = tx.send(HotkeyEvent::RegistrationFailed(
                    "Ctrl+Alt+V is already taken by another app — paste last dictation is off"
                        .into(),
                ));
                return;
            }

            let mut msg = MSG::default();
            loop {
                let r = GetMessageW(&mut msg, hwnd, 0, 0);
                if r.0 <= 0 {
                    break;
                }
                if msg.message == WM_HOTKEY && msg.wParam.0 as i32 == PASTE_LAST_ID {
                    if tx.send(HotkeyEvent::PasteLast).is_err() {
                        break;
                    }
                }
            }

            let _ = UnregisterHotKey(hwnd, PASTE_LAST_ID);
        });
    }

    struct HookCtx {
        tx: Sender<HotkeyEvent>,
    }

    /// One hook exists per process, and the hook procedure is a bare `extern fn`
    /// with no user-data pointer on Windows, so it reaches state through these.
    static mut HOOK_CTX: Option<Arc<HookCtx>> = None;
    static PTT_VK: AtomicU32 = AtomicU32::new(0xA3); // Right Ctrl
    static PTT_ENABLED: AtomicBool = AtomicBool::new(false);
    static PTT_HOLDING: AtomicBool = AtomicBool::new(false);
    static PTT_TX: OnceLock<Sender<HotkeyEvent>> = OnceLock::new();

    pub(super) fn configure(vk: u32, enabled: bool) {
        // If settings change while the trigger key is held, synthesize its
        // release before changing modes. Otherwise the next press can be
        // mistaken for auto-repeat and the gesture state remains stuck.
        PTT_ENABLED.store(false, Ordering::SeqCst);
        if PTT_HOLDING.swap(false, Ordering::SeqCst) {
            if let Some(tx) = PTT_TX.get() {
                let _ = tx.send(HotkeyEvent::PushUp(std::time::Instant::now()));
            }
        }
        PTT_VK.store(vk, Ordering::SeqCst);
        PTT_ENABLED.store(enabled, Ordering::SeqCst);
    }

    pub fn spawn_ptt(tx: Sender<HotkeyEvent>) {
        let report = tx.clone();
        let _ = PTT_TX.set(tx.clone());
        let ctx = Arc::new(HookCtx {
            tx,
        });

        std::thread::spawn(move || unsafe {
            HOOK_CTX = Some(ctx);

            let hook = match SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(hook_proc),
                HINSTANCE(std::ptr::null_mut()),
                0,
            ) {
                Ok(h) => {
                    h
                }
                Err(_) => {
                    // Silence here would look exactly like "push-to-talk does
                    // nothing": say why instead of failing quietly.
                    let _ = report.send(HotkeyEvent::RegistrationFailed(
                        "push-to-talk is blocked — Windows or security software refused the keyboard hook"
                            .into(),
                    ));
                    return;
                }
            };

            let mut msg = MSG::default();
            loop {
                let r = GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0);
                if r.0 <= 0 {
                    break;
                }
            }

            let _ = UnhookWindowsHookEx(hook);
        });
    }

    unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code != HC_ACTION as i32 || !PTT_ENABLED.load(Ordering::SeqCst) {
            return CallNextHookEx(None, code, wparam, lparam);
        }

        let Some(ctx) = (*(&raw const HOOK_CTX)).as_ref() else {
            return CallNextHookEx(None, code, wparam, lparam);
        };

        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);

        // Never react to our own SendInput (typing the transcript would
        // otherwise look like the user holding the key again). Only events we
        // tagged are ignored; other tools' synthetic input still works.
        if kb.dwExtraInfo == crate::platform::inject::INJECT_TAG {
            return CallNextHookEx(None, code, wparam, lparam);
        }

        if kb.vkCode == PTT_VK.load(Ordering::SeqCst) {
            let msg = wparam.0 as u32;
            // Alt and F10 arrive as WM_SYSKEY*, everything else as WM_KEY*.
            // Handling only WM_KEYDOWN is why a push-to-talk bound to Alt
            // could never start a recording.
            let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

            // Ignore auto-repeat: only edge transitions matter, and a missed
            // key-up must not wedge the app in "recording".
            if down && !PTT_HOLDING.swap(true, Ordering::SeqCst) {
                let _ = ctx
                    .tx
                    .send(HotkeyEvent::PushDown(std::time::Instant::now()));
            } else if up && PTT_HOLDING.swap(false, Ordering::SeqCst) {
                let _ = ctx
                    .tx
                    .send(HotkeyEvent::PushUp(std::time::Instant::now()));
            }

            // Caps Lock is a trigger here, not a modifier. Swallow it so the
            // caps state never flips while Aethr owns the key.
            if kb.vkCode == 0x14 {
                return LRESULT(1);
            }
        }

        CallNextHookEx(None, code, wparam, lparam)
    }
}
