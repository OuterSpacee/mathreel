//! GIF encoding with a global palette built for vector graphics.
//!
//! The palette keeps the most common colours (background, solid fills, text) exactly and
//! spends the remaining entries on anti-aliased edge colours using median cut. Frames
//! after the first store only the changed rectangle, with unchanged pixels transparent,
//! which keeps files small. No dithering, so flat areas stay clean.

use std::borrow::Cow;
use std::collections::HashMap;

const TRANSPARENT: u8 = 255;
const MAX_COLORS: usize = 255;

pub struct Palette {
    pub colors: Vec<[u8; 3]>,
    cache: HashMap<u32, u8>,
    /// The last lookup; most pixels repeat their left neighbour.
    last: (u32, u8),
}

/// Colours this close to the background (weighted squared distance) are drawn as the
/// background. They are invisible faint edge fringes, and snapping them keeps runs of
/// background pixels unbroken, which compresses much better.
const SNAP: i64 = 120;

fn dist(c: [u8; 3], r: u8, g: u8, b: u8) -> i64 {
    let dr = c[0] as i64 - r as i64;
    let dg = c[1] as i64 - g as i64;
    let db = c[2] as i64 - b as i64;
    3 * dr * dr + 4 * dg * dg + 2 * db * db
}

impl Palette {
    /// Build a palette from sample frames (straight RGBA8).
    pub fn build(samples: &[&[u8]]) -> Palette {
        let mut hist: HashMap<u32, u32> = HashMap::new();
        let mut total = 0u64;
        for f in samples {
            for px in f.chunks_exact(4) {
                let key = (px[0] as u32) << 16 | (px[1] as u32) << 8 | px[2] as u32;
                *hist.entry(key).or_insert(0) += 1;
                total += 1;
            }
        }
        let mut entries: Vec<(u32, u32)> = hist.into_iter().collect();
        // Deterministic order regardless of hash map iteration.
        entries.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let split = |k: u32| [(k >> 16) as u8, (k >> 8) as u8, k as u8];
        if let Some(&(bg, _)) = entries.first() {
            let bgc = split(bg);
            let first = entries[0];
            entries.retain(|e| e.0 == bg || dist(bgc, (e.0 >> 16) as u8, (e.0 >> 8) as u8, e.0 as u8) > SNAP);
            debug_assert!(entries[0] == first);
        }
        let mut colors: Vec<[u8; 3]> = Vec::new();
        if entries.len() <= MAX_COLORS {
            colors = entries.iter().map(|e| split(e.0)).collect();
        } else {
            // Exact entries for dominant colours.
            let threshold = (total / 400).max(1) as u32;
            let exact: Vec<(u32, u32)> = entries.iter().take(48).filter(|e| e.1 >= threshold).cloned().collect();
            for e in &exact {
                colors.push(split(e.0));
            }
            let rest: Vec<([u8; 3], f64)> = entries[exact.len()..].iter().map(|e| (split(e.0), 1.0 + libm::log(e.1 as f64))).collect();
            colors.extend(median_cut(rest, MAX_COLORS - colors.len()));
        }
        if colors.is_empty() {
            colors.push([0, 0, 0]);
        }
        let last = (u32::MAX, 0);
        Palette { colors, cache: HashMap::new(), last }
    }

    pub fn index(&mut self, r: u8, g: u8, b: u8) -> u8 {
        let key = (r as u32) << 16 | (g as u32) << 8 | b as u32;
        if key == self.last.0 {
            return self.last.1;
        }
        let i = self.lookup(key, r, g, b);
        self.last = (key, i);
        i
    }

    fn lookup(&mut self, key: u32, r: u8, g: u8, b: u8) -> u8 {
        if let Some(i) = self.cache.get(&key) {
            return *i;
        }
        let mut best = 0usize;
        let mut best_d = i64::MAX;
        if dist(self.colors[0], r, g, b) <= SNAP {
            self.cache.insert(key, 0);
            return 0;
        }
        for (i, c) in self.colors.iter().enumerate() {
            let d = dist(*c, r, g, b);
            if d < best_d {
                best_d = d;
                best = i;
                if d == 0 {
                    break;
                }
            }
        }
        self.cache.insert(key, best as u8);
        best as u8
    }
}

