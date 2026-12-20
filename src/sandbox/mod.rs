//! F1 practice room: a menu to spawn anything, swap shells and mods, show pedestals, retune and
//! inspect tags, all from the pad. A development tool, so it may show text.

mod showcase;

use bevy::prelude::*;
use sim::arena::WALL_HALF_THICKNESS;
use sim::entity::Body;
use sim::game::Event;
use sim::registry::Catalog;
use sim::tuning::shell::MAX_CLIP;

use crate::GameContent;
use crate::input::{AimSource, InputDevice, Pointer};
use crate::session::{DEFAULT_SHAPE, SANDBOX_SHAPE, Session, SimEvent};
use crate::ui::Paused;

pub use showcase::Show;

const RECENT_EVENTS: usize = 4;
const DUMMY: &str = "practice dummy";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Spawn,
    Shell,
    Mod,
    Pedestals,
    Clip,
    Region,
    Drag,
    RecallSpeed,
    Assist,
}

const ROWS: [Row; 9] = [
    Row::Spawn,
    Row::Shell,
    Row::Mod,
    Row::Pedestals,
    Row::Clip,
    Row::Region,
    Row::Drag,
    Row::RecallSpeed,
    Row::Assist,
];

#[derive(Resource, Default)]
pub struct Sandbox {
    pub active: bool,
    row: usize,
    /// Which spawnable, shell and mod the menu is showing.
    spawn: usize,
    shell: usize,
    fitting: usize,
    pub show: Show,
    recent: Vec<String>,
}

#[derive(Component)]
struct Readout;

pub fn plugin(app: &mut App) {
    app.init_resource::<Sandbox>()
        .add_plugins(showcase::plugin)
        .add_systems(
            Update,
            (toggle, controls, record, readout, outlines).chain(),
        );
}

/// The room a sandbox toggle switches to.
pub fn load_room(sandbox: &Sandbox, session: &mut Session, content: &GameContent) {
    let id = if sandbox.active {
        SANDBOX_SHAPE
    } else {
        DEFAULT_SHAPE
    };
    match content.0.content.shapes.iter().find(|s| s.id == id) {
        Some(shape) => session.load(shape, &content.0),
        None => error!("content has no shape called {id:?}"),
    }
}

/// True if the key or any pad's button went down this frame.
fn hit(
    keys: &ButtonInput<KeyCode>,
    pads: &Query<&Gamepad>,
    key: KeyCode,
    button: GamepadButton,
) -> bool {
    keys.just_pressed(key) || pads.iter().any(|p| p.just_pressed(button))
}

fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    paused: Res<Paused>,
    content: Res<GameContent>,
    mut sandbox: ResMut<Sandbox>,
    mut session: ResMut<Session>,
) {
    if !paused.0 && hit(&keys, &pads, KeyCode::F1, GamepadButton::Select) {
        sandbox.active = !sandbox.active;
        load_room(&sandbox, &mut session, &content);
    }
}

/// The ids the spawn row steps through, after the dummy.
fn spawnables(content: &GameContent) -> Vec<&str> {
    let c = &content.0.content;
    let loaded = c.enemies.iter().chain(&c.hazards).chain(&c.wardens);
    std::iter::once(DUMMY)
        .chain(loaded.map(|d| d.id.as_str()))
        .collect()
}

/// The point the menu spawns at and inspects: under the mouse, or ahead of the skater.
fn focus(session: &Session, source: AimSource, pointer: &Pointer) -> Vec2 {
    let player = &session.game.player;
    match (source, pointer.0) {
        (AimSource::Mouse, Some(point)) => point,
        _ => player.pos + player.aim * 6.0,
    }
}

fn wrap(index: usize, step: isize, len: usize) -> usize {
    (index as isize + step).rem_euclid(len.max(1) as isize) as usize
}

/// Steps the clip through every size a run can have.
fn cycle_clip(session: &mut Session, step: isize, catalog: &Catalog) {
    let size = wrap(session.game.shells.len() - 1, step, MAX_CLIP) + 1;
    session.set_clip_size(size, catalog);
}

