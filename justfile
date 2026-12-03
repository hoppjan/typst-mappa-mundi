# Render the gallery source maps and compile every example to a PNG.
gallery:
    cargo run -q -p mappa-mundi -- render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.6795,53.8630,10.7060,53.8760 --size-pt 283.46x177.17 -o gallery/maps/luebeck.svg
    cargo run -q -p mappa-mundi -- render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.6795,53.8630,10.7060,53.8760 --size-pt 283.46x177.17 --geojson gallery/maps/luebeck.geojson -o gallery/maps/luebeck-geojson.svg
    cargo run -q -p mappa-mundi -- render --pmtiles gallery/maps/luebeck.pmtiles --center 53.8695,10.6935 --zoom 15 --size 1181x738 --dpi 300 --geojson gallery/maps/luebeck.geojson --overlay-typst -o gallery/maps/luebeck-overlay-typst.svg
    typst compile --root . gallery/luebeck.typ gallery/luebeck.png --format png
    typst compile --root . gallery/luebeck-geojson.typ gallery/luebeck-geojson.png --format png
    typst compile --root . gallery/luebeck-overlay-typst.typ gallery/luebeck-overlay-typst.png --format png
