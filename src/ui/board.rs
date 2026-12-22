//! The leaderboard: your best, then the top of the board, one mode at a time.

use std::collections::HashSet;

use bevy::picking::events::PointerClick;
use bevy::prelude::*;
use sim::modes::{GameMode, SealSet};

use super::hub_ui::{close_pressed, panel_frame};
use super::kit::{self, Kit, Slab};
use crate::input::InputDevice;
use crate::online_boards::{BoardFetchStatus, LeaderboardService};
use crate::persistence::LeaderboardEntry;
use crate::profiles::ProfileStore;
use crate::session::{Session, today};
use crate::ui::{
    Panel, TEXT_ACCENT, TEXT_BRASS, TEXT_DARK, TEXT_IVORY, TEXT_MUTED, UiFonts, format_multiplier,
    format_score,
};

/// Rows of the board on screen; your own is added below if it falls further down.
const ROWS: usize = 8;
const RANK_WIDTH: f32 = 52.0;
const SCORE_WIDTH: f32 = 150.0;
const REACHED_WIDTH: f32 = 160.0;

#[derive(Component)]
struct BoardOverlay;

/// What the board on screen was drawn from.
#[derive(Clone, PartialEq)]
struct Drawn {
    mode: usize,
    seed: Option<u64>,
    global: bool,
    status: BoardFetchStatus,
    profile: String,
    revision: u64,
    records: usize,
    waiting: usize,
    device: InputDevice,
}

#[derive(Resource, Default)]
struct BoardState {
    mode: usize,
    global: bool,
    drawn: Option<Drawn>,
    was_open: bool,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<BoardState>()
        .add_systems(Update, (handle_input, sync_overlay).chain());
}

/// The Daily's board is for today alone; every other mode keeps all its runs.
fn only_seed(mode: GameMode) -> Option<u64> {
    (mode == GameMode::Daily).then(today)
}

fn mode_at(index: usize) -> GameMode {
    GameMode::ALL[index % GameMode::ALL.len()]
}

fn fetch(state: &BoardState, online: &mut LeaderboardService) {
    if state.global {
        let mode = mode_at(state.mode);
        online.request_fetch(mode.id(), only_seed(mode));
    }
}

fn handle_input(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    session: Res<Session>,
    mut panel: ResMut<Panel>,
    mut online: ResMut<LeaderboardService>,
    mut state: ResMut<BoardState>,
) {
    if *panel != Panel::Board {
        state.was_open = false;
        return;
    }
    // It opens on the mode last played, and the press that opened it does nothing more.
    if !std::mem::replace(&mut state.was_open, true) {
        state.mode = GameMode::ALL
            .iter()
            .position(|&m| m == session.run.rules.mode)
            .unwrap_or(0);
        state.global = true;
        state.drawn = None;
        online.flush_pending();
        fetch(&state, &mut online);
        return;
    }
    if close_pressed(&keys, &pads) {
        *panel = Panel::None;
        return;
    }
    let pressed = |codes: &[KeyCode], buttons: &[GamepadButton]| {
        codes.iter().any(|&k| keys.just_pressed(k))
            || pads
                .iter()
                .any(|p| buttons.iter().any(|&b| p.just_pressed(b)))
    };
    let count = GameMode::ALL.len();
    let mut changed = false;
    if pressed(
        &[KeyCode::KeyQ, KeyCode::ArrowLeft, KeyCode::KeyA],
        &[GamepadButton::LeftTrigger, GamepadButton::DPadLeft],
    ) {
        state.mode = (state.mode + count - 1) % count;
        changed = true;
    }
    if pressed(
        &[KeyCode::KeyE, KeyCode::ArrowRight, KeyCode::KeyD],
        &[GamepadButton::RightTrigger, GamepadButton::DPadRight],
    ) {
        state.mode = (state.mode + 1) % count;
        changed = true;
    }
    // Which button a pad reports for "X" differs between systems, so either will do.
    if pressed(
        &[KeyCode::Tab],
        &[GamepadButton::West, GamepadButton::North],
    ) {
        state.global = !state.global;
        changed = true;
    }
    if changed {
        fetch(&state, &mut online);
    }
}

