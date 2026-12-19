use std::collections::BTreeMap;

use serde::Deserialize;

/// Free-form numbers interpreted by the behaviour named in `behavior_id`.
pub type Params = BTreeMap<String, f32>;

/// Ground-plane coordinate `(x, z)` in metres.
pub type Point = (f32, f32);

/// Universal interaction tags. Cross-interactions go through these, never through IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tag {
    Bouncy,
    Conductive,
    Breakable,
    Explosive,
    Movable,
    Heavy,
    Magnetic,
    Reflector,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weighted {
    pub id: String,
    pub weight: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionDefinition {
    pub id: String,
    pub name: String,
    pub palette: Palette,
    pub environment: Environment,
    pub scale: MusicalScale,
    pub pools: Pools,
}

/// `#RRGGBB` strings. The interactive colours default to the Region 1 values.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    pub ground: String,
    pub wall: String,
    pub wall_top: String,
    pub shadow: String,
    pub accent: String,
    #[serde(default)]
    pub water: Option<String>,
    #[serde(default = "player_ivory")]
    pub player: String,
    #[serde(default = "shell_turquoise")]
    pub shell: String,
    #[serde(default = "recall_coral")]
    pub recall: String,
    #[serde(default = "telegraph_rose")]
    pub telegraph: String,
    /// Plants, and the growth between flagstones.
    #[serde(default = "foliage_green")]
    pub foliage: String,
    /// The lit tips of plants, and blossoms.
    #[serde(default = "foliage_gold")]
    pub foliage_tip: String,
    /// The drop around the arena, far below.
    #[serde(default = "sky_deep")]
    pub sky: String,
    /// The haze the drop fades into.
    #[serde(default = "sky_haze")]
    pub horizon: String,
    /// Lanterns, runes and other things that shine.
    #[serde(default = "glow_amber")]
    pub glow: String,
}

