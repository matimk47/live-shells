//! Every achievement: what it asks for, what it unseals, and the stats it is measured against.
//! Nothing here watches the game; `tricks.rs` counts and `backfill` / `grant` decide.

use sim::modes::{ChallengeSeal, GameMode, SealSet};

use crate::persistence::ProfileData;
use crate::wardrobe::Piece;

/// A number kept for each profile across sessions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stat {
    /// Chambers cleared, all runs together.
    Chambers,
    /// The furthest chamber reached in one run, counting from 1.
    Reach,
    RiskChambers,
    Wardens,
    Bastion,
    Pendulums,
    Weaver,
    FlawlessWardens,
    Perfects,
    Skewer2,
    Skewer3,
    Skewer4,
    CloseCalls,
    ShellsCarried,
    Boulders,
    Punts,
    Chains,
    Props,
    Walls,
    Bounces,
    Combo,
    Score,
    Unscathed,
    Kills,
    ReflectedKills,
    RunsStarted,
    RunsLost,
    ModeStarts(GameMode),
    PlayNanos,
    Shots,
    ChargedShots,
    Recalls,
    Catches,
    Recoveries,
    ShellHits,
    Dashes,
    HitsTaken,
    PetalsLost,
    PetalsRegrown,
    Traps,
    Blasts,
    ShotsBroken,
    ShotsConverted,
    Trinkets,
    LongestTrickChain,
    MostKillsAtOnce,
    BestRecall,
    BestClearStreak,
    LongestRunMillis,
    FastestWinMillis(GameMode),
    ChallengeVariety,
    Win(GameMode),
    SealChambers(ChallengeSeal),
    /// The most seals active on a chamber that was cleared.
    SealStack,
}

impl Stat {
    pub fn key(self) -> String {
        let fixed = match self {
            Self::Chambers => "chambers",
            Self::Reach => "reach",
            Self::RiskChambers => "risk_chambers",
            Self::Wardens => "wardens",
            Self::Bastion => "bastion",
            Self::Pendulums => "pendulums",
            Self::Weaver => "weaver",
            Self::FlawlessWardens => "flawless_wardens",
            Self::Perfects => "perfects",
            Self::Skewer2 => "skewer2",
            Self::Skewer3 => "skewer3",
            Self::Skewer4 => "skewer4",
            Self::CloseCalls => "close_calls",
            Self::ShellsCarried => "shells_carried",
            Self::Boulders => "boulders",
            Self::Punts => "punts",
            Self::Chains => "chains",
            Self::Props => "props",
            Self::Walls => "walls",
            Self::Bounces => "bounces",
            Self::Combo => "combo",
            Self::Score => "score",
            Self::Unscathed => "unscathed",
            Self::Kills => "kills",
            Self::ReflectedKills => "reflected_kills",
            Self::RunsStarted => "runs_started",
            Self::RunsLost => "runs_lost",
            Self::PlayNanos => "play_nanos",
            Self::Shots => "shots",
            Self::ChargedShots => "charged_shots",
            Self::Recalls => "recalls",
            Self::Catches => "catches",
            Self::Recoveries => "recoveries",
            Self::ShellHits => "shell_hits",
            Self::Dashes => "dashes",
            Self::HitsTaken => "hits_taken",
            Self::PetalsLost => "petals_lost",
            Self::PetalsRegrown => "petals_regrown",
            Self::Traps => "traps",
            Self::Blasts => "blasts",
            Self::ShotsBroken => "shots_broken",
            Self::ShotsConverted => "shots_converted",
            Self::Trinkets => "trinkets",
            Self::LongestTrickChain => "longest_trick_chain",
            Self::MostKillsAtOnce => "most_kills_at_once",
            Self::BestRecall => "best_recall",
            Self::BestClearStreak => "best_clear_streak",
            Self::LongestRunMillis => "longest_run_millis",
            Self::ModeStarts(mode) => return format!("starts_{}", mode.id()),
            Self::FastestWinMillis(mode) => return format!("fastest_{}_millis", mode.id()),
            Self::ChallengeVariety => "challenge_variety",
            Self::Win(mode) => return format!("win_{}", mode.id()),
            Self::SealChambers(seal) => return format!("seal_{}", seal.code()),
            Self::SealStack => "seal_stack",
        };
        fixed.to_owned()
    }
}

