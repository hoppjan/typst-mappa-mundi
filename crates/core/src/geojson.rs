//! GeoJSON (RFC 7946) parsing, per-feature styling and SVG rendering of
//! overlays on top of the basemap.
//!
//! Supported inputs: a single GeoJSON object (Geometry, Feature or
//! FeatureCollection, §3) or an array of such objects. Foreign members (§6.1)
//! and `bbox` (§5) are ignored; features with `null` geometry (§3.2) are
//! skipped. Positions are `[lon, lat]` with optional elevation (§3.1.1, §4).
//!
//! Per-feature styling follows the simplestyle convention, with keys read
//! from the feature's `properties` object: `stroke`, `stroke-width`, `fill`,
//! `stroke-opacity`, `fill-opacity`, `marker-color`, `marker-size`.

use anyhow::{Result, bail};
use serde_json::Value;

/// A position: (longitude, latitude) in degrees.
pub type Position = (f64, f64);

/// The drawable shapes of one feature, already narrowed from its GeoJSON
/// geometry type.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// Zero or more point markers.
    Points(Vec<Position>),
    /// Zero or more open polylines.
    Lines(Vec<Vec<Position>>),
    /// One polygon: exterior ring first, interior rings (holes) after.
    Polygon(Vec<Vec<Position>>),
}

/// Per-feature style parsed from simplestyle-compatible properties.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FeatureStyle {
    /// Line/polygon-outline color.
    pub stroke: Option<String>,
    pub stroke_width: Option<f64>,
    pub stroke_opacity: Option<f64>,
    /// Polygon fill color (`None` = unfilled).
    pub fill: Option<String>,
    pub fill_opacity: Option<f64>,
    /// Point marker color and diameter.
    pub marker_color: Option<String>,
    pub marker_size: Option<f64>,
}

/// Global overlay defaults (the CLI's `geojson-*` settings).
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayStyle {
    pub stroke: String,
    pub stroke_width: f64,
    pub fill: Option<String>,
    pub marker_color: String,
    pub marker_size: f64,
}

impl Default for OverlayStyle {
    fn default() -> Self {
        Self {
            stroke: "#2660a4".into(),
            stroke_width: 1.0,
            fill: None,
            marker_color: "#ff0000".into(),
            marker_size: 12.0,
        }
    }
}

/// One parsed feature: its shapes plus resolved styling.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayFeature {
    pub shapes: Vec<Shape>,
    pub style: FeatureStyle,
}

/// Parses GeoJSON text (or bytes) into overlay features.
pub fn parse(bytes: &[u8]) -> Result<Vec<OverlayFeature>> {
    let value: Value =
        serde_json::from_slice(bytes).map_err(|e| anyhow::anyhow!("invalid GeoJSON: {e}"))?;
    features_from_value(&value)
}

fn features_from_value(value: &Value) -> Result<Vec<OverlayFeature>> {
    match value {
        Value::Array(items) => {
            // Accept bare arrays of objects (GeoJSON text sequences).
            let mut out = Vec::new();
            for item in items {
                out.extend(features_from_value(item)?);
            }
            Ok(out)
        }
        Value::Object(obj) => match obj.get("type").and_then(Value::as_str).unwrap_or("") {
            "FeatureCollection" => {
                let mut out = Vec::new();
                for f in obj.get("features").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[]) {
                    out.extend(features_from_value(f)?);
                }
                Ok(out)
            }
            "Feature" => {
                let geometry = obj.get("geometry");
                if matches!(geometry, None | Some(Value::Null)) {
                    return Ok(vec![]); // unlocated feature (§3.2)
                }
                let Some(geometry) = geometry else {
                    return Ok(vec![]);
                };
                let props = obj.get("properties").and_then(Value::as_object);
                let style = FeatureStyle::from_props(props)?;
                let mut out = Vec::new();
                collect_geometry(geometry, &style, &mut out)?;
                Ok(out)
            }
            "Point" | "MultiPoint" | "LineString" | "MultiLineString" | "Polygon"
            | "MultiPolygon" | "GeometryCollection" => {
                // A bare geometry object; RFC 7946 §7.1 says geometries must
                // not have "properties", so only global defaults apply.
                let mut out = Vec::new();
                collect_geometry(value, &FeatureStyle::default(), &mut out)?;
                Ok(out)
            }
            other => bail!("unsupported GeoJSON type {other:?}"),
        },
        _ => bail!("GeoJSON must be an object (or array of objects)"),
    }
}

