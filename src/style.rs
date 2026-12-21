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
/// Share of a second a palette change takes to get most of the way.
const EASE: f32 = 3.0;
/// Steps the lamps come on in, so that dusk does not repaint them every frame.
const LAMP_STEPS: f32 = 48.0;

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
    /// Moss and shrubs.
    pub grass: Handle<Surface>,
    /// Unlit light in the cracks of breakable walls.
    pub fissure: Handle<Surface>,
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
    pub threat_ring: Handle<Surface>,
    pub flash: Handle<Surface>,
    /// Reflective mirror glass.
    pub mirror: Handle<Surface>,
    /// Deep indigo/slate for visors, recesses and pits.
    pub ink: Handle<Surface>,
    pub wood: Handle<Surface>,
    /// What clutter and fittings are made of.
    pub timber: Handle<Surface>,
    pub clay: Handle<Surface>,
    pub cloth: Handle<Surface>,
    pub linen: Handle<Surface>,
    pub burlap: Handle<Surface>,
    pub bone: Handle<Surface>,
    /// The sunlit side of a shrub or crown.
    pub leaf: Handle<Surface>,
    /// Still water in a well or trough.
    pub deep: Handle<Surface>,
    /// A fire that burns whatever the hour.
    pub fire: Handle<Surface>,
    /// Two tones of cut stone for the courtyard compass.
    pub paving_alt: Handle<Surface>,
    pub paving_dark: Handle<Surface>,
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
    pub foliage_color: Color,
    pub foliage_tip_color: Color,
    /// The drop around the arena.
    pub sky_color: Color,
    pub horizon_color: Color,
    pub glow_color: Color,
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
    foliage: LinearRgba,
    foliage_tip: LinearRgba,
    sky: LinearRgba,
    horizon: LinearRgba,
    glow: LinearRgba,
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
            foliage,
            foliage_tip,
            sky,
            horizon,
            glow,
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
            foliage: hex(foliage),
            foliage_tip: hex(foliage_tip),
            sky: hex(sky),
            horizon: hex(horizon),
            glow: hex(glow),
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
            foliage: colour(self.foliage, goal.foliage),
            foliage_tip: colour(self.foliage_tip, goal.foliage_tip),
            sky: colour(self.sky, goal.sky),
            horizon: colour(self.horizon, goal.horizon),
            glow: colour(self.glow, goal.glow),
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
            colour(self.foliage, other.foliage),
            colour(self.foliage_tip, other.foliage_tip),
            colour(self.sky, other.sky),
            colour(self.horizon, other.horizon),
            colour(self.glow, other.glow),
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
    /// `glow` is emissive strength in tenths.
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
                materials.add(pbr(c, g, 0.85, 0.0))
            })
            .clone()
    }
}

pub fn color([r, g, b]: [u8; 3]) -> Color {
    Color::srgb_u8(r, g, b)
}

/// Smooth real-time day-night cycle sweeping gently from dawn through golden day and rose dusk
/// into blue night. It never reaches a flat white noon. Starts in the golden afternoon.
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
            phase: 0.36,
            cycle_secs: 210.0,
            daylight: 1.0,
            sun_color: LinearRgba::WHITE,
            sun_illuminance: 0.0,
            azimuth_offset_deg: 0.0,
            elevation_deg: 36.0,
            fog_tint: LinearRgba::WHITE,
            ambient_color: LinearRgba::WHITE,
            ambient_brightness: 0.0,
        };
        dc.evaluate();
        dc
    }
}

/// The light at one quarter of the cycle.
#[derive(Clone, Copy)]
struct Hour {
    sun: LinearRgba,
    lux: f32,
    haze: LinearRgba,
    ambient: LinearRgba,
    fill: f32,
}

const fn rgb(red: f32, green: f32, blue: f32) -> LinearRgba {
    LinearRgba::new(red, green, blue, 1.0)
}

