//! Shared materials, recoloured when the region changes.

use std::collections::HashMap;

use bevy::prelude::*;
use sim::content::Palette;

use crate::GameContent;
use crate::session::Session;

/// Gold core of a supercharged shell.
const GOLD: &str = "#FFD166";

#[derive(Resource)]
pub struct Style {
    pub ground: Handle<StandardMaterial>,
    pub wall: Handle<StandardMaterial>,
    pub wall_top: Handle<StandardMaterial>,
    pub player: Handle<StandardMaterial>,
    pub shell: Handle<StandardMaterial>,
    pub shell_next: Handle<StandardMaterial>,
    pub recall: Handle<StandardMaterial>,
    pub gold: Handle<StandardMaterial>,
    pub target: Handle<StandardMaterial>,
    pub flash: Handle<StandardMaterial>,
    pub contact_shadow: Handle<StandardMaterial>,
    /// Deep indigo for eyes, pits and outlines; never pure black.
    pub ink: Handle<StandardMaterial>,
    pub wood: Handle<StandardMaterial>,
    pub recall_color: Color,
    pub shell_color: Color,
    pub telegraph_color: Color,
    pub water_color: Color,
}

/// Materials for colours that come from content files, made once each.
#[derive(Resource, Default)]
pub struct Tints(HashMap<([u8; 3], u8), Handle<StandardMaterial>>);

impl Tints {
    /// `glow` is emissive strength in tenths.
    pub fn get(
        &mut self,
        materials: &mut Assets<StandardMaterial>,
        rgb: [u8; 3],
        glow: u8,
    ) -> Handle<StandardMaterial> {
        self.0
            .entry((rgb, glow))
            .or_insert_with(|| materials.add(glowing(color(rgb), f32::from(glow) / 10.0)))
            .clone()
    }
}

pub fn color([r, g, b]: [u8; 3]) -> Color {
    Color::srgb_u8(r, g, b)
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Tints>()
        .add_systems(PreStartup, create)
        .add_systems(Update, recolor);
}

fn create(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    let mut new = || materials.add(StandardMaterial::default());
    commands.insert_resource(Style {
        ground: new(),
        wall: new(),
        wall_top: new(),
        player: new(),
        shell: new(),
        shell_next: new(),
        recall: new(),
        gold: new(),
        target: new(),
        flash: new(),
        contact_shadow: new(),
        ink: new(),
        wood: new(),
        recall_color: Color::WHITE,
        shell_color: Color::WHITE,
        telegraph_color: Color::WHITE,
        water_color: Color::WHITE,
    });
}

fn hex(value: &str) -> Color {
    Srgba::hex(value)
        .unwrap_or_else(|e| {
            warn!("bad colour {value:?}: {e}");
            Srgba::rgb(1.0, 0.0, 1.0)
        })
        .into()
}

fn matte(color: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: color,
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    }
}

/// Interactive things glow so they stand out from the muted environment.
fn glowing(color: Color, strength: f32) -> StandardMaterial {
    StandardMaterial {
        emissive: color.to_linear() * strength,
        ..matte(color)
    }
}

fn recolor(
    session: Res<Session>,
    content: Res<GameContent>,
    mut style: ResMut<Style>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
    mut shown: Local<Option<usize>>,
) {
    if *shown == Some(session.region) {
        return;
    }
    *shown = Some(session.region);
    let Some(region) = content.0.content.regions.get(session.region) else {
        return;
    };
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

    style.recall_color = hex(recall);
    style.shell_color = hex(shell);
    style.telegraph_color = hex(telegraph);
    style.water_color = hex(water.as_deref().unwrap_or(accent));
    let mut set = |handle: &Handle<StandardMaterial>, material: StandardMaterial| {
        if let Some(mut slot) = materials.get_mut(handle) {
            *slot = material;
        }
    };
    set(&style.ground, matte(hex(ground)));
    set(&style.wall, matte(hex(wall)));
    set(&style.wall_top, matte(hex(wall_top)));
    set(&style.player, glowing(hex(player), 0.45));
    set(&style.shell, glowing(hex(shell), 0.7));
    set(&style.shell_next, glowing(hex(shell), 1.6));
    set(&style.recall, glowing(hex(recall), 1.2));
    set(&style.gold, glowing(hex(GOLD), 1.6));
    set(&style.target, glowing(hex(telegraph), 0.35));
    set(&style.flash, glowing(Color::WHITE, 2.0));
    set(&style.ink, matte(hex("#1E1B2E")));
    set(&style.wood, matte(hex("#8A5A3B")));
    set(
        &style.contact_shadow,
        StandardMaterial {
            base_color: hex(shadow).with_alpha(0.55),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        },
    );
    // Ambient light carries the palette's shadow tint into unlit faces.
    commands.insert_resource(GlobalAmbientLight {
        color: hex(shadow).mix(&Color::WHITE, 0.45),
        brightness: 600.0,
        ..default()
    });
    commands.insert_resource(ClearColor(hex(wall).mix(&hex(shadow), 0.6)));
}
