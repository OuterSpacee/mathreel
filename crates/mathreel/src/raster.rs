//! Anti-aliased software rasterizer.
//!
//! Paths are flattened to line segments and accumulated as exact signed area per pixel
//! (the same idea as FreeType's smooth rasterizer), which gives smooth edges at any
//! slope. Strokes and dashes are converted to fill outlines with `tiny-skia-path`'s
//! stroker. The canvas stores premultiplied RGBA as `f32`.

use crate::color::Color;
use crate::geom::{Affine, Path, P};

#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Solid(Color),
    /// Linear gradient from `p0` to `p1` (in the item's local coordinates).
    Linear {
        p0: P,
        p1: P,
        stops: Vec<(f32, Color)>,
    },
    /// Radial gradient around `c` with radius `r` (local coordinates).
    Radial {
        c: P,
        r: f64,
        stops: Vec<(f32, Color)>,
    },
}

impl Paint {
    /// A representative colour (for colour changes and text descriptions).
    pub fn base_color(&self) -> Color {
        match self {
            Paint::Solid(c) => *c,
            Paint::Linear { stops, .. } | Paint::Radial { stops, .. } => stops.first().map(|s| s.1).unwrap_or(Color::TRANSPARENT),
        }
    }
    pub fn map_colors(&self, f: impl Fn(Color) -> Color) -> Paint {
        match self {
            Paint::Solid(c) => Paint::Solid(f(*c)),
            Paint::Linear { p0, p1, stops } => Paint::Linear { p0: *p0, p1: *p1, stops: stops.iter().map(|(t, c)| (*t, f(*c))).collect() },
            Paint::Radial { c, r, stops } => Paint::Radial { c: *c, r: *r, stops: stops.iter().map(|(t, col)| (*t, f(*col))).collect() },
        }
    }
    pub fn lerp(&self, o: &Paint, t: f32) -> Paint {
        match (self, o) {
            (Paint::Solid(a), Paint::Solid(b)) => Paint::Solid(a.lerp(*b, t)),
            _ => {
                if t < 0.5 {
                    self.clone()
                } else {
                    o.clone()
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    Miter,
    Round,
    Bevel,
}

/// Device-space stroke parameters.
#[derive(Clone, Debug)]
pub struct DevStroke {
    pub width: f32,
    pub cap: Cap,
    pub join: Join,
    pub dash: Option<(Vec<f32>, f32)>,
}

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    data: Vec<f32>,
    rast: Rasterizer,
}

impl Canvas {
    pub fn new(w: usize, h: usize, bg: Color) -> Canvas {
        let mut c = Canvas { w, h, data: vec![0.0; w * h * 4], rast: Rasterizer::new(w, h) };
        c.clear(bg);
        c
    }

    pub fn clear(&mut self, bg: Color) {
        let px = [bg.r * bg.a, bg.g * bg.a, bg.b * bg.a, bg.a];
        for chunk in self.data.chunks_exact_mut(4) {
            chunk.copy_from_slice(&px);
        }
    }

    /// Fill a device-space path (nonzero rule). `to_paint` maps device to paint space.
    pub fn fill(&mut self, path: &Path, paint: &Paint, to_paint: &Affine, opacity: f32) {
        if opacity <= 0.0 {
            return;
        }
        self.rast.add_path(path);
        self.composite(paint, to_paint, opacity);
    }

    pub fn stroke(&mut self, path: &Path, st: &DevStroke, paint: &Paint, to_paint: &Affine, opacity: f32) {
        if opacity <= 0.0 || st.width <= 0.0 || path.is_empty() {
            return;
        }
        let Some(sk) = to_skia(path) else { return };
        let sk = match &st.dash {
            Some((arr, off)) => {
                let Some(d) = tiny_skia_path::StrokeDash::new(arr.clone(), *off) else { return };
                match sk.dash(&d, 1.0) {
                    Some(p) => p,
                    None => return,
                }
            }
            None => sk,
        };
        let stroke = tiny_skia_path::Stroke {
            width: st.width,
            miter_limit: 4.0,
            line_cap: match st.cap {
                Cap::Butt => tiny_skia_path::LineCap::Butt,
                Cap::Round => tiny_skia_path::LineCap::Round,
                Cap::Square => tiny_skia_path::LineCap::Square,
            },
            line_join: match st.join {
                Join::Miter => tiny_skia_path::LineJoin::Miter,
                Join::Round => tiny_skia_path::LineJoin::Round,
                Join::Bevel => tiny_skia_path::LineJoin::Bevel,
            },
            dash: None,
        };
        let Some(outline) = sk.stroke(&stroke, 1.0) else { return };
        self.rast.add_skia_path(&outline);
        self.composite(paint, to_paint, opacity);
    }

    fn composite(&mut self, paint: &Paint, to_paint: &Affine, opacity: f32) {
        let w = self.w;
        let data = &mut self.data;
        match paint {
            Paint::Solid(c) => {
                let a = c.a * opacity;
                let src = [c.r * a, c.g * a, c.b * a, a];
                self.rast.sweep(|x, y, cov| {
                    let i = (y * w + x) * 4;
                    blend(&mut data[i..i + 4], &src, cov);
                });
            }
            Paint::Linear { p0, p1, stops } => {
                let d = *p1 - *p0;
                let dd = d.dot(d).max(1e-12);
                let lut = GradientLut::new(stops, opacity);
                let p0 = *p0;
                self.rast.sweep(|x, y, cov| {
                    let q = to_paint.apply(P { x: x as f64 + 0.5, y: y as f64 + 0.5 });
                    let t = ((q - p0).dot(d) / dd) as f32;
                    let src = lut.at(t);
                    let i = (y * w + x) * 4;
                    blend(&mut data[i..i + 4], &src, cov);
                });
            }
            Paint::Radial { c, r, stops } => {
                let lut = GradientLut::new(stops, opacity);
                let (c, r) = (*c, r.max(1e-9));
                self.rast.sweep(|x, y, cov| {
                    let q = to_paint.apply(P { x: x as f64 + 0.5, y: y as f64 + 0.5 });
                    let t = (q.dist(c) / r) as f32;
                    let src = lut.at(t);
                    let i = (y * w + x) * 4;
                    blend(&mut data[i..i + 4], &src, cov);
                });
            }
        }
    }

    /// Straight-alpha RGBA8 pixels.
    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.w * self.h * 4);
        for px in self.data.chunks_exact(4) {
            let a = px[3].clamp(0.0, 1.0);
            let un = |v: f32| -> u8 {
                let s = if a > 0.0 { (v / a).clamp(0.0, 1.0) } else { 0.0 };
                (s * 255.0 + 0.5) as u8
            };
            out.extend_from_slice(&[un(px[0]), un(px[1]), un(px[2]), (a * 255.0 + 0.5) as u8]);
        }
        out
    }
}

#[inline]
fn blend(dst: &mut [f32], src: &[f32; 4], cov: f32) {
    let sa = src[3] * cov;
    let k = 1.0 - sa;
    dst[0] = src[0] * cov + dst[0] * k;
    dst[1] = src[1] * cov + dst[1] * k;
    dst[2] = src[2] * cov + dst[2] * k;
    dst[3] = sa + dst[3] * k;
}

struct GradientLut {
    table: Vec<[f32; 4]>,
}

impl GradientLut {
    const N: usize = 256;
    fn new(stops: &[(f32, Color)], opacity: f32) -> GradientLut {
        let mut table = Vec::with_capacity(Self::N);
        for i in 0..Self::N {
            let t = i as f32 / (Self::N - 1) as f32;
            let c = sample_stops(stops, t);
            let a = c.a * opacity;
            table.push([c.r * a, c.g * a, c.b * a, a]);
        }
        GradientLut { table }
    }
    fn at(&self, t: f32) -> [f32; 4] {
        let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
        self.table[(t * (Self::N - 1) as f32 + 0.5) as usize]
    }
}

pub fn sample_stops(stops: &[(f32, Color)], t: f32) -> Color {
    if stops.is_empty() {
        return Color::TRANSPARENT;
    }
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if t <= t1 {
            let k = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 };
            return c0.lerp(c1, k);
        }
    }
    stops.last().unwrap().1
}

