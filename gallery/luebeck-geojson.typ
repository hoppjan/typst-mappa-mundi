#import "../typst/lib.typ": map

#set page(width: auto, height: auto, margin: 1cm)

// mappa-mundi render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.662,53.848,10.712,53.880 --size-pt 283.46x177.17 --geojson gallery/maps/luebeck.geojson -o gallery/maps/luebeck-geojson.svg
#align(center, map(
  bbox: (10.662, 53.848, 10.712, 53.880),
  file: read("maps/luebeck-geojson.svg", encoding: none),
  width: 10cm,
  height: 6.25cm,
))

#v(0.4cm)

#align(center, text(size: 9pt)[
  Bus line 1 (Stadtwerke Lübeck Mobil, from OpenStreetMap) crossing Lübeck's \
  old town island, whose three historic parts are highlighted by polygons \
  extracted from a georeferenced map figure — baked into the SVG by the CLI. \
  Styling comes from simplestyle feature properties.
])
