//! Clip / Loadout overlay toggled with `Y` (gamepad North) or `Tab`.
//! Supports mouse drag-and-drop, click-to-swap, right-click opener selection,
//! and full gamepad/keyboard reordering.

use bevy::picking::events::{
    PointerClick, PointerDragDrop, PointerDragEnd, PointerDragLeave, PointerDragOver,
    PointerDragStart, PointerOver,
};
use bevy::prelude::*;
use bevy::text::LetterSpacing;
use sim::shell::ShellState;

use super::kit::{self, Art, GEM_GOLD, Kit, Legend, Seal, Slab, SlabMaterial};
use sim::content::Tag;

use crate::GameContent;
use crate::input::InputDevice;
use crate::sandbox::Sandbox;
use crate::session::{Intent, RunPhase, Session};
use crate::ui::{
    Panel, Paused, SCRIM_BG, TEXT_ACCENT, TEXT_BRASS, TEXT_DARK, TEXT_IVORY, TEXT_MUTED, UiFonts,
};

/// Lettering on the sandstone of the card in hand.
const BRASS_ON_STONE: Color = Color::srgb_u8(0x7A, 0x3A, 0x1C);
/// The seal on each card.
const ICON_SIZE: f32 = 54.0;
const TEAL_ON_STONE: Color = Color::srgb_u8(0x0B, 0x55, 0x52);
const STICK_THRESHOLD: f32 = 0.55;
const STICK_INITIAL: f32 = 0.30;
const STICK_REPEAT: f32 = 0.14;

/// True while the `Y` Clip / Loadout overlay is open (shares `Paused(true)` with Pause menu).
#[derive(Resource, Default)]
pub struct LoadoutOpen(
    pub bool,
    /// Open as soon as play starts, for a staged screenshot.
    pub bool,
);

#[derive(Resource, Default)]
struct LoadoutState {
    focus: usize,
    grabbed: Option<usize>,
    dragging: Option<usize>,
    drop_target: Option<usize>,
    stick_x_held: i8,
    stick_timer: f32,
    dirty: bool,
}

#[derive(Component)]
struct LoadoutOverlay;

#[derive(Component)]
struct SlotCard(usize);

#[derive(Component)]
struct SlotRole(usize);

/// A card's number or name, carved dark while the card is in hand.
#[derive(Component)]
struct SlotInk {
    slot: usize,
    rest: Color,
}

/// Which line of the inspector this is.
#[derive(Component, Clone, Copy)]
enum Inspector {
    Title,
    Desc,
    Stats,
    Tags,
}

#[derive(Component)]
struct LoadoutFooter;