fn to_skia(path: &Path) -> Option<tiny_skia_path::Path> {
    let mut b = tiny_skia_path::PathBuilder::new();
    for s in &path.subs {
        if s.pts.is_empty() {
            continue;
        }
        b.move_to(s.pts[0].x as f32, s.pts[0].y as f32);
        if s.seg_count() == 0 {
            // A lone point: a zero-length line so round caps draw a dot.
            b.line_to(s.pts[0].x as f32, s.pts[0].y as f32);
        }
        for i in 0..s.seg_count() {
            let c = s.seg(i);
            let is_line = (c[1] - c[0]).cross(c[3] - c[0]).abs() < 1e-9 && (c[2] - c[0]).cross(c[3] - c[0]).abs() < 1e-9;
            if is_line {
                b.line_to(c[3].x as f32, c[3].y as f32);
            } else {
                b.cubic_to(c[1].x as f32, c[1].y as f32, c[2].x as f32, c[2].y as f32, c[3].x as f32, c[3].y as f32);
            }
        }
        if s.closed {
            b.close();
        }
    }
    b.finish()
}

/// Exact-area coverage accumulator.
struct Rasterizer {
    w: usize,
    h: usize,
    stride: usize,
    acc: Vec<f32>,
    row_min: Vec<i32>,
    row_max: Vec<i32>,
    ymin: i32,
    ymax: i32,
}

