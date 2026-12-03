//! Minimal synchronous PMTiles v3 reader (read-only, MVT tiles only).
//!
//! Format reference: the official PMTiles v3 specification (127-byte header,
//! varint-encoded directories, tile IDs over the Hilbert curve). The Hilbert
//! convention comes from `fast_hilbert`, the same as in the official PMTiles
//! ecosystem.
//!
//! Credits: the original implementation was written by
//! [Importantus](https://github.com/Importantus) with the help of Claude
//! (Anthropic AI) for the [laufzettel](https://github.com/hoppjan/laufzettel)
//! project; this copy carries it into mappa-mundi.

use anyhow::{Context, Result, bail};
use fast_hilbert::xy2h;
use std::io::Read;

/// Directory entry: a tile (run_length > 0) or a leaf pointer (run_length == 0).
#[derive(Debug, Clone, Copy)]
struct DirEntry {
    tile_id: u64,
    offset: u64,
    length: u32,
    run_length: u32,
}

impl DirEntry {
    fn is_leaf(&self) -> bool {
        self.run_length == 0
    }
}

/// Internal compression of the directories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    Unknown,
    None,
    Gzip,
    Brotli,
    Zstd,
}

impl Compression {
    fn from_u8(v: u8) -> Result<Self> {
        Ok(match v {
            0 => Self::Unknown,
            1 => Self::None,
            2 => Self::Gzip,
            3 => Self::Brotli,
            4 => Self::Zstd,
            other => bail!("unknown compression id {other} (PMTiles v3: 0-4)"),
        })
    }
}

/// Opened PMTiles file; data fully in memory.
pub struct PmtilesArchive {
    data: Vec<u8>,
    root_offset: u64,
    root_length: u64,
    /// Bases for relative offsets from directory entries.
    leaf_offset: u64,
    data_offset: u64,
    internal_compression: Compression,
    tile_compression: Compression,
    pub tile_type_mvt: bool,
    pub min_zoom: u8,
    pub max_zoom: u8,
}

const PYRAMID_SIZE: [u64; 32] = {
    let mut a = [0u64; 32];
    let mut z = 1;
    // a[0] = 0; a[z] = a[z-1] + 4^(z-1)
    while z < 32 {
        a[z] = a[z - 1] + pow4(z as u32 - 1);
        z += 1;
    }
    a
};

const fn pow4(e: u32) -> u64 {
    1u64 << (2 * e)
}

/// Tile ID per the PMTiles specification.
fn tile_id(z: u8, x: u32, y: u32) -> u64 {
    let h = xy2h(x as u64, y as u64, z) as u64;
    PYRAMID_SIZE[z as usize] + h
}

impl PmtilesArchive {
    /// Opens and validates the header.
    pub fn open(path: &std::path::Path) -> Result<Self> {
        let data = std::fs::read(path)
            .with_context(|| format!("could not read PMTiles extract {:?}", path))?;
        Self::from_bytes(data)
    }

    pub fn from_bytes(data: Vec<u8>) -> Result<Self> {
        if data.len() < 127 {
            bail!("not a valid PMTiles file (smaller than the 127-byte header)");
        }
        if &data[0..7] != b"PMTiles" {
            bail!("not a PMTiles v3 file (magic bytes missing)");
        }
        let version = data[7];
        if version != 3 {
            bail!("PMTiles version {version} not supported (expected: 3)");
        }
        let g = |o: usize| -> u64 { u64::from_le_bytes(data[o..o + 8].try_into().unwrap()) };
        let root_offset = g(8);
        let root_length = g(16);
        let leaf_offset = g(40);
        let data_offset = g(56);
        let internal_compression = Compression::from_u8(data[97])?;
        let tile_compression = Compression::from_u8(data[98])?;
        let tile_type = data[99];
        let min_zoom = data[100];
        let max_zoom = data[101];
        if tile_type != 1 {
            bail!(
                "PMTiles extract contains no vector tiles (tile type {}, expected: MVT=1). \
                 Please use a Protomaps/tilemaker vector extract.",
                tile_type
            );
        }
        Ok(Self {
            data,
            root_offset,
            root_length,
            leaf_offset,
            data_offset,
            internal_compression,
            tile_compression,
            tile_type_mvt: true,
            min_zoom,
            max_zoom,
        })
    }

    fn decompress(&self, bytes: &[u8], compression: Compression, what: &str) -> Result<Vec<u8>> {
        match compression {
            Compression::None | Compression::Unknown => Ok(bytes.to_vec()),
            Compression::Gzip => {
                let mut out = Vec::new();
                flate2::read::GzDecoder::new(bytes)
                    .read_to_end(&mut out)
                    .with_context(|| format!("{what}: gzip decompression failed"))?;
                Ok(out)
            }
            Compression::Zstd => {
                let mut out = Vec::new();
                let mut dec = ruzstd::decoding::StreamingDecoder::new(bytes)
                    .with_context(|| format!("{what}: zstd decoder failed"))?;
                dec.read_to_end(&mut out)
                    .with_context(|| format!("{what}: zstd decompression failed"))?;
                Ok(out)
            }
            Compression::Brotli => {
                let mut out = Vec::new();
                brotli_decompressor::BrotliDecompress(
                    &mut &bytes[..],
                    &mut std::io::Cursor::new(&mut out),
                )
                .map_err(|e| anyhow::anyhow!("{what}: brotli decompression failed: {e}"))?;
                Ok(out)
            }
        }
    }

