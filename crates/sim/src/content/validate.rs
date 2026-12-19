//! The startup check: every reference, colour, weight and behaviour param.

use std::collections::BTreeSet;

use super::{Content, EntityDefinition, MAX_PONDS, Obstacle, Tag, Weighted};
use crate::registry::{Reader, Registry};

/// No sane number in a content file is larger; beyond it, motion stops making sense.
pub const LARGEST: f32 = 1000.0;
/// The most of one thing a single spawn may make.
const LARGEST_CLUSTER: u32 = 16;

/// `#RRGGBB` as three bytes.
pub fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    let [_, r, g, b] = value.to_be_bytes();
    Some([r, g, b])
}

/// Every problem found, each naming the definition it is in. Empty means good to play.
pub fn validate(content: &Content, registry: &Registry) -> Vec<String> {
    let mut problems = Problems::default();
    ids(&mut problems, content);
    regions(&mut problems, content);
    shapes(&mut problems, content);
    stamps(&mut problems, content);

    for shell in &content.shells {
        let at = format!("shell `{}`", shell.id);
        problems.positive(&at, "speed_scale", shell.speed_scale);
        problems.positive(&at, "mass", shell.mass);
        problems.at_least_zero(&at, "damage", shell.damage);
        problems.colour(&at, "color", shell.color.as_deref());
        match registry.shells.get(shell.behavior_id.as_str()) {
            Some(make) => {
                let mut reader = Reader::new(&shell.params);
                make(&mut reader);
                problems.add_all(&at, reader.finish());
            }
            None => problems.unknown_behavior(&at, &shell.behavior_id),
        }
    }
    for item in &content.mods {
        let at = format!("mod `{}`", item.id);
        problems.colour(&at, "color", item.color.as_deref());
        match registry.mods.get(item.behavior_id.as_str()) {
            Some(make) => {
                let mut reader = Reader::new(&item.params);
                make(&mut reader);
                problems.add_all(&at, reader.finish());
            }
            None => problems.unknown_behavior(&at, &item.behavior_id),
        }
    }
    for (kind, list, has_behaviour) in [
        ("hazard", &content.hazards, true),
        ("enemy", &content.enemies, true),
        ("warden", &content.wardens, true),
    ] {
        for def in list {
            let at = format!("{kind} `{}`", def.id);
            entity(&mut problems, &at, def);
            if !has_behaviour {
                continue;
            }
            match registry.entities.get(def.behavior_id.as_str()) {
                Some(make) => {
                    let mut reader = Reader::new(&def.params);
                    make(&mut reader);
                    problems.add_all(&at, reader.finish());
                }
                None => problems.unknown_behavior(&at, &def.behavior_id),
            }
        }
    }
    problems.0
}

#[derive(Default)]
struct Problems(Vec<String>);

impl Problems {
    fn add(&mut self, at: &str, what: impl AsRef<str>) {
        self.0.push(format!("{at}: {}", what.as_ref()));
    }

    fn add_all(&mut self, at: &str, what: Vec<String>) {
        for item in what {
            self.add(at, item);
        }
    }

    fn positive(&mut self, at: &str, name: &str, value: f32) {
        if !(value > 0.0 && value <= LARGEST) {
            self.add(
                at,
                format!("{name} must be above 0 and at most {LARGEST}, not {value}"),
            );
        }
    }

    fn at_least_zero(&mut self, at: &str, name: &str, value: f32) {
        if !(0.0..=LARGEST).contains(&value) {
            self.add(at, format!("{name} must be 0 to {LARGEST}, not {value}"));
        }
    }

    fn colour(&mut self, at: &str, name: &str, value: Option<&str>) {
        if let Some(text) = value
            && parse_hex(text).is_none()
        {
            self.add(at, format!("{name} is not a #RRGGBB colour: `{text}`"));
        }
    }

    fn unknown_behavior(&mut self, at: &str, id: &str) {
        self.add(at, format!("no behaviour is registered as `{id}`"));
    }
}

