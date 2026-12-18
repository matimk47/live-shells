//! Shared materials, painted from the region's palette and eased over when it changes.

use std::collections::HashMap;

use bevy::light::NotShadowCaster;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::render_resource::Face;
use sim::content::{Palette, RegionDefinition};

use crate::GameContent;
use crate::mesh::{hull, soft_disc};
use crate::session::Session;
use crate::shading::{Floor, Ground, GroundUniform, Surface, Toon};

/// Gold core of a supercharged shell.
const GOLD: &str = "#FFD166";
/// Outlines, eyes and pits: deep indigo, never pure black.
const INK: &str = "#1E1B2E";
const WOOD: &str = "#8A5A3B";
const GRASS: &str = "#8C9B55";
/// Share of a second a palette change takes to get most of the way.
const EASE: f32 = 3.0;
/// Bright edge on things that can be played with.
const EDGE: f32 = 0.4;
/// Width of the dark rim around them.
const OUTLINE: f32 = 0.045;

#[derive(Resource)]
pub struct Style {
    pub ground: Handle<Floor>,
    pub wall: Handle<Surface>,
    /// A second wall tone, so stacked blocks read apart.
    pub wall_alt: Handle<Surface>,
    pub wall_top: Handle<Surface>,
    /// The canyon floor outside the clearing.
    pub beyond: Handle<Surface>,
    /// Loose pale stones.
    pub pale: Handle<Surface>,
    pub grass: Handle<Surface>,
    pub player: Handle<Surface>,
    /// The skater's turquoise fittings.
    pub trim: Handle<Surface>,
    pub shell: Handle<Surface>,
    pub shell_next: Handle<Surface>,
    pub recall: Handle<Surface>,
    pub gold: Handle<Surface>,
    pub target: Handle<Surface>,
    pub flash: Handle<Surface>,
    /// Deep indigo for eyes, pits and pedestals.
    pub ink: Handle<Surface>,
    pub wood: Handle<Surface>,
    pub contact_shadow: Handle<StandardMaterial>,
    /// Drawn on a grown copy of a mesh with its front faces culled.
    pub outline: Handle<StandardMaterial>,
    /// Vertex-coloured and see-through: dust and ribbons.
    // Phase 3 handoff: `paint` and `glow` await the effects.
    #[allow(dead_code)]
    pub paint: Handle<StandardMaterial>,
    /// The same, adding light.
    #[allow(dead_code)]
    pub glow: Handle<StandardMaterial>,
    pub recall_color: Color,
    pub shell_color: Color,
    pub telegraph_color: Color,
    pub water_color: Color,
    pub accent_color: Color,
    pub dust_color: Color,
}

/// Everything a region says about colour and floor.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Swatch {
    ground: LinearRgba,
    wall: LinearRgba,
    wall_top: LinearRgba,
    shadow: LinearRgba,
    water: LinearRgba,
    accent: LinearRgba,
    player: LinearRgba,
    shell: LinearRgba,
    recall: LinearRgba,
    telegraph: LinearRgba,
    ripple: f32,
    cracks: f32,
}

impl Swatch {
    fn of(region: &RegionDefinition) -> Self {
        let Palette {
            ground,
            wall,
            wall_top,
            shadow,
            water,
            accent,
            player,
            shell,
            recall,
            telegraph,
        } = &region.palette;
        Self {
            ground: hex(ground),
            wall: hex(wall),
            wall_top: hex(wall_top),
            shadow: hex(shadow),
            water: hex(water.as_deref().unwrap_or(accent)),
            accent: hex(accent),
            player: hex(player),
            shell: hex(shell),
            recall: hex(recall),
            telegraph: hex(telegraph),
            ripple: region.environment.ripple,
            cracks: region.environment.cracks,
        }
    }

    /// Part of the way towards `goal`, arriving exactly once it is close.
    fn towards(self, goal: Self, t: f32) -> Self {
        let colour = |a: LinearRgba, b: LinearRgba| a.mix(&b, t);
        let number = |a: f32, b: f32| a + (b - a) * t;
        let next = Self {
            ground: colour(self.ground, goal.ground),
            wall: colour(self.wall, goal.wall),
            wall_top: colour(self.wall_top, goal.wall_top),
            shadow: colour(self.shadow, goal.shadow),
            water: colour(self.water, goal.water),
            accent: colour(self.accent, goal.accent),
            player: colour(self.player, goal.player),
            shell: colour(self.shell, goal.shell),
            recall: colour(self.recall, goal.recall),
            telegraph: colour(self.telegraph, goal.telegraph),
            ripple: number(self.ripple, goal.ripple),
            cracks: number(self.cracks, goal.cracks),
        };
        if next.gap(goal) < 0.002 { goal } else { next }
    }

