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
    #[serde(default = "telegraph_vermilion")]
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
fn telegraph_vermilion() -> String {
    "#E5452B".into()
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
}

/// What a room is for, which decides when the generator uses it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum Purpose {
    #[default]
    Chamber,
    /// Where a run opens.
    Threshold,
    /// Where a Sanctum Warden waits.
    Sanctum,
    /// The practice room and other places the generator never picks.
    Practice,
}

/// A room: its outline, what stands in it, and where the generator may vary it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeDefinition {
    pub id: String,
    /// Shown as the room is entered.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub purpose: Purpose,
    /// Sanctums only: the wardens this one suits. None named suits them all.
    #[serde(default)]
    pub wardens: Vec<String>,
    /// Whether the generator may flip it left to right.
    #[serde(default = "yes")]
    pub mirror: bool,
    /// Playable outline, counter-clockwise seen from above with +x right and +z towards the camera.
    pub boundary: Vec<Point>,
    #[serde(default)]
    pub obstacles: Vec<Obstacle>,
    pub entrance: Point,
    pub exits: Vec<Point>,
    /// Shallow water painted on the floor. It looks wet and changes nothing.
    #[serde(default)]
    pub water: Vec<Pond>,
    /// Interactive ground patches & floor traps (ice, tar, boost strips, spike grates).
    #[serde(default)]
    pub patches: Vec<GroundPatch>,
    /// Hazards that are part of the room.
    #[serde(default)]
    pub hazards: Vec<HazardItem>,
    /// Places a hazard from the region's pool may go.
    #[serde(default)]
    pub spots: Vec<HazardSpot>,
    /// Where foes stand.
    #[serde(default)]
    pub posts: Vec<Post>,
    /// Breakable clutter.
    #[serde(default)]
    pub decor: Vec<Decor>,
    /// Paving, carpet and rings set into the floor. They change nothing.
    #[serde(default)]
    pub inlays: Vec<Inlay>,
    /// Floor spaces that each take one of several setpieces.
    #[serde(default)]
    pub plots: Vec<Plot>,
}

fn yes() -> bool {
    true
}

/// What a floor inlay is laid in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum Tone {
    /// Pale dressed flags.
    #[default]
    Paving,
    /// Deep slate.
    Dark,
    Brass,
}

/// A design set into a room's floor.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Inlay {
    Strip {
        center: Point,
        half: Point,
        #[serde(default)]
        rotation_deg: f32,
        #[serde(default)]
        tone: Tone,
    },
    Ring {
        center: Point,
        radius: f32,
        width: f32,
        #[serde(default)]
        tone: Tone,
    },
}

/// A space in a room that one of its stamps fills.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plot {
    pub at: Point,
    /// Half the width and depth it offers.
    pub half: Point,
    pub stamps: Vec<String>,
    /// Flips the stamp left to right, so that it faces the middle of the room.
    #[serde(default)]
    pub flip: bool,
}

/// What kind of foe belongs at a post.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum Role {
    /// No preference.
    #[default]
    Any,
    /// Shoots from the back, behind cover.
    Ranged,
    /// Holds a choke or blocks the way.
    Guard,
    /// Drifts over water and open floor.
    Flyer,
    /// Arrives in herds out in the open.
    Swarm,
    /// Waits at the end of a long run-up.
    Rusher,
    /// A Sanctum Warden's place.
    Warden,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Post {
    pub at: Point,
    #[serde(default)]
    pub role: Role,
}

/// A place for one hazard from the region's pool.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HazardSpot {
    pub at: Point,
    /// Clear radius around it; only hazards that fit are put here.
    pub room: f32,
    /// Only hazards with this tag, if given.
    #[serde(default)]
    pub tag: Option<Tag>,
    #[serde(default)]
    pub rotation_deg: f32,
    /// Filled only behind a Risk door.
    #[serde(default)]
    pub risky: bool,
}

/// What a piece of breakable clutter is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum DecorKind {
    Amphora,
    Pot,
    Crate,
    Barrel,
    Sack,
    Stall,
    Brazier,
    Candles,
    Planter,
    Rack,
    Bones,
    Statue,
    Bench,
}