fn ids(problems: &mut Problems, content: &Content) {
    fn check<'a>(problems: &mut Problems, kind: &str, ids: impl Iterator<Item = &'a String>) {
        let mut seen = BTreeSet::new();
        for id in ids {
            if id.is_empty() {
                problems.add(kind, "an id is empty");
            } else if !seen.insert(id) {
                problems.add(kind, format!("id `{id}` is used twice"));
            }
        }
    }
    check(problems, "regions", content.regions.iter().map(|d| &d.id));
    check(problems, "shapes", content.shapes.iter().map(|d| &d.id));
    check(problems, "stamps", content.stamps.iter().map(|d| &d.id));
    check(problems, "shells", content.shells.iter().map(|d| &d.id));
    check(problems, "mods", content.mods.iter().map(|d| &d.id));
    // Anything that can be spawned shares one namespace.
    check(
        problems,
        "hazards, enemies and wardens",
        content
            .hazards
            .iter()
            .chain(&content.enemies)
            .chain(&content.wardens)
            .map(|d| &d.id),
    );
}

fn regions(problems: &mut Problems, content: &Content) {
    if content.regions.is_empty() {
        problems.add("regions", "there are none");
    }
    for region in &content.regions {
        let at = format!("region `{}`", region.id);
        let p = &region.palette;
        for (name, colour) in [
            ("ground", &p.ground),
            ("wall", &p.wall),
            ("wall_top", &p.wall_top),
            ("shadow", &p.shadow),
            ("accent", &p.accent),
            ("player", &p.player),
            ("shell", &p.shell),
            ("recall", &p.recall),
            ("telegraph", &p.telegraph),
            ("foliage", &p.foliage),
            ("foliage_tip", &p.foliage_tip),
            ("sky", &p.sky),
            ("horizon", &p.horizon),
            ("glow", &p.glow),
        ] {
            problems.colour(&at, name, Some(colour));
        }
        problems.colour(&at, "water", p.water.as_deref());

        problems.positive(&at, "root_hz", region.scale.root_hz);
        let steps = &region.scale.semitones;
        if steps.len() != 5 || !steps.windows(2).all(|w| w[0] < w[1]) {
            problems.add(&at, "the scale needs five rising semitones");
        }

        let pools = &region.pools;
        let mut pool =
            |name: &str, entries: &[Weighted], known: &dyn Fn(&str) -> bool, needed: bool| {
                if needed && entries.is_empty() {
                    problems.add(&at, format!("the {name} pool is empty"));
                }
                for entry in entries {
                    if !known(&entry.id) {
                        problems.add(&at, format!("the {name} pool names unknown `{}`", entry.id));
                    }
                    problems.positive(
                        &at,
                        &format!("weight of `{}` in {name}", entry.id),
                        entry.weight,
                    );
                }
            };
        let c = content;
        pool(
            "shapes",
            &pools.shapes,
            &|id| c.shapes.iter().any(|d| d.id == id),
            true,
        );
        pool(
            "stamps",
            &pools.stamps,
            &|id| c.stamps.iter().any(|d| d.id == id),
            false,
        );
        pool(
            "hazards",
            &pools.hazards,
            &|id| c.hazards.iter().any(|d| d.id == id),
            false,
        );
        pool(
            "enemies",
            &pools.enemies,
            &|id| c.enemies.iter().any(|d| d.id == id),
            false,
        );
        pool(
            "wardens",
            &pools.wardens,
            &|id| c.wardens.iter().any(|d| d.id == id),
            false,
        );
        pool(
            "shells",
            &pools.shells,
            &|id| c.shells.iter().any(|d| d.id == id),
            true,
        );
        pool(
            "mods",
            &pools.mods,
            &|id| c.mods.iter().any(|d| d.id == id),
            false,
        );
    }
}