/// How far a run got: the chamber it ended in, or its time if it finished the mode.
fn reached(mode: GameMode, entry: &LeaderboardEntry) -> String {
    if mode.max_chambers().is_some_and(|max| entry.depth >= max) {
        format!(
            "Finished · {}:{:02}",
            entry.duration_secs / 60,
            entry.duration_secs % 60
        )
    } else {
        format!("Chamber {}", entry.depth + 1)
    }
}

/// The name column: the player, and what their challenge seals multiplied the score by.
fn player(profiles: &ProfileStore, entry: &LeaderboardEntry) -> String {
    // A player on this device shows the name they have now, not the one they had then.
    let name = profiles
        .name_of(&entry.profile_id)
        .unwrap_or(&entry.nickname);
    let seals = SealSet::from_key(&entry.challenge);
    if seals.is_empty() {
        name.to_owned()
    } else {
        format!(
            "{name} · challenges {}",
            format_multiplier(seals.score_percent())
        )
    }
}

/// A fixed column, or with no width the one that takes the slack.
fn cell(commands: &mut Commands, width: Option<f32>, right: bool, text: Entity) -> Entity {
    let node = Node {
        width: width.map_or(Val::Auto, px),
        flex_grow: if width.is_none() { 1.0 } else { 0.0 },
        flex_shrink: 0.0,
        justify_content: if right {
            JustifyContent::FlexEnd
        } else {
            JustifyContent::FlexStart
        },
        ..default()
    };
    let holder = commands.spawn(node).id();
    commands.entity(holder).add_child(text);
    holder
}

