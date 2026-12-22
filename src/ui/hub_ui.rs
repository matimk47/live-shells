//! Courtyard station prompt, active Challenge Seals badge, the Challenge Seals selector, and
//! what every full-screen panel shares.

use bevy::picking::events::{PointerClick, PointerOver};
use bevy::prelude::*;
use bevy::text::LetterSpacing;
use sim::modes::{BURDEN_LABEL, ChallengeSeal, SealSet};

use super::kit::{self, Art, GEM_SOCKET, GEM_TEAL, Kit, Legend, Slab, SlabMaterial};
use crate::achievements::{self, Reward};
use crate::hub::HubFocus;
use crate::input::InputDevice;
use crate::profiles::ProfileStore;
use crate::session::{RunPhase, Session, TransitionPhase};
use crate::ui::{
    LoadoutOpen, Panel, Paused, SCRIM_BG, TEXT_ACCENT, TEXT_BRASS, TEXT_DARK, TEXT_IVORY,
    TEXT_MUTED, UiFonts, format_multiplier,
};

/// A seal's requirement on the sandstone of the row in hand.
const BRASS_ON_STONE: Color = Color::srgb_u8(0x7A, 0x3A, 0x1C);
const SEAL_GEM: f32 = 14.0;

#[derive(Component)]
struct HubPromptRoot;

#[derive(Component)]
struct HubPromptText;

#[derive(Component)]
struct HubPromptKey;

#[derive(Component)]
struct ActiveSealsRoot;

#[derive(Component)]
struct ActiveSealsText;

#[derive(Component)]
struct SealsOverlay;

/// What the narrator thinks of the challenge under the focus.
#[derive(Component)]
struct SealQuip;

#[derive(Component)]
struct SealSummary;

const SEALS_PER_PAGE: usize = 5;

#[derive(Component)]
struct SealRow(usize);

#[derive(Component)]
struct SealRowCheck(usize);

#[derive(Component)]
struct SealRowGem(usize);

/// A line of a seal's row, recoloured when the row is in hand.
#[derive(Component, Clone, Copy)]
struct SealLine {
    row: usize,
    kind: SealText,
    open: bool,
}

#[derive(Clone, Copy)]
enum SealText {
    Name,
    Desc,
    Needed,
}

impl SealLine {
    fn color(self, focused: bool) -> Color {
        match (self.kind, focused) {
            (SealText::Name, true) => TEXT_DARK,
            (SealText::Name, false) if self.open => TEXT_IVORY,
            (SealText::Name, false) => TEXT_MUTED,
            (SealText::Desc, true) => TEXT_DARK.with_alpha(0.82),
            (SealText::Desc, false) => TEXT_MUTED,
            (SealText::Needed, true) => BRASS_ON_STONE,
            (SealText::Needed, false) => TEXT_BRASS,
        }
    }
}

#[derive(Component)]
struct SealsHint;

#[derive(Resource, Default)]
struct SealsUiState {
    focus: usize,
    stick_y_held: i8,
    stick_timer: f32,
    was_open: bool,
}

pub(crate) const SEALS_PAGES: usize = ChallengeSeal::ALL.len().div_ceil(SEALS_PER_PAGE);

pub(crate) fn stage_seals_page(app: &mut App, page: usize) {
    app.insert_resource(SealsUiState {
        focus: (page - 1) * SEALS_PER_PAGE,
        ..default()
    });
}

pub fn plugin(app: &mut App) {
    app.init_resource::<SealsUiState>()
        .add_systems(Startup, (spawn_prompt, spawn_active_seals_badge))
        .add_systems(
            Update,
            (
                pause_behind_panel,
                update_prompt,
                update_active_seals_badge,
                handle_seals_input,
                sync_seals_overlay,
            )
                .chain(),
        );
}

/// Whether this frame's presses ask the panel on screen to close.
pub(super) fn close_pressed(keys: &ButtonInput<KeyCode>, pads: &Query<&Gamepad>) -> bool {
    keys.just_pressed(KeyCode::Escape) || pads.iter().any(|p| p.just_pressed(GamepadButton::East))
}

