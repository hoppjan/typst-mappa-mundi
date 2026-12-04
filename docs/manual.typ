// mappa-mundi — the user manual.
//
// Compile from the repository root:
//   typst compile --root . docs/manual.typ docs/manual.pdf
// Every map in this document is rendered live at compile time by the
// bundled WASM plugin from the repository's Lübeck example extract.

#import "../typst/lib.typ": map

#set page(numbering: "1 / 1")
#set heading(numbering: "1.")
#set par(justify: true)

#align(center)[
  #text(size: 26pt, weight: "bold")[mappa-mundi]
  #v(0.2cm)
  #text(size: 12pt)[Offline vector maps in Typst — a manual and reference]
  #v(0.4cm)
  #map(
    source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
    bbox: (10.662, 53.848, 10.712, 53.880),
    width: 12cm,
    height: 7.5cm,
    geojson: read("../gallery/maps/luebeck.geojson", encoding: none),
  )
]

#outline(title: [Contents], depth: 2)

#pagebreak()

= Introduction

mappa-mundi draws *offline vector maps* in Typst documents.
You give it a #link("https://protomaps.com/docs/pmtiles")[PMTiles] file —
a single-file archive of OpenStreetMap vector tiles —
and it renders the map as crisp vector graphics with GeoJSON overlays (routes, areas, markers) on top.

There are two ways to get a map, and both use the same `#map` function:

- *Compile-time rendering* (`source`): the package ships a WebAssembly plugin that renders the basemap from the extract during `typst compile`.
  No network, no tile server, no API key — and identical inputs render identical output on every compile.
  This is the recommended default.
- *Pre-rendered SVGs* (`file`): the bundled Rust CLI renders the same maps as standalone SVG files that you embed statically.
  Handy on typst.app or when a compile-time render is too slow for a large extract.

Both paths produce the same kind of output: a vector map with roads, water, buildings, landuse colors, and name labels.

== What you need

+ A *basemap extract*: a `.pmtiles` file of your region (see
  @sec-getting-started).
+ The *package*:
  - ```typst #import "@preview/mappa-mundi:0.2.0": map``` or
  - the `typst/` folder of this repository, installed locally as `@local/mappa-mundi:0.2.0` or
  - the `typst/` folder of this repository, copied into your project.

Every map rendered from OpenStreetMap data must carry an attribution line —
the default `attribution` already does (© OpenStreetMap contributors, ODbL);
keep it or set your own that names OpenStreetMap.

= Getting started <sec-getting-started>

== Get a basemap extract

Install the `pmtiles` command-line tool (from the #link("https://github.com/protomaps/go-pmtiles/releases")[go-pmtiles releases]) and cut your region from the daily planet build:

```sh
pmtiles extract https://build.protomaps.com/20261203.pmtiles region.pmtiles \
  --bbox=minlon,minlat,maxlon,maxlat
```

Keep the cut small — a city or a district.
The extract is read on every compile, and smaller files compile faster. \
Protomaps builds end at zoom 15; for very large print scales you can build deeper tiles yourself with
#link("https://github.com/systemed/tilemaker")[tilemaker].

== Make the package available

Copy the following snippet into your Typst document:

```typst
#import "@preview/mappa-mundi:0.2.0": map
```

#pagebreak()

== Your first map

```typst
#import "@preview/mappa-mundi:0.2.0": map

#map(
  source: read("region.pmtiles", encoding: none),
  bbox: (10.662, 53.848, 10.712, 53.880),
  width: 10cm,
)
```

#map(
  source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
  bbox: (10.662, 53.848, 10.712, 53.880),
  width: 9cm,
)

That is the entire workflow: pass the extract's *bytes* (note `encoding: none` — the plugin needs the raw file, not text) and say which area to show.

= Locating the map: `bbox` or `center` + `zoom`

Two mutually exclusive ways say *which area* the map shows:

- `bbox: (west, south, east, north)` — a bounding box in degrees. The renderer widens the box to fit the map's aspect ratio and adds a small margin, so what you see is a bit larger than what you asked for.
- `center: (lat, lon)` plus `zoom` (a number, 0–22; the default is 14) — the map is centered on the point at the given slippy-map zoom.

```typst
// Left: the same area as a bbox.
#map(source: ..., bbox: (10.679, 53.862, 10.700, 53.874), width: 7cm)
// Right: centered on the old town at zoom 14.
#map(source: ..., center: (53.868, 10.6895), zoom: 14, width: 7cm)
```

