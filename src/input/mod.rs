//! Gamepad and keyboard/mouse mapping into one `sim::game::Input`, plus rumble.

use std::time::Duration;

use bevy::input::InputSystems;
use bevy::input::gamepad::{ButtonSettings, GamepadRumbleIntensity, GamepadRumbleRequest};
use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};
use sim::aim::radial_deadzone;
use sim::game::Event;
use sim::tuning::input::STICK_DEADZONE;

use crate::session::{Intent, Session, SimEvent};

/// Height of the plane the mouse points at, matching the shells' hover.
const AIM_HEIGHT: f32 = 0.6;
/// Triggers act early in their travel.
const TRIGGER_PRESS: f32 = 0.35;
const TRIGGER_RELEASE: f32 = 0.25;

/// Which device currently owns the aim.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum AimSource {
    #[default]
    Mouse,
    Gamepad,
}

/// Where the mouse points on the ground plane.
#[derive(Resource, Default)]
pub struct Pointer(pub Option<Vec2>);

pub fn plugin(app: &mut App) {
    app.init_resource::<AimSource>()
        .init_resource::<Pointer>()
        .add_systems(PreUpdate, (point, gather).chain().after(InputSystems))
        .add_systems(Update, (configure_triggers, rumble, cursor_visibility));
}

/// Projects the cursor onto the ground; moving it hands aim to the mouse.
fn point(
    window: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Camera, &GlobalTransform)>,
    mut pointer: ResMut<Pointer>,
    mut source: ResMut<AimSource>,
    mut last: Local<Option<Vec2>>,
) {
    let Some(cursor) = window.single().ok().and_then(Window::cursor_position) else {
        return;
    };
    if last.is_some_and(|previous| previous != cursor) {
        *source = AimSource::Mouse;
    }
    *last = Some(cursor);
    pointer.0 = camera.single().ok().and_then(|(camera, transform)| {
        let ray = camera.viewport_to_world(transform, cursor).ok()?;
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

fn longer(a: Vec2, b: Vec2) -> Vec2 {
    if b.length_squared() > a.length_squared() {
        b
    } else {
        a
    }
}

fn gather(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    pointer: Res<Pointer>,
    session: Res<Session>,
    mut source: ResMut<AimSource>,
    mut intent: ResMut<Intent>,
) {
    let mut pad_move = Vec2::ZERO;
    let mut pad_aim = Vec2::ZERO;
    let (mut fire, mut dash, mut held, mut released) = (false, false, false, false);
    let mut pad_button = false;
    for pad in &pads {
        pad_move = longer(pad_move, stick(pad.left_stick()));
        pad_aim = longer(pad_aim, stick(pad.right_stick()));
        fire |= pad.just_pressed(GamepadButton::RightTrigger2);
        dash |= pad.just_pressed(GamepadButton::South);
        held |= pad.pressed(GamepadButton::LeftTrigger2);
        released |= pad.just_released(GamepadButton::LeftTrigger2);
    }
    pad_button |= fire || dash || held;

    let axis = |negative: KeyCode, positive: KeyCode| {
        f32::from(keys.pressed(positive)) - f32::from(keys.pressed(negative))
    };
    let key_move = Vec2::new(
        axis(KeyCode::KeyA, KeyCode::KeyD),
        axis(KeyCode::KeyW, KeyCode::KeyS),
    )
    .normalize_or_zero();

    if pad_aim != Vec2::ZERO || pad_button {
        *source = AimSource::Gamepad;
    } else if mouse.any_just_pressed([MouseButton::Left, MouseButton::Right]) {
        *source = AimSource::Mouse;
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
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if source.is_changed()
        && let Ok(mut cursor) = cursor.single_mut()
    {
        cursor.visible = *source == AimSource::Mouse;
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
            .init_resource::<Intent>()
            .insert_resource(Session {
                game: Game::new(Arena::default(), Vec2::ZERO),
                region: 0,
                layout: 0,
            })
            .add_systems(Update, gather);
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
}
