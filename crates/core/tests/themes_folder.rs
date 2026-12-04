//! Every theme file in the repository's themes/ folder must parse and
//! produce a usable Style.

use mappa_core::style::Style;
use std::path::PathBuf;

fn themes_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes")
}

#[test]
fn all_theme_files_parse() {
    let mut count = 0;
    for entry in std::fs::read_dir(themes_dir()).expect("themes dir readable") {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let toml = std::fs::read_to_string(&path).expect("theme readable");
        let style = Style::from_toml_str(&toml)
            .unwrap_or_else(|e| panic!("{} must parse: {e}", path.display()));
        assert!(!style.background.is_empty(), "{}: background", path.display());
        count += 1;
    }
    assert!(count >= 5, "expected the four flavors + the print example, got {count}");
}

#[test]
fn flavor_spot_checks() {
    let dark = Style::from_toml_str(&std::fs::read_to_string(themes_dir().join("dark.toml")).unwrap()).unwrap();
    assert_eq!(dark.background, "#1f1f1f");
    assert_eq!(dark.water_fill, "#31353f");
    assert_eq!(dark.road("motorway").casing.as_deref(), Some("#1f1f1f"));
    // Dark prunes the light theme's green parks.
    assert_eq!(dark.landuse_kinds.get("park").map(|a| a.fill.as_str()), Some("#192a24"));

    let black = Style::from_toml_str(&std::fs::read_to_string(themes_dir().join("black.toml")).unwrap()).unwrap();
    assert_eq!(black.background, "#141414");
    assert_eq!(black.labels.place_color, "#999999");

    let white = Style::from_toml_str(&std::fs::read_to_string(themes_dir().join("white.toml")).unwrap()).unwrap();
    assert_eq!(white.background, "#ffffff");
    assert_eq!(white.water_fill, "#dcdcdc");

    let gray = Style::from_toml_str(&std::fs::read_to_string(themes_dir().join("grayscale.toml")).unwrap()).unwrap();
    assert_eq!(gray.background, "#cccccc");
    assert_eq!(gray.buildings_fill, "#e0e0e0");
}
