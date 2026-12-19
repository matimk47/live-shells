use std::fs;
use std::path::Path;

use sim::content::Content;
use sim::game::{Game, Input};
use sim::registry::Catalog;
use sim::worldgen;

fn copy_dir_recursive(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let dest = to.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &dest);
        } else {
            fs::copy(&path, &dest).unwrap();
        }
    }
}

#[test]
fn shipped_content_parses() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/content");
    let content = Content::load(&root).unwrap_or_else(|e| panic!("{e}"));
    for (category, count) in [
        ("regions", content.regions.len()),
        ("shapes", content.shapes.len()),
        ("stamps", content.stamps.len()),
        ("shells", content.shells.len()),
        ("mods", content.mods.len()),
        ("hazards", content.hazards.len()),
        ("enemies", content.enemies.len()),
        ("wardens", content.wardens.len()),
    ] {
        assert!(count > 0, "no {category} definitions");
    }
}

#[test]
fn parse_errors_name_the_offending_file() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("bad-content");
    let regions = root.join("regions");
    fs::create_dir_all(&regions).unwrap();
    fs::write(regions.join("broken.ron"), "(id: \"x\", typo: 1)").unwrap();

    let error = Content::load(&root).unwrap_err();
    assert!(error.path.ends_with("regions/broken.ron"), "{error}");
}

#[test]
fn dummy_fourth_region_loads_and_runs_without_code_changes() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/content");
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fourth-region-test");
    if tmp.exists() {
        fs::remove_dir_all(&tmp).unwrap();
    }
    copy_dir_recursive(&src, &tmp);

    // Drop in a brand-new 4th Region .ron reusing existing validated IDs.
    let fourth = r##"(
    id: "alabaster_citadel",
    name: "Alabaster Citadel",
    palette: (
        ground: "#EDEAE2",
        wall: "#8E8478",
        wall_top: "#C7BEB2",
        shadow: "#3B4254",
        accent: "#5BC0BE",
        water: Some("#6CA6C1"),
    ),
    environment: (
        ripple: 0.45,
        cracks: 0.25,
        friction: 1.0,
        fog: 0.14,
        sun_azimuth_deg: 115.0,
        sun_elevation_deg: 42.0,
        motes: 0.6,
    ),
    // F major pentatonic.
    scale: (root_hz: 349.23, semitones: [0, 2, 4, 7, 9]),
    pools: (
        shapes: [
            (id: "wide_basin", weight: 1.0),
            (id: "pillar_ring", weight: 1.0),
        ],
        stamps: [
            (id: "prism_triangle", weight: 1.0),
        ],
        hazards: [
            (id: "amber_crystal", weight: 1.0),
            (id: "prism_mirror", weight: 1.0),
        ],
        enemies: [
            (id: "bell_drone", weight: 1.0),
            (id: "stone_sentinel", weight: 1.0),
        ],
        wardens: [
            (id: "prism_weaver", weight: 1.0),
        ],
        shells: [
            (id: "kinetic_standard", weight: 1.0),
            (id: "prism_shell", weight: 1.0),
        ],
        mods: [
            (id: "curved_recall", weight: 1.0),
        ],
    ),
)"##;
    fs::write(tmp.join("regions/04_alabaster_citadel.ron"), fourth).unwrap();

    let catalog = Catalog::load(&tmp).unwrap_or_else(|e| panic!("validation failed: {e:?}"));
    assert_eq!(catalog.content.regions.len(), 4);
    assert_eq!(catalog.content.regions[3].id, "alabaster_citadel");

    let plan = worldgen::generate(&catalog, 777, 3, 1, false, &worldgen::Loadout::default());
    assert_eq!(plan.region, 3);
    let shape = catalog
        .content
        .shapes
        .iter()
        .find(|s| s.id == plan.shape_id)
        .unwrap();
    let mut game = Game::from_shape(shape);
    for slot in 0..game.shells.len() {
        game.load_shell(slot, &catalog, "kinetic_standard");
    }
    worldgen::populate(&mut game, &catalog, &plan);
    let mut events = Vec::new();
    for _ in 0..60 {
        game.step(&Input::default(), 1.0 / 120.0, &mut events);
    }
    assert!(game.player.pos.is_finite());

    let _ = fs::remove_dir_all(&tmp);
}
