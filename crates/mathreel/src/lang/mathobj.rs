//! Math objects: axes, plots, areas, Riemann sums, tangents, vector fields, charts,
//! graphs, tables.

use super::builtins::{finish_parts, make, make_group, place_object, shape_style, Args, Common};
use super::interp::{fmt_num, Interp, R};
use super::value::Value;
use crate::color::{named_color, Color};
use crate::geom::{self, p, BBox, P};
use crate::raster::Paint;
use crate::scene::{parts_bbox, translate_parts, AxesMap, ObjId, Part, Style};
use crate::shapes;

pub fn call(it: &mut Interp, name: &'static str, a: &mut Args) -> R<Option<Value>> {
    let v = match name {
        "axes" | "number_line" | "plane" => axes(it, name, a)?,
        "plot" | "parametric" => plot(it, name, a)?,
        "area" => area(it, a)?,
        "riemann" => riemann(it, a)?,
        "tangent" => tangent(it, a)?,
        "vector_field" => vector_field(it, a)?,
        "bar_chart" => bar_chart(it, a)?,
        "graph" | "tree" => graph(it, name, a)?,
        "table" => table(it, a)?,
        _ => return Ok(None),
    };
    Ok(Some(v))
}

fn tex_parts(it: &mut Interp, src: &str, size: f64, color: Color) -> R<Vec<Part>> {
    let theme = it.scene().theme.clone();
    let resolve = |n: &str| named_color(n, &theme);
    match crate::tex::typeset(src, false, size / 135.0, color, &resolve) {
        Ok((parts, _)) => Ok(parts),
        Err(e) => it.err(format!("in TeX label \"{src}\": {}", e.msg), e.hint),
    }
}

/// Parts centred on `at`.
fn centered(mut parts: Vec<Part>, at: P) -> Vec<Part> {
    let b = parts_bbox(&parts);
    if !b.is_empty() {
        translate_parts(&mut parts, at - b.center());
    }
    parts
}

fn ticks(lo: f64, hi: f64, step: f64) -> Vec<f64> {
    let mut out = Vec::new();
    let start = (lo / step).ceil() as i64;
    let end = (hi / step + 1e-9).floor() as i64;
    if end - start > 2000 {
        return out;
    }
    for k in start..=end {
        let v = k as f64 * step;
        out.push(if v.abs() < 1e-12 { 0.0 } else { v });
    }
    out
}

fn tick_label(v: f64, step: f64) -> String {
    let digits = if step.fract() == 0.0 { 0 } else { (-crate::m::log10(step.fract().max(1e-9))).ceil().clamp(1.0, 4.0) as usize };
    let s = fmt_num(v, Some(digits));
    if v < 0.0 {
        format!("-{}", &s[1..])
    } else {
        s
    }
}

fn get_axes(it: &mut Interp, v: &Value) -> R<(ObjId, AxesMap)> {
    match v {
        Value::Obj(id) => match it.scene().objects[*id].axes {
            Some(ax) => Ok((*id, ax)),
            None => it.err("expected axes, a number line or a plane as the first argument", Some("ax = axes(x_range=(-3, 3, 1), y_range=(-2, 2, 1))".into())),
        },
        other => it.err(format!("expected axes, got a {}", other.type_name()), Some("ax = axes(...)".into())),
    }
}