fn controls(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    paused: Res<Paused>,
    content: Res<GameContent>,
    pointer: Res<Pointer>,
    source: Res<AimSource>,
    mut sandbox: ResMut<Sandbox>,
    mut session: ResMut<Session>,
) {
    if !sandbox.active || paused.0 {
        return;
    }
    let pressed = |key, button| hit(&keys, &pads, key, button);
    let catalog = &content.0;
    let regions = catalog.content.regions.len();

    if pressed(KeyCode::BracketRight, GamepadButton::RightTrigger) {
        session.region = wrap(session.region, 1, regions);
    }
    if pressed(KeyCode::BracketLeft, GamepadButton::LeftThumb) {
        session.region = wrap(session.region, -1, regions);
    }
    if pressed(KeyCode::KeyC, GamepadButton::West) {
        session.clear();
    }
    if pressed(KeyCode::KeyK, GamepadButton::North) {
        cycle_clip(&mut session, 1, catalog);
    }
    if pressed(KeyCode::KeyR, GamepadButton::RightThumb) {
        load_room(&sandbox, &mut session, &content);
    }
    if pressed(KeyCode::ArrowDown, GamepadButton::DPadDown) {
        sandbox.row = wrap(sandbox.row, 1, ROWS.len());
    }
    if pressed(KeyCode::ArrowUp, GamepadButton::DPadUp) {
        sandbox.row = wrap(sandbox.row, -1, ROWS.len());
    }

    let step = isize::from(pressed(KeyCode::ArrowRight, GamepadButton::DPadRight))
        - isize::from(pressed(KeyCode::ArrowLeft, GamepadButton::DPadLeft));
    let act = pressed(KeyCode::KeyT, GamepadButton::LeftTrigger)
        || pressed(KeyCode::Enter, GamepadButton::LeftTrigger);
    if step == 0 && !act {
        return;
    }
    let row = ROWS[sandbox.row];
    match row {
        Row::Spawn => {
            let ids = spawnables(&content);
            sandbox.spawn = wrap(sandbox.spawn, step, ids.len());
            if act {
                let at = focus(&session, *source, &pointer);
                let towards = session.game.player.pos - at;
                if sandbox.spawn == 0 {
                    session.game.add_target(at, Vec2::ZERO);
                } else {
                    let id = ids[sandbox.spawn];
                    session.game.spawn_entity(catalog, id, at, towards);
                }
            }
        }
        Row::Shell => {
            let shells = &catalog.content.shells;
            sandbox.shell = wrap(sandbox.shell, step, shells.len());
            if act && let Some(def) = shells.get(sandbox.shell) {
                // Into whichever slot fires next.
                let slot = session.game.next_shell().unwrap_or(0);
                session.game.load_shell(slot, catalog, &def.id);
            }
        }
        Row::Mod => {
            let mods = &catalog.content.mods;
            sandbox.fitting = wrap(sandbox.fitting, step, mods.len());
            if act && let Some(def) = mods.get(sandbox.fitting) {
                if session.game.has_mod(&def.id) {
                    session.game.remove_mod(&def.id);
                } else {
                    session.game.add_mod(catalog, &def.id);
                }
            }
        }
        Row::Pedestals => {
            let turn = if act { 1 } else { step };
            sandbox.show = sandbox.show.turned(turn);
        }
        Row::Clip => cycle_clip(&mut session, if act { 1 } else { step }, catalog),
        Row::Region => session.region = wrap(session.region, step, regions),
        Row::Drag | Row::RecallSpeed | Row::Assist => {
            let step = step as f32;
            let t = &mut session.game.tunables;
            match row {
                Row::Drag => t.flight_drag = (t.flight_drag + step * 0.1).max(0.0),
                Row::RecallSpeed => {
                    t.recall_end_speed = (t.recall_end_speed + step * 4.0).max(24.0);
                }
                _ => t.assist_strength = (t.assist_strength + step * 0.1).clamp(0.0, 1.0),
            }
        }
    }
}

fn record(mut events: MessageReader<SimEvent>, mut sandbox: ResMut<Sandbox>) {
    for event in events.read() {
        if matches!(event.0, Event::Bounced { .. } | Event::ShellHit { .. }) {
            continue;
        }
        if sandbox.recent.len() == RECENT_EVENTS {
            sandbox.recent.remove(0);
        }
        sandbox.recent.push(format!("{:?}", event.0));
    }
}

/// What a body is and which tags it answers to.
fn describe(body: &Body) -> String {
    let tags: Vec<String> = body.tags.iter().map(|t| format!("{t:?}")).collect();
    format!(
        "{} [{}] hp {:.1}/{:.0}{}",
        body.kind,
        tags.join(", ").to_lowercase(),
        body.health,
        body.max_health,
        if body.stun > 0.0 { " stunned" } else { "" },
    )
}