impl ProfileData {
    pub fn stat(&self, stat: Stat) -> u64 {
        match stat {
            Stat::ChallengeVariety => ChallengeSeal::ALL
                .into_iter()
                .filter(|&seal| self.stat(Stat::SealChambers(seal)) > 0)
                .count() as u64,
            // Kept since before the others, under its own name.
            Stat::Wardens => u64::from(self.wardens_defeated),
            Stat::ShellsCarried => self.shells_seen.len() as u64,
            Stat::BestClearStreak => u64::from(self.best_streak),
            _ => self.stats.get(&stat.key()).copied().unwrap_or(0),
        }
    }

    pub fn add_stat(&mut self, stat: Stat, amount: u64) {
        let amount32 = u32::try_from(amount).unwrap_or(u32::MAX);
        match stat {
            Stat::Wardens => {
                self.wardens_defeated = self.wardens_defeated.saturating_add(amount32);
            }
            Stat::BestClearStreak => self.best_streak = self.best_streak.saturating_add(amount32),
            Stat::ShellsCarried | Stat::ChallengeVariety => {}
            _ => {
                let value = self.stats.entry(stat.key()).or_default();
                *value = value.saturating_add(amount);
            }
        }
    }

    /// Keeps the higher of what is stored and `value`.
    pub fn raise_stat(&mut self, stat: Stat, value: u64) {
        if value > self.stat(stat) {
            self.add_stat(stat, value - self.stat(stat));
        }
    }
}

/// The tab an achievement is listed under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Journey,
    Wardens,
    Shellcraft,
    Arena,
    Mastery,
    Challenges,
}

impl Category {
    pub const ALL: [Self; 6] = [
        Self::Journey,
        Self::Wardens,
        Self::Shellcraft,
        Self::Arena,
        Self::Mastery,
        Self::Challenges,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Journey => "JOURNEY",
            Self::Wardens => "BOSSES",
            Self::Shellcraft => "SHELLS",
            Self::Arena => "ARENA",
            Self::Mastery => "MASTERY",
            Self::Challenges => "CHALLENGES",
        }
    }
}

/// Something in the courtyard that an achievement unseals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reward {
    Apparel(Piece),
    PracticeHall,
    Gate(GameMode),
    Seal(ChallengeSeal),
}

impl Reward {
    pub fn label(self) -> String {
        match self {
            Self::Apparel(piece) => format!("UNLOCKED · {}", piece.name().to_uppercase()),
            Self::PracticeHall => "PRACTICE HALL OPENED".into(),
            Self::Gate(mode) => format!("{} DOOR OPENED", mode.short_label()),
            Self::Seal(seal) => format!("NEW CHALLENGE · {}", seal.label().to_uppercase()),
        }
    }
}

pub struct Achievement {
    pub id: &'static str,
    pub title: &'static str,
    /// What to do, in a few words.
    pub how: &'static str,
    pub category: Category,
    pub stat: Stat,
    pub goal: u64,
    pub reward: Option<Reward>,
    /// The courtyard repair it pays for, and what to call it.
    pub repair: Option<(&'static str, &'static str)>,
}

impl Achievement {
    /// How far along a profile is, never past the goal.
    pub fn progress(&self, profile: &ProfileData) -> u64 {
        if profile.achievements.contains(self.id) {
            self.goal
        } else {
            profile.stat(self.stat).min(self.goal)
        }
    }

    /// What to do, with how far along the profile is when there is more than one step.
    pub fn hint(&self, profile: &ProfileData) -> String {
        if self.goal > 1 {
            format!("{} · {}/{}", self.how, self.progress(profile), self.goal)
        } else {
            self.how.to_owned()
        }
    }

    const fn unseals(mut self, reward: Reward) -> Self {
        self.reward = Some(reward);
        self
    }

    const fn repairs(mut self, key: &'static str, label: &'static str) -> Self {
        self.repair = Some((key, label));
        self
    }
}

const fn entry(
    category: Category,
    id: &'static str,
    title: &'static str,
    how: &'static str,
    stat: Stat,
    goal: u64,
) -> Achievement {
    Achievement {
        id,
        title,
        how,
        category,
        stat,
        goal,
        reward: None,
        repair: None,
    }
}

use Category::{Arena, Challenges, Journey, Mastery, Shellcraft, Wardens};

