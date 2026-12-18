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
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Obstacle {
    Pillar { center: Point, radius: f32 },
    Wall { points: Vec<Point> },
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
    pub params: Params,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModDefinition {
    pub id: String,
    pub name: String,
    pub behavior_id: String,
    #[serde(default)]
    pub params: Params,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HazardDefinition {
    pub id: String,
    pub name: String,
    pub behavior_id: String,
    pub tags: Vec<Tag>,
    pub radius: f32,
    #[serde(default)]
    pub params: Params,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnemyDefinition {
    pub id: String,
    pub name: String,
    pub behavior_id: String,
    pub tags: Vec<Tag>,
    pub radius: f32,
    pub health: f32,
    #[serde(default)]
    pub params: Params,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WardenDefinition {
    pub id: String,
    pub name: String,
    pub behavior_id: String,
    pub tags: Vec<Tag>,
    pub radius: f32,
    pub health: f32,
    #[serde(default)]
    pub params: Params,
}
