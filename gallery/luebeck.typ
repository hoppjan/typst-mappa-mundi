#import "../typst/lib.typ": map

#set page(width: auto, height: auto, margin: 1cm)

// mappa-mundi render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.6795,53.8630,10.7060,53.8760 --size-pt 283.46x177.17 -o gallery/maps/luebeck.svg
#align(center, map(
  bbox: (10.6795, 53.8630, 10.7060, 53.8760),
  file: read("maps/luebeck.svg", encoding: none),
  width: 10cm,
  height: 6.25cm,
))

#v(0.4cm)

#align(center, text(size: 9pt)[
  Lübeck city center as a vector basemap from a PMTiles extract, grayscale
  print style. Pure SVG — sharp at any size.
])
