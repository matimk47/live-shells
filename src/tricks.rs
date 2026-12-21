//! Trick pop-up feed, and the counting that achievements are measured by. Nothing counts in
//! the Hub courtyard or F1 Sandbox, so practice play never farms them.

use std::collections::{HashSet, VecDeque};

use bevy::prelude::*;
use sim::game::Event;

use crate::achievements::{self, Achievement, Stat};
use crate::persistence::{self, ProfileData};
use crate::profiles::ProfileStore;
use crate::sandbox::Sandbox;
use crate::session::{Demo, RunPhase, Session, SimEvent};

const TRICK_TTL: f32 = 1.45;
const UNLOCK_TTL: f32 = 3.0;
const MAX_ACTIVE_TRICKS: usize = 2;
const CHAIN_WINDOW_SECS: f32 = 0.70;
const SAVE_INTERVAL_NANOS: u64 = 10_000_000_000;
/// How many foes one recall has to drop for each skewer callout.
const SKEWERS: [(u8, TrickKind, Stat); 3] = [
    (2, TrickKind::DoubleSkewer, Stat::Skewer2),
    (3, TrickKind::TripleSkewer, Stat::Skewer3),
    (4, TrickKind::GrandSkewer, Stat::Skewer4),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrickKind {
    DoubleSkewer,
    TripleSkewer,
    GrandSkewer,
    CloseCall,
    PerfectCatch,
    BoulderCrush,
    CliffPunt,
    ReflectKill,
    ChainBlast,
    Unscathed,
}

impl TrickKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::DoubleSkewer => "DOUBLE KILL",
            Self::TripleSkewer => "TRIPLE KILL",
            Self::GrandSkewer => "MULTI KILL",
            Self::CloseCall => "CLOSE CALL",
            Self::PerfectCatch => "PERFECT CATCH",
            Self::BoulderCrush => "CRUSHED",
            Self::CliffPunt => "INTO THE PIT",
            Self::ReflectKill => "DEFLECTED KILL",
            Self::ChainBlast => "CHAIN REACTION",
            Self::Unscathed => "NO DAMAGE",
        }
    }

    pub fn bonus_text(self) -> &'static str {
        match self {
            Self::DoubleSkewer => "+150",
            Self::TripleSkewer => "+300",
            Self::GrandSkewer => "+500",
            Self::CloseCall => "+40",
            Self::PerfectCatch => "+50",
            Self::BoulderCrush => "+30",
            Self::CliffPunt => "+100",
            Self::ReflectKill => "+120",
            Self::ChainBlast => "+120",
            Self::Unscathed => "+500",
        }
    }

    pub fn accent(self) -> Color {
        match self {
            Self::DoubleSkewer | Self::TripleSkewer | Self::GrandSkewer | Self::Unscathed => {
                Color::srgb_u8(0xFF, 0xD1, 0x66)
            }
            Self::CloseCall | Self::PerfectCatch => Color::srgb_u8(0x2E, 0xE6, 0xD6),
            Self::BoulderCrush | Self::ChainBlast => Color::srgb_u8(0xFF, 0x8A, 0x4C),
            Self::CliffPunt => Color::srgb_u8(0x74, 0xC8, 0xFF),
            Self::ReflectKill => Color::srgb_u8(0xC8, 0x90, 0xFF),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TrickToast {
    pub kind: TrickKind,
    pub age: f32,
    pub ttl: f32,
}

#[derive(Debug, Clone)]
pub struct UnlockToast {
    pub title: String,
    pub subtitle: String,
    pub age: f32,
    pub ttl: f32,
}

/// Active trick callouts and achievement unlock notifications.
#[derive(Resource, Default)]
pub struct TrickFeed {
    pub tricks: Vec<TrickToast>,
    pub unlock_queue: VecDeque<UnlockToast>,
    pub current_unlock: Option<UnlockToast>,
    // Seconds since the last blast, to spot chain reactions.
    last_blast_age: Option<f32>,
    /// Foes the current recall had dropped when last looked.
    recall_kills: u8,
    /// Foes already counted in this room, including bosses that can revive.
    defeated: HashSet<u32>,
    layout: Option<u32>,
    trick_age: f32,
    trick_chain: u64,
    play_nanos: u64,
    longest_run_millis: u64,
    /// The profile whose counts are not on disk yet.
    unsaved: Option<String>,
    profile_id: Option<String>,
}

impl TrickFeed {
    pub fn push_trick(&mut self, kind: TrickKind) {
        // Avoid stacking identical back-to-back callouts on the same frame.
        if self
            .tricks
            .first()
            .is_some_and(|t| t.kind == kind && t.age < 0.25)
        {
            return;
        }
        self.tricks.insert(
            0,
            TrickToast {
                kind,
                age: 0.0,
                ttl: TRICK_TTL,
            },
        );
        if self.tricks.len() > MAX_ACTIVE_TRICKS {
            self.tricks.truncate(MAX_ACTIVE_TRICKS);
        }
    }

    fn record_trick(&mut self, kind: TrickKind, profile: &mut ProfileData) {
        if self.trick_age > CHAIN_WINDOW_SECS {
            self.trick_chain = 0;
        }
        self.trick_age = 0.0;
        self.trick_chain = self.trick_chain.saturating_add(1);
        profile.raise_stat(Stat::LongestTrickChain, self.trick_chain);
        self.push_trick(kind);
    }

    fn reset_room(&mut self, layout: Option<u32>) {
        self.layout = layout;
        self.last_blast_age = None;
        self.trick_chain = 0;
        self.recall_kills = 0;
        self.defeated.clear();
    }

    fn age_chain(&mut self, dt: f32) {
        self.trick_age += dt;
        if let Some(age) = &mut self.last_blast_age {
            *age += dt;
        }
    }

    fn queue_unlock(&mut self, def: &Achievement) {
        let subtitle = match (def.reward, def.repair) {
            (Some(reward), _) => reward.label(),
            (None, Some((_, repaired))) => repaired.to_owned(),
            (None, None) => "ACHIEVEMENT UNLOCKED".to_owned(),
        };
        self.unlock_queue.push_back(UnlockToast {
            title: def.title.to_uppercase(),
            subtitle,
            age: 0.0,
            ttl: UNLOCK_TTL,
        });
    }

    /// Ages the callouts, and the unlock card while `showing_card`.
    fn tick(&mut self, dt: f32, showing_card: bool) {
        for t in &mut self.tricks {
            t.age += dt;
        }
        self.tricks.retain(|t| t.age < t.ttl);

        if !showing_card {
            return;
        }
        if let Some(cur) = &mut self.current_unlock {
            cur.age += dt;
            if cur.age >= cur.ttl {
                self.current_unlock = None;
            }
        }
        if self.current_unlock.is_none() {
            self.current_unlock = self.unlock_queue.pop_front();
        }
    }

    /// Calls out the tricks in one batch of events and adds them to the profile's counts.
    fn observe(&mut self, events: &[Event], session: &Session, profile: &mut ProfileData) {
        let mut kills_at_once = 0;
        for &event in events {
            if let Event::Destroyed { uid, foe: true, .. } = event
                && self.defeated.insert(uid)
            {
                kills_at_once += 1;
            }
            self.observe_event(event, events, session, profile);
        }
        if kills_at_once > 0 {
            profile.add_stat(Stat::Kills, kills_at_once);
            profile.raise_stat(Stat::MostKillsAtOnce, kills_at_once);
        }

        let kills = session.game.recall_kills();
        let mut skewer = None;
        for (needed, trick, stat) in SKEWERS {
            if kills >= needed && self.recall_kills < needed {
                profile.add_stat(stat, 1);
                skewer = Some(trick);
            }
        }
        if let Some(trick) = skewer {
            self.record_trick(trick, profile);
        }
        self.recall_kills = kills;
        profile.raise_stat(Stat::BestRecall, u64::from(kills));
        self.observe_records(session, profile);
    }

    fn observe_records(&self, session: &Session, profile: &mut ProfileData) {
        profile.raise_stat(Stat::Reach, u64::from(session.run.depth) + 1);
        profile.raise_stat(Stat::Combo, u64::from(session.game.best_combo));
        profile.raise_stat(Stat::Score, session.game.score.max(session.run.best_score));
        profile.raise_stat(Stat::BestClearStreak, u64::from(session.run.best_streak));
        for id in session
            .run
            .equipped
            .iter()
            .map(String::as_str)
            .chain(session.game.kits.iter().map(|kit| kit.id.as_ref()))
        {
            if !profile.shells_seen.contains(id) {
                profile.shells_seen.insert(id.to_owned());
            }
        }
    }

    fn observe_event(
        &mut self,
        event: Event,
        frame_events: &[Event],
        session: &Session,
        profile: &mut ProfileData,
    ) {
        match event {
            Event::NearMiss { .. } => {
                profile.add_stat(Stat::CloseCalls, 1);
                self.record_trick(TrickKind::CloseCall, profile);
            }
            Event::PerfectCatch { .. } => {
                profile.add_stat(Stat::Perfects, 1);
                self.record_trick(TrickKind::PerfectCatch, profile);
            }
            Event::Smash { pos } => {
                let hit_body = frame_events.iter().any(|e| match *e {
                    Event::Struck { pos: at, .. } | Event::Destroyed { pos: at, .. } => {
                        at.distance_squared(pos) < 1e-4
                    }
                    _ => false,
                });
                if hit_body {
                    profile.add_stat(Stat::Boulders, 1);
                    self.record_trick(TrickKind::BoulderCrush, profile);
                }
            }
            Event::Fell { .. } => {
                profile.add_stat(Stat::Punts, 1);
                self.record_trick(TrickKind::CliffPunt, profile);
            }
            Event::ReflectedKill { .. } => {
                profile.add_stat(Stat::ReflectedKills, 1);
                self.record_trick(TrickKind::ReflectKill, profile);
            }
            Event::Blast { .. } => {
                profile.add_stat(Stat::Blasts, 1);
                if self
                    .last_blast_age
                    .is_some_and(|age| age <= CHAIN_WINDOW_SECS)
                {
                    profile.add_stat(Stat::Chains, 1);
                    self.record_trick(TrickKind::ChainBlast, profile);
                }
                self.last_blast_age = Some(0.0);
            }
            Event::Fired { supercharged, .. } => {
                profile.add_stat(Stat::Shots, 1);
                if supercharged {
                    profile.add_stat(Stat::ChargedShots, 1);
                }
            }
            Event::RecallStarted { .. } => profile.add_stat(Stat::Recalls, 1),
            Event::Caught { .. } => profile.add_stat(Stat::Catches, 1),
            Event::Recovered { .. } => profile.add_stat(Stat::Recoveries, 1),
            Event::ShellHit { .. } => profile.add_stat(Stat::ShellHits, 1),
            Event::Dashed => profile.add_stat(Stat::Dashes, 1),
            Event::PlayerHit { .. } => profile.add_stat(Stat::HitsTaken, 1),
            Event::PetalLost { .. } => profile.add_stat(Stat::PetalsLost, 1),
            Event::PetalRegrown { .. } => profile.add_stat(Stat::PetalsRegrown, 1),
            Event::ShotBroken { .. } => profile.add_stat(Stat::ShotsBroken, 1),
            Event::ShotTurned {
                converted: true, ..
            } => profile.add_stat(Stat::ShotsConverted, 1),
            Event::TrapTriggered { .. } => profile.add_stat(Stat::Traps, 1),
            Event::Collected { trinket: true, .. } => profile.add_stat(Stat::Trinkets, 1),
            Event::RunLost if !matches!(session.run.phase, RunPhase::Victory { .. }) => {
                if session.run.rules.saves_progress {
                    let seed = session.run.seed;
                    if profile.defeated_run_seed == Some(seed) {
                        return;
                    }
                    profile.defeated_run_seed = Some(seed);
                }
                profile.runs_completed = profile.runs_completed.saturating_add(1);
                profile.add_stat(Stat::RunsLost, 1);
                profile.raise_stat(Stat::LongestRunMillis, run_millis(session));
            }
            Event::PropBroken { .. } => profile.add_stat(Stat::Props, 1),
            Event::WallBroken { .. } => profile.add_stat(Stat::Walls, 1),
            Event::Bounced { .. } => profile.add_stat(Stat::Bounces, 1),
            Event::RoomCleared => self.observe_clear(session, profile),
            _ => {}
        }
    }

    fn observe_clear(&mut self, session: &Session, profile: &mut ProfileData) {
        let run = &session.run;
        let flawless = !session.game.took_hit_this_room;
        if run.rules.saves_progress {
            if profile
                .cleared_checkpoint
                .is_some_and(|(seed, depth)| seed == run.seed && depth >= run.depth)
            {
                return;
            }
            profile.cleared_checkpoint = Some((run.seed, run.depth));
        }
        profile.add_stat(Stat::Chambers, 1);
        profile.raise_stat(Stat::BestClearStreak, u64::from(run.streak) + 1);
        if run.risky {
            profile.add_stat(Stat::RiskChambers, 1);
        }
        if run.is_warden {
            profile.add_stat(Stat::Wardens, 1);
            if flawless {
                profile.add_stat(Stat::FlawlessWardens, 1);
            }
            let kind = match run.last_warden.as_deref() {
                Some("bastion_crab") => Some(Stat::Bastion),
                Some("twin_pendulums") => Some(Stat::Pendulums),
                Some("prism_weaver") => Some(Stat::Weaver),
                _ => None,
            };
            if let Some(stat) = kind {
                profile.add_stat(stat, 1);
            }
        }
        if flawless {
            profile.add_stat(Stat::Unscathed, 1);
            self.record_trick(TrickKind::Unscathed, profile);
        }
        let seals = run.rules.seals;
        let mut active_seals = 0;
        for seal in sim::modes::ChallengeSeal::ALL {
            if seals.has(seal) && seals.bonus_percent(seal) > 0 {
                profile.add_stat(Stat::SealChambers(seal), 1);
                active_seals += 1;
            }
        }
        profile.raise_stat(Stat::SealStack, active_seals);
        if run.rules.is_finale_depth(run.depth) && !matches!(run.phase, RunPhase::Dying { .. }) {
            profile.runs_completed = profile.runs_completed.saturating_add(1);
            profile.add_stat(Stat::Win(run.rules.mode), 1);
            let elapsed = run_millis(session);
            profile.raise_stat(Stat::LongestRunMillis, elapsed);
            let fastest = Stat::FastestWinMillis(run.rules.mode);
            let best = profile.stat(fastest);
            if elapsed > 0 && (best == 0 || elapsed < best) {
                profile.stats.insert(fastest.key(), elapsed);
            }
        }
    }

    /// Unlocks whatever the active profile now meets, and queues a card for each.
    fn unlock(&mut self, profiles: &mut ProfileStore) -> bool {
        let new = achievements::grant(profiles.active_mut());
        if new.is_empty() {
            return false;
        }
        for def in new {
            self.queue_unlock(def);
        }
        profiles.revision += 1;
        true
    }

    /// Writes out counts that are still only in memory.
    fn save(&mut self, profiles: &mut ProfileStore) {
        if let Some(id) = self.unsaved.take()
            && let Some(profile) = profiles.profiles.iter_mut().find(|p| p.id == id)
        {
            profile.add_stat(Stat::PlayNanos, self.play_nanos);
            profile.raise_stat(Stat::LongestRunMillis, self.longest_run_millis);
            persistence::save_profile(profile);
        }
        self.play_nanos = 0;
        self.longest_run_millis = 0;
    }
}

fn run_millis(session: &Session) -> u64 {
    (session.run.run_time * 1000.0).round() as u64
}

pub fn plugin(app: &mut App) {
    app.init_resource::<TrickFeed>()
        .add_systems(
            FixedUpdate,
            track_tricks_and_achievements.after(crate::session::step),
        )
        .add_systems(Update, tick_toasts)
        // After everything that might ask to quit.
        .add_systems(Last, save_on_exit);
}

fn tick_toasts(
    time: Res<Time<Virtual>>,
    session: Res<Session>,
    mut profiles: ResMut<ProfileStore>,
    mut feed: ResMut<TrickFeed>,
) {
    feed.tick(time.delta_secs(), session.run.phase == RunPhase::Playing);
    if time.is_paused() || !session.live_run() {
        feed.save(&mut profiles);
    }
}

fn save_on_exit(
    mut exits: MessageReader<AppExit>,
    mut profiles: ResMut<ProfileStore>,
    mut feed: ResMut<TrickFeed>,
) {
    if exits.read().count() > 0 {
        feed.save(&mut profiles);
    }
}

#[allow(clippy::too_many_arguments)]
fn track_tricks_and_achievements(
    time: Res<Time<Fixed>>,
    mut session: ResMut<Session>,
    sandbox: Res<Sandbox>,
    demo: Option<Res<Demo>>,
    mut profiles: ResMut<ProfileStore>,
    mut feed: ResMut<TrickFeed>,
    mut events: MessageReader<SimEvent>,
    mut batch: Local<Vec<Event>>,
) {
    batch.clear();
    batch.extend(events.read().map(|e| e.0));

    if feed.profile_id.as_deref() != Some(profiles.active().id.as_str()) {
        feed.save(&mut profiles);
        feed.profile_id = Some(profiles.active().id.clone());
        feed.reset_room(None);
        feed.tricks.clear();
        feed.current_unlock = None;
        feed.unlock_queue.clear();
    }
    if !session.live_run() || sandbox.active {
        feed.reset_room(None);
        feed.save(&mut profiles);
        return;
    }
    if !session.stats_active_tick && !batch.contains(&Event::RunLost) {
        return;
    }
    let new_room = feed.layout != Some(session.layout);
    if new_room {
        feed.reset_room(Some(session.layout));
    }
    let started = std::mem::take(&mut session.stats_start_pending);
    if session.game.recall_kills() == 0 {
        feed.recall_kills = 0;
    }

    // One batch is exactly one gameplay step, independent of the number of steps per frame.
    feed.age_chain((1.0 / sim::game::STEP_HZ) as f32);
    if demo.is_some() || session.throwaway {
        if !batch.is_empty() {
            let mut scratch = profiles.active().clone();
            feed.observe(&batch, &session, &mut scratch);
        }
        return;
    }

    let first_observation = started || new_room || feed.unsaved.is_none();
    if started {
        let profile = profiles.active_mut();
        profile.add_stat(Stat::RunsStarted, 1);
        profile.add_stat(Stat::ModeStarts(session.run.rules.mode), 1);
    }
    if first_observation {
        feed.unsaved = Some(profiles.active().id.clone());
        feed.observe_records(&session, profiles.active_mut());
    }
    if session.stats_active_tick {
        feed.play_nanos += time.timestep().as_nanos() as u64;
    }
    feed.longest_run_millis = feed.longest_run_millis.max(run_millis(&session));
    let boundary = batch
        .iter()
        .any(|e| matches!(e, Event::RoomCleared | Event::RunLost));
    if !batch.is_empty() {
        feed.observe(&batch, &session, profiles.active_mut());
    }
    if ((first_observation || !batch.is_empty()) && feed.unlock(&mut profiles))
        || started
        || boundary
        || feed.play_nanos >= SAVE_INTERVAL_NANOS
    {
        feed.save(&mut profiles);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::arena::Arena;
    use sim::game::Game;

    fn test_session(depth: u32) -> Session {
        let mut s = Session::around(Game::new(Arena::default(), Vec2::ZERO));
        s.run.depth = depth;
        s
    }

    #[test]
    fn multi_kill_record_uses_one_step_and_only_distinct_foes() {
        let mut feed = TrickFeed::default();
        let mut profile = ProfileData::new("p1", "Tester", 0);
        let s = test_session(0);
        let destroyed = |uid, foe| Event::Destroyed {
            uid,
            foe,
            pos: Vec2::ZERO,
        };
        feed.observe(
            &[destroyed(1, true), destroyed(2, true), destroyed(3, false)],
            &s,
            &mut profile,
        );
        feed.observe(&[destroyed(2, true), destroyed(4, true)], &s, &mut profile);
        assert_eq!(profile.stat(Stat::Kills), 3);
        assert_eq!(profile.stat(Stat::MostKillsAtOnce), 2);

        feed.reset_room(Some(1));
        feed.observe(&[destroyed(2, true)], &s, &mut profile);
        assert_eq!(profile.stat(Stat::Kills), 4);
        assert_eq!(profile.stat(Stat::MostKillsAtOnce), 2);
    }

    #[test]
    fn trick_chain_uses_simulation_time_and_resets_at_room_boundaries() {
        let mut feed = TrickFeed::default();
        let mut profile = ProfileData::new("p1", "Tester", 0);
        let s = test_session(0);
        let close = Event::NearMiss { pos: Vec2::ZERO };
        feed.observe(&[close, close], &s, &mut profile);
        feed.age_chain(0.5);
        feed.observe(&[close], &s, &mut profile);
        feed.age_chain(0.71);
        feed.observe(&[close, close], &s, &mut profile);
        feed.reset_room(Some(1));
        feed.observe(&[close, close], &s, &mut profile);
        assert_eq!(profile.stat(Stat::LongestTrickChain), 3);
        assert_eq!(profile.stat(Stat::CloseCalls), 7);
    }

    #[test]
    fn replaying_a_saved_chamber_does_not_count_its_clear_twice() {
        let mut feed = TrickFeed::default();
        let mut profile = ProfileData::new("p1", "Tester", 0);
        let mut s = test_session(3);
        feed.observe(&[Event::RoomCleared], &s, &mut profile);

        profile = ProfileData::decode(&profile.encode()).unwrap();
        feed.reset_room(Some(1));
        feed.observe(&[Event::RoomCleared], &s, &mut profile);
        assert_eq!(profile.stat(Stat::Chambers), 1);

        s.run.seed += 1;
        feed.observe(&[Event::RoomCleared], &s, &mut profile);
        assert_eq!(profile.stat(Stat::Chambers), 2);
        let mut other = ProfileData::new("p2", "Other", 0);
        feed.observe(&[Event::RoomCleared], &s, &mut other);
        assert_eq!(other.stat(Stat::Chambers), 1);
    }

    #[test]
    fn replaying_a_defeated_run_does_not_count_another_finish() {
        let mut feed = TrickFeed::default();
        let mut profile = ProfileData::new("p1", "Tester", 0);
        let mut s = test_session(3);
        feed.observe(&[Event::RunLost], &s, &mut profile);

        profile = ProfileData::decode(&profile.encode()).unwrap();
        s.run.depth += 1;
        feed.observe(&[Event::RunLost], &s, &mut profile);
        assert_eq!(profile.stat(Stat::RunsLost), 1);
        assert_eq!(profile.runs_completed, 1);

        s.run.seed += 1;
        feed.observe(&[Event::RunLost], &s, &mut profile);
        assert_eq!(profile.stat(Stat::RunsLost), 2);
        assert_eq!(profile.runs_completed, 2);
    }

    #[test]
    fn pending_play_time_is_written_to_its_original_profile_after_switching() {
        let mut profiles = ProfileStore::memory();
        let owner = profiles.active().id.clone();
        let mut feed = TrickFeed {
            unsaved: Some(owner.clone()),
            play_nanos: 4_000_000_000,
            ..Default::default()
        };
        profiles.create_profile(Some("Other"));
        feed.save(&mut profiles);
        assert_eq!(profiles.active().stat(Stat::PlayNanos), 0);
        let previous = profiles.profiles.iter().find(|p| p.id == owner).unwrap();
        assert_eq!(previous.stat(Stat::PlayNanos), 4_000_000_000);
        feed.save(&mut profiles);
        assert_eq!(feed.play_nanos, 0);
    }

    #[test]
    fn chain_blast_boulder_crush_and_close_call_emit_expected_tricks() {
        let mut feed = TrickFeed::default();
        let mut profile = ProfileData::new("p1", "Tester", 0);
        let s = test_session(0);

        feed.observe(&[Event::NearMiss { pos: Vec2::ZERO }], &s, &mut profile);
        assert_eq!(feed.tricks[0].kind, TrickKind::CloseCall);

        // Two blasts within the chain window emit CHAIN BLAST.
        let blast = |pos| Event::Blast { pos, radius: 3.0 };
        feed.observe(&[blast(Vec2::ZERO)], &s, &mut profile);
        feed.age_chain(0.25);
        feed.observe(&[blast(Vec2::X)], &s, &mut profile);
        assert_eq!(feed.tricks[0].kind, TrickKind::ChainBlast);
        assert_eq!(profile.stat(Stat::Chains), 1);

        // Smash without hitting a body does NOT fire BOULDER CRUSH.
        feed.observe(&[Event::Smash { pos: Vec2::Y }], &s, &mut profile);
        assert_ne!(feed.tricks[0].kind, TrickKind::BoulderCrush);

        let frame = [
            Event::Smash { pos: Vec2::Y },
            Event::Struck {
                uid: 7,
                pos: Vec2::Y,
            },
        ];
        feed.observe(&frame, &s, &mut profile);
        assert_eq!(feed.tricks[0].kind, TrickKind::BoulderCrush);
        assert_eq!(profile.stat(Stat::Boulders), 1);
    }

    #[test]
    fn challenge_clear_only_counts_seals_that_contribute_to_the_run() {
        use sim::modes::{ChallengeSeal, GameMode, RunRules, SealSet};

        let mut feed = TrickFeed::default();
        let mut profile = ProfileData::new("p1", "Tester", 0);
        let mut s = test_session(0);
        let mut seals = SealSet::single(ChallengeSeal::PureKinetic);
        seals.toggle(ChallengeSeal::LockedLoadout);
        seals.toggle(ChallengeSeal::GameSpeed);
        s.run.rules = RunRules::for_mode(GameMode::Endless, seals);

        for _ in 0..5 {
            feed.observe(&[Event::RoomCleared], &s, &mut profile);
            s.run.depth += 1;
        }
        assert_eq!(
            profile.stat(Stat::SealChambers(ChallengeSeal::LockedLoadout)),
            0
        );
        assert_eq!(
            profile.stat(Stat::SealChambers(ChallengeSeal::GameSpeed)),
            5
        );
        assert_eq!(profile.stat(Stat::SealStack), 2);
        assert_eq!(profile.stat(Stat::ChallengeVariety), 2);
        achievements::grant(&mut profile);
        assert!(profile.achievements.contains("seal_game_speed"));
    }

    #[test]
    fn clearing_a_finale_warden_counts_the_win_the_warden_and_the_chamber() {
        let mut feed = TrickFeed::default();
        let mut profiles = ProfileStore::memory();
        let mut s = test_session(5);
        s.run.rules = sim::modes::RunRules::for_mode(
            sim::modes::GameMode::Gauntlet,
            sim::modes::SealSet::NONE,
        );
        s.run.is_warden = true;
        s.run.run_time = 64.125;
        s.run.last_warden = Some("prism_weaver".into());
        // Victory is already up when the events are read.
        s.run.phase = RunPhase::Victory { timer: 0.0 };

        feed.observe(
            &[Event::RunLost, Event::RoomCleared],
            &s,
            profiles.active_mut(),
        );
        let p = profiles.active();
        assert_eq!(p.stat(Stat::Win(sim::modes::GameMode::Gauntlet)), 1);
        assert_eq!(p.stat(Stat::Weaver), 1);
        assert_eq!(p.runs_completed, 1);
        assert_eq!(p.stat(Stat::RunsLost), 0);
        assert_eq!(p.stat(Stat::Wardens), 1);
        assert_eq!(p.stat(Stat::Reach), 6);

        assert!(feed.unlock(&mut profiles));
        assert!(profiles.active().achievements.contains("win_gauntlet"));
        let cards = feed.unlock_queue.len();
        assert!(!feed.unlock(&mut profiles), "each unlocks once");
        assert_eq!(feed.unlock_queue.len(), cards);

        let fastest = Stat::FastestWinMillis(sim::modes::GameMode::Gauntlet);
        let mut reloaded = ProfileData::decode(&profiles.active().encode()).unwrap();
        assert_eq!(reloaded.stat(fastest), 64_125);
        assert!(achievements::grant(&mut reloaded).is_empty());

        s.run.run_time = 65.0;
        feed.observe(&[Event::RoomCleared], &s, &mut reloaded);
        assert_eq!(reloaded.stat(fastest), 64_125);
        s.run.run_time = 60.0;
        feed.observe(&[Event::RoomCleared], &s, &mut reloaded);
        assert_eq!(reloaded.stat(fastest), 60_000);
    }

    #[test]
    fn reflect_kill_ignores_armour_deflect_and_fires_on_reflected_kill() {
        let mut feed = TrickFeed::default();
        let mut profiles = ProfileStore::memory();
        let s = test_session(0);

        feed.observe(
            &[
                Event::Deflected { pos: Vec2::ZERO },
                Event::Destroyed {
                    uid: 99,
                    foe: false,
                    pos: Vec2::X,
                },
            ],
            &s,
            profiles.active_mut(),
        );
        assert!(
            feed.tricks.is_empty(),
            "armour deflect followed by a normal kill must not trigger DEFLECTED KILL"
        );

        feed.observe(
            &[Event::ReflectedKill { pos: Vec2::X }],
            &s,
            profiles.active_mut(),
        );
        assert_eq!(feed.tricks.len(), 1);
        assert_eq!(feed.tricks[0].kind, TrickKind::ReflectKill);
    }
}