fn shapes(problems: &mut Problems, content: &Content) {
    let finite = |&(x, y): &(f32, f32)| x.abs() <= LARGEST && y.abs() <= LARGEST;
    for shape in &content.shapes {
        let at = format!("shape `{}`", shape.id);
        let outline = &shape.boundary;
        if outline.len() < 3 {
            problems.add(&at, "the boundary needs at least three points");
        } else if !outline.iter().all(finite) {
            problems.add(&at, "the boundary has a point that is not a usable number");
        } else {
            // Twice the area, by the shoelace sum.
            let next = outline.iter().cycle().skip(1);
            let area: f32 = outline
                .iter()
                .zip(next)
                .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
                .sum();
            if area.abs() < 2.0 {
                problems.add(&at, "the boundary encloses no floor");
            }
        }
        if !finite(&shape.entrance) || !shape.exits.iter().all(finite) {
            problems.add(&at, "the entrance or an exit is not a usable number");
        }
        if shape.water.len() > MAX_PONDS {
            problems.add(&at, format!("more than {MAX_PONDS} ponds"));
        }
        for pond in &shape.water {
            problems.positive(&at, "pond radius", pond.radius);
            if !finite(&pond.center) {
                problems.add(&at, "a pond's centre is not a usable number");
            }
        }
        for patch in &shape.patches {
            if !finite(&patch.center) {
                problems.add(&at, "a patch's centre is not a usable number");
            }
            problems.positive(&at, "patch half.x", patch.half.0);
            problems.positive(&at, "patch half.y", patch.half.1);
            if !patch.rotation_deg.is_finite() {
                problems.add(&at, "a patch rotation is not a usable number");
            }
            if let Some(dir) = &patch.dir {
                if !finite(dir) || (dir.0 * dir.0 + dir.1 * dir.1) < 1e-6 {
                    problems.add(&at, "a patch dir must be a finite non-zero vector");
                }
            } else if patch.kind == super::PatchKind::Boost {
                problems.add(&at, "a Boost patch needs a dir");
            }
        }
        for obstacle in &shape.obstacles {
            match obstacle {
                Obstacle::Pillar { center, radius } => {
                    problems.positive(&at, "pillar radius", *radius);
                    if !finite(center) {
                        problems.add(&at, "a pillar's centre is not a usable number");
                    }
                }
                Obstacle::Wall { points, .. } => {
                    if points.len() < 2 {
                        problems.add(&at, "a wall needs at least two points");
                    }
                    if !points.iter().all(finite) {
                        problems.add(&at, "a wall has a point that is not a usable number");
                    }
                }
            }
        }
    }
}

fn stamps(problems: &mut Problems, content: &Content) {
    for stamp in &content.stamps {
        let at = format!("stamp `{}`", stamp.id);
        problems.positive(&at, "footprint_radius", stamp.footprint_radius);
        for item in &stamp.items {
            if !content.hazards.iter().any(|h| h.id == item.hazard) {
                problems.add(&at, format!("names unknown hazard `{}`", item.hazard));
            }
        }
    }
}

