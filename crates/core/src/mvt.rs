//! Minimal Mapbox Vector Tile decoder (protobuf, hand-rolled, no codegen).
//!
//! Credits: the original implementation was written by
//! [Importantus](https://github.com/Importantus) with the help of Claude
//! (Anthropic AI) for the [laufzettel](https://github.com/hoppjan/laufzettel)
//! project; this copy carries it into mappa-mundi.

use anyhow::{Result, bail};

/// Attribute value of a feature.
#[derive(Debug, Clone, PartialEq)]
pub enum MvtValue {
    Str(String),
    F32(f32),
    F64(f64),
    Int(i64),
    Uint(u64),
    Sint(i64),
    Bool(bool),
}

impl MvtValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            MvtValue::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            MvtValue::F32(v) => Some(*v as f64),
            MvtValue::F64(v) => Some(*v),
            MvtValue::Int(v) => Some(*v as f64),
            MvtValue::Uint(v) => Some(*v as f64),
            MvtValue::Sint(v) => Some(*v as f64),
            MvtValue::Bool(v) => Some(if *v { 1.0 } else { 0.0 }),
            MvtValue::Str(_) => None,
        }
    }
}

/// Geometry in tile coordinates (0..extent).
#[derive(Debug, Clone)]
pub enum MvtGeom {
    Point(Vec<(f64, f64)>),
    Line(Vec<Vec<(f64, f64)>>),
    Polygon(Vec<Vec<(f64, f64)>>),
}

#[derive(Debug, Clone)]
pub struct MvtFeature {
    pub geom: MvtGeom,
    /// Attributes (keys x values per tags).
    pub props: Vec<(String, MvtValue)>,
}

#[derive(Debug, Clone)]
pub struct MvtLayer {
    pub name: String,
    pub extent: f64,
    pub features: Vec<MvtFeature>,
}

pub fn decode(bytes: &[u8]) -> Result<Vec<MvtLayer>> {
    let mut layers = Vec::new();
    let mut p = Pb { buf: bytes, pos: 0 };
    while let Some((field, wire)) = p.tag()? {
        if field == 3 && wire == 2 {
            let msg = p.bytes()?;
            layers.push(decode_layer(msg)?);
        } else {
            p.skip(wire)?;
        }
    }
    Ok(layers)
}

fn decode_layer(bytes: &[u8]) -> Result<MvtLayer> {
    let mut name = String::new();
    let mut extent = 4096f64;
    let mut feature_msgs: Vec<&[u8]> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    let mut values: Vec<MvtValue> = Vec::new();

    let mut p = Pb { buf: bytes, pos: 0 };
    while let Some((field, wire)) = p.tag()? {
        match (field, wire) {
            (1, 2) => name = String::from_utf8_lossy(p.bytes()?).into_owned(),
            (2, 2) => feature_msgs.push(p.bytes()?),
            (3, 2) => keys.push(String::from_utf8_lossy(p.bytes()?).into_owned()),
            (4, 2) => values.push(decode_value(p.bytes()?)?),
            (5, 0) => extent = p.varint()? as f64,
            _ => p.skip(wire)?,
        }
    }

    let mut features = Vec::with_capacity(feature_msgs.len());
    for msg in feature_msgs {
        let mut geom_type = 0u64;
        let mut tags_raw: Vec<u64> = Vec::new();
        let mut geometry: Vec<u64> = Vec::new();
        let mut p = Pb { buf: msg, pos: 0 };
        while let Some((field, wire)) = p.tag()? {
            match (field, wire) {
                (2, 2) => {
                    // packed varints
                    let packed = p.bytes()?;
                    let mut q = Pb {
                        buf: packed,
                        pos: 0,
                    };
                    while q.pos < q.buf.len() {
                        tags_raw.push(q.varint()?);
                    }
                }
                (3, 0) => geom_type = p.varint()?,
                (4, 2) => {
                    let packed = p.bytes()?;
                    let mut q = Pb {
                        buf: packed,
                        pos: 0,
                    };
                    while q.pos < q.buf.len() {
                        geometry.push(q.varint()?);
                    }
                }
                _ => p.skip(wire)?,
            }
        }
        if tags_raw.len() % 2 != 0 {
            bail!("MVT feature: odd number of tag indices");
        }
        let mut props = Vec::with_capacity(tags_raw.len() / 2);
        for pair in tags_raw.chunks(2) {
            let k = keys
                .get(pair[0] as usize)
                .map(|s| s.as_str())
                .ok_or_else(|| anyhow::anyhow!("MVT feature: invalid key index"))?;
            let v = values
                .get(pair[1] as usize)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("MVT feature: invalid value index"))?;
            props.push((k.to_string(), v));
        }
        let geom = decode_geometry(geom_type, &geometry)?;
        features.push(MvtFeature { geom, props });
    }
    Ok(MvtLayer {
        name,
        extent,
        features,
    })
}

