//! The pieces every screen is built from: slabs of dark carved stone with a bronze inlay that is
//! lit in places, the game's faceted gems, and the round seals that hold shell icons. All of
//! them are drawn by `slab.wesl`. The icons are drawn in `icons/*.svg`; after changing one, run
//! `rsvg-convert -w 128 -h 128 NAME.svg -o NAME.png` beside it.

use std::collections::HashMap;

use bevy::asset::embedded_asset;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::window::PrimaryWindow;

use super::{TEXT_BRASS, TEXT_DARK, TEXT_IVORY, UiFonts};

pub const GEM_TEAL: Color = Color::srgb_u8(0x2E, 0xE6, 0xD6);
pub const GEM_GOLD: Color = Color::srgb_u8(0xFF, 0xD1, 0x66);
pub const GEM_ROSE: Color = Color::srgb_u8(0xFF, 0x5A, 0x6E);
pub const GEM_CORAL: Color = Color::srgb_u8(0xFF, 0x7B, 0x54);
/// An empty socket where a gem would sit.
pub const GEM_SOCKET: Color = Color::srgb_u8(0x4E, 0x3D, 0x37);

const ICONS: [&str; 8] = [
    "arc_shell",
    "curved_shell",
    "heavy_slug",
    "kinetic_standard",
    "petal",
    "prism_shell",
    "tether_shell",
    "vortex_shell",
];

/// What a slab is for, which settles its stone and how it is cut.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Slab {
    /// The face of a dialog.
    Panel,
    /// The sandstone block a heading is carved on.
    Plaque,
    /// A row, tab or card at rest.
    Tile,
    /// The one under the focus: the same tile in sunlit sandstone.
    Lit,
    /// Something earned, faced in brass.
    Earned,
    /// Something being carried.
    Grab,
    /// Somewhere it could be put down.
    Drop,
    /// A small tag over the world.
    Chip,
    /// A key or button.
    Cap,
    /// A recess cut into a panel.
    Well,
    /// A recess being typed into.
    WellOn,
}

impl Slab {
    const ALL: [Self; 11] = [
        Self::Panel,
        Self::Plaque,
        Self::Tile,
        Self::Lit,
        Self::Earned,
        Self::Grab,
        Self::Drop,
        Self::Chip,
        Self::Cap,
        Self::Well,
        Self::WellOn,
    ];

    /// How far the block's edge shows below its face.
    pub fn depth(self) -> f32 {
        match self {
            Self::Panel => 8.0,
            Self::Plaque => 5.0,
            Self::Chip | Self::Cap => 2.5,
            Self::Well | Self::WellOn => 0.0,
            Self::Tile | Self::Lit | Self::Earned | Self::Grab | Self::Drop => 3.0,
        }
    }

    /// Padding that keeps what a slab holds on its face, clear of the edge below.
    pub fn pad(self, x: f32, y: f32) -> UiRect {
        UiRect::new(px(x), px(x), px(y), px(y + self.depth()))
    }

    fn stone(self) -> SlabUniform {
        // Face, lit bevel, shaded bevel and edge.
        let [face, lit, shade, side] = match self {
            Self::Panel => [0x2B201F, 0x6E5648, 0x1A1212, 0x0D0808],
            Self::Plaque => [0xE3AE80, 0xFFDDB2, 0xBE7E5E, 0x7C4744],
            Self::Tile => [0x40312D, 0x6B5447, 0x2B201E, 0x150D0D],
            Self::Lit => [0xF0C28E, 0xFFE6BE, 0xC98A62, 0x8A5046],
            Self::Earned => [0x54402F, 0xA07B4C, 0x3A2A22, 0x1C1210],
            Self::Grab => [0x6A4A26, 0xFFD166, 0x46301C, 0x2A1C12],
            Self::Drop => [0x1F4F55, 0x2EE6D6, 0x17383F, 0x0E2329],
            Self::Chip => [0x271C1B, 0x5E493D, 0x181110, 0x0D0808],
            Self::Cap => [0x453530, 0x7A6050, 0x2E2220, 0x0D0808],
            // Lit from above, a recess is dark along its top and pale along its foot.
            Self::Well | Self::WellOn => [0x1B1313, 0x0F0909, 0x58443A, 0x1B1313],
        };
        let inlay = match self {
            Self::Panel => Some((0xC2954F, 9.0)),
            Self::Plaque => Some((0xA86F50, 5.0)),
            Self::Earned => Some((0xC49E5A, 4.5)),
            Self::WellOn => Some((0x2EE6D6, 3.0)),
            Self::Chip => Some((0x8A6A3C, 3.2)),
            _ => None,
        };
        let (chamfer, bevel, crease) = match self {
            Self::Panel => (20.0, 3.5, 0.0),
            Self::Plaque => (40.0, 3.5, 0.3),
            Self::Chip => (7.0, 1.4, 0.0),
            Self::Cap => (3.0, 1.2, 0.0),
            Self::Well | Self::WellOn => (6.0, 2.0, 0.0),
            Self::Tile | Self::Lit | Self::Earned | Self::Grab | Self::Drop => (13.0, 2.2, 0.0),
        };
        let alpha = if self == Self::Chip { 0.93 } else { 1.0 };
        let paint = |hex: u32| {
            let [_, r, g, b] = hex.to_be_bytes();
            linear(Color::srgb_u8(r, g, b).with_alpha(alpha))
        };
        SlabUniform {
            face: paint(face),
            lit: paint(lit),
            shade: paint(shade),
            side: paint(side),
            inlay: inlay.map_or(Vec4::ZERO, |(hex, _)| paint(hex)),
            cut: Vec4::new(
                chamfer,
                bevel,
                self.depth(),
                inlay.map_or(0.0, |(_, at)| at),
            ),
            tune: Vec4::new(
                1.0,
                crease,
                0.0,
                if matches!(self, Self::Panel | Self::Chip) {
                    1.0
                } else {
                    0.0
                },
            ),
            glow: if self == Self::Panel {
                linear(GEM_TEAL)
            } else {
                Vec4::ZERO
            },
        }
    }
}

