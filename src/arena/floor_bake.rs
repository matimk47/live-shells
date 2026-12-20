//! One-shot GPU bake of the static arena floor into albedo+occlusion and normal textures so
//! `ground.wesl` does a pair of texture taps per pixel instead of looping walls, pillars, inlays,
//! flagstones and moss Voronoi every frame.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{
    CachedPipelineState, PipelineCache, PipelineDescriptor, TextureFormat,
};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::shader::Shader;
use bevy::sprite_render::Material2dPlugin;

use crate::session::Session;
use crate::shading::{Floor, GroundBakeMat, GroundBakeUniform};
use crate::style::Style;

const ALBEDO_RES: u32 = 4096;
const NORMAL_RES: u32 = 4096;
const ALBEDO_LAYER: usize = 2;
const NORMAL_LAYER: usize = 3;
const BAKE_PAD: f32 = 1.0;

#[derive(Resource)]
struct FloorBakeState {
    albedo_tex: Handle<Image>,
    normal_tex: Handle<Image>,
    albedo_mat: Handle<GroundBakeMat>,
    normal_mat: Handle<GroundBakeMat>,
    albedo_cam: Entity,
    normal_cam: Entity,
    key: Option<BakeKey>,
    target_tick: u32,
    baking: Arc<AtomicBool>,
    render_ticks: Arc<AtomicU32>,
}

#[derive(Resource)]
struct BakeShaderWatch {
    shader: Handle<Shader>,
    baking: Arc<AtomicBool>,
    render_ticks: Arc<AtomicU32>,
}

#[derive(PartialEq, Eq, Clone, Copy)]
struct BakeKey {
    layout: u32,
    arena_version: u32,
    base: [u32; 3],
    shade: [u32; 3],
    trim: [u32; 3],
    moss: [u32; 4],
    cracks: u32,
    counts: [u32; 4],
}

fn bits3(v: Vec3) -> [u32; 3] {
    [
        (v.x * 1000.0) as i32 as u32,
        (v.y * 1000.0) as i32 as u32,
        (v.z * 1000.0) as i32 as u32,
    ]
}

fn bits4(v: Vec4) -> [u32; 4] {
    [
        (v.x * 1000.0) as i32 as u32,
        (v.y * 1000.0) as i32 as u32,
        (v.z * 1000.0) as i32 as u32,
        (v.w * 1000.0) as i32 as u32,
    ]
}

pub fn plugin(app: &mut App) {
    let baking = Arc::new(AtomicBool::new(false));
    let render_ticks = Arc::new(AtomicU32::new(0));
    let shader: Handle<Shader> = app
        .world()
        .resource::<AssetServer>()
        .load("embedded://live_shells/shading/ground_bake.wesl");
    app.insert_resource(BakeShaderWatch {
        shader: shader.clone(),
        baking: Arc::clone(&baking),
        render_ticks: Arc::clone(&render_ticks),
    })
    .add_plugins(Material2dPlugin::<GroundBakeMat>::default())
    .add_systems(Startup, setup)
    .add_systems(PostUpdate, sync_bake);

    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app
            .insert_resource(BakeShaderWatch {
                shader,
                baking,
                render_ticks,
            })
            .add_systems(
                Render,
                check_bake_ready
                    .in_set(RenderSystems::Render)
                    .after(bevy::render::renderer::render_system),
            );
    }
}

fn check_bake_ready(
    watch: Res<BakeShaderWatch>,
    pipeline_cache: Res<PipelineCache>,
    mut all_booted: Local<bool>,
) {
    if !watch.baking.load(Ordering::Relaxed) {
        return;
    }
    if !*all_booted {
        if pipeline_cache.waiting_pipelines().next().is_some() {
            return;
        }
        *all_booted = true;
    }
    let shader_id = watch.shader.id();
    let mut found = 0usize;
    let mut all_ok = true;
    for p in pipeline_cache.pipelines() {
        let is_bake = matches!(
            &p.descriptor,
            PipelineDescriptor::RenderPipelineDescriptor(desc)
                if desc.fragment.as_ref().is_some_and(|f| f.shader.id() == shader_id)
        );
        if is_bake {
            found += 1;
            if !matches!(p.state, CachedPipelineState::Ok(_)) {
                all_ok = false;
            }
        }
    }
    if found >= 2 && all_ok {
        watch.render_ticks.fetch_add(1, Ordering::Release);
    }
}

fn make_target(size: u32, format: TextureFormat) -> Image {
    let mut image = Image::new_target_texture(size, size, format, None);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    image
}