    fn gap(self, other: Self) -> f32 {
        let colour = |a: LinearRgba, b: LinearRgba| {
            (a.red - b.red)
                .abs()
                .max((a.green - b.green).abs())
                .max((a.blue - b.blue).abs())
        };
        [
            colour(self.ground, other.ground),
            colour(self.wall, other.wall),
            colour(self.wall_top, other.wall_top),
            colour(self.shadow, other.shadow),
            colour(self.water, other.water),
            colour(self.accent, other.accent),
            colour(self.player, other.player),
            colour(self.shell, other.shell),
            colour(self.recall, other.recall),
            colour(self.telegraph, other.telegraph),
            (self.ripple - other.ripple).abs(),
            (self.cracks - other.cracks).abs(),
        ]
        .into_iter()
        .fold(0.0, f32::max)
    }

    /// What unlit sides are multiplied by: the shadow colour, lifted so shade stays readable.
    fn shade(self) -> Vec3 {
        let shadow = Srgba::from(self.shadow);
        (Vec3::new(shadow.red, shadow.green, shadow.blue) * 1.45).min(Vec3::ONE)
    }
}

/// Materials for colours that come from content files, made once each.
#[derive(Resource, Default)]
pub struct Tints {
    made: HashMap<([u8; 3], u8), Handle<Surface>>,
    shade: Vec3,
}

impl Tints {
    /// `glow` is emissive strength in tenths.
    pub fn get(
        &mut self,
        materials: &mut Assets<Surface>,
        rgb: [u8; 3],
        glow: u8,
    ) -> Handle<Surface> {
        let shade = self.shade;
        self.made
            .entry((rgb, glow))
            .or_insert_with(|| {
                let color = color(rgb).to_linear();
                materials.add(surface(color, f32::from(glow) / 10.0, shade, EDGE))
            })
            .clone()
    }
}

/// Gives the mesh shown by `part` a thin dark rim, as a child that follows it. Flat decals and
/// details too small to carry one are left alone.
pub fn outline(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    style: &Style,
    part: Entity,
    mesh: &Mesh,
) {
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let (low, high) = points
        .iter()
        .map(|&p| Vec3::from_array(p))
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), p| {
            (low.min(p), high.max(p))
        });
    let size = high - low;
    if size.min_element() < 0.08 || size.length() < 0.45 {
        return;
    }
    if let Some(grown) = hull(mesh, OUTLINE) {
        commands.entity(part).with_child((
            Mesh3d(meshes.add(grown)),
            MeshMaterial3d(style.outline.clone()),
            NotShadowCaster,
        ));
    }
}

pub fn color([r, g, b]: [u8; 3]) -> Color {
    Color::srgb_u8(r, g, b)
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Tints>()
        .add_systems(PreStartup, create)
        // Before anything in `Update` asks `Tints` for a material.
        .add_systems(PreUpdate, recolor);
}

fn hex(value: &str) -> LinearRgba {
    Srgba::hex(value)
        .unwrap_or_else(|e| {
            warn!("bad colour {value:?}: {e}");
            Srgba::rgb(1.0, 0.0, 1.0)
        })
        .into()
}

/// A matte, cel-shaded material. Things that glow also emit their own colour.
fn surface(color: LinearRgba, glow: f32, shade: Vec3, edge: f32) -> Surface {
    Surface {
        base: StandardMaterial {
            base_color: color.into(),
            emissive: LinearRgba::rgb(color.red * glow, color.green * glow, color.blue * glow),
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        },
        extension: Toon {
            shade: shade.extend(edge),
        },
    }
}