fn axes(it: &mut Interp, kind: &'static str, a: &mut Args) -> R<Value> {
    let th = it.scene().theme.clone();
    let (xr, yr) = match kind {
        "number_line" => {
            let xr = match a.arg(0, "x_range") {
                Some(v) => it.range_of(&v)?,
                None => (-5.0, 5.0, Some(1.0)),
            };
            (xr, (0.0, 0.0, Some(1.0)))
        }
        _ => {
            let (dx, dy) = if kind == "plane" { ((-8.0, 8.0), (-5.0, 5.0)) } else { ((-5.0, 5.0), (-3.0, 3.0)) };
            let xr = match a.arg(0, "x_range") {
                Some(v) => it.range_of(&v)?,
                None => (dx.0, dx.1, Some(1.0)),
            };
            let yr = match a.arg(1, "y_range") {
                Some(v) => it.range_of(&v)?,
                None => (dy.0, dy.1, Some(1.0)),
            };
            (xr, yr)
        }
    };
    if xr.1 <= xr.0 || (kind != "number_line" && yr.1 <= yr.0) {
        return it.err("a range must go from a smaller to a larger number", None);
    }
    let xstep = xr.2.unwrap_or(1.0);
    let ystep = yr.2.unwrap_or(1.0);
    let (w_default, h_default) = match kind {
        "plane" => (xr.1 - xr.0, yr.1 - yr.0),
        "number_line" => (10.0, 0.0),
        _ => (10.0, 6.0),
    };
    let width = match a.opt(if kind == "number_line" { "length" } else { "width" }) {
        Some(v) => it.num(&v)?,
        None => w_default,
    };
    let height = it.num_opt_pub(a, "height", h_default)?;
    let numbers = it.bool_opt_pub(a, "numbers", kind != "plane")?;
    let tips = it.bool_opt_pub(a, "tips", kind == "axes")?;
    let grid = it.bool_opt_pub(a, "grid", kind == "plane")?;
    let x_label = it.str_opt_pub(a, "x_label")?;
    let y_label = it.str_opt_pub(a, "y_label")?;
    let color = it.color_opt_pub(a, "color")?.unwrap_or(if kind == "plane" { th.muted } else { th.fg });
    let num_size = it.num_opt_pub(a, "number_size", 34.0)?;
    let sx = width / (xr.1 - xr.0);
    let sy = if kind == "number_line" { sx } else { height / (yr.1 - yr.0) };
    // cross point of the axes in axis coordinates
    let cx = 0.0f64.clamp(xr.0, xr.1);
    let cy = 0.0f64.clamp(yr.0, yr.1);
    let origin = p(-width / 2.0 - xr.0 * sx, -height / 2.0 - yr.0 * sy);
    let map = AxesMap { x_range: (xr.0, xr.1), y_range: (yr.0, yr.1), origin, sx, sy, log_x: false, log_y: false };
    let line_st = Style::stroke(color, if kind == "plane" { 3.0 } else { 3.5 });
    let mut parts = Vec::new();
    if grid {
        let gst = Style::stroke(th.grid, 2.0);
        for x in ticks(xr.0, xr.1, xstep) {
            if (x - cx).abs() < 1e-9 && kind != "plane" {
                continue;
            }
            parts.push(Part::new(geom::polygon_path(&[map.c2p(x, yr.0), map.c2p(x, yr.1)], false), gst.clone()));
        }
        for y in ticks(yr.0, yr.1, ystep) {
            if (y - cy).abs() < 1e-9 && kind != "plane" {
                continue;
            }
            parts.push(Part::new(geom::polygon_path(&[map.c2p(xr.0, y), map.c2p(xr.1, y)], false), gst.clone()));
        }
    }
    let x0 = map.c2p(xr.0, cy);
    let x1 = map.c2p(xr.1, cy);
    let ext = if tips { 0.25 } else { 0.0 };
    if tips {
        parts.extend(shapes::arrow(x0, x1 + p(ext, 0.0), &line_st, false, Some(0.2)));
    } else {
        parts.push(Part::new(geom::polygon_path(&[x0, x1], false), line_st.clone()));
    }
    if kind != "number_line" {
        let y0 = map.c2p(cx, yr.0);
        let y1 = map.c2p(cx, yr.1);
        if tips {
            parts.extend(shapes::arrow(y0, y1 + p(0.0, ext), &line_st, false, Some(0.2)));
        } else {
            parts.push(Part::new(geom::polygon_path(&[y0, y1], false), line_st.clone()));
        }
    }
    if kind != "plane" {
        let tick_st = Style::stroke(color, 3.0);
        let tl = 0.08;
        for x in ticks(xr.0, xr.1, xstep) {
            if (x - cx).abs() < 1e-9 && kind == "axes" {
                continue;
            }
            let q = map.c2p(x, cy);
            parts.push(Part::new(geom::polygon_path(&[q + p(0.0, -tl), q + p(0.0, tl)], false), tick_st.clone()));
            if numbers {
                let lp = tex_parts(it, &tick_label(x, xstep), num_size, color)?;
                let lb = parts_bbox(&lp);
                parts.extend(centered(lp, q + p(0.0, -tl - 0.12 - lb.height() / 2.0)));
            }
        }
        if kind == "axes" {
            for y in ticks(yr.0, yr.1, ystep) {
                if (y - cy).abs() < 1e-9 {
                    continue;
                }
                let q = map.c2p(cx, y);
                parts.push(Part::new(geom::polygon_path(&[q + p(-tl, 0.0), q + p(tl, 0.0)], false), tick_st.clone()));
                if numbers {
                    let lp = tex_parts(it, &tick_label(y, ystep), num_size, color)?;
                    let lb = parts_bbox(&lp);
                    parts.extend(centered(lp, q + p(-tl - 0.12 - lb.width() / 2.0, 0.0)));
                }
            }
        }
    }
    let label_size = it.num_opt_pub(a, "label_size", 36.0)?;
    if let Some(xl) = x_label {
        let lp = tex_parts(it, &xl, label_size, color)?;
        let lb = parts_bbox(&lp);
        let q = x1 + p(ext + 0.15 + lb.width() / 2.0, 0.0);
        parts.extend(centered(lp, q));
    }
    if let Some(yl) = y_label {
        let lp = tex_parts(it, &yl, label_size, color)?;
        let lb = parts_bbox(&lp);
        let q = map.c2p(cx, yr.1) + p(0.0, ext + 0.15 + lb.height() / 2.0);
        parts.extend(centered(lp, q));
    }
    // placement moves the parts and the coordinate map together
    let shift_origin = match a.opt("at") {
        Some(v) => Some(it.point(&v)?),
        None => None,
    };
    if let Some(at) = shift_origin {
        translate_parts(&mut parts, at);
    }
    let mut map = map;
    let b0 = parts_bbox(&parts).center();
    let c = finish_parts(it, a, &mut parts)?;
    let d = parts_bbox(&parts).center() - b0;
    map.origin = map.origin + d + shift_origin.unwrap_or(P::ZERO);
    let v = make(it, kind, parts, c, None, None, vec![]);
    if let Value::Obj(id) = v {
        it.scene_mut().objects[id].axes = Some(map);
    }
    Ok(v)
}