fn readout(
    fonts: Res<crate::ui::UiFonts>,
    mut commands: Commands,
    sandbox: Res<Sandbox>,
    session: Res<Session>,
    content: Res<GameContent>,
    source: Res<AimSource>,
    device: Res<InputDevice>,
    pointer: Res<Pointer>,
    pads: Query<(&Name, &Gamepad)>,
    mut text: Query<(Entity, &mut Text), With<Readout>>,
) {
    if !sandbox.active {
        for (entity, _) in &text {
            commands.entity(entity).despawn();
        }
        return;
    }
    let game = &session.game;
    let c = &content.0.content;
    let region = c
        .regions
        .get(session.region)
        .map_or("?", |r| r.name.as_str());
    let ids = spawnables(&content);
    let controls = match *device {
        InputDevice::Gamepad => {
            "D-pad: choose  LB: use  X: clear  Y: your shells  R3: reset  View: leave"
        }
        InputDevice::Kbm => "Arrows: choose  T: use  C: clear  K: your shells  R: reset  F1: leave",
    };
    let mut lines = vec![
        format!("PRACTICE ROOM  |  aiming with: {:?}", *source),
        controls.into(),
    ];
    for (i, row) in ROWS.into_iter().enumerate() {
        let value = match row {
            Row::Spawn => format!("spawn: < {} >", ids[sandbox.spawn.min(ids.len() - 1)]),
            Row::Shell => c
                .shells
                .get(sandbox.shell)
                .map_or_else(String::new, |d| format!("load shell: < {} >", d.name)),
            Row::Mod => c.mods.get(sandbox.fitting).map_or_else(String::new, |d| {
                let on = if game.has_mod(&d.id) { "ON" } else { "off" };
                format!("mod: < {} > {on}", d.name)
            }),
            Row::Pedestals => format!("pedestals: < {:?} >", sandbox.show),
            Row::Clip => format!("shells: {}", game.shells.len()),
            Row::Region => format!("region: {region}"),
            Row::Drag => format!("shell slowdown: {:.1}", game.tunables.flight_drag),
            Row::RecallSpeed => format!("recall speed: {:.0}", game.tunables.recall_end_speed),
            Row::Assist => format!("aim assist: {:.1}", game.tunables.assist_strength),
        };
        let cursor = if i == sandbox.row { ">" } else { " " };
        lines.push(format!("{cursor} {value}"));
    }
    let clip: Vec<String> = game
        .shells
        .iter()
        .zip(&game.kits)
        .map(|(s, k)| format!("{} {:?}", k.id, s.state))
        .collect();
    lines.push(format!("shells: {}", clip.join("  |  ")));

    let point = focus(&session, *source, &pointer);
    let looked_at = game
        .world
        .bodies()
        .min_by(|a, b| a.pos.distance(point).total_cmp(&b.pos.distance(point)))
        .filter(|b| b.pos.distance(point) <= b.radius + 2.5);
    lines.push(looked_at.map_or_else(|| "looking at: nothing".into(), describe));

    if pads.is_empty() {
        lines.push("no gamepad".into());
    }
    for (name, pad) in &pads {
        let trigger = |button| pad.get(button).unwrap_or(0.0);
        lines.push(format!(
            "{name}: L({:+.2} {:+.2}) R({:+.2} {:+.2}) LT {:.2} RT {:.2} A {}",
            pad.left_stick().x,
            pad.left_stick().y,
            pad.right_stick().x,
            pad.right_stick().y,
            trigger(GamepadButton::LeftTrigger2),
            trigger(GamepadButton::RightTrigger2),
            u8::from(pad.pressed(GamepadButton::South)),
        ));
    }
    lines.extend(sandbox.recent.iter().cloned());
    let body = lines.join("\n");

    if let Ok((_, mut text)) = text.single_mut() {
        text.0 = body;
        return;
    }
    commands.spawn((
        Readout,
        Text::new(body),
        TextFont {
            font: fonts.ui.clone().into(),
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(crate::ui::TEXT_IVORY),
        BackgroundColor(crate::ui::SCRIM_BG),
        Node {
            position_type: PositionType::Absolute,
            // Bottom left, clear of the pedestals along the back.
            width: Val::Percent(38.),
            max_width: px(360),
            bottom: px(8),
            left: px(8),
            padding: UiRect::all(px(8)),
            ..default()
        },
    ));
}

/// Draws the surfaces shells actually collide with, each moving shell's heading and where the
/// menu would spawn.
fn outlines(
    sandbox: Res<Sandbox>,
    session: Res<Session>,
    source: Res<AimSource>,
    pointer: Res<Pointer>,
    mut gizmos: Gizmos,
) {
    if !sandbox.active {
        return;
    }
    const HEIGHT: f32 = 0.08;
    let color = Color::srgb(0.2, 1.0, 0.4);
    let at = |p: Vec2| Vec3::new(p.x, HEIGHT, p.y);
    let flat = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let arena = &session.game.arena;
    for [a, b] in arena.edges() {
        gizmos.line(at(a), at(b), color);
    }
    for wall in arena.walls.iter().filter(|w| w.alive) {
        let [a, b] = wall.seg;
        let side = (b - a).normalize_or_zero().perp() * WALL_HALF_THICKNESS;
        let wc = match wall.kind {
            sim::content::WallKind::Mirror => Color::srgb(0.25, 0.9, 1.0),
            sim::content::WallKind::Cracked => Color::srgb(1.0, 0.65, 0.25),
            sim::content::WallKind::Grate => Color::srgb(0.85, 0.72, 0.45),
            sim::content::WallKind::Stone => color,
        };
        gizmos.line(at(a + side), at(b + side), wc);
        gizmos.line(at(a - side), at(b - side), wc);
    }
    for &(center, radius) in &arena.pillars {
        gizmos.circle(Isometry3d::new(at(center), flat), radius, color);
    }
    for shell in session.game.shells.iter().filter(|s| s.is_out()) {
        gizmos.line(at(shell.pos), at(shell.pos + shell.vel * 0.1), color);
    }
    if ROWS[sandbox.row] == Row::Spawn {
        let point = focus(&session, *source, &pointer);
        gizmos.circle(Isometry3d::new(at(point), flat), 0.3, Color::WHITE);
    }
}
