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

/// Fixtures put back where they belong a while after they are destroyed or knocked away, for the
/// practice hall beside the courtyard.
#[derive(Debug, Default)]
pub struct Toys(Vec<Toy>);

#[derive(Debug)]
struct Toy {
    id: &'static str,
    at: Vec2,
    facing: Vec2,
    uid: Option<u32>,
    gone_for: f32,
}

impl Toys {
    /// Puts one of each `(content id, spot, facing)` out.
    pub fn place(game: &mut Game, catalog: &Catalog, spots: &[(&'static str, Vec2, Vec2)]) -> Self {
        Self(
            spots
                .iter()
                .map(|&(id, at, facing)| Toy {
                    id,
                    at,
                    facing,
                    uid: game.spawn_entity(catalog, id, at, facing),
                    gone_for: 0.0,
                })
                .collect(),
        )
    }

    /// Call after each step.
    pub fn step(&mut self, game: &mut Game, catalog: &Catalog, dt: f32) {
        for toy in &mut self.0 {
            let standing = toy
                .uid
                .is_some_and(|uid| game.world.bodies().any(|b| b.uid == uid && b.alive()));
            if standing {
                toy.gone_for = 0.0;
                continue;
            }
            toy.gone_for += dt;
            if toy.gone_for >= REFILL_SECS && game.player.pos.distance(toy.at) >= KEEP_CLEAR {
                toy.uid = game.spawn_entity(catalog, toy.id, toy.at, toy.facing);
                toy.gone_for = 0.0;
            }
        }
    }
}

/// How close the skater has to step to take a shell from its stand.
pub const STAND_REACH: f32 = 1.2;

/// Stands that hand the skater a shell to try, in the practice hall.
#[derive(Debug, Default)]
pub struct Stands {
    stands: Vec<(String, Vec2)>,
    /// The stand being stood on, so that staying there takes its shell only once.
    on: Option<usize>,
}

impl Stands {
    pub fn new(stands: Vec<(String, Vec2)>) -> Self {
        Self { stands, on: None }
    }

    pub fn spots(&self) -> &[(String, Vec2)] {
        &self.stands
    }

    /// Call after each step. Loads the shell just stepped onto into the slot that fires next,
    /// waiting if every shell is out, and returns that slot and the shell's id.
    pub fn step(&mut self, game: &mut Game, catalog: &Catalog) -> Option<(usize, &str)> {
        let under = self
            .stands
            .iter()
            .position(|(_, at)| at.distance(game.player.pos) <= STAND_REACH);
        let Some(under) = under else {
            self.on = None;
            return None;
        };
        if self.on == Some(under) {
            return None;
        }
        let slot = game.next_shell()?;
        self.on = Some(under);
        let id = &self.stands[under].0;
        if *game.kits[slot].id == **id || !game.load_shell(slot, catalog, id) {
            return None;
        }
        Some((slot, id))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::arena::Arena;

    #[test]
    fn a_stand_loads_its_shell_once_per_visit() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/content");
        let catalog = Catalog::load(&root).expect("shipped content loads");
        let mut game = Game::new(Arena::default(), Vec2::ZERO);
        let mut stands = Stands::new(vec![("heavy_slug".into(), Vec2::ZERO)]);
        game.player.pos = Vec2::new(5.0, 0.0);
        assert_eq!(stands.step(&mut game, &catalog), None);

        game.player.pos = Vec2::ZERO;
        assert_eq!(stands.step(&mut game, &catalog), Some((0, "heavy_slug")));
        assert_eq!(&*game.kits[0].id, "heavy_slug");
        game.load_shell(0, &catalog, "arc_shell");
        assert_eq!(
            stands.step(&mut game, &catalog),
            None,
            "still standing on it"
        );

        game.player.pos = Vec2::new(5.0, 0.0);
        stands.step(&mut game, &catalog);
        game.player.pos = Vec2::ZERO;
        assert!(stands.step(&mut game, &catalog).is_some());
    }

    #[test]
    fn a_destroyed_toy_comes_back_once_the_skater_stands_clear() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/content");
        let catalog = Catalog::load(&root).expect("shipped content loads");
        let mut game = Game::new(Arena::default(), Vec2::new(30.0, 0.0));
        let at = Vec2::ZERO;
        let mut toys = Toys::place(&mut game, &catalog, &[("amber_crystal", at, Vec2::Y)]);
        let count = |game: &Game| game.world.bodies().filter(|b| b.alive()).count();
        assert_eq!(count(&game), 1);

        game.world.entities.clear();
        game.player.pos = Vec2::new(1.0, 0.0);
        for _ in 0..10 {
            toys.step(&mut game, &catalog, REFILL_SECS);
        }
        assert_eq!(count(&game), 0, "not underfoot");

        game.player.pos = Vec2::new(30.0, 0.0);
        toys.step(&mut game, &catalog, REFILL_SECS);
        assert_eq!(count(&game), 1);
        toys.step(&mut game, &catalog, REFILL_SECS);
        assert_eq!(count(&game), 1, "only one of it");
    }
}
