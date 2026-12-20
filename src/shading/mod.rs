//! Custom shaders: PBR ground plane (`ground.wesl`), carved ashlar stone (`stone.wesl`),
//! the mist in the drop (`clouds.wesl`), Balatro-style optical edition shader (`edition.wesl`),
//! domain-warped animated VFX runes (`fx.wesl`), screen-space warp post-processing (`post.wesl`),
//! and the flat colour of the door stages, drawn over the world (`on_top.wesl`).

use bevy::asset::embedded_asset;
use bevy::core_pipeline::Core3dSystems;
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::BoxedSystem;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

/// Most ponds, ripple rings, and simultaneous screen-space warps supported by shaders.
pub const PONDS: usize = 4;
pub const RINGS: usize = 16;
pub const WARPS: usize = 6;
/// Most wall segments and pillars the floor shades itself against.
pub const EDGES: usize = 64;
pub const POSTS: usize = 16;
pub const INLAYS: usize = 64;

/// Physically based surface material shared across ruins, constructs, skater and shells.
pub type Surface = StandardMaterial;
pub type Floor = ExtendedMaterial<StandardMaterial, Ground>;
pub type EditionMat = ExtendedMaterial<StandardMaterial, Edition>;
pub type StoneMat = ExtendedMaterial<StandardMaterial, Stone>;

/// Balatro-style optical edition variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditionKind {
    Foil,
    Holographic,
    Polychrome,
    Negative,
}

impl EditionKind {
    pub fn index(self) -> f32 {
        match self {
            Self::Foil => 0.0,
            Self::Holographic => 1.0,
            Self::Polychrome => 2.0,
            Self::Negative => 3.0,
        }
    }
}

#[derive(ShaderType, Reflect, Debug, Clone, Default)]
pub struct EditionUniform {
    /// x: mode (`0..3`), y: intensity, z: elapsed seconds, w: hue offset.
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct Edition {
    #[uniform(100)]
    pub data: EditionUniform,
}

impl MaterialExtension for Edition {
    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/shading/edition.wesl".into()
    }
}

#[derive(ShaderType, Reflect, Debug, Clone, Default)]
pub struct StoneUniform {
    /// rgb: cool shadow/mortar tint, a: ground weathering strength.
    pub shade: Vec4,
    /// rgb: warm sunlit mineral tint, a: reserved.
    pub accent: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct Stone {
    #[uniform(100)]
    pub data: StoneUniform,
}

impl MaterialExtension for Stone {
    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/shading/stone.wesl".into()
    }
}

/// Animated domain-warped VFX shader modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxMode {
    EnemyRune,
    BlastRune,
    PortalVeil,
    ThermalSpiral,
    ShockwaveBurst,
}

impl FxMode {
    pub fn index(self) -> f32 {
        match self {
            Self::EnemyRune => 0.0,
            Self::BlastRune => 1.0,
            Self::PortalVeil => 2.0,
            Self::ThermalSpiral => 3.0,
            Self::ShockwaveBurst => 4.0,
        }
    }
}

