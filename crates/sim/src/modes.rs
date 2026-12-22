//! Gamemodes, combinable Challenge Seals, and derived `RunRules`.
//! Pure data and deterministic helpers — zero engine dependencies.

use crate::game::COMBO_WINDOW_SECS;
use crate::progression::{ENDLESS_CLIP_DEPTHS, ENDLESS_MAX_CLIP, ENDLESS_START_CLIP};
use crate::registry::Catalog;
use crate::tuning::player::SHIELD_PETALS;
use crate::tuning::shell::MAX_CLIP;
use crate::worldgen::{Rng, WARDEN_INTERVAL};

/// The plain shell every run but the Daily starts with.
pub const STARTING_SHELL: &str = "kinetic_standard";

/// Clip progression thresholds for 20-Chamber Ascent (`3 -> 4 -> 5 -> 6`).
pub const ASCENT_CLIP_DEPTHS: [u32; 3] = [4, 9, 14];
/// Clip progression thresholds for Daily Courtyard (`3 -> 4 -> 5`).
pub const DAILY_CLIP_DEPTHS: [u32; 2] = [3, 6];
/// No extra clip unlocks.
const NO_CLIP_DEPTHS: [u32; 0] = [];

/// Playable run modes launched from the Sanctum Courtyard Hub.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum GameMode {
    /// Chill 3-region loop, Wardens every 5 chambers, unique `2 -> 4` clip, auto-saved.
    #[default]
    Endless,
    /// Structured 20-chamber roguelike run ending on Chamber 20 Warden Finale + Victory.
    /// Enables `3 -> 6` clip, duplicates, and trinket altars after Wardens.
    Ascent,
    /// Back-to-back Sanctum Wardens (6 bosses) scored by clear time and damage taken.
    Gauntlet,
    /// 10-chamber timed sprint with `6.0 s` active-combat combo decay.
    Blitz,
    /// Deterministic UTC date-seeded 10-chamber run shared across all players.
    Daily,
}

impl GameMode {
    pub const ALL: [Self; 5] = [
        Self::Endless,
        Self::Ascent,
        Self::Gauntlet,
        Self::Blitz,
        Self::Daily,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Endless => "endless",
            Self::Ascent => "ascent",
            Self::Gauntlet => "gauntlet",
            Self::Blitz => "blitz",
            Self::Daily => "daily",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Endless => "ENDLESS",
            Self::Ascent => "20-CHAMBER ASCENT",
            Self::Gauntlet => "BOSS GAUNTLET",
            Self::Blitz => "BLITZ",
            Self::Daily => "DAILY RUN",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Endless => "ENDLESS",
            Self::Ascent => "ASCENT",
            Self::Gauntlet => "GAUNTLET",
            Self::Blitz => "BLITZ",
            Self::Daily => "DAILY",
        }
    }

    pub fn max_chambers(self) -> Option<u32> {
        match self {
            Self::Endless => None,
            Self::Ascent => Some(20),
            Self::Gauntlet => Some(6),
            Self::Blitz | Self::Daily => Some(10),
        }
    }
}

/// Display name for the Hades-style total difficulty rating of active Challenge Seals.
pub const BURDEN_LABEL: &str = "BURDEN";

/// Combinable challenge modifiers toggled via the Hub's East Challenge Seal Braziers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum ChallengeSeal {
    PureKinetic = 1 << 0,
    OneShell = 1 << 1,
    GlassPetal = 1 << 2,
    AllRisk = 1 << 3,
    RicochetOnly = 1 << 4,
    LockedLoadout = 1 << 5,
    BowlingAlley = 1 << 6,
    Conductive = 1 << 7,
    GameSpeed = 1 << 8,
    EnemySpeed = 1 << 9,
    FastAttacks = 1 << 10,
    ExtraChargers = 1 << 11,
    MoreBullets = 1 << 12,
    PerfectCatch = 1 << 13,
    HazardDamage = 1 << 14,
}

