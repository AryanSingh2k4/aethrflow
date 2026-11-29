//! Focused-control introspection through UI Automation.
//!
//! The only question asked here is "is the focused control a password field?" —
//! the PLAN §5 guardrail: never inject into, and never log, a password box.
//!
//! UIA is a cross-process API: if the focused app is hung, `GetFocusedElement`
//! or a property request can block indefinitely. To keep injection latency
//! bounded, the check runs on a short-lived worker thread and the caller waits
//! at most 120 ms. On timeout the caller gets `false`; the worker is detached
//! and allowed to finish (or stay stuck) on its own. Repeated checks against a
//! permanently hung app can therefore leave more than one stuck worker — that
//! is the price of never blocking the caller, and it only happens per
//! injection, not in a loop.
//!
//! Failure always means `false`: UIA missing, COM unavailable, no focused
//! element, an unexpected variant type — all are "not a password field". That
//! is deliberately fail-open for availability, matching the rest of the
//! platform layer (degrade, never block — PLAN G3).

#[cfg(target_os = "windows")]
pub fn is_password_field() -> bool {
    imp::is_password_field()
}

#[cfg(not(target_os = "windows"))]
pub fn is_password_field() -> bool {
    false
}

#[cfg(target_os = "windows")]
mod imp {
    use std::sync::mpsc;
    use std::time::Duration;

    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, UIA_IsPasswordPropertyId,
    };

    /// Hard latency budget for the caller.
    const TIMEOUT: Duration = Duration::from_millis(120);

    pub fn is_password_field() -> bool {
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("aethr-uia-password".into())
            .spawn(move || {
                let _ = tx.send(focused_is_password());
            });

        if spawned.is_err() {
            return false;
        }

        rx.recv_timeout(TIMEOUT).unwrap_or(false)
    }

    /// Worker body. COM is initialised here (never on the caller's thread);
    /// every failure path returns `false`.
    fn focused_is_password() -> bool {
        // RPC_E_CHANGED_MODE just means another apartment (usually the Tauri
        // STA main thread) got here first. COM is usable from this thread in
        // that case — we simply must not call CoUninitialize.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let initialized = hr.is_ok();
        if !initialized && hr != RPC_E_CHANGED_MODE {
            return false;
        }

        let result = (|| -> Option<bool> {
            let automation: IUIAutomation =
                unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok()?;
            let element = unsafe { automation.GetFocusedElement() }.ok()?;
            let value =
                unsafe { element.GetCurrentPropertyValue(UIA_IsPasswordPropertyId) }.ok()?;
            bool::try_from(&value).ok()
        })()
        .unwrap_or(false);

        if initialized {
            unsafe { CoUninitialize() };
        }
        result
    }
}
