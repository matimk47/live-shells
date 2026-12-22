//! Every achievement: what it asks for, what it unseals, and the stats it is measured against.
//! Nothing here watches the game; `tricks.rs` counts and `backfill` / `grant` decide.

use sim::modes::{ChallengeSeal, GameMode, SealSet};

use crate::persistence::{ProfileData, ProfileFinish};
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
    /// A cloak colour, by its name in `CLOAK_PRESETS`.
    Cloak(&'static str),
    Finish(ProfileFinish),
    PracticeHall,
    Gate(GameMode),
    Seal(ChallengeSeal),
}

impl Reward {
    pub fn label(self) -> String {
        match self {
            Self::Apparel(piece) => format!("UNLOCKED · {}", piece.name().to_uppercase()),
            Self::Cloak(name) => format!("UNLOCKED · {} CLOAK", name.to_uppercase()),
            Self::Finish(finish) => {
                format!("UNLOCKED · {} FINISH", finish.label().to_uppercase())
            }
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

/// Every tier of every ladder, each ladder in one run from its lowest tier up. An id is what a
/// profile saves, so it never changes even if its title does. Titles joke; what to do does not.
pub const ACHIEVEMENTS: &[Achievement] = &[
    entry(
        Journey,
        "first_clear",
        "Five More Minutes",
        "Clear a chamber",
        Stat::Chambers,
        1,
    )
    .unseals(Reward::PracticeHall)
    .repairs("lanterns", "OUTER LANTERNS RESTORED"),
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
        Journey,
        "chambers_25",
        "Spring Cleaning",
        "Clear 25 chambers in all",
        Stat::Chambers,
        25,
    )
    .unseals(Reward::Seal(ChallengeSeal::PureKinetic)),
    entry(
        Journey,
        "chambers_100",
        "Are We There Yet?",
        "Clear 100 chambers in all",
        Stat::Chambers,
        100,
    ),
    entry(
        Journey,
        "chambers_500",
        "I Live Here, Actually",
        "Clear 500 chambers in all",
        Stat::Chambers,
        500,
    ),
    entry(
        Journey,
        "chamber_3",
        "Wipe Your Feet",
        "Reach chamber 3",
        Stat::Reach,
        3,
    )
    .unseals(Reward::Gate(GameMode::Daily))
    .repairs("flagstones", "COMPASS INLAYS RESTORED"),
    entry(
        Journey,
        "region_2_clear",
        "The Basement Flooded",
        "Reach chamber 7",
        Stat::Reach,
        7,
    )
    .repairs("fountain", "COURTYARD FOUNTAINS RESTORED"),
    entry(
        Journey,
        "depth_10",
        "Going Down?",
        "Reach chamber 10",
        Stat::Reach,
        10,
    )
    .unseals(Reward::Gate(GameMode::Ascent))
    .repairs("ascent_gate", "ASCENT DOOR REBUILT"),
    entry(
        Journey,
        "reach_15",
        "Worth Its Salt",
        "Reach chamber 15",
        Stat::Reach,
        15,
    )
    .unseals(Reward::Cloak("Indigo")),
    entry(
        Journey,
        "deep_explorer",
        "Too Deep to Quit",
        "Reach chamber 20",
        Stat::Reach,
        20,
    ),
    entry(
        Journey,
        "reach_25",
        "The Long Way Home",
        "Reach chamber 25",
        Stat::Reach,
        25,
    ),
    entry(
        Journey,
        "reach_40",
        "Here Be Me",
        "Reach chamber 40",
        Stat::Reach,
        40,
    ),
    entry(
        Journey,
        "reach_60",
        "Are These Even My Ruins?",
        "Reach chamber 60",
        Stat::Reach,
        60,
    ),
    entry(
        Journey,
        "risk_5",
        "Hold My Shell",
        "Clear 5 chambers behind a harder door",
        Stat::RiskChambers,
        5,
    )
    .unseals(Reward::Seal(ChallengeSeal::AllRisk)),
    entry(
        Journey,
        "risk_25",
        "Bad Idea, Good Loot",
        "Clear 25 chambers behind a harder door",
        Stat::RiskChambers,
        25,
    ),
    entry(
        Journey,
        "risk_100",
        "Danger Is My Middle Name",
        "Clear 100 chambers behind a harder door",
        Stat::RiskChambers,
        100,
    ),
    entry(
        Journey,
        "challenge_variety_4",
        "Variety Pack",
        "Clear chambers across 4 different challenges",
        Stat::ChallengeVariety,
        4,
    ),
    entry(
        Journey,
        "challenge_variety_8",
        "One of Everything",
        "Clear chambers across 8 different challenges",
        Stat::ChallengeVariety,
        8,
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
        Journey,
        "lost_1",
        "Immortal, Technically",
        "Lose a run",
        Stat::RunsLost,
        1,
    ),
    entry(
        Journey,
        "lost_10",
        "You Died",
        "Lose 10 runs",
        Stat::RunsLost,
        10,
    )
    .unseals(Reward::Cloak("Rose")),
    entry(
        Journey,
        "lost_50",
        "Definition of Insanity",
        "Lose 50 runs",
        Stat::RunsLost,
        50,
    ),
    entry(
        Journey,
        "lost_200",
        "Death Is Not the End",
        "Lose 200 runs",
        Stat::RunsLost,
        200,
    ),
    entry(
        Journey,
        "trinkets_1",
        "Ooh, Shiny",
        "Collect a trinket",
        Stat::Trinkets,
        1,
    ),
    entry(
        Journey,
        "trinkets_10",
        "Just One More Shelf",
        "Collect 10 trinkets",
        Stat::Trinkets,
        10,
    ),
    entry(
        Journey,
        "trinkets_50",
        "It Belongs in a Museum",
        "Collect 50 trinkets",
        Stat::Trinkets,
        50,
    ),
    entry(
        Wardens,
        "first_warden",
        "You're Fired",
        "Defeat a boss",
        Stat::Wardens,
        1,
    )
    .unseals(Reward::Gate(GameMode::Gauntlet))
    .repairs("mode_gates", "EAST COURT RESTORED"),
    entry(
        Wardens,
        "sun_regent",
        "Heavy Is the Crown",
        "Defeat 5 bosses",
        Stat::Wardens,
        5,
    )
    .unseals(Reward::Apparel(Piece::Crown)),
    entry(
        Wardens,
        "wardens_10",
        "Restructuring",
        "Defeat 10 bosses",
        Stat::Wardens,
        10,
    ),
    entry(
        Wardens,
        "wardens_30",
        "Hostile Takeover",
        "Defeat 30 bosses",
        Stat::Wardens,
        30,
    )
    .unseals(Reward::Finish(ProfileFinish::Negative)),
    entry(
        Wardens,
        "wardens_100",
        "Sole Proprietor",
        "Defeat 100 bosses",
        Stat::Wardens,
        100,
    ),
    entry(
        Wardens,
        "bastion",
        "Crab Rave",
        "Defeat the Bastion Crab",
        Stat::Bastion,
        1,
    ),
    entry(
        Wardens,
        "bastion_5",
        "Surf and Turf",
        "Defeat the Bastion Crab 5 times",
        Stat::Bastion,
        5,
    ),
    entry(
        Wardens,
        "bastion_20",
        "Everything Becomes Crab",
        "Defeat the Bastion Crab 20 times",
        Stat::Bastion,
        20,
    ),
    entry(
        Wardens,
        "pendulums",
        "Time's Up",
        "Defeat the Twin Pendulums",
        Stat::Pendulums,
        1,
    ),
    entry(
        Wardens,
        "pendulums_5",
        "Double Booked",
        "Defeat the Twin Pendulums 5 times",
        Stat::Pendulums,
        5,
    ),
    entry(
        Wardens,
        "pendulums_20",
        "For Whom the Bell Tolls",
        "Defeat the Twin Pendulums 20 times",
        Stat::Pendulums,
        20,
    ),
    entry(
        Wardens,
        "weaver",
        "Loose Thread",
        "Defeat the Prism Weaver",
        Stat::Weaver,
        1,
    ),
    entry(
        Wardens,
        "weaver_5",
        "Mirror, Mirror",
        "Defeat the Prism Weaver 5 times",
        Stat::Weaver,
        5,
    ),
    entry(
        Wardens,
        "weaver_20",
        "Dark Side of the Room",
        "Defeat the Prism Weaver 20 times",
        Stat::Weaver,
        20,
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
        Wardens,
        "flawless_warden_veteran",
        "Can't Touch This",
        "Defeat 10 bosses without being hit",
        Stat::FlawlessWardens,
        10,
    ),
    entry(
        Wardens,
        "flawless_25",
        "What Boss?",
        "Defeat 25 bosses without being hit",
        Stat::FlawlessWardens,
        25,
    ),
    entry(
        Shellcraft,
        "first_perfect",
        "Nice Catch",
        "Perfect Catch: dash as a shell returns",
        Stat::Perfects,
        1,
    ),
    entry(
        Shellcraft,
        "perfect_catches_5",
        "Butterfingers No More",
        "Make 5 Perfect Catches",
        Stat::Perfects,
        5,
    )
    .repairs("trophies", "TROPHY GALLERY RESTORED"),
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
        "Look, No Hands",
        "Make 100 Perfect Catches",
        Stat::Perfects,
        100,
    )
    .unseals(Reward::Finish(ProfileFinish::Holographic)),
    entry(
        Shellcraft,
        "perfect_500",
        "I Could Do This Asleep",
        "Make 500 Perfect Catches",
        Stat::Perfects,
        500,
    ),
    entry(
        Shellcraft,
        "skewer_2",
        "Two Birds, One Shell",
        "Defeat 2 enemies with one recall",
        Stat::BestRecall,
        2,
    ),
    entry(
        Shellcraft,
        "grand_skewer",
        "Shish Kebab",
        "Defeat 3 enemies with one recall",
        Stat::BestRecall,
        3,
    ),
    entry(
        Shellcraft,
        "skewer_4",
        "Group Discount",
        "Defeat 4 enemies with one recall",
        Stat::BestRecall,
        4,
    ),
    entry(
        Shellcraft,
        "skewer_6",
        "Boomerang Effect",
        "Defeat 6 enemies with one recall",
        Stat::BestRecall,
        6,
    ),
    entry(
        Shellcraft,
        "close_calls_5",
        "Missed Me",
        "Dash past a shot or laser 5 times",
        Stat::CloseCalls,
        5,
    ),
    entry(
        Shellcraft,
        "close_calls_50",
        "There Is No Spoon",
        "Dash past a shot or laser 50 times",
        Stat::CloseCalls,
        50,
    ),
    entry(
        Shellcraft,
        "close_calls_250",
        "Plot Armour",
        "Dash past a shot or laser 250 times",
        Stat::CloseCalls,
        250,
    ),
    entry(
        Shellcraft,
        "carry_3",
        "Window Shopping",
        "Try 3 kinds of shell",
        Stat::ShellsCarried,
        3,
    ),
    entry(
        Shellcraft,
        "carry_5",
        "Sampler Platter",
        "Try 5 kinds of shell",
        Stat::ShellsCarried,
        5,
    )
    .unseals(Reward::Seal(ChallengeSeal::LockedLoadout)),
    entry(
        Shellcraft,
        "carry_all",
        "Gotta Carry 'Em All",
        "Try 7 kinds of shell",
        Stat::ShellsCarried,
        7,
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
        Shellcraft,
        "reflected_10",
        "No, You",
        "Defeat 10 enemies with reflected shots",
        Stat::ReflectedKills,
        10,
    ),
    entry(
        Shellcraft,
        "reflected_50",
        "I'm Rubber, You're Glue",
        "Defeat 50 enemies with reflected shots",
        Stat::ReflectedKills,
        50,
    ),
    entry(
        Shellcraft,
        "flight_school",
        "Flight School",
        "Bounce shells 150 times",
        Stat::Bounces,
        150,
    )
    .unseals(Reward::Apparel(Piece::Fins)),
    entry(
        Shellcraft,
        "bounces_500",
        "Nothing but Wall",
        "Bounce shells 500 times",
        Stat::Bounces,
        500,
    )
    .unseals(Reward::Seal(ChallengeSeal::RicochetOnly)),
    entry(
        Shellcraft,
        "bounces_2500",
        "Geometry Homework",
        "Bounce shells 2,500 times",
        Stat::Bounces,
        2_500,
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
        "Wrong Way, Indy",
        "Crush 10 enemies with boulders",
        Stat::Boulders,
        10,
    )
    .unseals(Reward::Seal(ChallengeSeal::BowlingAlley)),
    entry(
        Arena,
        "boulder_50",
        "Sisyphus Is Happy",
        "Crush 50 enemies with boulders",
        Stat::Boulders,
        50,
    ),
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
        "This Is Sparta",
        "Knock 15 things into pits",
        Stat::Punts,
        15,
    ),
    entry(
        Arena,
        "punt_75",
        "The Pit Looks Back",
        "Knock 75 things into pits",
        Stat::Punts,
        75,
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
        "Don't Look Back",
        "Set off 10 chain reactions",
        Stat::Chains,
        10,
    )
    .unseals(Reward::Seal(ChallengeSeal::Conductive)),
    entry(
        Arena,
        "chain_50",
        "Entirely Necessary",
        "Set off 50 chain reactions",
        Stat::Chains,
        50,
    ),
    entry(
        Arena,
        "props_100",
        "Housekeeping",
        "Smash 100 pieces of clutter",
        Stat::Props,
        100,
    )
    .unseals(Reward::Cloak("Salt")),
    entry(
        Arena,
        "props_1000",
        "I Never Liked That Vase",
        "Smash 1,000 pieces of clutter",
        Stat::Props,
        1_000,
    ),
    entry(
        Arena,
        "props_5000",
        "No Rupees Inside",
        "Smash 5,000 pieces of clutter",
        Stat::Props,
        5_000,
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
        "walls_50",
        "Was That Load-Bearing?",
        "Break 50 walls",
        Stat::Walls,
        50,
    ),
    entry(
        Arena,
        "walls_200",
        "Tear Down This Wall",
        "Break 200 walls",
        Stat::Walls,
        200,
    ),
    entry(
        Arena,
        "traps_5",
        "It's a Trap!",
        "Set off 5 traps",
        Stat::Traps,
        5,
    ),
    entry(
        Arena,
        "traps_25",
        "I Built These",
        "Set off 25 traps",
        Stat::Traps,
        25,
    ),
    entry(
        Arena,
        "traps_100",
        "Home Alone",
        "Set off 100 traps",
        Stat::Traps,
        100,
    ),
    entry(
        Mastery,
        "combo_10",
        "Warming Up",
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
        "C-C-C-Combo",
        "Reach a ×50 combo",
        Stat::Combo,
        50,
    )
    .unseals(Reward::Finish(ProfileFinish::Polychrome)),
    entry(
        Mastery,
        "combo_100",
        "Somebody Stop Me",
        "Reach a ×100 combo",
        Stat::Combo,
        100,
    ),
    entry(
        Mastery,
        "score_25k",
        "Loose Change",
        "Score 25,000 in one run",
        Stat::Score,
        25_000,
    ),
    entry(
        Mastery,
        "score_150k",
        "Nest Egg",
        "Score 150,000 in one run",
        Stat::Score,
        150_000,
    ),
    entry(
        Mastery,
        "score_500k",
        "Old Money",
        "Score 500,000 in one run",
        Stat::Score,
        500_000,
    ),
    entry(
        Mastery,
        "score_1m",
        "Well Over Nine Thousand",
        "Score 1,000,000 in one run",
        Stat::Score,
        1_000_000,
    ),
    entry(
        Mastery,
        "unscathed_3",
        "Fresh Robes",
        "Clear 3 chambers without a hit",
        Stat::Unscathed,
        3,
    )
    .unseals(Reward::Seal(ChallengeSeal::GlassPetal)),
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
        Mastery,
        "unscathed_25",
        "I Was Never Here",
        "Clear 25 chambers without a hit",
        Stat::Unscathed,
        25,
    ),
    entry(
        Mastery,
        "unscathed_200",
        "Built Different",
        "Clear 200 chambers without a hit",
        Stat::Unscathed,
        200,
    ),
    entry(
        Mastery,
        "talon_strike",
        "Doorman",
        "Defeat 40 enemies",
        Stat::Kills,
        40,
    )
    .unseals(Reward::Apparel(Piece::Talons)),
    entry(
        Mastery,
        "kills_100",
        "Caretaker",
        "Defeat 100 enemies",
        Stat::Kills,
        100,
    )
    .unseals(Reward::Cloak("Ochre")),
    entry(
        Mastery,
        "enemy_hunter",
        "Exterminator",
        "Defeat 500 enemies",
        Stat::Kills,
        500,
    ),
    entry(
        Mastery,
        "kills_1000",
        "Landlord",
        "Defeat 1,000 enemies",
        Stat::Kills,
        1_000,
    ),
    entry(
        Mastery,
        "kills_5000",
        "Natural Disaster",
        "Defeat 5,000 enemies",
        Stat::Kills,
        5_000,
    ),
    entry(
        Mastery,
        "kills_10000",
        "Act of God",
        "Defeat 10,000 enemies",
        Stat::Kills,
        10_000,
    ),
    entry(
        Mastery,
        "simultaneous_two",
        "Double Kill",
        "Defeat 2 enemies at once",
        Stat::MostKillsAtOnce,
        2,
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
        Mastery,
        "simultaneous_six",
        "Everybody Out",
        "Defeat 6 enemies at once",
        Stat::MostKillsAtOnce,
        6,
    ),
    entry(
        Challenges,
        "win_daily",
        "Daily Grind",
        "Finish a Daily run",
        Stat::Win(GameMode::Daily),
        1,
    )
    .unseals(Reward::Finish(ProfileFinish::Silver)),
    entry(
        Challenges,
        "win_daily_5",
        "The Regular",
        "Finish a Daily run 5 times",
        Stat::Win(GameMode::Daily),
        5,
    ),
    entry(
        Challenges,
        "win_daily_20",
        "Set Your Sundial By Me",
        "Finish a Daily run 20 times",
        Stat::Win(GameMode::Daily),
        20,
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
        "win_blitz_5",
        "Gotta Go Fast",
        "Finish a Blitz 5 times",
        Stat::Win(GameMode::Blitz),
        5,
    ),
    entry(
        Challenges,
        "win_blitz_20",
        "Blink and You Missed It",
        "Finish a Blitz 20 times",
        Stat::Win(GameMode::Blitz),
        20,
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
        "win_gauntlet_5",
        "Exit Interviews",
        "Finish the Boss Gauntlet 5 times",
        Stat::Win(GameMode::Gauntlet),
        5,
    ),
    entry(
        Challenges,
        "win_gauntlet_20",
        "Under New Management",
        "Finish the Boss Gauntlet 20 times",
        Stat::Win(GameMode::Gauntlet),
        20,
    ),
    entry(
        Challenges,
        "win_ascent",
        "Because It's There",
        "Finish the 20-Chamber Ascent",
        Stat::Win(GameMode::Ascent),
        1,
    )
    .unseals(Reward::Finish(ProfileFinish::Gold)),
    entry(
        Challenges,
        "win_ascent_5",
        "Stairs. Again.",
        "Finish the 20-Chamber Ascent 5 times",
        Stat::Win(GameMode::Ascent),
        5,
    ),
    entry(
        Challenges,
        "win_ascent_20",
        "Top of the World",
        "Finish the 20-Chamber Ascent 20 times",
        Stat::Win(GameMode::Ascent),
        20,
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
        "seal_pure_kinetic_25",
        "Vanilla, Please",
        "Clear 25 chambers with Basic Shells on",
        Stat::SealChambers(ChallengeSeal::PureKinetic),
        25,
    ),
    entry(
        Challenges,
        "seal_pure_kinetic_100",
        "A Classic Never Dies",
        "Clear 100 chambers with Basic Shells on",
        Stat::SealChambers(ChallengeSeal::PureKinetic),
        100,
    ),
    entry(
        Challenges,
        "seal_one_shell",
        "One Is Plenty",
        "Clear 5 chambers with One Shell on",
        Stat::SealChambers(ChallengeSeal::OneShell),
        5,
    ),
    entry(
        Challenges,
        "seal_one_shell_25",
        "The One Shell",
        "Clear 25 chambers with One Shell on",
        Stat::SealChambers(ChallengeSeal::OneShell),
        25,
    ),
    entry(
        Challenges,
        "seal_one_shell_100",
        "My Precious",
        "Clear 100 chambers with One Shell on",
        Stat::SealChambers(ChallengeSeal::OneShell),
        100,
    ),
    entry(
        Challenges,
        "seal_glass_petal",
        "Handle With Care",
        "Clear 5 chambers with One Hit on",
        Stat::SealChambers(ChallengeSeal::GlassPetal),
        5,
    ),
    entry(
        Challenges,
        "seal_glass_petal_25",
        "Fra-gee-lay",
        "Clear 25 chambers with One Hit on",
        Stat::SealChambers(ChallengeSeal::GlassPetal),
        25,
    ),
    entry(
        Challenges,
        "seal_glass_petal_100",
        "Unbreakable",
        "Clear 100 chambers with One Hit on",
        Stat::SealChambers(ChallengeSeal::GlassPetal),
        100,
    ),
    entry(
        Challenges,
        "seal_all_risk",
        "The More the Merrier",
        "Clear 5 chambers with Extra Enemies on",
        Stat::SealChambers(ChallengeSeal::AllRisk),
        5,
    ),
    entry(
        Challenges,
        "seal_all_risk_25",
        "Fire Code Violation",
        "Clear 25 chambers with Extra Enemies on",
        Stat::SealChambers(ChallengeSeal::AllRisk),
        25,
    ),
    entry(
        Challenges,
        "seal_all_risk_100",
        "They Keep Coming",
        "Clear 100 chambers with Extra Enemies on",
        Stat::SealChambers(ChallengeSeal::AllRisk),
        100,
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
        "seal_ricochet_only_25",
        "Off the Wall",
        "Clear 25 chambers with Bank Shots on",
        Stat::SealChambers(ChallengeSeal::RicochetOnly),
        25,
    ),
    entry(
        Challenges,
        "seal_ricochet_only_100",
        "Calculated",
        "Clear 100 chambers with Bank Shots on",
        Stat::SealChambers(ChallengeSeal::RicochetOnly),
        100,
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
        "seal_locked_loadout_25",
        "Till Death Do Us Part",
        "Clear 25 chambers with No Swapping on",
        Stat::SealChambers(ChallengeSeal::LockedLoadout),
        25,
    ),
    entry(
        Challenges,
        "seal_locked_loadout_100",
        "Even After Death",
        "Clear 100 chambers with No Swapping on",
        Stat::SealChambers(ChallengeSeal::LockedLoadout),
        100,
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
        "seal_bowling_alley_25",
        "Turkey",
        "Clear 25 chambers with Bowling Alley on",
        Stat::SealChambers(ChallengeSeal::BowlingAlley),
        25,
    ),
    entry(
        Challenges,
        "seal_bowling_alley_100",
        "The Dude Abides",
        "Clear 100 chambers with Bowling Alley on",
        Stat::SealChambers(ChallengeSeal::BowlingAlley),
        100,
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
        Challenges,
        "seal_conductive_25",
        "Shocking, Really",
        "Clear 25 chambers with Shock Shells on",
        Stat::SealChambers(ChallengeSeal::Conductive),
        25,
    ),
    entry(
        Challenges,
        "seal_conductive_100",
        "Unlimited Power",
        "Clear 100 chambers with Shock Shells on",
        Stat::SealChambers(ChallengeSeal::Conductive),
        100,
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
        Challenges,
        "seal_game_speed_25",
        "Double Espresso",
        "Clear 25 chambers with Game Speed on",
        Stat::SealChambers(ChallengeSeal::GameSpeed),
        25,
    ),
    entry(
        Challenges,
        "seal_game_speed_100",
        "Skipping the Cutscene",
        "Clear 100 chambers with Game Speed on",
        Stat::SealChambers(ChallengeSeal::GameSpeed),
        100,
    ),
    entry(
        Challenges,
        "three_seals",
        "Extra Homework",
        "Clear a chamber with 3 challenges on",
        Stat::SealStack,
        3,
    ),
    entry(
        Challenges,
        "seal_stack_five",
        "Against the Odds",
        "Clear a chamber with 5 challenges on",
        Stat::SealStack,
        5,
    ),
    entry(
        Challenges,
        "seal_stack_eight",
        "This Is Fine",
        "Clear a chamber with 8 challenges on",
        Stat::SealStack,
        8,
    ),
];