impl ChallengeSeal {
    pub const ALL: [Self; 15] = [
        Self::PureKinetic,
        Self::OneShell,
        Self::GlassPetal,
        Self::AllRisk,
        Self::RicochetOnly,
        Self::LockedLoadout,
        Self::BowlingAlley,
        Self::Conductive,
        Self::GameSpeed,
        Self::EnemySpeed,
        Self::FastAttacks,
        Self::ExtraChargers,
        Self::MoreBullets,
        Self::PerfectCatch,
        Self::HazardDamage,
    ];

    pub fn bit(self) -> u16 {
        self as u16
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::HazardDamage => "HD",
            Self::PerfectCatch => "PC",
            Self::MoreBullets => "MB",
            Self::ExtraChargers => "EC",
            Self::FastAttacks => "FA",
            Self::EnemySpeed => "ES",
            Self::PureKinetic => "PK",
            Self::OneShell => "OS",
            Self::GlassPetal => "GP",
            Self::AllRisk => "AR",
            Self::RicochetOnly => "RO",
            Self::LockedLoadout => "LL",
            Self::BowlingAlley => "BA",
            Self::Conductive => "CD",
            Self::GameSpeed => "GS",
        }
    }

    // Two-letter aliases keep even a fully ranked run inside the board's 44-character limit.
    fn higher_codes(self) -> Option<[&'static str; 2]> {
        match self {
            Self::AllRisk => Some(["AX", "AY"]),
            Self::RicochetOnly => Some(["RX", "RY"]),
            Self::BowlingAlley => Some(["BX", "BY"]),
            Self::GameSpeed => Some(["GX", "GY"]),
            Self::EnemySpeed => Some(["EX", "EY"]),
            Self::FastAttacks => Some(["FX", "FY"]),
            Self::ExtraChargers => Some(["CX", "CY"]),
            Self::MoreBullets => Some(["MX", "MY"]),
            Self::PerfectCatch => Some(["PX", "PY"]),
            _ => None,
        }
    }

    pub fn max_tier(self) -> u8 {
        if self.higher_codes().is_some() { 3 } else { 1 }
    }

    fn tier_code(self, tier: u8) -> &'static str {
        match (tier, self.higher_codes()) {
            (2, Some([code, _])) | (3, Some([_, code])) => code,
            _ => self.code(),
        }
    }

    /// What the seal adds to every point scored, in percent.
    pub fn bonus_percent(self) -> u32 {
        match self {
            Self::HazardDamage => 15,
            Self::PerfectCatch => 15,
            Self::MoreBullets => 10,
            Self::ExtraChargers => 10,
            Self::FastAttacks => 10,
            Self::EnemySpeed => 10,
            Self::GlassPetal | Self::RicochetOnly | Self::OneShell => 15,
            Self::PureKinetic | Self::AllRisk | Self::GameSpeed => 10,
            Self::LockedLoadout | Self::BowlingAlley | Self::Conductive => 5,
        }
    }

    /// Difficulty rating per tier (Hades-style Heat), in whole points (1–3).
    pub fn burden(self) -> u32 {
        self.bonus_percent() / 5
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::HazardDamage => "Hazard Damage",
            Self::PerfectCatch => "Perfect Catch",
            Self::MoreBullets => "More Bullets",
            Self::ExtraChargers => "Extra Chargers",
            Self::FastAttacks => "Fast Attacks",
            Self::EnemySpeed => "Enemy Speed",
            Self::PureKinetic => "Basic Shells",
            Self::OneShell => "One Shell",
            Self::GlassPetal => "One Hit",
            Self::AllRisk => "Extra Enemies",
            Self::RicochetOnly => "Bank Shots",
            Self::LockedLoadout => "No Swapping",
            Self::BowlingAlley => "Bowling Alley",
            Self::Conductive => "Shock Shells",
            Self::GameSpeed => "Game Speed",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            Self::HazardDamage => "Hazards and reflected bullets can hurt you",
            Self::PerfectCatch => "Ordinary catches cost a petal",
            Self::MoreBullets => "Enemy volleys fire a second wave",
            Self::ExtraChargers => "Two Ember-Chargers join each chamber",
            Self::FastAttacks => "Enemy attacks and reloads run 30% faster",
            Self::EnemySpeed => "Enemies move 30% faster",
            Self::PureKinetic => "Only the plain starting shell",
            Self::OneShell => "You carry just one shell",
            Self::GlassPetal => "A single hit and you fall",
            Self::AllRisk => "Every chamber has more enemies",
            Self::RicochetOnly => "Shells only hurt after a bounce",
            Self::LockedLoadout => "Bring Practice shells; doors never swap",
            Self::BowlingAlley => "Two extra boulders per chamber",
            Self::Conductive => "Every shell gives an electric shock",
            Self::GameSpeed => "Combat runs 25% faster",
        }
    }
}