#grid(
  columns: (1fr, 1fr),
  gutter: 8pt,
  map(source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
      bbox: (10.679, 53.862, 10.700, 53.874), width: 7cm),
  map(source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
      center: (53.868, 10.6895), zoom: 14, width: 7cm),
)

= Sizing: `width`, `height`, `fit`

`width` defaults to `100%` (the full available width) and `height` to `auto` (derived from the map's aspect ratio).
Pass absolute lengths for exact control — and note that *GeoJSON overlays require an absolute `width`*, since the overlays are positioned on the map box.

`fit` decides how the map fills the box when the aspect ratios disagree:
`"contain"` (the default) fits the whole map inside the box, `"cover"` fills the box and crops the excess, `"stretch"` distorts to fit exactly.

```typst
// A wide box around a square-ish map area:
#map(source: ..., width: 8cm, height: 2.6cm, fit: "contain")
```

#grid(
  columns: (1fr, 1fr, 1fr),
  gutter: 6pt,
  align(center, map(source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
      bbox: (10.679, 53.862, 10.700, 53.874), width: 100%, height: 2.4cm, fit: "contain")),
  align(center, map(source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
      bbox: (10.679, 53.862, 10.700, 53.874), width: 100%, height: 2.4cm, fit: "cover")),
  align(center, map(source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
      bbox: (10.679, 53.862, 10.700, 53.874), width: 100%, height: 2.4cm, fit: "stretch")),
)
#align(center, text(size: 8pt, fill: gray)[`contain` — `cover` — `stretch`])

= GeoJSON overlays

The `geojson` parameter draws data on top of the basemap: routes, areas, markers.
Pass raw bytes read from your project — `read("route.geojson", encoding: none)` — or an already-decoded Typst dictionary/array.

All RFC 7946 geometry types are supported (Point, MultiPoint, LineString,
MultiLineString, Polygon, MultiPolygon, GeometryCollection), wrapped or bare.
Positions are `[lon, lat]` — *longitude first*. Polygon interior rings cut
holes; features crossing the antimeridian are drawn on both map edges.

```typst
#map(
  source: read("region.pmtiles", encoding: none),
  bbox: (10.679, 53.862, 10.700, 53.874),
  width: 10cm,
  geojson: read("route.geojson", encoding: none),
)
```

The overlay examples in this section use the repository's sample data (bus
line 1 and the three historic parts of Lübeck's old town):

#map(
  source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
  bbox: (10.679, 53.862, 10.700, 53.874),
  width: 9cm,
  geojson: read("../gallery/maps/luebeck.geojson", encoding: none),
)

== Styling per feature (simplestyle)

Each Feature's `properties` style that feature. Colors are hex strings (`#rgb`, `#rrggbb`, `#rrggbbaa`);
widths and sizes are *numbers in typographic points*; opacities are numbers in `[0, 1]`.

```json
{
  "type": "Feature",
  "geometry": { "type": "LineString",
    "coordinates": [[10.687, 53.864], [10.6955, 53.870]] },
  "properties": {
    "stroke": "#c01c28",
    "stroke-width": 1.6,
    "stroke-opacity": 0.8
  }
}
```

== Default styling: the `geojson-*` parameters

The global `geojson-*` parameters set the defaults for features that do not style themselves. 
They apply to a feature whose `properties` leave the key unset — and *per-feature properties win over the globals*.
So to recolor a GeoJSON file whose features carry their own colors, set
`geojson-override-properties: true` and let the `geojson-*` parameters restyle every feature.

```typst
// Plain features (no properties) take the geojson-* defaults:
#map(
  source: ...,
  width: 9cm,
  geojson: plain.geojson,
  geojson-stroke: rgb("#7c3aed"),   // any Typst color
  geojson-stroke-width: 2pt,
  geojson-fill: rgb("#7c3aed").lighten(70%),
  geojson-point-color: rgb("#e09112"),
  geojson-point-size: 8pt,
)

// Restyle data that carries its own per-feature colors:
#map(
  source: ...,
  width: 9cm,
  geojson: styled.geojson,
  geojson-override-properties: true,
  geojson-stroke: rgb("#7c3aed"),
  geojson-fill: rgb("#7c3aed").lighten(70%),
  geojson-point-color: rgb("#e09112"),
  geojson-point-size: 8pt,
)
```

The first call (plain features — no properties at all):

