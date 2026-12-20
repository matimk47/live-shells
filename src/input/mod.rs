//! Gamepad and keyboard/mouse mapping into one `sim::game::Input`, plus rumble.

use std::collections::HashMap;
use std::time::Duration;

use bevy::ecs::system::SystemParam;
use bevy::input::InputSystems;
use bevy::input::gamepad::{
    ButtonSettings, GamepadRumbleIntensity, GamepadRumbleRequest, RawGamepadButtonChangedEvent,
};
use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};
use sim::aim::radial_deadzone;
use sim::game::Event;
use sim::tuning::input::STICK_DEADZONE;

use crate::camera::PixelMode;
use crate::session::{Intent, Session, SimEvent};
use crate::ui::{LoadoutOpen, Panel, Paused};

/// True whenever any modal overlay owns input (Pause menu, Profile menu, Loadout, Leaderboard,
/// Challenge Seals or Achievements). Keeps movement/fire/dash/cycle from leaking into the background.
#[derive(SystemParam)]
struct ModalOpen<'w> {
    paused: Res<'w, Paused>,
    loadout: Res<'w, LoadoutOpen>,
    panel: Res<'w, Panel>,
}

impl ModalOpen<'_> {
    fn any(&self) -> bool {
        self.paused.0 || self.loadout.0 || *self.panel != Panel::None
    }
}

/// Height of the plane the mouse points at, matching the shells' hover.
const AIM_HEIGHT: f32 = 0.6;
/// Triggers act early in their travel with wide hysteresis so slight wobble or
/// rumble cannot re-arm a shot during one pull.
const TRIGGER_PRESS: f32 = 0.40;
const TRIGGER_RELEASE: f32 = 0.15;
/// Wait briefly before accepting an exact `0.0` drop on an analog trigger so a
/// dual-stage click release (`BTN_TR2`/`BTN_TL2`) while the analog axis is still
/// held does not split one pull into a release and a second shot.
const TRIGGER_ZERO_GRACE_SECS: f32 = 0.04;
/// Minimum time a trigger must stay released before another press registers.
const TRIGGER_REARM_SECS: f32 = 0.06;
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

/// Last active input family across menus, title, Hub, and combat — drives dynamic glyph labels.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum InputDevice {
    #[default]
    Kbm,
    Gamepad,
}

/// The one gamepad being played with, so a spare left on the couch cannot interfere.
#[derive(Resource, Default)]
pub struct ActivePad(pub Option<Entity>);

/// Where the mouse points on the ground plane.
#[derive(Resource, Default)]
pub struct Pointer(pub Option<Vec2>);

/// Filtered state for one trigger (`LeftTrigger2` or `RightTrigger2`).
///
/// `bevy_gilrs` merges analog travel (`ABS_RZ`/`ABS_LZ`) and any dual-stage
/// click button (`BTN_TR2`/`BTN_TL2`) into the same `RawGamepadButtonChangedEvent`
/// stream, dropping the event code. Filtering that stream keeps one pull as one
/// press and one release even when a click release emits `0.0` mid-hold.
#[derive(Default)]
struct TriggerState {
    pressed: bool,
    analog: bool,
    needs_low_rearm: bool,
    zero_grace: f32,
    rearm_left: f32,
    saw_raw: bool,
}

impl TriggerState {
    fn tick(&mut self, dt: f32) -> bool {
        self.rearm_left = (self.rearm_left - dt).max(0.0);
        if self.zero_grace > 0.0 {
            self.zero_grace = (self.zero_grace - dt).max(0.0);
            if self.zero_grace == 0.0 && self.pressed {
                self.pressed = false;
                self.needs_low_rearm = true;
                self.rearm_left = TRIGGER_REARM_SECS;
                return true;
            }
        }
        false
    }