fn median_cut(mut pts: Vec<([u8; 3], f64)>, n: usize) -> Vec<[u8; 3]> {
    if n == 0 || pts.is_empty() {
        return Vec::new();
    }
    struct BoxC {
        lo: usize,
        hi: usize,
    }
    let mut boxes = vec![BoxC { lo: 0, hi: pts.len() }];
    let range = |p: &[([u8; 3], f64)]| -> (usize, u8, f64) {
        let mut mn = [255u8; 3];
        let mut mx = [0u8; 3];
        let mut w = 0.0;
        for (c, wt) in p {
            for k in 0..3 {
                mn[k] = mn[k].min(c[k]);
                mx[k] = mx[k].max(c[k]);
            }
            w += wt;
        }
        let spans = [mx[0] - mn[0], mx[1] - mn[1], mx[2] - mn[2]];
        let axis = (0..3).max_by_key(|&k| (spans[k], 3 - k)).unwrap();
        (axis, spans[axis], w)
    };
    while boxes.len() < n {
        // split the box with the largest (span * weight)
        let mut best = None;
        let mut best_score = 0.0;
        for (i, b) in boxes.iter().enumerate() {
            if b.hi - b.lo < 2 {
                continue;
            }
            let (_, span, w) = range(&pts[b.lo..b.hi]);
            let score = span as f64 * w.sqrt();
            if span > 0 && score > best_score {
                best_score = score;
                best = Some(i);
            }
        }
        let Some(i) = best else { break };
        let (lo, hi) = (boxes[i].lo, boxes[i].hi);
        let (axis, _, w) = range(&pts[lo..hi]);
        pts[lo..hi].sort_by(|a, b| a.0[axis].cmp(&b.0[axis]).then(a.0.cmp(&b.0)));
        // weighted median
        let mut acc = 0.0;
        let mut cut = lo + 1;
        for (j, p) in pts[lo..hi].iter().enumerate() {
            acc += p.1;
            if acc >= w / 2.0 {
                cut = (lo + j + 1).clamp(lo + 1, hi - 1);
                break;
            }
        }
        boxes[i].hi = cut;
        boxes.push(BoxC { lo: cut, hi });
    }
    boxes
        .iter()
        .map(|b| {
            let mut s = [0.0f64; 3];
            let mut w = 0.0;
            for (c, wt) in &pts[b.lo..b.hi] {
                for k in 0..3 {
                    s[k] += c[k] as f64 * wt;
                }
                w += wt;
            }
            [(s[0] / w).round() as u8, (s[1] / w).round() as u8, (s[2] / w).round() as u8]
        })
        .collect()
}

/// LZW data for a frame, with the minimum code size first, as the GIF block wants it.
fn lzw(data: &[u8]) -> Vec<u8> {
    let mut out = vec![8u8];
    let mut enc = weezl::encode::Encoder::new(weezl::BitOrder::Lsb, 8);
    let r = enc.into_vec(&mut out).encode_all(data);
    r.status.expect("lzw encoding into memory");
    out
}

pub struct GifWriter {
    enc: ::gif::Encoder<Vec<u8>>,
    palette: Palette,
    prev: Option<Vec<u8>>,
    w: usize,
    h: usize,
    fps: f64,
    frame: u64,
    /// The last frame, held back so that following identical frames only extend its delay.
    pending: Option<::gif::Frame<'static>>,
}

impl GifWriter {
    pub fn new(w: u32, h: u32, palette: Palette, fps: f64) -> GifWriter {
        let mut flat: Vec<u8> = palette.colors.iter().flatten().cloned().collect();
        while flat.len() < 256 * 3 {
            flat.push(0);
        }
        let mut enc = ::gif::Encoder::new(Vec::new(), w as u16, h as u16, &flat).expect("gif header");
        enc.set_repeat(::gif::Repeat::Infinite).expect("gif repeat");
        GifWriter { enc, palette, prev: None, w: w as usize, h: h as usize, fps, frame: 0, pending: None }
    }

