//! Embedded fonts, glyph outlines and kerning.
//!
//! * `Math`: a subset of STIX Two Math (SIL Open Font License 1.1), used for TeX layout and
//!   for the serif text style. Renamed "Reel Math" inside the file: a modified version may
//!   not use the font's Reserved Font Name, and "STIX" is a trademark.
//! * `Sans` / `SansBold`: subsets of Inter Regular and SemiBold (SIL Open Font License 1.1).
//!
//! See `crates/mathreel/fonts/README.md` and the licence files next to the fonts.

use crate::geom::{p, Path, PathBuilder};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

static MATH_DATA: &[u8] = include_bytes!("../fonts/math.otf");
static SANS_DATA: &[u8] = include_bytes!("../fonts/inter-regular.ttf");
static SANS_BOLD_DATA: &[u8] = include_bytes!("../fonts/inter-semibold.ttf");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FontId {
    Math = 0,
    Sans = 1,
    SansBold = 2,
}

pub struct Font {
    pub id: FontId,
    pub face: Face<'static>,
    pub upem: f64,
    cache: Mutex<HashMap<u16, Arc<Path>>>,
    kern_cache: Mutex<HashMap<(u16, u16), f64>>,
}

static FONTS: OnceLock<[Font; 3]> = OnceLock::new();

fn load(id: FontId, data: &'static [u8]) -> Font {
    let face = Face::parse(data, 0).expect("embedded font is valid");
    let upem = face.units_per_em() as f64;
    Font { id, face, upem, cache: Mutex::new(HashMap::new()), kern_cache: Mutex::new(HashMap::new()) }
}

pub fn font(id: FontId) -> &'static Font {
    let fonts = FONTS.get_or_init(|| [load(FontId::Math, MATH_DATA), load(FontId::Sans, SANS_DATA), load(FontId::SansBold, SANS_BOLD_DATA)]);
    &fonts[id as usize]
}

/// Total size of the embedded font data in bytes.
pub fn embedded_bytes() -> usize {
    MATH_DATA.len() + SANS_DATA.len() + SANS_BOLD_DATA.len()
}

struct Builder {
    b: PathBuilder,
    scale: f64,
}

impl OutlineBuilder for Builder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.b.move_to(p(x as f64 * self.scale, y as f64 * self.scale));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.b.line_to(p(x as f64 * self.scale, y as f64 * self.scale));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let s = self.scale;
        self.b.quad_to(p(x1 as f64 * s, y1 as f64 * s), p(x as f64 * s, y as f64 * s));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let s = self.scale;
        self.b.cubic_to(p(x1 as f64 * s, y1 as f64 * s), p(x2 as f64 * s, y2 as f64 * s), p(x as f64 * s, y as f64 * s));
    }
    fn close(&mut self) {
        self.b.close();
    }
}

impl Font {
    /// Glyph outline in em units (1 em = 1.0), y up.
    pub fn outline(&self, gid: u16) -> Arc<Path> {
        if let Some(pth) = self.cache.lock().unwrap().get(&gid) {
            return Arc::clone(pth);
        }
        let mut b = Builder { b: PathBuilder::new(), scale: 1.0 / self.upem };
        let _ = self.face.outline_glyph(GlyphId(gid), &mut b);
        let path = Arc::new(b.b.finish());
        self.cache.lock().unwrap().insert(gid, Arc::clone(&path));
        path
    }

    pub fn glyph(&self, c: char) -> Option<u16> {
        self.face.glyph_index(c).map(|g| g.0)
    }

    /// Advance width in em.
    pub fn advance(&self, gid: u16) -> f64 {
        self.face.glyph_hor_advance(GlyphId(gid)).unwrap_or(0) as f64 / self.upem
    }

    /// Glyph ink bounds in em: (xmin, ymin, xmax, ymax).
    pub fn bounds(&self, gid: u16) -> (f64, f64, f64, f64) {
        match self.face.glyph_bounding_box(GlyphId(gid)) {
            Some(r) => (r.x_min as f64 / self.upem, r.y_min as f64 / self.upem, r.x_max as f64 / self.upem, r.y_max as f64 / self.upem),
            None => (0.0, 0.0, 0.0, 0.0),
        }
    }

    pub fn ascender(&self) -> f64 {
        self.face.ascender() as f64 / self.upem
    }
    pub fn descender(&self) -> f64 {
        self.face.descender() as f64 / self.upem
    }
    pub fn cap_height(&self) -> f64 {
        self.face.capital_height().map(|v| v as f64 / self.upem).unwrap_or(0.7)
    }
    pub fn x_height(&self) -> f64 {
        self.face.x_height().map(|v| v as f64 / self.upem).unwrap_or(0.5)
    }

    /// Pair kerning (em) from the GPOS 'kern' feature.
    pub fn kern(&self, left: u16, right: u16) -> f64 {
        if let Some(v) = self.kern_cache.lock().unwrap().get(&(left, right)) {
            return *v;
        }
        let v = self.kern_uncached(left, right) / self.upem;
        self.kern_cache.lock().unwrap().insert((left, right), v);
        v
    }

    fn kern_uncached(&self, left: u16, right: u16) -> f64 {
        use ttf_parser::gpos::{PairAdjustment, PositioningSubtable};
        let Some(gpos) = self.face.tables().gpos else { return 0.0 };
        let (l, r) = (GlyphId(left), GlyphId(right));
        for fi in 0..gpos.features.len() {
            let Some(feature) = gpos.features.get(fi) else { continue };
            if &feature.tag.to_bytes() != b"kern" {
                continue;
            }
            for li in feature.lookup_indices {
                let Some(lookup) = gpos.lookups.get(li) else { continue };
                for si in 0..lookup.subtables.len() {
                    let Some(PositioningSubtable::Pair(pair)) = lookup.subtables.get::<PositioningSubtable>(si) else {
                        continue;
                    };
                    match pair {
                        PairAdjustment::Format1 { coverage, sets } => {
                            if let Some(idx) = coverage.get(l) {
                                if let Some(set) = sets.get(idx) {
                                    if let Some((v1, _)) = set.get(r) {
                                        return v1.x_advance as f64;
                                    }
                                }
                            }
                        }
                        PairAdjustment::Format2 { coverage, classes, matrix } => {
                            if coverage.get(l).is_some() {
                                let c1 = classes.0.get(l);
                                let c2 = classes.1.get(r);
                                if let Some((v1, _)) = matrix.get((c1, c2)) {
                                    if v1.x_advance != 0 {
                                        return v1.x_advance as f64;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            break;
        }
        0.0
    }
}

/// Unique key for a glyph, used to match parts between equations.
pub fn glyph_key(f: FontId, gid: u16) -> u64 {
    ((f as u64 + 1) << 32) | gid as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fonts_load_and_have_glyphs() {
        let m = font(FontId::Math);
        assert!(m.face.tables().math.is_some());
        let g = m.glyph('\u{1D44E}').unwrap(); // math italic a
        assert!(!m.outline(g).is_empty());
        let s = font(FontId::Sans);
        let a = s.glyph('A').unwrap();
        let v = s.glyph('V').unwrap();
        assert!(s.kern(a, v) < 0.0, "Inter kerns AV");
        assert!(font(FontId::SansBold).glyph('Z').is_some());
    }
}
