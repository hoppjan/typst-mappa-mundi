//! Viewport resolution: turning a bbox or center+zoom into the normalized
//! world rectangle a map is rendered with — shared by the CLI and the WASM
//! plugin so both produce identical viewports.

use crate::basemap::WorldRect;
use crate::mercator;

/// A resolved viewport: the world rectangle plus the SVG viewBox size in
/// typographic points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resolved {
    pub world: WorldRect,
    pub width_pt: f64,
    pub height_pt: f64,
}

/// Default render resolution (dpi) for center/zoom mode without an explicit
/// one.
pub const DEFAULT_DENSITY: f64 = 192.0;

/// Default width:height aspect for center/zoom mode when the height is not
/// given (the CLI's 10:7 convention).
pub const DEFAULT_ASPECT: f64 = 10.0 / 7.0;

/// Margin added around a fitted bounding box (fraction of its span, per
/// side).
pub const DEFAULT_MARGIN: f64 = 0.10;

/// Resolves a viewport from a bounding box.
///
/// The rect is padded to the requested aspect (when `height_pt` is given)
/// and expanded by `margin`. Without `height_pt`, the height is derived from
/// the content's own aspect ratio (after the margin).
pub fn from_bbox(
    bbox: (f64, f64, f64, f64),
    width_pt: f64,
    height_pt: Option<f64>,
    margin: f64,
) -> Resolved {
    let (west, south, east, north) = bbox;
    let (x0, y0) = mercator::project(west, north);
    let (x1, y1) = mercator::project(east, south);
    let rect = WorldRect { min_x: x0, max_x: x1, min_y: y0, max_y: y1 };
    match height_pt {
        Some(h) => {
            let aspect = width_pt / h;
            let world = pad_to_aspect(rect, aspect).expanded(margin);
            Resolved { world, width_pt, height_pt: h }
        }
        None => {
            let rect = rect.expanded(margin);
            let dx = (rect.max_x - rect.min_x).max(1e-9);
            let dy = (rect.max_y - rect.min_y).max(1e-9);
            let height = width_pt * dy / dx;
            Resolved { world: rect, width_pt, height_pt: height }
        }
    }
}

/// Resolves a viewport from a center and zoom level (slippy-map convention:
/// at zoom `z` the world is `256 * 2^z` pixels across at `density` dpi).
///
/// Without `height_pt`, the height is derived from the default 10:7 aspect.
pub fn from_center_zoom(
    center: (f64, f64),
    zoom: u8,
    density: f64,
    width_pt: f64,
    height_pt: Option<f64>,
) -> Resolved {
    let (lat, lon) = center;
    // Pixel size implied by the point size at the given density.
    let width_px = width_pt / 72.0 * density;
    let height_px = match height_pt {
        Some(h) => h / 72.0 * density,
        None => width_px / DEFAULT_ASPECT,
    };
    let height_pt = height_px * 72.0 / density;
    let world_px = 256.0 * 2f64.powi(zoom as i32);
    let (cx, cy) = mercator::project(lon, lat);
    let dx = width_px / world_px;
    let dy = height_px / world_px;
    Resolved {
        world: WorldRect {
            min_x: cx - dx / 2.0,
            max_x: cx + dx / 2.0,
            min_y: cy - dy / 2.0,
            max_y: cy + dy / 2.0,
        },
        width_pt,
        height_pt,
    }
}

/// Pads a world rectangle to the given aspect ratio (width/height).
pub fn pad_to_aspect(rect: WorldRect, aspect: f64) -> WorldRect {
    let dx = (rect.max_x - rect.min_x).max(1e-12);
    let dy = (rect.max_y - rect.min_y).max(1e-12);
    let (mut nx, mut ny) = (dx, dy);
    if dx / dy < aspect {
        nx = dy * aspect;
    } else if dx / dy > aspect {
        ny = dx / aspect;
    }
    WorldRect {
        min_x: rect.min_x - (nx - dx) / 2.0,
        max_x: rect.max_x + (nx - dx) / 2.0,
        min_y: rect.min_y - (ny - dy) / 2.0,
        max_y: rect.max_y + (ny - dy) / 2.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bbox_with_fixed_height_pads_and_expands() {
        let r = from_bbox((10.0, 53.0, 11.0, 54.0), 500.0, Some(500.0), 0.0);
        // 1° of latitude spans more normalized world-y than 1° of longitude,
        // so the x axis is padded to reach the square 1:1 aspect.
        assert!((r.world.max_x - r.world.min_x) > (11.0 - 10.0) / 360.0);
        // Content touches the edges in y.
        assert!((r.world.min_y - mercator::project(10.0, 54.0).1).abs() < 1e-9);
        assert!((r.world.max_y - mercator::project(10.0, 53.0).1).abs() < 1e-9);
        let d = r.world.max_y - r.world.min_y;
        assert!(
            ((r.world.max_x - r.world.min_x) / d - 1.0).abs() < 1e-6,
            "aspect must be padded to 1:1"
        );
    }

    #[test]
    fn bbox_margin_expands_every_side() {
        let tight = from_bbox((10.0, 53.0, 11.0, 54.0), 500.0, Some(500.0), 0.0);
        let wide = from_bbox((10.0, 53.0, 11.0, 54.0), 500.0, Some(500.0), 0.10);
        assert!(wide.world.min_x < tight.world.min_x);
        assert!(wide.world.max_x > tight.world.max_x);
        assert!(wide.world.min_y < tight.world.min_y);
        assert!(wide.world.max_y > tight.world.max_y);
    }

    #[test]
    fn bbox_without_height_derives_it_from_content() {
        let r = from_bbox((10.0, 53.0, 11.0, 54.0), 400.0, None, 0.0);
        let aspect_content = (r.world.max_x - r.world.min_x) / (r.world.max_y - r.world.min_y);
        assert!((r.width_pt / r.height_pt - aspect_content).abs() < 1e-6);
    }

    #[test]
    fn center_zoom_matches_slippy_math() {
        // At zoom 14, density 192: world = 256 * 2^14 px; a 1000x700 px
        // viewport covers width_px / world of it.
        let r = from_center_zoom((53.87, 10.69), 14, 192.0, 1000.0 * 72.0 / 192.0, Some(700.0 * 72.0 / 192.0));
        let (cx, cy) = mercator::project(10.69, 53.87);
        let dx = 1000.0 / (256.0 * 16384.0);
        assert!((r.world.min_x - (cx - dx / 2.0)).abs() < 1e-12);
        assert!((r.width_pt - 1000.0 * 72.0 / 192.0).abs() < 1e-9);
    }
}
