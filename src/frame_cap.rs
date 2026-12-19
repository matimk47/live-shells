//! The player's frame rate cap: each frame waits for its turn before it starts.

use std::num::NonZeroU32;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::time::TimeSystems;

/// Frames per second to hold the game to. `None` runs it as fast as it can.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct FrameCap(pub Option<NonZeroU32>);

/// Sleeping can overshoot by about this much, so the end of a wait is spun out instead.
const SPIN: Duration = Duration::from_micros(500);

pub fn plugin(app: &mut App) {
    // Waiting before the frame begins, so that input is read as late as it can be.
    app.init_resource::<FrameCap>()
        .add_systems(First, wait_for_turn.before(TimeSystems));
}

/// When the next frame may start: a period after the last one was due. One that is already
/// more than a period late starts at once and times the next ones from there, without
/// hurrying to make the lost ones up.
fn next_turn(last: Instant, now: Instant, period: Duration) -> Instant {
    let turn = last + period;
    if turn + period < now { now } else { turn }
}

fn wait_for_turn(cap: Res<FrameCap>, mut last: Local<Option<Instant>>) {
    let Some(fps) = cap.0 else {
        *last = None;
        return;
    };
    let now = Instant::now();
    let turn = last.map_or(now, |last| {
        next_turn(last, now, Duration::from_secs(1) / fps.get())
    });
    if let Some(wait) = turn.checked_duration_since(now + SPIN) {
        std::thread::sleep(wait);
    }
    while Instant::now() < turn {
        std::hint::spin_loop();
    }
    *last = Some(turn);
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERIOD: Duration = Duration::from_millis(10);

    #[test]
    fn turns_keep_their_rhythm_through_a_late_frame_but_not_a_stall() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        // Early, and a little late: both stay on the beat.
        assert_eq!(next_turn(start, at(4), PERIOD), at(10));
        assert_eq!(next_turn(start, at(13), PERIOD), at(10));
        // Stalled: start now rather than rush through the missed frames.
        assert_eq!(next_turn(start, at(95), PERIOD), at(95));
    }

    #[test]
    fn a_capped_app_runs_no_faster_than_its_cap() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, plugin));
        app.insert_resource(FrameCap(NonZeroU32::new(100)));
        app.update();
        let start = Instant::now();
        for _ in 0..10 {
            app.update();
        }
        assert!(start.elapsed() >= Duration::from_millis(95));
    }
}
