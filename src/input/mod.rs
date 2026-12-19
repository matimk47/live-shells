//! Gamepad and keyboard/mouse mapping into one `sim::game::Input`, plus rumble.

use std::time::Duration;

use bevy::input::InputSystems;
use bevy::input::gamepad::{ButtonSettings, GamepadRumbleIntensity, GamepadRumbleRequest};
use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};
use sim::aim::radial_deadzone;
use sim::game::Event;
use sim::tuning::input::STICK_DEADZONE;

use crate::camera::PixelMode;
use crate::session::{Intent, Session, SimEvent};
use crate::ui::Paused;

/// Height of the plane the mouse points at, matching the shells' hover.
const AIM_HEIGHT: f32 = 0.6;
/// Triggers act early in their travel.
const TRIGGER_PRESS: f32 = 0.35;
const TRIGGER_RELEASE: f32 = 0.25;
/// A stick pushed this far is deliberate rather than drift.
const FIRM_PUSH: f32 = 0.5;
/// Left-stick travel, after the deadzone, that hands aim to the gamepad.
const CLAIMING_MOVE: f32 = 0.25;

/// Which device currently owns the aim.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum AimSource {
    #[default]
    Mouse,
    Gamepad,
}

/// The one gamepad being played with, so a spare left on the couch cannot interfere.
#[derive(Resource, Default)]
pub struct ActivePad(pub Option<Entity>);

/// Where the mouse points on the ground plane.
#[derive(Resource, Default)]
pub struct Pointer(pub Option<Vec2>);

pub fn plugin(app: &mut App) {
    app.init_resource::<AimSource>()
        .init_resource::<Pointer>()
        .init_resource::<ActivePad>()
        .add_systems(
            PreUpdate,
            (follow_pad, point, gather).chain().after(InputSystems),
        )
        .add_systems(Update, (configure_triggers, rumble, cursor_visibility));
}

/// Any button press claims play. A firm stick push does too, while the current pad's sticks
/// are centred.
fn follow_pad(pads: Query<(Entity, &Gamepad)>, mut active: ResMut<ActivePad>) {
    let firm =
        |pad: &Gamepad| pad.left_stick().length().max(pad.right_stick().length()) > FIRM_PUSH;
    let current = active.0.and_then(|id| pads.get(id).ok());
    let claimant = pads
        .iter()
        .find(|(_, pad)| pad.digital().get_just_pressed().next().is_some())
        .or_else(|| {
            let idle = current.is_none_or(|(_, pad)| !firm(pad));
            pads.iter().find(|(_, pad)| idle && firm(pad))
        });
    if let Some((id, _)) = claimant {
        active.0 = Some(id);
    } else if current.is_none() {
        active.0 = pads.iter().next().map(|(id, _)| id);
    }
}

/// Projects the cursor onto the ground; moving it hands aim to the mouse.
fn point(
    window: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    pixel_mode: Res<PixelMode>,
    mut pointer: ResMut<Pointer>,
    mut source: ResMut<AimSource>,
    mut last: Local<Option<Vec2>>,
) {
    let Ok(win) = window.single() else {
        return;
    };
    let Some(cursor) = win.cursor_position() else {
        return;
    };
    if last.is_some_and(|previous| previous != cursor) {
        source.set_if_neq(AimSource::Mouse);
    }
    *last = Some(cursor);
    let Some(mapped) = pixel_mode.map_cursor(cursor, Vec2::new(win.width(), win.height())) else {
        return;
    };
    pointer.0 = camera.single().ok().and_then(|(camera, transform)| {
        let ray = camera.viewport_to_world(transform, mapped).ok()?;
        let hit = ray.plane_intersection_point(
            Vec3::new(0.0, AIM_HEIGHT, 0.0),
            InfinitePlane3d::new(Vec3::Y),
        )?;
        Some(Vec2::new(hit.x, hit.z))
    });
}