fn setup(
    mut commands: Commands,
    style: Res<Style>,
    watch: Res<BakeShaderWatch>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut bake_mats: ResMut<Assets<GroundBakeMat>>,
    mut floors: ResMut<Assets<Floor>>,
) {
    let albedo_tex = images.add(make_target(ALBEDO_RES, TextureFormat::Rgba8UnormSrgb));
    let normal_tex = images.add(make_target(NORMAL_RES, TextureFormat::Rgba8Unorm));
    let quad = meshes.add(Rectangle::new(2.0, 2.0));

    let albedo_mat = bake_mats.add(GroundBakeMat::default());
    let normal_mat = bake_mats.add(GroundBakeMat::default());

    let spawn_cam = |commands: &mut Commands, target: Handle<Image>, layer: usize| {
        commands
            .spawn((
                Camera2d,
                Camera {
                    order: -10,
                    is_active: false,
                    clear_color: ClearColorConfig::None,
                    ..default()
                },
                RenderTarget::Image(target.into()),
                Msaa::Off,
                Tonemapping::None,
                Projection::from(OrthographicProjection {
                    scaling_mode: bevy::camera::ScalingMode::Fixed {
                        width: 2.0,
                        height: 2.0,
                    },
                    ..OrthographicProjection::default_2d()
                }),
                RenderLayers::layer(layer),
            ))
            .id()
    };

    let albedo_cam = spawn_cam(&mut commands, albedo_tex.clone(), ALBEDO_LAYER);
    let normal_cam = spawn_cam(&mut commands, normal_tex.clone(), NORMAL_LAYER);

    commands.spawn((
        Mesh2d(quad.clone()),
        MeshMaterial2d(albedo_mat.clone()),
        RenderLayers::layer(ALBEDO_LAYER),
    ));
    commands.spawn((
        Mesh2d(quad),
        MeshMaterial2d(normal_mat.clone()),
        RenderLayers::layer(NORMAL_LAYER),
    ));

    if let Some(mut floor) = floors.get_mut(&style.ground) {
        floor.extension.albedo = Some(albedo_tex.clone());
        floor.extension.normal = Some(normal_tex.clone());
    }

    commands.insert_resource(FloorBakeState {
        albedo_tex,
        normal_tex,
        albedo_mat,
        normal_mat,
        albedo_cam,
        normal_cam,
        key: None,
        target_tick: 0,
        baking: Arc::clone(&watch.baking),
        render_ticks: Arc::clone(&watch.render_ticks),
    });
}

fn sync_bake(
    session: Res<Session>,
    style: Res<Style>,
    mut state: ResMut<FloorBakeState>,
    mut floors: ResMut<Assets<Floor>>,
    mut bake_mats: ResMut<Assets<GroundBakeMat>>,
    mut cameras: Query<&mut Camera>,
) {
    let (base_col, u) = {
        let Some(floor) = floors.get(&style.ground) else {
            return;
        };
        let base_lin = LinearRgba::from(floor.base.base_color);
        (base_lin, floor.extension.floor.clone())
    };

    let key = BakeKey {
        layout: session.layout,
        arena_version: session.game.arena.version,
        base: bits3(base_col.to_vec3()),
        shade: bits3(u.shade.truncate()),
        trim: bits3(u.trim.truncate()),
        moss: bits4(u.moss),
        cracks: (u.marks.y * 1000.0) as i32 as u32,
        counts: bits4(u.counts),
    };

    if state.key != Some(key) {
        let (min, max) = session.game.arena.bounds();
        let bake_min = min - Vec2::splat(BAKE_PAD);
        let bake_size = (max + Vec2::splat(BAKE_PAD) - bake_min).max(Vec2::splat(2.0));
        let bounds = Vec4::new(bake_min.x, bake_min.y, bake_size.x, bake_size.y);
        let inv = Vec4::new(bake_min.x, bake_min.y, 1.0 / bake_size.x, 1.0 / bake_size.y);

        let common = GroundBakeUniform {
            base: base_col.to_vec3().extend(0.0),
            bounds,
            shade: u.shade,
            marks: u.marks,
            trim: u.trim,
            moss: u.moss,
            counts: u.counts,
            ponds: u.ponds,
            edges: u.edges,
            posts: u.posts,
            designs: u.designs,
            cuts: u.cuts,
        };
        if let Some(mut mat) = bake_mats.get_mut(&state.albedo_mat) {
            mat.data = common.clone();
        }
        if let Some(mut mat) = bake_mats.get_mut(&state.normal_mat) {
            let mut n = common;
            n.base.w = 1.0;
            mat.data = n;
        }
        if let Some(mut floor) = floors.get_mut(&style.ground) {
            floor.extension.floor.bake_bounds = inv;
            if floor.extension.albedo.is_none() {
                floor.extension.albedo = Some(state.albedo_tex.clone());
                floor.extension.normal = Some(state.normal_tex.clone());
            }
        }
        state.key = Some(key);
        let now = state.render_ticks.load(Ordering::Acquire);
        state.target_tick = now.saturating_add(4);
    }

    let now = state.render_ticks.load(Ordering::Acquire);
    let active = now < state.target_tick;
    state.baking.store(active, Ordering::Relaxed);
    for entity in [state.albedo_cam, state.normal_cam] {
        if let Ok(mut cam) = cameras.get_mut(entity)
            && cam.is_active != active
        {
            cam.is_active = active;
        }
    }
}