/// The dimmed screen and the carved slab a panel sits on, its name on a plaque over the top
/// edge; returns the screen and the slab.
pub(super) fn panel_frame(
    commands: &mut Commands,
    kit: &Kit,
    fonts: &UiFonts,
    width: f32,
    title: &str,
) -> (Entity, Entity) {
    let root = commands
        .spawn((
            GlobalZIndex(22),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(SCRIM_BG),
        ))
        .id();
    let panel = commands
        .spawn((
            Node {
                width: px(width),
                flex_direction: FlexDirection::Column,
                padding: Slab::Panel.pad(26.0, 16.0).with_top(px(32)),
                row_gap: px(7),
                ..default()
            },
            kit.slab(Slab::Panel),
        ))
        .id();
    commands.entity(root).add_child(panel);
    kit::heading(commands, kit, fonts, panel, title, 26.0);
    (root, panel)
}

/// A panel opened from the courtyard stops the world behind it. One opened from the pause menu
/// leaves the pause in charge.
fn pause_behind_panel(
    panel: Res<Panel>,
    paused: Res<Paused>,
    mut time: ResMut<Time<Virtual>>,
    mut was_open: Local<bool>,
) {
    let open = *panel != Panel::None;
    if open && !*was_open {
        time.pause();
    } else if !open && *was_open && !paused.0 {
        time.unpause();
    }
    *was_open = open;
}

fn spawn_prompt(mut commands: Commands, fonts: Res<UiFonts>, kit: Res<Kit>) {
    let root = commands
        .spawn((
            HubPromptRoot,
            GlobalZIndex(4),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(106),
                left: percent(0),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Visibility::Hidden,
        ))
        .id();
    // A sandstone sign with the key to press set into it.
    let sign = commands
        .spawn((
            Node {
                padding: Slab::Plaque.pad(12.0, 5.0),
                column_gap: px(10),
                align_items: AlignItems::Center,
                ..default()
            },
            kit.slab(Slab::Plaque),
        ))
        .id();
    let (cap, key) = kit::keycap(&mut commands, &kit, &fonts, "E", 13.0);
    commands.entity(key).insert(HubPromptKey);
    let name = kit::text(&mut commands, &fonts.display, "", 15.0, TEXT_DARK);
    commands
        .entity(name)
        .insert((HubPromptText, LetterSpacing::Px(1.5)));
    commands.entity(sign).add_children(&[cap, name]);
    commands.entity(root).add_child(sign);
}

fn spawn_active_seals_badge(mut commands: Commands, fonts: Res<UiFonts>, mut art: Art) {
    let root = commands
        .spawn((
            ActiveSealsRoot,
            GlobalZIndex(3),
            Node {
                position_type: PositionType::Absolute,
                top: px(20),
                left: percent(0),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Visibility::Hidden,
        ))
        .id();
    let chip = commands
        .spawn((
            Node {
                padding: Slab::Chip.pad(14.0, 5.0),
                column_gap: px(8),
                align_items: AlignItems::Center,
                ..default()
            },
            art.slab(Slab::Chip),
        ))
        .id();
    let gem = art.gem(&mut commands, GEM_TEAL, 11.0);
    let name = kit::text(&mut commands, &fonts.display, "", 12.0, TEXT_ACCENT);
    commands
        .entity(name)
        .insert((ActiveSealsText, LetterSpacing::Px(1.0)));
    commands.entity(chip).add_children(&[gem, name]);
    commands.entity(root).add_child(chip);
}

fn in_courtyard(session: &Session, paused: &Paused, loadout: &LoadoutOpen, panel: Panel) -> bool {
    session.in_hub()
        && session.run.phase == RunPhase::Playing
        && !matches!(session.run.transition, TransitionPhase::GateIn { .. })
        && !paused.0
        && !loadout.0
        && panel == Panel::None
}

fn update_active_seals_badge(
    session: Res<Session>,
    paused: Res<Paused>,
    loadout: Res<LoadoutOpen>,
    panel: Res<Panel>,
    mut root_vis: Single<&mut Visibility, With<ActiveSealsRoot>>,
    mut text: Single<&mut Text, With<ActiveSealsText>>,
) {
    let show =
        in_courtyard(&session, &paused, &loadout, *panel) && !session.run.selected_seals.is_empty();
    if !show {
        **root_vis = Visibility::Hidden;
        return;
    }
    let seals = session.run.selected_seals;
    let next = format!(
        "{} · {BURDEN_LABEL} {} · SCORE {}",
        seals.label(),
        seals.burden(),
        format_multiplier(seals.score_percent())
    );
    if text.0 != next {
        text.0 = next;
    }
    **root_vis = Visibility::Visible;
}

#[allow(clippy::too_many_arguments)]
fn update_prompt(
    session: Res<Session>,
    paused: Res<Paused>,
    loadout: Res<LoadoutOpen>,
    panel: Res<Panel>,
    focus: Res<HubFocus>,
    device: Res<InputDevice>,
    mut root_vis: Single<&mut Visibility, With<HubPromptRoot>>,
    mut text: Single<&mut Text, With<HubPromptText>>,
    mut key: Single<&mut Text, (With<HubPromptKey>, Without<HubPromptText>)>,
) {
    let station = match *focus {
        HubFocus::None => None,
        HubFocus::ProfileMirror => Some("PROFILE MIRROR"),
        HubFocus::Leaderboard => Some("LEADERBOARD"),
        HubFocus::SealsAltar => Some("CHALLENGES"),
        HubFocus::Gallery => Some("ACHIEVEMENTS"),
    };
    let Some(station) = station.filter(|_| in_courtyard(&session, &paused, &loadout, *panel))
    else {
        **root_vis = Visibility::Hidden;
        return;
    };
    let button = match *device {
        InputDevice::Gamepad => "A",
        InputDevice::Kbm => "E",
    };
    if key.0 != button {
        key.0 = button.into();
    }
    if text.0 != station {
        text.0 = station.into();
    }
    **root_vis = Visibility::Visible;
}

fn seals_hint_text(device: InputDevice) -> &'static str {
    match device {
        InputDevice::Gamepad => "A  Cycle tier · X  All off · B  Close",
        InputDevice::Kbm => "ENTER  Cycle tier · C  All off · ESC  Close",
    }
}