    fn delay(&self, i: u64) -> u16 {
        let at = |k: u64| (k as f64 * 100.0 / self.fps).round() as i64;
        (at(i + 1) - at(i)).max(1) as u16
    }

    pub fn add(&mut self, rgba: &[u8]) {
        let (w, h) = (self.w, self.h);
        let mut idx = Vec::with_capacity(w * h);
        for px in rgba.chunks_exact(4) {
            idx.push(self.palette.index(px[0], px[1], px[2]));
        }
        let delay = self.delay(self.frame);
        self.frame += 1;
        let changed = match &self.prev {
            None => Some((0, 0, w, h)),
            Some(prev) => super::changed_rect(prev, &idx, w, h, 1),
        };
        let Some((x0, y0, x1, y1)) = changed else {
            // identical to the previous frame: show that one longer
            if let Some(p) = &mut self.pending {
                if p.delay as u32 + delay as u32 <= u16::MAX as u32 {
                    p.delay += delay;
                    return;
                }
            }
            self.flush();
            self.pending = Some(::gif::Frame {
                width: 1,
                height: 1,
                buffer: Cow::Owned(lzw(&[TRANSPARENT])),
                transparent: Some(TRANSPARENT),
                delay,
                dispose: ::gif::DisposalMethod::Keep,
                ..::gif::Frame::default()
            });
            return;
        };
        let frame = match &self.prev {
            None => ::gif::Frame {
                width: w as u16,
                height: h as u16,
                buffer: Cow::Owned(lzw(&idx)),
                delay,
                dispose: ::gif::DisposalMethod::Keep,
                ..::gif::Frame::default()
            },
            Some(prev) => {
                // Two candidates for the changed rectangle: unchanged pixels made transparent
                // (best when little moves) or the plain pixels (best when everything moves).
                // Keep whichever compresses smaller.
                let n = (x1 - x0) * (y1 - y0);
                let mut masked = Vec::with_capacity(n);
                let mut plain = Vec::with_capacity(n);
                for y in y0..y1 {
                    for x in x0..x1 {
                        let i = y * w + x;
                        masked.push(if prev[i] == idx[i] { TRANSPARENT } else { idx[i] });
                        plain.push(idx[i]);
                    }
                }
                let masked = lzw(&masked);
                let buf = if n > 4096 {
                    let plain = lzw(&plain);
                    if plain.len() < masked.len() {
                        plain
                    } else {
                        masked
                    }
                } else {
                    masked
                };
                ::gif::Frame {
                    left: x0 as u16,
                    top: y0 as u16,
                    width: (x1 - x0) as u16,
                    height: (y1 - y0) as u16,
                    buffer: Cow::Owned(buf),
                    transparent: Some(TRANSPARENT),
                    delay,
                    dispose: ::gif::DisposalMethod::Keep,
                    ..::gif::Frame::default()
                }
            }
        };
        self.flush();
        self.pending = Some(frame);
        self.prev = Some(idx);
    }

    fn flush(&mut self) {
        if let Some(f) = self.pending.take() {
            self.enc.write_lzw_pre_encoded_frame(&f).expect("gif frame");
        }
    }

    pub fn finish(mut self) -> Vec<u8> {
        self.flush();
        self.enc.into_inner().expect("gif finish")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_colors_survive() {
        let mut f = vec![0u8; 64 * 64 * 4];
        for (i, px) in f.chunks_exact_mut(4).enumerate() {
            let v = (i % 997) as u8;
            px.copy_from_slice(&[v, v.wrapping_mul(3), 255 - v, 255]);
        }
        // a dominant colour
        for px in f.chunks_exact_mut(4).take(2000) {
            px.copy_from_slice(&[15, 17, 21, 255]);
        }
        let mut pal = Palette::build(&[&f]);
        assert!(pal.colors.len() <= 255);
        let i = pal.index(15, 17, 21);
        assert_eq!(pal.colors[i as usize], [15, 17, 21]);
        let mut wtr = GifWriter::new(64, 64, pal, 30.0);
        wtr.add(&f);
        wtr.add(&f);
        let bytes = wtr.finish();
        assert_eq!(&bytes[..6], b"GIF89a");
    }
}
