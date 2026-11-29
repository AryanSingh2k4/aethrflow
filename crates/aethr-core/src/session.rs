//! The dictation session state machine.
//!
//! ```text
//!          Start                 Release
//!   Idle ─────────▶ Recording ─────────▶ Transcribing
//!    ▲                                     │        │
//!    │                                     │ AsrOk  │ AsrErr(msg)
//!    │                                     ▼        ▼
//!    │                                  Cleaning   Error
//!    │                                     │        │
//!    │                                  Cleaned   Dismiss
//!    │                                     ▼        │
//!    │  Dismiss (or new Start)          Injecting   │
//!    │                                     │        │
//!    └──────────────── Done ◀── Injected ──┘        │
//!                         │                         │
//!                    Undo │ (bounded window)        │
//!                         ▼                         │
//!                        Undo ────── Dismiss ───────┘
//! ```
//!
//! When the rules tier is configured off (`skip_clean`), `AsrOk` goes
//! directly from `Transcribing` to `Injecting`; the cleaning state is still
//! part of the machine because the platform layer always reports `Cleaned`
//! when rules run.
//!
//! Timing is supplied by the caller (`now_ms`), never read from the OS: the
//! crate is platform-free and every transition is deterministic and testable.
//! Illegal transitions return [`TransitionError`] and leave the machine
//! untouched, so a spurious platform event can never corrupt a session.

use aethr_rules::Fix;
use serde::{Deserialize, Serialize};

/// Default window in which the undo hotkey can restore the raw transcript.
///
/// Undo is a recovery affordance, not a time machine: after this the raw text
/// is still in history (unless retention/password rules removed it), but the
/// one-key undo is gone.
pub const DEFAULT_UNDO_WINDOW_MS: u64 = 15_000;

/// Observable session state, mirrored by the overlay's `OverlayPhase`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Idle,
    Recording,
    Transcribing,
    Cleaning,
    Injecting,
    Done,
    Error,
    Undo,
}

impl State {
    /// A terminal state returns to `Idle` via [`Event::Dismiss`].
    ///
    /// `Done` and `Undo` are both "finished" states; `Undo` means the injected
    /// text was retracted (or the raw transcript was surfaced to the user).
    pub const fn is_terminal(self) -> bool {
        matches!(self, State::Done | State::Error | State::Undo)
    }
}

/// Inputs to the state machine. Text payloads are carried separately via
/// [`Session::set_raw`] / [`Session::set_final`] because a platform event
/// queue may deliver them out of band with the phase change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Begin a new utterance (from any resting state).
    Start,
    /// The push-to-talk key / toggle was released; stop accepting audio.
    Release,
    /// ASR produced a transcript.
    AsrOk,
    /// ASR failed. The message is user-facing and must never contain audio.
    AsrErr(String),
    /// The rules engine (or, later, the LLM tier) produced final text.
    Cleaned,
    /// Text was delivered to the target field.
    Injected,
    /// Restore the raw transcript, if still inside the undo window.
    Undo,
    /// Dismiss the overlay and return to rest.
    Dismiss,
}

/// Wall-clock marks for one utterance. All values are caller-supplied epoch
/// milliseconds; the core never reads a clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Timings {
    /// When `Start` was accepted.
    pub started_ms: u64,
    /// When `Release` was accepted (end of speech).
    pub speech_end_ms: Option<u64>,
    /// When injection completed.
    pub injected_ms: Option<u64>,
}

impl Timings {
    /// Speech duration, if the recording has ended.
    pub fn speech_ms(&self) -> Option<u64> {
        self.speech_end_ms
            .map(|end| end.saturating_sub(self.started_ms))
    }

    /// End-of-speech → injected latency, if both ends are known.
    pub fn latency_ms(&self) -> Option<u64> {
        self.injected_ms.and_then(|end| {
            self.speech_end_ms
                .map(|speech_end| end.saturating_sub(speech_end))
        })
    }
}

/// A rejected event. The session state is unchanged when this is returned.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransitionError {
    #[error("event {event:?} is not legal while in state {state:?}")]
    IllegalTransition { state: State, event: Event },
    #[error("undo window expired: {age_ms} ms since injection (limit {window_ms} ms)")]
    UndoExpired { age_ms: u64, window_ms: u64 },
}