/// Appends the shapes of a geometry object (recursing through collections).
fn collect_geometry(value: &Value, style: &FeatureStyle, out: &mut Vec<OverlayFeature>) -> Result<()> {
    let Some(obj) = value.as_object() else {
        bail!("GeoJSON geometry must be an object");
    };
    let t = obj.get("type").and_then(Value::as_str).unwrap_or("");
    let coords = |obj: &serde_json::Map<String, Value>| obj.get("coordinates").cloned();
    match t {
        "Point" => {
            let pos = position(&coords(obj).unwrap_or(Value::Null))?;
            if let Some(pos) = pos {
                out.push(OverlayFeature {
                    shapes: vec![Shape::Points(vec![pos])],
                    style: style.clone(),
                });
            }
        }
        "MultiPoint" => {
            let mut pts = Vec::new();
            if let Some(items) = coords(obj).unwrap_or(Value::Null).as_array() {
                for item in items {
                    if let Some(pos) = position(item)? {
                        pts.push(pos);
                    }
                }
            }
            if !pts.is_empty() {
                out.push(OverlayFeature {
                    shapes: vec![Shape::Points(pts)],
                    style: style.clone(),
                });
            }
        }
        "LineString" => {
            let line = positions(&coords(obj).unwrap_or(Value::Null))?;
            if line.len() >= 2 {
                out.push(OverlayFeature {
                    shapes: vec![Shape::Lines(vec![line])],
                    style: style.clone(),
                });
            }
        }
        "MultiLineString" => {
            let mut lines = Vec::new();
            if let Some(items) = coords(obj).unwrap_or(Value::Null).as_array() {
                for item in items {
                    let line = positions(item)?;
                    if line.len() >= 2 {
                        lines.push(line);
                    }
                }
            }
            if !lines.is_empty() {
                out.push(OverlayFeature {
                    shapes: vec![Shape::Lines(lines)],
                    style: style.clone(),
                });
            }
        }
        "Polygon" => {
            let rings = rings(&coords(obj).unwrap_or(Value::Null))?;
            if let Some(rings) = rings {
                out.push(OverlayFeature {
                    shapes: vec![Shape::Polygon(rings)],
                    style: style.clone(),
                });
            }
        }
        "MultiPolygon" => {
            if let Some(polys) = coords(obj).unwrap_or(Value::Null).as_array() {
                for poly in polys {
                    if let Some(rings) = rings(poly)? {
                        out.push(OverlayFeature {
                            shapes: vec![Shape::Polygon(rings)],
                            style: style.clone(),
                        });
                    }
                }
            }
        }
        "GeometryCollection" => {
            for g in obj.get("geometries").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[]) {
                collect_geometry(g, style, out)?;
            }
        }
        other => bail!("unsupported GeoJSON geometry type {other:?}"),
    }
    Ok(())
}

/// Parses one position `[lon, lat, ...]` (extra elements ignored, §3.1.1).
fn position(value: &Value) -> Result<Option<Position>> {
    let Some(arr) = value.as_array() else {
        bail!("GeoJSON position must be an array");
    };
    if arr.len() < 2 {
        bail!("GeoJSON position needs at least two elements");
    }
    let lon = arr[0].as_f64().ok_or_else(|| anyhow::anyhow!("GeoJSON position lon must be a number"))?;
    let lat = arr[1].as_f64().ok_or_else(|| anyhow::anyhow!("GeoJSON position lat must be a number"))?;
    if !(-180.0..=180.0).contains(&lon) {
        bail!("GeoJSON longitude {lon} out of range [-180, 180]");
    }
    if !(-90.0..=90.0).contains(&lat) {
        bail!("GeoJSON latitude {lat} out of range [-90, 90]");
    }
    Ok(Some((lon, lat)))
}

/// Parses an array of positions (a line or ring).
fn positions(value: &Value) -> Result<Vec<Position>> {
    let Some(arr) = value.as_array() else {
        bail!("GeoJSON line/ring must be an array of positions");
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        if let Some(pos) = position(item)? {
            out.push(pos);
        }
    }
    Ok(out)
}