fn linear(color: Color) -> Vec4 {
    let c = color.to_linear();
    Vec4::new(c.red, c.green, c.blue, c.alpha)
}

/// A gem of one colour: its four faces are that colour under more and less light.
fn facets(color: Color, size: f32, charged: bool) -> SlabUniform {
    let base = color.to_srgba();
    let toward = |to: f32, by: f32| {
        linear(Color::srgba(
            base.red + (to - base.red) * by,
            base.green + (to - base.green) * by,
            base.blue + (to - base.blue) * by,
            base.alpha,
        ))
    };
    // An empty socket is a hole, so it catches little light.
    let shine = if color == GEM_SOCKET { 0.1 } else { 0.62 };
    SlabUniform {
        face: linear(color),
        lit: toward(1.0, shine),
        shade: toward(0.0, 0.42),
        side: toward(0.0, 0.66),
        inlay: if charged {
            linear(GEM_GOLD)
        } else {
            Vec4::ZERO
        },
        cut: Vec4::new(size, size, gem_depth(size), 0.0),
        tune: Vec4::new(
            1.0,
            0.0,
            if charged {
                (size * 0.075).min(2.0)
            } else {
                0.0
            },
            0.0,
        ),
        glow: Vec4::ZERO,
    }
}

/// The seal round a shell's icon: whether it is the next to fire, waiting, or out in the room.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seal {
    Next,
    Ready,
    Out,
}

/// How much wider a charged seal's node is, to hold its rays.
const RAYS: f32 = 1.42;

/// The node for a seal. The ring is `size` across whether or not it is charged.
pub fn seal_node(size: f32, charged: bool) -> Node {
    gem_node(if charged { size * RAYS } else { size })
}

/// The share of a seal's node that its icon fills.
pub fn seal_icon(charged: bool) -> Node {
    icon_node(if charged { 0.7 / RAYS } else { 0.7 })
}

/// `charged` marks a perfect catch: a gold ring and slots on a gold sunburst. The change of
/// shape is what reads, since some shells are yellow anyway.
fn seal(color: Color, size: f32, state: Seal, charged: bool) -> SlabUniform {
    let hex = |hex: u32| {
        let [_, r, g, b] = hex.to_be_bytes();
        Color::srgb_u8(r, g, b)
    };
    let tint = |base: u32, by: f32| linear(hex(base).mix(&color, by));
    let ([face, lit], [metal, dull]) = match state {
        Seal::Next => (
            [tint(0x2A1F1D, 0.2), tint(0x3D2F2A, 0.28)],
            [0xF2CB82, 0x9A6A35],
        ),
        Seal::Ready => (
            [tint(0x2A1F1D, 0.06), tint(0x3A2C28, 0.1)],
            [0xB48A4E, 0x6E4C2A],
        ),
        Seal::Out => (
            [tint(0x1C1413, 0.0), tint(0x231917, 0.0)],
            [0x5C483C, 0x3A2C26],
        ),
    };
    let (rays, depth) = if charged {
        (size * (RAYS - 1.0) * 0.5, gem_depth(size * RAYS))
    } else {
        (0.0, gem_depth(size))
    };
    let (metal, dull) = if charged {
        (0xFFC93C, 0xC77F1E)
    } else {
        (metal, dull)
    };
    SlabUniform {
        face,
        lit,
        shade: linear(hex(dull)),
        side: linear(hex(0x0D0808)),
        inlay: linear(hex(metal)),
        cut: Vec4::new(0.0, (size * 0.055).max(1.6), depth, 0.0),
        tune: Vec4::new(1.0, 0.0, rays, 2.0),
        glow: match (charged, state) {
            (true, _) => linear(hex(0xFFF0B8)),
            (_, Seal::Out) => linear(hex(0x1C1413)),
            _ => linear(color.mix(&Color::WHITE, 0.15)),
        },
    }
}

