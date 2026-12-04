//! 2D geometry: points, affine transforms, bounding boxes and cubic Bezier paths.
//!
//! Every path is stored as a list of sub-paths made only of cubic segments. Lines and
//! arcs are converted on construction. Using a single segment type keeps morphing,
//! partial drawing and SVG output simple.

use crate::m;
use core::ops::{Add, Div, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct P {
    pub x: f64,
    pub y: f64,
}

pub const fn p(x: f64, y: f64) -> P {
    P { x, y }
}

impl P {
    pub const ZERO: P = P { x: 0.0, y: 0.0 };
    pub fn len(self) -> f64 {
        (self.x * self.x + self.y * self.y).sqrt()
    }
    pub fn dot(self, o: P) -> f64 {
        self.x * o.x + self.y * o.y
    }
    pub fn cross(self, o: P) -> f64 {
        self.x * o.y - self.y * o.x
    }
    pub fn norm(self) -> P {
        let l = self.len();
        if l < 1e-12 {
            P::ZERO
        } else {
            self / l
        }
    }
    pub fn perp(self) -> P {
        p(-self.y, self.x)
    }
    pub fn lerp(self, o: P, t: f64) -> P {
        p(self.x + (o.x - self.x) * t, self.y + (o.y - self.y) * t)
    }
    pub fn rotate(self, a: f64) -> P {
        let (s, c) = (m::sin(a), m::cos(a));
        p(self.x * c - self.y * s, self.x * s + self.y * c)
    }
    pub fn dist(self, o: P) -> f64 {
        (self - o).len()
    }
    pub fn angle(self) -> f64 {
        m::atan2(self.y, self.x)
    }
}

impl Add for P {
    type Output = P;
    fn add(self, o: P) -> P {
        p(self.x + o.x, self.y + o.y)
    }
}
impl Sub for P {
    type Output = P;
    fn sub(self, o: P) -> P {
        p(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f64> for P {
    type Output = P;
    fn mul(self, k: f64) -> P {
        p(self.x * k, self.y * k)
    }
}
impl Div<f64> for P {
    type Output = P;
    fn div(self, k: f64) -> P {
        p(self.x / k, self.y / k)
    }
}
impl Neg for P {
    type Output = P;
    fn neg(self) -> P {
        p(-self.x, -self.y)
    }
}

/// Affine transform `(x, y) -> (a x + c y + e, b x + d y + f)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Default for Affine {
    fn default() -> Self {
        Affine::IDENTITY
    }
}

impl Affine {
    pub const IDENTITY: Affine = Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    pub fn translate(t: P) -> Affine {
        Affine { e: t.x, f: t.y, ..Affine::IDENTITY }
    }
    pub fn scale(sx: f64, sy: f64) -> Affine {
        Affine { a: sx, d: sy, ..Affine::IDENTITY }
    }
    pub fn rotate(a: f64) -> Affine {
        let (s, c) = (m::sin(a), m::cos(a));
        Affine { a: c, b: s, c: -s, d: c, e: 0.0, f: 0.0 }
    }
    pub fn linear(m00: f64, m01: f64, m10: f64, m11: f64) -> Affine {
        Affine { a: m00, b: m10, c: m01, d: m11, e: 0.0, f: 0.0 }
    }
    /// `self ∘ o`: apply `o` first, then `self`.
    pub fn then_after(self, o: Affine) -> Affine {
        Affine {
            a: self.a * o.a + self.c * o.b,
            b: self.b * o.a + self.d * o.b,
            c: self.a * o.c + self.c * o.d,
            d: self.b * o.c + self.d * o.d,
            e: self.a * o.e + self.c * o.f + self.e,
            f: self.b * o.e + self.d * o.f + self.f,
        }
    }
    /// Apply `self` first, then `o`.
    pub fn then(self, o: Affine) -> Affine {
        o.then_after(self)
    }
    pub fn apply(&self, q: P) -> P {
        p(self.a * q.x + self.c * q.y + self.e, self.b * q.x + self.d * q.y + self.f)
    }
    pub fn apply_vec(&self, q: P) -> P {
        p(self.a * q.x + self.c * q.y, self.b * q.x + self.d * q.y)
    }
    pub fn det(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }
    pub fn invert(&self) -> Option<Affine> {
        let det = self.det();
        if det.abs() < 1e-14 {
            return None;
        }
        let a = self.d / det;
        let b = -self.b / det;
        let c = -self.c / det;
        let d = self.a / det;
        let e = -(a * self.e + c * self.f);
        let f = -(b * self.e + d * self.f);
        Some(Affine { a, b, c, d, e, f })
    }
    /// Geometric mean scale factor (used to scale stroke-like quantities).
    pub fn mean_scale(&self) -> f64 {
        self.det().abs().sqrt()
    }
    pub fn is_identity(&self) -> bool {
        *self == Affine::IDENTITY
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    pub min: P,
    pub max: P,
}

impl BBox {
    pub const EMPTY: BBox = BBox { min: P { x: f64::INFINITY, y: f64::INFINITY }, max: P { x: f64::NEG_INFINITY, y: f64::NEG_INFINITY } };
    pub fn from_points(a: P, b: P) -> BBox {
        BBox { min: p(a.x.min(b.x), a.y.min(b.y)), max: p(a.x.max(b.x), a.y.max(b.y)) }
    }
    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x || self.min.y > self.max.y
    }
    pub fn add(&mut self, q: P) {
        self.min.x = self.min.x.min(q.x);
        self.min.y = self.min.y.min(q.y);
        self.max.x = self.max.x.max(q.x);
        self.max.y = self.max.y.max(q.y);
    }
    pub fn union(&self, o: &BBox) -> BBox {
        if self.is_empty() {
            return *o;
        }
        if o.is_empty() {
            return *self;
        }
        BBox { min: p(self.min.x.min(o.min.x), self.min.y.min(o.min.y)), max: p(self.max.x.max(o.max.x), self.max.y.max(o.max.y)) }
    }
    pub fn center(&self) -> P {
        if self.is_empty() {
            return P::ZERO;
        }
        (self.min + self.max) * 0.5
    }
    pub fn width(&self) -> f64 {
        if self.is_empty() {
            0.0
        } else {
            self.max.x - self.min.x
        }
    }
    pub fn height(&self) -> f64 {
        if self.is_empty() {
            0.0
        } else {
            self.max.y - self.min.y
        }
    }
    pub fn pad(&self, d: f64) -> BBox {
        BBox { min: self.min - p(d, d), max: self.max + p(d, d) }
    }
    pub fn intersect(&self, o: &BBox) -> BBox {
        let b = BBox { min: p(self.min.x.max(o.min.x), self.min.y.max(o.min.y)), max: p(self.max.x.min(o.max.x), self.max.y.min(o.max.y)) };
        if b.is_empty() {
            BBox::EMPTY
        } else {
            b
        }
    }
    pub fn area(&self) -> f64 {
        self.width() * self.height()
    }
    pub fn transform(&self, xf: &Affine) -> BBox {
        if self.is_empty() {
            return *self;
        }
        let mut b = BBox::EMPTY;
        for q in [self.min, self.max, p(self.min.x, self.max.y), p(self.max.x, self.min.y)] {
            b.add(xf.apply(q));
        }
        b
    }
}

/// One connected run of cubic segments. `pts` holds `p0, c1, c2, p1, c1, c2, p2, ...`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SubPath {
    pub pts: Vec<P>,
    pub closed: bool,
}

impl SubPath {
    pub fn seg_count(&self) -> usize {
        if self.pts.len() < 4 {
            0
        } else {
            (self.pts.len() - 1) / 3
        }
    }
    pub fn seg(&self, i: usize) -> [P; 4] {
        [self.pts[3 * i], self.pts[3 * i + 1], self.pts[3 * i + 2], self.pts[3 * i + 3]]
    }
    pub fn start(&self) -> P {
        self.pts[0]
    }
    pub fn end(&self) -> P {
        *self.pts.last().unwrap()
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Path {
    pub subs: Vec<SubPath>,
}

/// Incremental path construction.
#[derive(Default)]
pub struct PathBuilder {
    path: Path,
    cur: Option<SubPath>,
}

impl PathBuilder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn move_to(&mut self, q: P) {
        self.flush();
        self.cur = Some(SubPath { pts: vec![q], closed: false });
    }
    fn cur_pt(&mut self) -> P {
        if self.cur.is_none() {
            self.cur = Some(SubPath { pts: vec![P::ZERO], closed: false });
        }
        *self.cur.as_ref().unwrap().pts.last().unwrap()
    }
    pub fn line_to(&mut self, q: P) {
        let a = self.cur_pt();
        let s = self.cur.as_mut().unwrap();
        s.pts.extend([a.lerp(q, 1.0 / 3.0), a.lerp(q, 2.0 / 3.0), q]);
    }
    pub fn quad_to(&mut self, c: P, q: P) {
        let a = self.cur_pt();
        let s = self.cur.as_mut().unwrap();
        s.pts.extend([a + (c - a) * (2.0 / 3.0), q + (c - q) * (2.0 / 3.0), q]);
    }
    pub fn cubic_to(&mut self, c1: P, c2: P, q: P) {
        self.cur_pt();
        self.cur.as_mut().unwrap().pts.extend([c1, c2, q]);
    }
    /// Arc around `center` from angle `a0` to `a1` (radians, counter-clockwise if a1 > a0).
    /// Starts with a line to the arc start if a sub-path is open, else a move.
    pub fn arc(&mut self, center: P, r: f64, a0: f64, a1: f64) {
        let start = center + p(m::cos(a0), m::sin(a0)) * r;
        if self.cur.is_none() {
            self.move_to(start);
        } else if self.cur_pt().dist(start) > 1e-9 {
            self.line_to(start);
        }
        let sweep = a1 - a0;
        let n = ((sweep.abs() / (core::f64::consts::FRAC_PI_2)).ceil() as usize).max(1);
        let da = sweep / n as f64;
        let k = 4.0 / 3.0 * m::tan(da / 4.0);
        for i in 0..n {
            let t0 = a0 + da * i as f64;
            let t1 = t0 + da;
            let p0 = center + p(m::cos(t0), m::sin(t0)) * r;
            let p1 = center + p(m::cos(t1), m::sin(t1)) * r;
            let d0 = p(-m::sin(t0), m::cos(t0)) * (r * k);
            let d1 = p(-m::sin(t1), m::cos(t1)) * (r * k);
            self.cubic_to(p0 + d0, p1 - d1, p1);
        }
    }
    pub fn close(&mut self) {
        if let Some(mut s) = self.cur.take() {
            if s.pts.len() > 1 {
                let a = *s.pts.last().unwrap();
                let b = s.pts[0];
                if a.dist(b) > 1e-9 {
                    s.pts.extend([a.lerp(b, 1.0 / 3.0), a.lerp(b, 2.0 / 3.0), b]);
                }
                s.closed = true;
                self.path.subs.push(s);
            }
        }
    }
    fn flush(&mut self) {
        if let Some(s) = self.cur.take() {
            if s.pts.len() > 1 {
                self.path.subs.push(s);
            }
        }
    }
    pub fn finish(mut self) -> Path {
        self.flush();
        self.path
    }
}

fn cubic_point(s: &[P; 4], t: f64) -> P {
    let u = 1.0 - t;
    s[0] * (u * u * u) + s[1] * (3.0 * u * u * t) + s[2] * (3.0 * u * t * t) + s[3] * (t * t * t)
}

fn cubic_deriv(s: &[P; 4], t: f64) -> P {
    let u = 1.0 - t;
    (s[1] - s[0]) * (3.0 * u * u) + (s[2] - s[1]) * (6.0 * u * t) + (s[3] - s[2]) * (3.0 * t * t)
}

/// Split a cubic at `t` into two cubics.
pub fn split_cubic(s: &[P; 4], t: f64) -> ([P; 4], [P; 4]) {
    let p01 = s[0].lerp(s[1], t);
    let p12 = s[1].lerp(s[2], t);
    let p23 = s[2].lerp(s[3], t);
    let p012 = p01.lerp(p12, t);
    let p123 = p12.lerp(p23, t);
    let m = p012.lerp(p123, t);
    ([s[0], p01, p012, m], [m, p123, p23, s[3]])
}

/// Sub-segment of a cubic between parameters t0 and t1.
pub fn sub_cubic(s: &[P; 4], t0: f64, t1: f64) -> [P; 4] {
    if t1 <= t0 {
        let q = cubic_point(s, t0);
        return [q, q, q, q];
    }
    let (_, right) = split_cubic(s, t0);
    let t = if t0 >= 1.0 { 1.0 } else { (t1 - t0) / (1.0 - t0) };
    split_cubic(&right, t.clamp(0.0, 1.0)).0
}

const GL_X: [f64; 5] = [-0.906_179_845_938_664, -0.538_469_310_105_683, 0.0, 0.538_469_310_105_683, 0.906_179_845_938_664];
const GL_W: [f64; 5] = [0.236_926_885_056_189, 0.478_628_670_499_366, 0.568_888_888_888_889, 0.478_628_670_499_366, 0.236_926_885_056_189];

fn cubic_len_param(s: &[P; 4], t: f64) -> f64 {
    let mut sum = 0.0;
    for i in 0..5 {
        let x = 0.5 * t * (GL_X[i] + 1.0);
        sum += GL_W[i] * cubic_deriv(s, x).len();
    }
    0.5 * t * sum
}

/// Arc length of a cubic segment.
pub fn cubic_len(s: &[P; 4]) -> f64 {
    // Split once so Gauss-Legendre stays accurate on strongly curved segments.
    let (a, b) = split_cubic(s, 0.5);
    cubic_len_param(&a, 1.0) + cubic_len_param(&b, 1.0)
}

/// Parameter t at which the arc length from 0 equals `target`.
fn cubic_param_at_len(s: &[P; 4], target: f64, total: f64) -> f64 {
    if total <= 1e-12 {
        return 1.0;
    }
    let mut lo = 0.0;
    let mut hi = 1.0;
    let mut t = (target / total).clamp(0.0, 1.0);
    for _ in 0..24 {
        let l = cubic_len_param(s, t);
        if (l - target).abs() < 1e-6 * total.max(1e-9) {
            break;
        }
        if l < target {
            lo = t;
        } else {
            hi = t;
        }
        t = 0.5 * (lo + hi);
    }
    t
}

fn cubic_extrema_1d(a: f64, b: f64, c: f64, d: f64, out: &mut Vec<f64>) {
    // derivative of cubic bezier: 3[(b-a)(1-t)^2 + 2(c-b)t(1-t) + (d-c)t^2]
    let qa = -a + 3.0 * b - 3.0 * c + d;
    let qb = 2.0 * (a - 2.0 * b + c);
    let qc = b - a;
    if qa.abs() < 1e-12 {
        if qb.abs() > 1e-12 {
            let t = -qc / qb;
            if t > 0.0 && t < 1.0 {
                out.push(t);
            }
        }
        return;
    }
    let disc = qb * qb - 4.0 * qa * qc;
    if disc < 0.0 {
        return;
    }
    let sq = disc.sqrt();
    for t in [(-qb + sq) / (2.0 * qa), (-qb - sq) / (2.0 * qa)] {
        if t > 0.0 && t < 1.0 {
            out.push(t);
        }
    }
}

impl Path {
    pub fn new() -> Path {
        Path { subs: Vec::new() }
    }
    pub fn is_empty(&self) -> bool {
        self.subs.iter().all(|s| s.seg_count() == 0)
    }
    pub fn transform(&self, xf: &Affine) -> Path {
        if xf.is_identity() {
            return self.clone();
        }
        Path { subs: self.subs.iter().map(|s| SubPath { pts: s.pts.iter().map(|q| xf.apply(*q)).collect(), closed: s.closed }).collect() }
    }
    /// Tight bounding box (curve extrema, not control points).
    pub fn bbox(&self) -> BBox {
        let mut b = BBox::EMPTY;
        let mut ts = Vec::new();
        for s in &self.subs {
            if s.pts.len() == 1 {
                b.add(s.pts[0]);
            }
            for i in 0..s.seg_count() {
                let c = s.seg(i);
                b.add(c[0]);
                b.add(c[3]);
                ts.clear();
                cubic_extrema_1d(c[0].x, c[1].x, c[2].x, c[3].x, &mut ts);
                cubic_extrema_1d(c[0].y, c[1].y, c[2].y, c[3].y, &mut ts);
                for &t in &ts {
                    b.add(cubic_point(&c, t));
                }
            }
        }
        b
    }
    pub fn length(&self) -> f64 {
        let mut l = 0.0;
        for s in &self.subs {
            for i in 0..s.seg_count() {
                l += cubic_len(&s.seg(i));
            }
        }
        l
    }
    /// The part of the path between arc-length fractions `a` and `b` (0..1), in drawing
    /// order. Sub-paths keep their identity; partially drawn closed sub-paths become open.
    pub fn partial(&self, a: f64, b: f64) -> Path {
        let a = a.clamp(0.0, 1.0);
        let b = b.clamp(0.0, 1.0);
        if a <= 0.0 && b >= 1.0 {
            return self.clone();
        }
        let lens: Vec<Vec<f64>> = self.subs.iter().map(|s| (0..s.seg_count()).map(|i| cubic_len(&s.seg(i))).collect()).collect();
        let total: f64 = lens.iter().flatten().sum();
        if total <= 1e-12 || b <= a {
            return Path::new();
        }
        let (la, lb) = (a * total, b * total);
        let mut out = Path::new();
        let mut acc = 0.0;
        for (si, s) in self.subs.iter().enumerate() {
            let mut cur: Option<SubPath> = None;
            let mut whole = true;
            for (i, &l) in lens[si].iter().enumerate().take(s.seg_count()) {
                let s0 = acc;
                let s1 = acc + l;
                acc = s1;
                if s1 < la || s0 > lb {
                    whole = false;
                    continue;
                }
                let seg = s.seg(i);
                let t0 = if la > s0 { cubic_param_at_len(&seg, la - s0, l) } else { 0.0 };
                let t1 = if lb < s1 { cubic_param_at_len(&seg, lb - s0, l) } else { 1.0 };
                if t0 > 0.0 || t1 < 1.0 {
                    whole = false;
                }
                let piece = if t0 <= 0.0 && t1 >= 1.0 { seg } else { sub_cubic(&seg, t0, t1) };
                match cur.as_mut() {
                    None => cur = Some(SubPath { pts: piece.to_vec(), closed: false }),
                    Some(c) => c.pts.extend_from_slice(&piece[1..]),
                }
            }
            if let Some(mut c) = cur {
                c.closed = s.closed && whole;
                out.subs.push(c);
            }
        }
        out
    }
    /// Signed area (positive = counter-clockwise in y-up coordinates), approximated
    /// from a polyline flattening.
    pub fn signed_area(&self) -> f64 {
        let mut area = 0.0;
        for s in &self.subs {
            let pts = s.flatten(8);
            for i in 0..pts.len() {
                let a = pts[i];
                let b = pts[(i + 1) % pts.len()];
                area += a.cross(b);
            }
        }
        area * 0.5
    }
    pub fn append(&mut self, o: &Path) {
        self.subs.extend(o.subs.iter().cloned());
    }
    pub fn point_count(&self) -> usize {
        self.subs.iter().map(|s| s.pts.len()).sum()
    }
}

impl SubPath {
    /// Polyline approximation with `n` samples per segment.
    pub fn flatten(&self, n: usize) -> Vec<P> {
        let mut out = vec![self.pts[0]];
        for i in 0..self.seg_count() {
            let c = self.seg(i);
            for k in 1..=n {
                out.push(cubic_point(&c, k as f64 / n as f64));
            }
        }
        out
    }
    pub fn point_at(&self, i: usize, t: f64) -> P {
        cubic_point(&self.seg(i), t)
    }
    pub fn tangent_at(&self, i: usize, t: f64) -> P {
        cubic_deriv(&self.seg(i), t)
    }
}

// ---------------------------------------------------------------------------------------
// Shape constructors
// ---------------------------------------------------------------------------------------

pub fn circle_path(c: P, r: f64) -> Path {
    ellipse_path(c, r, r)
}

pub fn ellipse_path(c: P, rx: f64, ry: f64) -> Path {
    // 8 segments so morphs between circles and polygons look smooth. Start at angle 0
    // and go counter-clockwise, like polygons built from angle 0.
    let mut b = PathBuilder::new();
    let n = 8;
    let da = core::f64::consts::TAU / n as f64;
    let k = 4.0 / 3.0 * m::tan(da / 4.0);
    b.move_to(c + p(rx, 0.0));
    for i in 0..n {
        let t0 = da * i as f64;
        let t1 = t0 + da;
        let p0 = c + p(rx * m::cos(t0), ry * m::sin(t0));
        let p1 = c + p(rx * m::cos(t1), ry * m::sin(t1));
        let d0 = p(-rx * m::sin(t0), ry * m::cos(t0)) * k;
        let d1 = p(-rx * m::sin(t1), ry * m::cos(t1)) * k;
        b.cubic_to(p0 + d0, p1 - d1, p1);
    }
    let mut path = b.finish();
    path.subs[0].closed = true;
    path
}

pub fn polygon_path(pts: &[P], closed: bool) -> Path {
    let mut b = PathBuilder::new();
    if pts.is_empty() {
        return Path::new();
    }
    b.move_to(pts[0]);
    for q in &pts[1..] {
        b.line_to(*q);
    }
    if closed {
        b.close();
    }
    b.finish()
}

pub fn rect_path(min: P, max: P) -> Path {
    polygon_path(&[p(max.x, min.y), max, p(min.x, max.y), min], true)
}

pub fn round_rect_path(min: P, max: P, r: f64) -> Path {
    let r = r.min((max.x - min.x) / 2.0).min((max.y - min.y) / 2.0).max(0.0);
    if r <= 1e-9 {
        return rect_path(min, max);
    }
    use core::f64::consts::{FRAC_PI_2, PI};
    let mut b = PathBuilder::new();
    b.move_to(p(max.x, min.y + r));
    b.line_to(p(max.x, max.y - r));
    b.arc(p(max.x - r, max.y - r), r, 0.0, FRAC_PI_2);
    b.line_to(p(min.x + r, max.y));
    b.arc(p(min.x + r, max.y - r), r, FRAC_PI_2, PI);
    b.line_to(p(min.x, min.y + r));
    b.arc(p(min.x + r, min.y + r), r, PI, 1.5 * PI);
    b.line_to(p(max.x - r, min.y));
    b.arc(p(max.x - r, min.y + r), r, 1.5 * PI, 2.0 * PI);
    b.close();
    b.finish()
}

/// Smooth curve through points (Catmull-Rom converted to cubic Beziers).
pub fn smooth_path(pts: &[P], closed: bool) -> Path {
    let n = pts.len();
    if n < 3 {
        return polygon_path(pts, closed);
    }
    let mut b = PathBuilder::new();
    b.move_to(pts[0]);
    let count = if closed { n } else { n - 1 };
    let get = |i: isize| -> P {
        if closed {
            pts[i.rem_euclid(n as isize) as usize]
        } else {
            pts[i.clamp(0, n as isize - 1) as usize]
        }
    };
    for i in 0..count as isize {
        let p0 = get(i - 1);
        let p1 = get(i);
        let p2 = get(i + 1);
        let p3 = get(i + 2);
        let c1 = p1 + (p2 - p0) * (1.0 / 6.0);
        let c2 = p2 - (p3 - p1) * (1.0 / 6.0);
        b.cubic_to(c1, c2, p2);
    }
    let mut path = b.finish();
    if closed {
        path.subs[0].closed = true;
    }
    path
}

// ---------------------------------------------------------------------------------------
// Morphing support
// ---------------------------------------------------------------------------------------

/// Split segments of a sub-path until it has exactly `n` segments.
fn subdivide_to(s: &SubPath, n: usize) -> SubPath {
    let cur = s.seg_count();
    if cur == 0 {
        let q = if s.pts.is_empty() { P::ZERO } else { s.pts[0] };
        let mut pts = vec![q];
        for _ in 0..n {
            pts.extend([q, q, q]);
        }
        return SubPath { pts, closed: s.closed };
    }
    if cur >= n {
        return s.clone();
    }
    // Distribute extra splits proportionally to segment length.
    let lens: Vec<f64> = (0..cur).map(|i| cubic_len(&s.seg(i)).max(1e-9)).collect();
    let mut splits = vec![1usize; cur];
    let mut remaining = n - cur;
    while remaining > 0 {
        let mut best = 0;
        let mut best_v = -1.0;
        for i in 0..cur {
            let v = lens[i] / splits[i] as f64;
            if v > best_v {
                best_v = v;
                best = i;
            }
        }
        splits[best] += 1;
        remaining -= 1;
    }
    let mut pts = vec![s.pts[0]];
    for (i, &k) in splits.iter().enumerate().take(cur) {
        let seg = s.seg(i);
        for j in 0..k {
            let piece = sub_cubic(&seg, j as f64 / k as f64, (j + 1) as f64 / k as f64);
            pts.extend_from_slice(&piece[1..]);
        }
    }
    SubPath { pts, closed: s.closed }
}

/// Rotate the starting segment of a closed sub-path.
fn rotate_closed(s: &SubPath, k: usize) -> SubPath {
    let n = s.seg_count();
    if n == 0 || k % n == 0 {
        return s.clone();
    }
    let mut pts = vec![s.pts[3 * k]];
    for i in 0..n {
        let seg = s.seg((k + i) % n);
        pts.extend_from_slice(&seg[1..]);
    }
    SubPath { pts, closed: true }
}

/// Make two paths point-compatible so they can be interpolated control point by control point.
pub fn align_paths(a: &Path, b: &Path) -> (Path, Path) {
    let mut sa: Vec<SubPath> = a.subs.iter().filter(|s| !s.pts.is_empty()).cloned().collect();
    let mut sb: Vec<SubPath> = b.subs.iter().filter(|s| !s.pts.is_empty()).cloned().collect();
    // Equalise sub-path counts by adding degenerate sub-paths at the other's last point.
    let ca = a.bbox().center();
    let cb = b.bbox().center();
    while sa.len() < sb.len() {
        let q = sa.last().map(|s| s.end()).unwrap_or(ca);
        sa.push(SubPath { pts: vec![q], closed: false });
    }
    while sb.len() < sa.len() {
        let q = sb.last().map(|s| s.end()).unwrap_or(cb);
        sb.push(SubPath { pts: vec![q], closed: false });
    }
    let mut oa = Path::new();
    let mut ob = Path::new();
    for (x, y) in sa.iter().zip(sb.iter()) {
        let n = x.seg_count().max(y.seg_count()).max(1);
        let mut x2 = subdivide_to(x, n);
        let y2 = subdivide_to(y, n);
        if x2.closed && y2.closed && n > 1 {
            // Choose the rotation of x that best matches y's start, to avoid twisting.
            let mut best = 0;
            let mut best_d = f64::INFINITY;
            for k in 0..n {
                let mut d = 0.0;
                for i in 0..n {
                    d += x2.pts[3 * ((k + i) % n)].dist(y2.pts[3 * i]);
                }
                if d < best_d {
                    best_d = d;
                    best = k;
                }
            }
            x2 = rotate_closed(&x2, best);
        }
        let closed = x2.closed && y2.closed;
        oa.subs.push(SubPath { pts: x2.pts, closed });
        ob.subs.push(SubPath { pts: y2.pts, closed });
    }
    (oa, ob)
}

/// Interpolate two aligned paths.
pub fn lerp_paths(a: &Path, b: &Path, t: f64) -> Path {
    Path {
        subs: a
            .subs
            .iter()
            .zip(b.subs.iter())
            .map(|(x, y)| SubPath {
                pts: x.pts.iter().zip(y.pts.iter()).map(|(p0, p1)| p0.lerp(*p1, t)).collect(),
                closed: if t < 0.5 { x.closed } else { y.closed },
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_bbox_is_tight() {
        let c = circle_path(p(1.0, 2.0), 3.0);
        let b = c.bbox();
        assert!((b.min.x + 2.0).abs() < 1e-3 && (b.max.y - 5.0).abs() < 1e-3);
        let l = c.length();
        assert!((l - core::f64::consts::TAU * 3.0).abs() < 1e-3, "len {l}");
    }

    #[test]
    fn partial_halves_line() {
        let l = polygon_path(&[p(0.0, 0.0), p(10.0, 0.0)], false);
        let h = l.partial(0.0, 0.5);
        assert!((h.length() - 5.0).abs() < 1e-6);
        assert!((h.subs[0].end().x - 5.0).abs() < 1e-6);
    }

    #[test]
    fn affine_invert_roundtrip() {
        let a = Affine::rotate(0.3).then(Affine::scale(2.0, 3.0)).then(Affine::translate(p(1.0, -1.0)));
        let q = p(0.7, -2.0);
        let r = a.invert().unwrap().apply(a.apply(q));
        assert!(r.dist(q) < 1e-12);
    }

    #[test]
    fn align_makes_equal_point_counts() {
        let a = circle_path(P::ZERO, 1.0);
        let b = rect_path(p(-1.0, -1.0), p(1.0, 1.0));
        let (x, y) = align_paths(&a, &b);
        assert_eq!(x.point_count(), y.point_count());
        let mid = lerp_paths(&x, &y, 0.5);
        assert!(mid.bbox().width() > 1.9);
    }
}
