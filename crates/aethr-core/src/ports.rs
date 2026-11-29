//! Platform ports: the contracts `src-tauri` implements for audio, ASR,
//! injection and hotkeys.
//!
//! The domain layer never touches Win32, COM, audio devices or model files.
//! It declares what it needs; the platform layer supplies it.
//!
//! # Failure policy — G3: degrade, never block
//!
//! A user who presses the hotkey and says something must always get text if
//! *any* path can deliver it. Implementations of these traits must therefore:
//!
//! * return a typed error instead of panicking, hanging, or aborting the app;
//! * leave the system recoverable after a failure (release the mic, close the
//!   clipboard, unhook the keyboard, never leave a half-injected paste);
//! * fall back wherever a fallback exists — an ASR failure can still surface
//!   the raw audio for retry, a typing failure can retry in paste mode, a
//!   failed hotkey install can fall back to toggle via `RegisterHotKey`;
//! * never log transcript text, and never inject into a password field.
//!
//! Errors are user-facing strings at the platform boundary. They must not
//! contain audio samples, clipboard contents or file paths the user cannot act
//! on.

use crate::settings::{Hotkey, InjectionMode};

/// Microphone capture. The caller owns resampling; implementations deliver
/// 16 kHz mono `f32` samples in `-1.0..=1.0`.
pub trait AudioSource {
    /// Open the device and begin buffering. Must be idempotent-safe: calling
    /// `start` twice should not open two streams.
    fn start(&mut self) -> Result<(), AudioError>;

    /// Stop capture and return everything buffered for this utterance.
    ///
    /// Partial audio is better than no text: return what was captured even if
    /// the device disappeared mid-recording, and only error when nothing at
    /// all is available.
    fn stop(&mut self) -> Result<Vec<f32>, AudioError>;
}

/// Speech-to-text. Implementations are local-only (G4) and synchronous from
/// the core's perspective; the platform layer may block this thread.
pub trait AsrEngine {
    /// Transcribe 16 kHz mono PCM. Must never invent words (G1) and must
    /// return an error rather than an empty string when the model cannot run.
    fn transcribe(&mut self, pcm_16k: &[f32]) -> Result<String, AsrError>;
}

/// Delivers text to the foreground application.
pub trait Injector {
    /// Type or paste `text` at the current caret.
    ///
    /// Implementations must refuse (and report [`InjectError::PasswordField`])
    /// when the target is a password input, and must restore the clipboard
    /// after paste mode.
    fn inject(&mut self, text: &str, mode: InjectionMode) -> Result<(), InjectError>;

    /// Whether the focused control is a password field (UIA `IsPassword`).
    ///
    /// Checked before every injection and before history is written. When the
    /// check itself fails, fail closed: treat the target as a password field.
    fn target_is_password(&self) -> bool;
}

/// Installs (and re-installs) the global hotkey.
pub trait HotkeySource {
    /// Replace any existing binding with `hk`.
    ///
    /// A conflict (`RegisterHotKey` already taken, hook rejected by EDR) is a
    /// normal, reportable condition — not a panic. The caller keeps the old
    /// binding or asks the user to choose another key.
    fn install(&mut self, hk: &Hotkey) -> Result<(), HotkeyError>;
}

/// Audio capture failure.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AudioError {
    #[error("no microphone is available")]
    NoDevice,
    #[error("microphone could not be opened: {0}")]
    OpenFailed(String),
    #[error("the microphone disconnected while recording")]
    DeviceLost,
    #[error("audio capture failed: {0}")]
    CaptureFailed(String),
    #[error("no audio was captured")]
    Empty,
}

/// Speech recognition failure.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AsrError {
    #[error("the speech model is not installed")]
    ModelMissing,
    #[error("the speech model could not be loaded: {0}")]
    ModelLoadFailed(String),
    #[error("speech recognition failed: {0}")]
    InferenceFailed(String),
}

/// Text delivery failure.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InjectError {
    /// The target is elevated; UIPI blocks both typing and the shortcut.
    #[error("the focused window is elevated; Aethr cannot inject here")]
    Elevated,
    /// The focused control is a password field. Never inject, never log.
    #[error("the target is a password field")]
    PasswordField,
    #[error("the clipboard could not be updated: {0}")]
    Clipboard(String),
    #[error("text injection failed: {0}")]
    InputFailed(String),
}

/// Hotkey installation failure.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HotkeyError {
    #[error("the hotkey is already in use by another application")]
    Conflict,
    #[error("the keyboard hook could not be installed: {0}")]
    HookFailed(String),
    #[error("this hotkey is not supported: {0}")]
    Unsupported(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake platform implementation proves the traits are object-safe and
    /// usable behind `Box<dyn …>` — the platform layer stores them that way.
    struct FakeInjector {
        password: bool,
        last: Option<(String, InjectionMode)>,
    }

    impl Injector for FakeInjector {
        fn inject(&mut self, text: &str, mode: InjectionMode) -> Result<(), InjectError> {
            if self.password {
                return Err(InjectError::PasswordField);
            }
            self.last = Some((text.to_string(), mode));
            Ok(())
        }

        fn target_is_password(&self) -> bool {
            self.password
        }
    }

    #[test]
    fn traits_are_object_safe() {
        let mut injector = FakeInjector {
            password: false,
            last: None,
        };
        let dynamic: &mut dyn Injector = &mut injector;
        assert!(!dynamic.target_is_password());
        dynamic.inject("hello", InjectionMode::Type).unwrap();
        assert_eq!(
            injector.last,
            Some(("hello".to_string(), InjectionMode::Type))
        );
    }

    #[test]
    fn password_target_refuses_injection() {
        let mut injector = FakeInjector {
            password: true,
            last: None,
        };
        assert_eq!(
            injector.inject("secret", InjectionMode::Paste),
            Err(InjectError::PasswordField)
        );
        assert!(injector.last.is_none());
    }

    #[test]
    fn errors_display_without_panicking() {
        let messages = [
            AudioError::NoDevice.to_string(),
            AudioError::DeviceLost.to_string(),
            AsrError::ModelMissing.to_string(),
            InjectError::Elevated.to_string(),
            InjectError::PasswordField.to_string(),
            HotkeyError::Conflict.to_string(),
        ];
        for message in messages {
            assert!(!message.is_empty());
        }
    }
}
