# Build the WASM plugin into typst/ (needed for `source:` maps).
plugin:
    rustup target add wasm32-unknown-unknown
    RUSTFLAGS="-C target-feature=+bulk-memory" cargo build --profile wasm -p mappa-plugin --target wasm32-unknown-unknown
    wasm-opt -Oz --strip-debug --enable-bulk-memory-opt --enable-nontrapping-float-to-int target/wasm32-unknown-unknown/wasm/mappa_plugin.wasm -o typst/mappa.wasm

# Render the gallery source maps and compile every example to a PNG.
gallery: plugin
    typst compile --root . gallery/geojson-unesco.typ gallery/geojson-unesco.png --format png --ppi 432
    typst compile --root . gallery/geojson-bus.typ gallery/geojson-bus.png --format png --ppi 432
