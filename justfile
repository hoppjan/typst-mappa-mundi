# Build the WASM plugin into typst/ (needed for `source:` maps).
plugin:
    rustup target add wasm32-unknown-unknown
    cargo build --release -p mappa-plugin --target wasm32-unknown-unknown
    cp target/wasm32-unknown-unknown/release/mappa_plugin.wasm typst/mappa.wasm

# Render the gallery source maps and compile every example to a PNG.
gallery: plugin
    cargo run -q -p mappa-mundi -- render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.662,53.848,10.712,53.880 --size-pt 283.46x177.17 -o gallery/maps/luebeck.svg
    cargo run -q -p mappa-mundi -- render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.662,53.848,10.712,53.880 --size-pt 283.46x177.17 --geojson gallery/maps/luebeck.geojson -o gallery/maps/luebeck-geojson.svg
    cargo run -q -p mappa-mundi -- render --pmtiles gallery/maps/luebeck.pmtiles --bbox 10.662,53.848,10.712,53.880 --size-pt 283.46x177.17 --geojson gallery/maps/luebeck.geojson --overlay-typst -o gallery/maps/luebeck-overlay-typst.svg
    typst compile --root . gallery/luebeck.typ gallery/luebeck.png --format png --ppi 432
    typst compile --root . gallery/luebeck-geojson.typ gallery/luebeck-geojson.png --format png --ppi 432
    typst compile --root . gallery/luebeck-overlay-typst.typ gallery/luebeck-overlay-typst.png --format png --ppi 432
    typst compile --root . gallery/luebeck-wasm.typ gallery/luebeck-wasm.png --format png --ppi 432