#[derive(ShaderType, Reflect, Debug, Clone, Default)]
pub struct FxUniform {
    /// rgb: primary HDR color, a: opacity/intensity.
    pub color: Vec4,
    /// rgb: secondary accent color, a: elapsed seconds.
    pub accent: Vec4,
    /// x: mode (0..4), y: progress (0..1), z: phase offset, w: warp strength.
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct FxMat {
    #[uniform(0)]
    pub data: FxUniform,
}

impl Material for FxMat {
    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/shading/fx.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

#[derive(ShaderType, Reflect, Debug, Clone, Default)]
pub struct PatchUniform {
    /// xy: half extents in metres.
    pub half: Vec4,
    /// rgb: accent color, a: elapsed seconds.
    pub accent: Vec4,
    /// x: mode (`0..3`), y: trap state/progress, z: aspect (`half.x / half.y`), w: seed.
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct PatchMat {
    #[uniform(0)]
    pub data: PatchUniform,
}

impl Material for PatchMat {
    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/shading/patch.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// Uniforms for the mist and stars in the drop around the arena.
#[derive(ShaderType, Reflect, Debug, Clone, Default)]
pub struct CloudUniform {
    /// rgb: deep sky colour, a: elapsed seconds.
    pub deep: Vec4,
    /// rgb: mist colour, a: arena outer radius.
    pub mist: Vec4,
    /// rgb: glow colour, a: how dark the hour is.
    pub glow: Vec4,
    /// xy: the player on the ground, zw: arena center.
    pub at: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct CloudMat {
    #[uniform(0)]
    pub data: CloudUniform,
}

impl Material for CloudMat {
    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/shading/clouds.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

#[derive(ShaderType, Reflect, Debug, Clone)]
pub struct GroundUniform {
    /// rgb: shadow/slate accent tint for inlaid grooves and recessed stone.
    pub shade: Vec4,
    /// Ripple strength, crack strength, number of ponds, number of rings.
    pub marks: Vec4,
    /// Shallow pool colour.
    pub water: Vec4,
    /// Warm brushed brass inlay colour.
    pub trim: Vec4,
    /// rgb: growth colour, a: how much of it there is.
    pub moss: Vec4,
    /// rgb: glow colour, a: strength, which rises towards night.
    pub glow: Vec4,
    /// Edge, post and inlay counts, then whether the hub compass replaces the medallion.
    pub counts: Vec4,
    /// xy: baked floor min xz, zw: inverse size xz (zw > 0 enables baked sampling).
    pub bake_bounds: Vec4,
    /// Centre x and z, radius.
    pub ponds: [Vec4; PONDS],
    /// Centre x and z, age in seconds, strength.
    pub rings: [Vec4; RINGS],
    /// Walls and rim as segments: a.x, a.z, b.x, b.z.
    pub edges: [Vec4; EDGES],
    /// Pillars: centre x and z, radius.
    pub posts: [Vec4; POSTS],
    /// Centre and half extents, or centre, radius and half width for a ring.
    pub designs: [Vec4; INLAYS],
    /// Strip direction, ring flag and tone (paving, dark, brass).
    pub cuts: [Vec4; INLAYS],
}

// Arrays this long have no derived default.
impl Default for GroundUniform {
    fn default() -> Self {
        Self {
            shade: Vec4::ZERO,
            marks: Vec4::ZERO,
            water: Vec4::ZERO,
            trim: Vec4::ZERO,
            moss: Vec4::ZERO,
            glow: Vec4::ZERO,
            counts: Vec4::ZERO,
            bake_bounds: Vec4::ZERO,
            ponds: [Vec4::ZERO; PONDS],
            rings: [Vec4::ZERO; RINGS],
            edges: [Vec4::ZERO; EDGES],
            posts: [Vec4::ZERO; POSTS],
            designs: [Vec4::ZERO; INLAYS],
            cuts: [Vec4::ZERO; INLAYS],
        }
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct Ground {
    #[uniform(100)]
    pub floor: GroundUniform,
    #[texture(101)]
    #[sampler(102)]
    pub albedo: Option<Handle<Image>>,
    #[texture(103)]
    #[sampler(104)]
    pub normal: Option<Handle<Image>>,
}

#[derive(ShaderType, Reflect, Debug, Clone)]
pub struct GroundBakeUniform {
    pub base: Vec4,
    pub bounds: Vec4,
    pub shade: Vec4,
    pub marks: Vec4,
    pub trim: Vec4,
    pub moss: Vec4,
    pub counts: Vec4,
    pub ponds: [Vec4; PONDS],
    pub edges: [Vec4; EDGES],
    pub posts: [Vec4; POSTS],
    pub designs: [Vec4; INLAYS],
    pub cuts: [Vec4; INLAYS],
}

impl Default for GroundBakeUniform {
    fn default() -> Self {
        Self {
            base: Vec4::ZERO,
            bounds: Vec4::new(0.0, 0.0, 1.0, 1.0),
            shade: Vec4::ZERO,
            marks: Vec4::ZERO,
            trim: Vec4::ZERO,
            moss: Vec4::ZERO,
            counts: Vec4::ZERO,
            ponds: [Vec4::ZERO; PONDS],
            edges: [Vec4::ZERO; EDGES],
            posts: [Vec4::ZERO; POSTS],
            designs: [Vec4::ZERO; INLAYS],
            cuts: [Vec4::ZERO; INLAYS],
        }
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct GroundBakeMat {
    #[uniform(0)]
    pub data: GroundBakeUniform,
}

impl bevy::sprite_render::Material2d for GroundBakeMat {
    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/shading/ground_bake.wesl".into()
    }
}

impl MaterialExtension for Ground {
    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/shading/ground.wesl".into()
    }
}

/// Screen-space optical warp pulses + film grading scheduled after tonemapping.
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType, Default)]
#[extract_app(RenderApp)]
pub struct Film {
    /// x: elapsed seconds, y: grain strength, z: vignette strength, w: grade strength.
    pub params: Vec4,
    /// Up to 6 active screen-space warps: xy = UV centre, z = UV radius, w = signed strength.
    pub warps: [Vec4; WARPS],
    /// x: 1 in 8-bit mode.
    pub retro: Vec4,
}

impl FullscreenMaterial for Film {
    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/shading/post.wesl".into()
    }

    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(Core3dSystems::PostProcess).after(tonemapping)
    }
}

/// Uniforms for the layered 3D volumetric laser shader (`laser.wesl`).
#[derive(ShaderType, Reflect, Debug, Clone, Default)]
pub struct LaserUniform {
    /// rgb: primary HDR glow color, a: opacity/intensity multiplier.
    pub color: Vec4,
    /// rgb: secondary/core HDR accent color, a: elapsed seconds.
    pub accent: Vec4,
    /// x: mode (`0..4`), y: beam length in meters, z: hot pulse factor, w: phase seed.
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct LaserMat {
    #[uniform(0)]
    pub data: LaserUniform,
}

impl Material for LaserMat {
    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/shading/laser.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

pub fn make_laser_mat(
    color: LinearRgba,
    accent: LinearRgba,
    opacity: f32,
    mode: f32,
    length: f32,
    pulse: f32,
    seed: f32,
) -> LaserMat {
    LaserMat {
        data: LaserUniform {
            color: Vec4::new(color.red, color.green, color.blue, opacity),
            accent: Vec4::new(accent.red, accent.green, accent.blue, 0.0),
            params: Vec4::new(mode, length, pulse, seed),
        },
    }
}

pub fn make_edition_mat(
    base_color: Color,
    emissive: LinearRgba,
    roughness: f32,
    metallic: f32,
    kind: EditionKind,
    intensity: f32,
    hue_offset: f32,
) -> EditionMat {
    ExtendedMaterial {
        base: StandardMaterial {
            base_color,
            emissive,
            perceptual_roughness: roughness.max(0.8),
            metallic: metallic.min(0.1),
            reflectance: 0.2,
            ..default()
        },
        extension: Edition {
            data: EditionUniform {
                params: Vec4::new(kind.index(), intensity, 0.0, hue_offset),
            },
        },
    }
}

pub fn make_fx_mat(
    color: Color,
    accent: Color,
    opacity: f32,
    mode: FxMode,
    progress: f32,
    phase: f32,
    warp_strength: f32,
) -> FxMat {
    let c = color.to_linear();
    let a = accent.to_linear();
    FxMat {
        data: FxUniform {
            color: Vec4::new(c.red, c.green, c.blue, opacity),
            accent: Vec4::new(a.red, a.green, a.blue, 0.0),
            params: Vec4::new(mode.index(), progress, phase, warp_strength),
        },
    }
}

/// Flat colour drawn in front of the whole world, for the stages over the doors.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct OnTopMat {
    #[uniform(0)]
    pub color: LinearRgba,
}

impl Material for OnTopMat {
    fn vertex_shader() -> ShaderRef {
        "embedded://live_shells/shading/on_top.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/shading/on_top.wesl".into()
    }

    // Neither pass would use the shader's own depth.
    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

pub fn plugin(app: &mut App) {
    embedded_asset!(app, "on_top.wesl");
    embedded_asset!(app, "ground.wesl");
    embedded_asset!(app, "ground_bake.wesl");
    embedded_asset!(app, "stone.wesl");
    embedded_asset!(app, "post.wesl");
    embedded_asset!(app, "clouds.wesl");
    embedded_asset!(app, "edition.wesl");
    embedded_asset!(app, "fx.wesl");
    embedded_asset!(app, "patch.wesl");
    embedded_asset!(app, "laser.wesl");
    app.add_plugins((
        MaterialPlugin::<Floor>::default(),
        MaterialPlugin::<StoneMat>::default(),
        MaterialPlugin::<CloudMat>::default(),
        MaterialPlugin::<EditionMat>::default(),
        MaterialPlugin::<OnTopMat>::default(),
        MaterialPlugin::<FxMat>::default(),
        MaterialPlugin::<PatchMat>::default(),
        MaterialPlugin::<LaserMat>::default(),
        FullscreenMaterialPlugin::<Film>::default(),
    ));
}
