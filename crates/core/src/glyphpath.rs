//! Text output as SVG paths (outline glyphs) — independent of installed
//! fonts and therefore fully deterministic.
//!
//! Font source: DejaVu Sans Mono (TTF, TrueType outlines). The font is
//! deflate-compressed at build time (`build.rs`) and decompressed once on
//! first use, keeping the binary small (see LICENSE-DejaVu / `fonts/LICENSE`).

use ab_glyph::{
    Font as _, FontArc, Glyph, GlyphId, OutlineCurve, PxScale, PxScaleFont, ScaleFont as _,
};
use flate2::read::DeflateDecoder;
use std::fmt::Write as _;
use std::io::Read as _;
use std::sync::OnceLock;

static REGULAR: OnceLock<FontArc> = OnceLock::new();

/// The bundled font, deflate-compressed by `build.rs`.
static REGULAR_TTF: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/DejaVuSansMono.ttf.deflate"));

fn load() -> &'static FontArc {
    REGULAR.get_or_init(|| {
        let mut raw = Vec::new();
        DeflateDecoder::new(REGULAR_TTF)
            .read_to_end(&mut raw)
            .expect("bundled font decompresses");
        FontArc::try_from_vec(raw).expect("bundled font parses")
    })
}

#[derive(Clone, Copy)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

/// Renders text as SVG path elements.
pub struct GlyphPaths {
    font: &'static FontArc,
    scaled: PxScaleFont<FontArc>,
    size: f64,
}

impl GlyphPaths {
    pub fn new(size: f64) -> Option<Self> {
        let font = load();
        let px = PxScale {
            x: size as f32,
            y: size as f32,
        };
        let scaled = PxScaleFont {
            font: font.clone(),
            scale: px,
        };
        Some(Self { font, scaled, size })
    }

    fn layout(&self, text: &str) -> Option<(Vec<Glyph>, f64)> {
        let mut glyphs = Vec::new();
        let mut caret = 0.0f32;
        let mut prev: Option<GlyphId> = None;
        for ch in text.chars() {
            let id = self.font.glyph_id(ch);
            let kern = prev.map(|p| self.scaled.kern(p, id)).unwrap_or(0.0);
            // Kerning applies before the glyph.
            caret += kern;
            let glyph = Glyph {
                id,
                scale: self.scaled.scale(),
                position: ab_glyph::point(caret, 0.0),
            };
            caret += self.scaled.h_advance(id);
            glyphs.push(glyph);
            prev = Some(id);
        }
        Some((glyphs, caret as f64))
    }

    /// Text width in SVG units.
    pub fn width(&self, text: &str) -> f64 {
        self.layout(text).map(|(_, w)| w).unwrap_or(0.0)
    }

    /// Produces SVG `<path>` elements. (x, y) is the baseline anchor point,
    /// `angle_deg` rotates counter-clockwise around it.
    pub fn render(
        &self,
        text: &str,
        x: f64,
        y: f64,
        anchor: Anchor,
        angle_deg: f64,
        fill: &str,
        halo: Option<&str>,
    ) -> Option<String> {
        let (glyphs, width) = self.layout(text)?;
        let x0 = match anchor {
            Anchor::Start => 0.0,
            Anchor::Middle => -width / 2.0,
            Anchor::End => -width,
        };
        // Optical centering: baseline slightly down.
        let baseline = self.size * 0.36;
        let sf = self.scaled.scale_factor();
        let mut d = String::new();
        for glyph in glyphs {
            // Skip glyphs without outline (e.g. spaces).
            let Some(outline) = self.font.outline(glyph.id) else {
                continue;
            };
            let gx = x0 + glyph.position.x as f64;
            let gy = baseline + glyph.position.y as f64;
            // Font units are y-up, SVG is y-down -> flip.
            let pt = |p: ab_glyph::Point| -> (f64, f64) {
                (
                    gx + p.x as f64 * sf.horizontal as f64,
                    gy - p.y as f64 * sf.vertical as f64,
                )
            };
            let mut open = false;
            let mut prev: Option<(f64, f64)> = None;
            for curve in &outline.curves {
                // A new contour starts where the previous segment did not
                // end; ab_glyph's outline is a flat list across all contours
                // of the glyph. Each contour becomes its own `M … Z` subpath,
                // so counters (holes) render correctly with the nonzero fill
                // rule.
                let (a, b) = match curve {
                    OutlineCurve::Line(a, b) => (*a, *b),
                    OutlineCurve::Quad(a, _, b) => (*a, *b),
                    OutlineCurve::Cubic(a, _, _, b) => (*a, *b),
                };
                let (ax, ay) = pt(a);
                let new_contour = !prev
                    .map(|(px, py)| (ax - px).abs() < 1e-6 && (ay - py).abs() < 1e-6)
                    .unwrap_or(false);
                if new_contour {
                    if open {
                        d.push_str("Z ");
                    }
                    let _ = write!(d, "M{ax:.2} {ay:.2} ");
                    open = true;
                }
                match curve {
                    OutlineCurve::Line(_, b) => {
                        let (bx, by) = pt(*b);
                        let _ = write!(d, "L{bx:.2} {by:.2} ");
                    }
                    OutlineCurve::Quad(_, c1, b) => {
                        let (cx, cy) = pt(*c1);
                        let (bx, by) = pt(*b);
                        let _ = write!(d, "Q{cx:.2} {cy:.2} {bx:.2} {by:.2} ");
                    }
                    OutlineCurve::Cubic(_, c1, c2, b) => {
                        let (c1x, c1y) = pt(*c1);
                        let (c2x, c2y) = pt(*c2);
                        let (bx, by) = pt(*b);
                        let _ =
                            write!(d, "C{c1x:.2} {c1y:.2} {c2x:.2} {c2y:.2} {bx:.2} {by:.2} ");
                    }
                }
                prev = Some(pt(b));
            }
            if open {
                d.push_str("Z ");
            }
        }
        if d.is_empty() {
            return None;
        }
        let mut out = String::new();
        if let Some(halo_color) = halo {
            let _ = writeln!(
                out,
                "<path d=\"{d}\" transform=\"translate({x:.2} {y:.2}) rotate({angle_deg:.2})\" fill=\"none\" stroke=\"{halo_color}\" stroke-width=\"1.7\" stroke-linejoin=\"round\" opacity=\"0.9\"/>"
            );
        }
        let _ = writeln!(
            out,
            "<path d=\"{d}\" transform=\"translate({x:.2} {y:.2}) rotate({angle_deg:.2})\" fill=\"{fill}\"/>"
        );
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_dejavu_and_renders() {
        let glyphs = GlyphPaths::new(7.0).expect("bundled font loads");
        let svg = glyphs
            .render("Test", 10.0, 10.0, Anchor::Middle, 0.0, "#000000", Some("#ffffff"))
            .expect("glyphs for ASCII");
        assert!(svg.contains("<path"), "path output");
        assert!(svg.contains("translate(10.00 10.00)"));
        assert!(glyphs.width("Test") > 0.0);
    }

    #[test]
    fn spaces_have_no_outline() {
        let glyphs = GlyphPaths::new(7.0).unwrap();
        assert!(glyphs.width(" ") > 0.0);
        assert!(glyphs.render(" ", 0.0, 0.0, Anchor::Start, 0.0, "#000", None).is_none());
    }
}
