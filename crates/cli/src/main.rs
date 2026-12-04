//! mappa-mundi CLI: renders offline vector basemaps (PMTiles) with GeoJSON
//! overlays to a standalone SVG for embedding in Typst documents.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use mappa_core::{
    basemap::Basemap,
    geojson as overlay,
    style::Style,
    svg::{MapSpec, Overlay, render as render_svg},
    viewport,
};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "mappa-mundi",
    version,
    about = "Render offline vector maps (PMTiles) with GeoJSON overlays to SVG for Typst"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Render a map viewport to an SVG.
    Render(RenderArgs),
}

#[derive(Debug, clap::Args)]
struct RenderArgs {
    /// PMTiles vector extract for the basemap; without it only overlays,
    /// scale bar and attribution are rendered.
    #[arg(long)]
    pmtiles: Option<PathBuf>,

    /// Center of the map as `lat,lon`. Mutually exclusive with --bbox.
    #[arg(long)]
    center: Option<String>,

    /// Bounding box as `west,south,east,north`. The viewport is fitted to it.
    #[arg(long)]
    bbox: Option<String>,

    /// Zoom level (0-22) for --center, like slippy-map tiles.
    #[arg(long, default_value_t = 14)]
    zoom: u8,

    /// Output size in pixels as `WIDTHxHEIGHT` at `--dpi`.
    #[arg(long)]
    size: Option<String>,

    /// Output size as a physical size in points `WIDTHxHEIGHT`.
    #[arg(long)]
    size_pt: Option<String>,

    /// Pixels per inch used to derive the point size from `--size`.
    #[arg(long, default_value_t = 192)]
    dpi: u32,

    /// GeoJSON overlay file (RFC 7946); repeatable.
    #[arg(long = "geojson", value_name = "FILE")]
    geojson: Vec<PathBuf>,

    /// Theme TOML replacing any subset of the built-in grayscale theme.
    #[arg(long)]
    style: Option<PathBuf>,

    /// TTF/OTF file for map-feature labels (street and place names, scale
    /// bar, attribution). Defaults to the bundled DejaVu Sans Mono.
    #[arg(long = "label-font", value_name = "FILE")]
    label_font: Option<PathBuf>,

    /// Skip baking overlays into the SVG; the Typst package draws them as
    /// vector curves instead (styled per feature via simplestyle properties).
    #[arg(long)]
    overlay_typst: bool,

    /// Attribution line for map data, shown on the map.
    #[arg(
        long,
        default_value = "\u{a9} OpenStreetMap contributors, ODbL"
    )]
    attribution: String,

    /// Output SVG path.
    #[arg(short, long, default_value = "map.svg")]
    out: PathBuf,

    /// After rendering, print a Typst snippet to copy into your document.
    #[arg(long)]
    snippet: bool,
}

fn parse_size(size: &str) -> Result<(f64, f64)> {
    let (w, h) = size
        .split_once('x')
        .context("size must look like WIDTHxHEIGHT, e.g. 1000x700")?;
    let w: f64 = w.trim().parse()?;
    let h: f64 = h.trim().parse()?;
    if w <= 0.0 || h <= 0.0 {
        bail!("size must be positive");
    }
    Ok((w, h))
}

/// Resolve the output size in typographic points from `--size` (+`--dpi`),
/// `--size-pt`, or the defaults (1000x700 px at the given dpi).
fn resolve_size(
    size: Option<&str>,
    size_pt: Option<&str>,
    dpi: u32,
) -> Result<(f64, f64)> {
    if dpi == 0 {
        bail!("--dpi must be > 0");
    }
    let scale = 72.0 / dpi as f64; // px -> pt
    if let Some(size) = size {
        let (w, h) = parse_size(size)?;
        return Ok((w * scale, h * scale));
    }
    if let Some(size_pt) = size_pt {
        return parse_size(size_pt);
    }
    Ok((1000.0 * scale, 700.0 * scale))
}

fn parse_center(s: &str) -> Result<(f64, f64)> {
    let (lat, lon) = s.split_once(',').context("--center must look like lat,lon")?;
    let lat: f64 = lat.trim().parse()?;
    let lon: f64 = lon.trim().parse()?;
    if !(-90.0..=90.0).contains(&lat) {
        bail!("--center latitude {lat} out of range [-90, 90]");
    }
    if !(-180.0..=180.0).contains(&lon) {
        bail!("--center longitude {lon} out of range [-180, 180]");
    }
    Ok((lat, lon))
}

fn parse_bbox(s: &str) -> Result<(f64, f64, f64, f64)> {
    let parts: Vec<&str> = s.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        bail!("--bbox must look like west,south,east,north");
    }
    let west: f64 = parts[0].parse()?;
    let south: f64 = parts[1].parse()?;
    let east: f64 = parts[2].parse()?;
    let north: f64 = parts[3].parse()?;
    if !(-180.0..=180.0).contains(&west) || !(-180.0..=180.0).contains(&east) {
        bail!("--bbox longitudes out of range [-180, 180]");
    }
    if !(-90.0..=90.0).contains(&south) || !(-90.0..=90.0).contains(&north) {
        bail!("--bbox latitudes out of range [-90, 90]");
    }
    if west >= east || south >= north {
        bail!("--bbox must satisfy west < east and south < north");
    }
    Ok((west, south, east, north))
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Render(args) => run_render(args),
    }
}

