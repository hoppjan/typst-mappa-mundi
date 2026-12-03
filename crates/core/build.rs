//! Deflate-compresses the bundled font so the binary (and the WASM plugin,
//! which embeds it) stays small. Decompressed lazily at runtime — see
//! `glyphpath.rs`.

use flate2::write::DeflateEncoder;
use flate2::Compression;
use std::env;
use std::fs;
use std::io::Write as _;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=fonts/DejaVuSansMono.ttf");

    let raw = fs::read("fonts/DejaVuSansMono.ttf").expect("bundled font is present");
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&raw).expect("compressing the font works");
    let compressed = encoder.finish().expect("compressing the font works");

    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out.join("DejaVuSansMono.ttf.deflate"), compressed)
        .expect("writing the compressed font works");
}
