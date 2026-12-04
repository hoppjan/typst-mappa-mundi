# Build the WASM plugin into typst/ (needed for `source:` maps).
plugin:
    rustup target add wasm32-unknown-unknown
    RUSTFLAGS="-C target-feature=+bulk-memory" cargo build --profile wasm -p mappa-plugin --target wasm32-unknown-unknown
    wasm-opt -Oz --strip-debug --enable-bulk-memory-opt --enable-nontrapping-float-to-int target/wasm32-unknown-unknown/wasm/mappa_plugin.wasm -o typst/mappa.wasm

# Render the gallery source maps and compile every example to a PNG.
gallery: plugin
    typst compile --root . gallery/geojson-unesco.typ gallery/geojson-unesco.png --format png --ppi 432
    typst compile --root . gallery/geojson-bus.typ gallery/geojson-bus.png --format png --ppi 432

# Rewrites every version reference: the workspace Cargo.toml, the package
# typst.toml, the @preview/@local import specifiers and local package
# directory paths in the README and manual, and the `vX.Y.Z` git-tag links
# in the README. Refreshes Cargo.lock and regenerates the manual PDF.
# Does NOT commit or tag - review `git diff`, commit, then create the
# matching `v<version>` tag yourself (the README links point at it).
# Usage: `just version 0.2.0`.
version NEW:
    #!/usr/bin/env python3
    import pathlib, re, subprocess, sys

    new = "{{NEW}}"
    if not re.fullmatch(r"\d+\.\d+\.\d+", new):
        sys.exit(f"error: version must be X.Y.Z, got {new!r}")

    old = None
    for line in pathlib.Path("Cargo.toml").read_text().splitlines():
        m = re.match(r'version = "(\d+\.\d+\.\d+)"', line)
        if m:
            old = m.group(1)
            break
    if old is None:
        sys.exit("error: no version found in Cargo.toml")
    if old == new:
        sys.exit(f"already at {new}, nothing to do")

    # Manifests: [workspace.package] version + typst.toml package version.
    for f in ("Cargo.toml", "typst/typst.toml"):
        p = pathlib.Path(f)
        src = p.read_text()
        src, n = re.subn(r'version = "' + re.escape(old) + '"', f'version = "{new}"', src)
        if n == 0:
            sys.exit(f"error: no version {old} found in {f}")
        p.write_text(src)

    # Import specifiers (@preview/mappa-mundi:X.Y.Z, @local/...) and local
    # package directory paths (local/mappa-mundi/X.Y.Z), then git-tag links.
    for f in ("README.md", "docs/manual.typ"):
        p = pathlib.Path(f)
        if not p.exists():
            continue
        src = p.read_text()
        src = src.replace(f"mappa-mundi:{old}", f"mappa-mundi:{new}")
        src = src.replace(f"mappa-mundi/{old}", f"mappa-mundi/{new}")
        src = src.replace(f"/v{old}/", f"/v{new}/")
        p.write_text(src)

    # Refresh Cargo.lock for the bumped workspace member versions.
    subprocess.run(["cargo", "update", "-w"], check=True)
    # Regenerate the manual PDF (it quotes the import specifier).
    subprocess.run(["typst", "compile", "--root", ".", "docs/manual.typ",
                    "docs/manual.pdf"], check=True)

    print(f"migrated {old} -> {new}; review `git diff`, commit, then tag v{new}")
