//! The practice clearing: one of every hazard and enemy, laid out to be tried. The generator
//! takes over from this in Phase 5.

use glam::Vec2;

use crate::game::Game;
use crate::registry::Catalog;

/// Spots relative to the middle of the wide basin, with the way each thing faces.
type Spot = ((f32, f32), (f32, f32));

/// Hazards in catalog order; extra ones reuse the spots further in.
const HAZARD_SPOTS: [Spot; 6] = [
    ((13.5, -7.5), (0.0, 1.0)),
    ((14.5, 3.0), (0.0, 1.0)),
    ((3.0, -7.0), (0.6, 0.8)),
    ((6.5, 4.5), (-1.0, -0.6)),
    ((-12.5, 1.5), (0.0, 1.0)),
    ((-8.5, 7.5), (0.0, 1.0)),
];

/// All of these are well clear of the entrance.
const FOE_SPOTS: [Spot; 4] = [
    ((11.5, -1.0), (0.0, 1.0)),
    ((-12.5, -6.5), (0.0, 1.0)),
    ((-3.5, -4.5), (0.0, 1.0)),
    ((0.0, -10.5), (0.0, 1.0)),
];

/// How long a cleared practice clearing stays empty before it refills.
pub const REFILL_SECS: f32 = 3.0;
/// Nothing reappears closer to the skater than this.
pub const KEEP_CLEAR: f32 = 6.0;

/// Fills the clearing from the catalog, so a new `.ron` file shows up without code.
pub fn lay_out(game: &mut Game, catalog: &Catalog) {
    lay_out_around(game, catalog, None);
}

fn lay_out_around(game: &mut Game, catalog: &Catalog, skater: Option<Vec2>) {
    let center = game.arena.center();
    let content = &catalog.content;
    for (list, spots) in [
        (&content.hazards, &HAZARD_SPOTS[..]),
        (&content.enemies, &FOE_SPOTS[..]),
    ] {
        for (i, def) in list.iter().enumerate() {
            let ((x, y), facing) = spots[i % spots.len()];
            // A second pass over the spots sits a little to the side.
            let lap = (i / spots.len()) as f32;
            let mut spot = center + Vec2::new(x + lap * 2.5, y);
            if let Some(skater) = skater {
                let reach = def.radius + def.body.length / 2.0;
                spot = away_from(skater, center, spot, KEEP_CLEAR + reach);
            }
            for n in 0..def.cluster {
                let around = if n == 0 {
                    Vec2::ZERO
                } else {
                    Vec2::from_angle(n as f32 * 2.1) * def.radius * 2.6
                };
                game.spawn_entity(catalog, &def.id, spot + around, facing.into());
            }
        }
    }
}

/// `spot`, or its mirror image across the clearing if the skater is standing too near.
fn away_from(skater: Vec2, center: Vec2, spot: Vec2, clear: f32) -> Vec2 {
    let flipped = center * 2.0 - spot;
    let choices = [
        spot,
        flipped,
        Vec2::new(flipped.x, spot.y),
        Vec2::new(spot.x, flipped.y),
    ];
    let far = |p: &Vec2| p.distance(skater);
    choices
        .into_iter()
        .find(|p| far(p) >= clear)
        .or_else(|| choices.into_iter().max_by(|a, b| far(a).total_cmp(&far(b))))
        .unwrap_or(spot)
}

/// Brings a cleared practice clearing back after a pause.
#[derive(Debug, Default)]
pub struct Refill {
    left: Option<f32>,
}

impl Refill {
    /// Call after each step; true on the step the clearing was refilled.
    pub fn step(&mut self, game: &mut Game, catalog: &Catalog, dt: f32, cleared: bool) -> bool {
        if cleared {
            self.left = Some(REFILL_SECS);
        }
        let Some(left) = self.left else {
            return false;
        };
        if left > dt {
            self.left = Some(left - dt);
            return false;
        }
        self.left = None;
        // Anything not yet collected stays, and so does the clutter, broken or not.
        let pickups = std::mem::take(&mut game.world.pickups);
        let props = std::mem::take(&mut game.world.props);
        game.world.clear();
        game.world.pickups = pickups;
        game.world.props = props;
        lay_out_around(game, catalog, Some(game.player.pos));
        true
    }
}
