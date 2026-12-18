use std::fs;
use std::path::Path;

use sim::content::Content;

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
