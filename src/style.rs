//! Shared PBR materials, painted from the region's palette and eased over when it changes.
//! Architectural sunlit ruins aesthetic: matte travertine, deep slate, brushed brass, glossy
//! ceramic/opal shells and reflective mirror glass — no comic outlines or cartoon cel bands.

use std::collections::HashMap;

use bevy::prelude::*;
use sim::content::{Palette, RegionDefinition};

use crate::GameContent;
use crate::mesh::soft_disc;
use crate::session::Session;
use crate::shading::{Floor, Ground, GroundUniform, Surface};

/// Gold core of a supercharged shell.
const GOLD: &str = "#FFD166";
/// Deep architectural slate/indigo (never pure black).
const INK: &str = "#21202F";
/// Brushed bronze/brass trim inspired by Hades & Viewfinder ruins.
const BRASS: &str = "#C49E5A";
const WOOD: &str = "#6B4A34";
const GRASS: &str = "#6E8052";
/// Share of a second a palette change takes to get most of the way.
const EASE: f32 = 3.0;

#[derive(Resource)]
pub struct Style {
    pub ground: Handle<Floor>,
    pub wall: Handle<Surface>,
    /// A second stone tone, so stacked ashlar blocks read apart.
    pub wall_alt: Handle<Surface>,
    pub wall_top: Handle<Surface>,
    /// Deep stratified plinth and distant monolith spires.
    pub cliff: Handle<Surface>,
    /// Brushed bronze/brass architectural inlays, collars and fittings.
    pub brass: Handle<Surface>,
    /// Loose pale limestone pebbles.
    pub pale: Handle<Surface>,
    pub grass: Handle<Surface>,
    pub player: Handle<Surface>,
    /// Cool slate cloak accents on the skater and constructs.
    pub slate: Handle<Surface>,
    /// Glossy turquoise/opal fittings.
    pub trim: Handle<Surface>,
    pub shell: Handle<Surface>,
    pub shell_next: Handle<Surface>,
    pub recall: Handle<Surface>,
    pub gold: Handle<Surface>,
    pub target: Handle<Surface>,
    pub flash: Handle<Surface>,
    /// Reflective mirror glass.
    pub mirror: Handle<Surface>,
    /// Deep indigo/slate for visors, recesses and pits.
    pub ink: Handle<Surface>,
    pub wood: Handle<Surface>,
    pub contact_shadow: Handle<StandardMaterial>,
    /// Vertex-coloured and see-through: dust, ribbons and scarf.
    pub paint: Handle<StandardMaterial>,
    /// The same, adding light.
    pub glow: Handle<StandardMaterial>,
    pub recall_color: Color,
    pub shell_color: Color,
    pub telegraph_color: Color,
    pub water_color: Color,
    pub accent_color: Color,
    pub dust_color: Color,
    pub fog_color: Color,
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

    /// Cool slate tint for recessed seams and deep pool gradients.
    fn shade(self) -> Vec3 {
        let shadow = Srgba::from(self.shadow);
        Vec3::new(shadow.red, shadow.green, shadow.blue).min(Vec3::ONE)
    }
}

/// Materials for colours that come from content files, made once each.
#[derive(Resource, Default)]
pub struct Tints {
    made: HashMap<([u8; 3], u8), Handle<Surface>>,
}

