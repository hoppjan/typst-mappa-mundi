# mappa-mundi

Render **offline vector maps** to SVG and embed them in
[Typst](https://typst.app) documents. The basemap comes from a local
[PMTiles](https://protomaps.com/docs/pmtiles) vector extract (Protomaps or
tilemaker) — no tile server, no API key, no network — and GeoJSON overlays
(RFC 7946) are styled per feature via simplestyle properties.

It is split into a Rust CLI that renders the map as a standalone SVG, and a
small Typst package that lays out the result and can draw GeoJSON overlays as
vector curves on top of it.

```
┌─────────────┐   PMTiles + GeoJSON    ┌──────────────┐      SVG       ┌──────────────┐
│ mappa-mundi │ ─────────────────────▶ │   map.svg    │ ─────────────▶ │ #map(...) in │
│   render    │  vector tiles, baked   │ (or overlay- │  image(...)    │   Typst      │
└─────────────┘  or --overlay-typst    │  less)       │                └──────────────┘
                                       └──────────────┘
```

## Why vector?

- **Offline and deterministic**: the PMTiles extract is a single local file;
  identical inputs render identical SVGs.
- **Print-ready**: everything stays vector from OSM data to paper; text labels
  are baked as glyph outline paths, so no font dependencies.
- **Sharp at any size**: one SVG serves screen and print alike.

## Installation

```sh
cargo install --git https://github.com/hoppjan/typst-mappa-mundi
```

## Usage

1. Get a PMTiles vector extract of your region (see
   [Basemap extracts](#basemap-extracts)).
2. Render the map: `mappa-mundi render --pmtiles region.pmtiles --bbox 10.62,53.83,10.78,53.89 -o map.svg --snippet`
3. Add the SVG and the printed snippet to your project.
4. Compile — your document just embeds the image.

```typst
#import "@local/mappa-mundi:0.1.0": map

#map(
  bbox: (10.6795, 53.8630, 10.7060, 53.8760),
  file: read("map.svg", encoding: none),
  width: 10cm,
  height: 6.25cm,
)
```

### Pure-Typst rendering (WASM plugin)

You don't need the CLI at all: the package bundles a WASM plugin
(`mappa-plugin`, compiled from `mappa-core` to `wasm32`) that renders the
basemap **at compile time** from a local PMTiles extract:

```typst
#import "@local/mappa-mundi:0.1.0": map

#map(
  source: read("region.pmtiles", encoding: none),  // local extract
  bbox: (10.662, 53.848, 10.712, 53.880),
  width: 10cm,
  height: 6.25cm,
  geojson: read("overlay.geojson", encoding: none),
)
```

- Deterministic and fully offline — no tile fetching, ever.
- The map re-renders on every `typst compile`; keep the extract small
  (a city or district cut) so compiles stay fast.
- Overlays are always drawn as vector curves by the package in this mode.
- `style-toml: read("themes/grayscale-print.toml", encoding: none)` switches
  the basemap theme; `attribution` overrides the map's attribution line.
- When `width` is relative (e.g. `100%`), the render uses a 10 cm reference
  for stroke proportions; prefer an absolute `width`.

Build the plugin with `just plugin` (needs the `wasm32-unknown-unknown`
Rust target); the compiled `typst/mappa.wasm` ships with the package.

### Using on typst.app

`@local/...` packages don't exist on typst.app, but the package files work
there when copied into the project. Upload:

| File | Where |
|---|---|
| `typst/map.typ` | e.g. `mappa/map.typ` in your project |
| `typst/mappa.wasm` | **same folder** as `map.typ` (`mappa/mappa.wasm`) — `plugin()` resolves relative to `map.typ` |

Then import by path instead of the package name:

```typst
#import "mappa/map.typ": map

#map(
  source: read("region.pmtiles", encoding: none),
  bbox: (10.662, 53.848, 10.712, 53.880),
  width: 10cm,
  geojson: read("overlay.geojson", encoding: none),
)
```

Notes for the web app:

- The WASM render re-runs on every compile (with debounce). Keep the
  extract small, or skip the plugin entirely: pre-render with the CLI and
  upload `map.svg` — then only the SVG and the GeoJSON are needed.
- `typst/lib.typ` and `typst/typst.toml` are only needed for local package
  installation, not for typst.app.

### CLI reference

```sh
mappa-mundi render \
  --pmtiles region.pmtiles \
  (--bbox west,south,east,north | --center lat,lon --zoom z) \
  (--size WxH | --size-pt WxH) [--dpi 192] \
  [--geojson data.geojson ...] [--style theme.toml] \
  [--overlay-typst] [--attribution "..."] \
  [-o map.svg] [--snippet]
```

| Option | Default | Description |
|---|---|---|
| `--pmtiles` | — | PMTiles vector extract for the basemap; without it only overlays, scale bar and attribution are rendered. |
| `--center` / `--bbox` | — | Viewport as `lat,lon` (+ `--zoom`, default 14) or as `west,south,east,north` (auto-fitted, 10 % margin). Mutually exclusive. |
| `--size` | `1000x700` | Output size in pixels at `--dpi`; the SVG viewBox is derived in typographic points. |
| `--size-pt` | — | Output size directly in points `WIDTHxHEIGHT` (1 SVG unit = 1 pt on paper). |
| `--dpi` | `192` | Pixels per inch used to convert `--size` to points. |
| `--geojson` | — | GeoJSON overlay file (RFC 7946); repeatable. Baked into the SVG unless `--overlay-typst` is given. |
| `--style` | built-in theme | Theme TOML replacing any subset of the built-in light OpenStreetMap-style theme. |
| `--overlay-typst` | off | Don't bake overlays; the Typst package draws them as vector curves after embedding. |
| `--attribution` | `© OpenStreetMap contributors, ODbL` | Map attribution shown on the map. |
| `-o, --out` | `map.svg` | Output SVG path. |
| `--snippet` | — | After rendering, print a Typst snippet to copy into your document. |

### Basemap style

The built-in default theme is a **light-mode style in the look of
OpenStreetMap's standard map** (openstreetmap-carto palette): beige land
`#f2efe9`, OSM water blue `#aad3df`, building beige, green vegetation,
salmon motorways, white residential streets, and subtle footway dashes.
Tiles are auto-selected (at most 128 per map, zoom auto-chosen for detail —
a higher zoom renders water and streets more accurately — or pinned by
`--zoom` with `--center`), and road/place labels are deduplicated and capped.

A custom theme replaces any subset of the default:

```toml
[water]
fill = "#1c5f8a"        # deep blue water

[roads.motorway]
stroke = "#e0803a"
width = 1.2

[labels]
road-color = "#555555"
```

Keys not present keep their built-in values. All recognized sections:
`background`, `[landcover]`, `[landuse]`, `[water]`, `[buildings]`,
`[roads.motorway]`, `[roads.primary]`, `[roads.secondary]`, `[roads.tertiary]`,
`[roads.minor]`, `[roads.path]`, `[roads.rail]`, `[roads.ferry]`,
`[roads.other]`, `[labels]`.

The repository ships a worked example, **`themes/grayscale-print.toml`**: the
same map as a black-and-white laser-print style (no ink, maximum legibility):

```sh
mappa-mundi render ... --style themes/grayscale-print.toml
```

### GeoJSON overlays

Overlays are RFC 7946 GeoJSON: all seven geometry types, plus Feature and
FeatureCollection wrappers. Positions are `[lon, lat]`, `bbox` and foreign
members are ignored, `null` geometries are skipped, and geometries crossing
the antimeridian are drawn on both sides of the edge — cut or uncut.

Per-feature styling comes from each Feature's `properties`
(simplestyle-compatible), falling back to the global defaults:

| Property | Default | Applies to |
|---|---|---|
| `stroke` | `#2660a4` | Lines, polygon outlines |
| `stroke-width` | `1.0` | Lines, polygon outlines |
| `stroke-opacity` | `1.0` | Lines, polygon outlines |
| `fill` | none | Polygon interiors |
| `fill-opacity` | `1.0` | Polygon interiors |
| `marker-color` | `#ff0000` | Point markers |
| `marker-size` | `12.0` | Point markers |

Colors are hex strings (`#rgb`, `#rrggbb`, `#rrggbbaa`); widths/sizes are
numbers in typographic points.

```json
{
  "type": "Feature",
  "geometry": {
    "type": "LineString",
    "coordinates": [[10.687, 53.864], [10.6955, 53.870], [10.7012, 53.8752]]
  },
  "properties": { "stroke": "#c01c28", "stroke-width": 1.6 }
}
```

Polygon interior rings cut holes (even-odd fill), so a polygon with a hole
renders correctly in both the baked SVG and the Typst overlay.

### Baked vs. Typst-drawn overlays

- **Baked (default)**: the CLI draws the overlays into the SVG. One
  self-contained file; the Typst side needs nothing but `file`.
- **`--overlay-typst`**: the CLI skips baking; the `#map(...)` package draws
  the overlays as vector curves after embedding. Styling stays editable from
  Typst. The package reads the map's resolved viewport from the SVG
  automatically, so overlays line up regardless of padding — `bbox`/
  `center` only tell `source:` mode *where to render*.

### Typst reference

| Parameter | Default | Description |
|---|---|---|
| `file` | — | The rendered SVG: a path or raw bytes. With the package, pass bytes read from your document: `read("map.svg", encoding: none)`. |
| `source` | `none` | Raw bytes of a `.pmtiles` extract; renders at compile time via the bundled WASM plugin (no CLI needed). Mutually exclusive with `file`. |
| `style-toml` | `none` | Theme TOML (bytes or string) for `source` mode. |
| `attribution` | `© OpenStreetMap contributors, ODbL` | Map attribution line for `source` mode. |
| `center` | `none` | Map center as `(lat, lon)`; requires `zoom`. Optional — the SVG carries its resolved viewport. |
| `zoom` | `14` | Zoom level; only used with `center`. |
| `bbox` | `none` | Bounding box `(west, south, east, north)`; optional — the SVG carries its resolved viewport. |
| `width` | `100%` | Display width (an absolute length is required for `geojson`). |
| `height` | `auto` | Display height; derived from the map's aspect ratio when `auto`. |
| `fit` | `"contain"` | How the image fills the box: `"contain"`, `"cover"`, or `"stretch"`. |
| `alt` | `none` | Alternative description for assistive technology; only embedded in PDF output. |
| `pixel-density` | `192` | Render resolution in dpi — only needed for `geojson` overlays with an explicit `center`; must match the CLI's `--dpi`. Unused when the viewport is read from the SVG (the default). |
| `pixel-width` / `pixel-height` | `auto` | Render resolution in pixels, instead of `pixel-density`. |
| `geojson` | `none` | GeoJSON data (RFC 7946): raw bytes (`read("data.geojson", encoding: none)`) or decoded data. |
| `geojson-stroke` | `rgb("#2660a4")` | Default stroke color for lines and polygon outlines. |
| `geojson-stroke-width` | `1pt` | Default stroke width. |
| `geojson-fill` | `none` | Default fill for polygon interiors. |
| `geojson-point-color` | `red` | Default fill color of point markers. |
| `geojson-point-size` | `12pt` | Default size of point markers. |

### Basemap extracts

The basemap is a PMTiles **vector** extract (MVT tiles). To make one:

1. Install the `pmtiles` CLI from the
   [go-pmtiles releases](https://github.com/protomaps/go-pmtiles/releases).
2. Cut your region straight from the daily build over HTTP — no full-planet
   download (see the
   [Protomaps guide](https://docs.protomaps.com/guide/getting-started)):
   ```sh
   pmtiles extract https://build.protomaps.com/20261201.pmtiles region.pmtiles \
     --bbox=minlon,minlat,maxlon,maxlat
   ```
3. Alternatively load pre-cut regions from
   [protomaps.com/downloads](https://protomaps.com/downloads) or
   [data.source.coop/protomaps](https://data.source.coop/protomaps/openstreetmap/),
   or tile your own Geofabrik `.osm.pbf` with
   [tilemaker](https://github.com/systemed/tilemaker).

Rendering OSM data requires attribution; the map shows
`© OpenStreetMap contributors, ODbL` by default (override with
`--attribution`, remove with `--attribution ""` — see the
[OSM copyright requirements](https://www.openstreetmap.org/copyright)).

## Gallery

> **Copyright notice.** The maps in this gallery use OpenStreetMap data
> (via Protomaps) — © OpenStreetMap contributors, ODbL. When you embed a map
> in your own document, keep an attribution line (the `render --snippet`
> output includes one).

The `gallery/` directory contains standalone examples. Each example is a
Typst source (`<name>.typ`, which documents the exact `mappa-mundi render`
command used to produce its map) and the compiled output as PNG
(`<name>.png`); source maps live in `gallery/maps/`. The overlay example
shows bus line 1 (Stadtwerke Lübeck Mobil, from OpenStreetMap) and the three
historic parts of Lübeck's old town island.

| [Simple example](gallery/luebeck.typ) | [Baked GeoJSON overlay](gallery/luebeck-geojson.typ) | [Typst-drawn overlay](gallery/luebeck-overlay-typst.typ) | [Compile-time WASM render](gallery/luebeck-wasm.typ) |
|---|---|---|---|
| ![Lübeck basemap](gallery/luebeck.png) | ![Lübeck with baked overlay](gallery/luebeck-geojson.png) | ![Lübeck with Typst-drawn overlay](gallery/luebeck-overlay-typst.png) | ![Lübeck rendered by the WASM plugin](gallery/luebeck-wasm.png) |

## Development

```sh
cargo test          # unit + integration tests
just gallery        # regenerate the gallery
```

Crate layout:

- `crates/core` (`mappa-core`): `pmtiles` (PMTiles v3 reader), `mvt`
  (Mapbox Vector Tile decoder), `mercator`, `style` (TOML themes),
  `basemap` (tile rendering), `geojson` (RFC 7946 overlays), `svg`
  (map composition), `glyphpath` (font-independent labels).
- `crates/cli` (`mappa-mundi`): the render command and snippet printer.

## Credits

- The **PMTiles reader and MVT decoder** (`crates/core/src/pmtiles.rs`,
  `crates/core/src/mvt.rs`) were originally implemented by
  [Importantus](https://github.com/Importantus) with the help of
  **Claude** (Anthropic AI) — this repo's map engine is built on that
  foundation. Thank you!
- Map data rendered from **OpenStreetMap** is © OpenStreetMap contributors,
  ODbL.
- Labels are set in **DejaVu Sans Mono** (bundled under its own license in
  `crates/core/fonts/`).

## License

MIT. Map data rendered from OpenStreetMap is © OpenStreetMap contributors,
ODbL.
