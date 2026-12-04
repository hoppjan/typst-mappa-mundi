//! Basemap rendering from PMTiles vector data in the configured style
//! (default: a printer-friendly grayscale style).

use crate::mvt::{self, MvtGeom, MvtValue};
use crate::pmtiles::PmtilesArchive;
use crate::style::Style;
use anyhow::Result;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;

/// Opened extract with a tile cache (decompress once, use repeatedly).
pub struct Basemap {
    archive: PmtilesArchive,
    cache: RefCell<HashMap<(u8, u32, u32), Option<Vec<u8>>>>,
}

impl Basemap {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(path: &std::path::Path) -> Result<Self> {
        Ok(Self {
            archive: PmtilesArchive::open(path)?,
            cache: RefCell::new(HashMap::new()),
        })
    }

    /// Opens an in-memory extract (used by the WASM plugin, which receives
    /// the archive as bytes).
    pub fn from_bytes(data: Vec<u8>) -> Result<Self> {
        Ok(Self {
            archive: PmtilesArchive::from_bytes(data)?,
            cache: RefCell::new(HashMap::new()),
        })
    }

    pub fn min_zoom(&self) -> u8 {
        self.archive.min_zoom
    }

    pub fn max_zoom(&self) -> u8 {
        self.archive.max_zoom
    }

    /// Returns the decompressed tile bytes at (z, x, y); None if not present.
    pub fn tile(&self, z: u8, x: u32, y: u32) -> Result<Option<Vec<u8>>> {
        if let Some(cached) = self.cache.borrow().get(&(z, x, y)) {
            return Ok(cached.clone());
        }
        let tile = self.archive.tile(z, x, y)?;
        self.cache.borrow_mut().insert((z, x, y), tile.clone());
        Ok(tile)
    }
}

/// Rectangle in world coordinates (normalized, y pointing down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldRect {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl WorldRect {
    pub fn from_points(points: impl IntoIterator<Item = (f64, f64)>) -> Self {
        let mut r = Self {
            min_x: f64::MAX,
            min_y: f64::MAX,
            max_x: f64::MIN,
            max_y: f64::MIN,
        };
        for (x, y) in points {
            r.min_x = r.min_x.min(x);
            r.max_x = r.max_x.max(x);
            r.min_y = r.min_y.min(y);
            r.max_y = r.max_y.max(y);
        }
        r
    }

    pub fn expanded(&self, factor: f64) -> Self {
        let dx = (self.max_x - self.min_x).max(1e-9) * factor;
        let dy = (self.max_y - self.min_y).max(1e-9) * factor;
        Self {
            min_x: self.min_x - dx,
            max_x: self.max_x + dx,
            min_y: self.min_y - dy,
            max_y: self.max_y + dy,
        }
    }

    /// True if the rectangles intersect (closed intervals).
    pub fn intersects(&self, other: &WorldRect) -> bool {
        self.min_x <= other.max_x
            && other.min_x <= self.max_x
            && self.min_y <= other.max_y
            && other.min_y <= self.max_y
    }
}

/// Result of the basemap rendering.
pub struct BasemapRender {
    /// SVG group (already in screen coordinates).
    pub svg: String,
    /// True if at least one tile with data was found.
    pub any_tiles: bool,
    /// Chosen zoom (for tests).
    pub zoom: u8,
}

