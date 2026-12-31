//! # aethr-core — domain layer
//!
//! Owns the parts of Aethr Flow that must be testable without a microphone,
//! a window, or an OS: the session state machine, context/profile resolution,
//! settings, history, and the traits the platform layer implements.
//!
//! Platform glue (Win32 injection, hotkeys, audio, sherpa-onnx) lives in
//! `src-tauri` and implements the traits declared in [`ports`].
//!
//! ## Session state machine
//!
//! ```text
//!            Start                    Release
//!   Idle ───────────▶ Recording ───────────────▶ Transcribing
//!    ▲                                            │        │
//!    │                                            │ AsrOk  │ AsrErr(msg)
//!    │                                            ▼        ▼
//!    │                                         Cleaning   Error ─┐
//!    │                                            │             │
//!    │                                         Cleaned          │
//!    │                                            ▼             │
//!    │  Dismiss / Start                        Injecting         │
//!    │                                            │             │
//!    └────────────── Done ◀─────────── Injected ──┘             │
//!                      │                                        │
//!                 Undo │ (bounded window)                       │
//!                      ▼                                        │
//!                     Undo ────────────── Dismiss ──────────────┘
//! ```
//!
//! When the cleanup tier is disabled, `AsrOk` transitions directly from
//! `Transcribing` to `Injecting` (`skip_clean`). `Start` is legal from every
//! resting state (`Idle`, `Done`, `Undo`, `Error`); `Dismiss` returns any
//! terminal state to `Idle`. Every other event is rejected with
//! [`session::TransitionError`] and leaves the machine untouched.
//!
//! ## Golden rules owned here
//!
//! * **G3 — degrade, never block:** [`ports`] documents that platform
//!   failures return typed errors and always leave a fallback.
//! * **G4 — offline:** this crate has no network capability at all.
//! * **G5 — context never surprises:** [`profiles::resolve`] falls back to
//!   [`profiles::ProfileId::Generic`], never to Code, and user overrides win.
//! * **G6 — ambiguous transforms stay spoken:** the bundled profiles turn
//!   number conversion off in Code, Terminal and Search.
//! * **Password fields are never injected or recorded:** see
//!   [`history::should_record`] and [`ports::Injector::target_is_password`].
//!
//! Timing is caller-supplied (`now_ms`); the core never reads a clock, which
//! keeps every transition deterministic and testable.

#![deny(clippy::todo)]

pub mod history;
pub mod ports;
pub mod profiles;
pub mod session;
pub mod settings;
pub mod snippets;

// Convenient crate-root re-exports; the module paths remain the canonical API.
pub use history::{prune, should_record, Dictation, JsonStore, MemoryStore, Store, StoreError};
pub use ports::{
    AsrEngine, AsrError, AudioError, AudioSource, HotkeyError, HotkeySource, InjectError, Injector,
};
pub use profiles::{bundled, resolve, to_rule_config, Profile, ProfileId, Tone};
pub use session::{Session, State, Timings, TransitionError};
pub use settings::{
    Edition, Hotkey, HotkeyMod, InjectionMode, Mode, Retention, RetentionDays, Settings,
    SettingsError, SettingsPatch, Theme, TriggerMode,
};

/// Crate version, matching the workspace and the settings default.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
