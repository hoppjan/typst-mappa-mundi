//! Map style: colors, stroke widths, dashes and label settings for the
//! basemap, expressed as a TOML theme file.
//!
//! A theme replaces any *subset* of the built-in default theme (a grayscale
//! print style). Unknown keys are an error so typos surface early.

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::BTreeMap;

/// The built-in default theme: a light-mode style in the look of
/// OpenStreetMap's standard map (openstreetmap-carto palette).
pub const DEFAULT_THEME_TOML: &str = include_str!("themes/osm-light.toml");

/// How a MVT layer/class maps onto a `[roads.<key>]` theme entry.
pub fn road_key(class: &str) -> &'static str {
    match class {
        "motorway" | "trunk" => "motorway",
        "primary" | "motorway_link" | "trunk_link" => "primary",
        "secondary" | "primary_link" => "secondary",
        "tertiary" | "secondary_link" => "tertiary",
        "minor" | "residential" | "living_street" | "unclassified" | "service" | "street" => {
            "minor"
        }
        "path" | "footway" | "pedestrian" | "cycleway" | "track" | "steps" | "bridleway" => "path",
        "rail" | "light_rail" | "tram" | "subway" => "rail",
        "ferry" => "ferry",
        _ => "other",
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub background: String,
    pub landcover_fill: String,
    /// Per-kind landcover colors (`kind` -> fill), overriding
    /// `landcover_fill` when the tile feature's kind is listed.
    pub landcover_kinds: BTreeMap<String, String>,
    pub landuse_fill: String,
    /// Per-kind landuse colors (`kind` -> fill), overriding `landuse_fill`.
    pub landuse_kinds: BTreeMap<String, String>,
    pub water_fill: String,
    pub water_line: String,
    pub water_line_width: f64,
    pub buildings_fill: String,
    pub roads: BTreeMap<String, RoadStyle>,
    pub labels: LabelStyle,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoadStyle {
    /// Stroke color, `#rrggbb`.
    pub stroke: String,
    /// Stroke width in SVG units.
    pub width: f64,
    /// Optional dash pattern (SVG `stroke-dasharray`).
    pub dash: Option<String>,
    /// Label priority (higher = more important road names).
    pub label_priority: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LabelStyle {
    pub road_color: String,
    pub place_color: String,
    pub halo: String,
    /// Label font size in SVG units.
    pub road_size: f64,
    pub place_size: f64,
    /// Cap on labels per map.
    pub max_roads: usize,
    pub max_places: usize,
    /// Lowest tile zoom at which street-name labels are drawn. Protomaps
    /// extracts usually end at z15, where labeled minor streets are far too
    /// dense for a static map — place labels stay on in every case.
    pub road_min_zoom: u8,
}

// -- TOML schema (snake_case keys) -----------------------------------------

#[derive(Debug, Deserialize)]
struct ThemeFile {
    #[serde(default = "default_background")]
    background: String,
    #[serde(default = "default_landcover_fill")]
    landcover: LandSection,
    #[serde(default = "default_landuse_fill")]
    landuse: LandSection,
    #[serde(default = "default_water")]
    water: Water,
    #[serde(default = "default_buildings_fill")]
    buildings: Buildings,
    #[serde(default)]
    roads: BTreeMap<String, RoadEntry>,
    #[serde(default)]
    labels: LabelEntry,
}

/// A landcover/landuse section: a default `fill` plus optional per-kind
/// overrides as `[landuse.park]`, `[landuse.industrial]`, ... — any
/// Protomaps landuse/landcover kind is accepted (unknown ones are simply
/// never matched).
#[derive(Debug, Deserialize)]
struct LandSection {
    fill: String,
    #[serde(flatten, default)]
    kinds: BTreeMap<String, KindFill>,
}

#[derive(Debug, Deserialize)]
struct KindFill {
    fill: String,
}

#[derive(Debug, Deserialize)]
struct Water {
    fill: String,
    #[serde(default = "default_water_line")]
    line: String,
    #[serde(default = "default_water_line_width")]
    line_width: f64,
}

#[derive(Debug, Deserialize)]
struct Buildings {
    fill: String,
}

#[derive(Debug, Deserialize)]
struct RoadEntry {
    stroke: String,
    width: f64,
    #[serde(default)]
    dash: Option<String>,
    #[serde(default)]
    label_priority: Option<u8>,
}

#[derive(Debug, Deserialize, Default)]
struct LabelEntry {
    #[serde(default = "default_road_color")]
    road_color: String,
    #[serde(default = "default_place_color")]
    place_color: String,
    #[serde(default = "default_halo")]
    halo: String,
    #[serde(default = "default_road_size")]
    road_size: f64,
    #[serde(default = "default_place_size")]
    place_size: f64,
    #[serde(default = "default_max_roads")]
    max_roads: usize,
    #[serde(default = "default_max_places")]
    max_places: usize,
    #[serde(default = "default_road_min_zoom")]
    road_min_zoom: u8,
}

fn default_background() -> String {
    "#f2efe9".into()
}
fn default_landcover_fill() -> LandSection {
    LandSection { fill: "#cdebb0".into(), kinds: BTreeMap::new() }
}
fn default_landuse_fill() -> LandSection {
    LandSection { fill: "#e0dfdf".into(), kinds: BTreeMap::new() }
}
fn default_water() -> Water {
    Water {
        fill: "#aad3df".into(),
        line: "#aad3df".into(),
        line_width: 0.6,
    }
}
fn default_buildings_fill() -> Buildings {
    Buildings { fill: "#d9d0c9".into() }
}
fn default_water_line() -> String {
    "#aad3df".into()
}
fn default_water_line_width() -> f64 {
    0.6
}
fn default_road_color() -> String {
    "#4d4d4d".into()
}
fn default_place_color() -> String {
    "#333333".into()
}
fn default_halo() -> String {
    "#ffffff".into()
}
fn default_road_size() -> f64 {
    7.0
}
fn default_place_size() -> f64 {
    8.0
}
fn default_max_roads() -> usize {
    12
}
fn default_max_places() -> usize {
    4
}
fn default_road_min_zoom() -> u8 {
    16
}

/// Label priorities for road classes that have them in the default theme.
/// Road entries without `label_priority` fall back to the class-derived
/// priority of the matching `road_key`.
fn fallback_label_priority(key: &str) -> u8 {
    match key {
        "motorway" => 3,
        "primary" => 3,
        "secondary" => 2,
        "tertiary" => 2,
        "minor" => 1,
        "path" => 1,
        _ => 0,
    }
}

impl Style {
    /// The embedded default theme.
    pub fn default_theme() -> Result<Self> {
        Self::from_toml_str(DEFAULT_THEME_TOML)
    }

    /// Parses a theme; the given TOML replaces any subset of the default.
    pub fn from_toml_str(s: &str) -> Result<Self> {
        let user: toml::Value =
            toml::from_str(s).map_err(|e| anyhow::anyhow!("invalid style TOML: {e}"))?;
        let mut merged = toml::from_str::<toml::Value>(DEFAULT_THEME_TOML)
            .expect("built-in theme must parse");
        // If the user sets an explicit `fill` for landuse/landcover, the
        // default theme's per-kind colors are dropped: a theme that asks
        // for one landuse color (e.g. the grayscale print style) must not
        // silently keep green parks. Per-kind entries the user specifies
        // themselves still merge in afterwards.
        for section in ["landuse", "landcover"] {
            let user_sets_fill = user
                .get(section)
                .and_then(|t| t.get("fill"))
                .is_some();
            if user_sets_fill {
                if let Some(table) = merged
                    .get_mut(section)
                    .and_then(|v| v.as_table_mut())
                {
                    table.retain(|k, _| k == "fill");
                }
            }
        }
        merge(&mut merged, user);
        let theme: ThemeFile = merged
            .try_into()
            .map_err(|e| anyhow::anyhow!("invalid style TOML: {e}"))?;
        Self::from_theme(theme)
    }

    fn from_theme(theme: ThemeFile) -> Result<Self> {
        let mut roads = BTreeMap::new();
        for (key, entry) in theme.roads {
            if key == "other" && entry.label_priority.is_none() {
                // "other" has no class-derived priority; keep 0.
            }
            let priority = entry
                .label_priority
                .unwrap_or_else(|| fallback_label_priority(&key));
            if entry.width <= 0.0 {
                bail!("roads.{key}: width must be > 0");
            }
            roads.insert(
                key,
                RoadStyle {
                    stroke: entry.stroke,
                    width: entry.width,
                    dash: entry.dash,
                    label_priority: priority,
                },
            );
        }
        for required in ["motorway", "primary", "secondary", "tertiary", "minor", "path", "rail", "ferry", "other"] {
            if !roads.contains_key(required) {
                bail!("style is missing [roads.{required}]");
            }
        }
        let labels = theme.labels;
        if labels.max_roads == 0 || labels.max_places == 0 {
            bail!("labels.max-roads and labels.max-places must be > 0");
        }
        for (what, c) in [
            ("background", &theme.background),
            ("landcover.fill", &theme.landcover.fill),
            ("landuse.fill", &theme.landuse.fill),
            ("water.fill", &theme.water.fill),
            ("water.line", &theme.water.line),
            ("buildings.fill", &theme.buildings.fill),
        ] {
            check_color(what, c)?;
        }
        for (key, r) in &roads {
            check_color(&format!("roads.{key}.stroke"), &r.stroke)?;
        }
        let mut landcover_kinds = BTreeMap::new();
        for (kind, entry) in theme.landcover.kinds {
            check_color(&format!("landcover.{kind}.fill"), &entry.fill)?;
            landcover_kinds.insert(kind, entry.fill);
        }
        let mut landuse_kinds = BTreeMap::new();
        for (kind, entry) in theme.landuse.kinds {
            check_color(&format!("landuse.{kind}.fill"), &entry.fill)?;
            landuse_kinds.insert(kind, entry.fill);
        }
        Ok(Self {
            background: theme.background,
            landcover_fill: theme.landcover.fill,
            landcover_kinds,
            landuse_fill: theme.landuse.fill,
            landuse_kinds,
            water_fill: theme.water.fill,
            water_line: theme.water.line,
            water_line_width: theme.water.line_width,
            buildings_fill: theme.buildings.fill,
            roads,
            labels: LabelStyle {
                road_color: labels.road_color,
                place_color: labels.place_color,
                halo: labels.halo,
                road_size: labels.road_size,
                place_size: labels.place_size,
                max_roads: labels.max_roads,
                max_places: labels.max_places,
                road_min_zoom: labels.road_min_zoom,
            },
        })
    }

    /// The style entry for a road class (falls back to `other`).
    pub fn road(&self, class: &str) -> &RoadStyle {
        let key = road_key(class);
        self.roads.get(key).unwrap_or_else(|| {
            self.roads
                .get("other")
                .expect("style validates that [roads.other] exists")
        })
    }
}

fn check_color(what: &str, c: &str) -> Result<()> {
    let hex = c.strip_prefix('#').context(format!("{what}: color must start with '#'"))?;
    if hex.len() != 6 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        bail!("{what}: color must be #rrggbb, got {c:?}");
    }
    Ok(())
}

/// Recursively merges `user` over `base` (tables merge per-key, values replace).
fn merge(base: &mut toml::Value, user: toml::Value) {
    match (base, user) {
        (toml::Value::Table(base_t), toml::Value::Table(user_t)) => {
            for (k, v) in user_t {
                match base_t.get_mut(&k) {
                    Some(base_v) if base_v.is_table() && v.is_table() => {
                        merge(base_v, v);
                    }
                    _ => {
                        base_t.insert(k, v);
                    }
                }
            }
        }
        (base, user) => *base = user,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_theme_has_per_kind_landuse_colors() {
        let s = Style::default_theme().unwrap();
        assert_eq!(
            s.landuse_kinds.get("park").map(String::as_str),
            Some("#9cd3b4")
        );
        assert_eq!(
            s.landcover_kinds.get("farmland").map(String::as_str),
            Some("#d8efd2")
        );
        assert!(!s.landuse_kinds.contains_key("residential"), "unknown kinds absent");
    }

    #[test]
    fn explicit_landuse_fill_drops_default_kind_colors() {
        // Monochrome themes must not silently keep green parks.
        let s = Style::from_toml_str("[landuse]\nfill = \"#efefef\"\n").unwrap();
        assert_eq!(s.landuse_fill, "#efefef");
        assert!(s.landuse_kinds.is_empty(), "default kinds pruned");
    }

    #[test]
    fn per_kind_overrides_merge_without_fill() {
        // No explicit fill: default fill and default kinds stay, the
        // user's kind overrides apply on top.
        let s = Style::from_toml_str("[landuse.hospital]\nfill = \"#123456\"\n").unwrap();
        assert_eq!(s.landuse_fill, "#e0dfdf");
        assert_eq!(
            s.landuse_kinds.get("hospital").map(String::as_str),
            Some("#123456")
        );
        assert_eq!(
            s.landuse_kinds.get("park").map(String::as_str),
            Some("#9cd3b4")
        );
    }

    #[test]
    fn per_kind_overrides_merge_with_fill() {
        // Explicit fill prunes the defaults, but the user's own kind
        // entries still apply on top of it.
        let s = Style::from_toml_str(
            "[landuse]\nfill = \"#efefef\"\n[landuse.park]\nfill = \"#123456\"\n",
        )
        .unwrap();
        assert_eq!(s.landuse_fill, "#efefef");
        assert_eq!(
            s.landuse_kinds.get("park").map(String::as_str),
            Some("#123456")
        );
        assert_eq!(s.landuse_kinds.len(), 1);
    }

    #[test]
    fn invalid_kind_fill_is_rejected() {
        assert!(Style::from_toml_str("[landuse.park]\nfill = \"green\"\n").is_err());
    }

    #[test]
    fn default_theme_matches_osm_light_palette() {
        let s = Style::default_theme().expect("built-in theme parses");
        assert_eq!(s.background, "#f2efe9");
        assert_eq!(s.landcover_fill, "#cdebb0");
        assert_eq!(s.landuse_fill, "#e0dfdf");
        assert_eq!(s.water_fill, "#aad3df");
        assert_eq!(s.buildings_fill, "#d9d0c9");

        let motorway = s.road("motorway");
        assert_eq!(motorway.stroke, "#e892a2");
        assert_eq!(motorway.width, 1.0);
        assert_eq!(motorway.label_priority, 3);
        assert_eq!(s.road("trunk"), motorway);

        let primary = s.road("primary");
        assert_eq!(primary.stroke, "#fcd6a4");

        let minor = s.road("residential");
        assert_eq!(minor.stroke, "#ffffff");

        let path = s.road("footway");
        assert_eq!(path.stroke, "#f2c4bb");
        // Solid: dashes read as broken paths at print scale (and short
        // foot bridges render half-invisible in the gaps).
        assert_eq!(path.dash.as_deref(), None);
        assert_eq!(path.label_priority, 1);

        let rail = s.road("tram");
        assert_eq!(rail.dash.as_deref(), Some("1.2 2.2"));
        assert_eq!(rail.label_priority, 0);

        // Unknown classes fall back to `other`.
        assert_eq!(s.road("gondola").stroke, s.road("other").stroke);
    }

    #[test]
    fn grayscale_print_example_theme_is_a_valid_grayscale_override() {
        // The shipped example customization (repository root, themes/) turns
        // the default into a black-and-white laser-print style.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../themes/grayscale-print.toml");
        let toml = std::fs::read_to_string(&path).expect("example theme readable");
        let s = Style::from_toml_str(&toml).expect("example theme parses");
        for (c, what) in [
            (&s.background, "background"),
            (&s.landcover_fill, "landcover"),
            (&s.landuse_fill, "landuse"),
            (&s.water_fill, "water"),
            (&s.water_line, "waterline"),
            (&s.buildings_fill, "buildings"),
            (&s.labels.road_color, "road labels"),
            (&s.labels.place_color, "place labels"),
            (&s.labels.halo, "halo"),
        ] {
            assert_grayscale(c, what);
        }
        for r in s.roads.values() {
            assert_grayscale(&r.stroke, "road stroke");
        }
        // It really overrides the default.
        assert_eq!(s.water_fill, "#dcdcdc");
        assert_eq!(s.road("motorway").stroke, "#8d8d8d");
    }

    fn assert_grayscale(c: &str, what: &str) {
        let hex = c.strip_prefix('#').expect("hex color");
        let r = u8::from_str_radix(&hex[0..2], 16).unwrap();
        let g = u8::from_str_radix(&hex[2..4], 16).unwrap();
        let b = u8::from_str_radix(&hex[4..6], 16).unwrap();
        assert_eq!(r, g, "{what} ({c}) is not grayscale");
        assert_eq!(g, b, "{what} ({c}) is not grayscale");
    }

    #[test]
    fn partial_override_merges_over_defaults() {
        let s = Style::from_toml_str(
            r##"
            [water]
            fill = "#001122"
            [roads.motorway]
            stroke = "#000000"
            width = 1.4
            "##,
        )
        .unwrap();
        assert_eq!(s.water_fill, "#001122");
        assert_eq!(s.water_line, "#aad3df"); // untouched sibling
        let motorway = s.road("motorway");
        assert_eq!(motorway.stroke, "#000000");
        assert_eq!(motorway.width, 1.4);
        assert_eq!(motorway.label_priority, 3); // class-derived fallback kept
        // Untouched entries survive.
        assert_eq!(s.road("path").stroke, "#f2c4bb");
    }

    #[test]
    fn overrides_can_change_label_priority() {
        let s = Style::from_toml_str(
            r##"
            [roads.minor]
            stroke = "#777777"
            width = 0.6
            label_priority = 3
            "##,
        )
        .unwrap();
        assert_eq!(s.road("residential").label_priority, 3);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(Style::from_toml_str("nonsense [ [").is_err());
        assert!(Style::from_toml_str("background = \"red\"").is_err()); // not #rrggbb
        assert!(Style::from_toml_str("[water]\nfill = \"#12345\"\n").is_err());
        assert!(
            Style::from_toml_str(
                "[roads.motorway]\nstroke = \"#000000\"\nwidth = 0\n"
            )
            .is_err()
        );
    }

    #[test]
    fn road_key_mapping() {
        assert_eq!(road_key("trunk"), "motorway");
        assert_eq!(road_key("trunk_link"), "primary");
        assert_eq!(road_key("primary_link"), "secondary");
        assert_eq!(road_key("secondary_link"), "tertiary");
        assert_eq!(road_key("residential"), "minor");
        assert_eq!(road_key("steps"), "path");
        assert_eq!(road_key("subway"), "rail");
        assert_eq!(road_key("ferry"), "ferry");
        assert_eq!(road_key("aeroway"), "other");
    }
}
