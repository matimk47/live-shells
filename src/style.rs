//! Shared PBR materials, painted from the region's palette and eased over when it changes.
//! Architectural sunlit ruins aesthetic: matte travertine, deep slate, brushed brass, glossy
//! ceramic/opal shells and reflective mirror glass — no comic outlines or cartoon cel bands.

use std::collections::HashMap;

use bevy::prelude::*;
use sim::content::{Palette, RegionDefinition};

use crate::GameContent;
use crate::mesh::soft_disc;
use crate::session::Session;
use crate::shading::{
    EditionKind, EditionMat, Floor, Ground, GroundUniform, Stone, StoneMat, StoneUniform, Surface,
    make_edition_mat,
};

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
    /// Carved ashlar masonry shader materials used on arena walls, pillars, and plinths.
    pub wall_stone: Handle<StoneMat>,
    pub wall_alt_stone: Handle<StoneMat>,
    pub wall_top_stone: Handle<StoneMat>,
    pub cliff_stone: Handle<StoneMat>,
    /// Optical edition materials for crystals and obsidian boulders.
    pub crystal_ed: Handle<EditionMat>,
    pub boulder_ed: Handle<EditionMat>,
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
    /// Sanctuary brazier crystal core: dims to warm glass by day, blazes orange-gold at dusk/night.
    pub lantern_ember: Handle<Surface>,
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

/// Smooth real-time day-night cycle sweeping gently from Dawn -> Noon -> Golden Hour ->
/// Dusk -> Starlit Indigo Night -> Dawn. Starts at bright sunlit mid-morning (`0.25`).
#[derive(Resource, Debug, Clone, Copy)]
pub struct DayCycle {
    /// Normalized cycle progress `[0.0, 1.0)`.
    pub phase: f32,
    pub cycle_secs: f32,
    /// `1.0` at bright noon, `0.0` at deep moonlit night.
    pub daylight: f32,
    pub sun_color: LinearRgba,
    pub sun_illuminance: f32,
    pub azimuth_offset_deg: f32,
    pub elevation_deg: f32,
    pub fog_tint: LinearRgba,
    pub ambient_color: LinearRgba,
    pub ambient_brightness: f32,
}

impl Default for DayCycle {
    fn default() -> Self {
        let mut dc = Self {
            phase: 0.25,
            cycle_secs: 90.0,
            daylight: 1.0,
            sun_color: LinearRgba::new(1.0, 0.94, 0.84, 1.0),
            sun_illuminance: 16_500.0,
            azimuth_offset_deg: 0.0,
            elevation_deg: 36.0,
            fog_tint: LinearRgba::new(0.94, 0.90, 0.86, 1.0),
            ambient_color: LinearRgba::new(0.68, 0.76, 0.92, 1.0),
            ambient_brightness: 240.0,
        };
        dc.evaluate();
        dc
    }
}