/// Sample `f` over [a, b]; breaks the curve where values are not finite or jump far
/// outside the visible range.
fn sample(it: &mut Interp, f: &Value, a: f64, b: f64, n: usize, map: &AxesMap, clip: bool) -> R<Vec<Vec<P>>> {
    let mut pts: Vec<Option<(f64, f64)>> = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let x = a + (b - a) * i as f64 / n as f64;
        let y = it.call_value(f, vec![(None, Value::Num(x))])?;
        let y = it.num(&y)?;
        pts.push(if y.is_finite() { Some((x, y)) } else { None });
    }
    let (ylo, yhi) = if clip { map.y_range } else { (f64::NEG_INFINITY, f64::INFINITY) };
    let inside = |y: f64| y >= ylo && y <= yhi;
    let mut runs: Vec<Vec<P>> = Vec::new();
    let mut cur: Vec<P> = Vec::new();
    let flush = |cur: &mut Vec<P>, runs: &mut Vec<Vec<P>>| {
        if cur.len() > 1 {
            runs.push(std::mem::take(cur));
        }
        cur.clear();
    };
    for i in 0..pts.len() {
        let Some((x, y)) = pts[i] else {
            flush(&mut cur, &mut runs);
            continue;
        };
        let prev = if i > 0 { pts[i - 1] } else { None };
        match (prev, inside(y)) {
            (_, true) if !cur.is_empty() => cur.push(map.c2p(x, y)),
            (Some((px, py)), true) => {
                // entering the visible range: start at the crossing
                let edge = if py > yhi { yhi } else { ylo };
                let k = (edge - py) / (y - py);
                if k.is_finite() && (0.0..=1.0).contains(&k) {
                    cur.push(map.c2p(px + (x - px) * k, edge));
                }
                cur.push(map.c2p(x, y));
            }
            (None, true) => cur.push(map.c2p(x, y)),
            (prev, false) => {
                if let (Some((px, py)), false) = (prev, cur.is_empty()) {
                    let edge = if y > yhi { yhi } else { ylo };
                    let k = (edge - py) / (y - py);
                    if k.is_finite() && (0.0..=1.0).contains(&k) {
                        cur.push(map.c2p(px + (x - px) * k, edge));
                    }
                }
                flush(&mut cur, &mut runs);
            }
        }
    }
    flush(&mut cur, &mut runs);
    Ok(runs)
}

fn identity_map() -> AxesMap {
    AxesMap { x_range: (-7.0, 7.0), y_range: (-4.0, 4.0), origin: P::ZERO, sx: 1.0, sy: 1.0, log_x: false, log_y: false }
}

/// Axes argument (optional) followed by a function.
fn axes_and_fn(it: &mut Interp, a: &mut Args) -> R<(Option<ObjId>, AxesMap, Value, usize)> {
    let first = a.arg(0, "ax");
    match first {
        Some(Value::Obj(_)) => {
            let (id, map) = get_axes(it, &first.unwrap())?;
            let f = match a.arg(1, "f") {
                Some(f) => f,
                None => return it.err(format!("{}() needs a function, e.g. x => x^2", a.fname), None),
            };
            Ok((Some(id), map, f, 2))
        }
        Some(f @ (Value::Func(_) | Value::Builtin(_))) => Ok((None, identity_map(), f, 1)),
        Some(other) => it.err(format!("{}() expected axes or a function, got a {}", a.fname, other.type_name()), None),
        None => it.err(format!("{}() needs a function, e.g. plot(ax, x => x^2)", a.fname), None),
    }
}

fn world(it: &mut Interp, ax: Option<ObjId>, parts: &mut [Part]) {
    if let Some(id) = ax {
        let t = it.t;
        let xf = it.scene().world_xf(id, t);
        if !xf.is_identity() {
            crate::scene::transform_parts(parts, &xf);
        }
    }
}

fn plot(it: &mut Interp, kind: &'static str, a: &mut Args) -> R<Value> {
    let blue = it.named("blue");
    let (ax, map, f, _) = if kind == "plot" {
        axes_and_fn(it, a)?
    } else {
        let f = match a.arg(0, "f") {
            Some(f) => f,
            None => return it.err("parametric() needs a function t => (x, y)", None),
        };
        let ax = match a.opt("ax") {
            Some(v) => {
                let (id, m) = get_axes(it, &v)?;
                (Some(id), m)
            }
            None => (None, identity_map()),
        };
        (ax.0, ax.1, f, 1)
    };
    let range = match a.opt(if kind == "plot" { "x_range" } else { "t_range" }) {
        Some(v) => it.range_of(&v)?,
        None => {
            if kind == "plot" {
                (map.x_range.0, map.x_range.1, None)
            } else {
                (0.0, 1.0, None)
            }
        }
    };
    let n = it.num_opt_pub(a, "samples", 160.0)?.clamp(4.0, 5000.0) as usize;
    let mut st = shape_style(it, a, blue, false)?;
    if !a.has("width") {
        st.stroke_width = 5.0;
    }
    let runs = if kind == "plot" {
        sample(it, &f, range.0, range.1, n, &map, true)?
    } else {
        let mut pts = Vec::new();
        for i in 0..=n {
            let t = range.0 + (range.1 - range.0) * i as f64 / n as f64;
            let v = it.call_value(&f, vec![(None, Value::Num(t))])?;
            let q = it.point(&v)?;
            pts.push(map.c2p(q.x, q.y));
        }
        vec![pts]
    };
    let mut path = geom::Path::new();
    for r in runs {
        path.append(&geom::polygon_path(&r, false));
    }
    let mut parts = vec![Part::new(path, st)];
    world(it, ax, &mut parts);
    let c = finish_parts(it, a, &mut parts)?;
    Ok(make(it, kind, parts, c, None, None, vec![]))
}