/// What clutter is made of, which decides how it sounds and what it leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Material {
    Clay,
    Wood,
    Cloth,
    Stone,
    Metal,
}

impl DecorKind {
    pub const ALL: [Self; 13] = [
        Self::Amphora,
        Self::Pot,
        Self::Crate,
        Self::Barrel,
        Self::Sack,
        Self::Stall,
        Self::Brazier,
        Self::Candles,
        Self::Planter,
        Self::Rack,
        Self::Bones,
        Self::Statue,
        Self::Bench,
    ];

    /// How near something has to pass to break it.
    pub fn radius(self) -> f32 {
        match self {
            Self::Candles => 0.32,
            Self::Pot => 0.4,
            Self::Amphora | Self::Sack => 0.45,
            Self::Brazier | Self::Bones => 0.5,
            Self::Barrel => 0.55,
            Self::Crate | Self::Planter | Self::Statue => 0.6,
            Self::Rack | Self::Bench => 0.8,
            Self::Stall => 1.2,
        }
    }

    pub fn material(self) -> Material {
        match self {
            Self::Amphora | Self::Pot | Self::Planter => Material::Clay,
            Self::Crate | Self::Barrel | Self::Rack | Self::Bench => Material::Wood,
            Self::Sack | Self::Stall => Material::Cloth,
            Self::Candles | Self::Bones | Self::Statue => Material::Stone,
            Self::Brazier => Material::Metal,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decor {
    pub kind: DecorKind,
    pub at: Point,
    #[serde(default)]
    pub turn_deg: f32,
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

/// How a stone wall is dressed. It changes nothing but the look.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum WallLook {
    #[default]
    Masonry,
    Hedge,
    Tomb,
    /// A shop counter.
    Counter,
}

/// How a pillar is dressed. It changes nothing but the look.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum PillarLook {
    #[default]
    Column,
    Statue,
    Tree,
    Furnace,
    /// Crates roped together, too heavy to shift.
    Stack,
    Well,
    /// A rough outcrop of rock.
    Rock,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Obstacle {
    Pillar {
        center: Point,
        radius: f32,
        #[serde(default)]
        look: PillarLook,
    },
    Wall {
        points: Vec<Point>,
        #[serde(default)]
        kind: WallKind,
        #[serde(default)]
        look: WallLook,
    },
}

/// A setpiece that fills a plot: a corner of a room with its own reason to be there.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StampDefinition {
    pub id: String,
    /// Half the width and depth it takes up. Everything in it lies within this.
    pub half: Point,
    #[serde(default)]
    pub obstacles: Vec<Obstacle>,
    #[serde(default)]
    pub water: Vec<Pond>,
    #[serde(default)]
    pub patches: Vec<GroundPatch>,
    #[serde(default)]
    pub hazards: Vec<HazardItem>,
    #[serde(default)]
    pub spots: Vec<HazardSpot>,
    #[serde(default)]
    pub posts: Vec<Post>,
    #[serde(default)]
    pub decor: Vec<Decor>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HazardItem {
    pub hazard: String,
    pub at: Point,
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
    /// Enemies only: the posts it takes first.
    #[serde(default)]
    pub role: Role,
    /// Enemies only: the most squads of it in one clearing, or 0 for no limit. A limited kind
    /// is brought in on its own at `min_depth`, among swarmers.
    #[serde(default)]
    pub per_room: u32,
    /// Enemies only: bullets it also fires in the gunplay style.
    #[serde(default)]
    pub volley: Option<Volley>,
    /// Read by the behaviour; unknown names are rejected.
    #[serde(default)]
    pub params: Params,
}

/// `count` bullets at the skater, `spread_deg` apart.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Volley {
    pub every_secs: f32,
    pub count: u32,
    #[serde(default)]
    pub spread_deg: f32,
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

/// Model the view draws. Independent of behaviour.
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
    Bastion,
    Pendulum,
    Weaver,
    Heron,
    Beetle,
    /// A Kiln Beetle's planted pot. No definition names it.
    Pot,
}