fn entity(problems: &mut Problems, at: &str, def: &EntityDefinition) {
    problems.positive(at, "radius", def.radius);
    problems.positive(at, "health", def.health);
    problems.positive(at, "body.mass", def.body.mass);
    problems.at_least_zero(at, "body.drag", def.body.drag);
    problems.at_least_zero(at, "body.length", def.body.length);
    problems.colour(at, "color", def.color.as_deref());
    if !(1..=LARGEST_CLUSTER).contains(&def.cluster) {
        problems.add(at, format!("cluster must be 1 to {LARGEST_CLUSTER}"));
    }
    let explosive = def.tags.contains(&Tag::Explosive);
    match def.body.blast {
        Some(blast) => {
            if !explosive {
                problems.add(at, "body.blast needs the `explosive` tag");
            }
            problems.positive(at, "blast.radius", blast.radius);
            problems.at_least_zero(at, "blast.force", blast.force);
            problems.at_least_zero(at, "blast.damage", blast.damage);
        }
        None if explosive => problems.add(at, "the `explosive` tag needs body.blast"),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::content::Pond;

    fn shipped() -> Content {
        Content::load(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/content"
        )))
        .expect("shipped content parses")
    }

    /// The problems left after breaking one thing.
    fn after(change: impl FnOnce(&mut Content)) -> Vec<String> {
        let mut content = shipped();
        change(&mut content);
        validate(&content, &Registry::default())
    }

    fn reports(problems: &[String], needle: &str) -> bool {
        problems.iter().any(|p| p.contains(needle))
    }

    #[test]
    fn shipped_content_is_valid() {
        assert_eq!(after(|_| {}), Vec::<String>::new());
    }

    #[test]
    fn ponds_must_be_real_and_few() {
        let problems = after(|c| {
            let dry = Pond {
                center: (0.0, f32::NAN),
                radius: -1.0,
            };
            c.shapes[0].water = vec![dry; MAX_PONDS + 1];
        });
        for needle in ["pond radius", "pond's centre", "ponds"] {
            assert!(reports(&problems, needle), "{needle}: {problems:?}");
        }
    }

    #[test]
    fn hex_colours_must_be_six_digits() {
        assert_eq!(parse_hex("#E8D5B5"), Some([0xE8, 0xD5, 0xB5]));
        for bad in ["E8D5B5", "#E8D5B", "#E8D5B5FF", "#GGGGGG", "#+12345", ""] {
            assert_eq!(parse_hex(bad), None, "{bad}");
        }
        let problems = after(|c| c.regions[0].palette.ground = "sand".into());
        assert!(
            reports(&problems, "ground is not a #RRGGBB colour"),
            "{problems:?}"
        );
        let problems = after(|c| c.shells[0].color = Some("#12".into()));
        assert!(reports(&problems, "color is not"), "{problems:?}");
    }

    #[test]
    fn pools_must_name_things_that_exist() {
        let problems = after(|c| c.regions[0].pools.shells[0].id = "nope".into());
        assert!(
            reports(&problems, "shells pool names unknown `nope`"),
            "{problems:?}"
        );
        let problems = after(|c| c.stamps[0].items[0].hazard = "nope".into());
        assert!(reports(&problems, "unknown hazard `nope`"), "{problems:?}");
    }

    #[test]
    fn weights_must_be_positive_and_finite() {
        for weight in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let problems = after(|c| c.regions[0].pools.enemies[0].weight = weight);
            assert!(reports(&problems, "weight of"), "{weight}: {problems:?}");
        }
    }

    #[test]
    fn ids_may_not_repeat_across_spawnables() {
        let problems = after(|c| c.enemies[0].id = c.hazards[0].id.clone());
        assert!(reports(&problems, "used twice"), "{problems:?}");
    }

    #[test]
    fn behaviours_and_their_params_are_checked() {
        let problems = after(|c| c.shells[0].behavior_id = "warp".into());
        assert!(
            reports(&problems, "no behaviour is registered as `warp`"),
            "{problems:?}"
        );

        let turret = |c: &mut Content, name: &str, value: f32| {
            let def = c
                .enemies
                .iter_mut()
                .find(|e| e.behavior_id == "sentinel_turret");
            def.unwrap().params.insert(name.into(), value);
        };
        // A telegraph too short to read, and a shot too fast to dodge.
        let problems = after(|c| turret(c, "telegraph_secs", 0.3));
        assert!(
            reports(&problems, "`telegraph_secs` is 0.3"),
            "{problems:?}"
        );
        let problems = after(|c| turret(c, "shot_speed", 30.0));
        assert!(reports(&problems, "`shot_speed` is 30"), "{problems:?}");
        let problems = after(|c| turret(c, "shot_sped", 10.0));
        assert!(
            reports(&problems, "unknown param `shot_sped`"),
            "{problems:?}"
        );
        let problems = after(|c| {
            for def in &mut c.enemies {
                def.params.clear();
            }
        });
        assert!(reports(&problems, "missing param"), "{problems:?}");
    }

    #[test]
    fn explosive_things_need_a_blast_and_only_they_may_have_one() {
        let problems = after(|c| {
            for hazard in &mut c.hazards {
                hazard.body.blast = None;
            }
        });
        assert!(
            reports(&problems, "`explosive` tag needs body.blast"),
            "{problems:?}"
        );
        let problems = after(|c| {
            for hazard in &mut c.hazards {
                hazard.tags.retain(|&t| t != Tag::Explosive);
            }
        });
        assert!(
            reports(&problems, "needs the `explosive` tag"),
            "{problems:?}"
        );
    }

    #[test]
    fn every_problem_is_listed_at_once() {
        let problems = after(|c| {
            c.shells[0].mass = 0.0;
            c.hazards[0].radius = -1.0;
            c.shapes[0].boundary.truncate(2);
        });
        assert_eq!(problems.len(), 3, "{problems:?}");
    }
}