fn area(it: &mut Interp, a: &mut Args) -> R<Value> {
    let blue = it.named("blue");
    let (ax, map, f, _) = axes_and_fn(it, a)?;
    let (x0, x1, _) = match a.opt("x_range") {
        Some(v) => it.range_of(&v)?,
        None => (map.x_range.0, map.x_range.1, None),
    };
    let g = a.opt("g");
    let n = 120;
    let color = it.color_opt_pub(a, "color")?.unwrap_or(blue);
    let opacity = it.num_opt_pub(a, "opacity", 0.35)? as f32;
    let mut top = Vec::new();
    let mut bot = Vec::new();
    for i in 0..=n {
        let x = x0 + (x1 - x0) * i as f64 / n as f64;
        let y = it.call_value(&f, vec![(None, Value::Num(x))])?;
        let y = it.num(&y)?;
        let y2 = match &g {
            Some(gf) => {
                let v = it.call_value(gf, vec![(None, Value::Num(x))])?;
                it.num(&v)?
            }
            None => 0.0,
        };
        if y.is_finite() && y2.is_finite() {
            top.push(map.c2p(x, y));
            bot.push(map.c2p(x, y2));
        }
    }
    bot.reverse();
    top.extend(bot);
    let style = Style { fill: Some(Paint::Solid(color)), fill_opacity: opacity, stroke: None, ..Style::default() };
    let mut parts = vec![Part::new(geom::polygon_path(&top, true), style)];
    world(it, ax, &mut parts);
    let c = finish_parts(it, a, &mut parts)?;
    Ok(make(it, "area", parts, c, None, None, vec![]))
}

fn riemann(it: &mut Interp, a: &mut Args) -> R<Value> {
    let (ax, map, f, _) = axes_and_fn(it, a)?;
    let (x0, x1, _) = match a.opt("x_range") {
        Some(v) => it.range_of(&v)?,
        None => (map.x_range.0, map.x_range.1, None),
    };
    let n = it.num_opt_pub(a, "n", 8.0)?.round().clamp(1.0, 2000.0) as usize;
    let method = it.str_opt_pub(a, "method")?.unwrap_or_else(|| "left".into());
    let frac = match method.as_str() {
        "left" => 0.0,
        "right" => 1.0,
        "mid" | "middle" => 0.5,
        _ => return it.err(format!("unknown method '{method}'"), Some("use left, right or mid".into())),
    };
    let c0 = it.named("blue");
    let c1 = it.named("teal");
    let (ca, cb) = match a.opt("colors") {
        Some(v) => {
            let l = it.list_of(&v)?;
            if l.len() != 2 {
                return it.err("colors= needs two colours, e.g. colors=[blue, green]", None);
            }
            (it.color_of(&l[0])?, it.color_of(&l[1])?)
        }
        None => (c0, c1),
    };
    let opacity = it.num_opt_pub(a, "opacity", 0.75)? as f32;
    let stroke = it.bg_color();
    let dx = (x1 - x0) / n as f64;
    let mut parts = Vec::new();
    for i in 0..n {
        let xa = x0 + dx * i as f64;
        let xs = xa + dx * frac;
        let y = it.call_value(&f, vec![(None, Value::Num(xs))])?;
        let y = it.num(&y)?;
        if !y.is_finite() {
            continue;
        }
        let pa = map.c2p(xa, 0.0);
        let pb = map.c2p(xa + dx, y);
        let t = if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 };
        let style = Style {
            fill: Some(Paint::Solid(ca.lerp(cb, t))),
            fill_opacity: opacity,
            stroke: Some(Paint::Solid(stroke)),
            stroke_width: if n > 60 { 0.0 } else { 2.0 },
            ..Style::default()
        };
        let (min, max) = (p(pa.x.min(pb.x), pa.y.min(pb.y)), p(pa.x.max(pb.x), pa.y.max(pb.y)));
        parts.push(Part::new(geom::rect_path(min, max), style));
    }
    world(it, ax, &mut parts);
    let c = finish_parts(it, a, &mut parts)?;
    Ok(make(it, "riemann", parts, c, None, None, vec![]))
}