/// One dictation session: state, utterance identity, timings and transcripts.
#[derive(Debug, Clone)]
pub struct Session {
    state: State,
    utterance_id: u32,
    timings: Timings,
    skip_clean: bool,
    undo_window_ms: u64,
    error: Option<String>,
    raw: Option<String>,
    final_text: Option<String>,
    fixes: Vec<Fix>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    /// A session with the rules tier enabled and the default undo window.
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            utterance_id: 0,
            timings: Timings::default(),
            skip_clean: false,
            undo_window_ms: DEFAULT_UNDO_WINDOW_MS,
            error: None,
            raw: None,
            final_text: None,
            fixes: Vec::new(),
        }
    }

    /// A session that skips `Cleaning` when ASR succeeds (rules tier off).
    pub fn with_skip_clean(skip_clean: bool) -> Self {
        Self {
            skip_clean,
            ..Self::new()
        }
    }

    /// Override the undo window (mainly for tests and settings).
    pub fn with_undo_window(mut self, window_ms: u64) -> Self {
        self.undo_window_ms = window_ms;
        self
    }

    /// Change whether the cleanup tier runs. Takes effect on the next `AsrOk`.
    pub fn set_skip_clean(&mut self, skip_clean: bool) {
        self.skip_clean = skip_clean;
    }

    pub fn skip_clean(&self) -> bool {
        self.skip_clean
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// Monotonic per-session utterance counter. `0` means "nothing recorded
    /// yet"; the first `Start` makes it `1`.
    pub fn utterance_id(&self) -> u32 {
        self.utterance_id
    }

    pub fn timings(&self) -> Timings {
        self.timings
    }

    /// The last platform/ASR error, cleared by the next `Start`.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn raw_text(&self) -> Option<&str> {
        self.raw.as_deref()
    }

    pub fn final_text(&self) -> Option<&str> {
        self.final_text.as_deref()
    }

    pub fn fixes(&self) -> &[Fix] {
        &self.fixes
    }

    /// Supply the ASR transcript. Call while `Recording`/`Transcribing`, before
    /// the event that consumes it; this does not change the state.
    pub fn set_raw(&mut self, raw: impl Into<String>) {
        self.raw = Some(raw.into());
    }

    /// Supply the cleaned text and fixes before `Event::Injected`.
    pub fn set_final(&mut self, final_text: impl Into<String>, fixes: Vec<Fix>) {
        self.final_text = Some(final_text.into());
        self.fixes = fixes;
    }

    /// True while the undo hotkey would still be honoured.
    pub fn can_undo(&self, now_ms: u64) -> bool {
        if self.state != State::Done {
            return false;
        }
        self.injected_age_ms(now_ms)
            .is_some_and(|age| age <= self.undo_window_ms)
    }

    /// Milliseconds since injection, if injection happened.
    pub fn injected_age_ms(&self, now_ms: u64) -> Option<u64> {
        self.timings.injected_ms.map(|at| now_ms.saturating_sub(at))
    }

    /// Apply one event. On error the session is byte-for-byte unchanged.
    pub fn step(&mut self, ev: Event, now_ms: u64) -> Result<State, TransitionError> {
        match (self.state, &ev) {
            // ---- start a new utterance from any resting state ----
            (State::Idle | State::Done | State::Undo | State::Error, Event::Start) => {
                self.utterance_id = self.utterance_id.saturating_add(1);
                self.timings = Timings {
                    started_ms: now_ms,
                    ..Timings::default()
                };
                self.error = None;
                self.raw = None;
                self.final_text = None;
                self.fixes.clear();
                self.state = State::Recording;
                Ok(self.state)
            }

            // ---- capture finished ----
            (State::Recording, Event::Release) => {
                self.timings.speech_end_ms = Some(now_ms);
                self.state = State::Transcribing;
                Ok(self.state)
            }

            // ---- ASR ----
            (State::Transcribing, Event::AsrOk) => {
                self.state = if self.skip_clean {
                    State::Injecting
                } else {
                    State::Cleaning
                };
                Ok(self.state)
            }
            (State::Transcribing, Event::AsrErr(message)) => {
                self.error = Some(message.clone());
                self.state = State::Error;
                Ok(self.state)
            }

            // ---- cleanup ----
            (State::Cleaning, Event::Cleaned) => {
                self.state = State::Injecting;
                Ok(self.state)
            }

            // ---- injection ----
            (State::Injecting, Event::Injected) => {
                self.timings.injected_ms = Some(now_ms);
                self.state = State::Done;
                Ok(self.state)
            }

            // ---- undo, bounded by the hotkey window ----
            (State::Done, Event::Undo) => {
                let age = self.injected_age_ms(now_ms).unwrap_or(0);
                if age <= self.undo_window_ms {
                    self.state = State::Undo;
                    Ok(self.state)
                } else {
                    Err(TransitionError::UndoExpired {
                        age_ms: age,
                        window_ms: self.undo_window_ms,
                    })
                }
            }

            // ---- resting states dismiss back to idle ----
            (State::Done | State::Error | State::Undo, Event::Dismiss) => {
                self.state = State::Idle;
                Ok(self.state)
            }

            (state, event) => Err(TransitionError::IllegalTransition {
                state,
                event: event.clone(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aethr_rules::FixKind;

    fn fix() -> Fix {
        Fix {
            kind: FixKind::Filler,
            label: "1 filler".into(),
            detail: "\u{201c}um\u{201d}".into(),
        }
    }

    #[test]
    fn full_legal_path() {
        let mut s = Session::new();
        assert_eq!(s.state(), State::Idle);
        assert_eq!(s.utterance_id(), 0);

        assert_eq!(s.step(Event::Start, 1_000).unwrap(), State::Recording);
        assert_eq!(s.utterance_id(), 1);
        s.set_raw("um hello there");

        assert_eq!(s.step(Event::Release, 3_000).unwrap(), State::Transcribing);
        assert_eq!(s.timings().started_ms, 1_000);
        assert_eq!(s.timings().speech_end_ms, Some(3_000));
        assert_eq!(s.timings().speech_ms(), Some(2_000));

        assert_eq!(s.step(Event::AsrOk, 3_200).unwrap(), State::Cleaning);
        s.set_final("Hello there.", vec![fix()]);
        assert_eq!(s.step(Event::Cleaned, 3_201).unwrap(), State::Injecting);
        assert_eq!(s.step(Event::Injected, 3_300).unwrap(), State::Done);

        assert_eq!(s.timings().injected_ms, Some(3_300));
        assert_eq!(s.timings().latency_ms(), Some(300));
        assert_eq!(s.raw_text(), Some("um hello there"));
        assert_eq!(s.final_text(), Some("Hello there."));
        assert_eq!(s.fixes().len(), 1);

        assert_eq!(s.step(Event::Dismiss, 3_400).unwrap(), State::Idle);
    }

    #[test]
    fn skip_clean_goes_straight_to_injecting() {
        let mut s = Session::with_skip_clean(true);
        s.step(Event::Start, 0).unwrap();
        s.step(Event::Release, 500).unwrap();
        assert_eq!(s.step(Event::AsrOk, 600).unwrap(), State::Injecting);
        assert_eq!(s.step(Event::Injected, 650).unwrap(), State::Done);
    }

    #[test]
    fn skip_clean_can_be_toggled_between_utterances() {
        let mut s = Session::new();
        s.step(Event::Start, 0).unwrap();
        s.step(Event::Release, 10).unwrap();
        assert_eq!(s.step(Event::AsrOk, 20).unwrap(), State::Cleaning);
        s.step(Event::Cleaned, 21).unwrap();
        s.step(Event::Injected, 22).unwrap();
        s.step(Event::Dismiss, 23).unwrap();

        s.set_skip_clean(true);
        s.step(Event::Start, 100).unwrap();
        s.step(Event::Release, 110).unwrap();
        assert_eq!(s.step(Event::AsrOk, 120).unwrap(), State::Injecting);
    }

    #[test]
    fn illegal_transitions_do_not_change_state() {
        let cases: &[(State, Event)] = &[
            (State::Idle, Event::Release),
            (State::Idle, Event::AsrOk),
            (State::Idle, Event::Cleaned),
            (State::Idle, Event::Injected),
            (State::Idle, Event::Undo),
            (State::Idle, Event::Dismiss),
            (State::Recording, Event::Start),
            (State::Recording, Event::AsrOk),
            (State::Recording, Event::Cleaned),
            (State::Recording, Event::Injected),
            (State::Recording, Event::Undo),
            (State::Recording, Event::Dismiss),
            (State::Transcribing, Event::Start),
            (State::Transcribing, Event::Release),
            (State::Transcribing, Event::Cleaned),
            (State::Transcribing, Event::Injected),
            (State::Transcribing, Event::Undo),
            (State::Cleaning, Event::Start),
            (State::Cleaning, Event::Release),
            (State::Cleaning, Event::AsrOk),
            (State::Cleaning, Event::Injected),
            (State::Cleaning, Event::Undo),
            (State::Injecting, Event::Start),
            (State::Injecting, Event::Release),
            (State::Injecting, Event::AsrOk),
            (State::Injecting, Event::Cleaned),
            (State::Injecting, Event::Undo),
            (State::Done, Event::Release),
            (State::Done, Event::AsrOk),
            (State::Done, Event::Cleaned),
            (State::Done, Event::Injected),
            (State::Undo, Event::Release),
            (State::Undo, Event::Undo),
            (State::Undo, Event::Injected),
            (State::Error, Event::Release),
            (State::Error, Event::AsrOk),
            (State::Error, Event::Cleaned),
            (State::Error, Event::Injected),
            (State::Error, Event::Undo),
        ];

        for (from, event) in cases {
            let mut s = session_in_state(*from);
            let before = s.clone();
            let result = s.step(event.clone(), 10_000);
            assert!(
                matches!(result, Err(TransitionError::IllegalTransition { .. })),
                "{event:?} from {from:?} should be illegal, got {result:?}"
            );
            assert_eq!(s.state(), *from, "state changed on illegal {event:?}");
            assert_eq!(s.utterance_id(), before.utterance_id());
            assert_eq!(s.timings(), before.timings());
        }
    }

    /// Drive a fresh session into `state` legally, so illegal-transition tests
    /// start from real state (including timings).
    fn session_in_state(state: State) -> Session {
        let mut s = Session::new();
        match state {
            State::Idle => {}
            State::Recording => {
                s.step(Event::Start, 0).unwrap();
            }
            State::Transcribing => {
                s.step(Event::Start, 0).unwrap();
                s.step(Event::Release, 100).unwrap();
            }
            State::Cleaning => {
                s.step(Event::Start, 0).unwrap();
                s.step(Event::Release, 100).unwrap();
                s.step(Event::AsrOk, 200).unwrap();
            }
            State::Injecting => {
                s.step(Event::Start, 0).unwrap();
                s.step(Event::Release, 100).unwrap();
                s.step(Event::AsrOk, 200).unwrap();
                s.step(Event::Cleaned, 201).unwrap();
            }
            State::Done => {
                s.step(Event::Start, 0).unwrap();
                s.step(Event::Release, 100).unwrap();
                s.step(Event::AsrOk, 200).unwrap();
                s.step(Event::Cleaned, 201).unwrap();
                s.step(Event::Injected, 300).unwrap();
            }
            State::Error => {
                s.step(Event::Start, 0).unwrap();
                s.step(Event::Release, 100).unwrap();
                s.step(Event::AsrErr("model missing".into()), 200).unwrap();
            }
            State::Undo => {
                s.step(Event::Start, 0).unwrap();
                s.step(Event::Release, 100).unwrap();
                s.step(Event::AsrOk, 200).unwrap();
                s.step(Event::Cleaned, 201).unwrap();
                s.step(Event::Injected, 300).unwrap();
                s.step(Event::Undo, 400).unwrap();
            }
        }
        s
    }

    #[test]
    fn every_legal_shortcut_is_reachable() {
        // Start from every resting state, Dismiss from every terminal state.
        for from in [State::Idle, State::Done, State::Undo, State::Error] {
            let mut s = session_in_state(from);
            assert_eq!(s.step(Event::Start, 50_000).unwrap(), State::Recording);
        }
        for from in [State::Done, State::Error, State::Undo] {
            let mut s = session_in_state(from);
            assert_eq!(s.step(Event::Dismiss, 50_000).unwrap(), State::Idle);
        }
    }

    #[test]
    fn asr_error_stores_message_and_start_clears_it() {
        let mut s = Session::new();
        s.step(Event::Start, 0).unwrap();
        s.step(Event::Release, 10).unwrap();
        s.step(Event::AsrErr("mic dropped".into()), 20).unwrap();
        assert_eq!(s.state(), State::Error);
        assert_eq!(s.error(), Some("mic dropped"));

        s.step(Event::Start, 30).unwrap();
        assert_eq!(s.state(), State::Recording);
        assert_eq!(s.error(), None);
        assert_eq!(s.raw_text(), None);
        assert_eq!(s.final_text(), None);
    }

    #[test]
    fn utterance_ids_increase_monotonically_across_sessions() {
        let mut s = Session::new();
        let mut seen = Vec::new();
        for i in 1..=5u64 {
            s.step(Event::Start, i * 1_000).unwrap();
            seen.push(s.utterance_id());
            s.step(Event::Release, i * 1_000 + 100).unwrap();
            s.step(Event::AsrOk, i * 1_000 + 200).unwrap();
            s.step(Event::Cleaned, i * 1_000 + 201).unwrap();
            s.step(Event::Injected, i * 1_000 + 300).unwrap();

            // Alternate between Dismiss and a direct Start from Done.
            if i % 2 == 0 {
                s.step(Event::Dismiss, i * 1_000 + 400).unwrap();
            }
        }
        assert_eq!(seen, vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn undo_window_is_bounded_and_illegal_after_expiry() {
        let mut s = Session::new().with_undo_window(1_000);
        s.step(Event::Start, 0).unwrap();
        s.step(Event::Release, 100).unwrap();
        s.step(Event::AsrOk, 200).unwrap();
        s.step(Event::Cleaned, 201).unwrap();
        s.step(Event::Injected, 300).unwrap();

        assert!(s.can_undo(300));
        assert!(s.can_undo(1_300)); // exactly on the boundary
        assert!(!s.can_undo(1_301));
        // A clock that appears to run backwards is clamped to age 0 rather
        // than underflowing or rejecting a legitimate undo.
        assert!(s.can_undo(299));

        let err = s.step(Event::Undo, 1_301).unwrap_err();
        assert_eq!(
            err,
            TransitionError::UndoExpired {
                age_ms: 1_001,
                window_ms: 1_000
            }
        );
        assert_eq!(s.state(), State::Done, "expired undo must not change state");

        // Still possible inside the window.
        assert_eq!(s.step(Event::Undo, 1_000).unwrap(), State::Undo);
        assert!(!s.can_undo(1_000), "can_undo is only true in Done");
    }

    #[test]
    fn timings_are_reset_for_each_utterance() {
        let mut s = Session::new();
        s.step(Event::Start, 100).unwrap();
        s.step(Event::Release, 200).unwrap();
        s.step(Event::AsrOk, 300).unwrap();
        s.step(Event::Cleaned, 301).unwrap();
        s.step(Event::Injected, 400).unwrap();
        assert_eq!(s.timings().injected_ms, Some(400));

        s.step(Event::Start, 1_000).unwrap();
        assert_eq!(s.timings().started_ms, 1_000);
        assert_eq!(s.timings().speech_end_ms, None);
        assert_eq!(s.timings().injected_ms, None);
        assert_eq!(s.timings().speech_ms(), None);
        assert_eq!(s.timings().latency_ms(), None);
    }

    #[test]
    fn state_serde_matches_overlay_phases() {
        for (state, json) in [
            (State::Idle, "\"idle\""),
            (State::Recording, "\"recording\""),
            (State::Transcribing, "\"transcribing\""),
            (State::Cleaning, "\"cleaning\""),
            (State::Injecting, "\"injecting\""),
            (State::Done, "\"done\""),
            (State::Error, "\"error\""),
            (State::Undo, "\"undo\""),
        ] {
            assert_eq!(serde_json::to_string(&state).unwrap(), json);
        }
    }
}
