//! Perfect Catch timing: a dash tap close to a shell's arrival.

use crate::tuning::shell::PERFECT_CATCH_SECS;

/// How long after arrival a tap still counts; the rest of the window is before arrival.
pub const LATE_SECS: f32 = 0.05;
pub const EARLY_SECS: f32 = PERFECT_CATCH_SECS - LATE_SECS;
/// Extra wait after a tap that caught nothing, so mashing cannot cover every arrival.
const MISS_LOCKOUT_SECS: f32 = 0.3;

#[derive(Debug, Clone)]
pub struct CatchWindow {
    tap_at: f32,
    locked_until: f32,
}

impl Default for CatchWindow {
    fn default() -> Self {
        Self {
            tap_at: f32::NEG_INFINITY,
            locked_until: f32::NEG_INFINITY,
        }
    }
}

impl CatchWindow {
    /// Registers a tap unless one is still locked out; true if it counted.
    pub fn tap(&mut self, now: f32) -> bool {
        let counted = now >= self.locked_until;
        if counted {
            self.tap_at = now;
            self.locked_until = now + PERFECT_CATCH_SECS + MISS_LOCKOUT_SECS;
        }
        counted
    }

    /// Whether the last counted tap makes a catch at `arrival` perfect.
    pub fn covers(&self, arrival: f32) -> bool {
        (-LATE_SECS..=EARLY_SECS).contains(&(arrival - self.tap_at))
    }

    /// Lifts the lockout after a tap that did catch something.
    pub fn reward(&mut self) {
        self.locked_until = self.tap_at;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_spans_the_locked_duration() {
        let mut window = CatchWindow::default();
        window.tap(10.0);
        assert!(window.covers(10.0 + EARLY_SECS - 0.001));
        assert!(window.covers(10.0 - LATE_SECS + 0.001));
        assert!(!window.covers(10.0 + EARLY_SECS + 0.001));
        assert!(!window.covers(10.0 - LATE_SECS - 0.001));
    }

    #[test]
    fn mashing_does_not_move_the_window_but_success_frees_the_next_tap() {
        let mut window = CatchWindow::default();
        window.tap(1.0);
        window.tap(1.3);
        assert!(!window.covers(1.35), "second tap was inside the lockout");
        window.reward();
        window.tap(1.3);
        assert!(window.covers(1.35));
    }
}