/// Low 16 bits retain the original seal mask. The next two masks mark tiers II and III.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SealSet(u64);

impl SealSet {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self((1 << ChallengeSeal::ALL.len()) - 1);

    pub const fn single(seal: ChallengeSeal) -> Self {
        Self(seal as u64)
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn has(self, seal: ChallengeSeal) -> bool {
        (self.0 & u64::from(seal.bit())) != 0
    }

    pub fn tier(self, seal: ChallengeSeal) -> u8 {
        let bit = u64::from(seal.bit());
        if self.0 & (bit << 32) != 0 {
            3
        } else if self.0 & (bit << 16) != 0 {
            2
        } else {
            u8::from(self.has(seal))
        }
    }

    fn set_tier(&mut self, seal: ChallengeSeal, tier: u8) {
        let bit = u64::from(seal.bit());
        self.0 &= !(bit | bit << 16 | bit << 32);
        if tier > 0 {
            self.0 |= bit | (bit << (16 * (tier - 1)));
        }
    }

    pub fn toggle(&mut self, seal: ChallengeSeal) {
        self.set_tier(seal, u8::from(!self.has(seal)));
    }

    pub fn cycle(&mut self, seal: ChallengeSeal) {
        self.set_tier(seal, (self.tier(seal) + 1) % (seal.max_tier() + 1));
    }

    pub fn unlocked(self, open: Self) -> Self {
        let mask = open.0 & 0xffff;
        Self(self.0 & (mask | mask << 16 | mask << 32))
    }

    pub fn count(self) -> u32 {
        (self.0 & 0xffff).count_ones()
    }

    pub fn description(self, seal: ChallengeSeal) -> &'static str {
        use ChallengeSeal::*;
        match (seal, self.tier(seal)) {
            (AllRisk, 2) => "Two extra squads in regular chambers",
            (AllRisk, 3) => "Three extra squads in regular chambers",
            (RicochetOnly, 2) => "Shells only hurt after two bounces",
            (RicochetOnly, 3) => "Shells only hurt after three bounces",
            (BowlingAlley, 2) => "Four extra boulders per chamber",
            (BowlingAlley, 3) => "Six extra boulders per chamber",
            (GameSpeed, 2) => "Combat runs 50% faster",
            (GameSpeed, 3) => "Combat runs 75% faster",
            (EnemySpeed, 2) => "Enemies move 60% faster",
            (EnemySpeed, 3) => "Enemies move 90% faster",
            (FastAttacks, 2) => "Enemy attacks and reloads run 60% faster",
            (FastAttacks, 3) => "Enemy attacks and reloads run 90% faster",
            (ExtraChargers, 2) => "Four Ember-Chargers join each chamber",
            (ExtraChargers, 3) => "Six Ember-Chargers join each chamber",
            (MoreBullets, 2) => "Enemy volleys fire three waves",
            (MoreBullets, 3) => "Enemy volleys fire four waves",
            (PerfectCatch, 2) => "Ordinary catches hurt · 25% less time",
            (PerfectCatch, 3) => "Ordinary catches hurt · 50% less time",
            _ => seal.desc(),
        }
    }

