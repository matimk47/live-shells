//! Outfit slots and stable profile keys. Each slot starts with the original silhouette.
use crate::achievements::{self, Reward};
use crate::persistence::{CLOAK_PRESETS, ProfileData, ProfileFinish};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Head,
    Shoulders,
    Skates,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Piece {
    #[default]
    Plain,
    Sunhat,
    Antlers,
    Crown,
    Guards,
    Wings,
    Spines,
    Blades,
    Talons,
    Fins,
}

/// The next option after `current` that is open, going round and skipping the rest.
fn next_open<T: Copy + PartialEq>(
    options: &[T],
    current: T,
    delta: isize,
    open: impl Fn(T) -> bool,
) -> T {
    let count = options.len() as isize;
    let index = options.iter().position(|o| *o == current).unwrap_or(0) as isize;
    (1..=count)
        .map(|step| options[(index + delta.signum() * step).rem_euclid(count) as usize])
        .find(|&option| open(option))
        .unwrap_or(current)
}

/// What each locked option asks for, a line each.
fn hints(
    profile: &ProfileData,
    options: impl IntoIterator<Item = (&'static str, Reward)>,
) -> String {
    let lines: Vec<_> = options
        .into_iter()
        .filter_map(|(name, reward)| {
            let goal = achievements::missing(profile, reward)?;
            Some(format!("{name} · {}", goal.hint(profile)))
        })
        .collect();
    if lines.is_empty() {
        "All styles unlocked".into()
    } else {
        lines.join("\n")
    }
}

pub fn next_cloak(profile: &ProfileData, delta: isize) -> [u8; 3] {
    let colours = CLOAK_PRESETS.map(|(_, rgb)| rgb);
    next_open(&colours, profile.cloak_color, delta, |rgb| {
        CLOAK_PRESETS
            .iter()
            .filter(|(_, c)| *c == rgb)
            .all(|(name, _)| achievements::missing(profile, Reward::Cloak(name)).is_none())
    })
}

pub fn next_finish(profile: &ProfileData, delta: isize) -> ProfileFinish {
    next_open(&ProfileFinish::ALL, profile.finish, delta, |f| {
        achievements::missing(profile, Reward::Finish(f)).is_none()
    })
}

pub fn cloak_hints(profile: &ProfileData) -> String {
    hints(
        profile,
        CLOAK_PRESETS.map(|(name, _)| (name, Reward::Cloak(name))),
    )
}

pub fn finish_hints(profile: &ProfileData) -> String {
    hints(
        profile,
        ProfileFinish::ALL.map(|f| (f.label(), Reward::Finish(f))),
    )
}

/// The colour the `n`th profile starts in: a different one each time, from those nobody has
/// to earn.
pub fn starting_cloak(n: usize) -> [u8; 3] {
    let free: Vec<[u8; 3]> = CLOAK_PRESETS
        .iter()
        .filter(|(name, _)| achievements::holder(Reward::Cloak(name)).is_none())
        .map(|&(_, rgb)| rgb)
        .collect();
    free[n % free.len()]
}

impl Slot {
    pub const ALL: [Self; 3] = [Self::Head, Self::Shoulders, Self::Skates];
    pub fn label(self) -> &'static str {
        match self {
            Self::Head => "Headwear",
            Self::Shoulders => "Shoulders",
            Self::Skates => "Skates",
        }
    }
    pub fn next(self, profile: &ProfileData, delta: isize) -> Piece {
        let current = profile.outfit.0[self as usize];
        next_open(&self.pieces(), current, delta, |p| {
            p.locked(profile).is_none()
        })
    }

    pub fn hints(self, profile: &ProfileData) -> String {
        hints(
            profile,
            self.pieces().map(|p| (p.name(), Reward::Apparel(p))),
        )
    }

    pub fn pieces(self) -> [Piece; 4] {
        use Piece::*;
        match self {
            Self::Head => [Plain, Sunhat, Antlers, Crown],
            Self::Shoulders => [Plain, Guards, Wings, Spines],
            Self::Skates => [Plain, Blades, Talons, Fins],
        }
    }
}