    fn feed(&mut self, value: f32, just_pressed: &mut bool, just_released: &mut bool) {
        if !value.is_finite() {
            return;
        }
        self.saw_raw = true;
        if value > 0.0 && value < 1.0 {
            self.analog = true;
        }
        if value == 0.0 {
            if self.pressed {
                if self.analog {
                    if self.zero_grace <= 0.0 {
                        self.zero_grace = TRIGGER_ZERO_GRACE_SECS;
                    }
                } else {
                    self.pressed = false;
                    *just_released = true;
                    self.rearm_left = TRIGGER_REARM_SECS;
                }
            } else if !self.analog {
                self.needs_low_rearm = false;
            }
            return;
        }
        if value <= TRIGGER_RELEASE {
            self.zero_grace = 0.0;
            self.needs_low_rearm = false;
            if self.pressed {
                self.pressed = false;
                *just_released = true;
                self.rearm_left = TRIGGER_REARM_SECS;
            }
            return;
        }
        // Any reading above the release threshold contradicts a pending `0.0` spike.
        self.zero_grace = 0.0;
        if value >= TRIGGER_PRESS
            && !self.pressed
            && !self.needs_low_rearm
            && self.rearm_left <= 0.0
        {
            self.pressed = true;
            *just_pressed = true;
        }
    }
}

#[derive(Resource, Default)]
struct TriggerFilter {
    pads: HashMap<Entity, [TriggerState; 2]>,
}