fn tangent(it: &mut Interp, a: &mut Args) -> R<Value> {
    let (ax, map, f, next) = axes_and_fn(it, a)?;
    let x = match a.arg(next, "x") {
        Some(v) => it.num(&v)?,
        None => return it.err("tangent() needs the x position: tangent(ax, f, x)", None),
    };
    let len = it.num_opt_pub(a, "length", 4.0)?;
    let yellow = it.named("yellow");
    let st = shape_style(it, a, yellow, false)?;
    let h = 1e-4 * (1.0 + x.abs());
    let ev = |it: &mut Interp, x: f64| -> R<f64> {
        let v = it.call_value(&f, vec![(None, Value::Num(x))])?;
        it.num(&v)
    };
    let y = ev(it, x)?;
    let ya = ev(it, x - h)?;
    let yb = ev(it, x + h)?;
    let q = map.c2p(x, y);
    let d = (map.c2p(x + h, yb) - map.c2p(x - h, ya)).norm();
    let (pa, pb) = (q - d * (len / 2.0), q + d * (len / 2.0));
    let mut parts = vec![Part::new(geom::polygon_path(&[pa, pb], false), st)];
    world(it, ax, &mut parts);
    let c = finish_parts(it, a, &mut parts)?;
    Ok(make(it, "line", parts, c, None, None, vec![pa.x, pa.y, pb.x, pb.y]))
}

fn vector_field(it: &mut Interp, a: &mut Args) -> R<Value> {
    let f = match a.arg(0, "f") {
        Some(f) => f,
        None => return it.err("vector_field() needs a function (x, y) => (dx, dy)", None),
    };
    let (ax, map) = match a.opt("ax") {
        Some(v) => {
            let (id, m) = get_axes(it, &v)?;
            (Some(id), m)
        }
        None => (None, identity_map()),
    };
    let fu = it.scene().frame_units();
    let xr = match a.opt("x_range") {
        Some(v) => it.range_of(&v)?,
        None => (-(fu.0 / 2.0).floor(), (fu.0 / 2.0).floor(), Some(1.0)),
    };
    let yr = match a.opt("y_range") {
        Some(v) => it.range_of(&v)?,
        None => (-(fu.1 / 2.0).floor(), (fu.1 / 2.0).floor(), Some(1.0)),
    };
    let step_x = xr.2.unwrap_or(1.0);
    let step_y = yr.2.unwrap_or(1.0);
    let k = it.num_opt_pub(a, "length", 0.45)?;
    let names = ["blue", "teal", "green", "yellow", "orange", "red"];
    let palette: Vec<Color> = names.iter().map(|n| it.named(n)).collect();
    let mut entries = Vec::new();
    let mut max_mag: f64 = 1e-9;
    for x in ticks(xr.0, xr.1, step_x) {
        for y in ticks(yr.0, yr.1, step_y) {
            let v = it.call_value(&f, vec![(None, Value::Num(x)), (None, Value::Num(y))])?;
            let d = it.point(&v)?;
            if !d.x.is_finite() || !d.y.is_finite() {
                continue;
            }
            max_mag = max_mag.max(d.len());
            entries.push((x, y, d));
        }
    }
    let cell = (step_x * map.sx).min(step_y * map.sy);
    let mut parts = Vec::new();
    for (x, y, d) in entries {
        let mag = d.len();
        if mag < 1e-9 {
            continue;
        }
        let rel = mag / max_mag;
        let t = (rel * (palette.len() - 1) as f64).clamp(0.0, (palette.len() - 1) as f64 - 1e-9);
        let i = t.floor() as usize;
        let col = palette[i].lerp(palette[(i + 1).min(palette.len() - 1)], (t - i as f64) as f32);
        let len = (cell * 0.85).min(cell * k * (0.35 + 1.3 * rel));
        let c = map.c2p(x, y);
        let dir = p(d.x * map.sx, d.y * map.sy).norm();
        let st = Style::stroke(col, 3.0);
        parts.extend(shapes::arrow(c - dir * (len / 2.0), c + dir * (len / 2.0), &st, false, Some((len * 0.35).min(0.14))));
    }
    world(it, ax, &mut parts);
    let c = finish_parts(it, a, &mut parts)?;
    Ok(make(it, "vector_field", parts, c, None, None, vec![]))
}

