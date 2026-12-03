#import "../typst/lib.typ": map

#set page(width: auto, height: auto, margin: 1cm)

// mappa-mundi render --pmtiles gallery/maps/luebeck.pmtiles --center 53.8695,10.6935 --zoom 15 --size 1181x738 --dpi 300 --geojson gallery/maps/luebeck.geojson --overlay-typst -o gallery/maps/luebeck-overlay-typst.svg
#align(center, map(
  center: (53.8695, 10.6935),
  zoom: 15,
  file: read("maps/luebeck-overlay-typst.svg", encoding: none),
  width: 10cm,
  height: 6.25cm,
  pixel-density: 300,
  geojson: read("maps/luebeck.geojson", encoding: none),
))

#v(0.4cm)

#align(center, text(size: 9pt)[
  The same overlay drawn as vector curves by the Typst package
  (`--overlay-typst`): simplestyle properties style each feature directly in
  the document.
])
