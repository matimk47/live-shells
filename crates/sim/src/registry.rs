//! Turns definitions into live things. A new `.ron` file that reuses a `behavior_id` needs no
//! code; a new behaviour needs one line here.

use std::collections::BTreeMap;
use std::path::Path;

use glam::Vec2;

use crate::behaviors::{beetle, enemies, hazards, heron, mods, shells, twins, wardens, weaver};
use crate::content::validate::LARGEST;
use crate::content::{
    Content, EntityDefinition, ModDefinition, Params, ShellDefinition, parse_hex, validate,
};
use crate::entity::{Behavior, Body, Tags};
use crate::hooks::Hooks;
use crate::shell::ShellStats;

/// Reads a behaviour's params, noting what is missing, out of range or unused.
pub struct Reader<'a> {
    params: &'a Params,
    read: Vec<&'static str>,
    problems: Vec<String>,
}

impl<'a> Reader<'a> {
    pub fn new(params: &'a Params) -> Self {
        Self {
            params,
            read: Vec::new(),
            problems: Vec::new(),
        }
    }

    /// A param that must be present. Problems give a harmless 1.0 and are reported later.
    pub fn need(&mut self, name: &'static str) -> f32 {
        self.read.push(name);
        match self.params.get(name) {
            Some(&value) if value.abs() <= LARGEST => value,
            Some(value) => {
                self.problems
                    .push(format!("param `{name}` is not a usable number: {value}"));
                1.0
            }
            None => {
                self.problems.push(format!("missing param `{name}`"));
                1.0
            }
        }
    }

    pub fn within(&mut self, name: &'static str, min: f32, max: f32) -> f32 {
        let value = self.need(name);
        if self.params.contains_key(name) && !(min..=max).contains(&value) {
            self.problems
                .push(format!("param `{name}` is {value}, outside {min}..={max}"));
        }
        value
    }

    pub fn positive(&mut self, name: &'static str) -> f32 {
        let value = self.need(name);
        if self.params.contains_key(name) && value <= 0.0 {
            self.problems
                .push(format!("param `{name}` must be above 0, not {value}"));
        }
        value
    }

    /// Everything wrong with the params, including ones nothing asked for.
    pub fn finish(mut self) -> Vec<String> {
        for name in self.params.keys() {
            if !self.read.contains(&name.as_str()) {
                self.problems.push(format!("unknown param `{name}`"));
            }
        }
        self.problems
    }
}

pub type MakeBehavior = fn(&mut Reader) -> Box<dyn Behavior>;
pub type MakeHooks = fn(&mut Reader) -> Box<dyn Hooks>;

/// Every `behavior_id` the game knows.
pub struct Registry {
    pub entities: BTreeMap<&'static str, MakeBehavior>,
    pub shells: BTreeMap<&'static str, MakeHooks>,
    pub mods: BTreeMap<&'static str, MakeHooks>,
}

impl Default for Registry {
    fn default() -> Self {
        let entities: [(&str, MakeBehavior); 15] = [
            ("inert", hazards::Inert::make),
            ("chasm", hazards::Chasm::make),
            ("vent", hazards::Vent::make),
            ("rope_trap", hazards::RopeTrap::make),
            ("sentinel_turret", enemies::Sentinel::make),
            ("shield_crab", enemies::ShieldCrab::make),
            ("bell_drone", enemies::BellDrone::make),
            ("pebble_bot", enemies::PebbleBot::make),
            ("charger_bomb", enemies::Charger::make),
            ("laser_prism", enemies::PrismLancer::make),
            ("bankshot_heron", heron::Heron::make),
            ("kiln_beetle", beetle::KilnBeetle::make),
            ("bastion_crab", wardens::BastionCrab::make),
            ("twin_pendulum", twins::TwinPendulum::make),
            ("prism_weaver", weaver::PrismWeaver::make),
        ];
        let shells: [(&str, MakeHooks); 7] = [
            ("kinetic_standard", shells::Kinetic::make),
            ("heavy_slug", shells::Heavy::make),
            ("tether", shells::Tether::make),
            ("curved_recall", shells::CurvedRecall::make),
            ("prism", shells::Prism::make),
            ("vortex", shells::Vortex::make),
            ("arc", shells::Arc::make),
        ];
        let mods: [(&str, MakeHooks); 3] = [
            ("superheated_bounce", mods::Superheated::make),
            ("wide_catch", mods::WideCatch::make),
            ("catch_shockwave", mods::Shockwave::make),
        ];
        Self {
            entities: entities.into_iter().collect(),
            shells: shells.into_iter().collect(),
            mods: mods.into_iter().collect(),
        }
    }
}