fn bar_chart(it: &mut Interp, a: &mut Args) -> R<Value> {
    let vals_v = match a.arg(0, "values") {
        Some(v) => v,
        None => return it.err("bar_chart() needs a list of values", None),
    };
    let l = it.list_of(&vals_v)?;
    let vals: Vec<f64> = l.iter().map(|v| it.num(v)).collect::<R<_>>()?;
    if vals.is_empty() {
        return it.err("bar_chart() needs at least one value", None);
    }
    let labels: Vec<String> = match a.opt("labels") {
        Some(v) => {
            let l = it.list_of(&v)?;
            l.iter().map(|x| it.str_of(x)).collect::<R<_>>()?
        }
        None => Vec::new(),
    };
    let width = it.num_opt_pub(a, "width", 9.0)?;
    let height = it.num_opt_pub(a, "height", 5.0)?;
    let vmax = match a.opt("max") {
        Some(v) => it.num(&v)?,
        None => vals.iter().cloned().fold(0.0, f64::max).max(1e-9),
    };
    let show_values = it.bool_opt_pub(a, "numbers", false)?;
    let colors: Vec<Color> = match a.opt("colors") {
        Some(v) => {
            let l = it.list_of(&v)?;
            l.iter().map(|x| it.color_of(x)).collect::<R<_>>()?
        }
        None => vec![it.named("blue"), it.named("teal")],
    };
    let th = it.scene().theme.clone();
    let n = vals.len();
    let slot = width / n as f64;
    let bw = slot * 0.7;
    let x0 = -width / 2.0;
    let y0 = -height / 2.0;
    let mut items = Vec::new();
    let mut bar_parts_all = Vec::new();
    for (i, v) in vals.iter().enumerate() {
        let h = (v / vmax).max(0.0) * height;
        let cx = x0 + slot * (i as f64 + 0.5);
        let t = if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 };
        let col = if colors.len() == n {
            colors[i]
        } else if colors.len() >= 2 {
            colors[0].lerp(colors[colors.len() - 1], t)
        } else {
            colors[0]
        };
        let path = geom::round_rect_path(p(cx - bw / 2.0, y0), p(cx + bw / 2.0, y0 + h.max(0.001)), (bw * 0.08).min(h / 2.0).max(0.0));
        let mut parts = vec![Part::new(path, Style { fill: Some(Paint::Solid(col)), stroke: None, ..Style::default() })];
        if show_values {
            let lp = tex_parts(it, &fmt_num(*v, None), 28.0, th.fg)?;
            let lb = parts_bbox(&lp);
            parts.extend(centered(lp, p(cx, y0 + h + 0.12 + lb.height() / 2.0)));
        }
        bar_parts_all.push(parts);
    }
    for parts in bar_parts_all {
        items.push(make(it, "bar", parts, Common { z: 0.0, fixed: false }, None, None, vec![]));
    }
    let mut base = vec![Part::new(geom::polygon_path(&[p(x0 - 0.1, y0), p(-x0 + 0.1, y0)], false), Style::stroke(th.muted, 3.0))];
    for (i, lab) in labels.iter().enumerate().take(n) {
        let lp = text_parts(lab, 26.0, th.muted);
        let lb = parts_bbox(&lp);
        base.extend(centered(lp, p(x0 + slot * (i as f64 + 0.5), y0 - 0.15 - lb.height() / 2.0)));
    }
    items.push(make(it, "bar_axis", base, Common { z: 0.0, fixed: false }, None, None, vec![]));
    let z = it.num_opt_pub(a, "z", 0.0)?;
    let g = make_group(it, "bar_chart", items, Common { z, fixed: false })?;
    if let Value::Obj(id) = g {
        it.scene_mut().objects[id].meta = vec![n as f64];
    }
    place_object(it, a, &g)?;
    Ok(g)
}

fn text_parts(s: &str, size: f64, color: Color) -> Vec<Part> {
    let lay = crate::text::layout(s, crate::text::TextFont::Sans, size / 135.0, crate::text::Align::Center, 1.2, color);
    lay.parts
}