/// The colour an icon is painted in, which its drawing shades.
pub fn icon_ink(color: Color, state: Seal) -> Color {
    match state {
        Seal::Out => color.mix(&GEM_SOCKET, 0.75),
        _ => color.mix(&TEXT_IVORY, 0.16),
    }
}

fn gem_depth(size: f32) -> f32 {
    (size * 0.13).max(1.5)
}

#[derive(ShaderType, Reflect, Debug, Clone, Default, PartialEq)]
pub struct SlabUniform {
    face: Vec4,
    lit: Vec4,
    shade: Vec4,
    side: Vec4,
    inlay: Vec4,
    cut: Vec4,
    tune: Vec4,
    glow: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct SlabMaterial {
    #[uniform(0)]
    data: SlabUniform,
}

impl UiMaterial for SlabMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://live_shells/ui/slab.wesl".into()
    }
}

/// The handles every screen shares, so that none of them makes its own stone.
#[derive(Resource, Default)]
pub struct Kit {
    slabs: HashMap<Slab, Handle<SlabMaterial>>,
    gems: HashMap<(u32, u32), Handle<SlabMaterial>>,
    icons: HashMap<&'static str, Handle<Image>>,
    /// Physical pixels to a UI pixel, which the shader needs to cut in UI pixels.
    scale: f32,
}

impl Kit {
    pub fn slab(&self, slab: Slab) -> MaterialNode<SlabMaterial> {
        MaterialNode(self.slabs.get(&slab).cloned().unwrap_or_default())
    }

    /// The drawing for a shell, or for anything else in `icons/`.
    pub fn icon(&self, id: &str) -> Handle<Image> {
        self.icons
            .get(id)
            .or_else(|| self.icons.get("kinetic_standard"))
            .cloned()
            .unwrap_or_default()
    }

    /// A seal of its own, since it changes as play goes on.
    pub fn own_seal(
        &self,
        materials: &mut Assets<SlabMaterial>,
        color: Color,
        size: f32,
        state: Seal,
        charged: bool,
    ) -> MaterialNode<SlabMaterial> {
        let mut data = seal(color, size, state, charged);
        data.tune.x = self.scale;
        MaterialNode(materials.add(SlabMaterial { data }))
    }

    /// Redraws a seal made by [`Kit::own_seal`].
    pub fn reseal(
        &self,
        materials: &mut Assets<SlabMaterial>,
        node: &MaterialNode<SlabMaterial>,
        color: Color,
        size: f32,
        state: Seal,
        charged: bool,
    ) {
        let mut wanted = seal(color, size, state, charged);
        wanted.tune.x = self.scale;
        self.replace(materials, node, wanted);
    }

    fn replace(
        &self,
        materials: &mut Assets<SlabMaterial>,
        node: &MaterialNode<SlabMaterial>,
        wanted: SlabUniform,
    ) {
        let changed = materials.get(&node.0).is_some_and(|m| m.data != wanted);
        if changed && let Some(mut material) = materials.get_mut(&node.0) {
            material.data = wanted;
        }
    }

    /// A gem of `color` to fill a node made by [`gem_node`] with the same `size`.
    pub fn gem(
        &mut self,
        materials: &mut Assets<SlabMaterial>,
        color: Color,
        size: f32,
    ) -> MaterialNode<SlabMaterial> {
        let key = (color.to_srgba().to_u8_array(), size.round() as u32);
        let key = (u32::from_be_bytes(key.0), key.1);
        let scale = self.scale;
        let handle = self.gems.entry(key).or_insert_with(|| {
            let mut data = facets(color, size, false);
            data.tune.x = scale;
            materials.add(SlabMaterial { data })
        });
        MaterialNode(handle.clone())
    }