fn decode_value(bytes: &[u8]) -> Result<MvtValue> {
    let mut p = Pb { buf: bytes, pos: 0 };
    while let Some((field, wire)) = p.tag()? {
        let v = match (field, wire) {
            (1, 2) => MvtValue::Str(String::from_utf8_lossy(p.bytes()?).into_owned()),
            (2, 5) => MvtValue::F32(f32::from_le_bytes(p.fixed32()?.to_le_bytes())),
            (3, 1) => MvtValue::F64(f64::from_le_bytes(p.fixed64()?.to_le_bytes())),
            (4, 0) => MvtValue::Int(p.varint()? as i64),
            (5, 0) => MvtValue::Uint(p.varint()?),
            (6, 0) => MvtValue::Sint(zigzag(p.varint()?)),
            (7, 0) => MvtValue::Bool(p.varint()? != 0),
            _ => {
                p.skip(wire)?;
                continue;
            }
        };
        return Ok(v);
    }
    bail!("MVT value: empty value")
}

fn zigzag(v: u64) -> i64 {
    ((v >> 1) as i64) ^ (-((v & 1) as i64))
}

/// Decodes the command stream into absolute tile coordinates.
fn decode_geometry(geom_type: u64, cmds: &[u64]) -> Result<MvtGeom> {
    match geom_type {
        1 => {
            // Points: only MoveTo commands.
            let mut pts = Vec::new();
            let (mut x, mut y) = (0i64, 0i64);
            let mut i = 0;
            while i < cmds.len() {
                let cmd = cmds[i];
                i += 1;
                let id = cmd & 0x7;
                let count = (cmd >> 3) as usize;
                if id != 1 {
                    bail!("MVT point: unexpected command {id}");
                }
                for _ in 0..count {
                    if i + 2 > cmds.len() {
                        bail!("MVT point: missing coordinates");
                    }
                    x += zigzag(cmds[i]);
                    y += zigzag(cmds[i + 1]);
                    i += 2;
                    pts.push((x as f64, y as f64));
                }
            }
            Ok(MvtGeom::Point(pts))
        }
        2 | 3 => {
            // Lines/polygons: MoveTo starts a subpath, LineTo extends it,
            // ClosePath closes the ring.
            let mut paths: Vec<Vec<(f64, f64)>> = Vec::new();
            let mut cur: Vec<(f64, f64)> = Vec::new();
            let mut has_cur = false;
            let (mut x, mut y) = (0i64, 0i64);
            let mut i = 0;
            while i < cmds.len() {
                let cmd = cmds[i];
                i += 1;
                let id = cmd & 0x7;
                let count = (cmd >> 3) as usize;
                match id {
                    1 => {
                        if has_cur && !cur.is_empty() {
                            paths.push(std::mem::take(&mut cur));
                        }
                        for _ in 0..count {
                            if i + 2 > cmds.len() {
                                bail!("MVT geometry: missing coordinates");
                            }
                            x += zigzag(cmds[i]);
                            y += zigzag(cmds[i + 1]);
                            i += 2;
                            cur = vec![(x as f64, y as f64)];
                            has_cur = true;
                        }
                    }
                    2 => {
                        for _ in 0..count {
                            if i + 2 > cmds.len() {
                                bail!("MVT geometry: missing coordinates");
                            }
                            x += zigzag(cmds[i]);
                            y += zigzag(cmds[i + 1]);
                            i += 2;
                            if !has_cur {
                                cur = vec![];
                                has_cur = true;
                            }
                            cur.push((x as f64, y as f64));
                        }
                    }
                    7 => {
                        // ClosePath takes no parameter count seriously: the
                        // spec encodes 1, some encoders 0.
                        if has_cur {
                            if let Some(&first) = cur.first() {
                                let last = *cur.last().unwrap();
                                if first != last {
                                    cur.push(first);
                                }
                            }
                            paths.push(std::mem::take(&mut cur));
                            has_cur = false;
                        }
                    }
                    other => bail!("MVT geometry: unknown command {other}"),
                }
            }
            if has_cur && !cur.is_empty() {
                paths.push(cur);
            }
            if geom_type == 2 {
                Ok(MvtGeom::Line(paths))
            } else {
                Ok(MvtGeom::Polygon(paths))
            }
        }
        _ => bail!("MVT feature: unknown geometry type {geom_type}"),
    }
}