impl DayCycle {
    pub fn evaluate(&mut self) {
        let tau = std::f32::consts::TAU;
        // 0.00 Dawn, 0.25 Noon, 0.50 Golden Hour/Dusk, 0.75 Moonlit Night
        let s = (self.phase * tau).sin();
        self.daylight = ((s + 1.0) * 0.5).clamp(0.0, 1.0);
        // Low dramatic sun at dawn/dusk/moonrise, crisp high angle at midday.
        self.elevation_deg = 22.0 + 24.0 * s.abs();
        self.azimuth_offset_deg = (self.phase - 0.25) * 360.0;

        let mix = |a: LinearRgba, b: LinearRgba, t: f32| a.mix(&b, t.clamp(0.0, 1.0));
        let dawn = LinearRgba::new(1.0, 0.66, 0.44, 1.0);
        let noon = LinearRgba::new(1.0, 0.95, 0.86, 1.0);
        let dusk = LinearRgba::new(1.0, 0.56, 0.34, 1.0);
        let night = LinearRgba::new(0.62, 0.74, 1.0, 1.0);

        let fog_dawn = LinearRgba::new(0.92, 0.76, 0.72, 1.0);
        let fog_noon = LinearRgba::new(0.93, 0.90, 0.86, 1.0);
        let fog_dusk = LinearRgba::new(0.66, 0.46, 0.58, 1.0);
        let fog_night = LinearRgba::new(0.14, 0.17, 0.30, 1.0);

        let amb_day = LinearRgba::new(0.68, 0.76, 0.92, 1.0);
        let amb_dusk = LinearRgba::new(0.46, 0.36, 0.62, 1.0);
        let amb_night = LinearRgba::new(0.26, 0.34, 0.62, 1.0);

        let p = self.phase;
        if p < 0.25 {
            let t = p / 0.25;
            self.sun_color = mix(dawn, noon, t);
            self.sun_illuminance = 10_500.0 + 6_500.0 * t;
            self.fog_tint = mix(fog_dawn, fog_noon, t);
            self.ambient_color = mix(amb_dusk, amb_day, t);
            self.ambient_brightness = 200.0 + 45.0 * t;
        } else if p < 0.50 {
            let t = (p - 0.25) / 0.25;
            self.sun_color = mix(noon, dusk, t);
            self.sun_illuminance = 17_000.0 - 5_500.0 * t;
            self.fog_tint = mix(fog_noon, fog_dusk, t);
            self.ambient_color = mix(amb_day, amb_dusk, t);
            self.ambient_brightness = 245.0 - 45.0 * t;
        } else if p < 0.75 {
            let t = (p - 0.50) / 0.25;
            self.sun_color = mix(dusk, night, t);
            self.sun_illuminance = 11_500.0 - 8_100.0 * t;
            self.fog_tint = mix(fog_dusk, fog_night, t);
            self.ambient_color = mix(amb_dusk, amb_night, t);
            self.ambient_brightness = 200.0 - 65.0 * t;
        } else {
            let t = (p - 0.75) / 0.25;
            self.sun_color = mix(night, dawn, t);
            self.sun_illuminance = 3_400.0 + 7_100.0 * t;
            self.fog_tint = mix(fog_night, fog_dawn, t);
            self.ambient_color = mix(amb_night, amb_dusk, t);
            self.ambient_brightness = 135.0 + 65.0 * t;
        }
    }

