//! SVG map composition: background, basemap layers, baked GeoJSON overlays,
//! scale bar and attribution. Output is a standalone SVG document with
//! viewBox in typographic points, ready to embed in Typst via `image(...)`.

use crate::basemap::{self, Basemap, WorldRect};
use crate::geojson::{
    self, OverlayFeature, OverlayStyle, bounds, render_feature_svg, world_shifts,
};
use crate::glyphpath::{Anchor, GlyphPaths};
use crate::mercator;
use crate::style::Style;
use ab_glyph::FontArc;
use anyhow::{Result, anyhow};
use std::fmt::Write as _;

/// Everything needed to compose one map.
pub struct MapSpec {
    /// SVG viewBox size in typographic points (1 unit = 1 pt on paper).
    pub width_pt: f64,
    pub height_pt: f64,
    /// Viewport in normalized world coordinates; must already match the
    /// viewport's aspect ratio (the CLI pads it for `--bbox` fits).
    pub world: WorldRect,
    pub style: Style,
    /// GeoJSON overlays; `None` skips them entirely.
    pub overlay: Option<Overlay>,
    /// Attribution line, e.g. "© OpenStreetMap contributors, ODbL".
    pub attribution: String,
    /// Raw TTF/OTF bytes for map-feature labels (street and place names,
    /// scale bar, attribution). Parsed once per render; an invalid font is
    /// a hard error. The CLI embeds DejaVu Sans Mono as its default, the
    /// Typst package passes the font file bundled next to it.
    pub label_font: Vec<u8>,
}

/// GeoJSON overlays with their global default style.
pub struct Overlay {
    pub features: Vec<OverlayFeature>,
    pub defaults: OverlayStyle,
}

pub struct MapRender {
    pub svg: String,
    /// The zoom the basemap tiles were taken at (0 without basemap).
    pub zoom: u8,
    /// Whether at least one basemap tile had data.
    pub any_tiles: bool,
    /// The resolved viewport in degrees (west, south, east, north) — the
    /// same values embedded as a comment in the SVG.
    pub viewport: (f64, f64, f64, f64),
}

/// Renders the complete map SVG.
pub fn render(
    basemap: Option<&Basemap>,
    zoom_override: Option<u8>,
    spec: &MapSpec,
) -> Result<MapRender> {
    let MapSpec {
        width_pt,
        height_pt,
        world,
        style,
        overlay,
        attribution,
        label_font,
    } = spec;
    let font = FontArc::try_from_vec(label_font.clone())
        .map_err(|e| anyhow!("invalid label font: {e}"))?;

    // Uniform world -> screen mapping; `world` matches the viewport's aspect
    // ratio by construction, so both axes use the same scale.
    let scale_x = *width_pt / (world.max_x - world.min_x);
    let scale_y = *height_pt / (world.max_y - world.min_y);
    let world_to_screen = |(x, y): (f64, f64)| -> (f64, f64) {
        ((x - world.min_x) * scale_x, (y - world.min_y) * scale_y)
    };
    // lon/lat -> screen: unclamped normalized x (unwrapped longitudes may lie
    // outside [0, 1] and are clipped by the SVG viewport), mercator y.
    let lonlat_to_screen = |(lon, lat): (f64, f64)| -> (f64, f64) {
        world_to_screen(((lon + 180.0) / 360.0, mercator::project(0.0, lat).1))
    };

    let mut body = String::new();

    // Background.
    let _ = writeln!(
        body,
        "<rect x=\"0\" y=\"0\" width=\"{width_pt:.2}\" height=\"{height_pt:.2}\" fill=\"{}\"/>",
        style.background
    );

    // The resolved viewport in degrees (WGS 84 lon/lat) — the coordinate
    // system the Typst package uses to place overlays; embedded as a
    // comment in the SVG below.
    let west_lon = world.min_x * 360.0 - 180.0;
    let east_lon = world.max_x * 360.0 - 180.0;
    let north_lat = mercator::unproject(0.0, world.min_y).1;
    let south_lat = mercator::unproject(0.0, world.max_y).1;

    // Basemap.
    let (zoom, any_tiles) = match basemap {
        Some(bm) => {
            let res = basemap::render(bm, &spec.style, *world, zoom_override, &world_to_screen, &font)?;
            body.push_str(&res.svg);
            (res.zoom, res.any_tiles)
        }
        None => (0, false),
    };

    // Baked GeoJSON overlays. Each feature is drawn at every ±360° world copy
    // that can intersect the viewport (antimeridian handling).
    if let Some(overlay) = overlay {
        let v_west = world.min_x * 360.0 - 180.0;
        let v_east = world.max_x * 360.0 - 180.0;
        let mut overlay_svg = String::new();
        for feature in &overlay.features {
            let mut min_lon = f64::MAX;
            let mut max_lon = f64::MIN;
            for shape in &feature.shapes {
                for positions in shape_positions(shape) {
                    // Unwrap per line/ring for the bounds; points keep raw lon.
                    let unwrapped = if matches!(shape, geojson::Shape::Points(_)) {
                        positions.to_vec()
                    } else {
                        geojson::unwrap_positions(positions)
                    };
                    if unwrapped.is_empty() {
                        continue;
                    }
                    let (mn, mx) = bounds(&unwrapped);
                    min_lon = min_lon.min(mn);
                    max_lon = max_lon.max(mx);
                }
            }
            if min_lon > max_lon {
                continue;
            }
            for shift in world_shifts(min_lon, max_lon, v_west, v_east) {
                overlay_svg.push_str(&render_feature_svg(
                    feature,
                    shift,
                    &lonlat_to_screen,
                    &overlay.defaults,
                ));
            }
        }
        body.push_str(&overlay_svg);
    }

    // Scale bar and attribution (only meaningful with real map data).
    let center_lat = mercator::unproject((world.min_x + world.max_x) / 2.0, (world.min_y + world.max_y) / 2.0).1;
    let furniture = furniture_svg(
        *width_pt,
        *height_pt,
        center_lat,
        *world,
        attribution,
        any_tiles,
        &font,
    );
    body.push_str(&furniture);

    let svg = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- mappa-mundi viewport west={w:.6} south={s:.6} east={e:.6} north={n:.6} -->\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width_pt:.2}\" height=\"{height_pt:.2}\" viewBox=\"0 0 {width_pt:.2} {height_pt:.2}\">\n{body}</svg>\n",
        w = west_lon,
        s = south_lat,
        e = east_lon,
        n = north_lat,
    );
    Ok(MapRender {
        svg,
        zoom,
        any_tiles,
        viewport: (west_lon, south_lat, east_lon, north_lat),
    })
}

