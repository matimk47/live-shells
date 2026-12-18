//! F1 practice room: live palette and tuning changes, dummy spawning, collision outlines and a
//! readout of what the devices are sending. A development tool, so it may show text.

use bevy::prelude::*;
use sim::arena::WALL_HALF_THICKNESS;
use sim::content::Tag;
use sim::game::Event;

use crate::GameContent;
use crate::input::{AimSource, Pointer};
use crate::session::{DEFAULT_SHAPE, SANDBOX_SHAPE, Session, SimEvent};
use crate::ui::Paused;

const RECENT_EVENTS: usize = 5;
const TUNABLES: [&str; 3] = ["flight drag", "recall speed", "aim assist"];

#[derive(Resource, Default)]
pub struct Sandbox {
    pub active: bool,
    selected: usize,
    recent: Vec<String>,
}

#[derive(Component)]
struct Readout;

pub fn plugin(app: &mut App) {
    app.init_resource::<Sandbox>().add_systems(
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
    match content.0.shapes.iter().find(|s| s.id == id) {
        Some(shape) => session.load(shape),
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
    let regions = content.0.regions.len().max(1);
    if pressed(KeyCode::BracketRight, GamepadButton::RightTrigger) {
        session.region = (session.region + 1) % regions;
    }
    if pressed(KeyCode::BracketLeft, GamepadButton::LeftThumb) {
        session.region = (session.region + regions - 1) % regions;
    }
    if pressed(KeyCode::KeyT, GamepadButton::LeftTrigger) {
        let game = &session.game;
        let at = match (*source, pointer.0) {
            (AimSource::Mouse, Some(point)) => point,
            _ => game.player.pos + game.player.aim * 6.0,
        };
        session.game.add_target(at, Vec2::ZERO);
    }
    if pressed(KeyCode::KeyC, GamepadButton::West) {
        session.game.targets.clear();
        session.layout += 1;
    }
    if pressed(KeyCode::KeyK, GamepadButton::North) {
        let size = session.game.shells.len();
        session.game.set_clip_size(if size == 3 { 4 } else { 3 });
    }
    if pressed(KeyCode::KeyR, GamepadButton::RightThumb) {
        load_room(&sandbox, &mut session, &content);
    }
    if pressed(KeyCode::ArrowDown, GamepadButton::DPadDown) {
        sandbox.selected = (sandbox.selected + 1) % TUNABLES.len();
    }
    if pressed(KeyCode::ArrowUp, GamepadButton::DPadUp) {
        sandbox.selected = (sandbox.selected + TUNABLES.len() - 1) % TUNABLES.len();
    }
    let step = f32::from(pressed(KeyCode::ArrowRight, GamepadButton::DPadRight))
        - f32::from(pressed(KeyCode::ArrowLeft, GamepadButton::DPadLeft));
    if step != 0.0 {
        let tunables = &mut session.game.tunables;
        match sandbox.selected {
            0 => tunables.flight_drag = (tunables.flight_drag + step * 0.1).max(0.0),
            1 => tunables.recall_end_speed = (tunables.recall_end_speed + step * 4.0).max(24.0),
            _ => tunables.assist_strength = (tunables.assist_strength + step * 0.1).clamp(0.0, 1.0),
        }
    }
}

fn record(mut events: MessageReader<SimEvent>, mut sandbox: ResMut<Sandbox>) {
    for event in events.read() {
        if matches!(event.0, Event::Bounced { .. }) {
            continue;
        }
        if sandbox.recent.len() == RECENT_EVENTS {
            sandbox.recent.remove(0);
        }
        sandbox.recent.push(format!("{:?}", event.0));
    }
}

fn readout(
    mut commands: Commands,
    sandbox: Res<Sandbox>,
    session: Res<Session>,
    content: Res<GameContent>,
    source: Res<AimSource>,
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
    let region = content
        .0
        .regions
        .get(session.region)
        .map_or("?", |r| r.name.as_str());
    let mut lines = vec![
        format!("SANDBOX  |  {region}  |  aim: {:?}", *source),
        "F1/View leave  [ ]/L3 RB region  T/LB dummy  C/X clear  K/Y clip  R/R3 reset".into(),
    ];
    let values = [
        game.tunables.flight_drag,
        game.tunables.recall_end_speed,
        game.tunables.assist_strength,
    ];
    for (i, (name, value)) in TUNABLES.iter().zip(values).enumerate() {
        let cursor = if i == sandbox.selected { ">" } else { " " };
        lines.push(format!("{cursor} {name}: {value:.1}"));
    }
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
    let shells: Vec<String> = game
        .shells
        .iter()
        .map(|s| format!("{:?}/{}", s.state, s.bounces))
        .collect();
    lines.push(format!("shells: {}", shells.join("  ")));
    // Every dummy is breakable; real tag sets arrive with Phase 2 entities.
    let standing = game.targets.iter().filter(|t| t.alive()).count();
    lines.push(format!("dummies: {standing} {:?}", [Tag::Breakable]));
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
            font_size: FontSize::Px(15.0),
            ..default()
        },
        TextColor(Color::WHITE),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
        Node {
            position_type: PositionType::Absolute,
            top: px(8),
            left: px(8),
            padding: UiRect::all(px(8)),
            ..default()
        },
    ));
}

/// Draws the surfaces shells actually collide with, and each moving shell's heading.
fn outlines(sandbox: Res<Sandbox>, session: Res<Session>, mut gizmos: Gizmos) {
    if !sandbox.active {
        return;
    }
    const HEIGHT: f32 = 0.08;
    let color = Color::srgb(0.2, 1.0, 0.4);
    let at = |p: Vec2| Vec3::new(p.x, HEIGHT, p.y);
    let arena = &session.game.arena;
    for [a, b] in arena.edges() {
        gizmos.line(at(a), at(b), color);
    }
    for &[a, b] in &arena.walls {
        let side = (b - a).normalize_or_zero().perp() * WALL_HALF_THICKNESS;
        gizmos.line(at(a + side), at(b + side), color);
        gizmos.line(at(a - side), at(b - side), color);
    }
    let flat = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    for &(center, radius) in &arena.pillars {
        gizmos.circle(Isometry3d::new(at(center), flat), radius, color);
    }
    for shell in session.game.shells.iter().filter(|s| s.is_out()) {
        gizmos.line(at(shell.pos), at(shell.pos + shell.vel * 0.1), color);
    }
}