/// Screen-space stick (up is positive) to the ground plane (towards the viewer is positive).
fn stick(raw: Vec2) -> Vec2 {
    radial_deadzone(Vec2::new(raw.x, -raw.y), STICK_DEADZONE)
}

fn gather(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    active: Res<ActivePad>,
    pointer: Res<Pointer>,
    session: Res<Session>,
    mut source: ResMut<AimSource>,
    mut intent: ResMut<Intent>,
) {
    let mut pad_move = Vec2::ZERO;
    let mut pad_aim = Vec2::ZERO;
    let (mut fire, mut dash, mut held, mut released) = (false, false, false, false);
    if let Some(pad) = active.0.and_then(|id| pads.get(id).ok()) {
        pad_move = stick(pad.left_stick());
        pad_aim = stick(pad.right_stick());
        fire = pad.just_pressed(GamepadButton::RightTrigger2);
        dash = pad.just_pressed(GamepadButton::South);
        held = pad.pressed(GamepadButton::LeftTrigger2);
        released = pad.just_released(GamepadButton::LeftTrigger2);
    }
    let pad_button = fire || dash || held;

    let axis = |negative: KeyCode, positive: KeyCode| {
        f32::from(keys.pressed(positive)) - f32::from(keys.pressed(negative))
    };
    let key_move = Vec2::new(
        axis(KeyCode::KeyA, KeyCode::KeyD),
        axis(KeyCode::KeyW, KeyCode::KeyS),
    )
    .normalize_or_zero();

    if pad_aim != Vec2::ZERO || pad_move.length() > CLAIMING_MOVE || pad_button {
        source.set_if_neq(AimSource::Gamepad);
    } else if mouse.any_just_pressed([MouseButton::Left, MouseButton::Right]) {
        source.set_if_neq(AimSource::Mouse);
    }

    fire |= mouse.just_pressed(MouseButton::Left);
    dash |= keys.just_pressed(KeyCode::Space);
    held |= mouse.pressed(MouseButton::Right);
    released |= mouse.just_released(MouseButton::Right);

    let input = &mut intent.0;
    input.move_dir = if pad_move != Vec2::ZERO {
        pad_move
    } else {
        key_move
    };
    input.aim = match *source {
        AimSource::Gamepad => (pad_aim != Vec2::ZERO).then_some(pad_aim),
        AimSource::Mouse => pointer.0.map(|p| p - session.game.player.pos),
    };
    input.recall_held = held;
    // Edges accumulate until the next simulation step takes them.
    input.fire |= fire;
    input.dash |= dash;
    input.recall_released |= released && !held;
}

fn configure_triggers(mut pads: Query<&mut GamepadSettings, Added<Gamepad>>) {
    let Ok(trigger) = ButtonSettings::new(TRIGGER_PRESS, TRIGGER_RELEASE) else {
        return;
    };
    for mut settings in &mut pads {
        for button in [GamepadButton::LeftTrigger2, GamepadButton::RightTrigger2] {
            settings.button_settings.insert(button, trigger.clone());
        }
    }
}

fn rumble(
    mut events: MessageReader<SimEvent>,
    pads: Query<Entity, With<Gamepad>>,
    mut requests: MessageWriter<GamepadRumbleRequest>,
) {
    for event in events.read() {
        let (strong_motor, weak_motor, millis) = match event.0 {
            Event::Fired { .. } => (0.0, 0.3, 60),
            Event::PerfectCatch { .. } => (0.6, 0.4, 130),
            // Crystal chains, falling slabs and boulder smashes.
            Event::Blast { .. } => (0.7, 0.3, 160),
            Event::Smash { .. } => (0.8, 0.2, 120),
            Event::PlayerHit { .. } => (0.9, 0.7, 260),
            _ => continue,
        };
        for gamepad in &pads {
            requests.write(GamepadRumbleRequest::Add {
                duration: Duration::from_millis(millis),
                intensity: GamepadRumbleIntensity {
                    strong_motor,
                    weak_motor,
                },
                gamepad,
            });
        }
    }
}