fn seal_open(session: &Session, profiles: &ProfileStore, seal: ChallengeSeal) -> bool {
    session.staged_seals || achievements::seal_open(profiles.active(), seal)
}

/// Cycles a seal through its tiers and off, if the profile has unsealed it.
fn toggle_seal(session: &mut Session, profiles: &ProfileStore, seal: ChallengeSeal) {
    if seal_open(session, profiles, seal) {
        session.run.selected_seals.cycle(seal);
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_seals_input(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    profiles: Res<ProfileStore>,
    mut panel: ResMut<Panel>,
    mut ui: ResMut<SealsUiState>,
    mut session: ResMut<Session>,
) {
    let open = *panel == Panel::Seals;
    let was_open = std::mem::replace(&mut ui.was_open, open);
    // The press that opened the panel is not also a choice inside it.
    if !open || !was_open {
        ui.stick_y_held = 0;
        ui.stick_timer = 0.0;
        return;
    }
    let count = ChallengeSeal::ALL.len();
    if close_pressed(&keys, &pads) {
        *panel = Panel::None;
        return;
    }
    // Which button a pad reports for "X" differs between systems, so either will do.
    let clear = keys.just_pressed(KeyCode::KeyC)
        || pads
            .iter()
            .any(|p| p.just_pressed(GamepadButton::West) || p.just_pressed(GamepadButton::North));
    if clear {
        session.run.selected_seals = SealSet::NONE;
        return;
    }

    let mut dy = 0i8;
    if keys.just_pressed(KeyCode::ArrowUp)
        || keys.just_pressed(KeyCode::KeyW)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::DPadUp))
    {
        dy = -1;
    } else if keys.just_pressed(KeyCode::ArrowDown)
        || keys.just_pressed(KeyCode::KeyS)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::DPadDown))
    {
        dy = 1;
    } else {
        let axis_y = pads
            .iter()
            .map(|p| p.get(GamepadAxis::LeftStickY).unwrap_or(0.0))
            .fold(0.0_f32, |a, b| if b.abs() > a.abs() { b } else { a });
        let dir = if axis_y > 0.55 {
            -1
        } else if axis_y < -0.55 {
            1
        } else {
            0
        };
        if dir != ui.stick_y_held {
            ui.stick_y_held = dir;
            ui.stick_timer = 0.30;
            dy = dir;
        } else if dir != 0 {
            ui.stick_timer -= time.delta_secs();
            if ui.stick_timer <= 0.0 {
                ui.stick_timer = 0.14;
                dy = dir;
            }
        }
    }
    if dy != 0 {
        ui.focus = (ui.focus as isize + dy as isize).rem_euclid(count as isize) as usize;
    }

    let toggle = keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::KeyE)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::South));
    if toggle {
        toggle_seal(&mut session, &profiles, ChallengeSeal::ALL[ui.focus]);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_seals_overlay(
    mut commands: Commands,
    panel: Res<Panel>,
    ui: Res<SealsUiState>,
    device: Res<InputDevice>,
    session: Res<Session>,
    profiles: Res<ProfileStore>,
    fonts: Res<UiFonts>,
    mut art: Art,
    existing: Query<Entity, With<SealsOverlay>>,
    mut rows: Query<(&SealRow, &mut Node, &mut MaterialNode<SlabMaterial>), Without<SealRowGem>>,
    mut gems: Query<(&SealRowGem, &mut MaterialNode<SlabMaterial>), Without<SealRow>>,
    mut lines: Query<(&SealLine, &mut Text, &mut TextColor), Without<SealRowCheck>>,
    mut checks: Query<(&SealRowCheck, &mut Text, &mut TextColor)>,
    mut hints: Query<(Entity, &mut Legend), With<SealsHint>>,
    mut summary: Query<&mut Text, (With<SealSummary>, Without<SealLine>, Without<SealRowCheck>)>,
    mut quip: Query<
        &mut Text,
        (
            With<SealQuip>,
            Without<SealSummary>,
            Without<SealLine>,
            Without<SealRowCheck>,
        ),
    >,
) {
    if *panel != Panel::Seals {
        for entity in &existing {
            commands.entity(entity).despawn();
        }
        return;
    }

    if existing.is_empty() {
        let (root, frame) = panel_frame(&mut commands, &art.kit, &fonts, 560.0, "CHALLENGES");
        commands.entity(root).insert(SealsOverlay);
        for (i, seal) in ChallengeSeal::ALL.into_iter().enumerate() {
            let open = seal_open(&session, &profiles, seal);
            let row = commands
                .spawn((
                    SealRow(i),
                    Node {
                        display: if i / SEALS_PER_PAGE == ui.focus / SEALS_PER_PAGE {
                            Display::Flex
                        } else {
                            Display::None
                        },
                        width: percent(100),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        padding: Slab::Tile.pad(16.0, 5.0),
                        column_gap: px(12),
                        ..default()
                    },
                    art.slab(Slab::Tile),
                ))
                .observe(
                    move |_: On<PointerOver>,
                          device: Res<InputDevice>,
                          mut ui: ResMut<SealsUiState>| {
                        if *device == InputDevice::Kbm {
                            ui.focus = i;
                        }
                    },
                )
                .observe(
                    move |_: On<PointerClick>,
                          mut session: ResMut<Session>,
                          profiles: Res<ProfileStore>| {
                        toggle_seal(&mut session, &profiles, seal);
                    },
                )
                .id();
            let left = commands
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    flex_shrink: 1.0,
                    row_gap: px(1),
                    ..default()
                })
                .id();
            let line = |commands: &mut Commands, kind, text: &str, font: &Handle<Font>, size| {
                let line = SealLine { row: i, kind, open };
                let id = kit::text(commands, font, text, size, line.color(false));
                commands.entity(id).insert(line);
                commands.entity(left).add_child(id);
            };
            line(
                &mut commands,
                SealText::Name,
                seal.label(),
                &fonts.display,
                15.0,
            );
            line(&mut commands, SealText::Desc, seal.desc(), &fonts.ui, 12.0);
            if !open {
                let needed = achievements::requirement(Reward::Seal(seal));
                line(
                    &mut commands,
                    SealText::Needed,
                    &format!("To unlock: {}", needed.hint(profiles.active())),
                    &fonts.ui,
                    12.0,
                );
            }

            let state = commands
                .spawn(Node {
                    column_gap: px(8),
                    align_items: AlignItems::Center,
                    flex_shrink: 0.0,
                    ..default()
                })
                .id();
            let check = kit::text(&mut commands, &fonts.display, "", 12.0, TEXT_MUTED);
            commands.entity(check).insert(SealRowCheck(i));
            let gem = art.gem(&mut commands, GEM_SOCKET, SEAL_GEM);
            commands.entity(gem).insert(SealRowGem(i));
            commands.entity(state).add_children(&[check, gem]);
            commands.entity(row).add_children(&[left, state]);
            commands.entity(frame).add_child(row);
        }

        let quip = kit::text(&mut commands, &fonts.ui, "", 13.0, TEXT_MUTED);
        commands.entity(quip).insert((
            SealQuip,
            Node {
                align_self: AlignSelf::Center,
                ..default()
            },
        ));
        commands.entity(frame).add_child(quip);

        let pager = commands
            .spawn(Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                ..default()
            })
            .id();
        let summary = kit::text(&mut commands, &fonts.ui, "", 13.0, TEXT_BRASS);
        commands.entity(summary).insert(SealSummary);
        for (direction, label) in [(-1, "‹ Previous"), (1, "Next ›")] {
            let button = commands
                .spawn((
                    Node {
                        padding: Slab::Tile.pad(9.0, 3.0),
                        ..default()
                    },
                    art.slab(Slab::Tile),
                ))
                .observe(move |_: On<PointerClick>, mut ui: ResMut<SealsUiState>| {
                    let pages = SEALS_PAGES;
                    let page = ui.focus / SEALS_PER_PAGE;
                    ui.focus = (page as isize + direction).rem_euclid(pages as isize) as usize
                        * SEALS_PER_PAGE;
                })
                .id();
            let text = kit::text(&mut commands, &fonts.ui, label, 13.0, TEXT_IVORY);
            commands.entity(button).add_child(text);
            commands.entity(pager).add_child(button);
            if direction < 0 {
                commands.entity(pager).add_child(summary);
            }
        }
        commands.entity(frame).add_child(pager);

        let hint = kit::legend(&mut commands, &art.kit, &fonts, seals_hint_text(*device));
        commands.entity(hint).insert((
            SealsHint,
            Node {
                margin: UiRect::top(px(6)),
                justify_content: JustifyContent::Center,
                column_gap: px(16),
                align_items: AlignItems::Center,
                ..default()
            },
        ));
        commands.entity(frame).add_child(hint);
    }

    let selected = session.run.selected_seals;
    let page = ui.focus / SEALS_PER_PAGE;
    let pages = SEALS_PAGES;
    if let Ok(mut summary) = summary.single_mut() {
        let wanted = format!(
            "{}/{} · {} · {BURDEN_LABEL} {} · {}",
            page + 1,
            pages,
            selected.label(),
            selected.burden(),
            format_multiplier(selected.score_percent()),
        );
        if summary.0 != wanted {
            summary.0 = wanted;
        }
    }
    if let Ok(mut quip) = quip.single_mut() {
        let wanted = crate::quips::seal(ChallengeSeal::ALL[ui.focus]);
        if quip.0 != wanted {
            quip.0 = wanted.into();
        }
    }
    for (row, mut node, mut slab) in &mut rows {
        let display = if row.0 / SEALS_PER_PAGE == page {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let wanted = art.slab(if row.0 == ui.focus {
            Slab::Lit
        } else {
            Slab::Tile
        });
        if slab.0 != wanted.0 {
            *slab = wanted;
        }
    }
    for (line, mut text, mut color) in &mut lines {
        if matches!(line.kind, SealText::Desc) {
            let seal = ChallengeSeal::ALL[line.row];
            let bonus = selected.bonus_percent(seal);
            let burden = selected.burden_of(seal);
            let unit = BURDEN_LABEL.to_lowercase();
            let wanted = if bonus == 0 {
                format!("{} · +0 {unit} · +0% with Basic Shells", seal.desc())
            } else {
                format!(
                    "{} · +{burden} {unit} · +{bonus}% score",
                    selected.description(seal)
                )
            };
            if text.0 != wanted {
                text.0 = wanted;
            }
        }
        color.0 = line.color(line.row == ui.focus);
    }
    for (check, mut text, mut color) in &mut checks {
        let seal = ChallengeSeal::ALL[check.0];
        let active = session.run.selected_seals.has(seal);
        let wanted = if !seal_open(&session, &profiles, seal) {
            "LOCKED"
        } else if seal.max_tier() > 1 {
            ["0 / 3", "1 / 3", "2 / 3", "3 / 3"][usize::from(selected.tier(seal))]
        } else if active {
            "ON"
        } else {
            "OFF"
        };
        if text.0 != wanted {
            text.0 = wanted.into();
        }
        color.0 = match (check.0 == ui.focus, active) {
            (true, _) => TEXT_DARK,
            (false, true) => TEXT_ACCENT,
            (false, false) => TEXT_MUTED,
        };
    }
    for (gem, mut material) in &mut gems {
        let active = session.run.selected_seals.has(ChallengeSeal::ALL[gem.0]);
        let color = if active { GEM_TEAL } else { GEM_SOCKET };
        let wanted = art.gem_material(color, SEAL_GEM);
        if material.0 != wanted.0 {
            *material = wanted;
        }
    }
    if let Ok((row, mut legend)) = hints.single_mut() {
        kit::set_legend(
            &mut commands,
            &art.kit,
            &fonts,
            row,
            &mut legend,
            seals_hint_text(*device),
        );
    }
}