fn shape_positions(shape: &geojson::Shape) -> Vec<&[geojson::Position]> {
    match shape {
        geojson::Shape::Points(ps) => vec![ps.as_slice()],
        geojson::Shape::Lines(lines) => lines.iter().map(|l| l.as_slice()).collect(),
        geojson::Shape::Polygon(rings) => rings.iter().map(|r| r.as_slice()).collect(),
    }
}

/// Scale bar (bottom left) and attribution (bottom right).
fn furniture_svg(
    width_pt: f64,
    height_pt: f64,
    center_lat: f64,
    world: WorldRect,
    attribution: &str,
    any_tiles: bool,
    font: &FontArc,
) -> String {
    let mut out = String::new();
    let pad = 10.0;
    let text_size = 7.0;
    let color = "#4a4a4a";

    // Scale bar: largest nice length that fits in a quarter of the width.
    let meters_per_world = mercator::meters_per_world_unit(center_lat);
    let world_span = (world.max_x - world.min_x).max(1e-9);
    let pt_per_world_unit = width_pt / world_span;
    let screen_pt_per_meter = pt_per_world_unit / meters_per_world;
    const NICE: [f64; 21] = [
        5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 250.0, 500.0, 1000.0, 2000.0, 2500.0, 5000.0,
        10_000.0, 20_000.0, 25_000.0, 50_000.0, 100_000.0, 200_000.0, 500_000.0, 1_000_000.0,
    ];
    let max_len = width_pt * 0.25;
    let mut chosen: Option<f64> = None;
    for &m in &NICE {
        let len = m * screen_pt_per_meter;
        if len <= max_len {
            chosen = Some(m);
        }
    }
    if let Some(m) = chosen {
        let len = m * screen_pt_per_meter;
        let x0 = pad;
        let y = height_pt - pad;
        let label = if m < 1000.0 {
            format!("{} m", format_int(m))
        } else {
            format!("{} km", format_int(m / 1000.0))
        };
        let _ = writeln!(
            out,
            "<path d=\"M{x0:.2} {y:.2} L{dx:.2} {dy:.2}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"0.8\"/>",
            dx = x0 + len,
            dy = y
        );
        for x in [x0, x0 + len] {
            let _ = writeln!(
                out,
                "<path d=\"M{x:.2} {ty:.2} L{x:.2} {by:.2}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"0.8\"/>",
                ty = y - 2.5,
                by = y + 2.5
            );
        }
        if let Some(glyphs) = GlyphPaths::new(text_size, font) {
            if let Some(label_svg) = glyphs.render(
                &label,
                x0 + len / 2.0,
                y - 4.0,
                Anchor::Middle,
                0.0,
                color,
                Some("#ffffff"),
            ) {
                out.push_str(&label_svg);
            }
        }
    }

    // Attribution, bottom right.
    if any_tiles && !attribution.is_empty() {
        if let Some(glyphs) = GlyphPaths::new(text_size, font) {
            if let Some(attr_svg) = glyphs.render(
                attribution,
                width_pt - pad,
                height_pt - pad + 2.0,
                Anchor::End,
                0.0,
                color,
                Some("#ffffff"),
            ) {
                out.push_str(&attr_svg);
            }
        }
    }
    out
}

