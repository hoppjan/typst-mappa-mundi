#import "../typst/lib.typ": map

#set page(width: auto, height: auto, margin: 1cm)

// mappa-mundi render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.662,53.848,10.712,53.880 --size-pt 283.46x177.17 --geojson gallery/maps/luebeck.geojson --overlay-typst -o gallery/maps/luebeck-overlay-typst.svg
#align(center, map(
  file: read("maps/luebeck-overlay-typst.svg", encoding: none),
  width: 10cm,
  height: 6.25cm,
  geojson: read("maps/luebeck.geojson", encoding: none),
))

#v(0.4cm)

#align(center, text(size: 9pt)[
  The same overlay drawn as vector curves by the Typst package (`--overlay-typst`): \
  bus line 1 with its stops, and the three historic \
  parts of the old town island — styled entirely from simplestyle feature \
  properties in the document. The package reads the map's viewport from the \
  SVG itself; no `bbox` needed.
])
