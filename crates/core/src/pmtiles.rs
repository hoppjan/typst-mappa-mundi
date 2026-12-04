//! PMTiles v3 archive reading, delegated to the [`pmtiles`] crate
//! (stadiamaps) — a fuzz-tested reader with WASM-tested builds. Tiles come
//! back decompressed MVT; their decoding happens in `mvt.rs` (ours).
//!
//! Credits: the original hand-rolled reader was written by
//! [Importantus](https://github.com/Importantus) with the help of Claude
//! (Anthropic AI); it was replaced by the `pmtiles` crate.

use anyhow::{Context, Result, anyhow, bail};
use bytes::Bytes;
use pmtiles::{PmTilesReader, TileCoord, TileType};
#[cfg(not(target_arch = "wasm32"))]
use std::fs::File;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
enum Reader {
    #[cfg(not(target_arch = "wasm32"))]
    File(PmTilesReader<File>),
    Memory(PmTilesReader<Bytes>),
}

impl Reader {
    fn tile_decompressed(&self, coord: TileCoord) -> Result<Option<Vec<u8>>> {
        let bytes = match self {
            #[cfg(not(target_arch = "wasm32"))]
            Reader::File(r) => r.get_tile_decompressed(coord)?,
            Reader::Memory(r) => r.get_tile_decompressed(coord)?,
        };
        Ok(bytes.map(|b| b.to_vec()))
    }
}

/// Opened PMTiles archive: positioned reads from the file for `open`, fully
/// in memory for `from_bytes`.
pub struct PmtilesArchive {
    reader: Reader,
    pub tile_type_mvt: bool,
    pub min_zoom: u8,
    pub max_zoom: u8,
}

impl PmtilesArchive {
    /// Opens and validates the header. (Not available in the WASM plugin,
    /// where archives are read from bytes.)
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(path: &Path) -> Result<Self> {
        Self::finish(
            Reader::File(
                PmTilesReader::new_with_path(path)
                    .with_context(|| format!("could not read PMTiles extract {}", path.display()))?,
            ),
        )
    }

    pub fn from_bytes(data: Vec<u8>) -> Result<Self> {
        Self::finish(
            Reader::Memory(
                PmTilesReader::try_from_source(Bytes::from(data))
                    .context("could not read PMTiles extract from memory")?,
            ),
        )
    }

    fn finish(reader: Reader) -> Result<Self> {
        let (tile_type, min_zoom, max_zoom) = match &reader {
            #[cfg(not(target_arch = "wasm32"))]
            Reader::File(r) => {
                let h = r.get_header();
                (h.tile_type, h.min_zoom, h.max_zoom)
            }
            Reader::Memory(r) => {
                let h = r.get_header();
                (h.tile_type, h.min_zoom, h.max_zoom)
            }
        };
        if tile_type != TileType::Mvt {
            bail!(
                "PMTiles extract contains no vector tiles (tile type {tile_type:?}, expected: MVT). \
                 Please use a Protomaps/tilemaker vector extract."
            );
        }
        Ok(Self {
            reader,
            tile_type_mvt: true,
            min_zoom,
            max_zoom,
        })
    }

    /// Returns the decompressed MVT for (z, x, y); None if not present.
    pub fn tile(&self, z: u8, x: u32, y: u32) -> Result<Option<Vec<u8>>> {
        let coord = TileCoord::new(z, x, y)
            .map_err(|e| anyhow!("PMTiles: invalid tile coordinate {z}/{x}/{y}: {e}"))?;
        self.reader.tile_decompressed(coord)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_pmtiles_bytes() {
        assert!(PmtilesArchive::from_bytes(vec![0; 200]).is_err());
        assert!(PmtilesArchive::from_bytes(vec![]).is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn opens_test_fixture() {
        // Tiny synthetic extract (see tests/data/README.md): z=14 only, two
        // tiles around the fixture center (10.688, 53.870). Verifies the
        // whole open -> directory -> tile path against a real file.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/test-luebeck.pmtiles");
        let archive = PmtilesArchive::open(&path).expect("fixture readable");
        assert!(archive.tile_type_mvt);
        assert_eq!((archive.min_zoom, archive.max_zoom), (14, 14));

        // The tile containing the fixture center.
        let world = 16384.0; // 2^14
        let (x, y) = crate::mercator::project(10.688, 53.870);
        let tx = (x * world).floor() as u32;
        let ty = (y * world).floor() as u32;
        let tile = archive
            .tile(14, tx, ty)
            .expect("tile lookup")
            .expect("fixture center tile exists");
        assert!(!tile.is_empty());
        // The neighboring tile is part of the archive, too.
        assert!(archive.tile(14, tx + 1, ty).expect("tile lookup").is_some());
        // Far-away tiles do not exist.
        assert!(archive.tile(14, 0, 0).expect("tile lookup").is_none());
    }
}
