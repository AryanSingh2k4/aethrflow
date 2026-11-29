//! # aethr-asr
//!
//! Speech recognition behind one trait ([`Engine`]), so the pipeline never
//! knows which engine produced the words (PLAN D2).
//!
//! Two engines ship in 0.1.0:
//!
//! * [`SidecarAsr`] — runs an external recognizer (e.g. `whisper-cli.exe`) over
//!   a temporary 16 kHz mono WAV. This is how 0.1.0 gets real transcription
//!   without a 600 MB in-process runtime in the installer.
//! * [`MockAsr`] — deterministic stand-in for tests and the "no model
//!   installed" state.
//!
//! In-process `sherpa-onnx` (Parakeet TDT, PLAN D2) is planned behind a Cargo
//! feature but is deliberately **not** part of this pass.
//!
//! # [`MockAsr`] is not transcription
//!
//! [`MockAsr`] never looks at the audio. It returns a fixed sentence and
//! reports its engine name as `"mock"`. It exists so the pipeline, history and
//! UI can be exercised without a model — **it must never be presented to users
//! as real transcription.** Any surface that shows a [`Transcript`] must show
//! [`Transcript::engine`] alongside it (or explicitly label mock output), so a
//! demo can never be mistaken for the product working.
//!
//! # Failure policy (G3 — degrade, never block)
//!
//! Every failure is a typed [`AsrError`]; nothing here panics, and the sidecar
//! path cannot hang: a child process is polled with a hard timeout and killed
//! when it overruns. Temporary files are removed even when recognition fails.

#![forbid(unsafe_code)]
#![deny(clippy::todo)]

/// Sample rate the whole pipeline standardises on (PLAN §2).
pub const SAMPLE_RATE_HZ: u32 = 16_000;

/// Shortest clip worth sending to a recognizer: 100 ms.
///
/// Shorter buffers cannot contain a word, so they are rejected as
/// [`AsrError::TooShort`] instead of burning a model run.
pub const MIN_SAMPLES: usize = 1_600;

mod mock;
mod sidecar;
mod wav;

pub use mock::{MockAsr, DEFAULT_MOCK_TEXT};
pub use sidecar::{clean_output, SidecarAsr, DEFAULT_TIMEOUT_SECS};
pub use wav::{read_wav_mono_16k, write_wav_16k_mono};

/// One recognition result.
///
/// `engine` is the engine's own name (`"mock"`, `"whisper-cli"`, …). Keep it
/// in the stored history: a transcript that cannot say which engine produced
/// it is indistinguishable from an invented one (G1).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Transcript {
    pub text: String,
    pub engine: String,
    pub latency_ms: u32,
}

/// A speech recognizer.
///
/// Implementations are local-only (G4), synchronous, and must not panic.
/// `&mut self` is deliberate: a recognizer may own a session, a sidecar
/// process handle, or a decoder state.
pub trait Engine: Send {
    /// Short, stable identifier for the engine (`"mock"`, `"whisper-cli"`).
    fn name(&self) -> &str;

    /// Whether `transcribe` can run right now (executable/model present).
    fn is_ready(&self) -> bool;

    /// Transcribe 16 kHz mono `f32` PCM in `-1.0..=1.0`.
    ///
    /// Must return [`AsrError`] rather than an empty success when no words
    /// could be produced.
    fn transcribe(&mut self, pcm_16k: &[f32]) -> Result<Transcript, AsrError>;
}

/// Speech recognition failure.
///
/// `Io` carries a human-readable message (not [`std::io::Error`]) so the error
/// stays `Clone + PartialEq` and test assertions remain cheap. Callers should
/// treat every variant as "no text from this tier" and fall back (G3).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AsrError {
    /// The executable or model file is missing; nothing was spawned.
    #[error("the speech engine is not installed or not ready")]
    NotReady,
    /// The sidecar process could not be started.
    #[error("could not start the speech engine: {0}")]
    Spawn(String),
    /// The sidecar exceeded its hard timeout and was killed.
    #[error("the speech engine did not finish in time")]
    Timeout,
    /// The sidecar exited unsuccessfully or produced no usable text.
    #[error("the speech engine failed: {0}")]
    Exit(String),
    /// Local file or WAV decode/encode failure.
    #[error("audio file error: {0}")]
    Io(String),
    /// No samples were supplied.
    #[error("no audio was captured")]
    EmptyAudio,
    /// Less than [`MIN_SAMPLES`] (100 ms) was supplied.
    #[error("the audio clip is too short to transcribe")]
    TooShort,
}

/// Map any displayable low-level error onto [`AsrError::Io`].
pub(crate) fn io_error(context: &str, error: impl std::fmt::Display) -> AsrError {
    AsrError::Io(format!("{context}: {error}"))
}

/// Milliseconds elapsed, saturated to `u32` (never panics on overflow).
pub(crate) fn elapsed_ms(start: std::time::Instant) -> u32 {
    let millis = start.elapsed().as_millis();
    millis.min(u32::MAX as u128) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_trait_is_object_safe_and_send() {
        let mut engines: Vec<Box<dyn Engine>> = vec![Box::new(MockAsr::new())];
        let engine = &mut engines[0];
        assert_eq!(engine.name(), "mock");
        assert!(engine.is_ready());
        let transcript = engine.transcribe(&[0.0; 1_600]).unwrap();
        assert!(!transcript.text.is_empty());
    }

    #[test]
    fn errors_display_without_panicking() {
        let messages = [
            AsrError::NotReady.to_string(),
            AsrError::Spawn("boom".into()).to_string(),
            AsrError::Timeout.to_string(),
            AsrError::Exit("code 1".into()).to_string(),
            AsrError::Io("bad wav".into()).to_string(),
            AsrError::EmptyAudio.to_string(),
            AsrError::TooShort.to_string(),
        ];
        for message in messages {
            assert!(!message.is_empty());
        }
    }
}
