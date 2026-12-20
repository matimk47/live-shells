//! The achievements panel: one tab per kind, each card with what to do, how far along it is and
//! what it unseals.

use bevy::picking::events::PointerClick;
use bevy::prelude::*;

use super::hub_ui::{close_pressed, panel_frame};
use super::kit::{self, Art, GEM_GOLD, Kit, Slab};
use crate::achievements::{ACHIEVEMENTS, Achievement, Category, Reward};
use crate::input::InputDevice;
use crate::persistence::ProfileData;
use crate::profiles::ProfileStore;
use crate::ui::{Panel, TEXT_ACCENT, TEXT_BRASS, TEXT_DARK, TEXT_IVORY, TEXT_MUTED, UiFonts};

const WIDTH: f32 = 920.0;
/// Two cards to a row, inside the panel's padding and with a gap between.
const CARD_WIDTH: f32 = 426.0;
const CARD_HEIGHT: f32 = 60.0;

#[derive(Component)]
struct GalleryOverlay;

/// What the panel on screen was drawn from.
#[derive(Clone, PartialEq)]
struct Drawn {
    tab: usize,
    profile: String,
    revision: u64,
    device: InputDevice,
}

#[derive(Resource, Default)]
struct GalleryState {
    tab: usize,
    drawn: Option<Drawn>,
    was_open: bool,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<GalleryState>()
        .add_systems(Update, (handle_input, sync_overlay).chain());
}

fn handle_input(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut panel: ResMut<Panel>,
    mut state: ResMut<GalleryState>,
) {
    if *panel != Panel::Achievements {
        state.was_open = false;
        return;
    }
    // The press that opened the panel does nothing more.
    if !std::mem::replace(&mut state.was_open, true) {
        state.drawn = None;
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
    let count = Category::ALL.len();
    if pressed(
        &[KeyCode::KeyQ, KeyCode::ArrowLeft, KeyCode::KeyA],
        &[GamepadButton::LeftTrigger, GamepadButton::DPadLeft],
    ) {
        state.tab = (state.tab + count - 1) % count;
    }
    if pressed(
        &[KeyCode::KeyE, KeyCode::ArrowRight, KeyCode::KeyD],
        &[GamepadButton::RightTrigger, GamepadButton::DPadRight],
    ) {
        state.tab = (state.tab + 1) % count;
    }
}

fn earned<'a>(profile: &ProfileData, of: impl Iterator<Item = &'a Achievement>) -> (usize, usize) {
    of.fold((0, 0), |(done, all), a| {
        (
            done + usize::from(profile.achievements.contains(a.id)),
            all + 1,
        )
    })
}

/// A channel cut in the stone, filled as far as `share`.
fn bar(commands: &mut Commands, kit: &Kit, share: f32, height: f32, color: Color) -> Entity {
    let channel = commands
        .spawn((
            Node {
                width: percent(100),
                height: px(height),
                padding: UiRect::all(px(2)),
                flex_shrink: 1.0,
                ..default()
            },
            kit.slab(Slab::Well),
        ))
        .id();
    commands.entity(channel).with_child((
        Node {
            width: percent(share.clamp(0.0, 1.0) * 100.0),
            height: percent(100),
            ..default()
        },
        BackgroundColor(color),
    ));
    channel
}

fn unlocks(reward: Reward) -> String {
    match reward {
        Reward::Apparel(piece) => format!("Unlocks {}", piece.name()),
        Reward::PracticeHall => "Opens the Practice Hall".into(),
        Reward::Gate(mode) => format!("Opens the {} door", mode.short_label()),
        Reward::Seal(seal) => format!("Unlocks the {} challenge", seal.label()),
    }
}