/// Draws the basemap; `to_screen` projects world into screen coordinates.
/// With `zoom_override` the tiles are taken at exactly that zoom (the CLI's
/// `--center --zoom` mode); `None` auto-selects the highest zoom that covers
/// the viewport with <= 24 tiles.
pub fn render(
    basemap: &Basemap,
    style: &Style,
    viewport: WorldRect,
    zoom_override: Option<u8>,
    to_screen: &dyn Fn((f64, f64)) -> (f64, f64),
    font: &ab_glyph::FontArc,
) -> Result<BasemapRender> {
    // Zoom selection: the deepest zoom the extract offers that covers the
    // viewport with <= 128 tiles (at least min_zoom). The tile budget is the
    // only ceiling — wide views fall back to lower, generalized zooms, while
    // small views (the common case for print) use the extract's deepest
    // level. Protomaps extracts end at z15 (the planet build ships no more,
    // map viewers fake deeper levels by overzooming); extracts built with
    // tilemaker from .osm.pbf go deeper and render with full detail.
    let z_cap = basemap.max_zoom().max(basemap.min_zoom());
    let mut zoom = basemap.min_zoom();
    let mut best_count = u32::MAX;
    for z in (basemap.min_zoom()..=z_cap).rev() {
        let count = tile_count(viewport, z);
        if count <= 128 {
            zoom = z;
            best_count = count;
            break;
        }
    }
    if best_count == u32::MAX {
        // Even min_zoom needs many tiles -> floor at min_zoom.
        zoom = basemap.min_zoom();
    }
    if let Some(z) = zoom_override {
        zoom = z.clamp(basemap.min_zoom(), basemap.max_zoom());
    }

    let (tx0, ty0, tx1, ty1) = tile_range(viewport, zoom);
    let scale = 2f64.powi(zoom as i32);
    let mut any_tiles = false;
    // Each tile's content is emitted as its own SVG group, clipped to the
    // tile's screen rectangle: MVT encoders clip geometry with a buffer that
    // extends past the tile edge, so without the clip every tile's overflow
    // paints over its neighbors (water gains fringes, land hides rivers).
    let mut defs = String::new();
    let mut body = String::new();
    // Label candidates from all tiles; drawn after the tile loop, deduped
    // across tiles (the same feature may appear in two) and bounded by the
    // global roads/places caps.
    let mut label_candidates: Vec<Label> = Vec::new();

    for ty in ty0..=ty1 {
        for tx in tx0..=tx1 {
            let Some(tile) = basemap.tile(zoom, tx, ty)? else {
                continue;
            };
            let layers = mvt::decode(&tile)?;
            any_tiles = true;
            // Tile-local draw lists, sorted within the tile.
            let mut fills: Vec<(String, u8)> = Vec::new();
            let mut lines: Vec<LineDraw> = Vec::new();

            for layer in &layers {
                for feature in &layer.features {
                    let props =
                        |key: &str| feature.props.iter().find(|(k, _)| k == key).map(|(_, v)| v);
                    // Protomaps roads carry `kind` ("major_road") plus
                    // `kind_detail` ("tertiary") — the detail is what our
                    // road classes map onto. OpenMapTiles-style extracts
                    // have a direct `class`. Prefer whichever maps to a
                    // known road key.
                    let kind = props("kind").and_then(MvtValue::as_str).unwrap_or("");
                    let detail = props("kind_detail").and_then(MvtValue::as_str).unwrap_or("");
                    let class_prop = props("class").and_then(MvtValue::as_str).unwrap_or("");
                    let known = |s: &str| !s.is_empty() && crate::style::road_key(s) != "other";
                    let class = if known(detail) {
                        detail
                    } else if known(kind) {
                        kind
                    } else if !detail.is_empty() {
                        detail
                    } else if !kind.is_empty() {
                        kind
                    } else {
                        class_prop
                    };
                    // World coordinates of the geometry.
                    let paths: Vec<Vec<(f64, f64)>> = match &feature.geom {
                        MvtGeom::Point(_) => vec![],
                        MvtGeom::Line(ps) | MvtGeom::Polygon(ps) => ps
                            .iter()
                            .map(|ring| {
                                ring.iter()
                                    .map(|&(px, py)| {
                                        (
                                            (tx as f64 + px / layer.extent) / scale,
                                            (ty as f64 + py / layer.extent) / scale,
                                        )
                                    })
                                    .collect()
                            })
                            .collect(),
                    };
                    if paths.is_empty() {
                        // Point layers (place names, water-body labels).
                        if let MvtGeom::Point(pts) = &feature.geom {
                            let name = props("name").and_then(MvtValue::as_str).unwrap_or("");
                            if !name.is_empty()
                                && matches!(layer.name.as_str(), "places" | "place" | "water")
                            {
                                let kind = props("kind_detail")
                                    .or_else(|| props("kind"))
                                    .or_else(|| props("class"))
                                    .and_then(MvtValue::as_str)
                                    .unwrap_or("");
                                let label_kind = match (layer.name.as_str(), kind) {
                                    ("water", _) => LabelKind::Water,
                                    (_, "city" | "town" | "municipality" | "borough" | "suburb" | "neighbourhood") => LabelKind::Place,
                                    _ => {
                                        continue;
                                    }
                                };
                                // Respect the feature's own zoom gate (the
                                // tiles carry min_zoom per feature — the
                                // same data maplibre's symbol layers use).
                                let min_zoom = props("min_zoom")
                                    .and_then(MvtValue::as_f64)
                                    .unwrap_or(0.0);
                                if (zoom as f64) < min_zoom {
                                    continue;
                                }
                                if let Some(&(px, py)) = pts.first() {
                                    let w = (tx as f64 + px / layer.extent) / scale;
                                    let h = (ty as f64 + py / layer.extent) / scale;
                                    let (sx, sy) = to_screen((w, h));
                                    let priority = match label_kind {
                                        LabelKind::Water => 1,
                                        // Cities above suburbs.
                                        LabelKind::Place => if kind == "city" || kind == "town" { 3 } else { 2 },
                                        _ => 2,
                                    };
                                    label_candidates.push(Label {
                                        text: name.to_string(),
                                        sx,
                                        sy,
                                        angle: 0.0,
                                        priority,
                                        kind: label_kind,
                                        subplace: matches!(kind, "suburb" | "neighbourhood" | "quarter" | "macrohood"),
                                    });
                                }
                            }
                        }
                        continue;
                    }
                    match layer.name.as_str() {
                        "landcover" | "park" | "area" => {
                            // OSM carto layer order: landcover (which there
                            // includes residential landuse) first. Per-kind
                            // colors override the default fill.
                            let kind = props("kind")
                                .and_then(MvtValue::as_str)
                                .unwrap_or("");
                            let area = style.landcover_for(kind);
                            fills.push((poly_svg(&paths, to_screen, &area.fill, area.opacity), 0));
                        }
                        "landuse" => {
                            let kind = props("kind")
                                .and_then(MvtValue::as_str)
                                .unwrap_or("");
                            let area = style.landuse_for(kind);
                            fills.push((poly_svg(&paths, to_screen, &area.fill, area.opacity), 0));
                        }
                        "waterway" => {
                            lines.push(LineDraw {
                                svg: line_svg(
                                    &paths,
                                    to_screen,
                                    &style.water_line,
                                    style.water_line_width,
                                    None,
                                    1.0,
                                ),
                                width: style.water_line_width,
                                order: 0,
                            });
                        }
                        "water" => {
                            // Water areas ABOVE landcover (OSM carto draws
                            // them after the landcover layers), so rivers
                            // cut through built-up areas — safe since the
                            // per-tile clip removes the buffer overflow
                            // that used to flood the land.
                            //
                            // The water layer mixes polygons (lakes, wide
                            // rivers) with LineStrings (narrow rivers and
                            // streams): filling a LineString produces a
                            // giant wedge covering half the map, so lines
                            // are stroked as waterways instead, sized by
                            // kind (river > canal > stream).
                            match &feature.geom {
                                mvt::MvtGeom::Polygon(_) => {
                                    fills.push((
                                        poly_svg(&paths, to_screen, &style.water_fill, 1.0),
                                        1,
                                    ));
                                }
                                mvt::MvtGeom::Line(_) => {
                                    let width = match props("kind")
                                        .and_then(MvtValue::as_str)
                                        .unwrap_or("")
                                    {
                                        "river" => 1.4,
                                        "canal" => 1.0,
                                        "stream" => 0.5,
                                        _ => 0.8,
                                    };
                                    lines.push(LineDraw {
                                        svg: line_svg(
                                            &paths,
                                            to_screen,
                                            &style.water_fill,
                                            width,
                                            None,
                                            1.0,
                                        ),
                                        width,
                                        order: 0,
                                    });
                                }
                                mvt::MvtGeom::Point(_) => {}
                            }
                        }
                        "buildings" | "building" => {
                            fills.push((
                                poly_svg(&paths, to_screen, &style.buildings_fill, style.buildings_opacity),
                                2,
                            ));
                        }
                        "transportation" | "roads" => {
                            let road = style.road(class);
                            // Casing first (a wider stroke under the road,
                            // the Protomaps look); roads draw after
                            // waterways, all casings before all roads.
                            if let Some(casing) = &road.casing {
                                lines.push(LineDraw {
                                    svg: line_svg(
                                        &paths,
                                        to_screen,
                                        casing,
                                        road.width + 2.0 * road.casing_extra,
                                        None,
                                        1.0,
                                    ),
                                    width: road.width + 2.0 * road.casing_extra,
                                    order: 1,
                                });
                            }
                            lines.push(LineDraw {
                                svg: line_svg(
                                    &paths,
                                    to_screen,
                                    &road.stroke,
                                    road.width,
                                    road.dash.as_deref(),
                                    road.opacity,
                                ),
                                width: road.width,
                                order: 2,
                            });
                            // Name labels for any named road — but only
                            // from the configured zoom on: at the levels
                            // extracts usually end at (z15), labeled minor
                            // streets are far too dense for a static map.
                            let name = props("name").and_then(MvtValue::as_str).unwrap_or("");
                            if !name.is_empty()
                                && road.label_priority > 0
                                && zoom >= style.labels.road_min_zoom
                            {
                                if let Some(((sx, sy), angle)) =
                                    longest_segment_anchor(&paths, to_screen)
                                {
                                    label_candidates.push(Label {
                                        text: name.to_string(),
                                        sx,
                                        sy,
                                        angle,
                                        priority: road.label_priority,
                                        kind: LabelKind::Road,
                                        subplace: false,
                                    });
                                }
                            }
                        }
                        "transportation_name" => {
                            let name = props("name").and_then(MvtValue::as_str).unwrap_or("");
                            if !name.is_empty() && zoom >= style.labels.road_min_zoom {
                                if let Some(((sx, sy), angle)) =
                                    longest_segment_anchor(&paths, to_screen)
                                {
                                    label_candidates.push(Label {
                                        text: name.to_string(),
                                        sx,
                                        sy,
                                        angle,
                                        priority: 2,
                                        kind: LabelKind::Road,
                                        subplace: false,
                                    });
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }

            // Emit this tile as a clipped group.
            fills.sort_by_key(|(_, order)| *order);
            lines.sort_by_key(|l| (l.order, (l.width * 1000.0) as u32));
            let mut tile_svg = String::new();
            for (path, _) in &fills {
                tile_svg.push_str(path);
                tile_svg.push('\n');
            }
            for l in &lines {
                tile_svg.push_str(&l.svg);
                tile_svg.push('\n');
            }

            defs.push_str(&format!(
                "<clipPath id=\"tile{}x{}\"><rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\"/></clipPath>",
                tx, ty,
                to_screen((tx as f64 / scale, ty as f64 / scale)).0,
                to_screen((tx as f64 / scale, ty as f64 / scale)).1,
                (to_screen(((tx + 1) as f64 / scale, ty as f64 / scale)).0
                    - to_screen((tx as f64 / scale, ty as f64 / scale)).0)
                .abs(),
                (to_screen((tx as f64 / scale, (ty + 1) as f64 / scale)).1
                    - to_screen((tx as f64 / scale, ty as f64 / scale)).1)
                .abs(),
            ));
            body.push_str(&format!(
                "<g clip-path=\"url(#tile{}x{})\">\n{}</g>\n",
                tx, ty, tile_svg
            ));
        }
    }

    // Labels: collision-detected, capped, and drawn unclipped ABOVE all
    // tiles — a label anchored in tile A must not be cut at A's edge nor
    // overdrawn by later tiles' fills. Maplibre-style: candidates are
    // priority-ordered and greedily accepted; a candidate overlapping an
    // accepted label's box is dropped (same-text dedupe falls out of the
    // overlap test naturally).
    label_candidates.sort_by(|a, b| {
        (b.priority, b.text.clone()).cmp(&(a.priority, a.text.clone()))
    });
    let mut occupied: Vec<(f64, f64, f64, f64)> = Vec::new();
    let mut roads_seen = 0usize;
    let mut places_seen = 0usize;
    let mut water_seen = 0usize;
    // Screen extent of the map: labels anchored outside (their text pokes
    // in from the edge, half-cut) are dropped.
    let (ex0, ey0) = to_screen((viewport.min_x, viewport.max_y));
    let (ex1, ey1) = to_screen((viewport.max_x, viewport.min_y));
    let (x_lo, x_hi) = (ex0.min(ex1), ex0.max(ex1));
    let (y_lo, y_hi) = (ey0.min(ey1), ey0.max(ey1));
    let edge = 8.0;
    for label in &label_candidates {
        let bbox = label.bbox(&style.labels, font);
        if occupied
            .iter()
            .any(|o| bbox.0 < o.2 && bbox.2 > o.0 && bbox.1 < o.3 && bbox.3 > o.1)
        {
            continue;
        }
        if label.sx < x_lo - edge
            || label.sx > x_hi + edge
            || label.sy < y_lo - edge
            || label.sy > y_hi + edge
        {
            continue;
        }
        match label.kind {
            LabelKind::Road => {
                if roads_seen >= style.labels.max_roads {
                    continue;
                }
                roads_seen += 1;
            }
            LabelKind::Place => {
                if places_seen >= style.labels.max_places {
                    continue;
                }
                places_seen += 1;
            }
            LabelKind::Water => {
                if water_seen >= style.labels.max_water {
                    continue;
                }
                water_seen += 1;
            }
        }
        occupied.push(bbox);
        body.push_str(&label.render(&style.labels, font));
    }

    let mut svg = String::new();
    svg.push_str(&format!("<defs>{defs}</defs>\n"));
    svg.push_str(&body);

    Ok(BasemapRender {
        svg,
        any_tiles,
        zoom,
    })
}

#[derive(Debug)]
struct LineDraw {
    svg: String,
    width: f64,
    /// Draw order within the tile's lines: waterways first (bridges must
    /// cross over them), roads after, each group narrow-over-wide.
    order: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LabelKind {
    Road,
    Place,
    Water,
}

#[derive(Debug)]
struct Label {
    text: String,
    sx: f64,
    sy: f64,
    angle: f64,
    priority: u8,
    kind: LabelKind,
    /// Sub-place (suburb/neighbourhood): Protomaps renders these a step
    /// lighter than city labels.
    subplace: bool,
}

impl Label {
    fn render(&self, labels: &crate::style::LabelStyle, font: &ab_glyph::FontArc) -> String {
        use crate::glyphpath::{Anchor, GlyphPaths};
        // Rotate upright (readable left to right).
        let mut angle = self.angle;
        if angle > 90.0 {
            angle -= 180.0;
        } else if angle < -90.0 {
            angle += 180.0;
        }
        let (size, fill, halo, offset_y) = match self.kind {
            LabelKind::Place if self.subplace => {
                (labels.place_size, &labels.subplace_color, &labels.place_halo, -6.0)
            }
            LabelKind::Place => (labels.place_size, &labels.place_color, &labels.place_halo, -6.0),
            LabelKind::Road => (labels.road_size, &labels.road_color, &labels.halo, 0.0),
            LabelKind::Water => (labels.water_size, &labels.water_color, &labels.water_halo, 0.0),
        };
        let Some(glyphs) = GlyphPaths::new(size, font) else {
            return String::new();
        };
        glyphs
            .render(
                &self.text,
                self.sx,
                self.sy + offset_y,
                Anchor::Middle,
                angle,
                fill,
                Some(halo),
            )
            .unwrap_or_default()
    }

    /// Screen-space bounding box (axis-aligned, conservative for rotated
    /// labels) — the basis for the collision check.
    fn bbox(&self, labels: &crate::style::LabelStyle, font: &ab_glyph::FontArc) -> (f64, f64, f64, f64) {
        use crate::glyphpath::GlyphPaths;
        let (size, offset_y) = match self.kind {
            LabelKind::Place => (labels.place_size, -6.0),
            LabelKind::Road => (labels.road_size, 0.0),
            LabelKind::Water => (labels.water_size, 0.0),
        };
        let w = GlyphPaths::new(size, font)
            .map(|g| g.width(&self.text))
            .unwrap_or(0.0)
            .max(size);
        let h = size * 1.25;
        let (cx, cy) = (self.sx, self.sy + offset_y);
        let (rw, rh) = (
            w * self.angle.to_radians().cos().abs() + h * self.angle.to_radians().sin().abs(),
            w * self.angle.to_radians().sin().abs() + h * self.angle.to_radians().cos().abs(),
        );
        let pad = 1.0;
        (
            cx - rw / 2.0 - pad,
            cy - rh / 2.0 - pad,
            cx + rw / 2.0 + pad,
            cy + rh / 2.0 + pad,
        )
    }
}

pub fn tile_range(r: WorldRect, z: u8) -> (u32, u32, u32, u32) {
    let n = 2f64.powi(z as i32);
    let clamp = |v: f64| (v.floor().max(0.0).min(n - 1.0) as u32).min(n as u32 - 1);
    (
        clamp(r.min_x * n),
        clamp(r.min_y * n),
        clamp(r.max_x * n),
        clamp(r.max_y * n),
    )
}

pub fn tile_count(r: WorldRect, z: u8) -> u32 {
    let (x0, y0, x1, y1) = tile_range(r, z);
    (x1 - x0 + 1) * (y1 - y0 + 1)
}

fn poly_svg(
    paths: &[Vec<(f64, f64)>],
    to_screen: &dyn Fn((f64, f64)) -> (f64, f64),
    color: &str,
    opacity: f64,
) -> String {
    let mut d = String::new();
    for path in paths {
        if path.len() < 2 {
            continue;
        }
        for (i, &(w, h)) in path.iter().enumerate() {
            let (x, y) = to_screen((w, h));
            if i == 0 {
                let _ = write!(d, "M{x:.2} {y:.2} ");
            } else {
                let _ = write!(d, "L{x:.2} {y:.2} ");
            }
        }
        d.push_str("Z ");
    }
    if d.is_empty() {
        return String::new();
    }
    let opacity = if opacity < 1.0 {
        format!(" fill-opacity=\"{opacity:.2}\"")
    } else {
        String::new()
    };
    format!("<path d=\"{d}\" fill=\"{color}\"{opacity} fill-rule=\"evenodd\" stroke=\"none\"/>")
}

#[allow(clippy::too_many_arguments)]
fn line_svg(
    paths: &[Vec<(f64, f64)>],
    to_screen: &dyn Fn((f64, f64)) -> (f64, f64),
    color: &str,
    width: f64,
    dash: Option<&str>,
    opacity: f64,
) -> String {
    let mut d = String::new();
    for path in paths {
        if path.len() < 2 {
            continue;
        }
        for (i, &(w, h)) in path.iter().enumerate() {
            let (x, y) = to_screen((w, h));
            if i == 0 {
                let _ = write!(d, "M{x:.2} {y:.2} ");
            } else {
                let _ = write!(d, "L{x:.2} {y:.2} ");
            }
        }
    }
    if d.is_empty() {
        return String::new();
    }
    let dash_attr = dash
        .map(|d| format!(" stroke-dasharray=\"{d}\""))
        .unwrap_or_default();
    let opacity_attr = if opacity < 1.0 {
        format!(" stroke-opacity=\"{opacity:.2}\"")
    } else {
        String::new()
    };
    format!(
        "<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{width:.2}\" stroke-linejoin=\"round\" stroke-linecap=\"round\"{dash_attr}{opacity_attr}/>"
    )
}

/// Longest segment of a line string -> midpoint + angle (degrees).
fn longest_segment_anchor(
    paths: &[Vec<(f64, f64)>],
    to_screen: &dyn Fn((f64, f64)) -> (f64, f64),
) -> Option<((f64, f64), f64)> {
    let mut best: Option<(f64, (f64, f64), f64)> = None;
    for path in paths {
        if path.len() < 2 {
            continue;
        }
        for w in path.windows(2) {
            let (x1, y1) = to_screen(w[0]);
            let (x2, y2) = to_screen(w[1]);
            let len = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt();
            if best.as_ref().is_none_or(|(l, _, _)| len > *l) {
                let angle = (y2 - y1).atan2(x2 - x1).to_degrees();
                best = Some((len, ((x1 + x2) / 2.0, (y1 + y2) / 2.0), angle));
            }
        }
    }
    best.map(|(_, pos, angle)| (pos, angle))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_font() -> ab_glyph::FontArc {
        ab_glyph::FontArc::try_from_slice(include_bytes!("../fonts/DejaVuSansMono.ttf"))
            .expect("bundled font parses")
    }


    fn fixture() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/test-luebeck.pmtiles")
    }

    /// WorldRect around a synthetic Lübeck-ish area in normalized world
    /// coordinates (the fixture is a hand-made extract around 10.69, 53.87).
    fn luebeck_rect() -> WorldRect {
        let pts = [
            (10.687, 53.8701),
            (10.691, 53.873),
            (10.695, 53.8695),
            (10.686, 53.8655),
            (10.680, 53.865),
            (10.693, 53.876),
        ]
        .iter()
        .map(|&(lon, lat)| crate::mercator::project(lon, lat));
        WorldRect::from_points(pts).expanded(0.10)
    }

    #[test]
    fn renders_default_theme_layers() {
        let bm = Basemap::open(&fixture()).expect("fixture readable");
        let style = Style::default_theme().unwrap();
        let rect = luebeck_rect();
        let res = render(&bm, &style, rect, None, &|p| (p.0 * 1000.0, p.1 * 1000.0), &test_font()).unwrap();
        assert!(res.any_tiles, "fixture must provide tiles");
        assert!(res.svg.contains(&style.landcover_fill), "landcover");
        assert!(res.svg.contains(&style.water_fill), "water");
    }

    #[test]
    fn render_respects_custom_style() {
        let bm = Basemap::open(&fixture()).unwrap();
        let style = Style::from_toml_str(
            "[water]\nfill = \"#001122\"\n[landcover]\nfill = \"#abcdef\"\n",
        )
        .unwrap();
        let rect = luebeck_rect();
        let res = render(&bm, &style, rect, None, &|p| (p.0 * 1000.0, p.1 * 1000.0), &test_font()).unwrap();
        assert!(res.any_tiles);
        assert!(res.svg.contains("#001122"), "custom water fill");
        assert!(!res.svg.contains("#dcdcdc"), "default water fill gone");
    }

    #[test]
    fn empty_region_renders_without_tiles() {
        let bm = Basemap::open(&fixture()).unwrap();
        let style = Style::default_theme().unwrap();
        // Somewhere in the Pacific, far from the fixture's tiles.
        let rect = WorldRect::from_points(
            [crate::mercator::project(-150.0, -20.0), crate::mercator::project(-149.0, -19.0)],
        );
        let res = render(&bm, &style, rect, None, &|p| (p.0 * 1000.0, p.1 * 1000.0), &test_font()).unwrap();
        assert!(!res.any_tiles);
        // Only the <defs> (empty) remains — no tile groups, no fills.
        assert!(res.svg.contains("<defs></defs>"));
        assert!(!res.svg.contains("<path d="));
    }

    #[test]
    fn world_rect_helpers() {
        let r = WorldRect { min_x: 0.0, min_y: 0.0, max_x: 1.0, max_y: 1.0 };
        assert!(r.intersects(&WorldRect { min_x: 0.9, min_y: 0.9, max_x: 2.0, max_y: 2.0 }));
        assert!(!r.intersects(&WorldRect { min_x: 2.0, min_y: 0.0, max_x: 3.0, max_y: 1.0 }));
        let e = WorldRect::from_points([(0.5, 0.5)]).expanded(0.1);
        assert!(e.min_x < 0.5 && e.max_x > 0.5);
    }
}