/// Parses an array of rings; `None` when the polygon has no usable ring.
fn rings(value: &Value) -> Result<Option<Vec<Vec<Position>>>> {
    let Some(arr) = value.as_array() else {
        bail!("GeoJSON polygon must be an array of rings");
    };
    let mut out = Vec::new();
    for item in arr {
        let ring = positions(item)?;
        // A linear ring is a closed LineString with four or more positions
        // (§3.1.6); we accept anything with >= 3 and close it when drawing.
        if ring.len() >= 3 {
            out.push(ring);
        }
    }
    if out.is_empty() {
        Ok(None)
    } else {
        Ok(Some(out))
    }
}


impl FeatureStyle {
    /// Extracts simplestyle-compatible styling from feature properties.
    /// Unknown properties are ignored (RFC 7946 §6.1).
    pub fn from_props(props: Option<&serde_json::Map<String, Value>>) -> Result<Self> {
        let Some(props) = props else {
            return Ok(Self::default());
        };
        let mut s = Self::default();
        if let Some(v) = props.get("stroke") {
            s.stroke = Some(color("stroke", v)?);
        }
        if let Some(v) = props.get("fill") {
            s.fill = Some(color("fill", v)?);
        }
        if let Some(v) = props.get("marker-color") {
            s.marker_color = Some(color("marker-color", v)?);
        }
        if let Some(v) = props.get("stroke-width") {
            s.stroke_width = Some(positive_number("stroke-width", v)?);
        }
        if let Some(v) = props.get("marker-size") {
            s.marker_size = Some(positive_number("marker-size", v)?);
        }
        for (key, slot) in [
            ("stroke-opacity", &mut s.stroke_opacity),
            ("fill-opacity", &mut s.fill_opacity),
        ] {
            if let Some(v) = props.get(key) {
                let o = v
                    .as_f64()
                    .ok_or_else(|| anyhow::anyhow!("property {key} must be a number"))?;
                if !(0.0..=1.0).contains(&o) {
                    bail!("property {key} must be in [0, 1], got {o}");
                }
                *slot = Some(o);
            }
        }
        Ok(s)
    }
}

fn positive_number(key: &str, value: &Value) -> Result<f64> {
    let v = value
        .as_f64()
        .ok_or_else(|| anyhow::anyhow!("property {key} must be a number"))?;
    if !v.is_finite() || v <= 0.0 {
        bail!("property {key} must be > 0, got {v}");
    }
    Ok(v)
}

/// Validates and normalizes a color to `#rrggbb` or `#rrggbbaa`.
pub fn color(key: &str, value: &Value) -> Result<String> {
    let Some(s) = value.as_str() else {
        bail!("property {key} must be a color string");
    };
    let hex = s
        .strip_prefix('#')
        .ok_or_else(|| anyhow::anyhow!("property {key}: color {s:?} must be #rgb, #rrggbb or #rrggbbaa"))?;
    let expand = |pair: &str| -> Result<u8> {
        u8::from_str_radix(pair, 16)
            .map_err(|_| anyhow::anyhow!("property {key}: invalid hex color {s:?}"))
    };
    match hex.len() {
        3 => Ok(format!(
            "#{:02x}{:02x}{:02x}",
            expand(&hex[0..1].repeat(2))?,
            expand(&hex[1..2].repeat(2))?,
            expand(&hex[2..3].repeat(2))?
        )),
        6 | 8 => {
            for pair in hex.as_bytes().chunks(2) {
                expand(std::str::from_utf8(pair).unwrap())?;
            }
            Ok(format!("#{}", hex.to_ascii_lowercase()))
        }
        _ => bail!("property {key}: color {s:?} must be #rgb, #rrggbb or #rrggbbaa"),
    }
}

// -- Antimeridian handling (RFC 7946 §3.1.9) -------------------------------

/// Unwraps longitudes along a line/ring so consecutive positions never jump
/// by ±180°: already-cut data passes through unchanged, uncut data keeps
/// flowing across the edge. Results may lie outside ±180°.
pub fn unwrap_positions(positions: &[Position]) -> Vec<Position> {
    let mut out = Vec::with_capacity(positions.len());
    let mut prev: Option<f64> = None;
    for &(lon, lat) in positions {
        let mut lon = lon;
        if let Some(p) = prev {
            while lon - p > 180.0 {
                lon -= 360.0;
            }
            while lon - p < -180.0 {
                lon += 360.0;
            }
        }
        out.push((lon, lat));
        prev = Some(lon);
    }
    out
}

