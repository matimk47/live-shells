//! How a run grows: a bigger clip, and tougher clearings to match it.

use crate::tuning::shell::MAX_CLIP;

/// Default Endless starts with 2 shells (so `RB`/`LB` switching is immediately active) and
/// caps at 4, spacing unlocks across whole regions.
pub const ENDLESS_START_CLIP: usize = 2;
pub const ENDLESS_MAX_CLIP: usize = 4;
/// Depth at which each extra Endless shell unlocks: slot 3 at depth 6, slot 4 at depth 11.
pub const ENDLESS_CLIP_DEPTHS: [u32; 2] = [6, 11];
/// The depth at which the clip is full and the difficulty stops climbing.
pub const FULL_DEPTH: u32 = 12;
/// How fast foes reload in the first clearing and at `FULL_DEPTH`; 1.0 is what their `.ron`
/// files say.
const FIRST_TEMPO: f32 = 0.6;
const FULL_TEMPO: f32 = 1.15;
/// Share of a herd that turns up in the first clearing.
const FIRST_HERD: f32 = 0.5;

/// Shells carried in the default Endless clearing at `depth` (`2 → 4`, spaced across regions).
pub fn clip_size(depth: u32) -> usize {
    let gained = ENDLESS_CLIP_DEPTHS.iter().filter(|&&d| depth >= d).count();
    (ENDLESS_START_CLIP + gained)
        .min(ENDLESS_MAX_CLIP)
        .min(MAX_CLIP)
}

/// From 0.0 in the first clearing to 1.0 once the difficulty finishes climbing.
fn climb(depth: u32) -> f32 {
    depth.min(FULL_DEPTH) as f32 / FULL_DEPTH as f32
}

/// How fast foes reload at `depth`.
pub fn tempo(depth: u32) -> f32 {
    FIRST_TEMPO + (FULL_TEMPO - FIRST_TEMPO) * climb(depth)
}

/// Enemy squads in a clearing: scales smoothly from 2 up to 8 (+1 on a Risk fork).
pub fn squads(depth: u32, risky: bool) -> u32 {
    let scaled = 2.0 + 6.0 * climb(depth);
    scaled.round() as u32 + u32::from(risky)
}

/// How many of a `cluster` turn up together at `depth`.
pub fn herd(cluster: u32, depth: u32) -> u32 {
    let share = FIRST_HERD + (1.0 - FIRST_HERD) * climb(depth);
    ((cluster as f32 * share).round() as u32).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endless_clip_starts_at_two_and_spaces_out_to_four() {
        let sizes: Vec<usize> = (0..16).map(clip_size).collect();
        assert_eq!(sizes, [2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4]);
        assert_eq!(clip_size(u32::MAX), ENDLESS_MAX_CLIP);
    }

    #[test]
    fn difficulty_starts_gentle_and_levels_off_at_full_depth() {
        assert!(tempo(0) < 1.0 && tempo(FULL_DEPTH) > 1.0);
        assert_eq!(squads(0, false), 2);
        assert_eq!(squads(FULL_DEPTH, false), 8);
        assert_eq!(herd(6, 0), 3);
        assert_eq!(herd(6, FULL_DEPTH), 6);
        assert_eq!(herd(1, 0), 1);
        for depth in 0..40 {
            assert!(tempo(depth + 1) >= tempo(depth));
            assert!(squads(depth + 1, false) >= squads(depth, false));
            assert!(herd(6, depth + 1) >= herd(6, depth));
        }
        assert_eq!(tempo(FULL_DEPTH), tempo(u32::MAX));
    }
}