#map(
  source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
  bbox: (10.679, 53.862, 10.700, 53.874),
  width: 9cm,
  geojson: (
    type: "FeatureCollection",
    features: (
      (type: "Feature", geometry: (type: "LineString",
        coordinates: ((10.6865, 53.8705), (10.6920, 53.8671)))),
      (type: "Feature", geometry: (type: "Polygon",
        coordinates: (((10.6855, 53.8715), (10.6905, 53.8715), (10.6905, 53.8655), (10.6855, 53.8655), (10.6855, 53.8715)),))),
      (type: "Feature", geometry: (type: "Point", coordinates: (10.6925, 53.8690))),
    ),
  ),
  geojson-stroke: rgb("#7c3aed"),
  geojson-stroke-width: 2pt,
  geojson-fill: rgb("#7c3aed").lighten(70%),
  geojson-point-color: rgb("#e09112"),
  geojson-point-size: 8pt,
)

The second call — the same sample data as in the previous section (its
features carry per-feature red/orange colors), restyled globally:

#map(
  source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
  bbox: (10.679, 53.862, 10.700, 53.874),
  width: 9cm,
  geojson: read("../gallery/maps/luebeck.geojson", encoding: none),
  geojson-override-properties: true,
  geojson-stroke: rgb("#7c3aed"),
  geojson-stroke-width: 2pt,
  geojson-fill: rgb("#7c3aed").lighten(70%),
  geojson-point-color: rgb("#e09112"),
  geojson-point-size: 8pt,
)

#map(
  source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
  bbox: (10.679, 53.862, 10.700, 53.874),
  width: 9cm,
  geojson: read("../gallery/maps/luebeck.geojson", encoding: none),
  geojson-stroke: rgb("#7c3aed"),
  geojson-stroke-width: 2pt,
  geojson-fill: rgb("#7c3aed").lighten(70%),
  geojson-point-color: rgb("#e09112"),
  geojson-point-size: 8pt,
)

Inline data works too — the example below passes a decoded dictionary directly (handy for generated data):

#let drops = (
  type: "FeatureCollection",
  features: (
    (type: "Feature", properties: (marker-color: "#1a5fb4", marker-size: 9),
     geometry: (type: "Point", coordinates: (10.6865, 53.8705))),
    (type: "Feature", properties: (marker-color: "#1a5fb4", marker-size: 9),
     geometry: (type: "Point", coordinates: (10.6920, 53.8671))),
  ),
)
#map(
  source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
  bbox: (10.679, 53.862, 10.700, 53.874),
  width: 9cm,
  geojson: drops,
)

= Themes: `style-toml`

`style-toml` switches the basemap's visual style.
Pass a theme TOML file's bytes — `read("themes/dark.toml", encoding: none)` — or a TOML string.
The repository ships the Protomaps flavors:

#grid(
  columns: (1fr, 1fr, 1fr),
  gutter: 6pt,
  align(center, map(source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
      bbox: (10.679, 53.862, 10.700, 53.874), width: 100%, style-toml: read("../themes/dark.toml", encoding: none))),
  align(center, map(source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
      bbox: (10.679, 53.862, 10.700, 53.874), width: 100%, style-toml: read("../themes/white.toml", encoding: none))),
  align(center, map(source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
      bbox: (10.679, 53.862, 10.700, 53.874), width: 100%, style-toml: read("../themes/grayscale.toml", encoding: none))),
)
#align(center, text(size: 8pt, fill: gray)[dark — white — grayscale])

A theme can also tweak single aspects: any `[landuse.<kind>]` / `[landcover.<kind>]` sets a land color for that kind of area, road classes take `stroke`/`width`/`casing`/`dash`/`opacity`, and `[labels]` styles the names.
Setting `[landuse] fill` replaces *all* landuse colors (handy for monochrome looks).

```toml
[landuse.park]
fill = "#f7e8a0"

[water]
fill = "#5aa7c7"

[labels]
place-color = "#5c5c5c"
max-roads = 40
```

= Labels and fonts: `label-font`

Map labels (place names, scale bar, attribution) are rendered from a font.
The default is a DejaVu Sans Mono embedded in the WASM plugin — labels work
out of the box; pass any TTF/OTF file's bytes to change it:

```typst
#map(
  source: ...,
  width: 9cm,
  label-font: read("myfont.ttf", encoding: none),
)
```

#grid(
  columns: (1fr, 1fr),
  gutter: 8pt,
  map(source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
      bbox: (10.679, 53.862, 10.700, 53.874), width: 100%),
  map(source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
      bbox: (10.679, 53.862, 10.700, 53.874), width: 100%,
      label-font: read("../crates/core/fonts/DejaVuSansMono-Bold.ttf", encoding: none)),
)
#align(center, text(size: 8pt, fill: gray)[default font — custom TTF (bold)])