/// Validated content plus the behaviours that run it.
pub struct Catalog {
    pub content: Content,
    registry: Registry,
}

impl Catalog {
    pub fn load(root: &Path) -> Result<Self, Vec<String>> {
        let content = Content::load(root).map_err(|e| vec![e.to_string()])?;
        Self::new(content)
    }

    /// Fails with every problem found, not just the first.
    pub fn new(content: Content) -> Result<Self, Vec<String>> {
        let registry = Registry::default();
        let problems = validate::validate(&content, &registry);
        if problems.is_empty() {
            Ok(Self { content, registry })
        } else {
            Err(problems)
        }
    }

    /// A hazard, enemy or warden, and whether it counts as a foe.
    pub fn entity_def(&self, id: &str) -> Option<(&EntityDefinition, bool)> {
        let c = &self.content;
        let hazards = c.hazards.iter().map(|d| (d, false));
        let foes = c.enemies.iter().chain(&c.wardens).map(|d| (d, true));
        hazards.chain(foes).find(|(d, _)| d.id == id)
    }

    /// A body and behaviour ready to be put in a world.
    pub fn entity(&self, id: &str, pos: Vec2) -> Option<(Body, Box<dyn Behavior>)> {
        let (def, foe) = self.entity_def(id)?;
        // Validator rejects unknown behavior IDs before play; fall back to inert defensively.
        let make = self
            .registry
            .entities
            .get(def.behavior_id.as_str())
            .copied()
            .unwrap_or(hazards::Inert::make);
        let mind = make(&mut Reader::new(&def.params));
        let mut body = Body::new(&def.id, pos, def.radius);
        body.tags = Tags::of(&def.tags);
        body.health = def.health;
        body.max_health = def.health;
        body.half_length = def.body.length / 2.0;
        body.mass = def.body.mass;
        body.drag = def.body.drag;
        body.airborne = def.body.airborne;
        body.contact = def.body.contact;
        body.floor = def.body.floor;
        body.blast = def.body.blast;
        body.volley = def.volley;
        body.volley_in = def.volley.map_or(0.0, |v| v.every_secs * 0.6);
        body.look = def.look;
        body.color = def.color.as_deref().and_then(parse_hex);
        body.foe = foe;
        Some((body, mind))
    }

    pub fn shell_def(&self, id: &str) -> Option<&ShellDefinition> {
        self.content.shells.iter().find(|d| d.id == id)
    }

    pub fn shell_stats(&self, id: &str) -> Option<(ShellStats, Option<[u8; 3]>)> {
        let def = self.shell_def(id)?;
        let stats = ShellStats {
            speed_scale: def.speed_scale,
            damage: def.damage,
            mass: def.mass,
            max_bounces: def.max_bounces,
            tags: Tags::of(&def.tags),
        };
        Some((stats, def.color.as_deref().and_then(parse_hex)))
    }

    pub fn shell_hooks(&self, id: &str) -> Option<Box<dyn Hooks>> {
        let def = self.shell_def(id)?;
        let make = self.registry.shells.get(def.behavior_id.as_str())?;
        Some(make(&mut Reader::new(&def.params)))
    }

    pub fn mod_def(&self, id: &str) -> Option<&ModDefinition> {
        self.content.mods.iter().find(|d| d.id == id)
    }

    pub fn mod_hooks(&self, id: &str) -> Option<Box<dyn Hooks>> {
        let def = self.mod_def(id)?;
        let make = self.registry.mods.get(def.behavior_id.as_str())?;
        Some(make(&mut Reader::new(&def.params)))
    }
}