impl TriggerFilter {
    fn slot(button: GamepadButton) -> Option<usize> {
        match button {
            GamepadButton::LeftTrigger2 => Some(0),
            GamepadButton::RightTrigger2 => Some(1),
            _ => None,
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<AimSource>()
        .init_resource::<InputDevice>()
        .init_resource::<Pointer>()
        .init_resource::<ActivePad>()
        .init_resource::<TriggerFilter>()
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
    mut device: ResMut<InputDevice>,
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
        device.set_if_neq(InputDevice::Kbm);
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
    real_time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    pads: Query<&Gamepad>,
    mut raw_buttons: MessageReader<RawGamepadButtonChangedEvent>,
    mut triggers: ResMut<TriggerFilter>,
    active: Res<ActivePad>,
    pointer: Res<Pointer>,
    session: Res<Session>,
    modal: ModalOpen,
    mut source: ResMut<AimSource>,
    mut device: ResMut<InputDevice>,
    mut intent: ResMut<Intent>,
) {
    let dt = real_time.delta_secs();
    let mut trigger_edges = HashMap::<Entity, ([bool; 2], [bool; 2])>::new();
    for (&id, states) in &mut triggers.pads {
        let mut released = [false; 2];
        for (slot, state) in states.iter_mut().enumerate() {
            released[slot] |= state.tick(dt);
        }
        if released != [false; 2] {
            trigger_edges.insert(id, ([false; 2], released));
        }
    }
    for event in raw_buttons.read() {
        let Some(slot) = TriggerFilter::slot(event.button) else {
            continue;
        };
        let state = &mut triggers.pads.entry(event.gamepad).or_default()[slot];
        let (pressed, released) = trigger_edges.entry(event.gamepad).or_default();
        state.feed(event.value, &mut pressed[slot], &mut released[slot]);
    }

    let mut pad_move = Vec2::ZERO;
    let mut pad_aim = Vec2::ZERO;
    let (mut fire, mut dash, mut held, mut released, mut cycle) = (false, false, false, false, 0i8);
    if let Some(id) = active.0
        && let Ok(pad) = pads.get(id)
    {
        pad_move = stick(pad.left_stick());
        pad_aim = stick(pad.right_stick());
        dash = pad.just_pressed(GamepadButton::South);
        if pad.just_pressed(GamepadButton::RightTrigger) {
            cycle += 1;
        }
        if pad.just_pressed(GamepadButton::LeftTrigger) {
            cycle -= 1;
        }
        let edges = trigger_edges.get(&id).copied().unwrap_or_default();
        let states = triggers.pads.get(&id);
        if let Some([lt, rt]) = states {
            fire = if rt.saw_raw {
                edges.0[1]
            } else {
                pad.just_pressed(GamepadButton::RightTrigger2)
            };
            if lt.saw_raw {
                held = lt.pressed;
                released = edges.1[0];
            } else {
                held = pad.pressed(GamepadButton::LeftTrigger2);
                released = pad.just_released(GamepadButton::LeftTrigger2);
            }
        } else {
            fire = pad.just_pressed(GamepadButton::RightTrigger2);
            held = pad.pressed(GamepadButton::LeftTrigger2);
            released = pad.just_released(GamepadButton::LeftTrigger2);
        }
    }
    let pad_button = fire || dash || held || cycle != 0;

    let axis = |negative: KeyCode, positive: KeyCode| {
        f32::from(keys.pressed(positive)) - f32::from(keys.pressed(negative))
    };
    let key_move = Vec2::new(
        axis(KeyCode::KeyA, KeyCode::KeyD),
        axis(KeyCode::KeyW, KeyCode::KeyS),
    )
    .normalize_or_zero();

    let any_pad_button = pads
        .iter()
        .any(|p| p.digital().get_just_pressed().next().is_some());
    let any_kbm_button =
        keys.get_just_pressed().next().is_some() || mouse.get_just_pressed().next().is_some();

    if !modal.any() {
        if pad_aim != Vec2::ZERO || pad_move.length() > CLAIMING_MOVE || pad_button {
            source.set_if_neq(AimSource::Gamepad);
        } else if mouse.any_just_pressed([MouseButton::Left, MouseButton::Right]) {
            source.set_if_neq(AimSource::Mouse);
        }
    }

    if keys.just_pressed(KeyCode::KeyE) {
        cycle += 1;
    }
    if keys.just_pressed(KeyCode::KeyQ) {
        cycle -= 1;
    }
    let mut scrolled = false;
    for scroll in wheel.read() {
        if scroll.y < 0.0 {
            cycle += 1;
            scrolled = true;
        } else if scroll.y > 0.0 {
            cycle -= 1;
            scrolled = true;
        }
    }

    if any_pad_button || pad_aim != Vec2::ZERO || pad_move.length() > CLAIMING_MOVE || pad_button {
        device.set_if_neq(InputDevice::Gamepad);
    } else if any_kbm_button || scrolled {
        device.set_if_neq(InputDevice::Kbm);
    }
    if modal.any() {
        intent.0 = default();
        return;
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
    if cycle != 0 {
        input.cycle = cycle.clamp(-1, 1);
    }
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

/// The arrow is only up for someone on mouse and keyboard: in any menu, or while aiming with it.
fn cursor_visibility(
    device: Res<InputDevice>,
    source: Res<AimSource>,
    modal: ModalOpen,
    mut cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    let want = *device == InputDevice::Kbm && (modal.any() || *source == AimSource::Mouse);
    if let Ok(mut cursor) = cursor.single_mut()
        && cursor.visible != want
    {
        cursor.visible = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::arena::Arena;
    use sim::game::Game;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_message::<MouseWheel>()
            .init_resource::<AimSource>()
            .init_resource::<InputDevice>()
            .init_resource::<Pointer>()
            .init_resource::<ActivePad>()
            .init_resource::<TriggerFilter>()
            .init_resource::<Intent>()
            .init_resource::<Paused>()
            .init_resource::<LoadoutOpen>()
            .init_resource::<Panel>()
            .add_message::<RawGamepadButtonChangedEvent>()
            .insert_resource(Session::around(Game::new(Arena::default(), Vec2::ZERO)))
            .add_systems(Update, (follow_pad, gather).chain());
        app
    }

    fn advance(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_secs_f32(secs));
    }

    fn raw_trigger(app: &mut App, id: Entity, button: GamepadButton, values: &[f32]) {
        for &value in values {
            app.world_mut().write_message(RawGamepadButtonChangedEvent {
                gamepad: id,
                button,
                value,
            });
        }
    }

    #[test]
    fn dual_stage_trigger_release_does_not_fire_twice() {
        let mut app = app();
        let id = app.world_mut().spawn(Gamepad::default()).id();
        let mut shots = 0;

        // Pull past press threshold and into the full-pull click.
        advance(&mut app, 0.01);
        raw_trigger(
            &mut app,
            id,
            GamepadButton::RightTrigger2,
            &[0.12, 0.28, 0.46, 0.88, 1.0],
        );
        app.update();
        shots += usize::from(app.world().resource::<Intent>().0.fire);
        app.world_mut().resource_mut::<Intent>().0.fire = false;

        // Stage-2 click emits `0.0` while the analog axis is still high on release.
        advance(&mut app, 0.01);
        raw_trigger(&mut app, id, GamepadButton::RightTrigger2, &[0.0]);
        app.update();
        shots += usize::from(app.world().resource::<Intent>().0.fire);
        app.world_mut().resource_mut::<Intent>().0.fire = false;

        advance(&mut app, 0.01);
        raw_trigger(
            &mut app,
            id,
            GamepadButton::RightTrigger2,
            &[0.84, 0.55, 0.24, 0.12, 0.0],
        );
        app.update();
        shots += usize::from(app.world().resource::<Intent>().0.fire);
        app.world_mut().resource_mut::<Intent>().0.fire = false;

        assert_eq!(shots, 1, "one pull and release must fire exactly once");

        // A second deliberate pull fires cleanly once re-armed.
        advance(&mut app, 0.10);
        raw_trigger(&mut app, id, GamepadButton::RightTrigger2, &[0.10, 0.45]);
        app.update();
        assert!(app.world().resource::<Intent>().0.fire);
    }

    #[test]
    fn paused_dual_stage_release_stays_disarmed_until_low() {
        let mut app = app();
        let id = app.world_mut().spawn(Gamepad::default()).id();

        advance(&mut app, 0.01);
        raw_trigger(
            &mut app,
            id,
            GamepadButton::RightTrigger2,
            &[0.15, 0.48, 1.0],
        );
        app.update();
        assert!(app.world().resource::<Intent>().0.fire);
        app.world_mut().resource_mut::<Intent>().0.fire = false;

        // Unclick and pause longer than the grace window before moving the analog lever.
        advance(&mut app, 0.01);
        raw_trigger(&mut app, id, GamepadButton::RightTrigger2, &[0.0]);
        app.update();
        app.world_mut().resource_mut::<Intent>().0.fire = false;

        advance(&mut app, 0.12);
        app.update();
        assert!(!app.world().resource::<Intent>().0.fire);

        advance(&mut app, 0.05);
        raw_trigger(&mut app, id, GamepadButton::RightTrigger2, &[0.84, 0.60]);
        app.update();
        assert!(!app.world().resource::<Intent>().0.fire);

        // Passing back through low re-arms for the next pull.
        advance(&mut app, 0.02);
        raw_trigger(&mut app, id, GamepadButton::RightTrigger2, &[0.10, 0.0]);
        app.update();
        advance(&mut app, 0.10);
        raw_trigger(&mut app, id, GamepadButton::RightTrigger2, &[0.10, 0.44]);
        app.update();
        assert!(app.world().resource::<Intent>().0.fire);
    }

    #[test]
    fn trigger_wobble_and_bounce_do_not_double_fire() {
        let mut app = app();
        let id = app.world_mut().spawn(Gamepad::default()).id();

        advance(&mut app, 0.01);
        raw_trigger(&mut app, id, GamepadButton::RightTrigger2, &[0.10, 0.42]);
        app.update();
        assert!(app.world().resource::<Intent>().0.fire);
        app.world_mut().resource_mut::<Intent>().0.fire = false;

        // Chatter between press and release thresholds stays pressed.
        advance(&mut app, 0.02);
        raw_trigger(
            &mut app,
            id,
            GamepadButton::RightTrigger2,
            &[0.25, 0.44, 0.22, 0.45],
        );
        app.update();
        assert!(!app.world().resource::<Intent>().0.fire);

        // Quick release rebound within the re-arm window is ignored.
        advance(&mut app, 0.02);
        raw_trigger(&mut app, id, GamepadButton::RightTrigger2, &[0.10, 0.44]);
        app.update();
        assert!(!app.world().resource::<Intent>().0.fire);
    }

    #[test]
    fn dual_stage_left_trigger_does_not_recall_early() {
        let mut app = app();
        let id = app.world_mut().spawn(Gamepad::default()).id();

        advance(&mut app, 0.01);
        raw_trigger(
            &mut app,
            id,
            GamepadButton::LeftTrigger2,
            &[0.10, 0.50, 1.0],
        );
        app.update();
        assert!(app.world().resource::<Intent>().0.recall_held);
        assert!(!app.world().resource::<Intent>().0.recall_released);

        advance(&mut app, 0.01);
        raw_trigger(&mut app, id, GamepadButton::LeftTrigger2, &[0.0]);
        app.update();
        assert!(app.world().resource::<Intent>().0.recall_held);
        assert!(!app.world().resource::<Intent>().0.recall_released);

        advance(&mut app, 0.01);
        raw_trigger(&mut app, id, GamepadButton::LeftTrigger2, &[0.85]);
        app.update();
        assert!(app.world().resource::<Intent>().0.recall_held);
        assert!(!app.world().resource::<Intent>().0.recall_released);

        advance(&mut app, 0.02);
        raw_trigger(&mut app, id, GamepadButton::LeftTrigger2, &[0.12, 0.0]);
        app.update();
        assert!(!app.world().resource::<Intent>().0.recall_held);
        assert!(app.world().resource::<Intent>().0.recall_released);
    }

    #[test]
    fn digital_only_trigger_presses_and_releases_immediately() {
        let mut app = app();
        let id = app.world_mut().spawn(Gamepad::default()).id();

        advance(&mut app, 0.01);
        raw_trigger(&mut app, id, GamepadButton::LeftTrigger2, &[1.0]);
        app.update();
        assert!(app.world().resource::<Intent>().0.recall_held);

        advance(&mut app, 0.01);
        raw_trigger(&mut app, id, GamepadButton::LeftTrigger2, &[0.0]);
        app.update();
        assert!(!app.world().resource::<Intent>().0.recall_held);
        assert!(app.world().resource::<Intent>().0.recall_released);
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
    fn bumpers_and_qe_cycle_primed_shell() {
        let mut app = app();
        let mut pad = Gamepad::default();
        pad.digital_mut().press(GamepadButton::RightTrigger);
        let id = app.world_mut().spawn(pad).id();
        app.update();
        assert_eq!(app.world().resource::<Intent>().0.cycle, 1);

        app.world_mut()
            .entity_mut(id)
            .get_mut::<Gamepad>()
            .unwrap()
            .digital_mut()
            .clear();
        app.world_mut().resource_mut::<Intent>().0.cycle = 0;
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyQ);
        app.update();
        assert_eq!(app.world().resource::<Intent>().0.cycle, -1);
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

    #[test]
    fn input_device_tracks_last_active_gamepad_or_kbm_button() {
        let mut app = app();
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        assert_eq!(*app.world().resource::<InputDevice>(), InputDevice::Kbm);

        // Any gamepad button (even menu/DPad) switches prompts to Gamepad.
        app.world_mut()
            .get_mut::<Gamepad>(pad)
            .unwrap()
            .digital_mut()
            .press(GamepadButton::DPadDown);
        app.update();
        assert_eq!(*app.world().resource::<InputDevice>(), InputDevice::Gamepad);

        // Release pad and tap a keyboard key -> switches back to Kbm.
        app.world_mut()
            .get_mut::<Gamepad>(pad)
            .unwrap()
            .digital_mut()
            .clear();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyE);
        app.update();
        assert_eq!(*app.world().resource::<InputDevice>(), InputDevice::Kbm);
    }

    #[test]
    fn menus_show_the_cursor_only_on_mouse_and_keyboard() {
        let mut app = App::new();
        app.init_resource::<AimSource>()
            .init_resource::<InputDevice>()
            .init_resource::<Paused>()
            .init_resource::<LoadoutOpen>()
            .init_resource::<Panel>()
            .add_systems(Update, cursor_visibility);
        let window = app
            .world_mut()
            .spawn((PrimaryWindow, CursorOptions::default()))
            .id();
        let visible = |app: &mut App| {
            app.update();
            app.world().get::<CursorOptions>(window).unwrap().visible
        };
        for panel in [Panel::None, Panel::Board, Panel::Seals, Panel::Achievements] {
            *app.world_mut().resource_mut::<Panel>() = panel;
            app.world_mut().resource_mut::<Paused>().0 = panel == Panel::None;
            *app.world_mut().resource_mut::<InputDevice>() = InputDevice::Gamepad;
            assert!(!visible(&mut app), "{panel:?} on a pad");
            *app.world_mut().resource_mut::<InputDevice>() = InputDevice::Kbm;
            assert!(visible(&mut app), "{panel:?} on a mouse");
        }
    }

    #[test]
    fn modal_overlays_capture_input_and_clear_intent() {
        let mut app = app();
        // Press movement, dash, and cycle while each modal overlay is active.
        for kind in 0..5 {
            app.world_mut().resource_mut::<Paused>().0 = kind == 0;
            app.world_mut().resource_mut::<LoadoutOpen>().0 = kind == 1;
            *app.world_mut().resource_mut::<Panel>() = match kind {
                2 => Panel::Board,
                3 => Panel::Seals,
                4 => Panel::Achievements,
                _ => Panel::None,
            };
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::KeyW);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Space);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::KeyE);
            app.update();
            let input = app.world().resource::<Intent>().0;
            assert_eq!(input.move_dir, Vec2::ZERO, "modal {kind} leaked move");
            assert!(!input.dash && !input.fire && input.cycle == 0);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .clear();
        }
    }
}