    /// The marginal score bonus when this seal is enabled alongside this selection.
    pub fn bonus_percent(self, seal: ChallengeSeal) -> u32 {
        if seal == ChallengeSeal::LockedLoadout && self.has(ChallengeSeal::PureKinetic) {
            return 0;
        }
        seal.bonus_percent() * u32::from(self.tier(seal).max(1))
    }

    /// The marginal difficulty rating (`BURDEN_LABEL`) contributed by `seal`.
    pub fn burden_of(self, seal: ChallengeSeal) -> u32 {
        self.bonus_percent(seal) / 5
    }

    /// Total difficulty rating (`BURDEN_LABEL`) across all active seals.
    pub fn burden(self) -> u32 {
        ChallengeSeal::ALL
            .into_iter()
            .filter(|&s| self.has(s))
            .map(|seal| self.burden_of(seal))
            .sum()
    }

    /// What scores are multiplied by, in percent: 100 with no seals, and the bonuses add up.
    pub fn score_percent(self) -> u32 {
        100 + ChallengeSeal::ALL
            .into_iter()
            .filter(|&s| self.has(s))
            .map(|seal| self.bonus_percent(seal))
            .sum::<u32>()
    }

    /// The set a `key` was made from. Codes it does not know are left out.
    pub fn from_key(key: &str) -> Self {
        let mut result = Self::NONE;
        for code in key.split('+') {
            if let Some((seal, tier)) = Self::decode(code) {
                result.set_tier(seal, tier);
            }
        }
        result
    }

    pub fn decode(code: &str) -> Option<(ChallengeSeal, u8)> {
        ChallengeSeal::ALL.into_iter().find_map(|seal| {
            (1..=seal.max_tier())
                .find(|&tier| seal.tier_code(tier) == code)
                .map(|tier| (seal, tier))
        })
    }

    /// Deterministic compact key for leaderboards (empty when no seals are active).
    pub fn key(self) -> String {
        if self.is_empty() {
            return String::new();
        }
        ChallengeSeal::ALL
            .into_iter()
            .filter(|&s| self.has(s))
            .map(|s| s.tier_code(self.tier(s)))
            .collect::<Vec<_>>()
            .join("+")
    }

    /// Short human-readable summary for Hub prompts & Victory screens.
    pub fn label(self) -> String {
        if self.is_empty() {
            return "NO CHALLENGES".into();
        }
        if self.count() == 1
            && let Some(seal) = ChallengeSeal::ALL.into_iter().find(|&s| self.has(s))
        {
            let tier = self.tier(seal);
            if tier > 1 {
                return format!("{} · TIER {tier}", seal.label().to_uppercase());
            }
            return seal.label().to_uppercase();
        }
        format!("{} CHALLENGES", self.count())
    }
}

/// Resolved ruleset controlling clip growth, Wardens, combo decay, seals, and completion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunRules {
    pub mode: GameMode,
    pub seals: SealSet,
    pub start_clip: usize,
    pub max_clip: usize,
    pub clip_depths: &'static [u32],
    /// Total chambers required for Victory (`None` for Endless).
    pub max_chambers: Option<u32>,
    /// True when doors prioritize unique shells not yet in the clip.
    pub unique_shells: bool,
    /// True when cleared Warden chambers raise a Trinket Altar.
    pub allow_mods: bool,
    /// True when every clearing is a Sanctum Warden encounter.
    pub all_wardens: bool,
    /// Optional active-combat combo decay window.
    pub combo_decay_secs: Option<f32>,
    pub max_petals: u8,
    pub force_risk: bool,
    pub ricochet_only: bool,
    pub locked_loadout: bool,
    pub extra_boulders: bool,
    pub all_conductive: bool,
    pub pure_kinetic: bool,
    /// Only unmodified Endless saves to the Resume Gate slot.
    pub saves_progress: bool,
}

impl Default for RunRules {
    fn default() -> Self {
        Self::for_mode(GameMode::Endless, SealSet::NONE)
    }
}

