#import "../typst/lib.typ": map

#set page(width: auto, height: auto, margin: 0pt)

// GeoJSON example: drawing a route with stops. Bus line 1 (Stadtwerke
// Lübeck Mobil, from OpenStreetMap) as a MultiLineString, the stops as a
// MultiPoint with `marker-color` + a smaller `marker-size` (the default is
// 12 pt):
//
// mappa-mundi render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.679,53.862,10.700,53.874 --size-pt 283.46x177.17 --geojson gallery/maps/bus.geojson -o gallery/geojson-bus.svg
#map(
  source: read("maps/luebeck.pmtiles", encoding: none),
  bbox: (10.679, 53.862, 10.700, 53.874),
  width: 10cm,
  height: 6.25cm,
  geojson: read("maps/bus.geojson", encoding: none),
)
