//! Geometry for basic shapes (returned as styled parts).

use crate::geom::{p, polygon_path, smooth_path, Path, PathBuilder, P};
use crate::raster::Paint;
use crate::scene::{ArrowRole, Part, Style};

/// Tip length for an arrow of a given length and stroke width (scene units).
pub fn tip_length(len: f64, stroke_width: f64) -> f64 {
    (0.16 + stroke_width * 0.018).min(len * 0.35)
}

/// Arrow head: a filled, slightly swept-back triangle with its tip at `tip`.
pub fn arrow_head(tip: P, dir: P, len: f64, paint: &Paint, opacity: f32) -> Part {
    let mut part = Part::new(arrow_head_path(tip, dir, len), Style { fill: Some(paint.clone()), fill_opacity: opacity, stroke: None, ..Style::default() });
    part.arrow = Some(ArrowRole::Head { tip, dir: dir.norm(), len });
    part
}

/// Outline of an arrow head with its point at `tip`, pointing along `dir`.
pub fn arrow_head_path(tip: P, dir: P, len: f64) -> Path {
    let d = dir.norm();
    let n = d.perp();
    let base = tip - d * len;
    let half = len * 0.42;
    let notch = tip - d * (len * 0.82);
    let mut b = PathBuilder::new();
    b.move_to(tip);
    b.line_to(base + n * half);
    b.line_to(notch);
    b.line_to(base - n * half);
    b.close();
    b.finish()
}

/// Line from `a` to `b` with arrow heads at the end (and the start if `both`).
pub fn arrow(a: P, b: P, style: &Style, both: bool, tip: Option<f64>) -> Vec<Part> {
    let len = a.dist(b);
    let tl = tip.unwrap_or_else(|| tip_length(len, style.stroke_width));
    let d = (b - a).norm();
    // shorten the shaft so its round cap hides under the head
    let shaft_end = b - d * (tl * 0.7);
    let shaft_start = if both { a + d * (tl * 0.7) } else { a };
    let paint = style.stroke.clone().unwrap_or(Paint::Solid(crate::color::Color::hex(0xffffff)));
    let mut st = style.clone();
    st.fill = None;
    let mut shaft = Part::new(polygon_path(&[shaft_start, shaft_end], false), st);
    shaft.arrow = Some(ArrowRole::Shaft { a, b, trim_a: if both { tl * 0.7 } else { 0.0 }, trim_b: tl * 0.7 });
    let mut parts = vec![shaft];
    parts.push(arrow_head(b, d, tl, &paint, style.stroke_opacity));
    if both {
        parts.push(arrow_head(a, -d, tl, &paint, style.stroke_opacity));
    }
    parts
}