/// Minimal protobuf reader.
struct Pb<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Pb<'a> {
    fn tag(&mut self) -> Result<Option<(u64, u8)>> {
        if self.pos >= self.buf.len() {
            return Ok(None);
        }
        let key = self.varint()?;
        let field = key >> 3;
        let wire = (key & 0x7) as u8;
        if field == 0 {
            bail!("MVT: field number 0 is invalid");
        }
        Ok(Some((field, wire)))
    }

    fn varint(&mut self) -> Result<u64> {
        let mut result: u64 = 0;
        let mut shift = 0;
        loop {
            if self.pos >= self.buf.len() {
                bail!("MVT: unexpected end of data");
            }
            let b = self.buf[self.pos];
            self.pos += 1;
            let val = u64::from(b & 0x7f);
            if shift >= 64 || (shift == 63 && val > 1) {
                bail!("MVT: invalid varint");
            }
            result |= val << shift;
            if b & 0x80 == 0 {
                return Ok(result);
            }
            shift += 7;
        }
    }

    fn bytes(&mut self) -> Result<&'a [u8]> {
        let len = self.varint()? as usize;
        if self.pos + len > self.buf.len() {
            bail!("MVT: length-delimited field extends past the end of the data");
        }
        let s = &self.buf[self.pos..self.pos + len];
        self.pos += len;
        Ok(s)
    }

    fn fixed32(&mut self) -> Result<u32> {
        if self.pos + 4 > self.buf.len() {
            bail!("MVT: fixed32 past end of data");
        }
        let v = u32::from_le_bytes(self.buf[self.pos..self.pos + 4].try_into().unwrap());
        self.pos += 4;
        Ok(v)
    }

    fn fixed64(&mut self) -> Result<u64> {
        if self.pos + 8 > self.buf.len() {
            bail!("MVT: fixed64 past end of data");
        }
        let v = u64::from_le_bytes(self.buf[self.pos..self.pos + 8].try_into().unwrap());
        self.pos += 8;
        Ok(v)
    }

    fn skip(&mut self, wire: u8) -> Result<()> {
        match wire {
            0 => {
                self.varint()?;
            }
            1 => {
                self.fixed64()?;
            }
            2 => {
                self.bytes()?;
            }
            5 => {
                self.fixed32()?;
            }
            other => bail!("MVT: unknown wire type {other}"),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Hand-built MVT: layer "test" with a line (MoveTo + LineTo).
    fn varint(v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        let mut v = v;
        loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                return out;
            }
            out.push(b | 0x80);
        }
    }

    fn field_varint(num: u64, v: u64) -> Vec<u8> {
        let mut out = varint((num << 3) | 0);
        out.extend_from_slice(&varint(v));
        out
    }

    fn field_bytes(num: u64, payload: &[u8]) -> Vec<u8> {
        let mut out = varint((num << 3) | 2);
        out.extend_from_slice(&varint(payload.len() as u64));
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn decode_handmade_line() {
        // Layer name="roads", extent 4096, feature: line with
        // MoveTo(0,0), LineTo(100, 100).
        let mut feature = Vec::new();
        // type = 2 (LINESTRING), field 3 varint
        feature.extend_from_slice(&field_varint(3, 2));
        // geometry: MoveTo(1 point): cmd = (1 count) | id 1 => 9, then dx=0 dy=0
        // LineTo(1 point): cmd = (1 << 3) | 2 => 10, dx=100 dy=100
        let mut geom = Vec::new();
        geom.extend_from_slice(&varint(9));
        geom.extend_from_slice(&varint(zigzag_encode(0)));
        geom.extend_from_slice(&varint(zigzag_encode(0)));
        geom.extend_from_slice(&varint(10));
        geom.extend_from_slice(&varint(zigzag_encode(100)));
        geom.extend_from_slice(&varint(zigzag_encode(100)));
        feature.extend_from_slice(&field_bytes(4, &geom));
        // tags: key 0 -> value 0 ("name" -> "Hauptstraße")
        let mut tags = Vec::new();
        tags.extend_from_slice(&varint(0));
        tags.extend_from_slice(&varint(0));
        feature.extend_from_slice(&field_bytes(2, &tags));

        let mut layer = Vec::new();
        layer.extend_from_slice(&field_bytes(1, b"roads"));
        layer.extend_from_slice(&field_bytes(2, &feature));
        layer.extend_from_slice(&field_bytes(3, b"name"));
        layer.extend_from_slice(&field_bytes(4, &field_bytes(1, "Hauptstraße".as_bytes())));
        layer.extend_from_slice(&field_varint(5, 4096));

        let mut tile = Vec::new();
        tile.extend_from_slice(&field_bytes(3, &layer));

        let layers = decode(&tile).unwrap();
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].name, "roads");
        assert_eq!(layers[0].extent, 4096.0);
        assert_eq!(layers[0].features.len(), 1);
        let MvtGeom::Line(paths) = &layers[0].features[0].geom else {
            panic!("line expected");
        };
        assert_eq!(paths, &vec![vec![(0.0, 0.0), (100.0, 100.0)]]);
        assert_eq!(
            layers[0].features[0].props[0].1.as_str(),
            Some("Hauptstraße")
        );
    }

    fn zigzag_encode(v: i64) -> u64 {
        ((v << 1) ^ (v >> 63)) as u64
    }

    #[test]
    fn decode_polygon_closepath_count_one() {
        // Polygon ring: MoveTo(0,0), LineTo(10,0)/(0,10), ClosePath with
        // count = 1 (spec-compliant, command integer 15).
        let mut feature = Vec::new();
        feature.extend_from_slice(&field_varint(3, 3));
        let mut geom = Vec::new();
        geom.extend_from_slice(&varint(9));
        geom.extend_from_slice(&varint(zigzag_encode(0)));
        geom.extend_from_slice(&varint(zigzag_encode(0)));
        geom.extend_from_slice(&varint((2 << 3) | 2));
        geom.extend_from_slice(&varint(zigzag_encode(10)));
        geom.extend_from_slice(&varint(zigzag_encode(0)));
        geom.extend_from_slice(&varint(zigzag_encode(-10)));
        geom.extend_from_slice(&varint(zigzag_encode(10)));
        geom.extend_from_slice(&varint((1 << 3) | 7)); // ClosePath, count = 1
        feature.extend_from_slice(&field_bytes(4, &geom));

        let mut layer = Vec::new();
        layer.extend_from_slice(&field_bytes(1, b"water"));
        layer.extend_from_slice(&field_bytes(2, &feature));
        layer.extend_from_slice(&field_varint(5, 4096));

        let mut tile = Vec::new();
        tile.extend_from_slice(&field_bytes(3, &layer));

        let layers = decode(&tile).unwrap();
        let MvtGeom::Polygon(paths) = &layers[0].features[0].geom else {
            panic!("polygon expected");
        };
        assert_eq!(
            paths,
            &vec![vec![(0.0, 0.0), (10.0, 0.0), (0.0, 10.0), (0.0, 0.0)]]
        );
    }
}
