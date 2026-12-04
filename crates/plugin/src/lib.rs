//! Typst WASM plugin for mappa-mundi: renders a map from a local PMTiles
//! vector extract to SVG bytes at compile time — no CLI, no network, fully
//! offline and deterministic.
//!
//! Protocol: `render(pmtiles: bytes, font: bytes, config: bytes) -> bytes`,
//! where `font` are raw TTF/OTF bytes for map-feature labels (empty = the
//! built-in DejaVu Sans Mono default, embedded in the wasm) and the config
//! is a JSON object:
//!
//! ```json
//! {
//!   "width_pt": 283.46,
//!   "height_pt": null,
//!   "bbox": [10.662, 53.848, 10.712, 53.880],
//!   "center": [53.8695, 10.6935],
//!   "zoom": 14,
//!   "density": 192,
//!   "style_toml": null,
//!   "attribution": "© OpenStreetMap contributors, ODbL"
//! }
//! ```
//!
//! Either `bbox` or `center` (+ `zoom`) locates the map; `height_pt` null
//! lets the renderer derive the height from the content's aspect (bbox mode)
//! or the 10:7 default (center/zoom mode). The returned SVG embeds its
//! resolved viewport as a comment, which the Typst package reads back to
//! place GeoJSON overlays.

use mappa_core::{
    basemap::Basemap,
    style::Style,
    svg::{MapSpec, render as render_svg},
    viewport as vp,
};
use serde_json::Value;
use wasm_minimal_protocol::*;

#[cfg(target_arch = "wasm32")]
initiate_protocol!();

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

/// The default label font: DejaVu Sans Mono, brotli-compressed at build time
/// (build.rs) and decompressed on first use. Carrying the font inside the
/// wasm keeps the package free of font *files*, which Typst packages are not
/// allowed to ship — while still working out of the box.
static EMBEDDED_FONT_BR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/label-font.ttf.br"));

fn embedded_font() -> Vec<u8> {
    let mut ttf = Vec::new();
    brotli::BrotliDecompress(&mut std::io::Cursor::new(EMBEDDED_FONT_BR), &mut ttf)
        .map_err(|e| format!("mappa: embedded label font is corrupt: {e}"))
        .unwrap();
    ttf
}

#[cfg_attr(target_arch = "wasm32", wasm_func)]
pub fn render(pmtiles: &[u8], font: &[u8], config: &[u8]) -> Result<Vec<u8>, String> {
    // Empty font bytes = use the default: the DejaVu Sans Mono TTF embedded
    // in this wasm (brotli-compressed at build time, decompressed here).
    let font_vec = if font.is_empty() {
        embedded_font()
    } else {
        font.to_vec()
    };
    let cfg: Value = serde_json::from_slice(config)
        .map_err(|e| format!("mappa: invalid config JSON: {e}"))?;

    let width_pt = num(&cfg, "width_pt")
        .filter(|w| *w > 0.0)
        .ok_or("mappa: config.width_pt must be a positive number")?;
    let height_pt = num(&cfg, "height_pt").filter(|h| *h > 0.0);

    let margin = num(&cfg, "margin")
        .unwrap_or(vp::DEFAULT_MARGIN)
        .clamp(0.0, 2.0);
    let zoom = num(&cfg, "zoom")
        .map(|z| z.clamp(0.0, 22.0) as u8)
        .unwrap_or(14);
    let density = num(&cfg, "density")
        .filter(|d| *d > 0.0)
        .unwrap_or(vp::DEFAULT_DENSITY);

    let resolved = if let Some(bbox) = cfg.get("bbox").and_then(Value::as_array) {
        let parse = |i: usize| -> Result<f64, String> {
            bbox.get(i)
                .and_then(Value::as_f64)
                .ok_or_else(|| "mappa: config.bbox must be [west, south, east, north]".to_string())
        };
        let west = parse(0)?;
        let south = parse(1)?;
        let east = parse(2)?;
        let north = parse(3)?;
        if west >= east || south >= north {
            return Err("mappa: config.bbox must satisfy west < east and south < north".into());
        }
        vp::from_bbox((west, south, east, north), width_pt, height_pt, margin)
    } else if let Some(center) = cfg.get("center").and_then(Value::as_array) {
        let parse = |i: usize| -> Result<f64, String> {
            center
                .get(i)
                .and_then(Value::as_f64)
                .ok_or_else(|| "mappa: config.center must be [lat, lon]".to_string())
        };
        let lat = parse(0)?;
        let lon = parse(1)?;
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            return Err("mappa: config.center out of range".into());
        }
        vp::from_center_zoom((lat, lon), zoom, density, width_pt, height_pt)
    } else {
        return Err("mappa: config needs either bbox or center".into());
    };

    let style = match cfg.get("style_toml") {
        Some(Value::String(t)) => {
            Style::from_toml_str(t).map_err(|e| format!("mappa: style: {e}"))?
        }
        _ => Style::default_theme().map_err(|e| format!("mappa: built-in style: {e}"))?,
    };
    let attribution = cfg
        .get("attribution")
        .and_then(Value::as_str)
        .unwrap_or("\u{a9} OpenStreetMap contributors, ODbL")
        .to_string();

    let basemap =
        Basemap::from_bytes(pmtiles.to_vec()).map_err(|e| format!("mappa: pmtiles: {e}"))?;

    // In center/zoom mode the basemap renders exactly at the requested zoom;
    // in bbox mode the tile zoom is auto-selected.
    let zoom_override = if cfg.get("bbox").is_some() { None } else { Some(zoom) };

    let spec = MapSpec {
        width_pt: resolved.width_pt,
        height_pt: resolved.height_pt,
        world: resolved.world,
        style,
        overlay: None,
        attribution,
        label_font: font_vec,
    };
    let out = render_svg(Some(&basemap), zoom_override, &spec)
        .map_err(|e| format!("mappa: render: {e}"))?;
    Ok(out.svg.into_bytes())
}