impl RunRules {
    pub fn for_mode(mode: GameMode, seals: SealSet) -> Self {
        let (start_clip, max_clip, clip_depths, unique_shells, allow_mods, all_wardens, decay) =
            match mode {
                GameMode::Endless => (
                    ENDLESS_START_CLIP,
                    ENDLESS_MAX_CLIP,
                    &ENDLESS_CLIP_DEPTHS[..],
                    true,
                    true,
                    false,
                    None,
                ),
                GameMode::Ascent => (3, 6, &ASCENT_CLIP_DEPTHS[..], false, true, false, None),
                GameMode::Gauntlet => (4, 4, &NO_CLIP_DEPTHS[..], true, true, true, None),
                GameMode::Blitz => (
                    4,
                    4,
                    &NO_CLIP_DEPTHS[..],
                    true,
                    false,
                    false,
                    Some(COMBO_WINDOW_SECS),
                ),
                GameMode::Daily => (
                    3,
                    5,
                    &DAILY_CLIP_DEPTHS[..],
                    false,
                    true,
                    false,
                    Some(COMBO_WINDOW_SECS),
                ),
            };

        let one_shell = seals.has(ChallengeSeal::OneShell);
        let glass_petal = seals.has(ChallengeSeal::GlassPetal);
        let pure_kinetic = seals.has(ChallengeSeal::PureKinetic);

        Self {
            mode,
            seals,
            start_clip: if one_shell { 1 } else { start_clip },
            max_clip: if one_shell { 1 } else { max_clip },
            clip_depths: if one_shell {
                &NO_CLIP_DEPTHS[..]
            } else {
                clip_depths
            },
            max_chambers: mode.max_chambers(),
            unique_shells,
            allow_mods: allow_mods && !pure_kinetic,
            all_wardens,
            combo_decay_secs: decay,
            max_petals: if glass_petal { 1 } else { SHIELD_PETALS as u8 },
            force_risk: seals.has(ChallengeSeal::AllRisk),
            ricochet_only: seals.has(ChallengeSeal::RicochetOnly),
            locked_loadout: seals.has(ChallengeSeal::LockedLoadout),
            extra_boulders: seals.has(ChallengeSeal::BowlingAlley),
            all_conductive: seals.has(ChallengeSeal::Conductive),
            pure_kinetic,
            saves_progress: mode == GameMode::Endless && seals.is_empty(),
        }
    }

    pub fn clip_size(&self, depth: u32) -> usize {
        let gained = self.clip_depths.iter().filter(|&&d| depth >= d).count();
        (self.start_clip + gained)
            .min(self.max_clip)
            .clamp(1, MAX_CLIP)
    }

    pub fn is_warden_depth(&self, depth: u32) -> bool {
        if self.all_wardens {
            return true;
        }
        // In 20-Chamber Ascent, depth 19 (Chamber 20) is the Sanctum Finale Warden.
        if let Some(total) = self.max_chambers
            && self.mode == GameMode::Ascent
            && depth + 1 == total
        {
            return true;
        }
        depth > 0 && depth.is_multiple_of(WARDEN_INTERVAL)
    }

    /// True when clearing the chamber at `depth` completes the run with Victory.
    pub fn is_finale_depth(&self, depth: u32) -> bool {
        self.max_chambers.is_some_and(|total| depth + 1 >= total)
    }

    pub fn challenge_key(&self) -> String {
        self.seals.key()
    }
}

/// Deterministic seed for a UTC calendar day (`YYYYMMDD` mixed via SplitMix64).
pub fn daily_seed(year: u32, month: u32, day: u32) -> u64 {
    let packed = u64::from(year) * 10_000 + u64::from(month) * 100 + u64::from(day);
    let mut z = packed.wrapping_add(0xD6E8_FEB8_6659_FD93);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)).max(1)
}

/// How many challenges a day sets, and the most burden they may add up to.
const DAILY_SEALS: usize = 2;
const DAILY_MAX_BURDEN: u32 = 5;