/// A curly brace spanning `a` to `b`, bulging to the right of the direction a->b
/// (so a brace from left to right points down).
pub fn brace(a: P, b: P) -> Path {
    let len = a.dist(b).max(1e-6);
    let depth = (0.22f64).min(len * 0.35).max(0.06);
    let r = depth / 2.0;
    let w = (depth * 0.22).min(0.05);
    // centerline in a local frame: x along the brace, y negative toward the tip
    let half = len / 2.0;
    let mut center: Vec<(P, f64)> = Vec::new();
    let n_hook = 14;
    let n_line = 6;
    let mut push = |q: P, thick: f64| center.push((q, thick));
    let quarter = |c: P, a0: f64, a1: f64, k: usize| -> Vec<P> {
        (0..=k)
            .map(|i| {
                let t = a0 + (a1 - a0) * i as f64 / k as f64;
                c + p(crate::m::cos(t), crate::m::sin(t)) * r
            })
            .collect()
    };
    use core::f64::consts::{FRAC_PI_2, PI};
    // left hook: center (r, 0), from angle PI (point (0,0)) to -PI/2 (point (r,-r))
    let hook = quarter(p(r, 0.0), PI, PI + FRAC_PI_2, n_hook);
    for (i, q) in hook.iter().enumerate() {
        let s = i as f64 / n_hook as f64;
        push(*q, w * (0.25 + 0.75 * s));
    }
    for i in 1..n_line {
        let s = i as f64 / n_line as f64;
        push(p(r + (half - 2.0 * r) * s, -r), w);
    }
    // tip curve: center (half - r, -2r), from angle PI/2 (point (half-r, -r)) to 0 (point (half, -2r))
    let tip = quarter(p(half - r, -2.0 * r), FRAC_PI_2, 0.0, n_hook);
    for (i, q) in tip.iter().enumerate() {
        let s = i as f64 / n_hook as f64;
        push(*q, w * (1.0 - 0.7 * s));
    }
    // mirror for the right half
    let left: Vec<(P, f64)> = center.clone();
    for (q, t) in left.iter().rev().skip(1) {
        center.push((p(len - q.x, q.y), *t));
    }
    // offset both sides
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    for i in 0..center.len() {
        let prev = center[i.saturating_sub(1)].0;
        let next = center[(i + 1).min(center.len() - 1)].0;
        let nrm = (next - prev).norm().perp();
        let (q, t) = center[i];
        upper.push(q + nrm * (t / 2.0));
        lower.push(q - nrm * (t / 2.0));
    }
    lower.reverse();
    let mut outline = upper;
    outline.extend(lower);
    let local = smooth_path(&outline, true);
    // map local frame to the a->b frame
    let d = (b - a) / len;
    let nrm = p(d.y, -d.x); // right-hand normal: the tip side
    let xf = crate::geom::Affine { a: d.x, b: d.y, c: -nrm.x, d: -nrm.y, e: a.x, f: a.y };
    local.transform(&xf)
}

/// Tip position of a brace from `a` to `b` (where a label goes).
pub fn brace_tip(a: P, b: P) -> (P, P) {
    let len = a.dist(b).max(1e-6);
    let depth = (0.22f64).min(len * 0.35).max(0.06);
    let d = (b - a) / len;
    let nrm = p(d.y, -d.x);
    ((a + b) * 0.5 + nrm * depth, nrm)
}

pub fn regular_polygon(center: P, r: f64, n: usize, start_angle: f64) -> Path {
    let pts: Vec<P> = (0..n)
        .map(|i| {
            let a = start_angle + core::f64::consts::TAU * i as f64 / n as f64;
            center + p(crate::m::cos(a), crate::m::sin(a)) * r
        })
        .collect();
    polygon_path(&pts, true)
}

pub fn arc_path(center: P, r: f64, a0: f64, a1: f64) -> Path {
    let mut b = PathBuilder::new();
    b.arc(center, r, a0, a1);
    b.finish()
}

pub fn sector_path(center: P, r_in: f64, r_out: f64, a0: f64, a1: f64) -> Path {
    let mut b = PathBuilder::new();
    if r_in <= 1e-9 {
        b.move_to(center);
        b.arc(center, r_out, a0, a1);
    } else {
        b.arc(center, r_out, a0, a1);
        b.arc(center, r_in, a1, a0);
    }
    b.close();
    b.finish()
}

/// Right-angle marker at corner `c` between directions `d1` and `d2`.
pub fn right_angle(c: P, d1: P, d2: P, size: f64) -> Path {
    let a = c + d1.norm() * size;
    let b = c + d2.norm() * size;
    polygon_path(&[a, a + d2.norm() * size, b], false)
}

/// Angle arc at `c` from direction d1 to d2 (counter-clockwise).
pub fn angle_arc(c: P, d1: P, d2: P, r: f64) -> Path {
    let a0 = d1.angle();
    let mut a1 = d2.angle();
    while a1 < a0 {
        a1 += core::f64::consts::TAU;
    }
    arc_path(c, r, a0, a1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brace_spans_endpoints_and_points_down() {
        let b = brace(p(-2.0, 0.0), p(2.0, 0.0));
        let bb = b.bbox();
        assert!((bb.min.x + 2.0).abs() < 0.05 && (bb.max.x - 2.0).abs() < 0.05, "{bb:?}");
        assert!(bb.min.y < -0.15 && bb.max.y < 0.05, "{bb:?}");
    }
}
