//! Web-Mercator projection onto normalized world coordinates [0, 1] × [0, 1],
//! with y pointing down (south) — as on screen.

pub const MAX_LAT: f64 = 85.051_128_779_806_6;

/// lon/lat → (x, y) in [0,1]², y pointing down.
pub fn project(lon: f64, lat: f64) -> (f64, f64) {
    let lon = lon.clamp(-180.0, 180.0);
    let lat = lat.clamp(-MAX_LAT, MAX_LAT);
    let x = (lon + 180.0) / 360.0;
    let lat_rad = lat.to_radians();
    let merc_n = (std::f64::consts::PI * 0.25 + lat_rad * 0.5).tan().ln();
    let y = 0.5 - merc_n / (2.0 * std::f64::consts::PI);
    (x, y)
}

/// Inverse projection (not needed for rendering or scale computation, but
/// useful for verification).
pub fn unproject(x: f64, y: f64) -> (f64, f64) {
    let lon = x * 360.0 - 180.0;
    let n = std::f64::consts::PI * (1.0 - 2.0 * y);
    let lat = (n.exp().atan() * 2.0 - std::f64::consts::FRAC_PI_2).to_degrees();
    (lon, lat)
}

/// Meters per world-x unit at a latitude (Earth's equatorial circumference,
/// scaled by cos(lat) for the local shrinkage).
pub fn meters_per_world_unit(lat: f64) -> f64 {
    40_075_016.686 * lat.to_radians().cos()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        for &(lon, lat) in &[(10.0, 53.5), (-13.0, 0.5), (100.0, -33.0)] {
            let (x, y) = project(lon, lat);
            let (lon2, lat2) = unproject(x, y);
            assert!((lon - lon2).abs() < 1e-9);
            assert!((lat - lat2).abs() < 1e-9);
        }
    }

    #[test]
    fn north_is_smaller_y() {
        let (_, y_south) = project(10.0, 50.0);
        let (_, y_north) = project(10.0, 54.0);
        assert!(y_north < y_south);
    }
}