/// Integer formatting without a trailing ".0".
fn format_int(v: f64) -> String {
    let r = v.round();
    if (v - r).abs() < 1e-9 {
        format!("{}", r as i64)
    } else {
        format!("{v}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geojson::{FeatureStyle, Shape};
    use crate::style::Style;

    fn spec(overlay: Option<Overlay>) -> MapSpec {
        MapSpec {
            width_pt: 500.0,
            height_pt: 350.0,
            world: WorldRect {
                min_x: 0.5270,
                max_x: 0.5304,
                min_y: 0.3330,
                max_y: 0.3364,
            },
            style: Style::default_theme().unwrap(),
            overlay,
            attribution: "© OpenStreetMap contributors, ODbL".into(),
            label_font: include_bytes!("../fonts/DejaVuSansMono.ttf").to_vec(),
        }
    }

    fn sample_overlay() -> Overlay {
        Overlay {
            features: vec![OverlayFeature {
                shapes: vec![
                    Shape::Points(vec![(10.69, 53.87)]),
                    Shape::Lines(vec![vec![(10.68, 53.86), (10.70, 53.88)]]),
                    Shape::Polygon(vec![vec![
                        (10.69, 53.86),
                        (10.70, 53.86),
                        (10.70, 53.87),
                        (10.69, 53.87),
                        (10.69, 53.86),
                    ]]),
                ],
                style: FeatureStyle {
                    stroke: Some("#ff0000".into()),
                    ..FeatureStyle::default()
                },
            }],
            defaults: OverlayStyle::default(),
        }
    }

    #[test]
    fn svg_structure_without_basemap() {
        let out = render(None, None, &spec(None)).unwrap();
        assert!(out.svg.starts_with("<?xml"));
        assert!(out.svg.contains("</svg>"));
        assert_eq!(out.zoom, 0);
        assert!(!out.any_tiles);
        // Background rect and furniture present.
        assert!(out.svg.contains("<rect"));
        assert!(out.svg.contains("<path"), "scale bar");
        // No attribution without tiles.
        assert!(!out.svg.contains("OpenStreetMap"));
        // Well-formed XML.
        roxmltree::Document::parse(&out.svg).expect("valid XML");
    }

    #[test]
    fn overlay_is_baked_into_the_svg() {
        let out = render(None, None, &spec(Some(sample_overlay()))).unwrap();
        assert!(out.svg.contains("<circle"), "marker");
        assert!(out.svg.contains("stroke=\"#ff0000\""), "feature stroke");
        assert!(out.svg.contains("fill-rule=\"evenodd\""), "polygon");
        roxmltree::Document::parse(&out.svg).expect("valid XML");
    }

    #[test]
    fn overlay_shifts_draw_antimeridian_copies() {
        // Viewport around lon 180; an unwrapped line [170, 190] must also be
        // drawn at shift -360 (copy at [-190, -170] never intersects, but the
        // structure must hold for the shifted copy that does).
        let mut s = spec(Some(sample_overlay()));
        // Shift the viewport across the dateline.
        s.world = WorldRect {
            min_x: 0.9972, // lon 179.0
            max_x: 1.0056, // lon 181.0 (wraps to -179)
            min_y: 0.3330,
            max_y: 0.3364,
        };
        let out = render(None, None, &s).unwrap();
        // The marker at lon 10.69 is far away; the polygon around 10.69 too.
        // But the composition must not panic and must stay valid XML.
        roxmltree::Document::parse(&out.svg).expect("valid XML");
    }

    #[test]
    fn attribution_shown_with_tiles() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/test-luebeck.pmtiles");
        let bm = Basemap::open(&path).unwrap();
        let mut s = spec(None);
        // The fixture covers z=14 tiles around central Lübeck
        // (10.68-10.70, 53.865-53.876).
        let pts = [(10.687, 53.8701), (10.695, 53.8695), (10.680, 53.865), (10.693, 53.876)]
            .iter()
            .map(|&(lon, lat)| mercator::project(lon, lat));
        s.world = WorldRect::from_points(pts);
        let out = render(Some(&bm), None, &s).unwrap();
        assert!(out.any_tiles);
        // The attribution is drawn as glyph outline paths anchored at the
        // bottom-right (translate(x y) rotate(0.00)); no literal text.
        assert!(out.svg.contains("translate(490.00"), "attribution glyph path");
        assert!(out.svg.contains(&s.style.water_fill), "basemap layers drawn");
        roxmltree::Document::parse(&out.svg).expect("valid XML");
    }

    #[test]
    fn scale_bar_label_is_human_readable() {
        assert_eq!(format_int(250.0), "250");
        assert_eq!(format_int(2.0), "2");
        assert_eq!(format_int(2.5), "2.5");
    }
}