fn footer_legend(device: InputDevice) -> &'static str {
    match device {
        InputDevice::Gamepad => "A + D-PAD  Move shell · X  Shoot this first · Y / B  Close",
        InputDevice::Kbm => {
            "DRAG  Move shell · RIGHT CLICK / F  Shoot this first · TAB / ESC  Close"
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<LoadoutOpen>()
        .init_resource::<LoadoutState>()
        .add_systems(
            Update,
            (toggle_loadout, navigate_loadout, sync_loadout).chain(),
        );
}

fn close_loadout(
    open: &mut LoadoutOpen,
    paused: &mut Paused,
    state: &mut LoadoutState,
    time: &mut Time<Virtual>,
    commands: &mut Commands,
    overlays: &Query<Entity, With<LoadoutOverlay>>,
) {
    open.0 = false;
    paused.0 = false;
    state.grabbed = None;
    state.dragging = None;
    state.drop_target = None;
    state.dirty = false;
    time.unpause();
    for entity in overlays {
        commands.entity(entity).despawn();
    }
}

#[allow(clippy::too_many_arguments)]
fn toggle_loadout(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    sandbox: Res<Sandbox>,
    session: Res<Session>,
    content: Res<GameContent>,
    device: Res<InputDevice>,
    fonts: Res<UiFonts>,
    panel: Res<Panel>,
    mut open: ResMut<LoadoutOpen>,
    mut paused: ResMut<Paused>,
    mut state: ResMut<LoadoutState>,
    mut time: ResMut<Time<Virtual>>,
    mut intent: ResMut<Intent>,
    mut commands: Commands,
    overlays: Query<Entity, With<LoadoutOverlay>>,
    mut art: Art,
) {
    let tab = keys.just_pressed(KeyCode::Tab) || open.1;
    // On Linux evdev (`linux/input-event-codes.h`), `BTN_Y` is aliased to `BTN_WEST` and
    // `BTN_X` to `BTN_NORTH`; bind toggle to `West` so physical `Y` opens the clip overlay.
    let clip_btn = !sandbox.active && pads.iter().any(|p| p.just_pressed(GamepadButton::West));
    let escape = open.0 && keys.just_pressed(KeyCode::Escape);
    let east = open.0 && pads.iter().any(|p| p.just_pressed(GamepadButton::East));
    let start = open.0 && pads.iter().any(|p| p.just_pressed(GamepadButton::Start));

    if open.0 {
        intent.0 = default();
        if tab || clip_btn || escape || east || start {
            close_loadout(
                &mut open,
                &mut paused,
                &mut state,
                &mut time,
                &mut commands,
                &overlays,
            );
        }
        return;
    }

    if paused.0 || *panel != Panel::None || session.run.phase != RunPhase::Playing {
        return;
    }
    if !(tab || clip_btn) {
        return;
    }

    intent.0 = default();
    *open = LoadoutOpen(true, false);
    paused.0 = true;
    let count = session.game.shells.len();
    state.focus = session.game.primed.min(count.saturating_sub(1));
    state.grabbed = None;
    state.dragging = None;
    state.drop_target = None;
    state.stick_x_held = 0;
    state.stick_timer = 0.0;
    state.dirty = false;
    time.pause();
    spawn_loadout(&mut commands, &mut art, &session, &content, &fonts, *device);
}

#[allow(clippy::too_many_arguments)]
fn navigate_loadout(
    real_time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    open: Res<LoadoutOpen>,
    content: Res<GameContent>,
    device: Res<InputDevice>,
    fonts: Res<UiFonts>,
    mut session: ResMut<Session>,
    mut state: ResMut<LoadoutState>,
    mut commands: Commands,
    overlays: Query<Entity, With<LoadoutOverlay>>,
    mut art: Art,
) {
    if !open.0 {
        return;
    }
    let count = session.game.shells.len();
    if count == 0 {
        return;
    }
    state.focus = state.focus.min(count - 1);

    let dt = real_time.delta_secs();
    let mut step = 0i8;
    if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA) {
        step -= 1;
    }
    if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD) {
        step += 1;
    }
    let mut stick_dir = 0i8;
    for pad in &pads {
        if pad.just_pressed(GamepadButton::DPadLeft) {
            step -= 1;
        }
        if pad.just_pressed(GamepadButton::DPadRight) {
            step += 1;
        }
        let lx = pad.left_stick().x;
        if lx < -STICK_THRESHOLD {
            stick_dir = -1;
        } else if lx > STICK_THRESHOLD {
            stick_dir = 1;
        }
    }
    if stick_dir == 0 {
        state.stick_x_held = 0;
        state.stick_timer = 0.0;
    } else if stick_dir != state.stick_x_held {
        state.stick_x_held = stick_dir;
        state.stick_timer = STICK_INITIAL;
        step += stick_dir;
    } else {
        state.stick_timer -= dt;
        if state.stick_timer <= 0.0 {
            state.stick_timer = STICK_REPEAT;
            step += stick_dir;
        }
    }

    if step != 0 && count > 1 {
        let next = ((state.focus as isize + step as isize).rem_euclid(count as isize)) as usize;
        if let Some(grabbed) = state.grabbed {
            if session.game.swap_shells(grabbed, next) {
                state.grabbed = Some(next);
                state.focus = next;
                state.dirty = true;
            }
        } else {
            state.focus = next;
        }
    }

    // Grab / drop to reorder.
    let grab_pressed = keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Space)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::South));
    if grab_pressed {
        state.grabbed = match state.grabbed {
            Some(g) if g == state.focus => None,
            Some(g) => {
                session.game.swap_shells(g, state.focus);
                state.dirty = true;
                None
            }
            None => Some(state.focus),
        };
    }

    // Set opener slot directly (paired with the Linux evdev `BTN_X == BTN_NORTH` mapping above).
    let set_opener = keys.just_pressed(KeyCode::KeyF)
        || keys.just_pressed(KeyCode::KeyX)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::North));
    if set_opener {
        session.game.opener = state.focus;
        if session.game.shells[state.focus].state == ShellState::Idle {
            session.game.primed = state.focus;
        }
    }

    if state.dirty {
        state.dirty = false;
        for entity in &overlays {
            commands.entity(entity).despawn();
        }
        spawn_loadout(&mut commands, &mut art, &session, &content, &fonts, *device);
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn sync_loadout(
    open: Res<LoadoutOpen>,
    state: Res<LoadoutState>,
    session: Res<Session>,
    content: Res<GameContent>,
    device: Res<InputDevice>,
    stone: Res<Kit>,
    fonts: Res<UiFonts>,
    mut commands: Commands,
    mut cards: Query<(&SlotCard, &mut MaterialNode<SlabMaterial>)>,
    mut roles: Query<(&SlotRole, &mut Text, &mut TextColor)>,
    mut inks: Query<(&SlotInk, &mut TextColor), Without<SlotRole>>,
    mut footers: Query<(Entity, &mut Legend), With<LoadoutFooter>>,
    mut inspector: Query<(&Inspector, &mut Text), Without<SlotRole>>,
) {
    if !open.0 {
        return;
    }
    let game = &session.game;
    let count = game.shells.len();
    if count == 0 {
        return;
    }
    if let Ok((row, mut legend)) = footers.single_mut() {
        kit::set_legend(
            &mut commands,
            &stone,
            &fonts,
            row,
            &mut legend,
            footer_legend(*device),
        );
    }
    let focus = state.focus.min(count - 1);
    let carried = |i| state.grabbed == Some(i) || state.dragging == Some(i);
    let droppable = |i| state.drop_target == Some(i) && state.dragging != Some(i);
    // Only the card under the focus, with nothing else going on, is in pale stone.
    let lit = |i| i == focus && !carried(i) && !droppable(i);

    for (card, mut material) in &mut cards {
        let i = card.0;
        let slab = if carried(i) {
            Slab::Grab
        } else if droppable(i) {
            Slab::Drop
        } else if lit(i) {
            Slab::Lit
        } else if i == game.opener {
            Slab::Earned
        } else {
            Slab::Tile
        };
        let wanted = stone.slab(slab);
        if material.0 != wanted.0 {
            *material = wanted;
        }
    }

    for (ink, mut color) in &mut inks {
        color.0 = if lit(ink.slot) { TEXT_DARK } else { ink.rest };
    }

    for (role, mut text, mut color) in &mut roles {
        let i = role.0;
        let (label, col) = if carried(i) {
            ("MOVING", GEM_GOLD)
        } else if i == game.opener {
            ("FIRST", if lit(i) { BRASS_ON_STONE } else { TEXT_BRASS })
        } else if game.up_next() == Some(i) {
            ("NEXT", if lit(i) { TEAL_ON_STONE } else { TEXT_ACCENT })
        } else {
            ("", TEXT_MUTED)
        };
        if text.0 != label {
            text.0 = label.into();
        }
        color.0 = col;
    }

    let kit = &game.kits[focus];
    let def = content.0.shell_def(&kit.id);
    let name = def.map_or_else(|| kit.id.to_string(), |d| d.name.to_uppercase());
    let summary = shell_description(def.map_or(kit.id.as_ref(), |d| d.behavior_id.as_str()));
    for (part, mut text) in &mut inspector {
        let next = match (part, def) {
            (Inspector::Title, _) => name.clone(),
            (Inspector::Desc, _) => summary.to_owned(),
            (Inspector::Stats, Some(def)) => format!(
                "Damage {:.1}   ·   Speed {:.2}×   ·   Weight {:.1}   ·   Bounces {}",
                def.damage, def.speed_scale, def.mass, def.max_bounces
            ),
            (Inspector::Tags, Some(def)) => def
                .tags
                .iter()
                .map(|&t| tag_name(t))
                .collect::<Vec<_>>()
                .join("  ·  "),
            _ => continue,
        };
        if text.0 != next {
            text.0 = next;
        }
    }
}

fn tag_name(tag: Tag) -> &'static str {
    match tag {
        Tag::Bouncy => "BOUNCES",
        Tag::Conductive => "CARRIES SHOCK",
        Tag::Breakable => "BREAKABLE",
        Tag::Explosive => "EXPLODES",
        Tag::Movable => "CAN BE PUSHED",
        Tag::Heavy => "HEAVY",
        Tag::Magnetic => "PULLS THINGS",
        Tag::Reflector => "REFLECTS",
    }
}