/// Profile counters and records for the statistics screen.
/// The tiers of one stat, lowest first.
pub fn ladders() -> impl Iterator<Item = &'static [Achievement]> {
    ACHIEVEMENTS.chunk_by(|a, b| a.stat == b.stat)
}

/// What a profile is known as, from how many foes it has seen off.
pub fn title(profile: &ProfileData) -> Option<&'static str> {
    ACHIEVEMENTS
        .iter()
        .rfind(|a| a.stat == Stat::Kills && profile.achievements.contains(a.id))
        .map(|a| a.title)
}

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

/// The achievement still standing between `profile` and `reward`, if any.
pub(crate) fn missing(profile: &ProfileData, reward: Reward) -> Option<&'static Achievement> {
    holder(reward).filter(|a| !profile.achievements.contains(a.id))
}

fn has(profile: &ProfileData, reward: Reward) -> bool {
    missing(profile, reward).is_none()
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
    }

    #[test]
    fn every_achievement_is_one_tier_of_a_rising_ladder() {
        let mut stats = BTreeSet::new();
        for ladder in ladders() {
            let first = &ladder[0];
            assert!(ladder.len() >= 3, "{}", first.id);
            assert!(stats.insert(first.stat.key()), "{} is split", first.id);
            for pair in ladder.windows(2) {
                assert!(pair[0].goal < pair[1].goal, "{}", pair[1].id);
                assert_eq!(pair[0].category, pair[1].category);
            }
        }
        let titles: BTreeSet<&str> = ACHIEVEMENTS.iter().map(|a| a.title).collect();
        assert_eq!(titles.len(), ACHIEVEMENTS.len(), "a title is used twice");
        // Each tab fits on screen in two columns.
        for category in Category::ALL {
            let count = ladders().filter(|l| l[0].category == category).count();
            assert!((1..=14).contains(&count), "{}: {count}", category.label());
        }
    }

    #[test]
    fn kills_earn_a_title() {
        let mut p = newcomer();
        assert_eq!(title(&p), None);
        p.add_stat(Stat::Kills, 600);
        grant(&mut p);
        assert_eq!(title(&p), Some("Exterminator"));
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
