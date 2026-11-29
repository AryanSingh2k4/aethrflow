//! Runtime-rebindable global hotkey controller.
//!
//! [`crate::platform::hotkey::spawn_toggle_listener`] registers its key once and
//! then parks in `GetMessageW`, so the registration cannot be changed without
//! restarting the app. [`HotkeyController`] owns the same kind of message-loop
//! thread but keeps a handle to it and wakes it with a **thread message**
//! (`PostThreadMessageW`). A channel alone would not work: `GetMessageW` blocks,
//! so a queued channel value would only be noticed after the next hotkey press.
//!
//! The legacy listener is intentionally untouched so existing callers keep
//! working.
//!
//! Wired into `lib.rs` in a follow-up; keep the public surface quiet until then.
#![allow(dead_code)]

use std::sync::mpsc::Sender;

use crate::platform::hotkey::HotkeyEvent;

/// Message posted to the toggle thread to ask it to apply a new binding.
#[cfg(target_os = "windows")]
const CMD_REBIND: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;

/// How long `rebind` waits for the thread to confirm/refuse the new key.
#[cfg(target_os = "windows")]
const REBIND_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// Requested and last-known-good bindings for the toggle key.
///
/// Deliberately free of Win32 types so the state machine can be exercised in a
/// headless test. `reply` is the one-shot acknowledgement used by `rebind`; a
/// pre-start request has no waiter, so its sender is simply dropped later.
#[derive(Debug, Default)]
struct PendingBind {
    /// The combination currently registered (last one that succeeded).
    applied: Option<(u32, u32)>,
    /// A combination requested but not yet applied by the thread.
    pending: Option<(u32, u32)>,
    /// Waiter for the in-flight request, if any.
    reply: Option<Sender<Result<(), String>>>,
}

impl PendingBind {
    fn new(initial: (u32, u32)) -> Self {
        Self {
            applied: Some(initial),
            pending: None,
            reply: None,
        }
    }

    /// Queue a new combination, replacing any request that has not been applied.
    fn set(&mut self, mods: u32, vk: u32) {
        self.pending = Some((mods, vk));
    }

    /// Take the queued combination, leaving the applied one untouched.
    fn take(&mut self) -> Option<(u32, u32)> {
        self.pending.take()
    }

    fn applied(&self) -> Option<(u32, u32)> {
        self.applied
    }

    /// Remember a combination that registered successfully.
    fn commit(&mut self, mods: u32, vk: u32) {
        self.applied = Some((mods, vk));
        self.pending = None;
    }

    fn clear_applied(&mut self) {
        self.applied = None;
    }

    /// Called after a failed registration: drop the request and return the
    /// last-known-good combination so the thread can put it back.
    fn restore_on_failure(&mut self) -> Option<(u32, u32)> {
        self.pending = None;
        self.applied
    }

    fn set_reply(&mut self, reply: Sender<Result<(), String>>) {
        self.reply = Some(reply);
    }

    fn take_reply(&mut self) -> Option<Sender<Result<(), String>>> {
        self.reply.take()
    }

    /// Withdraw a request that was never delivered to the thread.
    fn cancel_pending(&mut self) {
        self.pending = None;
        self.reply = None;
    }
}

#[cfg(target_os = "windows")]
pub struct HotkeyController {
    thread: Option<std::thread::JoinHandle<()>>,
    pending: std::sync::Arc<std::sync::Mutex<PendingBind>>,
    /// Serialises `rebind` callers so their reply channels cannot be crossed.
    rebind_lock: std::sync::Mutex<()>,
    shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Kept so a same-thread rebind (and a failed spawn) can still notify the app.
    events: Sender<HotkeyEvent>,
}

