//! Custom shaders: PBR ground plane (`ground.wesl`) with architectural travertine inlays,
//! wind-rippled sand, stone cracks and shallow pools, plus subtle post-processing (`post.wesl`).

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

/// Most ponds and ripple rings the floor shader can show at once.
pub const PONDS: usize = 4;
pub const RINGS: usize = 16;

/// Physically based surface material shared across ruins, constructs, skater and shells.
pub type Surface = StandardMaterial;
pub type Floor = ExtendedMaterial<StandardMaterial, Ground>;

/// Uniforms for the procedural billowing cloud-sea shader.
#[derive(ShaderType, Reflect, Debug, Clone, Default)]
pub struct CloudUniform {
    /// rgb: sunlit cloud crest colour, a: elapsed seconds.
    pub crest: Vec4,
    /// rgb: shaded cloud trough colour, a: arena outer radius for contact mist.
    pub trough: Vec4,
    /// rgb: horizon mist/fog colour, a: unused.
    pub horizon: Vec4,
    /// xy: sun direction on XZ plane (towards sun), zw: arena center XZ.
    pub sun: Vec4,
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
}

#[derive(ShaderType, Reflect, Debug, Clone, Default)]
pub struct GroundUniform {
    /// rgb: shadow/slate accent tint for inlaid grooves and recessed stone.
    pub shade: Vec4,
    /// Ripple strength, crack strength, number of ponds, number of rings.
    pub marks: Vec4,
    /// Shallow pool colour.
    pub water: Vec4,
    /// Warm brass/bronze inlay colour.
    pub trim: Vec4,
    /// Centre x and z, radius.
    pub ponds: [Vec4; PONDS],
    /// Centre x and z, age in seconds, strength.
    pub rings: [Vec4; RINGS],
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct Ground {
    #[uniform(100)]
    pub floor: GroundUniform,
}

impl MaterialExtension for Ground {
    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/shading/ground.wesl".into()
    }
}

/// Subtle film grain and soft vignette scheduled after tonemapping.
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType, Default)]
#[extract_app(RenderApp)]
pub struct Film {
    /// x: elapsed seconds, y: grain strength, z: vignette strength, w: unused.
    pub params: Vec4,
}

impl FullscreenMaterial for Film {
    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/shading/post.wesl".into()
    }

    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(Core3dSystems::PostProcess).after(tonemapping)
    }
}

pub fn plugin(app: &mut App) {
    embedded_asset!(app, "ground.wesl");
    embedded_asset!(app, "post.wesl");
    embedded_asset!(app, "clouds.wesl");
    app.add_plugins((
        MaterialPlugin::<Floor>::default(),
        MaterialPlugin::<CloudMat>::default(),
        FullscreenMaterialPlugin::<Film>::default(),
    ));
}
