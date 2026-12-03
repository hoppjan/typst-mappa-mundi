#import "../typst/lib.typ": map

#set page(width: auto, height: auto, margin: 1cm)

// mappa-mundi render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.6795,53.8630,10.7060,53.8760 --size-pt 283.46x177.17 --geojson gallery/maps/luebeck.geojson -o gallery/maps/luebeck-geojson.svg
#align(center, map(
  bbox: (10.6795, 53.8630, 10.7060, 53.8760),
  file: read("maps/luebeck-geojson.svg", encoding: none),
  width: 10cm,
  height: 6.25cm,
))

#v(0.4cm)

#align(center, text(size: 9pt)[
  A GeoJSON overlay baked into the SVG by the CLI: a route `LineString`, a
  filled campus `Polygon` (per-feature `fill-opacity`), and point markers
  styled via `marker-color`.
])