fn graph(it: &mut Interp, kind: &'static str, a: &mut Args) -> R<Value> {
    let verts = match a.arg(0, "vertices") {
        Some(v) => v,
        None => return it.err(format!("{kind}() needs vertices: a count or a list of labels"), Some("graph(4, edges=[(0, 1), (1, 2), (2, 3)])".into())),
    };
    let mut labels: Vec<String> = match &verts {
        Value::List(l) => l.iter().map(|x| it.str_of(x)).collect::<R<_>>()?,
        v => {
            let n = it.num(v)?.round().max(0.0) as usize;
            (0..n).map(|i| i.to_string()).collect()
        }
    };
    let n = labels.len();
    // labels= is either true/false (show the vertex names) or a list of names
    let show_labels = match a.opt("labels") {
        Some(Value::List(l)) => {
            if l.len() != n {
                return it.err(format!("labels= has {} names but the graph has {n} vertices", l.len()), None);
            }
            labels = l.iter().map(|x| it.str_of(x)).collect::<R<_>>()?;
            true
        }
        Some(v) => it.truthy(&v)?,
        None => true,
    };
    if n == 0 || n > 500 {
        return it.err("a graph needs between 1 and 500 vertices", None);
    }
    let edges: Vec<(usize, usize)> = match a.arg(1, "edges") {
        Some(v) => {
            let l = it.list_of(&v)?;
            let mut out = Vec::new();
            for e in l.iter() {
                let q = it.point(e)?;
                let (i, j) = (q.x as usize, q.y as usize);
                if i >= n || j >= n || q.x < 0.0 || q.y < 0.0 {
                    return it.err(format!("edge ({}, {}) refers to a vertex that does not exist (there are {n})", q.x, q.y), None);
                }
                out.push((i, j));
            }
            out
        }
        None => Vec::new(),
    };
    let layout = it.str_opt_pub(a, "layout")?.unwrap_or_else(|| if kind == "tree" { "tree".into() } else { "circle".into() });
    let radius = it.num_opt_pub(a, "radius", 2.6)?;
    let node_r = it.num_opt_pub(a, "node_radius", 0.32)?;
    let directed = it.bool_opt_pub(a, "directed", false)?;
    let root = it.num_opt_pub(a, "root", 0.0)? as usize;
    let gap_x = it.num_opt_pub(a, "gap_x", 1.2)?;
    let gap_y = it.num_opt_pub(a, "gap_y", 1.3)?;
    let positions: Vec<P> = match a.opt("positions") {
        Some(v) => {
            let l = it.list_of(&v)?;
            if l.len() != n {
                return it.err(format!("positions= has {} points but the graph has {n} vertices", l.len()), None);
            }
            l.iter().map(|x| it.point(x)).collect::<R<_>>()?
        }
        None => match layout.as_str() {
            "circle" => (0..n)
                .map(|i| {
                    let ang = core::f64::consts::FRAC_PI_2 - i as f64 * core::f64::consts::TAU / n as f64;
                    p(radius * crate::m::cos(ang), radius * crate::m::sin(ang))
                })
                .collect(),
            "tree" => tree_layout(n, &edges, root.min(n - 1), gap_x, gap_y),
            "line" => (0..n).map(|i| p((i as f64 - (n - 1) as f64 / 2.0) * gap_x, 0.0)).collect(),
            other => return it.err(format!("unknown layout '{other}'"), Some("use circle, tree or line, or give positions=[...]".into())),
        },
    };
    let th = it.scene().theme.clone();
    let color = it.color_opt_pub(a, "color")?.unwrap_or(it.named("blue"));
    let edge_color = it.color_opt_pub(a, "edge_color")?.unwrap_or(th.muted);
    let fill = it.color_opt_pub(a, "fill")?.unwrap_or(th.bg);
    let label_size = it.num_opt_pub(a, "label_size", 32.0)?;
    let mut items = Vec::new();
    for (i, q) in positions.iter().enumerate() {
        let st = Style { fill: Some(Paint::Solid(fill)), fill_opacity: 1.0, stroke: Some(Paint::Solid(color)), stroke_width: 4.0, ..Style::default() };
        let mut parts = vec![Part::new(geom::circle_path(*q, node_r), st)];
        if show_labels {
            let lp = tex_parts(it, &labels[i], label_size, th.fg)?;
            parts.extend(centered(lp, *q));
        }
        items.push(make(it, "node", parts, Common { z: 1.0, fixed: false }, Some(labels[i].clone()), None, vec![]));
    }
    for (i, j) in &edges {
        let (qa, qb) = (positions[*i], positions[*j]);
        let d = (qb - qa).norm();
        let (pa, pb) = (qa + d * node_r, qb - d * node_r);
        let st = Style::stroke(edge_color, 3.5);
        let parts = if directed { shapes::arrow(pa, pb, &st, false, Some(0.18)) } else { vec![Part::new(geom::polygon_path(&[pa, pb], false), st)] };
        items.push(make(it, if directed { "arrow" } else { "line" }, parts, Common { z: 0.0, fixed: false }, None, None, vec![pa.x, pa.y, pb.x, pb.y]));
    }
    let g = make_group(it, kind, items, Common { z: 0.0, fixed: false })?;
    if let Value::Obj(id) = g {
        it.scene_mut().objects[id].meta = vec![n as f64];
    }
    place_object(it, a, &g)?;
    Ok(g)
}

/// Layered tree drawing: depth from the root sets y, leaves are spread evenly in x.
fn tree_layout(n: usize, edges: &[(usize, usize)], root: usize, gx: f64, gy: f64) -> Vec<P> {
    let mut children = vec![Vec::new(); n];
    let mut seen = vec![false; n];
    let mut order = vec![root];
    seen[root] = true;
    let mut k = 0;
    while k < order.len() {
        let u = order[k];
        for (a, b) in edges {
            let v = if *a == u {
                *b
            } else if *b == u {
                *a
            } else {
                continue;
            };
            if !seen[v] {
                seen[v] = true;
                children[u].push(v);
                order.push(v);
            }
        }
        k += 1;
    }
    let mut pos = vec![P::ZERO; n];
    let mut next_x = 0.0;
    fn place(u: usize, depth: usize, children: &[Vec<usize>], pos: &mut [P], next_x: &mut f64, gx: f64, gy: f64) {
        if children[u].is_empty() {
            pos[u] = p(*next_x, -(depth as f64) * gy);
            *next_x += gx;
            return;
        }
        for &c in &children[u] {
            place(c, depth + 1, children, pos, next_x, gx, gy);
        }
        let first = pos[children[u][0]].x;
        let last = pos[*children[u].last().unwrap()].x;
        pos[u] = p((first + last) / 2.0, -(depth as f64) * gy);
    }
    place(root, 0, &children, &mut pos, &mut next_x, gx, gy);
    // vertices not reachable from the root go in a row underneath
    let max_depth = pos.iter().map(|q| -q.y).fold(0.0, f64::max);
    for (i, s) in seen.iter().enumerate() {
        if !s {
            pos[i] = p(next_x, -(max_depth + gy));
            next_x += gx;
        }
    }
    let mut b = BBox::EMPTY;
    for q in &pos {
        b.add(*q);
    }
    let c = b.center();
    pos.iter().map(|q| *q - c).collect()
}

