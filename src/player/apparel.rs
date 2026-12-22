//! Accessories follow the same pivots as the coat and runners.
use super::{Armillary, PlayerView, hands, headrest};
use crate::mesh::{Model, profile};
use crate::profiles::ProfileStore;
use crate::style::Style;
use crate::wardrobe::{Outfit, Piece, StagedOutfit};
use bevy::prelude::*;

#[derive(Component)]
pub(super) struct Apparel;

pub(super) fn dress(
    mut commands: Commands,
    profiles: Res<ProfileStore>,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    torso: Single<Entity, With<hands::Rig>>,
    feet: Single<Entity, With<PlayerView>>,
    worn: Query<Entity, With<Apparel>>,
    mut ring: Single<&mut Visibility, With<Armillary>>,
    staged: Option<Res<StagedOutfit>>,
    mut last: Local<Outfit>,
) {
    let outfit = staged.map_or_else(|| profiles.active().outfit, |s| s.0);
    if outfit == *last {
        return;
    }
    *last = outfit;
    for entity in &worn {
        commands.entity(entity).despawn();
    }
    let [hat, mantle, runners] = outfit.0;
    ring.set_if_neq(if hat == Piece::Plain {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    let mut upper = Model::default();
    let mut lower = Model::default();
    let mut worn_on_head = Model::default();
    head(&mut worn_on_head, &style, hat);
    upper.merge(worn_on_head, headrest());
    for side in [-1.0_f32, 1.] {
        // The pieces were cut for a broader figure, so bring each in to its limb.
        let (mut guard, mut skate) = (Model::default(), Model::default());
        shoulders(&mut guard, &style, mantle, side);
        skates(&mut skate, &style, runners, side);
        upper.merge(
            guard,
            Transform::from_xyz(side * 0.03, 0.16, 0.0).with_scale(vec3(0.76, 0.84, 0.84)),
        );
        lower.merge(
            skate,
            Transform::from_xyz(side * 0.015, 0.0, 0.0).with_scale(vec3(0.68, 0.95, 0.98)),
        );
    }
    for (parent, model) in [(*torso, upper), (*feet, lower)] {
        for (paint, mesh) in model.0 {
            commands.spawn((
                Apparel,
                ChildOf(parent),
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(paint),
            ));
        }
    }
}

fn head(p: &mut Model, s: &Style, item: Piece) {
    match item {
        Piece::Sunhat => {
            p.stack(
                &s.timber,
                12,
                &[(1.58, 0.73), (1.63, 0.76), (1.79, 0.38), (2.04, 0.05)],
            );
            p.stack(&s.brass, 12, &[(1.61, 0.77), (1.65, 0.76)]);
            p.stack(&s.cloth, 12, &[(1.75, 0.50), (1.82, 0.37)]);
        }
        Piece::Antlers => {
            for side in [-1.0_f32, 1.] {
                let at = |x, y, z| vec3(x * side, y, z);
                let fork = at(0.54, 1.91, 0.14);
                p.strut(
                    &s.brass,
                    at(0.22, 1.49, 0.),
                    at(0.39, 1.68, 0.08),
                    0.14,
                    0.11,
                );
                p.strut(&s.bone, at(0.37, 1.65, 0.07), fork, 0.105, 0.07);
                p.strut(&s.bone, fork, at(0.49, 2.24, 0.25), 0.075, 0.);
                p.strut(&s.bone, fork, at(0.8, 2.08, 0.06), 0.065, 0.);
                p.strut(&s.bone, at(0.43, 1.75, 0.1), at(0.36, 2., -0.09), 0.055, 0.);
            }
        }
        Piece::Crown => {
            p.stack(&s.brass, 10, &[(1.58, 0.38), (1.72, 0.42)]);
            for i in 0..10 {
                let a = i as f32 * std::f32::consts::TAU / 10.;
                let ray = vec3(a.sin(), 0., -a.cos());
                let h = if i % 2 == 0 { 2.16 } else { 1.97 };
                p.strut(
                    &s.brass,
                    ray * 0.32 + Vec3::Y * 1.68,
                    ray * 0.52 + Vec3::Y * h,
                    0.13,
                    0.,
                );
            }
            p.add(
                &s.recall,
                profile(4, &[(-0.15, 0.), (0., 0.105), (0.15, 0.)]),
                vec3(0., 1.72, -0.41),
            );
        }
        _ => {}
    }
}

fn shoulders(p: &mut Model, s: &Style, item: Piece, side: f32) {
    let at = |x, y, z| vec3(x * side, y, z);
    match item {
        Piece::Guards => {
            let pivot = at(0.42, 0.97, 0.04);
            p.add(
                &s.slate,
                profile(8, &[(-0.16, 0.25), (0., 0.3), (0.2, 0.13)]),
                pivot,
            );
            p.add(
                &s.brass,
                profile(8, &[(-0.06, 0.3), (0., 0.32), (0.04, 0.28)]),
                pivot,
            );
            p.add(
                &s.pale,
                profile(8, &[(0.04, 0.28), (0.18, 0.19), (0.22, 0.08)]),
                pivot,
            );
        }
        Piece::Wings => {
            p.strut(
                &s.brass,
                at(0.18, 0.77, 0.19),
                at(0.68, 1.26, 0.4),
                0.16,
                0.08,
            );
            for i in 0..4 {
                let t = i as f32;
                p.strut(
                    &s.linen,
                    at(0.3, 0.82 + t * 0.065, 0.26),
                    at(0.83 + t * 0.08, 0.65 + t * 0.35, 0.77 - t * 0.08),
                    0.16,
                    0.,
                );
            }
        }
        Piece::Spines => {
            for i in 0..3 {
                let t = i as f32;
                let root = at(0.32, 0.96, 0.15);
                let joint = at(0.47 + t * 0.1, 1.26 - t * 0.1, 0.25);
                p.strut(&s.ink, root, joint, 0.13, 0.145);
                p.strut(
                    &s.mirror,
                    joint,
                    at(0.58 + t * 0.23, 1.68 - t * 0.3, 0.42),
                    0.145,
                    0.,
                );
            }
        }
        _ => {}
    }
}

fn skates(p: &mut Model, s: &Style, item: Piece, side: f32) {
    let at = |x, y, z| vec3(x * side, y, z);
    match item {
        Piece::Blades => {
            p.strut(
                &s.brass,
                at(0.14, 0.11, 0.78),
                at(0.34, 0.11, -0.76),
                0.065,
                0.075,
            );
            p.strut(
                &s.pale,
                at(0.34, 0.11, -0.76),
                at(0.37, 0.32, -0.97),
                0.08,
                0.,
            );
        }
        Piece::Talons => {
            p.add(
                &s.clay,
                profile(6, &[(0.12, 0.23), (0.28, 0.17), (0.35, 0.06)]),
                at(0.31, 0., -0.41),
            );
            for i in -1..=1 {
                let d = i as f32;
                p.strut(
                    &s.bone,
                    at(0.31 + d * 0.1, 0.2, -0.47),
                    at(0.34 + d * 0.19, 0.09, -0.94 + d.abs() * 0.16),
                    0.085,
                    0.,
                );
            }
        }
        Piece::Fins => {
            for i in 0..3 {
                let t = i as f32;
                p.strut(
                    &s.brass,
                    at(0.3, 0.17, 0.04),
                    at(0.62, 0.34 + t * 0.17, 0.85 - t * 0.23),
                    0.1,
                    0.,
                );
            }
        }
        _ => {}
    }
}
