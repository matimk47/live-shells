//! Names hung over the courtyard's doors and stations, and the iris that closes and opens as a
//! door is walked through.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::LetterSpacing;
use bevy::ui::{
    BackgroundGradient, ColorStop, RadialGradient, RadialGradientShape, UiPosition, UiSystems,
};
use bevy::window::PrimaryWindow;

use super::kit::{Art, Slab, SlabMaterial};
use crate::camera::PixelMode;
use crate::hub::{HubPlate, HubPlates};
use crate::session::{GATE_IN_SECS, GATE_OUT_SECS, RunPhase, Session, TransitionPhase};
use crate::ui::{LoadoutOpen, Panel, Paused, TEXT_BRASS, TEXT_IVORY, TEXT_MUTED, UiFonts};

/// Enough for every door and station at once.
const SLOTS: usize = 12;
/// The nearest plate within this distance of the skater also says more than the name.
const DETAIL_REACH: f32 = 8.0;
/// How far inside the screen's edges a door out of view is marked, in UI pixels.
const EDGE_SIDE: f32 = 80.0;
const EDGE_TOP: f32 = 40.0;
const EDGE_BOTTOM: f32 = 140.0;
const GEM_SIZE: f32 = 8.0;
/// The least room left between a plate and the side of the screen.
const EDGE_GAP: f32 = 8.0;
/// Plates closer than this are pushed apart, so that none hides another.
const CLEAR: Vec2 = Vec2::new(160.0, 28.0);
/// Seconds at the end of the walk into a door during which the iris closes.
const IRIS_CLOSE_SECS: f32 = 0.42;
const IRIS_DARK: Color = Color::srgb_u8(0x10, 0x0B, 0x1E);

#[derive(Component)]
struct Plate(usize);

#[derive(Component)]
struct PlateArrow(usize);

#[derive(Component)]
struct PlateTitle(usize);

#[derive(Component)]
struct PlateDetail(usize);

#[derive(Component)]
struct PlateGem(usize);

#[derive(Component)]
struct PlateLock(usize);

#[derive(Component)]
struct Iris;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, (spawn_plates, spawn_iris))
        // After the camera has moved, so the plates do not trail behind it.
        .add_systems(
            PostUpdate,
            (place_plates, draw_iris).before(UiSystems::Prepare),
        );
}

fn spawn_plates(mut commands: Commands, fonts: Res<UiFonts>, mut art: Art) {
    for i in 0..SLOTS {
        let root = commands
            .spawn((
                Plate(i),
                GlobalZIndex(1),
                Node {
                    position_type: PositionType::Absolute,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: Slab::Chip.pad(8.0, 1.0),
                    ..default()
                },
                UiTransform::from_translation(Val2::new(percent(-50), percent(-50))),
                art.slab(Slab::Chip),
                Visibility::Hidden,
            ))
            .id();
        let line = commands
            .spawn(Node {
                column_gap: px(5),
                align_items: AlignItems::Center,
                ..default()
            })
            .id();
        let arrow = commands
            .spawn((
                PlateArrow(i),
                Node::default(),
                UiTransform::IDENTITY,
                Text::new("›"),
                TextFont {
                    font: fonts.ui.clone().into(),
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(TEXT_IVORY),
            ))
            .id();
        // A gem of the door's own colour, or a padlock while it is shut.
        let gem = art.gem(&mut commands, TEXT_IVORY, GEM_SIZE);
        commands.entity(gem).insert(PlateGem(i));
        let lock = spawn_padlock(&mut commands);
        commands.entity(lock).insert(PlateLock(i));
        let title = commands
            .spawn((
                PlateTitle(i),
                Text::new(""),
                TextFont {
                    font: fonts.display.clone().into(),
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                LetterSpacing::Px(0.5),
                TextColor(TEXT_IVORY),
            ))
            .id();
        let detail = commands
            .spawn((
                PlateDetail(i),
                Node {
                    margin: UiRect::bottom(px(3)),
                    ..default()
                },
                Text::new(""),
                TextFont {
                    font: fonts.ui.clone().into(),
                    font_size: FontSize::Px(10.0),
                    ..default()
                },
                TextLayout::justify(Justify::Center),
                TextColor(TEXT_BRASS),
            ))
            .id();
        commands
            .entity(line)
            .add_children(&[arrow, gem, lock, title]);
        commands.entity(root).add_children(&[line, detail]);
    }
}

/// A shackle over a squat body.
fn spawn_padlock(commands: &mut Commands) -> Entity {
    let lock = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            ..default()
        })
        .id();
    let shackle = commands
        .spawn((
            Node {
                width: px(6),
                height: px(4),
                border: UiRect::new(px(1.5), px(1.5), px(1.5), px(0)),
                border_radius: BorderRadius::top(px(3)),
                ..default()
            },
            BorderColor::all(TEXT_MUTED),
        ))
        .id();
    let body = commands
        .spawn((
            Node {
                width: px(8),
                height: px(6),
                ..default()
            },
            BackgroundColor(TEXT_MUTED),
        ))
        .id();
    commands.entity(lock).add_children(&[shackle, body]);
    lock
}

