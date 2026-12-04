#import "../typst/lib.typ": map

#set page(width: auto, height: auto, margin: 0pt)

// GeoJSON example: drawing areas. The three historic parts of Lübeck's
// old town island (UNESCO World Heritage), each a Polygon with per-feature
// simplestyle colors — `fill` + `fill-opacity` for the area, `stroke` +
// `stroke-width` for the outline:
//
// mappa-mundi render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.679,53.862,10.700,53.874 --size-pt 283.46x177.17 --geojson gallery/maps/unesco.geojson -o gallery/geojson-unesco.svg
#map(
  source: read("maps/luebeck.pmtiles", encoding: none),
  bbox: (10.679, 53.862, 10.700, 53.874),
  width: 10cm,
  height: 6.25cm,
  geojson: read("maps/unesco.geojson", encoding: none),
)
