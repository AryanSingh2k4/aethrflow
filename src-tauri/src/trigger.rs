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

#[derive(Default)]
pub struct Trigger {
    hands_free: bool,
    down_at: Option<Instant>,
    pending_tap: Option<Instant>,
}

impl Trigger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn down(&mut self, app: &AppHandle) {
        let now = Instant::now();

        // A tap while hands-free ends it.
        if self.hands_free {
            self.hands_free = false;
            self.down_at = None;
            self.pending_tap = None;
            pipeline::stop(app);
            return;
        }

        // Second tap inside the window: hands-free.
        if let Some(first) = self.pending_tap.take() {
            if now.duration_since(first) <= DOUBLE_TAP {
                self.down_at = None;
                self.hands_free = true;
                pipeline::start(app);
                return;
            }
        }

        // Provisional hold: start now so nothing is lost if it is a hold.
        self.down_at = Some(now);
        pipeline::start(app);
    }

    pub fn up(&mut self, app: &AppHandle) {
        let Some(down) = self.down_at.take() else {
            return;
        };

        if down.elapsed() >= HOLD {
            pipeline::stop(app);
            return;
        }

        // A tap. Throw the take away and remember it in case a second follows.
        pipeline::cancel(app);
        self.pending_tap = Some(Instant::now());
    }
}
