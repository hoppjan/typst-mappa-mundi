#import "../typst/lib.typ": map

#set page(width: auto, height: auto, margin: 0pt)

// Map-feature labels: place names drawn from the tiles, rendered at
// compile time (WASM) with a *custom label font* — any TTF works; here
// DejaVu Sans Mono Bold instead of the bundled Regular. Street-name
// labels are only drawn from zoom 16 on ([labels] road-min-zoom): at the
// levels Protomaps extracts usually end at (z15), labeled minor streets
// are far too dense for a static map.
//
// mappa-mundi render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.679,53.862,10.700,53.874 --size-pt 283.46x177.17 --label-font crates/core/fonts/DejaVuSansMono-Bold.ttf -o gallery/maps/luebeck-labels.svg
//
// The `[labels]` style raises the caps so more street names are drawn
// (defaults: max-roads 12, max-places 4).
#map(
  source: read("maps/luebeck.pmtiles", encoding: none),
  bbox: (10.679, 53.862, 10.700, 53.874),
  width: 10cm,
  height: 6.25cm,
  label-font: read("../crates/core/fonts/DejaVuSansMono-Bold.ttf", encoding: none),
  style-toml: "[labels]\nmax-roads = 60\nmax-places = 10\n",
)
