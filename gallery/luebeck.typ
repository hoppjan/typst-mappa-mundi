#import "../typst/lib.typ": map

#set page(width: auto, height: auto, margin: 1cm)

// mappa-mundi render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.662,53.848,10.712,53.880 --size-pt 283.46x177.17 -o gallery/maps/luebeck.svg
#align(center, map(
  bbox: (10.662, 53.848, 10.712, 53.880),
  file: read("maps/luebeck.svg", encoding: none),
  width: 10cm,
  height: 6.25cm,
))

#v(0.4cm)

#align(center, text(size: 9pt)[
  Lübeck's old town island and its surroundings as a vector basemap from a \
  PMTiles extract, light OpenStreetMap style. Pure SVG — sharp at any size.
])
