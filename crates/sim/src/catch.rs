//! Perfect Catch timing: a dash tap close to a shell's arrival.

use crate::tuning::shell::PERFECT_CATCH_SECS;

/// How long after arrival a tap still counts; the rest of the window is before arrival.
pub const LATE_SECS: f32 = 0.05;
pub const EARLY_SECS: f32 = PERFECT_CATCH_SECS - LATE_SECS;
/// Extra wait after a tap that caught nothing, so mashing cannot cover every arrival.
const MISS_LOCKOUT_SECS: f32 = 0.3;

#[derive(Debug, Clone)]
pub struct CatchWindow {
    /// Widens the window; a mod can raise it above 1.
    pub scale: f32,
    tap_at: f32,
    locked_until: f32,
}

impl Default for CatchWindow {
    fn default() -> Self {
        Self {
            scale: 1.0,
            tap_at: f32::NEG_INFINITY,
            locked_until: f32::NEG_INFINITY,
        }
    }
}

impl CatchWindow {
    /// Registers a tap; true if it counted.
    ///
    /// Only taps made while a shell is `returning` can start a lockout, so a dash made to move
    /// never costs the next catch. Tapping again while locked out keeps it shut, so mashing
    /// cannot cover every arrival.
    pub fn tap(&mut self, now: f32, returning: bool) -> bool {
        if now < self.locked_until {
            if returning {
                self.locked_until = self.locked_until.max(now + MISS_LOCKOUT_SECS);
            }
            return false;
        }
        self.tap_at = now;
        if returning {
            self.locked_until = now + PERFECT_CATCH_SECS * self.scale + MISS_LOCKOUT_SECS;
        }
        true
    }

    /// Whether the last counted tap makes a catch at `arrival` perfect.
    pub fn covers(&self, arrival: f32) -> bool {
        let span = -self.late_secs()..=EARLY_SECS * self.scale;
        span.contains(&(arrival - self.tap_at))
    }

    /// How long after arrival a tap still counts.
    pub fn late_secs(&self) -> f32 {
        LATE_SECS * self.scale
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
        window.tap(10.0, true);
        assert!(window.covers(10.0 + EARLY_SECS - 0.001));
        assert!(window.covers(10.0 - LATE_SECS + 0.001));
        assert!(!window.covers(10.0 + EARLY_SECS + 0.001));
        assert!(!window.covers(10.0 - LATE_SECS - 0.001));
    }

    #[test]
    fn mashing_does_not_move_the_window_but_success_frees_the_next_tap() {
        let mut window = CatchWindow::default();
        window.tap(1.0, true);
        assert!(!window.tap(1.3, true));
        assert!(!window.covers(1.35), "second tap was inside the lockout");
        window.reward();
        assert!(window.tap(1.3, true));
        assert!(window.covers(1.35));
    }

    #[test]
    fn steady_mashing_never_counts_again() {
        let mut window = CatchWindow::default();
        window.tap(1.0, true);
        for i in 1..40 {
            assert!(!window.tap(1.0 + i as f32 * 0.25, true), "tap {i}");
        }
    }

    #[test]
    fn a_tap_with_nothing_returning_costs_nothing() {
        let mut window = CatchWindow::default();
        window.tap(1.0, false);
        assert!(window.tap(1.2, true));
    }
}