    /// A gem of its own, for one that changes colour as play goes on.
    pub fn own_gem(
        &self,
        materials: &mut Assets<SlabMaterial>,
        color: Color,
        size: f32,
        charged: bool,
    ) -> MaterialNode<SlabMaterial> {
        let mut data = facets(color, size, charged);
        data.tune.x = self.scale;
        MaterialNode(materials.add(SlabMaterial { data }))
    }

    /// Repaints a gem made by [`Kit::own_gem`].
    pub fn repaint(
        &self,
        materials: &mut Assets<SlabMaterial>,
        node: &MaterialNode<SlabMaterial>,
        color: Color,
        size: f32,
        charged: bool,
    ) {
        let mut wanted = facets(color, size, charged);
        wanted.tune.x = self.scale;
        self.replace(materials, node, wanted);
    }
}

/// The square a gem sits in, with room for its edge below.
pub fn gem_node(size: f32) -> Node {
    Node {
        width: px(size),
        height: px(size + gem_depth(size)),
        flex_shrink: 0.0,
        ..default()
    }
}

/// An icon filling `share` of the seal it is the child of.
fn icon_node(share: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        width: percent(share * 100.0),
        aspect_ratio: Some(1.0),
        left: percent((1.0 - share) * 50.0),
        top: percent((1.0 - share) * 44.0),
        ..default()
    }
}

/// What a system needs to cut new pieces as well as use the shared ones.
#[derive(SystemParam)]
pub struct Art<'w> {
    pub kit: ResMut<'w, Kit>,
    pub materials: ResMut<'w, Assets<SlabMaterial>>,
}

impl Art<'_> {
    pub fn slab(&self, slab: Slab) -> MaterialNode<SlabMaterial> {
        self.kit.slab(slab)
    }

    pub fn gem_material(&mut self, color: Color, size: f32) -> MaterialNode<SlabMaterial> {
        self.kit.gem(&mut self.materials, color, size)
    }

    /// A gem standing by itself.
    pub fn gem(&mut self, commands: &mut Commands, color: Color, size: f32) -> Entity {
        let material = self.gem_material(color, size);
        commands.spawn((gem_node(size), material)).id()
    }
}

/// Lettering on stone, which needs no shadow to be read.
pub fn text(
    commands: &mut Commands,
    font: &Handle<Font>,
    text: &str,
    size: f32,
    color: Color,
) -> Entity {
    commands
        .spawn((
            Text::new(text),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(color),
        ))
        .id()
}

/// A sandstone block with a heading carved into it.
pub fn plaque(
    commands: &mut Commands,
    kit: &Kit,
    fonts: &UiFonts,
    text: &str,
    size: f32,
) -> Entity {
    let block = commands
        .spawn((
            Node {
                padding: Slab::Plaque.pad(size * 1.2, size * 0.2),
                ..default()
            },
            kit.slab(Slab::Plaque),
        ))
        .id();
    commands.entity(block).with_child((
        Text::new(text),
        TextFont {
            font: fonts.display.clone().into(),
            font_size: FontSize::Px(size),
            ..default()
        },
        bevy::text::LetterSpacing::Px(2.0),
        TextColor(TEXT_DARK),
        // Light catching the lower lip of the cut.
        TextShadow {
            offset: Vec2::new(0.0, 1.0),
            color: Color::srgba(1.0, 0.93, 0.8, 0.5),
        },
    ));
    block
}

/// A plaque set over the top edge of a panel.
pub fn heading(
    commands: &mut Commands,
    kit: &Kit,
    fonts: &UiFonts,
    panel: Entity,
    text: &str,
    size: f32,
) {
    let rail = commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: px(-size * 0.85),
            left: px(0),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .id();
    let block = plaque(commands, kit, fonts, text, size);
    commands.entity(rail).add_child(block);
    commands.entity(panel).add_child(rail);
}

