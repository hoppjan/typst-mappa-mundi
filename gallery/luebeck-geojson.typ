#import "../typst/lib.typ": map

#set page(width: auto, height: auto, margin: 0pt)

// mappa-mundi render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.662,53.848,10.712,53.880 --size-pt 283.46x177.17 --geojson gallery/maps/luebeck.geojson -o gallery/maps/luebeck-geojson.svg
#map(
  bbox: (10.662, 53.848, 10.712, 53.880),
  file: read("maps/luebeck-geojson.svg", encoding: none),
  width: 10cm,
  height: 6.25cm,
)
