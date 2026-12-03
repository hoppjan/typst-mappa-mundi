#import "../typst/lib.typ": map

#set page(width: auto, height: auto, margin: 1cm)

// No CLI run needed: the WASM plugin renders at compile time from the local
// extract (bbox = the area to render). GeoJSON overlays are drawn by the
// package as vector curves; their placement always uses the map's *resolved*
// viewport (read from the SVG), so they line up even though the rendered
// viewport is padded/expanded from this bbox.
#align(center, map(
  source: read("maps/luebeck.pmtiles", encoding: none),
  bbox: (10.662, 53.848, 10.712, 53.880),
  width: 10cm,
  height: 6.25cm,
  geojson: read("maps/luebeck.geojson", encoding: none),
))

#v(0.4cm)

#align(center, text(size: 9pt)[
  The same map rendered at compile time by the bundled WASM \ plugin — no CLI,
  no network; the extract is read from the project directory and the GeoJSON \
  overlays are drawn as vector curves.
])