const TOL: f32 = 0.12;

impl Rasterizer {
    fn new(w: usize, h: usize) -> Rasterizer {
        let stride = w + 3;
        Rasterizer {
            w,
            h,
            stride,
            acc: vec![0.0; stride * h.max(1)],
            row_min: vec![i32::MAX; h.max(1)],
            row_max: vec![i32::MIN; h.max(1)],
            ymin: i32::MAX,
            ymax: i32::MIN,
        }
    }

    fn add_path(&mut self, path: &Path) {
        for s in &path.subs {
            if s.pts.len() < 2 {
                continue;
            }
            let mut last = (s.pts[0].x as f32, s.pts[0].y as f32);
            let first = last;
            for i in 0..s.seg_count() {
                let c = s.seg(i);
                let pts = [(c[0].x as f32, c[0].y as f32), (c[1].x as f32, c[1].y as f32), (c[2].x as f32, c[2].y as f32), (c[3].x as f32, c[3].y as f32)];
                last = self.cubic(pts, last);
            }
            // Fills are always implicitly closed.
            self.line(last, first);
        }
    }

    fn add_skia_path(&mut self, path: &tiny_skia_path::Path) {
        use tiny_skia_path::PathSegment as S;
        let mut start = (0.0f32, 0.0f32);
        let mut last = start;
        for seg in path.segments() {
            match seg {
                S::MoveTo(p) => {
                    if last != start {
                        self.line(last, start);
                    }
                    start = (p.x, p.y);
                    last = start;
                }
                S::LineTo(p) => {
                    self.line(last, (p.x, p.y));
                    last = (p.x, p.y);
                }
                S::QuadTo(c, p) => {
                    let (x0, y0) = last;
                    let c1 = (x0 + (c.x - x0) * 2.0 / 3.0, y0 + (c.y - y0) * 2.0 / 3.0);
                    let c2 = (p.x + (c.x - p.x) * 2.0 / 3.0, p.y + (c.y - p.y) * 2.0 / 3.0);
                    last = self.cubic([last, c1, c2, (p.x, p.y)], last);
                }
                S::CubicTo(c1, c2, p) => {
                    last = self.cubic([last, (c1.x, c1.y), (c2.x, c2.y), (p.x, p.y)], last);
                }
                S::Close => {
                    self.line(last, start);
                    last = start;
                }
            }
        }
        if last != start {
            self.line(last, start);
        }
    }