impl Piece {
    fn locked(self, profile: &ProfileData) -> Option<&'static achievements::Achievement> {
        achievements::missing(profile, Reward::Apparel(self))
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Plain => "Original",
            Self::Sunhat => "Sun Hat",
            Self::Antlers => "Antlers",
            Self::Crown => "Sun Crown",
            Self::Guards => "Guard Plates",
            Self::Wings => "Ivory Wings",
            Self::Spines => "Crystal Spines",
            Self::Blades => "Long Blades",
            Self::Talons => "Talons",
            Self::Fins => "Winged Heels",
        }
    }
}

/// Worn in a staged demo in place of the profile's own outfit, which is left alone.
#[derive(bevy::prelude::Resource)]
pub struct StagedOutfit(pub Outfit);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outfit(pub [Piece; 3]);

impl Outfit {
    pub fn decode(value: &str) -> Self {
        let mut outfit = Self::default();
        for (slot, name) in Slot::ALL.into_iter().zip(value.split(',')) {
            if let Some(piece) = slot.pieces().into_iter().find(|p| p.name() == name) {
                outfit.0[slot as usize] = piece;
            }
        }
        outfit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_slot_has_a_free_alternative_and_two_earned_pieces() {
        for slot in Slot::ALL {
            let mut profile = ProfileData::new("p1", "Skater", 0);
            let [plain, free, first, second] = slot.pieces();
            assert_eq!(slot.next(&profile, -1), free);
            profile.outfit.0[slot as usize] = free;
            assert_eq!(slot.next(&profile, 1), plain);
            for item in [first, second] {
                let goal = item.locked(&profile).unwrap();
                assert!(slot.hints(&profile).contains(item.name()));
                profile.raise_stat(goal.stat, goal.goal);
                assert!(
                    achievements::grant(&mut profile)
                        .iter()
                        .any(|a| a.id == goal.id)
                );
                assert_eq!(slot.next(&profile, 1), item);
                profile.outfit.0[slot as usize] = item;
                assert_eq!(ProfileData::decode(&profile.encode()).unwrap(), profile);
            }
            assert_eq!(slot.next(&profile, 1), plain);
        }
    }

    #[test]
    fn cloak_colours_and_finishes_are_earned() {
        let mut p = ProfileData::new("p1", "Skater", 0);
        assert_eq!(next_finish(&p, 1), ProfileFinish::Matte);
        assert_eq!(
            finish_hints(&p).lines().count(),
            ProfileFinish::ALL.len() - 1
        );
        let free = CLOAK_PRESETS.len() - cloak_hints(&p).lines().count();
        assert_eq!(free, 3);
        for n in 0..free {
            assert_eq!(p.cloak_color, starting_cloak(n));
            p.cloak_color = next_cloak(&p, 1);
        }
        assert_eq!(p.cloak_color, starting_cloak(0));

        let rewards = CLOAK_PRESETS
            .map(|(name, _)| Reward::Cloak(name))
            .into_iter()
            .chain(ProfileFinish::ALL.map(Reward::Finish));
        for goal in rewards.filter_map(achievements::holder) {
            p.raise_stat(goal.stat, goal.goal);
        }
        achievements::grant(&mut p);
        assert_eq!(next_finish(&p, -1), ProfileFinish::Negative);
        assert_eq!(next_cloak(&p, -1), CLOAK_PRESETS[CLOAK_PRESETS.len() - 1].1);
        assert_eq!(cloak_hints(&p), "All styles unlocked");
    }

    #[test]
    fn a_colour_worn_before_it_had_to_be_earned_is_kept() {
        let mut p = ProfileData::new("p1", "Skater", 0);
        p.cloak_color = CLOAK_PRESETS[5].1;
        p.finish = ProfileFinish::Gold;
        achievements::backfill(&mut p);
        assert_eq!(p.cloak_color, CLOAK_PRESETS[5].1);
        assert_eq!(p.finish, ProfileFinish::Gold);
    }

    #[test]
    fn older_profiles_keep_their_look_and_get_credit_for_earned_apparel() {
        let mut p = ProfileData::decode("version=1\nid=p1\nwardens_defeated=5\n").unwrap();
        assert_eq!(p.outfit, Outfit::default());
        achievements::backfill(&mut p);
        assert_eq!(Slot::Head.next(&p, -1), Piece::Crown);
        assert_eq!(
            Outfit::decode("Talons,Missing,Long Blades").0,
            [Piece::Plain, Piece::Plain, Piece::Blades]
        );
    }
}
