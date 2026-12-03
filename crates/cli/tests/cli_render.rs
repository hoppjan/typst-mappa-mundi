//! CLI integration tests: full render pipeline via the binary.

use std::path::PathBuf;

fn fixture() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/data/test-luebeck.pmtiles")
        .canonicalize()
        .expect("fixture readable")
}

fn temp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("mappa-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

fn run(args: &[&str]) -> anyhow::Result<String> {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_mappa-mundi"))
        .args(args)
        .output()
        .expect("binary runs");
    if !out.status.success() {
        anyhow::bail!(
            "render failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn render_with_basemap_and_snippet() {
    let svg = temp("basemap.svg");
    let stdout = run(&[
        "render",
        "--pmtiles",
        fixture().to_string_lossy().as_ref(),
        "--center",
        "53.870,10.688",
        "--zoom",
        "14",
        "--size",
        "400x300",
        "-o",
        svg.to_string_lossy().as_ref(),
        "--snippet",
    ])
    .unwrap();
    let doc = std::fs::read(&svg).unwrap();
    let text = String::from_utf8(doc).unwrap();
    assert!(text.starts_with("<?xml"));
    assert!(text.contains("<svg"), "svg root");
    assert!(text.contains("<rect"), "background");
    // Basemap layers from the fixture.
    assert!(text.contains("#cdebb0"), "landcover");
    roxmltree::Document::parse(&text).expect("valid XML");
    // Snippet references the package and reads the file from the document;
    // it carries the resolved viewport (in degrees) for overlay placement.
    assert!(stdout.contains("@local/mappa-mundi:0.1.0"), "{stdout}");
    assert!(stdout.contains("read("), "{stdout}");
    assert!(stdout.contains("bbox: (10.6"), "{stdout}");
    assert!(stdout.contains("53.8"), "{stdout}");
    let _ = std::fs::remove_file(&svg);
}

#[test]
fn render_bakes_geojson_overlay() {
    let geo = temp("overlay.geojson");
    std::fs::write(
        &geo,
        r##"{"type": "FeatureCollection", "features": [
            {"type": "Feature", "geometry": {"type": "Point", "coordinates": [10.688, 53.870]}, "properties": {"marker-color": "#00ff00"}},
            {"type": "Feature", "geometry": {"type": "LineString", "coordinates": [[10.68, 53.86], [10.695, 53.876]]}, "properties": {"stroke": "#ff0000", "stroke-width": 2.0}}
        ]}"##,
    )
    .unwrap();
    let svg = temp("baked.svg");
    run(&[
        "render",
        "--center",
        "53.870,10.688",
        "--zoom",
        "14",
        "--size",
        "400x300",
        "--geojson",
        geo.to_string_lossy().as_ref(),
        "-o",
        svg.to_string_lossy().as_ref(),
    ])
    .unwrap();
    let text = String::from_utf8(std::fs::read(&svg).unwrap()).unwrap();
    assert!(text.contains("<circle"), "marker baked");
    assert!(text.contains("fill=\"#00ff00\""), "per-feature marker color");
    assert!(text.contains("stroke=\"#ff0000\""), "per-feature stroke");
    assert!(text.contains("stroke-width=\"2.00\""), "per-feature width");
    roxmltree::Document::parse(&text).expect("valid XML");
    let _ = std::fs::remove_file(&geo);
    let _ = std::fs::remove_file(&svg);
}

#[test]
fn render_overlay_typst_skips_baking() {
    let geo = temp("overlay2.geojson");
    std::fs::write(
        &geo,
        r##"{"type": "Feature", "geometry": {"type": "Point", "coordinates": [10.688, 53.870]}, "properties": {}}"##,
    )
    .unwrap();
    let svg = temp("unbaked.svg");
    let stdout = run(&[
        "render",
        "--center",
        "53.870,10.688",
        "--zoom",
        "14",
        "--size",
        "400x300",
        "--geojson",
        geo.to_string_lossy().as_ref(),
        "--overlay-typst",
        "-o",
        svg.to_string_lossy().as_ref(),
        "--snippet",
    ])
    .unwrap();
    let text = String::from_utf8(std::fs::read(&svg).unwrap()).unwrap();
    assert!(!text.contains("<circle"), "no baked marker");
    // The snippet tells the document to draw the overlay itself.
    assert!(stdout.contains("geojson: read("), "{stdout}");
    let _ = std::fs::remove_file(&geo);
    let _ = std::fs::remove_file(&svg);
}

#[test]
fn render_respects_custom_style() {
    let style = temp("style.toml");
    std::fs::write(
        &style,
        "[water]\nfill = \"#0b1d33\"\n[landcover]\nfill = \"#223311\"\n",
    )
    .unwrap();
    let svg = temp("styled.svg");
    run(&[
        "render",
        "--pmtiles",
        fixture().to_string_lossy().as_ref(),
        "--center",
        "53.870,10.688",
        "--zoom",
        "14",
        "--size",
        "400x300",
        "--style",
        style.to_string_lossy().as_ref(),
        "-o",
        svg.to_string_lossy().as_ref(),
    ])
    .unwrap();
    let text = String::from_utf8(std::fs::read(&svg).unwrap()).unwrap();
    assert!(text.contains("#0b1d33"), "custom water fill");
    assert!(text.contains("#223311"), "custom landcover fill");
    assert!(!text.contains("#dcdcdc"), "default water gone");
    let _ = std::fs::remove_file(&style);
    let _ = std::fs::remove_file(&svg);
}

#[test]
fn rejects_bad_input() {
    let check = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_mappa-mundi"))
            .args(args)
            .output()
            .unwrap();
        !out.status.success()
    };
    // No center/bbox.
    assert!(check(&["render", "--size", "400x300"]));
    // Both center and bbox.
    assert!(check(&[
        "render",
        "--center",
        "53.87,10.688",
        "--bbox",
        "10.6,53.8,10.7,53.9",
        "--size",
        "400x300"
    ]));
    // Malformed center.
    assert!(check(&["render", "--center", "10.688", "--size", "400x300"]));
    // Malformed bbox (west >= east).
    assert!(check(&["render", "--bbox", "10.8,53.8,10.7,53.9", "--size", "400x300"]));
    // Missing pmtiles file.
    assert!(check(&[
        "render",
        "--pmtiles",
        "/nonexistent.pmtiles",
        "--center",
        "53.87,10.688",
        "--size",
        "400x300"
    ]));
}