/// Where one plate goes this frame.
struct Placed<'a> {
    plate: &'a HubPlate,
    at: Vec2,
    /// Which way the door lies, when it is out of view.
    towards: Option<Vec2>,
    near: bool,
}

/// Pushes overlapping plates down, keeping the order they had.
fn spread(placed: &mut [Placed]) {
    placed.sort_by(|a, b| a.at.y.total_cmp(&b.at.y));
    for i in 1..placed.len() {
        for j in 0..i {
            let gap = placed[i].at - placed[j].at;
            if gap.x.abs() < CLEAR.x && gap.y.abs() < CLEAR.y {
                placed[i].at.y = placed[j].at.y + CLEAR.y;
            }
        }
    }
}

/// The pieces inside each plate.
#[derive(SystemParam)]
struct PlateParts<'w, 's> {
    arrows: Query<
        'w,
        's,
        (
            &'static PlateArrow,
            &'static mut Node,
            &'static mut UiTransform,
            &'static mut TextColor,
        ),
        (
            Without<Plate>,
            Without<PlateTitle>,
            Without<PlateDetail>,
            Without<PlateGem>,
            Without<PlateLock>,
        ),
    >,
    titles: Query<
        'w,
        's,
        (
            &'static PlateTitle,
            &'static mut Text,
            &'static mut TextColor,
        ),
        (Without<PlateArrow>, Without<PlateDetail>),
    >,
    details: Query<
        'w,
        's,
        (&'static PlateDetail, &'static mut Node, &'static mut Text),
        (
            Without<Plate>,
            Without<PlateArrow>,
            Without<PlateTitle>,
            Without<PlateGem>,
            Without<PlateLock>,
        ),
    >,
    gems: Query<
        'w,
        's,
        (
            &'static PlateGem,
            &'static mut Node,
            &'static mut MaterialNode<SlabMaterial>,
        ),
        (
            Without<Plate>,
            Without<PlateArrow>,
            Without<PlateDetail>,
            Without<PlateLock>,
        ),
    >,
    locks: Query<
        'w,
        's,
        (&'static PlateLock, &'static mut Node),
        (
            Without<Plate>,
            Without<PlateArrow>,
            Without<PlateDetail>,
            Without<PlateGem>,
        ),
    >,
}

fn shown(on: bool) -> Display {
    if on { Display::Flex } else { Display::None }
}

#[allow(clippy::too_many_arguments)]
fn place_plates(
    session: Res<Session>,
    paused: Res<Paused>,
    loadout: Res<LoadoutOpen>,
    panel: Res<Panel>,
    names: Res<HubPlates>,
    camera: Single<(&Camera, &Transform), With<Camera3d>>,
    window: Query<&Window, With<PrimaryWindow>>,
    pixel: Res<PixelMode>,
    ui_scale: Res<UiScale>,
    mut art: Art,
    mut plates: Query<(&Plate, &ComputedNode, &mut Node, &mut Visibility)>,
    mut parts: PlateParts,
) {
    let show = session.in_hub()
        && session.run.phase == RunPhase::Playing
        && !matches!(session.run.transition, TransitionPhase::GateIn { .. })
        && !paused.0
        && !loadout.0
        && *panel == Panel::None;
    let mut placed: Vec<Placed> = Vec::new();
    let mut screen_width = f32::INFINITY;
    if show && let Ok(window) = window.single() {
        let (camera, transform) = *camera;
        let transform = GlobalTransform::from(*transform);
        let unit = ui_scale.0.max(0.01);
        let size = window.size();
        let screen = size / unit;
        screen_width = screen.x;
        let low = Vec2::new(EDGE_SIDE, EDGE_TOP);
        let high = (screen - Vec2::new(EDGE_SIDE, EDGE_BOTTOM)).max(low);
        let skater = session.game.player.pos;
        let mut nearest = (DETAIL_REACH, None);
        for plate in names.0.iter().take(SLOTS) {
            let Ok(viewport) = camera.world_to_viewport(&transform, plate.at) else {
                continue;
            };
            let at = pixel.to_window(viewport, size) / unit;
            let inside = at.cmpge(Vec2::ZERO).all() && at.cmple(screen).all();
            let held = at.clamp(low, high);
            if !inside && (!plate.pin || skater.x < crate::session::PRACTICE_HALL_X) {
                continue;
            }
            // Only a door that is really out of view gets an arrow.
            let towards = (!inside).then(|| (at - held).normalize_or(Vec2::NEG_Y));
            let away = Vec2::new(plate.at.x, plate.at.z).distance(skater);
            if inside && away < nearest.0 {
                nearest = (away, Some(placed.len()));
            }
            placed.push(Placed {
                plate,
                at: held,
                towards,
                near: false,
            });
        }
        if let Some(i) = nearest.1 {
            placed[i].near = true;
        }
    }
    spread(&mut placed);

    for (slot, computed, mut node, mut visibility) in &mut plates {
        let Some(p) = placed.get(slot.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        // A long name is drawn in from the side by as much as it needs to be read whole. The
        // width is last frame's, which only differs on the frame a slot changes name.
        let half = computed.size().x * computed.inverse_scale_factor() * 0.5 + EDGE_GAP;
        node.left = px(p.at.x.min(screen_width - half).max(half));
        node.top = px(p.at.y);
        visibility.set_if_neq(Visibility::Visible);
    }
    for (slot, mut node, mut turn, mut color) in &mut parts.arrows {
        let towards = placed.get(slot.0).and_then(|p| p.towards);
        node.display = shown(towards.is_some());
        if let (Some(dir), Some(p)) = (towards, placed.get(slot.0)) {
            // Screen Y runs down, so this angle is already clockwise.
            turn.rotation = Rot2::radians(dir.y.atan2(dir.x));
            color.0 = p.plate.accent;
        }
    }
    for (slot, mut node, mut material) in &mut parts.gems {
        let Some(p) = placed.get(slot.0) else {
            continue;
        };
        node.display = shown(!p.plate.locked);
        let wanted = art.gem_material(p.plate.accent.with_alpha(1.0), GEM_SIZE);
        if material.0 != wanted.0 {
            *material = wanted;
        }
    }
    for (slot, mut node) in &mut parts.locks {
        node.display = shown(placed.get(slot.0).is_some_and(|p| p.plate.locked));
    }
    for (slot, mut text, mut color) in &mut parts.titles {
        let Some(p) = placed.get(slot.0) else {
            continue;
        };
        if text.0 != p.plate.title {
            text.0.clone_from(&p.plate.title);
        }
        color.0 = if p.plate.locked {
            TEXT_MUTED
        } else {
            TEXT_IVORY
        };
    }
    for (slot, mut node, mut text) in &mut parts.details {
        let wanted = placed
            .get(slot.0)
            .filter(|p| p.near)
            .map_or("", |p| p.plate.detail.as_str());
        node.display = shown(!wanted.is_empty());
        if text.0 != wanted {
            text.0 = wanted.to_owned();
        }
    }
}

fn spawn_iris(mut commands: Commands) {
    commands.spawn((
        Iris,
        GlobalZIndex(16),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BackgroundGradient(Vec::new()),
        Visibility::Hidden,
    ));
}

/// How open the iris is, from 1 (out of the way) to 0 (shut).
fn aperture(transition: TransitionPhase) -> f32 {
    match transition {
        TransitionPhase::GateIn { timer } => {
            let t = ((timer - (GATE_IN_SECS - IRIS_CLOSE_SECS)) / IRIS_CLOSE_SECS).clamp(0.0, 1.0);
            (1.0 - t) * (1.0 - t)
        }
        TransitionPhase::GateOut { timer } => {
            let t = (timer / GATE_OUT_SECS).clamp(0.0, 1.0);
            t * t
        }
        _ => 1.0,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_iris(
    session: Res<Session>,
    camera: Single<(&Camera, &Transform), With<Camera3d>>,
    window: Query<&Window, With<PrimaryWindow>>,
    pixel: Res<PixelMode>,
    ui_scale: Res<UiScale>,
    mut iris: Single<(&mut BackgroundGradient, &mut Visibility), With<Iris>>,
) {
    let open = aperture(session.run.transition);
    let Ok(window) = window.single() else {
        return;
    };
    if open >= 1.0 {
        iris.1.set_if_neq(Visibility::Hidden);
        return;
    }
    let (camera, transform) = *camera;
    let unit = ui_scale.0.max(0.01);
    let size = window.size();
    let screen = size / unit;
    let skater = session.game.player.pos;
    let centre = camera
        .world_to_viewport(
            &GlobalTransform::from(*transform),
            Vec3::new(skater.x, 0.8, skater.y),
        )
        .map_or(screen * 0.5, |vp| pixel.to_window(vp, size) / unit)
        .clamp(Vec2::ZERO, screen);
    // Far enough to clear every corner from wherever the skater stands.
    let far = screen.length();
    let radius = far * open;
    let stops = if radius < 1.0 {
        vec![
            ColorStop::new(IRIS_DARK, px(0)),
            ColorStop::new(IRIS_DARK, px(far)),
        ]
    } else {
        let brass = TEXT_BRASS;
        // Bevy drops a segment of no width and fills what lies before the next one with its
        // colour, so the opening needs a segment of its own to stay clear.
        vec![
            ColorStop::new(Color::NONE, px(0)),
            ColorStop::new(Color::NONE, px(radius)),
            ColorStop::new(brass, px(radius)),
            ColorStop::new(brass, px(radius + 4.0)),
            ColorStop::new(IRIS_DARK, px(radius + 4.0)),
        ]
    };
    iris.0.0 = vec![
        RadialGradient::new(
            UiPosition::TOP_LEFT.at(px(centre.x), px(centre.y)),
            RadialGradientShape::Circle(px(far)),
            stops,
        )
        .into(),
    ];
    iris.1.set_if_neq(Visibility::Visible);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::GATE_SLIDE_SECS;

    #[test]
    fn the_iris_shuts_after_the_slide_and_opens_again() {
        let going = |timer| aperture(TransitionPhase::GateIn { timer });
        assert_eq!(going(GATE_SLIDE_SECS), 1.0);
        assert_eq!(going(GATE_IN_SECS), 0.0);
        assert_eq!(aperture(TransitionPhase::GateOut { timer: 0.0 }), 0.0);
        assert_eq!(
            aperture(TransitionPhase::GateOut {
                timer: GATE_OUT_SECS
            }),
            1.0
        );
        assert_eq!(aperture(TransitionPhase::None), 1.0);
    }

    #[test]
    fn plates_that_would_overlap_are_pushed_apart() {
        let plate = HubPlate {
            at: Vec3::ZERO,
            title: String::new(),
            detail: String::new(),
            accent: Color::WHITE,
            locked: false,
            pin: true,
        };
        let at = |x, y| Placed {
            plate: &plate,
            at: Vec2::new(x, y),
            towards: None,
            near: false,
        };
        let mut placed = [at(100.0, 100.0), at(120.0, 110.0), at(600.0, 100.0)];
        spread(&mut placed);
        for i in 0..3 {
            for j in 0..i {
                let gap = placed[i].at - placed[j].at;
                assert!(gap.x.abs() >= CLEAR.x || gap.y.abs() >= CLEAR.y);
            }
        }
    }
}