/// The `[min_lon, max_lon]` span of unwrapped positions.
pub fn bounds(positions: &[Position]) -> (f64, f64) {
    let mut min_lon = positions[0].0;
    let mut max_lon = min_lon;
    for &(lon, _) in positions {
        min_lon = min_lon.min(lon);
        max_lon = max_lon.max(lon);
    }
    (min_lon, max_lon)
}

/// The ±360° world copies (k * 360° for integer k) of a geometry spanning
/// `[min_lon, max_lon]` that can intersect the viewport's longitude window
/// `[v_west, v_east]`. Antimeridian data is therefore drawn on both sides of
/// the edge.
pub fn world_shifts(min_lon: f64, max_lon: f64, v_west: f64, v_east: f64) -> Vec<f64> {
    let k_min = ((v_west - max_lon) / 360.0).ceil();
    let k_max = ((v_east - min_lon) / 360.0).floor();
    if k_min > k_max {
        return vec![];
    }
    (k_min as i64..=k_max as i64).map(|k| k as f64 * 360.0).collect()
}

// -- SVG rendering ----------------------------------------------------------

/// Renders one feature at world-copy `shift` into SVG elements.
/// `to_screen` maps `(lon, lat)` (possibly unwrapped and shifted) to screen
/// coordinates. Points are always rendered; lines and polygons fall back to
/// the global `defaults` for style entries the feature does not set.
pub fn render_feature_svg(
    feature: &OverlayFeature,
    shift: f64,
    to_screen: &dyn Fn(Position) -> (f64, f64),
    defaults: &OverlayStyle,
) -> String {
    let mut out = String::new();
    for shape in &feature.shapes {
        match shape {
            Shape::Points(points) => {
                let color = feature.style.marker_color.as_deref().unwrap_or(&defaults.marker_color);
                let size = feature.style.marker_size.unwrap_or(defaults.marker_size);
                for &(lon, lat) in points {
                    let (x, y) = to_screen((lon + shift, lat));
                    out.push_str(&marker_svg(x, y, size, color));
                }
            }
            Shape::Lines(lines) => {
                let color = feature.style.stroke.as_deref().unwrap_or(&defaults.stroke);
                let width = feature.style.stroke_width.unwrap_or(defaults.stroke_width);
                let opacity = feature.style.stroke_opacity;
                for line in lines {
                    let unwrapped = unwrap_positions(line);
                    if unwrapped.len() < 2 {
                        continue;
                    }
                    out.push_str(&polyline_svg(&unwrapped, shift, to_screen, color, width, opacity));
                }
            }
            Shape::Polygon(rings) => {
                let stroke = feature.style.stroke.as_deref().unwrap_or(&defaults.stroke);
                let width = feature.style.stroke_width.unwrap_or(defaults.stroke_width);
                let fill = feature.style.fill.as_deref().or(defaults.fill.as_deref());
                let fill_opacity = feature.style.fill_opacity;
                let stroke_opacity = feature.style.stroke_opacity;
                let mut rings: Vec<Vec<Position>> = rings
                    .iter()
                    .filter(|r| r.len() >= 3)
                    .map(|r| unwrap_positions(r))
                    .collect();
                if rings.is_empty() {
                    continue;
                }
                // A linear ring's first and last positions are equivalent
                // (§3.1.6); drop a duplicated closing position to avoid a
                // zero-length final segment, `Z` closes the path anyway.
                for ring in &mut rings {
                    if ring.len() >= 2 && ring[0] == ring[ring.len() - 1] {
                        ring.pop();
                    }
                    if ring.len() < 3 {
                        ring.clear();
                    }
                }
                rings.retain(|r| r.len() >= 3);
                if rings.is_empty() {
                    continue;
                }
                out.push_str(&polygon_svg(
                    &rings, shift, to_screen, stroke, width, fill, fill_opacity, stroke_opacity,
                ));
            }
        }
    }
    out
}

fn marker_svg(x: f64, y: f64, size: f64, color: &str) -> String {
    let r = size / 2.0;
    format!(
        "<circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"{r:.2}\" fill=\"{color}\" stroke=\"#ffffff\" stroke-width=\"1.5\"/>"
    )
}