    /// `0.0` at bright morning/noon (lamps off), smoothly ramping to `1.0` at dusk/moonlit night.
    /// `threshold_offset` (`-0.12..0.12`) staggers individual lanterns so they ignite one by one.
    pub fn lantern_factor(&self, threshold_offset: f32) -> f32 {
        let on_edge = (0.70 + threshold_offset).clamp(0.45, 0.90);
        let full_edge = (0.36 + threshold_offset).clamp(0.15, 0.70);
        let t = ((on_edge - self.daylight) / (on_edge - full_edge).max(0.05)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Tints>()
        .init_resource::<DayCycle>()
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
    mut stones: ResMut<Assets<StoneMat>>,
    mut editions: ResMut<Assets<EditionMat>>,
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
    let mut new_stone = |roughness: f32| {
        stones.add(StoneMat {
            base: StandardMaterial {
                perceptual_roughness: roughness,
                reflectance: 0.42,
                ..default()
            },
            extension: Stone {
                data: StoneUniform::default(),
            },
        })
    };
    let crystal_ed = editions.add(make_edition_mat(
        Color::srgb(1.0, 0.68, 0.22),
        LinearRgba::new(1.3, 0.72, 0.16, 1.0),
        0.14,
        0.48,
        EditionKind::Polychrome,
        1.15,
        0.08,
    ));
    let boulder_ed = editions.add(make_edition_mat(
        Color::srgb(0.28, 0.30, 0.36),
        LinearRgba::new(0.05, 0.08, 0.12, 1.0),
        0.42,
        0.55,
        EditionKind::Foil,
        0.82,
        0.5,
    ));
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
        wall_stone: new_stone(0.88),
        wall_alt_stone: new_stone(0.92),
        wall_top_stone: new_stone(0.76),
        cliff_stone: new_stone(0.93),
        crystal_ed,
        boulder_ed,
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
        lantern_ember: new(),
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
    time: Res<Time>,
    real_time: Res<Time<Real>>,
    session: Res<Session>,
    content: Res<GameContent>,
    mut day_cycle: ResMut<DayCycle>,
    mut style: ResMut<Style>,
    mut surfaces: ResMut<Assets<Surface>>,
    mut floors: ResMut<Assets<Floor>>,
    mut stones: ResMut<Assets<StoneMat>>,
    mut commands: Commands,
    mut shown: Local<Option<Swatch>>,
) {
    day_cycle.phase = (day_cycle.phase + time.delta_secs() / day_cycle.cycle_secs).rem_euclid(1.0);
    day_cycle.evaluate();

    let Some(region) = content.0.content.regions.get(session.region) else {
        return;
    };
    let goal = Swatch::of(region);
    let now = shown.map_or(goal, |from| {
        from.towards(goal, 1.0 - (-EASE * real_time.delta_secs()).exp())
    });
    *shown = Some(now);

    let shade = now.shade();
    let mix = |a: LinearRgba, b: LinearRgba, t: f32| a.mix(&b, t);
    let dust = mix(now.ground, now.wall_top, 0.3);
    // Mist glides smoothly from peach dawn -> sunlit cream -> amber dusk -> starlit indigo night.
    let night_factor = 1.0 - day_cycle.daylight;
    let base_mist = mix(now.ground, now.shadow, 0.14).mix(&day_cycle.fog_tint, 0.62);
    let mist = mix(base_mist, day_cycle.fog_tint, 0.25 + night_factor * 0.55);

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
    let lamp = day_cycle.lantern_factor(0.0);
    set(
        &style.lantern_ember,
        mix(hex("#7F6238"), hex("#FFB347"), lamp),
        0.04 + lamp * 3.4,
        0.24,
        0.35,
    );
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

    let mut set_stone = |handle: &Handle<StoneMat>, color: LinearRgba, r: f32, m: f32, w: f32| {
        if let Some(mut slot) = stones.get_mut(handle) {
            slot.base.base_color = color.into();
            slot.base.perceptual_roughness = r;
            slot.base.metallic = m;
            slot.extension.data.shade = shade.extend(w);
            slot.extension.data.accent =
                Vec4::new(now.wall_top.red, now.wall_top.green, now.wall_top.blue, 0.0);
        }
    };
    set_stone(
        &style.wall_stone,
        mix(now.wall, now.ground, 0.14),
        0.88,
        0.0,
        1.0,
    );
    set_stone(
        &style.wall_alt_stone,
        mix(now.wall, now.shadow, 0.16),
        0.91,
        0.02,
        1.1,
    );
    set_stone(
        &style.wall_top_stone,
        mix(now.wall_top, now.ground, 0.30),
        0.76,
        0.0,
        0.35,
    );
    set_stone(
        &style.cliff_stone,
        mix(now.wall, now.shadow, 0.38),
        0.92,
        0.04,
        1.25,
    );

    if let Some(mut floor) = floors.get_mut(&style.ground) {
        // Ground slightly darker than pure travertine and subtly cooler under moonlight.
        let floor_day = mix(now.ground, now.shadow, 0.15);
        floor.base.base_color = mix(
            floor_day,
            LinearRgba::new(0.24, 0.28, 0.44, 1.0),
            night_factor * 0.42,
        )
        .into();
        let uniform = &mut floor.extension.floor;
        uniform.shade = shade.extend(0.0);
        uniform.water = now.water.to_vec4();
        uniform.trim = brass.to_vec4();
        uniform.marks.x = now.ripple;
        uniform.marks.y = now.cracks;
    }
    if let Some(mut material) = surfaces.get_mut(&style.contact_shadow) {
        material.base_color = Color::from(now.shadow).with_alpha(0.68);
    }
    // Crisp cool slate fill vs bright golden sun (shifting smoothly to twilight moonlight at night).
    commands.insert_resource(GlobalAmbientLight {
        color: Color::from(mix(now.shadow, day_cycle.ambient_color, 0.62)),
        brightness: day_cycle.ambient_brightness,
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

    #[test]
    fn day_cycle_transitions_smoothly_between_noon_and_moonlit_night() {
        let mut dc = DayCycle::default();
        assert!(dc.daylight > 0.9, "starts at crisp sunlit midday");
        assert_eq!(dc.lantern_factor(0.0), 0.0, "lamps off at midday");
        let noon_lux = dc.sun_illuminance;
        dc.phase = 0.75;
        dc.evaluate();
        assert!(dc.daylight < 0.1, "night phase reaches moonlight");
        assert!(dc.sun_illuminance < noon_lux * 0.5);
        assert!(dc.ambient_brightness >= 130.0, "night stays readable");
        assert!(dc.lantern_factor(0.0) > 0.95, "lamps blaze at night");
    }

    #[test]
    fn lanterns_stagger_on_during_dusk_transition() {
        let mut dc = DayCycle {
            phase: 0.55, // dusk
            ..default()
        };
        dc.evaluate();
        let early = dc.lantern_factor(0.10);
        let late = dc.lantern_factor(-0.10);
        assert!(
            early > late,
            "staggered lanterns should light up progressively ({early} vs {late})"
        );
    }
}