Street names appear from zoom 16 on; place names show at every zoom. Labels collision-check against each other (maplibre-style), so they never overlap.

= Attribution: `attribution`

The map draws an attribution line bottom-right; the default credits OpenStreetMap as required by the ODbL license.
Set your own text or pass "" to hide it (only do that when the attribution appears elsewhere in your document, e.g. in a figure caption).

```typst
#map(source: ..., width: 9cm,
    attribution: [#sym.copyright OpenStreetMap contributors])
```

#map(
  source: read("../gallery/maps/luebeck.pmtiles", encoding: none),
  bbox: (10.679, 53.862, 10.700, 53.874),
  width: 9cm,
  attribution: [#sym.copyright OpenStreetMap contributors],
)

= Accessibility: `alt`

`alt` attaches an alternative description to the image. It is not visible in the document but embedded in PDF exports, where screen readers can use it.

```typst
#map(
  source: ...,
  width: 9cm,
  alt: "Map of Lübeck's old town island between Trave and Wakenitz",
)
```

= Render resolution: `pixel-density`

`pixel-density` (in dpi, default 192) controls how many *pixels* the plugin renders per point of map — i.e. how fine the raster fallback of the SVG is.
For GeoJSON overlays in `center`/`zoom` mode on a pre-rendered SVG it must match the CLI's `--dpi` so the overlays land correctly. `pixel-width` / `pixel-height` set the resolution in pixels instead.
You rarely need to change these.

#pagebreak()

= Pre-rendered maps: `file` and the CLI

Pass `file` instead of `source` to embed a pre-rendered SVG — either a path or bytes read from your document:

```typst
#map(file: "map.svg", width: 10cm)
#map(file: read("map.svg", encoding: none), width: 10cm)  // equivalent
```