/// The challenges everyone plays under on the day `seed` belongs to, earned or not.
pub fn daily_seals(seed: u64) -> SealSet {
    // The day also picks the shells, so what takes them away stays out.
    let mut pool: Vec<ChallengeSeal> = ChallengeSeal::ALL
        .into_iter()
        .filter(|seal| {
            !matches!(
                seal,
                ChallengeSeal::PureKinetic | ChallengeSeal::OneShell | ChallengeSeal::LockedLoadout
            )
        })
        .collect();
    shuffle(&mut pool, seed ^ 0x5EA1);
    let mut set = SealSet::NONE;
    for seal in pool {
        let mut with = set;
        with.toggle(seal);
        if with.burden() <= DAILY_MAX_BURDEN {
            set = with;
        }
        if set.count() as usize == DAILY_SEALS {
            break;
        }
    }
    set
}

/// The shells everyone starts with on the day `seed` belongs to, in firing order: all
/// different, and none of them the plain one.
pub fn daily_shells(seed: u64, catalog: &Catalog) -> Vec<String> {
    let mut ids: Vec<String> = catalog
        .content
        .shells
        .iter()
        .filter(|s| s.id != STARTING_SHELL)
        .map(|s| s.id.clone())
        .collect();
    ids.sort();
    shuffle(&mut ids, seed ^ 0x10AD);
    ids.truncate(RunRules::for_mode(GameMode::Daily, SealSet::NONE).start_clip);
    ids
}

fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut rng = Rng::new(seed);
    for i in (1..items.len()).rev() {
        items.swap(i, rng.below(i + 1));
    }
}

