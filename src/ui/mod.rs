//! Placeholder pause overlay: freeze, resume or quit. The full menu arrives in Phase 6.

use bevy::prelude::*;

use crate::session::Intent;

#[derive(Resource, Default)]
pub struct Paused(pub bool);

#[derive(Component)]
struct Overlay;

pub fn plugin(app: &mut App) {
    app.init_resource::<Paused>()
        .add_systems(Update, (toggle, quit).chain());
}

fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut paused: ResMut<Paused>,
    mut time: ResMut<Time<Virtual>>,
    mut intent: ResMut<Intent>,
    mut commands: Commands,
    overlay: Query<Entity, With<Overlay>>,
) {
    let pressed = keys.just_pressed(KeyCode::Escape)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::Start));
    // Nothing pressed while paused may leak into the game.
    if paused.0 || pressed {
        intent.0 = default();
    }
    if !pressed {
        return;
    }
    paused.0 = !paused.0;
    if !paused.0 {
        time.unpause();
        for entity in &overlay {
            commands.entity(entity).despawn();
        }
        return;
    }
    time.pause();
    commands.spawn((
        Overlay,
        Node {
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba_u8(0x1E, 0x1B, 0x2E, 0xB0)),
        children![(
            Text::new("Paused\n\nStart / Esc   resume\nView / Q   quit"),
            TextFont {
                font_size: FontSize::Px(28.0),
                ..default()
            },
            TextColor(Color::srgb_u8(0xFA, 0xF7, 0xF0)),
        )],
    ));
}

fn quit(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    paused: Res<Paused>,
    mut exit: MessageWriter<AppExit>,
) {
    let asked = keys.just_pressed(KeyCode::KeyQ)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::Select));
    if paused.0 && asked {
        exit.write(AppExit::Success);
    }
}