#[cfg(target_os = "windows")]
impl HotkeyController {
    /// Starts the toggle thread. `initial` is applied immediately.
    pub fn spawn(initial: (u32, u32), tx: Sender<HotkeyEvent>) -> Self {
        let pending = std::sync::Arc::new(std::sync::Mutex::new(PendingBind::new(initial)));
        let shutdown = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

        let worker_tx = tx.clone();
        let worker_pending = std::sync::Arc::clone(&pending);
        let worker_shutdown = std::sync::Arc::clone(&shutdown);
        let thread = std::thread::Builder::new()
            .name("aethr-toggle-hotkey".into())
            .spawn(move || imp::run(worker_pending, worker_shutdown, worker_tx))
            .ok();

        if thread.is_none() {
            let _ = tx.send(HotkeyEvent::RegistrationFailed(
                "could not start the global hotkey thread".into(),
            ));
        }

        Self {
            thread,
            pending,
            rebind_lock: std::sync::Mutex::new(()),
            shutdown,
            events: tx,
        }
    }

    /// Change the toggle combination at runtime. Safe to call from any thread.
    ///
    /// Returns `Err` if the thread is gone, the message could not be delivered,
    /// or the thread reports that the combination is already taken. In the
    /// last case the previous working combination is restored first.
    pub fn rebind(&self, mods: u32, vk: u32) -> Result<(), String> {
        let Some(handle) = self.thread.as_ref() else {
            return Err("global hotkey thread is not running".into());
        };
        if handle.is_finished() {
            return Err("global hotkey thread has stopped".into());
        }

        let _serial = imp::lock(&self.rebind_lock);
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();

        {
            let mut pending = imp::lock(&self.pending);
            pending.set(mods, vk);
            pending.set_reply(reply_tx);
        }

        let thread_id = imp::thread_id();
        if thread_id == 0 {
            // The worker publishes its id a few instructions after spawn. Wait
            // for it briefly instead of assuming it will apply our request:
            // startup may already have run `apply_initial`, in which case a
            // queued request would never be delivered.
            let mut waited = 0u32;
            let mut id = 0u32;
            while waited < 100 {
                std::thread::sleep(std::time::Duration::from_millis(5));
                waited += 1;
                id = imp::thread_id();
                if id != 0 {
                    break;
                }
            }
            if id == 0 {
                imp::lock(&self.pending).cancel_pending();
                return Err("global hotkey thread did not start".into());
            }
            if !imp::post_rebind(id) {
                imp::lock(&self.pending).cancel_pending();
                return Err("global hotkey thread is not accepting messages".into());
            }
            return match reply_rx.recv_timeout(REBIND_TIMEOUT) {
                Ok(result) => result,
                Err(_) => {
                    imp::lock(&self.pending).cancel_pending();
                    Err("global hotkey thread did not confirm the rebind".into())
                }
            };
        }

        // Calling from the message-loop thread cannot wait on itself; apply the
        // request inline instead. This also avoids a guaranteed timeout.
        if imp::current_thread_id() == thread_id {
            unsafe {
                imp::apply_pending(
                    windows::Win32::Foundation::HWND(std::ptr::null_mut()),
                    &self.pending,
                    &self.events,
                );
            }
            return reply_rx
                .recv_timeout(REBIND_TIMEOUT)
                .unwrap_or_else(|_| Err("global hotkey thread did not confirm the rebind".into()));
        }

        if !imp::post_rebind(thread_id) {
            // Nothing consumed the request, so withdraw it rather than letting a
            // later message apply a binding the caller was told had failed.
            imp::lock(&self.pending).cancel_pending();
            return Err("global hotkey thread is not accepting messages".into());
        }

        match reply_rx.recv_timeout(REBIND_TIMEOUT) {
            Ok(result) => result,
            Err(_) => {
                // If it is still queued, withdraw it. If the thread already took
                // it the registration may still complete, but the caller should
                // not hang indefinitely.
                imp::lock(&self.pending).cancel_pending();
                Err("global hotkey thread did not confirm the rebind".into())
            }
        }
    }

    /// Turn the toggle hotkey off (push-to-talk mode). Uses the `(0, 0)`
    /// sentinel, which validation guarantees can never be a real binding.
    pub fn disable(&self) -> Result<(), String> {
        self.rebind(0, 0)
    }
}