fn polyline_svg(
    positions: &[Position],
    shift: f64,
    to_screen: &dyn Fn(Position) -> (f64, f64),
    color: &str,
    width: f64,
    opacity: Option<f64>,
) -> String {
    let mut d = String::new();
    for (i, &(lon, lat)) in positions.iter().enumerate() {
        let (x, y) = to_screen((lon + shift, lat));
        d.push_str(if i == 0 { "M" } else { "L" });
        let _ = std::fmt::Write::write_fmt(&mut d, format_args!("{x:.2} {y:.2} "));
    }
    if d.is_empty() {
        return String::new();
    }
    let opacity_attr = opacity
        .map(|o| format!(" stroke-opacity=\"{o:.2}\""))
        .unwrap_or_default();
    format!(
        "<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{width:.2}\" stroke-linejoin=\"round\" stroke-linecap=\"round\"{opacity_attr}/>"
    )
}

#[allow(clippy::too_many_arguments)]
fn polygon_svg(
    rings: &[Vec<Position>],
    shift: f64,
    to_screen: &dyn Fn(Position) -> (f64, f64),
    stroke: &str,
    width: f64,
    fill: Option<&str>,
    fill_opacity: Option<f64>,
    stroke_opacity: Option<f64>,
) -> String {
    let mut d = String::new();
    for ring in rings {
        for (i, &(lon, lat)) in ring.iter().enumerate() {
            let (x, y) = to_screen((lon + shift, lat));
            d.push_str(if i == 0 { "M" } else { "L" });
            let _ = std::fmt::Write::write_fmt(&mut d, format_args!("{x:.2} {y:.2} "));
        }
        d.push_str("Z ");
    }
    if d.is_empty() {
        return String::new();
    }
    let fill_attr = fill
        .map(|f| format!("fill=\"{f}\""))
        .unwrap_or_else(|| "fill=\"none\"".into());
    let fill_opacity_attr = fill_opacity
        .map(|o| format!(" fill-opacity=\"{o:.2}\""))
        .unwrap_or_default();
    let stroke_opacity_attr = stroke_opacity
        .map(|o| format!(" stroke-opacity=\"{o:.2}\""))
        .unwrap_or_default();
    format!(
        "<path d=\"{d}\" {fill_attr}{fill_opacity_attr} fill-rule=\"evenodd\" stroke=\"{stroke}\" stroke-width=\"{width:.2}\" stroke-linejoin=\"round\"{stroke_opacity_attr}/>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse_str(s: &str) -> Result<Vec<OverlayFeature>> {
        parse(s.as_bytes())
    }

    #[test]
    fn parses_all_seven_geometry_types() {
        let f = parse_str(
            r##"{
              "type": "FeatureCollection",
              "bbox": [0, 0, 1, 1],
              "features": [
                { "type": "Feature", "geometry": { "type": "Point", "coordinates": [10.7, 53.87, 42.0] }, "properties": null },
                { "type": "Feature", "geometry": { "type": "MultiPoint", "coordinates": [[10.7, 53.87], [10.71, 53.88]] }, "properties": {} },
                { "type": "Feature", "geometry": { "type": "LineString", "coordinates": [[10.7, 53.87], [10.71, 53.88], [10.72, 53.86]] }, "properties": {} },
                { "type": "Feature", "geometry": { "type": "MultiLineString", "coordinates": [[[10.7, 53.87], [10.71, 53.88]], [[10.72, 53.86], [10.73, 53.87]]] }, "properties": {} },
                { "type": "Feature", "geometry": { "type": "Polygon", "coordinates": [
                    [[100.0, 0.0], [101.0, 0.0], [101.0, 1.0], [100.0, 1.0], [100.0, 0.0]],
                    [[100.8, 0.8], [100.8, 0.2], [100.2, 0.2], [100.2, 0.8], [100.8, 0.8]]
                ] }, "properties": {} },
                { "type": "Feature", "geometry": { "type": "MultiPolygon", "coordinates": [
                    [[[102.0, 2.0], [103.0, 2.0], [103.0, 3.0], [102.0, 3.0], [102.0, 2.0]]]
                ] }, "properties": {} },
                { "type": "Feature", "geometry": { "type": "GeometryCollection", "geometries": [
                    { "type": "Point", "coordinates": [10.0, 0.0] },
                    { "type": "LineString", "coordinates": [[11.0, 0.0], [12.0, 1.0]] }
                ] }, "properties": {} }
              ]
            }"##,
        )
        .unwrap();
        // Point, MultiPoint, LineString, MultiLineString, Polygon,
        // MultiPolygon, then GeometryCollection's two parts (Point + Line).
        assert_eq!(f.len(), 8);
        assert!(matches!(f[0].shapes[0], Shape::Points(ref p) if p == &vec![(10.7, 53.87)]));
        assert!(matches!(f[1].shapes[0], Shape::Points(ref p) if p.len() == 2));
        assert!(matches!(f[2].shapes[0], Shape::Lines(ref l) if l[0].len() == 3));
        assert!(matches!(f[3].shapes[0], Shape::Lines(ref l) if l.len() == 2));
        assert!(matches!(f[4].shapes[0], Shape::Polygon(ref r) if r.len() == 2));
        assert!(matches!(f[5].shapes[0], Shape::Polygon(ref r) if r.len() == 1));
        assert!(matches!(f[6].shapes[0], Shape::Points(_)));
        assert!(matches!(f[7].shapes[0], Shape::Lines(_)));
    }

    #[test]
    fn skips_null_geometry_and_accepts_bare_geometries() {
        assert!(parse_str(
            r##"[{ "type": "Feature", "geometry": null, "properties": {} }]"##
        )
        .unwrap()
        .is_empty());
        // Bare geometry object (not wrapped in a feature).
        let f = parse_str(r##"{ "type": "Point", "coordinates": [0.0, 0.0] }"##).unwrap();
        assert_eq!(f.len(), 1);
        // Bare array of features (GeoJSON text sequences).
        let f = parse_str(
            r##"[{"type": "Feature", "geometry": {"type": "Point", "coordinates": [1.0, 2.0]}, "properties": {}}]"##,
        )
        .unwrap();
        assert_eq!(f.len(), 1);
    }

    #[test]
    fn rejects_invalid_input() {
        assert!(parse_str("not json").is_err());
        assert!(parse_str("42").is_err());
        assert!(parse_str(r#"{ "type": "Bogus", "coordinates": [] }"#).is_err());
        assert!(parse_str(r#"{ "type": "Feature", "geometry": { "type": "Point", "coordinates": [200.0, 0.0] } }"#).is_err());
        assert!(parse_str(r#"{ "type": "Feature", "geometry": { "type": "Point", "coordinates": [0.0, 95.0] } }"#).is_err());
        assert!(parse_str(r#"{ "type": "Feature", "geometry": { "type": "Point", "coordinates": [0.0] } }"#).is_err());
    }

    #[test]
    fn simplestyle_from_properties() {
        let f = parse_str(
            r##"{ "type": "Feature",
                 "geometry": { "type": "LineString", "coordinates": [[0.0, 0.0], [1.0, 1.0]] },
                 "properties": {
                   "name": "ignored",
                   "stroke": "#FF0000",
                   "stroke-width": 2.5,
                   "stroke-opacity": 0.5,
                   "fill": "#abc",
                   "fill-opacity": 1.0,
                   "marker-color": "#0f0",
                   "marker-size": 9
                 } }"##,
        )
        .unwrap();
        let s = &f[0].style;
        assert_eq!(s.stroke.as_deref(), Some("#ff0000"));
        assert_eq!(s.stroke_width, Some(2.5));
        assert_eq!(s.stroke_opacity, Some(0.5));
        assert_eq!(s.fill.as_deref(), Some("#aabbcc"));
        assert_eq!(s.fill_opacity, Some(1.0));
        assert_eq!(s.marker_color.as_deref(), Some("#00ff00"));
        assert_eq!(s.marker_size, Some(9.0));
    }

    #[test]
    fn simplestyle_validation() {
        let style = |props: Value| FeatureStyle::from_props(props.as_object());
        assert!(style(json!({"stroke": "red"})).is_err(), "named colors rejected");
        assert!(style(json!({"stroke": "#12"})).is_err());
        assert!(style(json!({"stroke": "#zzzzzz"})).is_err());
        assert!(style(json!({"stroke-width": 0})).is_err());
        assert!(style(json!({"stroke-width": -1})).is_err());
        assert!(style(json!({"stroke-width": "2"})).is_err());
        assert!(style(json!({"stroke-opacity": 1.5})).is_err());
        assert!(style(json!({"fill-opacity": -0.1})).is_err());
        assert!(style(json!({"marker-size": 0})).is_err());
        assert_eq!(style(json!({})).unwrap(), FeatureStyle::default());
    }

    #[test]
    fn unwrap_keeps_cut_data_and_mends_uncut_data() {
        // Already cut (RFC 7946 §3.1.9 example): each part stays put.
        let cut = [(170.0, 45.0), (180.0, 45.0)];
        assert_eq!(unwrap_positions(&cut), cut);
        // Uncut: -170 follows 170 across the edge, ending at +190.
        let uncut = [(170.0, 45.0), (-170.0, 45.0)];
        assert_eq!(unwrap_positions(&uncut), vec![(170.0, 45.0), (190.0, 45.0)]);
        // And back the other way.
        let back = [(-170.0, 45.0), (170.0, 45.0)];
        assert_eq!(unwrap_positions(&back), vec![(-170.0, 45.0), (-190.0, 45.0)]);
    }

    #[test]
    fn world_shifts_cover_viewport() {
        // Viewport around lon 180 (west of the antimeridian), geometry
        // unwrapped to [170, 190]: copy k=0 intersects.
        assert_eq!(world_shifts(170.0, 190.0, 175.0, 185.0), vec![0.0]);
        // A narrow viewport that intersects no copy yields no shifts.
        assert_eq!(
            world_shifts(-175.0, 175.0, 179.5, 180.5),
            Vec::<f64>::new()
        );
        // Geometry spanning [179, 181] (already unwrapped) with the same
        // viewport: k=0 intersects.
        assert_eq!(world_shifts(179.0, 181.0, 179.5, 180.5), vec![0.0]);
    }

    #[test]
    fn renders_points_lines_polygons() {
        let to_screen = |(lon, lat): Position| (lon * 10.0, lat * 10.0);
        let defaults = OverlayStyle::default();

        // Point marker with per-feature color.
        let f = parse_str(
            r##"{ "type": "Feature", "geometry": { "type": "Point", "coordinates": [1.0, 2.0] },
                 "properties": { "marker-color": "#00ff00" } }"##,
        )
        .unwrap();
        let svg = render_feature_svg(&f[0], 0.0, &to_screen, &defaults);
        assert!(svg.contains("<circle"), "{svg}");
        assert!(svg.contains("cx=\"10.00\""), "{svg}");
        assert!(svg.contains("cy=\"20.00\""), "{svg}");
        assert!(svg.contains("fill=\"#00ff00\""), "{svg}");

        // Line falls back to global defaults, shift applies.
        let f = parse_str(
            r##"{ "type": "Feature", "geometry": { "type": "LineString", "coordinates": [[0.0, 0.0], [1.0, 1.0]] }, "properties": {} }"##,
        )
        .unwrap();
        let svg = render_feature_svg(&f[0], 360.0, &to_screen, &defaults);
        assert!(svg.contains("stroke=\"#2660a4\""), "{svg}");
        assert!(svg.contains("M3600.00 0.00"), "{svg}");
        assert!(svg.contains("L3610.00 10.00"), "{svg}");

        // Polygon closes and uses even-odd.
        let f = parse_str(
            r##"{ "type": "Feature", "geometry": { "type": "Polygon", "coordinates": [
                     [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0], [0.0, 0.0]] ] },
                 "properties": { "fill": "#000000", "stroke-width": 0.4 } }"##,
        )
        .unwrap();
        let svg = render_feature_svg(&f[0], 0.0, &to_screen, &defaults);
        assert!(svg.contains("Z"), "{svg}");
        assert!(svg.contains("fill-rule=\"evenodd\""), "{svg}");
        assert!(svg.contains("fill=\"#000000\""), "{svg}");
    }

    #[test]
    fn polygon_duplicate_closing_point_is_dropped() {
        let to_screen = |(lon, lat): Position| (lon, lat);
        let defaults = OverlayStyle::default();
        let f = parse_str(
            r##"{ "type": "Feature", "geometry": { "type": "Polygon", "coordinates": [
                 [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.0, 0.0]] ] },
               "properties": {} }"##,
        )
        .unwrap();
        let svg = render_feature_svg(&f[0], 0.0, &to_screen, &defaults);
        // No "L0.00 0.00" zero-length segment before Z.
        assert!(!svg.contains("L0.00 0.00 Z"), "{svg}");
    }

    #[test]
    fn marker_svg_shape() {
        let svg = marker_svg(5.0, 7.5, 12.0, "#ff0000");
        assert!(svg.contains("r=\"6.00\""));
        assert!(svg.contains("stroke=\"#ffffff\""));
    }
}
