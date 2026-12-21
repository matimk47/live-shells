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
    /// Foes seen in this room, so that only their ends count as kills.
    foes: HashSet<u32>,
    foes_layout: u32,
    /// The profile whose counts are not on disk yet.
    unsaved: Option<String>,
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
        if let Some(age) = &mut self.last_blast_age {
            *age += dt;
        }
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
        for &event in events {
            self.observe_event(event, events, session, profile);
        }

        let kills = session.game.recall_kills();
        for (needed, trick, stat) in SKEWERS {
            if kills >= needed && self.recall_kills < needed {
                profile.add_stat(stat, 1);
                self.push_trick(trick);
            }
        }
        self.recall_kills = kills;

        profile.raise_stat(Stat::Combo, u64::from(session.game.combo));
        profile.raise_stat(Stat::Score, session.game.score);
        for kit in &session.game.kits {
            if !profile.shells_seen.contains(kit.id.as_ref()) {
                profile.shells_seen.insert(kit.id.to_string());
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
                self.push_trick(TrickKind::CloseCall);
            }
            Event::PerfectCatch { .. } => {
                profile.add_stat(Stat::Perfects, 1);
                self.push_trick(TrickKind::PerfectCatch);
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
                    self.push_trick(TrickKind::BoulderCrush);
                }
            }
            Event::Fell { .. } => {
                profile.add_stat(Stat::Punts, 1);
                self.push_trick(TrickKind::CliffPunt);
            }
            Event::ReflectedKill { .. } => {
                profile.add_stat(Stat::ReflectedKills, 1);
                self.push_trick(TrickKind::ReflectKill);
            }
            Event::Blast { .. } => {
                if self
                    .last_blast_age
                    .is_some_and(|age| age <= CHAIN_WINDOW_SECS)
                {
                    profile.add_stat(Stat::Chains, 1);
                    self.push_trick(TrickKind::ChainBlast);
                }
                self.last_blast_age = Some(0.0);
            }
            Event::Destroyed { uid, .. } => {
                if self.foes.remove(&uid) {
                    profile.add_stat(Stat::Kills, 1);
                }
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
        profile.add_stat(Stat::Chambers, 1);
        profile.raise_stat(Stat::Reach, u64::from(run.depth) + 1);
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
            self.push_trick(TrickKind::Unscathed);
        }
        let seals = run.rules.seals;
        for seal in sim::modes::ChallengeSeal::ALL {
            if seals.has(seal) {
                profile.add_stat(Stat::SealChambers(seal), 1);
            }
        }
        profile.raise_stat(Stat::SealStack, u64::from(seals.count()));
        if run.rules.is_finale_depth(run.depth) {
            profile.add_stat(Stat::Win(run.rules.mode), 1);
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
    fn save(&mut self, profiles: &ProfileStore) {
        if let Some(id) = self.unsaved.take()
            && let Some(profile) = profiles.profiles.iter().find(|p| p.id == id)
        {
            persistence::save_profile(profile);
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<TrickFeed>()
        .add_systems(Update, track_tricks_and_achievements)
        // After everything that might ask to quit.
        .add_systems(Last, save_on_exit);
}

fn save_on_exit(
    mut exits: MessageReader<AppExit>,
    profiles: Res<ProfileStore>,
    mut feed: ResMut<TrickFeed>,
) {
    if exits.read().count() > 0 {
        feed.save(&profiles);
    }
}

#[allow(clippy::too_many_arguments)]
fn track_tricks_and_achievements(
    time: Res<Time>,
    session: Res<Session>,
    sandbox: Res<Sandbox>,
    demo: Option<Res<Demo>>,
    mut profiles: ResMut<ProfileStore>,
    mut feed: ResMut<TrickFeed>,
    mut events: MessageReader<SimEvent>,
    mut batch: Local<Vec<Event>>,
) {
    let dt = time.delta_secs();
    feed.tick(dt, session.run.phase == RunPhase::Playing);

    batch.clear();
    batch.extend(events.read().map(|e| e.0));

    // Never farm tricks or achievements in the Hub, F1 Sandbox or on the title screen.
    let counting = session.live_run() && !sandbox.active;
    if !counting {
        feed.foes.clear();
        feed.recall_kills = 0;
        feed.save(&profiles);
        return;
    }

    if !batch.is_empty() {
        if demo.is_some() {
            // The scripted player gets its callouts, and nothing is kept.
            let mut scratch = profiles.active().clone();
            feed.observe(&batch, &session, &mut scratch);
        } else {
            if feed
                .unsaved
                .as_ref()
                .is_some_and(|id| *id != profiles.active().id)
            {
                feed.save(&profiles);
            }
            feed.observe(&batch, &session, profiles.active_mut());
            feed.unsaved = Some(profiles.active().id.clone());
            let unlocked = feed.unlock(&mut profiles);
            if unlocked
                || batch
                    .iter()
                    .any(|e| matches!(e, Event::RoomCleared | Event::RunLost))
            {
                feed.save(&profiles);
            }
        }
    }

    // Noted after the events, so that a foe destroyed this frame is still known.
    if feed.foes_layout != session.layout {
        feed.foes_layout = session.layout;
        feed.foes.clear();
    }
    feed.foes
        .extend(session.game.world.bodies().filter(|b| b.foe).map(|b| b.uid));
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
    fn chain_blast_boulder_crush_and_close_call_emit_expected_tricks() {
        let mut feed = TrickFeed::default();
        let mut profile = ProfileData::new("p1", "Tester", 0);
        let s = test_session(0);

        feed.observe(&[Event::NearMiss { pos: Vec2::ZERO }], &s, &mut profile);
        assert_eq!(feed.tricks[0].kind, TrickKind::CloseCall);

        // Two blasts within the chain window emit CHAIN BLAST.
        let blast = |pos| Event::Blast { pos, radius: 3.0 };
        feed.observe(&[blast(Vec2::ZERO)], &s, &mut profile);
        feed.tick(0.25, true);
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
    fn clearing_a_finale_warden_counts_the_win_the_warden_and_the_chamber() {
        let mut feed = TrickFeed::default();
        let mut profiles = ProfileStore::memory();
        let mut s = test_session(5);
        s.run.rules = sim::modes::RunRules::for_mode(
            sim::modes::GameMode::Gauntlet,
            sim::modes::SealSet::NONE,
        );
        s.run.is_warden = true;
        s.run.last_warden = Some("prism_weaver".into());
        // Victory is already up when the events are read.
        s.run.phase = RunPhase::Victory { timer: 0.0 };

        feed.observe(&[Event::RoomCleared], &s, profiles.active_mut());
        let p = profiles.active();
        assert_eq!(p.stat(Stat::Win(sim::modes::GameMode::Gauntlet)), 1);
        assert_eq!(p.stat(Stat::Weaver), 1);
        assert_eq!(p.stat(Stat::Wardens), 1);
        assert_eq!(p.stat(Stat::Reach), 6);

        assert!(feed.unlock(&mut profiles));
        assert!(profiles.active().achievements.contains("win_gauntlet"));
        let cards = feed.unlock_queue.len();
        assert!(!feed.unlock(&mut profiles), "each unlocks once");
        assert_eq!(feed.unlock_queue.len(), cards);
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