pub const ACHIEVEMENTS: &[Achievement] = &[
    entry(
        Journey,
        "veteran_chambers",
        "Seasoned Traveller",
        "Clear 100 chambers",
        Stat::Chambers,
        100,
    ),
    entry(
        Journey,
        "deep_explorer",
        "Deep Explorer",
        "Reach chamber 20",
        Stat::Reach,
        20,
    ),
    entry(
        Mastery,
        "enemy_hunter",
        "Enemy Hunter",
        "Defeat 500 enemies",
        Stat::Kills,
        500,
    ),
    entry(
        Wardens,
        "flawless_warden_veteran",
        "Untouchable",
        "Defeat 10 Wardens without taking a hit",
        Stat::FlawlessWardens,
        10,
    ),
    entry(
        Shellcraft,
        "perfect_catch_veteran",
        "Sure Hands",
        "Make 100 Perfect Catches",
        Stat::Perfects,
        100,
    ),
    entry(
        Arena,
        "close_call_veteran",
        "Thread the Needle",
        "Survive 50 close calls",
        Stat::CloseCalls,
        50,
    ),
    entry(
        Arena,
        "seal_stack_three",
        "Triple Threat",
        "Clear a chamber with three seals active",
        Stat::SealStack,
        3,
    ),
    entry(
        Arena,
        "seal_stack_five",
        "Against the Odds",
        "Clear a chamber with five seals active",
        Stat::SealStack,
        5,
    ),
    entry(
        Journey,
        "first_clear",
        "First Light",
        "Clear a chamber",
        Stat::Chambers,
        1,
    )
    .unseals(Reward::PracticeHall)
    .repairs("lanterns", "OUTER LANTERNS RESTORED"),
    entry(
        Journey,
        "chamber_3",
        "Brass & Stone",
        "Reach chamber 3",
        Stat::Reach,
        3,
    )
    .unseals(Reward::Gate(GameMode::Daily))
    .repairs("flagstones", "COMPASS INLAYS RESTORED"),
    entry(
        Journey,
        "region_2_clear",
        "Sunken Oasis",
        "Reach chamber 7",
        Stat::Reach,
        7,
    )
    .repairs("fountain", "COURTYARD FOUNTAINS RESTORED"),
    entry(
        Journey,
        "depth_10",
        "Sanctum Ascendant",
        "Reach chamber 10",
        Stat::Reach,
        10,
    )
    .unseals(Reward::Gate(GameMode::Ascent))
    .repairs("ascent_gate", "ASCENT DOOR REBUILT"),
    entry(
        Journey,
        "reach_15",
        "Salt Walker",
        "Reach chamber 15",
        Stat::Reach,
        15,
    ),
    entry(
        Journey,
        "reach_25",
        "Long Road",
        "Reach chamber 25",
        Stat::Reach,
        25,
    ),
    entry(
        Journey,
        "reach_40",
        "Beyond the Map",
        "Reach chamber 40",
        Stat::Reach,
        40,
    ),
    entry(
        Journey,
        "chambers_25",
        "Well Travelled",
        "Clear 25 chambers in all",
        Stat::Chambers,
        25,
    )
    .unseals(Reward::Seal(ChallengeSeal::PureKinetic)),
    entry(
        Journey,
        "chambers_100",
        "Pilgrim",
        "Clear 100 chambers in all",
        Stat::Chambers,
        100,
    ),
    entry(
        Journey,
        "risk_5",
        "Dare",
        "Clear 5 chambers behind a harder door",
        Stat::RiskChambers,
        5,
    )
    .unseals(Reward::Seal(ChallengeSeal::AllRisk)),
    entry(
        Wardens,
        "first_warden",
        "Warden Breaker",
        "Defeat a boss",
        Stat::Wardens,
        1,
    )
    .unseals(Reward::Gate(GameMode::Gauntlet))
    .repairs("mode_gates", "EAST COURT RESTORED"),
    entry(
        Wardens,
        "wardens_10",
        "Warden's Bane",
        "Defeat 10 bosses",
        Stat::Wardens,
        10,
    ),
    entry(
        Wardens,
        "wardens_30",
        "Sanctum Sovereign",
        "Defeat 30 bosses",
        Stat::Wardens,
        30,
    ),
    entry(
        Wardens,
        "bastion",
        "Cracked Shell",
        "Defeat the Bastion Crab",
        Stat::Bastion,
        1,
    ),
    entry(
        Wardens,
        "pendulums",
        "Stopped Clock",
        "Defeat the Twin Pendulums",
        Stat::Pendulums,
        1,
    ),
    entry(
        Wardens,
        "weaver",
        "Cut Thread",
        "Defeat the Prism Weaver",
        Stat::Weaver,
        1,
    ),
    entry(
        Wardens,
        "flawless_warden",
        "Not a Scratch",
        "Defeat a boss without being hit",
        Stat::FlawlessWardens,
        1,
    ),
    entry(
        Shellcraft,
        "first_perfect",
        "Gold Spark",
        "Perfect Catch: dash as a shell returns",
        Stat::Perfects,
        1,
    ),
    entry(
        Shellcraft,
        "perfect_catches_5",
        "Golden Catch",
        "Make 5 Perfect Catches",
        Stat::Perfects,
        5,
    )
    .repairs("trophies", "TROPHY GALLERY RESTORED"),
    entry(
        Shellcraft,
        "perfect_25",
        "Clockwork Hands",
        "Make 25 Perfect Catches",
        Stat::Perfects,
        25,
    )
    .unseals(Reward::Seal(ChallengeSeal::OneShell)),
    entry(
        Shellcraft,
        "perfect_100",
        "Second Nature",
        "Make 100 Perfect Catches",
        Stat::Perfects,
        100,
    ),
    entry(
        Shellcraft,
        "skewer_2",
        "Two Birds",
        "Defeat 2 enemies with one recall",
        Stat::Skewer2,
        1,
    ),
    entry(
        Shellcraft,
        "grand_skewer",
        "Triple Skewer",
        "Defeat 3 enemies with one recall",
        Stat::Skewer3,
        1,
    ),
    entry(
        Shellcraft,
        "skewer_4",
        "Grand Skewer",
        "Defeat 4 enemies with one recall",
        Stat::Skewer4,
        1,
    ),
    entry(
        Shellcraft,
        "close_calls_5",
        "Slipstream",
        "Dash past a shot or laser 5 times",
        Stat::CloseCalls,
        5,
    ),
    entry(
        Shellcraft,
        "close_calls_50",
        "Untouchable",
        "Dash past a shot or laser 50 times",
        Stat::CloseCalls,
        50,
    ),
    entry(
        Shellcraft,
        "carry_5",
        "Sampler",
        "Try 5 kinds of shell",
        Stat::ShellsCarried,
        5,
    )
    .unseals(Reward::Seal(ChallengeSeal::LockedLoadout)),
    entry(
        Shellcraft,
        "carry_all",
        "Full Rack",
        "Try all 7 kinds of shell",
        Stat::ShellsCarried,
        7,
    ),
    entry(
        Arena,
        "boulder_1",
        "Rolling Stone",
        "Crush an enemy with a boulder",
        Stat::Boulders,
        1,
    ),
    entry(
        Arena,
        "boulder_10",
        "Quarryman",
        "Crush 10 enemies with boulders",
        Stat::Boulders,
        10,
    )
    .unseals(Reward::Seal(ChallengeSeal::BowlingAlley)),
    entry(
        Arena,
        "punt_1",
        "Mind the Gap",
        "Knock something into a pit",
        Stat::Punts,
        1,
    ),
    entry(
        Arena,
        "punt_15",
        "Cliffhanger",
        "Knock 15 things into pits",
        Stat::Punts,
        15,
    ),
    entry(
        Arena,
        "chain_master",
        "Chain Reaction",
        "Make one blast set off another",
        Stat::Chains,
        1,
    ),
    entry(
        Arena,
        "chain_10",
        "Powder Trail",
        "Set off 10 chain reactions",
        Stat::Chains,
        10,
    )
    .unseals(Reward::Seal(ChallengeSeal::Conductive)),
    entry(
        Arena,
        "props_100",
        "Housekeeping",
        "Smash 100 pieces of clutter",
        Stat::Props,
        100,
    ),
    entry(
        Arena,
        "props_1000",
        "Demolition",
        "Smash 1,000 pieces of clutter",
        Stat::Props,
        1_000,
    ),
    entry(
        Arena,
        "walls_10",
        "Open Plan",
        "Break 10 walls",
        Stat::Walls,
        10,
    ),
    entry(
        Arena,
        "bounces_500",
        "Bank Shot",
        "Bounce shells 500 times",
        Stat::Bounces,
        500,
    )
    .unseals(Reward::Seal(ChallengeSeal::RicochetOnly)),
    entry(
        Mastery,
        "combo_10",
        "Momentum",
        "Reach a ×10 combo",
        Stat::Combo,
        10,
    )
    .unseals(Reward::Gate(GameMode::Blitz)),
    entry(
        Mastery,
        "combo_25",
        "Flow State",
        "Reach a ×25 combo",
        Stat::Combo,
        25,
    ),
    entry(
        Mastery,
        "combo_50",
        "Unbroken",
        "Reach a ×50 combo",
        Stat::Combo,
        50,
    ),
    entry(
        Mastery,
        "score_25k",
        "Silver Tally",
        "Score 25,000 in one run",
        Stat::Score,
        25_000,
    ),
    entry(
        Mastery,
        "score_150k",
        "Gold Tally",
        "Score 150,000 in one run",
        Stat::Score,
        150_000,
    ),
    entry(
        Mastery,
        "score_500k",
        "Prism Tally",
        "Score 500,000 in one run",
        Stat::Score,
        500_000,
    ),
    entry(
        Mastery,
        "unscathed_3",
        "Untouched",
        "Clear 3 chambers without a hit",
        Stat::Unscathed,
        3,
    )
    .unseals(Reward::Seal(ChallengeSeal::GlassPetal)),
    entry(
        Mastery,
        "unscathed_25",
        "Ghost",
        "Clear 25 chambers without a hit",
        Stat::Unscathed,
        25,
    ),
    entry(
        Mastery,
        "kills_100",
        "Sweeper",
        "Defeat 100 enemies",
        Stat::Kills,
        100,
    ),
    entry(
        Mastery,
        "kills_1000",
        "Legion's End",
        "Defeat 1,000 enemies",
        Stat::Kills,
        1_000,
    ),
    entry(
        Challenges,
        "win_daily",
        "Sundial",
        "Finish a Daily run",
        Stat::Win(GameMode::Daily),
        1,
    ),
    entry(
        Challenges,
        "win_blitz",
        "Lightning Round",
        "Finish a Blitz",
        Stat::Win(GameMode::Blitz),
        1,
    ),
    entry(
        Challenges,
        "win_gauntlet",
        "Gauntlet Thrown",
        "Finish the Boss Gauntlet",
        Stat::Win(GameMode::Gauntlet),
        1,
    ),
    entry(
        Challenges,
        "win_ascent",
        "Summit",
        "Finish the 20-Chamber Ascent",
        Stat::Win(GameMode::Ascent),
        1,
    ),
    entry(
        Challenges,
        "seal_pure_kinetic",
        "Back to Basics",
        "Clear 5 chambers with Basic Shells on",
        Stat::SealChambers(ChallengeSeal::PureKinetic),
        5,
    ),
    entry(
        Challenges,
        "seal_one_shell",
        "Single Round",
        "Clear 5 chambers with One Shell on",
        Stat::SealChambers(ChallengeSeal::OneShell),
        5,
    ),
    entry(
        Challenges,
        "seal_glass_petal",
        "Porcelain",
        "Clear 5 chambers with One Hit on",
        Stat::SealChambers(ChallengeSeal::GlassPetal),
        5,
    ),
    entry(
        Challenges,
        "seal_all_risk",
        "High Stakes",
        "Clear 5 chambers with Extra Enemies on",
        Stat::SealChambers(ChallengeSeal::AllRisk),
        5,
    ),
    entry(
        Challenges,
        "seal_ricochet_only",
        "Angles",
        "Clear 5 chambers with Bank Shots on",
        Stat::SealChambers(ChallengeSeal::RicochetOnly),
        5,
    ),
    entry(
        Challenges,
        "seal_locked_loadout",
        "Loyalty",
        "Clear 5 chambers with No Swapping on",
        Stat::SealChambers(ChallengeSeal::LockedLoadout),
        5,
    ),
    entry(
        Challenges,
        "seal_bowling_alley",
        "Strike",
        "Clear 5 chambers with Bowling Alley on",
        Stat::SealChambers(ChallengeSeal::BowlingAlley),
        5,
    ),
    entry(
        Challenges,
        "seal_conductive",
        "Live Wire",
        "Clear 5 chambers with Shock Shells on",
        Stat::SealChambers(ChallengeSeal::Conductive),
        5,
    ),
    entry(
        Shellcraft,
        "return_to_sender",
        "Return to Sender",
        "Defeat an enemy with a reflected shot",
        Stat::ReflectedKills,
        1,
    ),
    entry(
        Challenges,
        "seal_game_speed",
        "Quickstep",
        "Clear 5 chambers with Game Speed on",
        Stat::SealChambers(ChallengeSeal::GameSpeed),
        5,
    ),
    entry(
        Journey,
        "challenge_variety",
        "Change of Pace",
        "Clear chambers across 12 different challenges",
        Stat::ChallengeVariety,
        12,
    ),
    entry(
        Mastery,
        "simultaneous_four",
        "Clean Sweep",
        "Defeat 4 enemies at once",
        Stat::MostKillsAtOnce,
        4,
    ),
    entry(
        Challenges,
        "three_seals",
        "Triple Vow",
        "Clear a chamber with 3 challenges on",
        Stat::SealStack,
        3,
    ),
    entry(
        Journey,
        "branching_out",
        "Branching Out",
        "Clear 8 chambers in all",
        Stat::Chambers,
        8,
    )
    .unseals(Reward::Apparel(Piece::Antlers)),
    entry(
        Wardens,
        "sun_regent",
        "Sun Regent",
        "Defeat 5 bosses",
        Stat::Wardens,
        5,
    )
    .unseals(Reward::Apparel(Piece::Crown)),
    entry(
        Mastery,
        "light_as_air",
        "Light as Air",
        "Clear 8 chambers without a hit",
        Stat::Unscathed,
        8,
    )
    .unseals(Reward::Apparel(Piece::Wings)),
    entry(
        Shellcraft,
        "cut_glass",
        "Cut Glass",
        "Make 15 Perfect Catches",
        Stat::Perfects,
        15,
    )
    .unseals(Reward::Apparel(Piece::Spines)),
    entry(
        Mastery,
        "talon_strike",
        "Talon Strike",
        "Defeat 40 enemies",
        Stat::Kills,
        40,
    )
    .unseals(Reward::Apparel(Piece::Talons)),
    entry(
        Arena,
        "flight_school",
        "Flight School",
        "Bounce shells 150 times",
        Stat::Bounces,
        150,
    )
    .unseals(Reward::Apparel(Piece::Fins)),
];

