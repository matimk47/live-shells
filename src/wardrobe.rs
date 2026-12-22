//! Outfit slots and stable profile keys. Each slot starts with the original silhouette.
use crate::achievements::{self, Reward};
use crate::persistence::ProfileData;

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
        let options = self.pieces();
        let current = profile.outfit.0[self as usize];
        let index = options
            .iter()
            .position(|p| *p == current)
            .unwrap_or_default();
        for step in 1..=options.len() {
            let i = (index as isize + delta.signum() * step as isize)
                .rem_euclid(options.len() as isize);
            let piece = options[i as usize];
            if piece.locked(profile).is_none() {
                return piece;
            }
        }
        current
    }

    pub fn hints(self, profile: &ProfileData) -> String {
        let lines: Vec<_> = self
            .pieces()
            .iter()
            .filter_map(|piece| {
                let goal = piece.locked(profile)?;
                Some(format!("{} · {}", piece.name(), goal.hint(profile)))
            })
            .collect();
        if lines.is_empty() {
            "All styles unlocked".into()
        } else {
            lines.join("\n")
        }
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
        achievements::holder(Reward::Apparel(self))
            .filter(|goal| !profile.achievements.contains(goal.id))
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
