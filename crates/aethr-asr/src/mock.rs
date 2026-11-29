//! Deterministic stand-in engine.
//!
//! **This is not speech recognition.** It ignores the audio entirely and
//! returns a fixed sentence so the pipeline (core state machine, history, UI)
//! can be exercised without a model. [`MockAsr::name`] returns `"mock"` and
//! every [`Transcript`] it produces carries that name; callers must surface it.
//! A mock transcript must never be shown to a user as if the product had heard
//! them.

use crate::{Engine, Transcript};

/// Default sentence returned by [`MockAsr`].
pub const DEFAULT_MOCK_TEXT: &str =
    "This is a mock transcript from Aethr Flow. No audio was transcribed.";

/// Deterministic stand-in for a real recognizer. Never claim it is real.
#[derive(Debug, Clone)]
pub struct MockAsr {
    text: String,
}

impl MockAsr {
    /// Create a mock returning [`DEFAULT_MOCK_TEXT`].
    pub fn new() -> Self {
        Self {
            text: DEFAULT_MOCK_TEXT.to_string(),
        }
    }

    /// Replace the sentence this mock returns.
    pub fn with_text(mut self, text: &str) -> Self {
        self.text = text.to_string();
        self
    }
}

impl Default for MockAsr {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine for MockAsr {
    fn name(&self) -> &str {
        "mock"
    }

    /// Always ready: there is nothing to load.
    fn is_ready(&self) -> bool {
        true
    }

    /// Returns the configured sentence regardless of the input, which is what
    /// makes pipeline tests deterministic. `latency_ms` is always 0.
    fn transcribe(&mut self, _pcm_16k: &[f32]) -> Result<Transcript, crate::AsrError> {
        Ok(Transcript {
            text: self.text.clone(),
            engine: self.name().to_string(),
            latency_ms: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_is_named_mock_and_ready() {
        let mut mock = MockAsr::new();
        assert_eq!(mock.name(), "mock");
        assert!(mock.is_ready());
        assert_eq!(mock.transcribe(&[]).unwrap().engine, "mock");
    }

    #[test]
    fn mock_text_is_stable_across_calls() {
        let mut mock = MockAsr::new();
        let first = mock.transcribe(&[0.0; 16_000]).unwrap();
        let second = mock.transcribe(&[0.1; 1_600]).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.text, DEFAULT_MOCK_TEXT);
        assert_eq!(first.latency_ms, 0);
    }

    #[test]
    fn with_text_overrides_the_sentence() {
        let mut mock = MockAsr::new().with_text("open the pod bay doors");
        let transcript = mock.transcribe(&[0.0; 1_600]).unwrap();
        assert_eq!(transcript.text, "open the pod bay doors");
        assert_eq!(mock.name(), "mock");
    }

    #[test]
    fn default_matches_new() {
        let mut from_new = MockAsr::new();
        let mut from_default = MockAsr::default();
        assert_eq!(
            from_new.transcribe(&[]).unwrap().text,
            from_default.transcribe(&[]).unwrap().text
        );
    }
}
