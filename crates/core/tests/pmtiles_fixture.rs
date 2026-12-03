//! Integration test: opens the bundled PMTiles test fixture and renders a
//! basemap through the full pipeline (open -> directory -> tile -> MVT).

use mappa_core::mercator;
use mappa_core::pmtiles::PmtilesArchive;

fn fixture() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/test-luebeck.pmtiles")
}

#[test]
fn fixture_opens_and_reports_extent() {
    let archive = PmtilesArchive::open(&fixture()).expect("fixture readable");
    assert!(archive.tile_type_mvt);
    assert!(archive.min_zoom <= archive.max_zoom);
}

#[test]
fn fixture_tiles_decode_as_mvt() {
    let archive = PmtilesArchive::open(&fixture()).expect("fixture readable");
    // The fixture is z=14 only, with two tiles around its center.
    let world = 16384.0; // 2^14
    let (x, y) = mercator::project(10.688, 53.870);
    let tx = (x * world).floor() as u32;
    let ty = (y * world).floor() as u32;

    let tile = archive
        .tile(14, tx, ty)
        .expect("tile lookup")
        .expect("fixture center tile exists");
    let layers = mappa_core::mvt::decode(&tile).expect("valid MVT");
    assert!(!layers.is_empty(), "tile must contain layers");
}

#[test]
fn mercator_projects_fixture_region() {
    // The fixture covers a synthetic area around Lübeck's coordinates.
    let (x, y) = mercator::project(10.69, 53.87);
    assert!((0.0..1.0).contains(&x));
    assert!((0.0..1.0).contains(&y));
    let (lon, lat) = mercator::unproject(x, y);
    assert!((lon - 10.69).abs() < 1e-9);
    assert!((lat - 53.87).abs() < 1e-9);
}
