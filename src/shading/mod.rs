//! The two custom shaders, both layered on `StandardMaterial` so Bevy still supplies the vertex
//! stage, shadows and material bindings: cel shading for things, and the floor.

use bevy::asset::embedded_asset;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::{ShaderRef, load_shader_library};

/// Most ponds and ripple rings the floor shader can show at once.
pub const PONDS: usize = 4;
pub const RINGS: usize = 16;

/// What almost everything solid is drawn with.
pub type Surface = ExtendedMaterial<StandardMaterial, Toon>;
pub type Floor = ExtendedMaterial<StandardMaterial, Ground>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct Toon {
    /// rgb: what the unlit side is multiplied by. a: strength of the bright edge.
    #[uniform(100)]
    pub shade: Vec4,
}

impl MaterialExtension for Toon {
    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/shading/toon.wesl".into()
    }
}

#[derive(ShaderType, Reflect, Debug, Clone, Default)]
pub struct GroundUniform {
    pub shade: Vec4,
    /// Ripple strength, crack strength, number of ponds, number of rings.
    pub marks: Vec4,
    pub water: Vec4,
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

pub fn plugin(app: &mut App) {
    load_shader_library!(app, "light.wesl");
    embedded_asset!(app, "toon.wesl");
    embedded_asset!(app, "ground.wesl");
    app.add_plugins((
        MaterialPlugin::<Surface>::default(),
        MaterialPlugin::<Floor>::default(),
    ));
}