fn table(it: &mut Interp, a: &mut Args) -> R<Value> {
    let rows_v = match a.arg(0, "rows") {
        Some(v) => v,
        None => return it.err("table() needs rows, e.g. table([[\"x\", \"y\"], [1, 2]])", None),
    };
    let rows = it.list_of(&rows_v)?;
    let mut cells: Vec<Vec<String>> = Vec::new();
    for r in rows.iter() {
        let l = it.list_of(r)?;
        cells.push(l.iter().map(|x| it.str_of(x)).collect::<R<_>>()?);
    }
    let nr = cells.len();
    let nc = cells.iter().map(|r| r.len()).max().unwrap_or(0);
    if nr == 0 || nc == 0 {
        return it.err("table() needs at least one cell", None);
    }
    let size = it.num_opt_pub(a, "size", 36.0)?;
    let use_tex = it.bool_opt_pub(a, "tex", true)?;
    let pad = it.num_opt_pub(a, "pad", 0.3)?;
    let th = it.scene().theme.clone();
    let color = it.color_opt_pub(a, "color")?.unwrap_or(th.fg);
    let line_color = it.color_opt_pub(a, "line_color")?.unwrap_or(th.muted);
    let mut laid: Vec<Vec<Vec<Part>>> = Vec::new();
    for r in &cells {
        let mut row = Vec::new();
        for c in 0..nc {
            let s = r.get(c).cloned().unwrap_or_default();
            let parts = if s.is_empty() {
                Vec::new()
            } else if use_tex {
                tex_parts(it, &s, size, color)?
            } else {
                text_parts(&s, size, color)
            };
            row.push(parts);
        }
        laid.push(row);
    }
    let mut col_w = vec![0.0f64; nc];
    let mut row_h = vec![0.0f64; nr];
    for (i, row) in laid.iter().enumerate() {
        for (j, parts) in row.iter().enumerate() {
            let b = parts_bbox(parts);
            if !b.is_empty() {
                col_w[j] = col_w[j].max(b.width());
                row_h[i] = row_h[i].max(b.height());
            }
        }
    }
    let em = size / 135.0;
    let col_w: Vec<f64> = col_w.iter().map(|w| w.max(em) + 2.0 * pad).collect();
    let row_h: Vec<f64> = row_h.iter().map(|h| h.max(em * 0.8) + 1.4 * pad).collect();
    let tw: f64 = col_w.iter().sum();
    let thh: f64 = row_h.iter().sum();
    let mut items = Vec::new();
    let mut y = thh / 2.0;
    for (i, row) in laid.into_iter().enumerate() {
        let mut x = -tw / 2.0;
        for (j, parts) in row.into_iter().enumerate() {
            let c = p(x + col_w[j] / 2.0, y - row_h[i] / 2.0);
            let parts = centered(parts, c);
            items.push(make(it, "cell", parts, Common { z: 0.0, fixed: false }, Some(cells[i].get(j).cloned().unwrap_or_default()), Some(size), vec![]));
            x += col_w[j];
        }
        y -= row_h[i];
    }
    let st = Style::stroke(line_color, 3.0);
    let mut lines = Vec::new();
    let mut y = thh / 2.0;
    for (i, h) in row_h.iter().enumerate() {
        y -= h;
        if i + 1 < nr {
            lines.push(Part::new(geom::polygon_path(&[p(-tw / 2.0, y), p(tw / 2.0, y)], false), st.clone()));
        }
    }
    let mut x = -tw / 2.0;
    for (j, w) in col_w.iter().enumerate() {
        x += w;
        if j + 1 < nc {
            lines.push(Part::new(geom::polygon_path(&[p(x, thh / 2.0), p(x, -thh / 2.0)], false), st.clone()));
        }
    }
    items.push(make(it, "table_lines", lines, Common { z: 0.0, fixed: false }, None, None, vec![]));
    let g = make_group(it, "table", items, Common { z: 0.0, fixed: false })?;
    if let Value::Obj(id) = g {
        it.scene_mut().objects[id].meta = vec![nr as f64, nc as f64];
    }
    place_object(it, a, &g)?;
    Ok(g)
}

// small helpers that builtins keeps private
impl<'a> Interp<'a> {
    pub fn num_opt_pub(&mut self, a: &mut Args, key: &'static str, d: f64) -> R<f64> {
        match a.opt(key) {
            Some(v) => self.num(&v),
            None => Ok(d),
        }
    }
    pub fn bool_opt_pub(&mut self, a: &mut Args, key: &'static str, d: bool) -> R<bool> {
        match a.opt(key) {
            Some(v) => self.truthy(&v),
            None => Ok(d),
        }
    }
    pub fn str_opt_pub(&mut self, a: &mut Args, key: &'static str) -> R<Option<String>> {
        match a.opt(key) {
            Some(v) => Ok(Some(self.str_of(&v)?)),
            None => Ok(None),
        }
    }
    pub fn color_opt_pub(&mut self, a: &mut Args, key: &'static str) -> R<Option<Color>> {
        match a.opt(key) {
            Some(v) => Ok(Some(self.color_of(&v)?)),
            None => Ok(None),
        }
    }
    pub fn bg_color(&self) -> Color {
        self.scene().bg
    }
}
