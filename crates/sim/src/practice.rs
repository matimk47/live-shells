//! The practice clearing: one of every hazard and enemy, laid out to be tried. The generator
//! takes over from this in Phase 5.

use glam::Vec2;

use crate::game::Game;
use crate::registry::Catalog;

/// Spots relative to the middle of the wide basin, with the way each thing faces.
type Spot = ((f32, f32), (f32, f32));

/// Hazards in catalog order; extra ones reuse the spots further in.
const HAZARD_SPOTS: [Spot; 6] = [
    ((10.0, -6.0), (0.0, 1.0)),
    ((11.0, 4.0), (0.0, 1.0)),
    ((2.0, -5.5), (0.6, 0.8)),
    ((4.0, 3.5), (-1.0, -0.6)),
    ((-10.0, 1.0), (0.0, 1.0)),
    ((-7.0, 6.0), (0.0, 1.0)),
];

/// All of these are well clear of the entrance.
const FOE_SPOTS: [Spot; 4] = [
    ((9.0, -1.0), (0.0, 1.0)),
    ((-10.0, -6.0), (0.0, 1.0)),
    ((-3.0, -3.0), (0.0, 1.0)),
    ((0.0, -9.0), (0.0, 1.0)),
];

/// Fills the clearing from the catalog, so a new `.ron` file shows up without code.
pub fn lay_out(game: &mut Game, catalog: &Catalog) {
    let content = &catalog.content;
    for (list, spots) in [
        (&content.hazards, &HAZARD_SPOTS[..]),
        (&content.enemies, &FOE_SPOTS[..]),
    ] {
        for (i, def) in list.iter().enumerate() {
            let ((x, y), facing) = spots[i % spots.len()];
            // A second pass over the spots sits a little to the side.
            let lap = (i / spots.len()) as f32;
            let spot = game.arena.center() + Vec2::new(x + lap * 2.5, y);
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