/// Profile counters and records for the statistics screen.
pub fn stats_sections(profile: &ProfileData) -> Vec<(&'static str, Vec<(&'static str, String)>)> {
    let rows = |items: &[(&'static str, Stat)]| -> Vec<_> {
        items
            .iter()
            .map(|(label, stat)| (*label, profile.stat(*stat).to_string()))
            .collect()
    };
    let journey = rows(&[
        ("Runs started", Stat::RunsStarted),
        ("Runs ended in defeat", Stat::RunsLost),
        ("Chambers cleared", Stat::Chambers),
        ("Risk chambers cleared", Stat::RiskChambers),
        ("Chambers cleared without damage", Stat::Unscathed),
        ("Trinkets collected", Stat::Trinkets),
    ]);
    let wardens = rows(&[
        ("Wardens defeated", Stat::Wardens),
        ("Flawless Warden clears", Stat::FlawlessWardens),
        ("Bastion Crab clears", Stat::Bastion),
        ("Twin Pendulums clears", Stat::Pendulums),
        ("Prism Weaver clears", Stat::Weaver),
    ]);
    let shells = rows(&[
        ("Shell types equipped", Stat::ShellsCarried),
        ("Shots fired", Stat::Shots),
        ("Supercharged shots fired", Stat::ChargedShots),
        ("Shell hits", Stat::ShellHits),
        ("Shell bounces", Stat::Bounces),
        ("Recalls started", Stat::Recalls),
        ("Catches", Stat::Catches),
        ("Perfect catches", Stat::Perfects),
        ("Shells picked up", Stat::Recoveries),
        ("Double skewers", Stat::Skewer2),
        ("Triple skewers", Stat::Skewer3),
        ("Grand skewers", Stat::Skewer4),
    ]);
    let combat = rows(&[
        ("Enemies defeated", Stat::Kills),
        ("Reflected kills", Stat::ReflectedKills),
        ("Close calls", Stat::CloseCalls),
        ("Dashes", Stat::Dashes),
        ("Hits taken", Stat::HitsTaken),
        ("Petals lost", Stat::PetalsLost),
        ("Petals regrown", Stat::PetalsRegrown),
        ("Shots destroyed", Stat::ShotsBroken),
        ("Enemy shots converted", Stat::ShotsConverted),
    ]);
    let arena = rows(&[
        ("Boulder crushes", Stat::Boulders),
        ("Pit punts", Stat::Punts),
        ("Blasts", Stat::Blasts),
        ("Chain blasts", Stat::Chains),
        ("Traps triggered", Stat::Traps),
        ("Props broken", Stat::Props),
        ("Walls broken", Stat::Walls),
    ]);
    let challenges = rows(&[("Challenges cleared", Stat::ChallengeVariety)]);
    let mut bests = rows(&[
        ("Furthest chamber", Stat::Reach),
        ("Score", Stat::Score),
        ("Combo", Stat::Combo),
        ("Chambers cleared in one run", Stat::BestClearStreak),
        ("Longest trick chain", Stat::LongestTrickChain),
        ("Most enemies killed at once", Stat::MostKillsAtOnce),
        ("Most enemies killed in one recall", Stat::BestRecall),
        ("Seals active on one clear", Stat::SealStack),
    ]);
    let mut journey = journey;
    journey.push(("Runs finished", profile.runs_completed.to_string()));
    journey.push((
        "Time played",
        format_duration(profile.stat(Stat::PlayNanos) / 1_000_000),
    ));
    bests.push((
        "Longest run",
        format_duration(profile.stat(Stat::LongestRunMillis)),
    ));
    let mut challenges = challenges;
    challenges.extend(ChallengeSeal::ALL.into_iter().map(|seal| {
        (
            seal.label(),
            profile.stat(Stat::SealChambers(seal)).to_string(),
        )
    }));
    let starts = GameMode::ALL.map(|mode| (mode.label(), Stat::ModeStarts(mode)));
    let wins = GameMode::ALL[1..]
        .iter()
        .map(|&mode| (mode.label(), Stat::Win(mode)))
        .collect::<Vec<_>>();
    let fastest = GameMode::ALL[1..]
        .iter()
        .map(|&mode| {
            (
                mode.label(),
                format_duration(profile.stat(Stat::FastestWinMillis(mode))),
            )
        })
        .collect();
    vec![
        ("Journey", journey),
        ("Wardens", wardens),
        ("Shells", shells),
        ("Combat", combat),
        ("Arena", arena),
        ("Runs started by mode", rows(&starts)),
        ("Mode wins", rows(&wins)),
        ("Fastest wins", fastest),
        ("Challenge chamber clears", challenges),
        ("Personal bests", bests),
    ]
}

fn format_duration(millis: u64) -> String {
    if millis == 0 {
        return "—".to_owned();
    }
    let secs = millis / 1000;
    format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

/// Unlocks everything the profile's stats now meet, and returns what is new.
pub fn grant(profile: &mut ProfileData) -> Vec<&'static Achievement> {
    let mut new = Vec::new();
    for def in ACHIEVEMENTS {
        if profile.achievements.contains(def.id) || profile.stat(def.stat) < def.goal {
            continue;
        }
        profile.achievements.insert(def.id.to_owned());
        if let Some((key, _)) = def.repair {
            profile.hub_repairs.insert(key.to_owned());
        }
        new.push(def);
    }
    new
}

/// Brings a profile from before stats were kept up to what its records and achievements already
/// show, without any fanfare. Returns whether anything changed.
pub fn backfill(profile: &mut ProfileData) -> bool {
    let before = profile.clone();
    // Older checkpoints stored a zero-based depth. Finished-run entries store cleared
    // chambers, so applying that offset to a tracked reach can invent a chamber after a win.
    if profile.stat(Stat::Reach) == 0 && profile.best_depth > 0 {
        profile.raise_stat(Stat::Reach, u64::from(profile.best_depth) + 1);
    }
    profile.raise_stat(Stat::Chambers, u64::from(profile.best_streak));
    profile.raise_stat(Stat::Combo, u64::from(profile.best_combo));
    profile.raise_stat(Stat::Score, profile.best_score);
    for def in ACHIEVEMENTS {
        if profile.achievements.contains(def.id) {
            profile.raise_stat(def.stat, def.goal);
        }
    }
    grant(profile);
    for i in 0..profile.outfit.0.len() {
        if !has(profile, Reward::Apparel(profile.outfit.0[i])) {
            profile.outfit.0[i] = Piece::Plain;
        }
    }
    *profile != before
}

pub(crate) fn holder(reward: Reward) -> Option<&'static Achievement> {
    ACHIEVEMENTS.iter().find(|a| a.reward == Some(reward))
}