fn player_ivory() -> String {
    "#FAF7F0".into()
}
fn shell_turquoise() -> String {
    "#2EE6D6".into()
}
fn recall_coral() -> String {
    "#FF7B54".into()
}
fn telegraph_rose() -> String {
    "#F26C6C".into()
}
fn foliage_green() -> String {
    "#4E7A45".into()
}
fn foliage_gold() -> String {
    "#C9D46A".into()
}
fn sky_deep() -> String {
    "#141026".into()
}
fn sky_haze() -> String {
    "#6A4C7A".into()
}
fn glow_amber() -> String {
    "#FFB45C".into()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    pub ripple: f32,
    pub cracks: f32,
    pub friction: f32,
    pub fog: f32,
    pub sun_azimuth_deg: f32,
    pub sun_elevation_deg: f32,
    pub motes: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MusicalScale {
    pub root_hz: f32,
    /// Semitone offsets from the root; five for a pentatonic scale.
    pub semitones: Vec<u8>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pools {
    pub shapes: Vec<Weighted>,
    pub stamps: Vec<Weighted>,
    pub hazards: Vec<Weighted>,
    pub enemies: Vec<Weighted>,
    pub wardens: Vec<Weighted>,
    pub shells: Vec<Weighted>,
    pub mods: Vec<Weighted>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeDefinition {
    pub id: String,
    /// Playable outline, counter-clockwise seen from above with +x right and +z towards the camera.
    pub boundary: Vec<Point>,
    pub obstacles: Vec<Obstacle>,
    pub entrance: Point,
    pub exits: Vec<Point>,
    /// Shallow water painted on the floor. It looks wet and changes nothing.
    #[serde(default)]
    pub water: Vec<Pond>,
    /// Interactive ground patches & floor traps (ice, tar, boost strips, spike grates).
    #[serde(default)]
    pub patches: Vec<GroundPatch>,
}

/// Most ponds a shape may have; the floor shader holds this many.
pub const MAX_PONDS: usize = 4;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pond {
    pub center: Point,
    pub radius: f32,
}

/// Architectural wall material / interaction class.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum WallKind {
    #[default]
    Stone,
    /// High-elasticity prism wall: boosts shell speed, costs no bounce, turns enemy shots friendly.
    Mirror,
    /// Fractured masonry: shatters under shells, blasts, or heavy boulders to open shortcuts.
    Cracked,
    /// Bronze lattice: blocks bodies/walkers while letting shells, shards, shots, and sight through.
    Grate,
}

/// Interactive floor surface / trap kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum PatchKind {
    /// Low-friction glacial slab: long slick drifts and sliding momentum.
    Ice,
    /// Viscous amber tar: slows walkers and skating (dash breaks through).
    Tar,
    /// Directional slipstream conduit: accelerates bodies and passing shells along `dir`.
    Boost,
    /// Pressure-triggered bronze spike grate: telegraphs then erupts to hurt bodies.
    Spike,
}

/// One rectangular interactive floor patch or trap.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundPatch {
    pub kind: PatchKind,
    pub center: Point,
    pub half: Point,
    #[serde(default)]
    pub rotation_deg: f32,
    /// Direction vector used by `PatchKind::Boost` (normalized at runtime).
    #[serde(default)]
    pub dir: Option<Point>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Obstacle {
    Pillar {
        center: Point,
        radius: f32,
    },
    Wall {
        points: Vec<Point>,
        #[serde(default)]
        kind: WallKind,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StampDefinition {
    pub id: String,
    pub footprint_radius: f32,
    pub items: Vec<StampItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StampItem {
    pub hazard: String,
    pub offset: Point,
    #[serde(default)]
    pub rotation_deg: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShellDefinition {
    pub id: String,
    pub name: String,
    pub behavior_id: String,
    pub tags: Vec<Tag>,
    pub speed_scale: f32,
    pub damage: f32,
    pub mass: f32,
    pub max_bounces: u32,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub params: Params,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModDefinition {
    pub id: String,
    pub name: String,
    pub behavior_id: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub params: Params,
}

/// A hazard, enemy or warden. Which folder it sits in says which it is.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntityDefinition {
    pub id: String,
    pub name: String,
    pub behavior_id: String,
    pub tags: Vec<Tag>,
    pub radius: f32,
    #[serde(default = "one")]
    pub health: f32,
    #[serde(default)]
    pub body: BodySpec,
    #[serde(default)]
    pub look: Look,
    /// `#RRGGBB`; otherwise the view picks a palette colour.
    #[serde(default)]
    pub color: Option<String>,
    /// How many arrive together.
    #[serde(default = "one_of")]
    pub cluster: u32,
    /// Enemies only: the first clearing depth the generator may place this at.
    #[serde(default)]
    pub min_depth: u32,
    /// Read by the behaviour; unknown names are rejected.
    #[serde(default)]
    pub params: Params,
}

fn one() -> f32 {
    1.0
}
fn one_of() -> u32 {
    1
}

/// Physical properties the world itself acts on, whatever the behaviour.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BodySpec {
    pub mass: f32,
    /// How quickly a loose body loses speed, per second.
    pub drag: f32,
    /// Floats over floor hazards.
    pub airborne: bool,
    /// Touching it hurts the skater.
    pub contact: bool,
    /// Painted on the floor: blocks nothing.
    pub floor: bool,
    /// Non-zero makes the body a straight panel of this length instead of a circle.
    pub length: f32,
    /// What an `explosive` body does when destroyed.
    pub blast: Option<Blast>,
}

impl Default for BodySpec {
    fn default() -> Self {
        Self {
            mass: 1.0,
            drag: 0.0,
            airborne: false,
            contact: false,
            floor: false,
            length: 0.0,
            blast: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Blast {
    pub radius: f32,
    /// Momentum given to each body caught.
    pub force: f32,
    pub damage: f32,
}

/// Graybox shape the view draws.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum Look {
    #[default]
    Sphere,
    Crystal,
    Boulder,
    Turret,
    Crab,
    Bell,
    Pebble,
    Mirror,
    Pit,
    Vent,
    Knot,
    Charger,
    Lancer,
}
