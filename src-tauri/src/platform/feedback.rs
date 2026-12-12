//! Audible cue for the start and end of a take.
//!
//! `settings.sound` is only honoured here. The tones are the Windows system
//! sounds (a short blip), not bundled audio: no asset to ship, no extra
//! decoder, and it respects the user's sound scheme.

/// One short cue. `started` picks a lighter tone than `stopped`.
pub fn cue(started: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::Diagnostics::Debug::MessageBeep;
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONASTERISK, MB_OK};

        let sound = if started { MB_ICONASTERISK } else { MB_OK };
        let _ = unsafe { MessageBeep(sound) };
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = started;
    }
}