fn shell_description(behavior_id: &str) -> &'static str {
    match behavior_id {
        "kinetic_standard" => "A plain shell that bounces true. Good for trick shots off walls.",
        "heavy_slug" => "Slow and heavy. Sends boulders rolling and shoves shielded enemies.",
        "tether" => "Strings a wire to another shell. Recall either one to cut through enemies.",
        "prism" => "Throws off two small shards every time it bounces or hits something.",
        "vortex" => "A slow orb that pulls loose things in, harder the slower it gets.",
        "arc" => "Curves the way you were moving, so you can shoot around cover.",
        "curved" | "curved_recall" => "Swings back in a wide arc, out to the side you are moving.",
        _ => "A special shell.",
    }
}

fn text_font(font: &Handle<Font>, size: f32) -> TextFont {
    TextFont {
        font: font.clone().into(),
        font_size: FontSize::Px(size),
        ..default()
    }
}

fn spawn_loadout(
    commands: &mut Commands,
    art: &mut Art,
    session: &Session,
    content: &GameContent,
    fonts: &UiFonts,
    device: InputDevice,
) {
    let game = &session.game;
    let count = game.shells.len();
    let cap = sim::tuning::shell::MAX_CLIP;

    let root = commands
        .spawn((
            LoadoutOverlay,
            GlobalZIndex(11),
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
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                padding: Slab::Panel.pad(32.0, 18.0).with_top(px(32)),
                row_gap: px(16),
                min_width: px(580),
                max_width: px(980),
                ..default()
            },
            art.slab(Slab::Panel),
        ))
        .id();
    kit::heading(commands, &art.kit, fonts, panel, "YOUR SHELLS", 26.0);

    let slot_count = kit::text(
        commands,
        &fonts.ui,
        &format!("{count} of {cap} shell slots filled"),
        12.5,
        TEXT_BRASS,
    );

    // Slot cards row.
    let row = commands
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::Center,
            column_gap: px(14),
            ..default()
        })
        .id();

    for i in 0..count {
        let kit = &game.kits[i];
        let shell = &game.shells[i];
        let def = content.0.shell_def(&kit.id);
        let name = def.map_or_else(|| kit.id.to_string(), |d| d.name.clone());
        let color = kit
            .color
            .map_or(TEXT_ACCENT, |[r, g, b]| Color::srgb_u8(r, g, b));
        let slot_index = i;
        let card = commands
            .spawn((
                SlotCard(i),
                Node {
                    width: px(112),
                    height: px(146),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: Slab::Tile.pad(10.0, 10.0),
                    ..default()
                },
                art.slab(Slab::Tile),
                Pickable::default(),
            ))
            .observe(
                move |_: On<PointerOver>,
                      device: Res<InputDevice>,
                      mut state: ResMut<LoadoutState>| {
                    if *device == InputDevice::Kbm {
                        state.focus = slot_index;
                    }
                },
            )
            .observe(
                move |event: On<PointerClick>,
                      mut state: ResMut<LoadoutState>,
                      mut session: ResMut<Session>| {
                    if event.button == PointerButton::Secondary {
                        session.game.opener = slot_index;
                        if session.game.shells[slot_index].state == ShellState::Idle {
                            session.game.primed = slot_index;
                        }
                        return;
                    }
                    state.focus = slot_index;
                    match state.grabbed {
                        Some(from) if from != slot_index => {
                            session.game.swap_shells(from, slot_index);
                            state.grabbed = None;
                            state.dirty = true;
                        }
                        Some(_) => state.grabbed = None,
                        None => state.grabbed = Some(slot_index),
                    }
                },
            )
            .observe(
                move |_: On<PointerDragStart>, mut state: ResMut<LoadoutState>| {
                    state.dragging = Some(slot_index);
                    state.grabbed = None;
                    state.focus = slot_index;
                },
            )
            .observe(
                move |_: On<PointerDragOver>, mut state: ResMut<LoadoutState>| {
                    if state.dragging.is_some() {
                        state.drop_target = Some(slot_index);
                    }
                },
            )
            .observe(
                move |_: On<PointerDragLeave>, mut state: ResMut<LoadoutState>| {
                    if state.drop_target == Some(slot_index) {
                        state.drop_target = None;
                    }
                },
            )
            .observe(
                move |_: On<PointerDragDrop>,
                      mut state: ResMut<LoadoutState>,
                      mut session: ResMut<Session>| {
                    if let Some(from) = state.dragging.take()
                        && from != slot_index
                    {
                        session.game.swap_shells(from, slot_index);
                        state.focus = slot_index;
                        state.dirty = true;
                    }
                    state.drop_target = None;
                },
            )
            .observe(
                move |_: On<PointerDragEnd>, mut state: ResMut<LoadoutState>| {
                    state.dragging = None;
                    state.drop_target = None;
                },
            )
            .id();

        let num = kit::text(commands, &fonts.ui, &format!("{}", i + 1), 11.0, TEXT_MUTED);
        commands.entity(num).insert(SlotInk {
            slot: i,
            rest: TEXT_MUTED,
        });
        let seal = Seal::Ready;
        let material = art.kit.own_seal(
            &mut art.materials,
            color,
            ICON_SIZE,
            seal,
            shell.supercharged,
        );
        let icon =
            ImageNode::new(art.kit.icon(&game.kits[i].id)).with_color(kit::icon_ink(color, seal));
        // As tall as a charged one, so that the names line up.
        let gem = commands
            .spawn(Node {
                height: kit::seal_node(ICON_SIZE, true).height,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|frame| {
                frame
                    .spawn((kit::seal_node(ICON_SIZE, shell.supercharged), material))
                    .with_child((kit::seal_icon(shell.supercharged), icon));
            })
            .id();
        let name_node = kit::text(commands, &fonts.display, &name, 13.0, TEXT_IVORY);
        commands.entity(name_node).insert((
            SlotInk {
                slot: i,
                rest: TEXT_IVORY,
            },
            TextLayout::justify(Justify::Center),
        ));

        let role_node = commands
            .spawn((
                SlotRole(i),
                Text::new(""),
                text_font(&fonts.ui, 10.0),
                LetterSpacing::Px(1.6),
                TextColor(TEXT_BRASS),
            ))
            .id();

        commands
            .entity(card)
            .add_children(&[num, gem, name_node, role_node]);
        commands.entity(row).add_child(card);
    }

    // What the card under the focus holds, in a recess below them.
    let inspector = commands
        .spawn((
            Node {
                width: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(6),
                padding: Slab::Well.pad(18.0, 12.0),
                ..default()
            },
            art.slab(Slab::Well),
        ))
        .id();
    for (part, font, size, color) in [
        (Inspector::Title, &fonts.display, 18.0, TEXT_ACCENT),
        (Inspector::Desc, &fonts.ui, 13.0, TEXT_IVORY.with_alpha(0.9)),
        (Inspector::Stats, &fonts.ui, 11.5, TEXT_MUTED),
        (Inspector::Tags, &fonts.ui, 10.5, TEXT_BRASS),
    ] {
        let line = kit::text(commands, font, "", size, color);
        commands.entity(line).insert((part, LetterSpacing::Px(1.0)));
        commands.entity(inspector).add_child(line);
    }

    commands
        .entity(panel)
        .add_children(&[slot_count, row, inspector]);

    // Optional fitted Frame Mods strip.
    if !game.mods.is_empty() {
        let mod_row = commands
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::Center,
                column_gap: px(8),
                row_gap: px(6),
                ..default()
            })
            .id();
        for kit in &game.mods {
            let label = content
                .0
                .mod_def(&kit.id)
                .map_or_else(|| kit.id.to_string(), |m| m.name.to_uppercase());
            let pill = commands
                .spawn((
                    Node {
                        padding: Slab::Chip.pad(12.0, 3.0),
                        ..default()
                    },
                    art.slab(Slab::Chip),
                ))
                .id();
            let text = kit::text(commands, &fonts.display, &label, 11.0, TEXT_BRASS);
            commands.entity(pill).add_child(text);
            commands.entity(mod_row).add_child(pill);
        }
        commands.entity(panel).add_child(mod_row);
    }

    // Footer control legend.
    let footer = kit::legend(commands, &art.kit, fonts, footer_legend(device));
    commands.entity(footer).insert(LoadoutFooter);
    commands.entity(panel).add_child(footer);

    commands.entity(root).add_child(panel);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::arena::Arena;
    use sim::game::Game;

    #[test]
    fn shell_descriptions_cover_known_ids_and_fallback_cleanly() {
        for id in [
            "kinetic_standard",
            "heavy_slug",
            "tether",
            "prism",
            "vortex",
            "arc",
            "curved",
            "unknown_future_shell",
        ] {
            assert!(!shell_description(id).is_empty());
        }
    }

    #[test]
    fn drag_and_swap_mutate_clip_order_and_preserve_opener() {
        let mut game = Game::new(Arena::default(), Vec2::ZERO);
        game.set_clip_size(3);
        game.kits[0].id = "kinetic_standard".into();
        game.kits[1].id = "heavy_slug".into();
        game.kits[2].id = "prism_shell".into();
        game.opener = 1;
        game.primed = 1;

        assert!(game.swap_shells(1, 2));
        assert_eq!(&*game.kits[1].id, "prism_shell");
        assert_eq!(&*game.kits[2].id, "heavy_slug");
        assert_eq!(game.opener, 2);
        assert_eq!(game.primed, 2);
    }
}