/// The achievement that unseals `reward`.
pub fn requirement(reward: Reward) -> &'static Achievement {
    holder(reward).unwrap_or(&ACHIEVEMENTS[0])
}

fn has(profile: &ProfileData, reward: Reward) -> bool {
    holder(reward).is_none_or(|a| profile.achievements.contains(a.id))
}

pub fn practice_open(profile: &ProfileData) -> bool {
    has(profile, Reward::PracticeHall)
}

/// Normal runs are always open; every other gate has to be earned.
pub fn gate_open(profile: &ProfileData, mode: GameMode) -> bool {
    has(profile, Reward::Gate(mode))
}

pub fn seal_open(profile: &ProfileData, seal: ChallengeSeal) -> bool {
    has(profile, Reward::Seal(seal))
}

pub fn open_seals(profile: &ProfileData) -> SealSet {
    let mut set = SealSet::NONE;
    for seal in ChallengeSeal::ALL {
        if seal_open(profile, seal) {
            set.toggle(seal);
        }
    }
    set
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn newcomer() -> ProfileData {
        ProfileData::new("p1", "Tester", 0)
    }

    #[test]
    fn achievement_ids_and_unlock_rewards_are_unique() {
        let ids: BTreeSet<&str> = ACHIEVEMENTS.iter().map(|a| a.id).collect();
        assert_eq!(ids.len(), ACHIEVEMENTS.len());
        assert!(ACHIEVEMENTS.len() >= 60);
        for seal in ChallengeSeal::ALL {
            let holders = ACHIEVEMENTS
                .iter()
                .filter(|a| a.reward == Some(Reward::Seal(seal)))
                .count();
            assert!(holders <= 1, "{}", seal.label());
        }
        for mode in GameMode::ALL {
            let holders = ACHIEVEMENTS
                .iter()
                .filter(|a| a.reward == Some(Reward::Gate(mode)))
                .count();
            assert_eq!(holders, usize::from(mode != GameMode::Endless));
        }
        // A seal's own milestone cannot be reached before the seal is unsealed, so it must
        // not be what unseals it.
        for a in ACHIEVEMENTS {
            if let Stat::SealChambers(seal) = a.stat {
                assert_ne!(a.reward, Some(Reward::Seal(seal)));
            }
        }
        // Each tab fits on screen in two columns.
        for category in Category::ALL {
            let count = ACHIEVEMENTS
                .iter()
                .filter(|a| a.category == category)
                .count();
            assert!((1..=14).contains(&count), "{}: {count}", category.label());
        }
    }

    #[test]
    fn a_new_profile_starts_with_only_the_normal_run() {
        let p = newcomer();
        assert!(!practice_open(&p));
        assert!(gate_open(&p, GameMode::Endless));
        for mode in GameMode::ALL.into_iter().skip(1) {
            assert!(!gate_open(&p, mode), "{}", mode.label());
        }
        for seal in ChallengeSeal::ALL {
            assert_eq!(seal_open(&p, seal), holder(Reward::Seal(seal)).is_none());
        }
    }

    #[test]
    fn a_stat_at_its_goal_unlocks_once() {
        let mut p = newcomer();
        p.add_stat(Stat::Chambers, 1);
        let new: Vec<_> = grant(&mut p).into_iter().map(|a| a.id).collect();
        assert_eq!(new, ["first_clear"]);
        assert!(practice_open(&p));
        assert!(p.hub_repairs.contains("lanterns"));
        assert!(grant(&mut p).is_empty());
    }

    #[test]
    fn backfill_preserves_tracked_reach_after_a_win() {
        let mut p = newcomer();
        p.best_depth = 6;
        p.raise_stat(Stat::Reach, 6);
        backfill(&mut p);
        assert_eq!(p.stat(Stat::Reach), 6);
    }

    #[test]
    fn older_profiles_keep_what_they_earned_and_gain_what_their_records_show() {
        let mut p = newcomer();
        p.achievements.insert("unscathed_3".into());
        p.achievements.insert("close_calls_5".into());
        p.best_depth = 37;
        p.best_streak = 37;
        p.best_combo = 98;
        p.best_score = 723_205;
        p.wardens_defeated = 8;
        assert!(backfill(&mut p));
        for mode in GameMode::ALL {
            assert!(gate_open(&p, mode), "{}", mode.label());
        }
        assert!(practice_open(&p));
        for id in ["reach_25", "score_500k", "combo_50", "chambers_25"] {
            assert!(p.achievements.contains(id), "{id}");
        }
        assert!(!p.achievements.contains("reach_40"));
        assert!(!p.achievements.contains("wardens_10"));
        assert_eq!(p.stat(Stat::CloseCalls), 5);
        assert!(seal_open(&p, ChallengeSeal::GlassPetal));
        assert!(seal_open(&p, ChallengeSeal::PureKinetic));
        assert!(!seal_open(&p, ChallengeSeal::Conductive));
        assert!(!backfill(&mut p), "a second pass changes nothing");
    }
}