Render it with the CLI (all of `#map`'s rendering options exist as flags):

```sh
mappa-mundi render \
  --pmtiles region.pmtiles \
  --bbox 10.662,53.848,10.712,53.880 \
  --size-pt 283.46x177.17 \
  --geojson route.geojson \
  --style themes/dark.toml \
  -o map.svg --snippet
```

`--snippet` prints a ready-made `#map(...)` call for the rendered map —
copy it into your document. Overlays are baked into the SVG by default;
with `--overlay-typst` the package draws them instead (they stay editable
from Typst). `file:` maps embed their viewport, so `geojson` overlays line
up without passing `bbox`/`center`.

#pagebreak()

= `#map` reference <sec-reference>

#table(
  columns: (2fr, 2fr, 4fr),
  table.header([*Parameter*], [*Default*], [*Description*]),
  [`source`], `none`, [Raw bytes of a `.pmtiles` extract; renders at compile time via the bundled WASM plugin. Mutually exclusive with `file`.],
    [`file`], `none`, [A pre-rendered SVG: a path (string) or raw bytes (`read("map.svg", encoding: none)`). Mutually exclusive with `source`.],
    [`bbox`], `none`, [Bounding box `(west, south, east, north)` in degrees — the area to render in `source` mode. Mutually exclusive with `center`.],
    [`center`], `none`, [Map center `(lat, lon)` in degrees — with `zoom`, the area to render in `source` mode.],
    [`zoom`], `14`, [Slippy-map zoom level (number, 0–22); only used with `center`.],
    [`width`], `100%`, [Display width: a length or a ratio. An *absolute* length is required for `geojson`.],
    [`height`], `auto`, [Display height: a length, or `auto` (derived from the map's aspect ratio).],
    [`fit`], `"contain"`, [How the map fills the box: `"contain"`, `"cover"`, or `"stretch"`.],
    [`alt`], `none`, [Alternative description (a string) for assistive technology; embedded in PDF exports only.],
    [`geojson`], `none`, [GeoJSON data: raw bytes, a decoded dictionary, or an array. See @sec-simplestyle.],
    [`geojson-override-properties`], `false`, [When `true`, the `geojson-*` defaults override the features' own simplestyle properties (for restyling third-party GeoJSON). Default: per-feature properties win.],
    [`geojson-stroke`], `rgb("#2660a4")`, [Default stroke color (a Typst color) for lines and polygon outlines.],
    [`geojson-stroke-width`], `1pt`, [Default stroke width (a length).],
    [`geojson-fill`], `none`, [Default fill color (a Typst color) for polygon interiors.],
    [`geojson-point-color`], `red`, [Default marker fill color.],
    [`geojson-point-size`], `12pt`, [Default marker size (a length).],
    [`style-toml`], `none`, [Theme TOML: raw bytes or a string. See the Themes section.],
    [`attribution`], [`© OpenStreetMap \ contributors, ODbL`], [Attribution line drawn bottom-right (a string). Pass `""` to hide.],
    [`label-font`], [DejaVu Sans Mono (embedded)], [TTF/OTF bytes for map labels in `source` mode. Ignored with `file`.],
    [`pixel-density`], `192`, [Render resolution in dpi. Only for `geojson` with `center`/`zoom` on an SVG without an embedded viewport; must match the CLI's `--dpi`.],
  [`pixel-width`, \ `pixel-height`], `auto`, [Render resolution in pixels instead of `pixel-density`.],
)

#pagebreak()

= GeoJSON simplestyle reference <sec-simplestyle>

Per-feature `properties` to add in GeoJSON, falling back to the `geojson-*` defaults:

#table(
  columns: (auto, auto, 1fr),
  table.header([*Property*], [*Default*], [*Applies to*]),
  [`stroke`], [`#2660a4`], [Line and polygon outline color: a hex string (`#rgb`, `#rrggbb`, `#rrggbbaa`).],
  [`stroke-width`], [`1.0`], [Line and polygon outline width: a number in typographic points (> 0).],
  [`stroke-opacity`], [`1.0`], [Line and polygon outline opacity: a number in [0, 1].],
  [`fill`], [none], [Polygon interior color: a hex string.],
  [`fill-opacity`], [`1.0`], [Polygon interior opacity: a number in [0, 1].],
  [`marker-color`], [`#ff0000`], [Point marker fill color: a hex string.],
  [`marker-size`], [`12.0`], [Point marker size: a number in typographic points.],
)

= CLI reference <sec-cli>

```
mappa-mundi render \
  --pmtiles region.pmtiles \
  (--bbox west,south,east,north | --center lat,lon --zoom z) \
  (--size WxH | --size-pt WxH) [--dpi 192] \
  [--geojson data.geojson ...] [--style theme.toml] \
  [--label-font font.ttf] \
  [--overlay-typst] [--attribution "..."] \
  [-o map.svg] [--snippet]
```

*Table: The `mappa-mundi render` options.*

#table(
  columns: (1fr, 2fr, 2.5fr),
  table.header([*Option*], [*Default*], [*Description*]),
  [`--pmtiles <FILE>`], [—], [PMTiles vector extract for the basemap; without it only overlays, scale bar and attribution are rendered.],
    [`--bbox`], [—], [Viewport as `west,south,east,north` (auto-fitted to the output size, 10 % margin). Mutually exclusive with `--center`.],
    [`--center`], [—], [Viewport as `lat,lon`; use `--zoom` with it (default 14).],
    [`--zoom`], [`14`], [Zoom level for `--center` mode.],
    [`--size`], [`1000x700`], [Output size in pixels at `--dpi`; the SVG's viewBox is derived in typographic points.],
    [`--size-pt`], [—], [Output size directly in points `WIDTHxHEIGHT` (1 SVG unit = 1 pt on paper).],
    [`--dpi`], [`192`], [Pixels per inch used to convert `--size` to points.],
    [`--geojson <FILE>`], [—], [GeoJSON overlay file (RFC 7946); repeatable. Baked into the SVG unless `--overlay-typst`.],
    [`--style <FILE>`], [built-in theme], [Theme TOML replacing any subset of the built-in theme.],
    [`--label-font <FILE>`], [bundled DejaVu Sans Mono], [TTF/OTF file for map-feature labels.],
    [`--overlay-typst`], [off], [Do not bake overlays into the SVG; the Typst package draws them as vector curves after embedding.],
    [`--attribution <TEXT>`], [`© OpenStreetMap contributors, ODbL`], [Attribution line drawn on the map.],
    [`-o, --out <FILE>`], [`map.svg`], [Output SVG path.],
  [`--snippet`], [—], [Print a ready-made Typst snippet for the rendered map.],
)

== Notes

- The rendered SVG embeds its *resolved* viewport (after padding) as a comment; the package reads it back so Typst-drawn overlays line up without any extra parameters.
- Install the CLI with `cargo install --git https://github.com/hoppjan/typst-mappa-mundi`.
- On typst.app, prefer `file:` maps (upload the rendered SVG) — the WASM render can be painfully slow.