fn cursor_visibility(
    source: Res<AimSource>,
    paused: Res<Paused>,
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if (source.is_changed() || paused.is_changed())
        && let Ok(mut cursor) = cursor.single_mut()
    {
        cursor.visible = paused.0 || *source == AimSource::Mouse;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::arena::Arena;
    use sim::game::Game;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AimSource>()
            .init_resource::<Pointer>()
            .init_resource::<ActivePad>()
            .init_resource::<Intent>()
            .insert_resource(Session::around(Game::new(Arena::default(), Vec2::ZERO)))
            .add_systems(Update, (follow_pad, gather).chain());
        app
    }

    #[test]
    fn gamepad_maps_to_the_specified_controls() {
        let mut app = app();
        let mut pad = Gamepad::default();
        pad.analog_mut().set(GamepadAxis::LeftStickY, 1.0);
        pad.analog_mut().set(GamepadAxis::RightStickX, 1.0);
        for button in [
            GamepadButton::RightTrigger2,
            GamepadButton::LeftTrigger2,
            GamepadButton::South,
        ] {
            pad.digital_mut().press(button);
        }
        app.world_mut().spawn(pad);
        app.update();

        let input = app.world().resource::<Intent>().0;
        assert!(input.fire && input.dash && input.recall_held);
        assert!(!input.recall_released);
        assert!(input.move_dir.y < -0.99, "stick up skates up the screen");
        assert_eq!(input.aim, Some(Vec2::X));
        assert_eq!(*app.world().resource::<AimSource>(), AimSource::Gamepad);
    }

    #[test]
    fn releasing_the_left_trigger_recalls() {
        let mut app = app();
        let mut pad = Gamepad::default();
        pad.digital_mut().press(GamepadButton::LeftTrigger2);
        let id = app.world_mut().spawn(pad).id();
        app.update();
        let mut entity = app.world_mut().entity_mut(id);
        let mut pad = entity.get_mut::<Gamepad>().unwrap();
        pad.digital_mut().clear();
        pad.digital_mut().release(GamepadButton::LeftTrigger2);
        app.update();

        let input = app.world().resource::<Intent>().0;
        assert!(input.recall_released && !input.recall_held);
    }

    #[test]
    fn moving_the_left_stick_takes_aim_from_the_mouse() {
        let mut app = app();
        let mut pad = Gamepad::default();
        pad.analog_mut().set(GamepadAxis::LeftStickX, 1.0);
        app.world_mut().spawn(pad);
        app.update();

        assert_eq!(*app.world().resource::<AimSource>(), AimSource::Gamepad);
        assert_eq!(app.world().resource::<Intent>().0.aim, None);
    }

    #[test]
    fn a_spare_pad_holding_recall_cannot_block_the_one_in_use() {
        let mut app = app();
        let mut spare = Gamepad::default();
        spare.digital_mut().press(GamepadButton::LeftTrigger2);
        let spare = app.world_mut().spawn(spare).id();
        let used = app.world_mut().spawn(Gamepad::default()).id();
        app.update();
        // The spare's trigger stays squeezed while the other pad is picked up.
        let set = |app: &mut App, id: Entity, change: fn(&mut Gamepad)| {
            let mut entity = app.world_mut().entity_mut(id);
            change(&mut entity.get_mut::<Gamepad>().unwrap());
        };
        set(&mut app, spare, |pad| pad.digital_mut().clear());
        set(&mut app, used, |pad| {
            pad.digital_mut().press(GamepadButton::LeftTrigger2);
        });
        app.update();
        set(&mut app, used, |pad| {
            pad.digital_mut().clear();
            pad.digital_mut().release(GamepadButton::LeftTrigger2);
        });
        app.update();

        assert_eq!(app.world().resource::<ActivePad>().0, Some(used));
        let input = app.world().resource::<Intent>().0;
        assert!(input.recall_released && !input.recall_held);
    }
}
