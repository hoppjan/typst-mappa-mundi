//! Build script: brotli-compress the bundled label font so the WASM plugin
//! can carry a working default without shipping a font *file* (font files
//! are not allowed in Typst packages). Decompressed at runtime only when the
//! caller passes no font bytes.

use std::{
    env, fs,
    io::{Read, Write},
    path::PathBuf,
};

fn main() {
    println!("cargo:rerun-if-changed=../core/fonts/DejaVuSansMono.ttf");

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = manifest.join("../core/fonts/DejaVuSansMono.ttf");
    let mut ttf = Vec::new();
    fs::File::open(&src)
        .unwrap_or_else(|e| panic!("build.rs: cannot read {}: {e}", src.display()))
        .read_to_end(&mut ttf)
        .unwrap();

    let mut br = Vec::new();
    let mut params = brotli::enc::BrotliEncoderParams::default();
    params.quality = 11;
    params.lgwin = 22;
    brotli::BrotliCompress(&mut std::io::Cursor::new(&ttf), &mut br, &mut params)
        .expect("build.rs: brotli compression of the label font failed");

    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let dst = out.join("label-font.ttf.br");
    fs::File::create(&dst)
        .unwrap_or_else(|e| panic!("build.rs: cannot write {}: {e}", dst.display()))
        .write_all(&br)
        .unwrap();

    println!("cargo:rustc-env=MAPPA_TTF_BYTES={}", ttf.len());
    println!("cargo:rustc-env=MAPPA_BR_BYTES={}", br.len());
}