    fn cubic(&mut self, c: [(f32, f32); 4], from: (f32, f32)) -> (f32, f32) {
        let ddx = (c[0].0 - 2.0 * c[1].0 + c[2].0).abs().max((c[1].0 - 2.0 * c[2].0 + c[3].0).abs());
        let ddy = (c[0].1 - 2.0 * c[1].1 + c[2].1).abs().max((c[1].1 - 2.0 * c[2].1 + c[3].1).abs());
        let dd = (ddx * ddx + ddy * ddy).sqrt();
        let n = ((0.75 * dd / TOL).sqrt().ceil() as usize).clamp(1, 200);
        let mut prev = from;
        for k in 1..=n {
            let t = k as f32 / n as f32;
            let u = 1.0 - t;
            let (a, b, cc, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            let q = (a * c[0].0 + b * c[1].0 + cc * c[2].0 + d * c[3].0, a * c[0].1 + b * c[1].1 + cc * c[2].1 + d * c[3].1);
            self.line(prev, q);
            prev = q;
        }
        prev
    }

    /// Add a line, clipping it horizontally to [0, w] while preserving area.
    fn line(&mut self, a: (f32, f32), b: (f32, f32)) {
        if !(a.0.is_finite() && a.1.is_finite() && b.0.is_finite() && b.1.is_finite()) {
            return;
        }
        if (a.1 - b.1).abs() < 1e-7 {
            return;
        }
        let w = self.w as f32;
        let mut ts = [0.0f32, 1.0, 1.0, 1.0];
        let mut n = 1;
        for edge in [0.0, w] {
            if (a.0 < edge) != (b.0 < edge) {
                let t = (edge - a.0) / (b.0 - a.0);
                if t > 0.0 && t < 1.0 {
                    ts[n] = t;
                    n += 1;
                }
            }
        }
        ts[n] = 1.0;
        let mut seg_ts = [0.0f32; 4];
        seg_ts[..=n].copy_from_slice(&ts[..=n]);
        seg_ts[1..n].sort_by(|x, y| x.partial_cmp(y).unwrap());
        for i in 0..n {
            let (t0, t1) = (seg_ts[i], seg_ts[i + 1]);
            let p0 = (a.0 + (b.0 - a.0) * t0, a.1 + (b.1 - a.1) * t0);
            let p1 = (a.0 + (b.0 - a.0) * t1, a.1 + (b.1 - a.1) * t1);
            let mx = 0.5 * (p0.0 + p1.0);
            if mx < 0.0 {
                self.raw_line((0.0, p0.1), (0.0, p1.1));
            } else if mx > w {
                self.raw_line((w, p0.1), (w, p1.1));
            } else {
                self.raw_line((p0.0.clamp(0.0, w), p0.1), (p1.0.clamp(0.0, w), p1.1));
            }
        }
    }

    fn touch(&mut self, y: usize, x0: i32, x1: i32) {
        let yi = y as i32;
        if x0 < self.row_min[y] {
            self.row_min[y] = x0;
        }
        if x1 > self.row_max[y] {
            self.row_max[y] = x1;
        }
        if yi < self.ymin {
            self.ymin = yi;
        }
        if yi > self.ymax {
            self.ymax = yi;
        }
    }

    fn raw_line(&mut self, p0: (f32, f32), p1: (f32, f32)) {
        if (p0.1 - p1.1).abs() < 1e-7 {
            return;
        }
        let (dir, p0, p1) = if p0.1 < p1.1 { (1.0f32, p0, p1) } else { (-1.0f32, p1, p0) };
        let h = self.h as f32;
        if p1.1 <= 0.0 || p0.1 >= h {
            return;
        }
        let dxdy = (p1.0 - p0.0) / (p1.1 - p0.1);
        let mut x = p0.0;
        if p0.1 < 0.0 {
            x -= p0.1 * dxdy;
        }
        let y0 = p0.1.max(0.0) as usize;
        let y1 = (p1.1.ceil() as usize).min(self.h);
        for y in y0..y1 {
            let line = y * self.stride;
            let dy = ((y + 1) as f32).min(p1.1) - (y as f32).max(p0.1);
            let wmax = self.w as f32;
            let xnext = (x + dxdy * dy).clamp(0.0, wmax);
            x = x.clamp(0.0, wmax);
            let d = dy * dir;
            let (x0, x1) = if x < xnext { (x, xnext) } else { (xnext, x) };
            let x0f = x0.floor();
            let x0i = x0f as i32;
            let x1c = x1.ceil();
            let x1i = x1c as i32;
            if x1i <= x0i + 1 {
                let xm = 0.5 * (x + xnext) - x0f;
                let i = line + x0i as usize;
                self.acc[i] += d - d * xm;
                self.acc[i + 1] += d * xm;
                self.touch(y, x0i, x0i + 1);
            } else {
                let s = 1.0 / (x1 - x0);
                let x0r = x0 - x0f;
                let a0 = 0.5 * s * (1.0 - x0r) * (1.0 - x0r);
                let x1r = x1 - x1c + 1.0;
                let am = 0.5 * s * x1r * x1r;
                let i0 = line + x0i as usize;
                self.acc[i0] += d * a0;
                if x1i == x0i + 2 {
                    self.acc[i0 + 1] += d * (1.0 - a0 - am);
                } else {
                    let a1 = s * (1.5 - x0r);
                    self.acc[i0 + 1] += d * (a1 - a0);
                    for xi in x0i + 2..x1i - 1 {
                        self.acc[line + xi as usize] += d * s;
                    }
                    let a2 = a1 + (x1i - x0i - 3) as f32 * s;
                    self.acc[line + (x1i - 1) as usize] += d * (1.0 - a2 - am);
                }
                self.acc[line + x1i as usize] += d * am;
                self.touch(y, x0i, x1i);
            }
            x = xnext;
        }
    }

    /// Visit every pixel with non-zero coverage, then reset the accumulator.
    fn sweep(&mut self, mut f: impl FnMut(usize, usize, f32)) {
        if self.ymin > self.ymax {
            return;
        }
        for y in self.ymin as usize..=self.ymax as usize {
            let (lo, hi) = (self.row_min[y], self.row_max[y]);
            if lo > hi {
                continue;
            }
            let line = y * self.stride;
            let mut acc = 0.0f32;
            let lo = lo.max(0) as usize;
            let hi = (hi as usize).min(self.stride - 1);
            for x in lo..=hi {
                acc += self.acc[line + x];
                self.acc[line + x] = 0.0;
                if x < self.w {
                    let cov = acc.abs().min(1.0);
                    if cov > 1.0 / 1024.0 {
                        f(x, y, cov);
                    }
                }
            }
            // Interior spans that extend to the right edge (only possible for clipped shapes).
            if acc.abs() > 1.0 / 1024.0 {
                let cov = acc.abs().min(1.0);
                for x in hi + 1..self.w {
                    f(x, y, cov);
                }
            }
            self.row_min[y] = i32::MAX;
            self.row_max[y] = i32::MIN;
        }
        self.ymin = i32::MAX;
        self.ymax = i32::MIN;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{p, rect_path};

    #[test]
    fn half_pixel_square_has_half_coverage() {
        let mut c = Canvas::new(4, 4, Color::rgba(0.0, 0.0, 0.0, 1.0));
        let path = rect_path(p(1.0, 1.0), p(1.5, 2.0));
        c.fill(&path, &Paint::Solid(Color::rgba(1.0, 1.0, 1.0, 1.0)), &Affine::IDENTITY, 1.0);
        let px = c.to_rgba8();
        let i = (4 + 1) * 4;
        assert_eq!(px[i], 128);
        assert_eq!(px[i + 4], 0);
    }

    #[test]
    fn full_square_is_opaque_and_clipped() {
        let mut c = Canvas::new(8, 8, Color::rgba(0.0, 0.0, 0.0, 1.0));
        let path = rect_path(p(-5.0, -5.0), p(20.0, 3.0));
        c.fill(&path, &Paint::Solid(Color::rgba(1.0, 0.0, 0.0, 1.0)), &Affine::IDENTITY, 1.0);
        let px = c.to_rgba8();
        assert_eq!(&px[0..4], &[255, 0, 0, 255]);
        assert_eq!(&px[(2 * 8 + 7) * 4..(2 * 8 + 7) * 4 + 4], &[255, 0, 0, 255]);
        assert_eq!(&px[(3 * 8) * 4..(3 * 8) * 4 + 4], &[0, 0, 0, 255]);
    }

    #[test]
    fn stroke_draws_something() {
        let mut c = Canvas::new(20, 20, Color::rgba(0.0, 0.0, 0.0, 1.0));
        let path = crate::geom::polygon_path(&[p(2.0, 10.0), p(18.0, 10.0)], false);
        let st = DevStroke { width: 2.0, cap: Cap::Butt, join: Join::Miter, dash: None };
        c.stroke(&path, &st, &Paint::Solid(Color::rgba(1.0, 1.0, 1.0, 1.0)), &Affine::IDENTITY, 1.0);
        let px = c.to_rgba8();
        assert_eq!(px[(9 * 20 + 10) * 4], 255);
        assert_eq!(px[(12 * 20 + 10) * 4], 0);
    }
}