fn card(
    commands: &mut Commands,
    art: &mut Art,
    fonts: &UiFonts,
    def: &Achievement,
    profile: &ProfileData,
) -> Entity {
    let done = profile.achievements.contains(def.id);
    let have = def.progress(profile);
    let slab = if done { Slab::Earned } else { Slab::Tile };
    let card = commands
        .spawn((
            Node {
                width: px(CARD_WIDTH),
                min_height: px(CARD_HEIGHT),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                padding: slab.pad(16.0, 3.0),
                row_gap: px(1),
                ..default()
            },
            art.slab(slab),
        ))
        .id();
    let top = commands
        .spawn(Node {
            width: percent(100),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .id();
    let name = commands
        .spawn(Node {
            column_gap: px(7),
            align_items: AlignItems::Center,
            ..default()
        })
        .id();
    // What has been earned is marked with a gem.
    if done {
        let gem = art.gem(commands, GEM_GOLD, 11.0);
        commands.entity(name).add_child(gem);
    }
    let title = kit::text(
        commands,
        &fonts.display,
        def.title,
        13.5,
        if done { TEXT_IVORY } else { TEXT_MUTED },
    );
    commands.entity(name).add_child(title);
    let status = if done {
        "DONE".to_owned()
    } else {
        format!("{have} / {}", def.goal)
    };
    let status = kit::text(
        commands,
        &fonts.ui,
        &status,
        11.5,
        if done { TEXT_ACCENT } else { TEXT_MUTED },
    );
    commands.entity(top).add_children(&[name, status]);
    let how = kit::text(
        commands,
        &fonts.ui,
        def.how,
        12.0,
        TEXT_IVORY.with_alpha(if done { 0.8 } else { 0.66 }),
    );
    commands.entity(card).add_children(&[top, how]);
    if let Some(reward) = def.reward {
        let reward = kit::text(commands, &fonts.ui, &unlocks(reward), 11.5, TEXT_BRASS);
        commands.entity(card).add_child(reward);
    }
    if !done && def.goal > 1 {
        let share = have as f32 / def.goal as f32;
        let progress = bar(commands, &art.kit, share, 7.0, TEXT_ACCENT);
        commands.entity(card).add_child(progress);
    }
    card
}

#[allow(clippy::too_many_arguments)]
fn sync_overlay(
    mut commands: Commands,
    panel: Res<Panel>,
    profiles: Res<ProfileStore>,
    device: Res<InputDevice>,
    fonts: Res<UiFonts>,
    mut art: Art,
    mut state: ResMut<GalleryState>,
    existing: Query<Entity, With<GalleryOverlay>>,
) {
    if *panel != Panel::Achievements || !state.was_open {
        for entity in &existing {
            commands.entity(entity).despawn();
        }
        return;
    }
    let profile = profiles.active();
    let next = Drawn {
        tab: state.tab,
        profile: profile.id.clone(),
        revision: profiles.revision,
        device: *device,
    };
    if !existing.is_empty() && state.drawn.as_ref() == Some(&next) {
        return;
    }
    state.drawn = Some(next);
    for entity in &existing {
        commands.entity(entity).despawn();
    }

    let (root, frame) = panel_frame(&mut commands, &art.kit, &fonts, WIDTH, "ACHIEVEMENTS");
    commands.entity(root).insert(GalleryOverlay);

    let total = commands
        .spawn(Node {
            width: percent(100),
            column_gap: px(14),
            align_items: AlignItems::Center,
            ..default()
        })
        .id();
    let (done, all) = earned(profile, ACHIEVEMENTS.iter());
    let filled = bar(
        &mut commands,
        &art.kit,
        done as f32 / all as f32,
        10.0,
        TEXT_BRASS,
    );
    let count = kit::text(
        &mut commands,
        &fonts.display,
        &format!("{done} of {all}"),
        15.0,
        TEXT_BRASS,
    );
    commands.entity(count).insert((
        TextLayout::no_wrap(),
        Node {
            flex_shrink: 0.0,
            ..default()
        },
    ));
    commands.entity(total).add_children(&[filled, count]);
    commands.entity(frame).add_child(total);

    let tabs = commands
        .spawn(Node {
            width: percent(100),
            column_gap: px(6),
            ..default()
        })
        .id();
    for (i, category) in Category::ALL.into_iter().enumerate() {
        let active = i == state.tab;
        let (done, all) = earned(
            profile,
            ACHIEVEMENTS.iter().filter(|a| a.category == category),
        );
        let slab = if active { Slab::Lit } else { Slab::Tile };
        let button = commands
            .spawn((
                Node {
                    flex_grow: 1.0,
                    justify_content: JustifyContent::Center,
                    padding: slab.pad(8.0, 5.0),
                    ..default()
                },
                art.slab(slab),
            ))
            .observe(
                move |_: On<PointerClick>, mut state: ResMut<GalleryState>| {
                    state.tab = i;
                },
            )
            .id();
        let text = kit::text(
            &mut commands,
            &fonts.display,
            &format!("{}  {done}/{all}", category.label()),
            12.0,
            if active { TEXT_DARK } else { TEXT_MUTED },
        );
        commands.entity(button).add_child(text);
        commands.entity(tabs).add_child(button);
    }
    commands.entity(frame).add_child(tabs);

    // Tall enough for the fullest tab, so the panel does not jump between them.
    let grid = commands
        .spawn(Node {
            width: percent(100),
            min_height: px(CARD_HEIGHT * 7.0 + 5.0 * 6.0),
            flex_wrap: FlexWrap::Wrap,
            align_content: AlignContent::FlexStart,
            column_gap: px(10),
            row_gap: px(5),
            ..default()
        })
        .id();
    let category = Category::ALL[state.tab % Category::ALL.len()];
    for def in ACHIEVEMENTS.iter().filter(|a| a.category == category) {
        let entry = card(&mut commands, &mut art, &fonts, def, profile);
        commands.entity(grid).add_child(entry);
    }
    commands.entity(frame).add_child(grid);

    let hint = match *device {
        InputDevice::Gamepad => "LB / RB  Tab · B  Close",
        InputDevice::Kbm => "Q / E  Tab · ESC  Close",
    };
    let hint = kit::legend(&mut commands, &art.kit, &fonts, hint);
    commands.entity(frame).add_child(hint);
}