/// One line of the table. Yours is set in sandstone.
fn table_row(
    commands: &mut Commands,
    kit: &Kit,
    fonts: &UiFonts,
    cells: [&str; 4],
    size: f32,
    colors: [Color; 4],
    own: bool,
) -> Entity {
    let row = commands
        .spawn(Node {
            width: percent(100),
            padding: Slab::Lit.pad(12.0, 2.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .id();
    if own {
        commands.entity(row).insert(kit.slab(Slab::Lit));
    }
    let widths = [
        (Some(RANK_WIDTH), false),
        (None, false),
        (Some(SCORE_WIDTH), true),
        (Some(REACHED_WIDTH), true),
    ];
    for ((text, color), (width, right)) in cells.into_iter().zip(colors).zip(widths) {
        let color = if own { TEXT_DARK } else { color };
        let text = kit::text(commands, &fonts.ui, text, size, color);
        let holder = cell(commands, width, right, text);
        commands.entity(row).add_child(holder);
    }
    row
}

fn tab(
    commands: &mut Commands,
    kit: &Kit,
    fonts: &UiFonts,
    text: &str,
    active: bool,
    grow: f32,
) -> Entity {
    let slab = if active { Slab::Lit } else { Slab::Tile };
    let button = commands
        .spawn((
            Node {
                padding: slab.pad(14.0, 5.0),
                flex_grow: grow,
                justify_content: JustifyContent::Center,
                ..default()
            },
            kit.slab(slab),
        ))
        .id();
    let color = if active { TEXT_DARK } else { TEXT_MUTED };
    let text = kit::text(commands, &fonts.display, text, 12.0, color);
    commands.entity(button).add_child(text);
    button
}

#[allow(clippy::too_many_arguments)]
fn sync_overlay(
    mut commands: Commands,
    panel: Res<Panel>,
    profiles: Res<ProfileStore>,
    online: Res<LeaderboardService>,
    device: Res<InputDevice>,
    fonts: Res<UiFonts>,
    kit: Res<Kit>,
    mut state: ResMut<BoardState>,
    existing: Query<Entity, With<BoardOverlay>>,
) {
    if *panel != Panel::Board || !state.was_open {
        for entity in &existing {
            commands.entity(entity).despawn();
        }
        return;
    }
    let mode = mode_at(state.mode);
    let seed = only_seed(mode);
    let status = online.status_for(mode.id());
    let next = Drawn {
        mode: state.mode,
        seed,
        global: state.global,
        status: status.clone(),
        profile: profiles.active().id.clone(),
        revision: profiles.revision,
        records: profiles.boards.entries.len(),
        waiting: online.pending.len(),
        device: *device,
    };
    if !existing.is_empty() && state.drawn.as_ref() == Some(&next) {
        return;
    }
    state.drawn = Some(next);
    for entity in &existing {
        commands.entity(entity).despawn();
    }

    // The global board, or this device's while it cannot be had.
    let active = &profiles.active().uid();
    let local = profiles.boards.top(mode.id(), seed, usize::MAX);
    let shared = online.cached(mode.id(), seed, 50);
    let show_global = state.global && !shared.is_empty();
    let listed: Vec<&LeaderboardEntry> = if show_global {
        shared.iter().collect()
    } else if state.global && matches!(status, BoardFetchStatus::Online(_)) {
        Vec::new()
    } else {
        local.clone()
    };
    // Runs sent before profiles had ids of their own are matched by the run itself.
    let mine: HashSet<(u64, u64)> = local
        .iter()
        .filter(|e| e.profile_id == *active)
        .map(|e| (e.seed, e.score))
        .collect();
    let is_mine = |e: &LeaderboardEntry| {
        e.profile_id == *active || (show_global && mine.contains(&(e.seed, e.score)))
    };
    let my_rank = listed.iter().position(|e| is_mine(e));
    let my_best = local
        .iter()
        .find(|e| e.profile_id == *active)
        .copied()
        .or_else(|| my_rank.map(|i| listed[i]));

    let (root, frame) = panel_frame(&mut commands, &kit, &fonts, 760.0, "LEADERBOARD");
    commands.entity(root).insert(BoardOverlay);

    // Where the records come from.
    let scopes = commands
        .spawn(Node {
            column_gap: px(6),
            align_self: AlignSelf::Center,
            ..default()
        })
        .id();
    for (text, global) in [("GLOBAL", true), ("THIS DEVICE", false)] {
        let button = tab(
            &mut commands,
            &kit,
            &fonts,
            text,
            state.global == global,
            0.0,
        );
        commands.entity(button).observe(
            move |_: On<PointerClick>,
                  mut online: ResMut<LeaderboardService>,
                  mut state: ResMut<BoardState>| {
                state.global = global;
                fetch(&state, &mut online);
            },
        );
        commands.entity(scopes).add_child(button);
    }
    commands.entity(frame).add_child(scopes);

    // Every mode at once, so none has to be hunted for.
    let modes = commands
        .spawn(Node {
            width: percent(100),
            column_gap: px(6),
            ..default()
        })
        .id();
    for (i, m) in GameMode::ALL.into_iter().enumerate() {
        let button = tab(
            &mut commands,
            &kit,
            &fonts,
            m.short_label(),
            i == state.mode,
            1.0,
        );
        commands.entity(button).observe(
            move |_: On<PointerClick>,
                  mut online: ResMut<LeaderboardService>,
                  mut state: ResMut<BoardState>| {
                state.mode = i;
                fetch(&state, &mut online);
            },
        );
        commands.entity(modes).add_child(button);
    }
    commands.entity(frame).add_child(modes);
    // Your best.
    let card = commands
        .spawn((
            Node {
                width: percent(100),
                padding: Slab::Well.pad(18.0, 8.0),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            },
            kit.slab(Slab::Well),
        ))
        .id();
    let left = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            ..default()
        })
        .id();
    let heading = if seed.is_some() {
        "YOUR BEST TODAY"
    } else {
        "YOUR BEST"
    };
    let heading = kit::text(&mut commands, &fonts.display, heading, 12.0, TEXT_BRASS);
    let score = my_best.map_or_else(|| "—".to_owned(), |e| format_score(e.score));
    let score = kit::text(&mut commands, &fonts.display, &score, 28.0, TEXT_IVORY);
    commands.entity(left).add_children(&[heading, score]);
    let right = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            row_gap: px(2),
            ..default()
        })
        .id();
    let (standing, detail) = match my_best {
        None => ("You have no runs here yet".to_owned(), String::new()),
        Some(e) => (
            my_rank.map_or_else(
                || "Not on this board".to_owned(),
                |i| format!("Rank {} of {}", i + 1, listed.len()),
            ),
            format!("{} · best combo ×{}", reached(mode, e), e.best_combo.max(1)),
        ),
    };
    let standing = kit::text(&mut commands, &fonts.ui, &standing, 17.0, TEXT_ACCENT);
    let detail = kit::text(&mut commands, &fonts.ui, &detail, 12.5, TEXT_MUTED);
    commands.entity(right).add_children(&[standing, detail]);
    commands.entity(card).add_children(&[left, right]);
    commands.entity(frame).add_child(card);

    if listed.is_empty() {
        let message = if state.global && matches!(status, BoardFetchStatus::Online(_)) {
            "Nobody is on the global board for this yet."
        } else {
            "No runs recorded here yet."
        };
        let empty = kit::text(&mut commands, &fonts.ui, message, 15.0, TEXT_MUTED);
        commands.entity(empty).insert(Node {
            align_self: AlignSelf::Center,
            margin: UiRect::vertical(px(22)),
            ..default()
        });
        commands.entity(frame).add_child(empty);
    } else {
        let head = table_row(
            &mut commands,
            &kit,
            &fonts,
            ["#", "PLAYER", "SCORE", "REACHED"],
            11.0,
            [TEXT_BRASS; 4],
            false,
        );
        commands.entity(frame).add_child(head);
        let mut shown: Vec<usize> = (0..listed.len().min(ROWS)).collect();
        shown.extend(my_rank.filter(|&i| i >= ROWS));
        for i in shown {
            let entry = listed[i];
            if i >= ROWS {
                let gap = kit::text(&mut commands, &fonts.ui, "· · ·", 12.0, TEXT_MUTED);
                commands.entity(gap).insert(Node {
                    align_self: AlignSelf::Center,
                    ..default()
                });
                commands.entity(frame).add_child(gap);
            }
            let lead = if i == 0 { TEXT_BRASS } else { TEXT_IVORY };
            let row = table_row(
                &mut commands,
                &kit,
                &fonts,
                [
                    &(i + 1).to_string(),
                    &player(&profiles, entry),
                    &format_score(entry.score),
                    &reached(mode, entry),
                ],
                15.5,
                [TEXT_MUTED, lead, TEXT_IVORY, TEXT_MUTED],
                is_mine(entry),
            );
            commands.entity(frame).add_child(row);
        }
    }

    let note = match (state.global, &status) {
        (true, BoardFetchStatus::Loading) => Some("Fetching the global board…".to_owned()),
        (true, BoardFetchStatus::Offline(_)) => {
            Some("Can't reach the online board · showing this device".to_owned())
        }
        _ if !online.pending.is_empty() => Some(match online.pending.len() {
            1 => "1 run waiting to upload".to_owned(),
            n => format!("{n} runs waiting to upload"),
        }),
        _ => None,
    };
    if let Some(note) = note {
        let note = kit::text(&mut commands, &fonts.ui, &note, 12.0, TEXT_BRASS);
        commands.entity(frame).add_child(note);
    }
    let hint = match *device {
        InputDevice::Gamepad => "LB / RB  Mode · X  Global / This device · B  Close",
        InputDevice::Kbm => "Q / E  Mode · TAB  Global / This device · ESC  Close",
    };
    let hint = kit::legend(&mut commands, &kit, &fonts, hint);
    commands.entity(frame).add_child(hint);
}
