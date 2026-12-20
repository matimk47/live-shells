//! Minimal trick pop-up callouts (under top-center combo meter) and achievement / Hub-repair
//! unlock notifications (a brass-faced slab that slides in at the bottom right).

use bevy::prelude::*;
use bevy::text::LetterSpacing;

use super::kit::{Art, GEM_GOLD, Slab};
use crate::session::{RunPhase, Session};
use crate::tricks::TrickFeed;
use crate::ui::{Paused, TEXT_BRASS, TEXT_IVORY, UiFonts};

#[derive(Component)]
struct TrickStack;

#[derive(Component)]
struct TrickRow(usize);

#[derive(Component)]
struct TrickLabel(usize);

#[derive(Component)]
struct TrickBonus(usize);

#[derive(Component)]
struct UnlockCard;

#[derive(Component)]
struct UnlockTitle;

#[derive(Component)]
struct UnlockSub;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_trick_and_unlock_ui)
        .add_systems(Update, (sync_trick_ui, sync_unlock_ui));
}

fn spawn_trick_and_unlock_ui(mut commands: Commands, fonts: Res<UiFonts>, mut art: Art) {
    // 2 compact stacked callouts under the top-center combo meter.
    let stack = commands
        .spawn((
            TrickStack,
            GlobalZIndex(3),
            Node {
                position_type: PositionType::Absolute,
                top: px(58),
                left: percent(0),
                width: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(3),
                ..default()
            },
            Visibility::Hidden,
        ))
        .id();

    for i in 0..2 {
        let row = commands
            .spawn((
                TrickRow(i),
                Node {
                    align_items: AlignItems::Center,
                    column_gap: px(7),
                    ..default()
                },
                Visibility::Hidden,
            ))
            .id();
        let label = commands
            .spawn((
                TrickLabel(i),
                Text::new(""),
                TextFont {
                    font: fonts.display.clone().into(),
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                LetterSpacing::Px(1.5),
                TextColor(TEXT_IVORY),
                TextShadow {
                    offset: Vec2::new(0.0, 2.0),
                    color: Color::srgba_u8(0x17, 0x0D, 0x26, 0xCC),
                },
            ))
            .id();
        let bonus = commands
            .spawn((
                TrickBonus(i),
                Text::new(""),
                TextFont {
                    font: fonts.ui.clone().into(),
                    font_size: FontSize::Px(11.5),
                    ..default()
                },
                LetterSpacing::Px(1.2),
                TextColor(TEXT_BRASS),
                TextShadow {
                    offset: Vec2::new(0.0, 1.5),
                    color: Color::srgba_u8(0x17, 0x0D, 0x26, 0xCC),
                },
            ))
            .id();
        commands.entity(row).add_children(&[label, bonus]);
        commands.entity(stack).add_child(row);
    }

    // The unlock slab, faced in brass with a gem set in it.
    let card = commands
        .spawn((
            UnlockCard,
            GlobalZIndex(4),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(22),
                right: px(24),
                align_items: AlignItems::Center,
                column_gap: px(12),
                padding: Slab::Earned.pad(18.0, 8.0),
                ..default()
            },
            art.slab(Slab::Earned),
            UiTransform::IDENTITY,
            Visibility::Hidden,
        ))
        .id();
    let gem = art.gem(&mut commands, GEM_GOLD, 22.0);
    let words = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(2),
            ..default()
        })
        .id();
    let title = commands
        .spawn((
            UnlockTitle,
            Text::new(""),
            TextFont {
                font: fonts.display.clone().into(),
                font_size: FontSize::Px(16.0),
                ..default()
            },
            LetterSpacing::Px(1.0),
            TextColor(TEXT_IVORY),
        ))
        .id();
    let sub = commands
        .spawn((
            UnlockSub,
            Text::new(""),
            TextFont {
                font: fonts.ui.clone().into(),
                font_size: FontSize::Px(11.5),
                ..default()
            },
            TextColor(TEXT_BRASS),
        ))
        .id();
    commands.entity(words).add_children(&[title, sub]);
    commands.entity(card).add_children(&[gem, words]);
}

#[allow(clippy::type_complexity)]
fn sync_trick_ui(
    paused: Res<Paused>,
    session: Res<Session>,
    feed: Res<TrickFeed>,
    mut stack: Single<&mut Visibility, With<TrickStack>>,
    mut rows: Query<(&TrickRow, &mut Visibility), Without<TrickStack>>,
    mut labels: Query<(&TrickLabel, &mut Text, &mut TextColor), Without<TrickBonus>>,
    mut bonuses: Query<(&TrickBonus, &mut Text, &mut TextColor), Without<TrickLabel>>,
) {
    let hide = paused.0 || session.in_hub() || session.run.phase != RunPhase::Playing;
    if hide || feed.tricks.is_empty() {
        **stack = Visibility::Hidden;
        for (_, mut vis) in &mut rows {
            *vis = Visibility::Hidden;
        }
        return;
    }
    **stack = Visibility::Visible;

    for (row, mut vis) in &mut rows {
        *vis = if row.0 < feed.tricks.len() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for (lbl, mut text, mut color) in &mut labels {
        let Some(t) = feed.tricks.get(lbl.0) else {
            continue;
        };
        let alpha = toast_alpha(t.age, t.ttl, 0.14, 0.35);
        let name = t.kind.label();
        if text.0 != name {
            text.0 = name.into();
        }
        color.0 = t.kind.accent().with_alpha(alpha);
    }
    for (bns, mut text, mut color) in &mut bonuses {
        let Some(t) = feed.tricks.get(bns.0) else {
            continue;
        };
        let alpha = toast_alpha(t.age, t.ttl, 0.14, 0.35);
        let bonus = t.kind.bonus_text();
        if text.0 != bonus {
            text.0 = bonus.into();
        }
        color.0 = TEXT_IVORY.with_alpha(alpha * 0.85);
    }
}

#[allow(clippy::type_complexity)]
fn sync_unlock_ui(
    paused: Res<Paused>,
    session: Res<Session>,
    feed: Res<TrickFeed>,
    mut card: Single<(&mut Visibility, &mut UiTransform), With<UnlockCard>>,
    mut title: Single<&mut Text, With<UnlockTitle>>,
    mut sub: Single<&mut Text, (With<UnlockSub>, Without<UnlockTitle>)>,
) {
    let hide = paused.0 || session.run.phase != RunPhase::Playing;
    let Some(toast) = (!hide).then_some(feed.current_unlock.as_ref()).flatten() else {
        *card.0 = Visibility::Hidden;
        return;
    };
    // It slides in from the edge and back out: a block of stone does not fade.
    let shown = toast_alpha(toast.age, toast.ttl, 0.25, 0.4);
    let out = (1.0 - shown) * (1.0 - shown);
    *card.0 = Visibility::Visible;
    card.1.translation = Val2::new(percent(out * 120.0), px(0));
    if title.0 != toast.title {
        title.0 = toast.title.clone();
    }
    if sub.0 != toast.subtitle {
        sub.0 = toast.subtitle.clone();
    }
}

fn toast_alpha(age: f32, ttl: f32, fade_in: f32, fade_out: f32) -> f32 {
    let left = (ttl - age).max(0.0);
    if age < fade_in {
        (age / fade_in).clamp(0.0, 1.0)
    } else if left < fade_out {
        (left / fade_out).clamp(0.0, 1.0)
    } else {
        1.0
    }
}