    fn directory(&self, offset: u64, length: u64) -> Result<Vec<DirEntry>> {
        let off = offset as usize;
        let len = length as usize;
        if off + len > self.data.len() {
            bail!("PMTiles: directory lies outside the file");
        }
        let raw = self.decompress(
            &self.data[off..off + len],
            self.internal_compression,
            "PMTiles directory",
        )?;
        let mut r = VarintReader { buf: &raw, pos: 0 };
        let n = r.usize_varint("entry count")?;
        let mut entries = Vec::with_capacity(n);
        let mut tile_id = 0u64;
        for _ in 0..n {
            tile_id += r.u64_varint("tile ID delta")?;
            entries.push(DirEntry {
                tile_id,
                offset: 0,
                length: 0,
                run_length: 0,
            });
        }
        for e in &mut entries {
            e.run_length = r.u32_varint("run length")?;
        }
        for e in &mut entries {
            e.length = r.u32_varint("length")?;
        }
        let mut last: Option<DirEntry> = None;
        for e in &mut entries {
            let raw_off = r.u64_varint("offset")?;
            e.offset = match raw_off {
                0 => {
                    let prev = last.ok_or_else(|| {
                        anyhow::anyhow!("PMTiles: first directory offset must not be 0")
                    })?;
                    prev.offset + prev.length as u64
                }
                v => v - 1,
            };
            last = Some(*e);
        }
        Ok(entries)
    }

    /// Searches an entry in a directory (binary, as in the specification).
    fn find(entries: &[DirEntry], target: u64) -> Option<DirEntry> {
        let idx = match entries.binary_search_by(|e| e.tile_id.cmp(&target)) {
            Ok(i) => i,
            Err(next) => next.checked_sub(1)?,
        };
        let e = entries[idx];
        if e.is_leaf() || target - e.tile_id < e.run_length as u64 {
            Some(e)
        } else {
            None
        }
    }

    /// Returns the decompressed MVT for (z, x, y); None if not present.
    pub fn tile(&self, z: u8, x: u32, y: u32) -> Result<Option<Vec<u8>>> {
        let target = tile_id(z, x, y);
        let root = self.directory(self.root_offset, self.root_length)?;
        let mut entry = match Self::find(&root, target) {
            Some(e) => e,
            None => return Ok(None),
        };
        // Resolve leaf directories; leaf offsets are relative to the leaf
        // section (header.leaf_offset).
        let mut guard = 0;
        while entry.is_leaf() {
            guard += 1;
            if guard > 32 {
                bail!("PMTiles: too deeply nested leaf directories");
            }
            let leaf_off = self.leaf_offset + entry.offset;
            let leaf = self.directory(leaf_off, entry.length as u64)?;
            entry = match Self::find(&leaf, target) {
                Some(e) => e,
                None => return Ok(None),
            };
        }
        // Tile offsets are relative to the data section (header.data_offset).
        let off = (self.data_offset + entry.offset) as usize;
        let len = entry.length as usize;
        if off + len > self.data.len() {
            bail!("PMTiles: tile data lies outside the file");
        }
        let raw = &self.data[off..off + len];
        let tile = self.decompress(raw, self.tile_compression, "Tile")?;
        Ok(Some(tile))
    }
}

struct VarintReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> VarintReader<'a> {
    fn varint(&mut self, what: &str) -> Result<u64> {
        let mut result: u64 = 0;
        let mut shift = 0;
        loop {
            if self.pos >= self.buf.len() {
                bail!("PMTiles: unexpected end of data while reading {what}");
            }
            let b = self.buf[self.pos];
            self.pos += 1;
            let val = u64::from(b & 0x7f);
            if shift >= 64 || (shift == 63 && val > 1) {
                bail!("PMTiles: invalid varint at {what}");
            }
            result |= val << shift;
            if b & 0x80 == 0 {
                return Ok(result);
            }
            shift += 7;
        }
    }

    fn u64_varint(&mut self, what: &str) -> Result<u64> {
        self.varint(what)
    }

    fn u32_varint(&mut self, what: &str) -> Result<u32> {
        let v = self.varint(what)?;
        u32::try_from(v).with_context(|| format!("PMTiles: {what} exceeds u32"))
    }

    fn usize_varint(&mut self, what: &str) -> Result<usize> {
        let v = self.varint(what)?;
        usize::try_from(v).with_context(|| format!("PMTiles: {what} exceeds usize"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pyramid_sizes() {
        assert_eq!(PYRAMID_SIZE[0], 0);
        assert_eq!(PYRAMID_SIZE[1], 1);
        assert_eq!(PYRAMID_SIZE[2], 5);
        assert_eq!(PYRAMID_SIZE[3], 21);
        assert_eq!(PYRAMID_SIZE[14], 89_478_485);
    }

    #[test]
    fn tile_ids_match_pmtiles_ecosystem() {
        // Reference values: z=0 has exactly the tile (0,0) with ID 0.
        assert_eq!(tile_id(0, 0, 0), 0);
        // Known reference points from the official test dataset:
        // (z=3, x=4, y=6) => 57, (z=3, x=4, y=7) => 58.
        assert_eq!(tile_id(3, 4, 6), 57);
        assert_eq!(tile_id(3, 4, 7), 58);
    }

    #[test]
    fn rejects_non_pmtiles_bytes() {
        assert!(PmtilesArchive::from_bytes(vec![0; 200]).is_err());
        assert!(PmtilesArchive::from_bytes(vec![]).is_err());
    }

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