impl Tints {
    /// `glow` is emissive strength in tenths. Higher glow gives a sleeker glazed finish.
    pub fn get(
        &mut self,
        materials: &mut Assets<Surface>,
        rgb: [u8; 3],
        glow: u8,
    ) -> Handle<Surface> {
        self.made
            .entry((rgb, glow))
            .or_insert_with(|| {
                let c = color(rgb).to_linear();
                let g = f32::from(glow) / 10.0;
                let roughness = if glow >= 6 { 0.22 } else { 0.62 };
                let metallic = if glow >= 6 { 0.28 } else { 0.12 };
                materials.add(pbr(c, g, roughness, metallic))
            })
            .clone()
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

/// Clean physically based material tuned for sunlit architectural stone, metal and enamel.
fn pbr(color: LinearRgba, glow: f32, roughness: f32, metallic: f32) -> Surface {
    StandardMaterial {
        base_color: color.into(),
        emissive: LinearRgba::rgb(color.red * glow, color.green * glow, color.blue * glow),
        perceptual_roughness: roughness,
        metallic,
        reflectance: 0.45,
        ..default()
    }
}

fn create(
    mut commands: Commands,
    mut surfaces: ResMut<Assets<Surface>>,
    mut floors: ResMut<Assets<Floor>>,
    mut images: ResMut<Assets<Image>>,
) {
    let see_through = |mode| StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        alpha_mode: mode,
        cull_mode: None,
        ..default()
    };
    let contact_shadow = surfaces.add(StandardMaterial {
        base_color_texture: Some(images.add(soft_disc())),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let paint = surfaces.add(see_through(AlphaMode::Blend));
    let glow = surfaces.add(see_through(AlphaMode::Add));
    let mut new = || surfaces.add(Surface::default());
    commands.insert_resource(Style {
        ground: floors.add(Floor {
            base: StandardMaterial {
                perceptual_roughness: 0.85,
                reflectance: 0.45,
                ..default()
            },
            extension: Ground {
                floor: GroundUniform::default(),
            },
        }),
        wall: new(),
        wall_alt: new(),
        wall_top: new(),
        cliff: new(),
        brass: new(),
        pale: new(),
        grass: new(),
        player: new(),
        slate: new(),
        trim: new(),
        shell: new(),
        shell_next: new(),
        recall: new(),
        gold: new(),
        target: new(),
        flash: new(),
        mirror: new(),
        ink: new(),
        wood: new(),
        contact_shadow,
        paint,
        glow,
        recall_color: Color::WHITE,
        shell_color: Color::WHITE,
        telegraph_color: Color::WHITE,
        water_color: Color::WHITE,
        accent_color: Color::WHITE,
        dust_color: Color::WHITE,
        fog_color: Color::WHITE,
    });
}

fn recolor(
    time: Res<Time<Real>>,
    session: Res<Session>,
    content: Res<GameContent>,
    mut style: ResMut<Style>,
    mut surfaces: ResMut<Assets<Surface>>,
    mut floors: ResMut<Assets<Floor>>,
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
    let now = shown.map_or(goal, |from| {
        from.towards(goal, 1.0 - (-EASE * time.delta_secs()).exp())
    });
    *shown = Some(now);

    let shade = now.shade();
    let mix = |a: LinearRgba, b: LinearRgba, t: f32| a.mix(&b, t);
    let dust = mix(now.ground, now.wall_top, 0.3);
    // Warm sunlit mist filling the deep canyon below the clearing plinth.
    let mist = mix(now.ground, now.shadow, 0.14).mix(&LinearRgba::new(0.94, 0.90, 0.86, 1.0), 0.56);

    style.recall_color = now.recall.into();
    style.shell_color = now.shell.into();
    style.telegraph_color = now.telegraph.into();
    style.water_color = now.water.into();
    style.accent_color = now.accent.into();
    style.dust_color = dust.into();
    style.fog_color = mist.into();

    let brass = hex(BRASS);
    let slate = mix(hex(INK), now.shadow, 0.45);
    let style = &*style;
    let mut set = |handle: &Handle<Surface>, color: LinearRgba, glow: f32, r: f32, m: f32| {
        if let Some(mut slot) = surfaces.get_mut(handle) {
            *slot = pbr(color, glow, r, m);
        }
    };
    // Matte travertine/sandstone architecture with slightly smoother sunlit caps.
    set(&style.wall, mix(now.wall, now.ground, 0.14), 0.0, 0.88, 0.0);
    set(
        &style.wall_alt,
        mix(now.wall, now.shadow, 0.16),
        0.0,
        0.91,
        0.02,
    );
    set(
        &style.wall_top,
        mix(now.wall_top, now.ground, 0.30),
        0.0,
        0.76,
        0.0,
    );
    set(
        &style.cliff,
        mix(now.wall, now.shadow, 0.38),
        0.0,
        0.92,
        0.04,
    );
    set(&style.brass, brass, 0.04, 0.30, 0.88);
    set(
        &style.pale,
        mix(now.wall_top, now.ground, 0.52),
        0.0,
        0.84,
        0.0,
    );
    set(
        &style.grass,
        mix(hex(GRASS), now.ground, 0.12),
        0.0,
        0.88,
        0.0,
    );
    // Crisp sculpted skater & glazed ceramic/enamel shells.
    set(&style.player, now.player, 0.02, 0.55, 0.05);
    set(&style.slate, slate, 0.0, 0.58, 0.25);
    set(&style.trim, now.shell, 0.25, 0.26, 0.45);
    set(&style.shell, now.shell, 0.55, 0.16, 0.28);
    set(&style.shell_next, now.shell, 1.55, 0.14, 0.35);
    set(&style.recall, now.recall, 1.35, 0.18, 0.32);
    set(&style.gold, hex(GOLD), 1.45, 0.22, 0.72);
    set(&style.target, now.telegraph, 0.18, 0.48, 0.16);
    set(&style.flash, LinearRgba::WHITE, 2.2, 0.2, 0.0);
    set(
        &style.mirror,
        mix(now.water, LinearRgba::WHITE, 0.58),
        0.18,
        0.05,
        0.92,
    );
    set(&style.ink, hex(INK), 0.0, 0.52, 0.22);
    set(&style.wood, hex(WOOD), 0.0, 0.82, 0.0);

    if let Some(mut floor) = floors.get_mut(&style.ground) {
        floor.base.base_color = mix(now.ground, LinearRgba::WHITE, 0.04).into();
        let uniform = &mut floor.extension.floor;
        uniform.shade = shade.extend(0.0);
        uniform.water = now.water.to_vec4();
        uniform.trim = brass.to_vec4();
        uniform.marks.x = now.ripple;
        uniform.marks.y = now.cracks;
    }
    if let Some(mut material) = surfaces.get_mut(&style.contact_shadow) {
        material.base_color = Color::from(now.shadow).with_alpha(0.55);
    }
    // Cool slate-blue ambient hemisphere fill contrasts warmly with the golden sun.
    commands.insert_resource(GlobalAmbientLight {
        color: Color::from(mix(
            now.shadow,
            LinearRgba::new(0.75, 0.82, 0.95, 1.0),
            0.55,
        )),
        brightness: 340.0,
        ..default()
    });
    commands.insert_resource(ClearColor(mist.into()));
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