#[cfg(target_os = "windows")]
impl Drop for HotkeyController {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering;

        self.shutdown.store(true, Ordering::SeqCst);

        // Only signal when this controller actually started a thread. The id is
        // process-global (a process has one toggle key), so a failed spawn must
        // not post WM_QUIT to somebody else's loop.
        if let Some(handle) = self.thread.as_ref() {
            if !handle.is_finished() {
                let thread_id = imp::thread_id();
                if thread_id != 0 {
                    imp::post_quit(thread_id);
                }
            }
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub struct HotkeyController {
    // Keep the sender alive so the event channel has the same lifetime it has
    // on Windows, even though nothing can be registered here.
    events: Sender<HotkeyEvent>,
}

#[cfg(not(target_os = "windows"))]
impl HotkeyController {
    pub fn spawn(initial: (u32, u32), tx: Sender<HotkeyEvent>) -> Self {
        let _ = initial;
        Self { events: tx }
    }

    pub fn rebind(&self, _mods: u32, _vk: u32) -> Result<(), String> {
        let _ = &self.events;
        Err("global hotkeys are only supported on Windows".into())
    }

    pub fn disable(&self) -> Result<(), String> {
        Err("global hotkeys are only supported on Windows".into())
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex, MutexGuard};
    use std::time::Duration;

    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_HOTKEY, WM_QUIT,
    };

    /// Same id as the legacy listener; a process owns one toggle key.
    const HOTKEY_ID: i32 = 0xA37;

    const TAKEN: &str = "that key combination is already taken";
    const TAKEN_RESTORED: &str = "that key combination is already taken; previous hotkey kept";

    /// The toggle thread's id, published by `run` once it starts.
    ///
    /// Process-global by necessity: `PostThreadMessageW` targets a thread id,
    /// and the app has exactly one toggle hotkey. A second controller would
    /// overwrite this; callers should keep a single `HotkeyController` alive.
    static TOGGLE_THREAD_ID: AtomicU32 = AtomicU32::new(0);

    pub(super) fn thread_id() -> u32 {
        TOGGLE_THREAD_ID.load(Ordering::SeqCst)
    }

    pub(super) fn current_thread_id() -> u32 {
        // SAFETY: no preconditions; returns the calling thread's id.
        unsafe { GetCurrentThreadId() }
    }

    pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Post the rebind command. Windows refuses thread messages until the
    /// target has created its message queue, so retry briefly to cover the
    /// startup window; never panic.
    pub(super) fn post_rebind(thread_id: u32) -> bool {
        for _ in 0..100 {
            // SAFETY: thread_id came from GetCurrentThreadId in our worker.
            if unsafe { PostThreadMessageW(thread_id, CMD_REBIND, WPARAM(0), LPARAM(0)) }.is_ok() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    pub(super) fn post_quit(thread_id: u32) {
        // Retry for the same reason as `post_rebind`; the queue normally exists
        // already because `run` creates it before publishing the thread id.
        for _ in 0..40 {
            // The worker clears the id as it exits; stop retrying a dead id.
            if TOGGLE_THREAD_ID.load(Ordering::SeqCst) != thread_id {
                return;
            }
            // SAFETY: harmless if the thread has already exited; errors are ignored.
            if unsafe { PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub(super) fn run(
        pending: Arc<Mutex<PendingBind>>,
        shutdown: Arc<AtomicBool>,
        tx: Sender<HotkeyEvent>,
    ) {
        let hwnd = HWND(std::ptr::null_mut());
        let mut msg = MSG::default();

        // Create this thread's message queue *before* publishing the id. Then a
        // rebind (or Drop) that observes a non-zero id can always post to us;
        // otherwise it could race queue creation and lose the wake-up.
        // SAFETY: `msg` is valid and no window handle is involved.
        let _ = unsafe { PeekMessageW(&mut msg, hwnd, 0, 0, PM_NOREMOVE) };

        let thread_id = current_thread_id();
        TOGGLE_THREAD_ID.store(thread_id, Ordering::SeqCst);

        // Drop may have raced us before the id was published. `Drop` stores
        // `shutdown` before reading the id, so one of the two observes the other.
        if shutdown.load(Ordering::SeqCst) {
            let _ = TOGGLE_THREAD_ID.compare_exchange(
                thread_id,
                0,
                Ordering::SeqCst,
                Ordering::SeqCst,
            );
            return;
        }

        // Apply the initial binding (or a pre-start rebind) once, before parking.
        unsafe { apply_initial(hwnd, &pending, &tx) };

        // `Drop` sets `shutdown` before it posts WM_QUIT. Either the post is
        // delivered (GetMessage returns 0) or this check sees it, but not both
        // are needed for a clean exit.
        if shutdown.load(Ordering::SeqCst) {
            let _ = unsafe { UnregisterHotKey(hwnd, HOTKEY_ID) };
            let _ = TOGGLE_THREAD_ID.compare_exchange(
                thread_id,
                0,
                Ordering::SeqCst,
                Ordering::SeqCst,
            );
            return;
        }

        loop {
            // SAFETY: `msg` is valid for the duration of the call; a null HWND
            // retrieves both window and thread messages for this thread.
            let result = unsafe { GetMessageW(&mut msg, hwnd, 0, 0) };
            if result.0 <= 0 {
                break;
            }

            match msg.message {
                WM_HOTKEY => {
                    if tx.send(HotkeyEvent::Toggle).is_err() {
                        break;
                    }
                }
                CMD_REBIND => unsafe { apply_pending(hwnd, &pending, &tx) },
                _ => {}
            }
        }

        // SAFETY: unregistering on the thread that registered the key.
        let _ = unsafe { UnregisterHotKey(hwnd, HOTKEY_ID) };
        let _ =
            TOGGLE_THREAD_ID.compare_exchange(thread_id, 0, Ordering::SeqCst, Ordering::SeqCst);
    }

    /// Register the initial/pending combination on startup. There is no previous
    /// key to restore yet, so a failure simply leaves the app without a toggle
    /// and reports it through the existing event channel.
    unsafe fn apply_initial(hwnd: HWND, pending: &Mutex<PendingBind>, tx: &Sender<HotkeyEvent>) {
        let (target, reply) = {
            let mut state = lock(pending);
            let target = state.take().or_else(|| state.applied());
            (target, state.take_reply())
        };

        let Some((mods, vk)) = target else {
            if let Some(reply) = reply {
                let _ = reply.send(Ok(()));
            }
            return;
        };

        // (0, 0) means "no toggle hotkey" — the startup state before settings
        // are applied, and the push-to-talk state. Never register it.
        if mods == 0 && vk == 0 {
            let _ = UnregisterHotKey(hwnd, HOTKEY_ID);
            lock(pending).clear_applied();
            if let Some(reply) = reply {
                let _ = reply.send(Ok(()));
            }
            return;
        }

        if RegisterHotKey(hwnd, HOTKEY_ID, HOT_KEY_MODIFIERS(mods), vk).is_ok() {
            lock(pending).commit(mods, vk);
            if let Some(reply) = reply {
                let _ = reply.send(Ok(()));
            }
        } else {
            {
                let mut state = lock(pending);
                state.cancel_pending();
                state.clear_applied();
            }
            if let Some(reply) = reply {
                let _ = reply.send(Err(TAKEN.into()));
            }
            let _ = tx.send(HotkeyEvent::RegistrationFailed(TAKEN.into()));
        }
    }

    /// Apply the newest queued combination, restoring the previous one if the
    /// new key is taken. Called from the message loop after `CMD_REBIND`.
    pub(super) unsafe fn apply_pending(
        hwnd: HWND,
        pending: &Mutex<PendingBind>,
        tx: &Sender<HotkeyEvent>,
    ) {
        let (target, previous, reply) = {
            let mut state = lock(pending);
            (state.take(), state.applied(), state.take_reply())
        };

        let Some((mods, vk)) = target else {
            if let Some(reply) = reply {
                let _ = reply.send(Ok(()));
            }
            return;
        };

        // `(0, 0)` is the "turn the toggle off" sentinel, used when the user
        // switches to push-to-talk. It is never a real binding: validation
        // rejects a modifier-less hotkey before it reaches this thread.
        if mods == 0 && vk == 0 {
            let _ = UnregisterHotKey(hwnd, HOTKEY_ID);
            lock(pending).clear_applied();
            if let Some(reply) = reply {
                let _ = reply.send(Ok(()));
            }
            return;
        }

        // The hotkey id is owned by this thread; drop the old binding first.
        let _ = UnregisterHotKey(hwnd, HOTKEY_ID);

        if RegisterHotKey(hwnd, HOTKEY_ID, HOT_KEY_MODIFIERS(mods), vk).is_ok() {
            lock(pending).commit(mods, vk);
            if let Some(reply) = reply {
                let _ = reply.send(Ok(()));
            }
            return;
        }

        // Failed: put the last working combination back so the user still has
        // a usable key, and report why the change was refused.
        let restore = lock(pending).restore_on_failure();
        let mut restored = false;
        if let Some((prev_mods, prev_vk)) = restore.or(previous) {
            if RegisterHotKey(hwnd, HOTKEY_ID, HOT_KEY_MODIFIERS(prev_mods), prev_vk).is_ok() {
                restored = true;
            }
        }
        if !restored {
            // Even the old key could not be restored; do not claim it is active.
            lock(pending).clear_applied();
        }

        let message = if restored { TAKEN_RESTORED } else { TAKEN };
        if let Some(reply) = reply {
            let _ = reply.send(Err(message.into()));
        }
        let _ = tx.send(HotkeyEvent::RegistrationFailed(message.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_bind_takes_the_queued_request() {
        let mut state = PendingBind::new((0x0002, 0x20));

        state.set(0x0004, 0x41);
        assert_eq!(state.take(), Some((0x0004, 0x41)));
        assert_eq!(state.take(), None);
        // Taking a request does not disturb the active binding.
        assert_eq!(state.applied(), Some((0x0002, 0x20)));
    }

    #[test]
    fn restore_on_failure_keeps_the_previous_binding() {
        let mut state = PendingBind::new((0x0002, 0x20));
        state.set(0x0008, 0x42);

        assert_eq!(state.restore_on_failure(), Some((0x0002, 0x20)));
        assert_eq!(state.take(), None);
        assert_eq!(state.applied(), Some((0x0002, 0x20)));
    }

    #[test]
    fn commit_replaces_the_previous_binding() {
        let mut state = PendingBind::new((0x0002, 0x20));
        state.set(0x0004, 0x41);
        state.commit(0x0004, 0x41);

        assert_eq!(state.applied(), Some((0x0004, 0x41)));
        assert_eq!(state.take(), None);
    }

    #[test]
    fn cancelling_a_request_leaves_the_binding_alone() {
        let mut state = PendingBind::new((0x0002, 0x20));
        state.set(0x0004, 0x41);
        state.cancel_pending();

        assert_eq!(state.take(), None);
        assert_eq!(state.applied(), Some((0x0002, 0x20)));
    }

    #[cfg(target_os = "windows")]
    fn never_started() -> HotkeyController {
        HotkeyController {
            thread: None,
            pending: std::sync::Arc::new(std::sync::Mutex::new(PendingBind::new((0, 0)))),
            rebind_lock: std::sync::Mutex::new(()),
            shutdown: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            events: std::sync::mpsc::channel().0,
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn dropping_a_never_started_controller_does_not_panic() {
        drop(never_started());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn rebinding_a_never_started_controller_reports_a_stopped_thread() {
        let controller = never_started();
        assert!(controller.rebind(0x0002, 0x20).is_err());
    }
}