fn run_render(args: RenderArgs) -> Result<()> {
    let (width_pt, height_pt) = resolve_size(args.size.as_deref(), args.size_pt.as_deref(), args.dpi)?;

    let (center, bbox) = match (&args.center, &args.bbox) {
        (Some(c), None) => (Some(parse_center(c)?), None),
        (None, Some(b)) => (None, Some(parse_bbox(b)?)),
        (Some(_), Some(_)) => bail!("--center and --bbox are mutually exclusive"),
        (None, None) => bail!("either --center or --bbox is required"),
    };

    // Style: built-in grayscale theme, optionally overridden.
    let style = match &args.style {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("could not read style {:?}", path))?;
            Style::from_toml_str(&text).with_context(|| format!("in style {:?}", path))?
        }
        None => Style::default_theme()?,
    };

    // GeoJSON overlays.
    let mut features = Vec::new();
    for path in &args.geojson {
        let bytes = std::fs::read(path)
            .with_context(|| format!("could not read GeoJSON {:?}", path))?;
        let parsed = overlay::parse(&bytes)
            .with_context(|| format!("in GeoJSON {:?}", path))?;
        features.extend(parsed);
    }

    // Viewport in normalized world coordinates.
    let world = if let Some((lat, lon)) = center {
        viewport::from_center_zoom(
            (lat, lon),
            args.zoom,
            args.dpi as f64,
            width_pt,
            Some(height_pt),
        )
        .world
    } else if let Some((west, south, east, north)) = bbox {
        viewport::from_bbox((west, south, east, north), width_pt, Some(height_pt), viewport::DEFAULT_MARGIN)
            .world
    } else {
        unreachable!("validated above")
    };

    let basemap = match &args.pmtiles {
        Some(path) => Some(Basemap::open(path).with_context(|| format!("in PMTiles {:?}", path))?),
        None => None,
    };

    let bake = !args.overlay_typst && !features.is_empty();
    let overlay = if bake {
        Some(Overlay {
            features: features.clone(),
            defaults: overlay::OverlayStyle::default(),
        })
    } else {
        None
    };
    /// DejaVu Sans Mono, bundled so the CLI works without any font files.
    static DEFAULT_LABEL_FONT: &[u8] = include_bytes!("../../core/fonts/DejaVuSansMono.ttf");

    let label_font = match &args.label_font {
        Some(path) => std::fs::read(path)
            .with_context(|| format!("could not read label font {:?}", path))?,
        None => DEFAULT_LABEL_FONT.to_vec(),
    };
    let spec = MapSpec {
        width_pt,
        height_pt,
        world,
        style,
        overlay,
        attribution: args.attribution.clone(),
        label_font,
    };

    let zoom_override = if bbox.is_some() { None } else { Some(args.zoom) };
    let rendered = render_svg(basemap.as_ref(), zoom_override, &spec)?;
    let resolved_bbox = rendered.viewport;

    std::fs::write(&args.out, &rendered.svg)
        .with_context(|| format!("could not write {:?}", args.out))?;
    println!(
        "wrote {} ({:.0}x{:.0} pt{}, zoom {}, {})",
        args.out.display(),
        width_pt,
        height_pt,
        if rendered.any_tiles { ", basemap" } else { ", no basemap tiles" },
        rendered.zoom,
        if bake { "overlay baked" } else if !features.is_empty() { "overlay in Typst" } else { "no overlay" },
    );

    if args.snippet {
        print_snippet(&args, Some(resolved_bbox), &features, width_pt, height_pt);
    }

    Ok(())
}

/// The CLI's global overlay defaults are `overlay::OverlayStyle::default()` —
/// the same values the Typst package defaults to, so both paths agree.

/// Print a Typst snippet for embedding the rendered map, to copy into a
/// document. `file` is read from the document's own directory (via
/// `read(...)`) because relative paths inside package code resolve against
/// the package, not the document. The snippet carries the *resolved*
/// viewport (after the CLI's aspect padding and margin), which the package
/// also reads from the SVG automatically.
fn print_snippet(
    args: &RenderArgs,
    viewport: Option<(f64, f64, f64, f64)>,
    features: &[overlay::OverlayFeature],
    width_pt: f64,
    height_pt: f64,
) {
    let w_cm = width_pt * 2.54 / 72.0;
    let h_cm = height_pt * 2.54 / 72.0;
    let file = args.out.display();
    let has_overlay = !features.is_empty() && args.overlay_typst;

    let mut lines = vec![
        String::from("#import \"@local/mappa-mundi:0.1.0\": map"),
        String::new(),
        String::from("#figure("),
        String::from("  map("),
    ];
    if let Some((west, south, east, north)) = viewport {
        lines.push(format!(
            "    bbox: ({:.4}, {:.4}, {:.4}, {:.4}),",
            west, south, east, north
        ));
    }
    lines.push(format!("    file: read(\"{file}\", encoding: none),"));
    if has_overlay {
        let geo = args.geojson.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\", \"");
        lines.push(format!("    geojson: read(\"{geo}\", encoding: none),"));
    }
    lines.push(format!("    width: {w_cm:.2}cm,"));
    lines.push(format!("    height: {h_cm:.2}cm,"));
    lines.push(String::from("  ),"));
    if !args.attribution.is_empty() {
        lines.push(String::from("  caption: ["));
        lines.push(format!("    {},", args.attribution));
        lines.push(String::from("  ],"));
    }
    lines.push(String::from(")"));

    println!("\n{}", lines.join("\n"));
}