/// Dawn, day, dusk and night.
const HOURS: [Hour; 4] = [
    Hour {
        sun: rgb(1.0, 0.56, 0.46),
        lux: 7_800.0,
        haze: rgb(0.80, 0.42, 0.40),
        ambient: rgb(0.42, 0.36, 0.72),
        fill: 420.0,
    },
    Hour {
        sun: rgb(1.0, 0.84, 0.62),
        lux: 10_500.0,
        haze: rgb(0.86, 0.66, 0.50),
        ambient: rgb(0.48, 0.56, 0.90),
        fill: 460.0,
    },
    Hour {
        sun: rgb(1.0, 0.44, 0.26),
        lux: 8_200.0,
        haze: rgb(0.62, 0.24, 0.36),
        ambient: rgb(0.44, 0.28, 0.70),
        fill: 440.0,
    },
    Hour {
        sun: rgb(0.40, 0.55, 1.0),
        lux: 3_200.0,
        haze: rgb(0.08, 0.10, 0.26),
        ambient: rgb(0.24, 0.32, 0.78),
        fill: 390.0,
    },
];

impl DayCycle {
    pub fn evaluate(&mut self) {
        let tau = std::f32::consts::TAU;
        // 0.00 Dawn, 0.25 Day, 0.50 Dusk, 0.75 Night
        let s = (self.phase * tau).sin();
        self.daylight = ((s + 1.0) * 0.5).clamp(0.0, 1.0);
        // A low sun at dawn, dusk and moonrise throws long shadows.
        self.elevation_deg = 24.0 + 18.0 * s.abs();
        self.azimuth_offset_deg = (self.phase - 0.25) * 360.0;

        let quarter = self.phase.rem_euclid(1.0) * 4.0;
        let from = quarter.floor() as usize % 4;
        let (a, b) = (HOURS[from], HOURS[(from + 1) % 4]);
        let t = quarter.fract();
        let number = |a: f32, b: f32| a + (b - a) * t;
        self.sun_color = a.sun.mix(&b.sun, t);
        self.sun_illuminance = number(a.lux, b.lux);
        self.fog_tint = a.haze.mix(&b.haze, t);
        self.ambient_color = a.ambient.mix(&b.ambient, t);
        self.ambient_brightness = number(a.fill, b.fill);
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
        reflectance: 0.2,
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
                reflectance: 0.2,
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
        0.85,
        0.0,
        EditionKind::Polychrome,
        0.48,
        0.08,
    ));
    let boulder_ed = editions.add(make_edition_mat(
        Color::srgb(0.28, 0.30, 0.36),
        LinearRgba::new(0.05, 0.08, 0.12, 1.0),
        0.9,
        0.0,
        EditionKind::Foil,
        0.82,
        0.5,
    ));
    commands.insert_resource(Style {
        ground: floors.add(Floor {
            base: StandardMaterial {
                perceptual_roughness: 0.92,
                reflectance: 0.2,
                ..default()
            },
            extension: Ground {
                floor: GroundUniform::default(),
                ..default()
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
        fissure: new(),
        player: new(),
        slate: new(),
        trim: new(),
        shell: new(),
        shell_next: new(),
        recall: new(),
        gold: new(),
        lantern_ember: new(),
        target: new(),
        threat_ring: new(),
        flash: new(),
        mirror: new(),
        ink: new(),
        wood: new(),
        timber: new(),
        clay: new(),
        cloth: new(),
        linen: new(),
        burlap: new(),
        bone: new(),
        leaf: new(),
        deep: new(),
        fire: new(),
        paving_alt: new(),
        paving_dark: new(),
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
        foliage_color: Color::WHITE,
        foliage_tip_color: Color::WHITE,
        sky_color: Color::BLACK,
        horizon_color: Color::BLACK,
        glow_color: Color::WHITE,
    });
}

fn recolor(
    time: Res<Time>,
    real_time: Res<Time<Real>>,
    session: Res<Session>,
    content: Res<GameContent>,
    mut day_cycle: ResMut<DayCycle>,
    mut style: ResMut<Style>,
    mut ambient: Option<ResMut<GlobalAmbientLight>>,
    mut clear: Option<ResMut<ClearColor>>,
    mut surfaces: ResMut<Assets<Surface>>,
    mut floors: ResMut<Assets<Floor>>,
    mut stones: ResMut<Assets<StoneMat>>,
    mut commands: Commands,
    mut shown: Local<Option<Swatch>>,
    mut painted: Local<Option<(Swatch, [f32; 2])>>,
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

    let mix = |a: LinearRgba, b: LinearRgba, t: f32| a.mix(&b, t);
    let dust = mix(now.ground, now.wall_top, 0.3);
    // The haze is the region's own horizon, warmed or cooled by the hour.
    let night_factor = 1.0 - day_cycle.daylight;
    let mist = mix(now.horizon, day_cycle.fog_tint, 0.22 * day_cycle.daylight)
        .mix(&now.sky, night_factor * 0.45);

    let recall_color: Color = now.recall.into();
    let shell_color: Color = now.shell.into();
    let telegraph_color: Color = now.telegraph.into();
    let water_color: Color = now.water.into();
    let accent_color: Color = now.accent.into();
    let dust_color: Color = dust.into();
    let fog_color: Color = mist.into();
    let foliage_color: Color = now.foliage.into();
    let foliage_tip_color: Color = now.foliage_tip.into();
    let sky_color: Color = now.sky.into();
    let horizon_color: Color = now.horizon.into();
    let glow_color: Color = now.glow.into();
    if style.fog_color != fog_color
        || style.sky_color != sky_color
        || style.recall_color != recall_color
        || style.glow_color != glow_color
        || style.horizon_color != horizon_color
        || style.foliage_color != foliage_color
    {
        style.recall_color = recall_color;
        style.shell_color = shell_color;
        style.telegraph_color = telegraph_color;
        style.water_color = water_color;
        style.accent_color = accent_color;
        style.dust_color = dust_color;
        style.fog_color = fog_color;
        style.foliage_color = foliage_color;
        style.foliage_tip_color = foliage_tip_color;
        style.sky_color = sky_color;
        style.horizon_color = horizon_color;
        style.glow_color = glow_color;
    }

    let wanted_ambient_color = Color::from(mix(now.shadow, day_cycle.ambient_color, 0.80));
    let wanted_ambient_brightness = day_cycle.ambient_brightness;
    match ambient.as_mut() {
        Some(amb) => {
            if amb.color != wanted_ambient_color
                || (amb.brightness - wanted_ambient_brightness).abs() > 0.05
            {
                amb.color = wanted_ambient_color;
                amb.brightness = wanted_ambient_brightness;
            }
        }
        None => {
            commands.insert_resource(GlobalAmbientLight {
                color: wanted_ambient_color,
                brightness: wanted_ambient_brightness,
                ..default()
            });
        }
    }
    match clear.as_mut() {
        Some(c) => {
            if c.0 != sky_color {
                c.0 = sky_color;
            }
        }
        None => {
            commands.insert_resource(ClearColor(sky_color));
        }
    }

    // Bevy treats every mesh wearing a rewritten material as changed, which costs milliseconds
    // a frame. So light and haze ease between regions, but materials are painted only when
    // their colour changes: straight to a new region's, and as the lamps come on.
    let step = |lamp: f32| (lamp * LAMP_STEPS).round() / LAMP_STEPS;
    let lamps = [0.0, 0.05].map(|offset| step(day_cycle.lantern_factor(offset)));
    let repaint = painted.is_none_or(|(swatch, _)| swatch != goal);
    let relight = repaint || painted.is_none_or(|(_, was)| was != lamps);
    *painted = Some((goal, lamps));
    if !relight {
        return;
    }
    let now = goal;
    let shade = now.shade();

    // Everything is matte; only light shines.
    let brass = hex(BRASS);
    let slate = mix(hex(INK), now.shadow, 0.45);
    let style = &*style;
    let mut set = |handle: &Handle<Surface>, color: LinearRgba, glow: f32, r: f32, m: f32| {
        if let Some(mut slot) = surfaces.get_mut(handle) {
            *slot = pbr(color, glow, r, m);
        }
    };
    set(
        &style.lantern_ember,
        mix(hex("#7F6238"), hex("#FFB347"), lamps[0]),
        0.04 + lamps[0] * 3.4,
        0.8,
        0.0,
    );
    if let Some(mut floor) = floors.get_mut(&style.ground) {
        floor.base.base_color = now.ground.into();
        let uniform = &mut floor.extension.floor;
        uniform.shade = shade.extend(0.0);
        uniform.water = now.water.to_vec4();
        uniform.trim = brass.to_vec4();
        uniform.moss = now.foliage.to_vec3().extend(1.0);
        uniform.glow = now.glow.to_vec3().extend(0.35 + 1.1 * lamps[1]);
        uniform.marks.x = now.ripple;
        uniform.marks.y = now.cracks;
    }
    if !repaint {
        return;
    }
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
    set(&style.brass, brass, 0.04, 0.65, 0.2);
    set(
        &style.pale,
        mix(now.wall_top, now.ground, 0.52),
        0.0,
        0.84,
        0.0,
    );
    set(
        &style.grass,
        mix(now.foliage, now.shadow, 0.12),
        0.0,
        0.92,
        0.0,
    );
    // Crisp sculpted skater & glazed ceramic/enamel shells.
    set(&style.player, now.player, 0.02, 0.85, 0.0);
    set(&style.slate, slate, 0.0, 0.85, 0.0);
    set(&style.trim, now.shell, 0.25, 0.8, 0.0);
    set(&style.shell, now.shell, 0.55, 0.85, 0.0);
    set(&style.shell_next, now.shell, 1.55, 0.85, 0.0);
    set(&style.recall, now.recall, 1.35, 0.85, 0.0);
    set(&style.gold, hex(GOLD), 1.45, 0.8, 0.0);
    set(&style.target, now.telegraph, 0.18, 0.85, 0.0);
    set(&style.flash, LinearRgba::WHITE, 2.2, 0.2, 0.0);
    set(
        &style.mirror,
        mix(now.water, LinearRgba::WHITE, 0.58),
        0.18,
        0.5,
        0.1,
    );
    set(&style.ink, hex(INK), 0.0, 0.85, 0.0);
    set(&style.wood, hex(WOOD), 0.0, 0.82, 0.0);
    // Clutter keeps its own hue but leans towards the region, so it sits in the same light.
    set(
        &style.timber,
        mix(hex("#9A6C43"), now.ground, 0.16),
        0.0,
        0.86,
        0.0,
    );
    set(
        &style.clay,
        mix(hex("#B4633F"), now.wall, 0.22),
        0.0,
        0.88,
        0.0,
    );
    set(
        &style.cloth,
        mix(hex("#9B4B42"), now.shadow, 0.10),
        0.0,
        0.94,
        0.0,
    );
    set(
        &style.linen,
        mix(hex("#D9C59C"), now.wall_top, 0.28),
        0.0,
        0.94,
        0.0,
    );
    set(
        &style.burlap,
        mix(hex("#A38558"), now.ground, 0.20),
        0.0,
        0.95,
        0.0,
    );
    set(
        &style.bone,
        mix(hex("#DBD2BA"), now.ground, 0.14),
        0.0,
        0.9,
        0.0,
    );
    set(
        &style.leaf,
        mix(now.foliage_tip, now.foliage, 0.30),
        0.0,
        0.92,
        0.0,
    );
    set(
        &style.deep,
        mix(now.water, now.shadow, 0.42),
        0.12,
        0.3,
        0.0,
    );
    set(
        &style.paving_alt,
        mix(now.ground, now.wall, 0.34),
        0.0,
        0.92,
        0.0,
    );
    set(
        &style.paving_dark,
        mix(now.ground, now.shadow, 0.24),
        0.0,
        0.92,
        0.0,
    );
    if let Some(mut slot) = surfaces.get_mut(&style.threat_ring) {
        *slot = StandardMaterial {
            base_color: telegraph_color.with_alpha(0.78),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        };
    }
    if let Some(mut slot) = surfaces.get_mut(&style.fire) {
        *slot = StandardMaterial {
            base_color: (hex("#FF8A35") * 2.4).with_alpha(1.0).into(),
            unlit: true,
            ..default()
        };
    }

    if let Some(mut slot) = surfaces.get_mut(&style.fissure) {
        *slot = StandardMaterial {
            base_color: (now.glow * 2.6).with_alpha(1.0).into(),
            unlit: true,
            cull_mode: None,
            ..default()
        };
    }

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

    if let Some(mut material) = surfaces.get_mut(&style.contact_shadow) {
        material.base_color = Color::from(now.shadow).with_alpha(0.68);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many wall and prop materials the last frame rewrote.
    #[derive(Resource, Default)]
    struct Repainted(usize);

    fn count_repaints(
        mut surfaces: MessageReader<AssetEvent<Surface>>,
        mut stones: MessageReader<AssetEvent<StoneMat>>,
        mut repainted: ResMut<Repainted>,
    ) {
        repainted.0 = surfaces
            .read()
            .filter(|e| matches!(e, AssetEvent::Modified { .. }))
            .count()
            + stones
                .read()
                .filter(|e| matches!(e, AssetEvent::Modified { .. }))
                .count();
    }

    fn repainted(app: &mut App) -> usize {
        app.update();
        app.world().resource::<Repainted>().0
    }

    /// Rewriting a material every frame costs the renderer milliseconds, so it must not
    /// happen while the colours stand still.
    #[test]
    fn materials_are_painted_once_for_each_region() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/content");
        let catalog = sim::registry::Catalog::load(&root).expect("shipped content loads");
        let shape = catalog
            .content
            .shapes
            .iter()
            .find(|s| s.id == crate::session::DEFAULT_SHAPE)
            .expect("default shape");
        let session = Session::new(shape, &catalog, crate::session::FIXED_SEED);

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Surface>()
            .init_asset::<Floor>()
            .init_asset::<StoneMat>()
            .init_asset::<EditionMat>()
            .init_asset::<Image>()
            .insert_resource(session)
            .insert_resource(GameContent(catalog))
            .init_resource::<Repainted>()
            .add_systems(Last, count_repaints)
            .add_plugins(plugin);
        // High noon, held there, so the lamps stay off.
        app.world_mut().resource_mut::<DayCycle>().phase = 0.25;
        app.world_mut().resource_mut::<DayCycle>().cycle_secs = f32::INFINITY;

        assert!(repainted(&mut app) > 0, "painted at the start");
        assert_eq!(repainted(&mut app), 0);
        app.world_mut().resource_mut::<Session>().region = 1;
        assert!(repainted(&mut app) > 0, "a new region repaints");
        assert_eq!(repainted(&mut app), 0, "and only once");
    }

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
        assert!(dc.daylight > 0.8, "starts in the golden afternoon");
        assert_eq!(dc.lantern_factor(0.0), 0.0, "lamps off by day");
        let noon_lux = dc.sun_illuminance;
        dc.phase = 0.75;
        dc.evaluate();
        assert!(dc.daylight < 0.1, "night phase reaches moonlight");
        assert!(dc.sun_illuminance < noon_lux * 0.5);
        assert!(dc.ambient_brightness >= 300.0, "night stays readable");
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