/// A key or button, as a small stone cap. Returns the cap and the lettering on it.
pub fn keycap(
    commands: &mut Commands,
    kit: &Kit,
    fonts: &UiFonts,
    key: &str,
    size: f32,
) -> (Entity, Entity) {
    let cap = commands
        .spawn((
            Node {
                padding: Slab::Cap.pad(size * 0.55, 0.0),
                min_width: px(size * 1.9),
                justify_content: JustifyContent::Center,
                ..default()
            },
            kit.slab(Slab::Cap),
        ))
        .id();
    let text = commands
        .spawn((
            Text::new(key),
            TextFont {
                font: fonts.ui.clone().into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(TEXT_BRASS),
        ))
        .id();
    commands.entity(cap).add_child(text);
    (cap, text)
}

/// A row of keys and what each does, along the foot of a dialog.
#[derive(Component)]
pub struct Legend(pub String);

/// Keys and their meanings, written `KEY meaning` and parted by `·`.
pub fn legend(commands: &mut Commands, kit: &Kit, fonts: &UiFonts, line: &str) -> Entity {
    let row = commands
        .spawn((
            Legend(line.to_owned()),
            Node {
                column_gap: px(16),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_wrap: FlexWrap::Wrap,
                row_gap: px(4),
                ..default()
            },
        ))
        .id();
    fill_legend(commands, kit, fonts, row, line);
    row
}

fn fill_legend(commands: &mut Commands, kit: &Kit, fonts: &UiFonts, row: Entity, line: &str) {
    for part in line.split('·') {
        let part = part.trim();
        let (key, does) = part.split_once("  ").unwrap_or((part, ""));
        let pair = commands
            .spawn(Node {
                column_gap: px(6),
                align_items: AlignItems::Center,
                ..default()
            })
            .id();
        let (cap, _) = keycap(commands, kit, fonts, key.trim(), 11.0);
        commands.entity(pair).add_child(cap);
        commands.entity(pair).with_child((
            Text::new(does.trim()),
            TextFont {
                font: fonts.ui.clone().into(),
                font_size: FontSize::Px(11.5),
                ..default()
            },
            TextColor(TEXT_IVORY.with_alpha(0.62)),
        ));
        commands.entity(row).add_child(pair);
    }
}

/// Redraws a legend whose line has changed, as when a pad is picked up.
pub fn set_legend(
    commands: &mut Commands,
    kit: &Kit,
    fonts: &UiFonts,
    row: Entity,
    legend: &mut Legend,
    line: &str,
) {
    if legend.0 == line {
        return;
    }
    legend.0 = line.to_owned();
    commands.entity(row).despawn_related::<Children>();
    fill_legend(commands, kit, fonts, row, line);
}

fn cut_stone(
    mut kit: ResMut<Kit>,
    mut materials: ResMut<Assets<SlabMaterial>>,
    assets: Res<AssetServer>,
) {
    for id in ICONS {
        let path = format!("embedded://live_shells/ui/icons/{id}.png");
        kit.icons.insert(id, assets.load(path));
    }
    kit.scale = 1.0;
    for slab in Slab::ALL {
        let handle = materials.add(SlabMaterial { data: slab.stone() });
        kit.slabs.insert(slab, handle);
    }
}

/// Keeps the cuts the same size in UI pixels on any screen.
fn scale_stone(
    window: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Res<UiScale>,
    mut kit: ResMut<Kit>,
    mut materials: ResMut<Assets<SlabMaterial>>,
) {
    let Ok(window) = window.single() else {
        return;
    };
    let scale = ui_scale.0 * window.scale_factor();
    if (scale - kit.scale).abs() < 0.001 {
        return;
    }
    kit.scale = scale;
    for (_, material) in materials.iter_mut() {
        material.data.tune.x = scale;
    }
}

pub fn plugin(app: &mut App) {
    embedded_asset!(app, "slab.wesl");
    embedded_asset!(app, "icons/arc_shell.png");
    embedded_asset!(app, "icons/curved_shell.png");
    embedded_asset!(app, "icons/heavy_slug.png");
    embedded_asset!(app, "icons/kinetic_standard.png");
    embedded_asset!(app, "icons/petal.png");
    embedded_asset!(app, "icons/prism_shell.png");
    embedded_asset!(app, "icons/tether_shell.png");
    embedded_asset!(app, "icons/vortex_shell.png");
    app.add_plugins(UiMaterialPlugin::<SlabMaterial>::default())
        .init_resource::<Kit>()
        .add_systems(PreStartup, cut_stone)
        .add_systems(PostUpdate, scale_stone);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charge_alone_toggles_the_outline_without_recolouring_the_gem() {
        let kit = Kit::default();
        let mut materials = Assets::default();
        let gem = kit.own_gem(&mut materials, GEM_TEAL, 19.0, false);
        for charged in [true, false] {
            kit.repaint(&mut materials, &gem, GEM_TEAL, 19.0, charged);
            let data = &materials.get(&gem.0).unwrap().data;
            assert_eq!(data.face, linear(GEM_TEAL));
            assert_eq!(data.tune.z > 0.0, charged);
            assert_eq!(
                data.inlay,
                if charged {
                    linear(GEM_GOLD)
                } else {
                    Vec4::ZERO
                }
            );
        }
    }
}