fn create(
    mut commands: Commands,
    mut surfaces: ResMut<Assets<Surface>>,
    mut floors: ResMut<Assets<Floor>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut new = || surfaces.add(Surface::default());
    let see_through = |mode| StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        alpha_mode: mode,
        cull_mode: None,
        ..default()
    };
    commands.insert_resource(Style {
        ground: floors.add(Floor {
            base: StandardMaterial::default(),
            extension: Ground {
                floor: GroundUniform::default(),
            },
        }),
        wall: new(),
        wall_alt: new(),
        wall_top: new(),
        beyond: new(),
        pale: new(),
        grass: new(),
        player: new(),
        trim: new(),
        shell: new(),
        shell_next: new(),
        recall: new(),
        gold: new(),
        target: new(),
        flash: new(),
        ink: new(),
        wood: new(),
        contact_shadow: materials.add(StandardMaterial {
            base_color_texture: Some(images.add(soft_disc())),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
        outline: materials.add(StandardMaterial {
            base_color: hex(INK).into(),
            unlit: true,
            cull_mode: Some(Face::Front),
            ..default()
        }),
        paint: materials.add(see_through(AlphaMode::Blend)),
        glow: materials.add(see_through(AlphaMode::Add)),
        recall_color: Color::WHITE,
        shell_color: Color::WHITE,
        telegraph_color: Color::WHITE,
        water_color: Color::WHITE,
        accent_color: Color::WHITE,
        dust_color: Color::WHITE,
    });
}

fn recolor(
    time: Res<Time<Real>>,
    session: Res<Session>,
    content: Res<GameContent>,
    mut style: ResMut<Style>,
    mut tints: ResMut<Tints>,
    mut surfaces: ResMut<Assets<Surface>>,
    mut floors: ResMut<Assets<Floor>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
    mut shown: Local<Option<Swatch>>,
) {
    let Some(region) = content.0.content.regions.get(session.region) else {
        return;
    };
    let goal = Swatch::of(region);
    if *shown == Some(goal) {
        return;
    }
    // The first region appears at once; later ones ease in.
    let now = shown.map_or(goal, |from| {
        from.towards(goal, 1.0 - (-EASE * time.delta_secs()).exp())
    });
    *shown = Some(now);

    let shade = now.shade();
    let mix = |a: LinearRgba, b: LinearRgba, t: f32| a.mix(&b, t);
    let dust = mix(now.ground, now.wall_top, 0.3);
    style.recall_color = now.recall.into();
    style.shell_color = now.shell.into();
    style.telegraph_color = now.telegraph.into();
    style.water_color = now.water.into();
    style.accent_color = now.accent.into();
    style.dust_color = dust.into();

    let style = &*style;
    let mut set = |handle: &Handle<Surface>, color: LinearRgba, glow: f32, edge: f32| {
        if let Some(mut slot) = surfaces.get_mut(handle) {
            *slot = surface(color, glow, shade, edge);
        }
    };
    set(&style.wall, now.wall, 0.0, 0.0);
    set(&style.wall_alt, mix(now.wall, now.shadow, 0.12), 0.0, 0.0);
    set(&style.wall_top, now.wall_top, 0.0, 0.0);
    set(&style.beyond, mix(now.wall, now.shadow, 0.3), 0.0, 0.0);
    set(&style.pale, mix(now.wall_top, now.ground, 0.55), 0.0, 0.0);
    set(&style.grass, mix(hex(GRASS), now.ground, 0.15), 0.0, 0.0);
    set(&style.player, now.player, 0.08, EDGE);
    set(&style.trim, now.shell, 0.35, EDGE);
    set(&style.shell, now.shell, 0.4, EDGE);
    set(&style.shell_next, now.shell, 1.0, EDGE);
    set(&style.recall, now.recall, 0.8, EDGE);
    set(&style.gold, hex(GOLD), 0.8, EDGE);
    set(&style.target, now.telegraph, 0.15, EDGE);
    set(&style.flash, LinearRgba::WHITE, 1.5, 0.0);
    set(&style.ink, hex(INK), 0.0, 0.0);
    set(&style.wood, hex(WOOD), 0.0, 0.0);

    tints.shade = shade;
    for handle in tints.made.values() {
        if let Some(mut material) = surfaces.get_mut(handle) {
            material.extension.shade = shade.extend(EDGE);
        }
    }
    if let Some(mut floor) = floors.get_mut(&style.ground) {
        floor.base.base_color = now.ground.into();
        let uniform = &mut floor.extension.floor;
        uniform.shade = shade.extend(0.0);
        uniform.water = now.water.to_vec4();
        uniform.marks.x = now.ripple;
        uniform.marks.y = now.cracks;
    }
    if let Some(mut material) = materials.get_mut(&style.contact_shadow) {
        material.base_color = Color::from(now.shadow).with_alpha(0.6);
    }
    commands.insert_resource(ClearColor(mix(now.wall, now.shadow, 0.3).into()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_palette_change_eases_over_and_then_settles() {
        let from = Swatch {
            ground: LinearRgba::rgb(1.0, 0.0, 0.0),
            ripple: 0.2,
            ..default()
        };
        let goal = Swatch {
            ground: LinearRgba::rgb(0.0, 0.0, 1.0),
            ripple: 0.8,
            ..default()
        };
        let mut now = from.towards(goal, 0.05);
        assert!(now.ground.red < 1.0 && now.ground.blue > 0.0 && now.ripple > 0.2);
        for _ in 0..200 {
            now = now.towards(goal, 0.05);
        }
        assert_eq!(now, goal);
    }
}