/// Converts Unix epoch seconds to UTC `(year, month, day)` using Howard Hinnant's civil-from-days
/// algorithm (no external time crate needed).
pub fn utc_date_from_unix_secs(secs: u64) -> (u32, u32, u32) {
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year as u32, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_clip_and_warden_rules_match_design() {
        let endless = RunRules::for_mode(GameMode::Endless, SealSet::NONE);
        assert_eq!(endless.clip_size(0), 2);
        assert_eq!(endless.clip_size(6), 3);
        assert_eq!(endless.clip_size(11), 4);
        assert_eq!(endless.combo_decay_secs, None);
        assert!(endless.saves_progress);

        let ascent = RunRules::for_mode(GameMode::Ascent, SealSet::NONE);
        assert_eq!(ascent.clip_size(0), 3);
        assert_eq!(ascent.clip_size(4), 4);
        assert_eq!(ascent.clip_size(9), 5);
        assert_eq!(ascent.clip_size(14), 6);
        assert!(ascent.allow_mods);
        assert!(!ascent.unique_shells);
        assert!(ascent.is_warden_depth(19));
        assert!(ascent.is_finale_depth(19));
        assert!(!ascent.is_finale_depth(18));

        let gauntlet = RunRules::for_mode(GameMode::Gauntlet, SealSet::NONE);
        assert!(gauntlet.all_wardens);
        assert!(gauntlet.is_warden_depth(0));
        assert!(gauntlet.is_finale_depth(5));

        let blitz = RunRules::for_mode(GameMode::Blitz, SealSet::NONE);
        assert_eq!(blitz.combo_decay_secs, Some(COMBO_WINDOW_SECS));
        assert!(blitz.is_finale_depth(9));
    }

    #[test]
    fn seal_keys_preserve_old_bits_and_round_trip_all_combinations() {
        let legacy = "PK+OS+GP+AR+RO+LL+BA+CD";
        assert_eq!(SealSet(255).key(), legacy);
        assert_eq!(SealSet::from_key(legacy), SealSet(255));
        assert_eq!(SealSet::ALL.key().len(), 44);

        for bits in 0..=SealSet::ALL.0 {
            let seals = SealSet(bits);
            assert_eq!(SealSet::from_key(&seals.key()), seals);
        }
        assert_eq!(SealSet::from_key("PK+LL").score_percent(), 110);
        assert_eq!(SealSet::from_key("LL").score_percent(), 105);
        assert_eq!(
            SealSet::from_key("GS+ES+FA+EC+MB+PC+HD").score_percent(),
            180
        );
    }

    #[test]
    fn tiers_cycle_without_inflating_seal_counts_or_leaderboard_keys() {
        let mut max = SealSet::NONE;
        for seal in ChallengeSeal::ALL {
            let mut selected = SealSet::NONE;
            for tier in 1..=seal.max_tier() {
                selected.cycle(seal);
                max.cycle(seal);
                assert_eq!(selected.tier(seal), tier);
                assert_eq!(selected.count(), 1);
                assert_eq!(
                    selected.score_percent(),
                    100 + seal.bonus_percent() * u32::from(tier)
                );
                assert_eq!(SealSet::from_key(&selected.key()), selected);
                assert_eq!(max.unlocked(SealSet::single(seal)), selected);
            }
            selected.cycle(seal);
            assert_eq!(selected, SealSet::NONE);
        }
        assert_eq!(max.count(), 15);
        assert_eq!(max.key().len(), 44);
        assert_eq!(max.score_percent(), 445);
        assert_eq!(max.burden(), 69);
        assert_eq!(SealSet::from_key("PK+LL").burden(), 2);
        assert_eq!(SealSet::from_key("LL").burden(), 1);
        assert_eq!(SealSet::NONE.burden(), 0);
        assert_eq!(SealSet::from_key(&max.key()), max);
        assert_eq!(max.unlocked(SealSet::ALL), max);
        assert_eq!(max.unlocked(SealSet::NONE), SealSet::NONE);
    }

    #[test]
    fn seals_combine_and_override_rules_cleanly() {
        let mut seals = SealSet::NONE;
        seals.toggle(ChallengeSeal::OneShell);
        seals.toggle(ChallengeSeal::GlassPetal);
        seals.toggle(ChallengeSeal::RicochetOnly);
        assert_eq!(seals.key(), "OS+GP+RO");
        assert_eq!(SealSet::from_key("OS+GP+RO"), seals);
        assert_eq!(SealSet::from_key(""), SealSet::NONE);
        assert_eq!(seals.score_percent(), 145);
        assert_eq!(SealSet::NONE.score_percent(), 100);

        let rules = RunRules::for_mode(GameMode::Ascent, seals);
        assert_eq!(rules.clip_size(20), 1);
        assert_eq!(rules.max_petals, 1);
        assert!(rules.ricochet_only);
        assert!(!rules.saves_progress);
    }

    #[test]
    fn every_day_sets_two_challenges_and_three_special_shells() {
        let catalog = Catalog::load(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/content"
        )))
        .expect("shipped content loads");
        let mut seals_seen = std::collections::BTreeSet::new();
        let mut shells_seen = std::collections::BTreeSet::new();
        for day in 0..365 {
            let (y, m, d) = utc_date_from_unix_secs(1_798_000_000 + day * 86_400);
            let seed = daily_seed(y, m, d);
            let seals = daily_seals(seed);
            assert_eq!(seals, daily_seals(seed));
            assert_eq!(seals.count(), 2, "{y}-{m}-{d}");
            assert!(seals.burden() <= DAILY_MAX_BURDEN);
            seals_seen.insert(seals.key());
            let shells = daily_shells(seed, &catalog);
            assert_eq!(shells.len(), 3);
            assert!(shells.iter().all(|id| id != STARTING_SHELL));
            let unique: std::collections::BTreeSet<_> = shells.iter().collect();
            assert_eq!(unique.len(), 3);
            shells_seen.insert(shells);
        }
        assert!(seals_seen.len() > 30, "{}", seals_seen.len());
        assert!(shells_seen.len() > 60, "{}", shells_seen.len());
    }

    #[test]
    fn daily_seed_and_utc_date_are_deterministic() {
        assert_eq!(utc_date_from_unix_secs(0), (1970, 1, 1));
        assert_eq!(utc_date_from_unix_secs(1_700_000_000), (2023, 11, 14));
        assert_eq!(daily_seed(2026, 12, 20), daily_seed(2026, 12, 20));
        assert_ne!(daily_seed(2026, 12, 20), daily_seed(2026, 12, 21));
    }
}
