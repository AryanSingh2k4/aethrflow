//! One key, three gestures.
//!
//! * **hold** (≥ 300 ms) — record while held, stop on release.
//! * **double-tap** — hands-free: record until the next tap.
//! * **single tap** — ends hands-free; does nothing when idle.
//!
//! The distinction between a tap and a hold needs the recording to start on
//! key-down (otherwise the first 300 ms of speech is lost), so every tap starts
//! a take and discards it. That is cheap: the take is never transcribed.

use std::time::{Duration, Instant};

use tauri::AppHandle;

use crate::pipeline;

const HOLD: Duration = Duration::from_millis(300);
const DOUBLE_TAP: Duration = Duration::from_millis(350);

fn taps_pair(first: Instant, second: Instant) -> bool {
    second >= first && second.duration_since(first) <= DOUBLE_TAP
}

fn is_hold(down: Instant, up: Instant) -> bool {
    up >= down && up.duration_since(down) >= HOLD
}

#[derive(Default)]
pub struct Trigger {
    hands_free: bool,
    /// True only when this gesture successfully opened the current take.
    owns_take: bool,
    /// A second short tap is only confirmed on key-up; until then it may be a
    /// normal hold and must still stop when the user releases the key.
    second_tap_candidate: bool,
    down_at: Option<Instant>,
    pending_tap: Option<Instant>,
}

impl Trigger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn down(&mut self, app: &AppHandle, now: Instant) {
        // A tap while hands-free ends it.
        if self.hands_free {
            self.hands_free = false;
            self.owns_take = false;
            self.second_tap_candidate = false;
            self.down_at = None;
            self.pending_tap = None;
            pipeline::stop(app);
            return;
        }

        // Second tap inside the window: hands-free.
        if let Some(first) = self.pending_tap.take() {
            if taps_pair(first, now) {
                self.down_at = Some(now);
                self.second_tap_candidate = true;
                self.owns_take = pipeline::start(app);
                if !self.owns_take {
                    self.down_at = None;
                    self.second_tap_candidate = false;
                }
                return;
            }
        }

        // Provisional hold: start now so nothing is lost if it is a hold.
        self.down_at = Some(now);
        self.second_tap_candidate = false;
        self.owns_take = pipeline::start(app);
    }

    pub fn up(&mut self, app: &AppHandle, now: Instant) {
        let Some(down) = self.down_at.take() else {
            return;
        };

        if !self.owns_take {
            self.second_tap_candidate = false;
            return;
        }

        if self.second_tap_candidate {
            self.second_tap_candidate = false;
            if is_hold(down, now) {
                pipeline::stop(app);
                self.owns_take = false;
            } else {
                // Keep the take open: the short second tap confirms hands-free.
                self.hands_free = true;
            }
            return;
        }

        if is_hold(down, now) {
            pipeline::stop(app);
            self.owns_take = false;
            return;
        }

        // A tap. Throw the take away and remember it in case a second follows.
        self.owns_take = false;
        if pipeline::cancel(app) {
            self.pending_tap = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{is_hold, taps_pair, DOUBLE_TAP, HOLD};
    use std::time::{Duration, Instant};

    #[test]
    fn taps_pair_only_inside_double_tap_window() {
        let first = Instant::now();
        assert!(taps_pair(first, first + DOUBLE_TAP));
        assert!(!taps_pair(
            first,
            first + DOUBLE_TAP + Duration::from_millis(1)
        ));
        assert!(!taps_pair(first + Duration::from_millis(1), first));
    }

    #[test]
    fn second_press_is_hands_free_only_when_it_is_a_short_tap() {
        let down = Instant::now();
        assert!(!is_hold(down, down + HOLD - Duration::from_millis(1)));
        assert!(is_hold(down, down + HOLD));
    }
}
