//! Built-in functions: shapes, text, animations, math helpers.

use super::interp::{fmt_num, Interp, R};
use super::value::*;
use crate::color::{named_color, Color, Theme, ThemeKind};
use crate::ease::Ease;
use crate::geom::{self, p, Affine, BBox, P};
use crate::m;
use crate::raster::{Cap, Paint};
use crate::scene::{parts_bbox, transform_parts, translate_parts, Aspect, Content, DynGeo, ObjId, Object, Part, Scene, Style};
use crate::shapes;
use std::rc::Rc;

/// Every built-in function name (used for lookups, suggestions and the spec).
pub const NAMES: &[&str] = &[
    // scene and values
    "scene",
    "value",
    "set",
    "play",
    "wait",
    // shapes
    "circle",
    "dot",
    "ellipse",
    "rect",
    "square",
    "polygon",
    "regular_polygon",
    "line",
    "arrow",
    "double_arrow",
    "vector",
    "arc",
    "sector",
    "curve",
    "brace",
    "angle",
    "group",
    "copy",
    // text
    "text",
    "tex",
    "number",
    // math objects
    "axes",
    "number_line",
    "plane",
    "plot",
    "parametric",
    "area",
    "riemann",
    "tangent",
    "vector_field",
    "bar_chart",
    "graph",
    "tree",
    "table",
    // animations
    "create",
    "write",
    "uncreate",
    "fade_in",
    "fade_out",
    "grow",
    "shrink",
    "show",
    "hide",
    "move",
    "shift",
    "rotate",
    "scale",
    "recolor",
    "indicate",
    "circumscribe",
    "highlight",
    "flash",
    "morph",
    "camera",
    "apply_matrix",
    // math
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "atan2",
    "sinh",
    "cosh",
    "tanh",
    "sqrt",
    "abs",
    "exp",
    "ln",
    "log",
    "log10",
    "log2",
    "floor",
    "ceil",
    "round",
    "min",
    "max",
    "clamp",
    "lerp",
    "sign",
    "mod",
    "factorial",
    "choose",
    "random",
    // points, colours, lists, strings
    "point",
    "polar",
    "dist",
    "angle_of",
    "rotated",
    "norm",
    "midpoint",
    "rgb",
    "mix",
    "len",
    "range",
    "reverse",
    "sum",
    "append",
    "swap",
    "str",
    "fmt",
];

pub fn builtin_name(name: &str) -> Option<&'static str> {
    NAMES.iter().copied().find(|n| *n == name)
}

pub fn all_names() -> &'static [&'static str] {
    NAMES
}

/// Call arguments with tracking of which named options were used.
pub struct Args {
    pub fname: &'static str,
    pub pos: Vec<Value>,
    named: Vec<(String, Value, bool)>,
    asked: Vec<&'static str>,
    pos_used: usize,
}

impl Args {
    pub fn new(fname: &'static str, vals: Vec<(Option<String>, Value)>) -> Args {
        let mut pos = Vec::new();
        let mut named = Vec::new();
        for (n, v) in vals {
            match n {
                Some(n) => named.push((n, v, false)),
                None => pos.push(v),
            }
        }
        Args { fname, pos, named, asked: Vec::new(), pos_used: 0 }
    }
    /// A named option.
    pub fn opt(&mut self, key: &'static str) -> Option<Value> {
        self.asked.push(key);
        for e in self.named.iter_mut() {
            if e.0 == key {
                e.2 = true;
                return Some(e.1.clone());
            }
        }
        None
    }
    /// Positional argument `i`, which may also be given by name.
    pub fn arg(&mut self, i: usize, key: &'static str) -> Option<Value> {
        if let Some(v) = self.opt(key) {
            return Some(v);
        }
        if i < self.pos.len() {
            self.pos_used = self.pos_used.max(i + 1);
            return Some(self.pos[i].clone());
        }
        None
    }
    pub fn rest(&mut self, from: usize) -> Vec<Value> {
        self.pos_used = self.pos.len().max(self.pos_used);
        self.pos.get(from..).map(|s| s.to_vec()).unwrap_or_default()
    }
    pub fn has(&self, key: &str) -> bool {
        self.named.iter().any(|e| e.0 == key)
    }
    /// Report unknown options or extra positional arguments.
    pub fn finish(&self, it: &Interp) -> R<()> {
        for (n, _, used) in &self.named {
            if !used {
                let hint = crate::tex::symbols::suggest(n, self.asked.iter().copied()).map(|s| format!("did you mean '{s}'?")).unwrap_or_else(|| {
                    let mut opts: Vec<&str> = self.asked.clone();
                    opts.sort();
                    opts.dedup();
                    format!("options: {}", opts.join(", "))
                });
                return it.err(format!("{}() has no option '{n}'", self.fname), Some(hint));
            }
        }
        if self.pos.len() > self.pos_used {
            return it.err(
                format!("{}() got {} positional arguments, expected at most {}", self.fname, self.pos.len(), self.pos_used),
                Some("pass options by name, e.g. color=blue".into()),
            );
        }
        Ok(())
    }
}

// ---------- conversions ----------

impl<'a> Interp<'a> {
    pub fn color_of(&mut self, v: &Value) -> R<Color> {
        match v {
            Value::Color(c) => Ok(*c),
            Value::Str(s) => {
                if s.starts_with('#') {
                    Color::parse_hex(s).ok_or(()).or_else(|_| self.err(format!("invalid hex colour '{s}'"), Some("use #rgb, #rrggbb or #rrggbbaa".into())))
                } else {
                    let th = self.theme();
                    match named_color(s, &th) {
                        Some(c) => Ok(c),
                        None => {
                            let names = crate::color::color_names();
                            let hint = crate::tex::symbols::suggest(s, names.iter().copied()).map(|x| format!("did you mean '{x}'?"));
                            self.err(format!("unknown colour '{s}'"), hint)
                        }
                    }
                }
            }
            other => self.err(format!("expected a colour, got a {}", other.type_name()), Some("use a name like blue or a hex string like \"#ff8800\"".into())),
        }
    }
    pub fn str_of(&mut self, v: &Value) -> R<String> {
        match v {
            Value::Str(s) => Ok(s.to_string()),
            Value::Num(_) | Value::Tracker(_) => {
                let n = self.num(v)?;
                Ok(fmt_num(n, None))
            }
            other => self.err(format!("expected a string, got a {}", other.type_name()), None),
        }
    }
    pub fn obj_of(&mut self, v: &Value) -> R<ObjId> {
        match v {
            Value::Obj(id) => Ok(*id),
            Value::Geo(_) | Value::GeoGroup(_) => {
                self.err("this object only exists inside a dynamic object and cannot be animated", Some("create it at the top level of the script".into()))
            }
            other => self.err(format!("expected an object, got a {}", other.type_name()), None),
        }
    }
    pub fn list_of(&mut self, v: &Value) -> R<Rc<Vec<Value>>> {
        match v {
            Value::List(l) => Ok(Rc::clone(l)),
            Value::Pt(q) => Ok(Rc::new(vec![Value::Num(q.x), Value::Num(q.y)])),
            other => self.err(format!("expected a list, got a {}", other.type_name()), None),
        }
    }
    /// A (min, max[, step]) range given as a point or a list.
    pub fn range_of(&mut self, v: &Value) -> R<(f64, f64, Option<f64>)> {
        match v {
            Value::Pt(q) => Ok((q.x, q.y, None)),
            Value::List(l) if l.len() == 2 || l.len() == 3 => {
                let a = self.num(&l[0])?;
                let b = self.num(&l[1])?;
                let s = if l.len() == 3 { Some(self.num(&l[2])?) } else { None };
                if s.is_some_and(|s| s <= 0.0) {
                    return self.err("the step of a range must be positive", None);
                }
                Ok((a, b, s))
            }
            other => self.err(format!("expected a range like (-3, 3) or (-3, 3, 1), got a {}", other.type_name()), None),
        }
    }
    fn num_opt(&mut self, a: &mut Args, key: &'static str, d: f64) -> R<f64> {
        match a.opt(key) {
            Some(v) => self.num(&v),
            None => Ok(d),
        }
    }
    fn num_arg(&mut self, a: &mut Args, i: usize, key: &'static str, d: Option<f64>) -> R<f64> {
        match a.arg(i, key) {
            Some(v) => self.num(&v),
            None => match d {
                Some(d) => Ok(d),
                None => self.err(format!("{}() needs the argument '{key}'", a.fname), None),
            },
        }
    }
    fn pt_arg(&mut self, a: &mut Args, i: usize, key: &'static str) -> R<P> {
        match a.arg(i, key) {
            Some(v) => self.point(&v),
            None => self.err(format!("{}() needs the argument '{key}'", a.fname), None),
        }
    }
    fn bool_opt(&mut self, a: &mut Args, key: &'static str, d: bool) -> R<bool> {
        match a.opt(key) {
            Some(v) => self.truthy(&v),
            None => Ok(d),
        }
    }
    fn color_opt(&mut self, a: &mut Args, key: &'static str) -> R<Option<Color>> {
        match a.opt(key) {
            Some(v) => Ok(Some(self.color_of(&v)?)),
            None => Ok(None),
        }
    }
    fn str_opt(&mut self, a: &mut Args, key: &'static str) -> R<Option<String>> {
        match a.opt(key) {
            Some(v) => Ok(Some(self.str_of(&v)?)),
            None => Ok(None),
        }
    }
    pub fn fg(&self) -> Color {
        self.scene().theme.fg
    }
    pub fn named(&self, n: &str) -> Color {
        named_color(n, &self.scene().theme).unwrap_or(self.fg())
    }
}

// ---------- styles and placement ----------

/// Stroke-and-fill style for outline shapes.
pub fn shape_style(it: &mut Interp, a: &mut Args, default: Color, default_fill: bool) -> R<Style> {
    let color = it.color_opt(a, "color")?.unwrap_or(default);
    let mut st = Style::stroke(color, it.num_opt(a, "width", 4.0)?);
    let fill = a.opt("fill");
    let mut fill_paint = None;
    match fill {
        Some(Value::Bool(true)) => fill_paint = Some(Paint::Solid(color)),
        Some(Value::Bool(false)) | Some(Value::Nil) => {}
        Some(Value::List(l)) => fill_paint = Some(gradient(it, &l)?),
        Some(v) => fill_paint = Some(Paint::Solid(it.color_of(&v)?)),
        None => {
            if default_fill {
                fill_paint = Some(Paint::Solid(color));
            }
        }
    }
    if let Some(fp) = fill_paint {
        st.fill = Some(fp);
        st.fill_opacity = it.num_opt(a, "fill_opacity", 1.0)? as f32;
    } else if a.has("fill_opacity") {
        st.fill = Some(Paint::Solid(color));
        st.fill_opacity = it.num_opt(a, "fill_opacity", 1.0)? as f32;
    }
    if let Some(sv) = a.opt("stroke") {
        match sv {
            Value::Bool(false) | Value::Nil => st.stroke = None,
            v => st.stroke = Some(Paint::Solid(it.color_of(&v)?)),
        }
    }
    if let Some(dv) = a.opt("dash") {
        match dv {
            Value::Bool(false) => {}
            Value::Bool(true) => st.dash = Some((vec![0.12, 0.08], 0.0)),
            Value::List(l) => {
                let d: Vec<f64> = l.iter().map(|x| it.num(x).map(|n| n.max(0.005))).collect::<R<_>>()?;
                if d.is_empty() || d.len() % 2 != 0 {
                    return it.err("dash= needs an even number of lengths: [on, off] or [on, off, on, off]", None);
                }
                st.dash = Some((d, 0.0));
            }
            v => {
                let d = it.num(&v)?.max(0.01);
                st.dash = Some((vec![d, d * 0.7], 0.0));
            }
        }
    }
    if st.dash.is_some() {
        st.cap = Cap::Butt;
    }
    Ok(st)
}

/// Linear gradient across the shape (placeholder positions; fixed up by `fit_gradients`).
fn gradient(it: &mut Interp, l: &[Value]) -> R<Paint> {
    if l.len() < 2 {
        return it.err("a gradient needs at least two colours, e.g. fill=[blue, purple]", None);
    }
    let n = l.len() - 1;
    let mut stops = Vec::new();
    for (i, v) in l.iter().enumerate() {
        stops.push((i as f32 / n as f32, it.color_of(v)?));
    }
    Ok(Paint::Linear { p0: P { x: f64::NAN, y: 0.0 }, p1: P { x: f64::NAN, y: 0.0 }, stops })
}

/// Gradients created by `gradient` run along `dir` across each part's bounding box.
fn fit_gradients(parts: &mut [Part], dir: P) {
    for part in parts.iter_mut() {
        let b = part.path.bbox();
        let fix = |pt: &mut Option<Paint>| {
            if let Some(Paint::Linear { p0, p1, .. }) = pt {
                if p0.x.is_nan() {
                    let c = b.center();
                    let d = dir.norm();
                    let half = (b.width() * d.x.abs() + b.height() * d.y.abs()) / 2.0;
                    *p0 = c - d * half;
                    *p1 = c + d * half;
                }
            }
        };
        fix(&mut part.style.fill);
        fix(&mut part.style.stroke);
    }
}

pub struct Common {
    pub z: f64,
    pub fixed: bool,
}

/// Apply the options shared by every object (opacity, rotation, scale, placement) to
/// freshly built parts.
pub fn finish_parts(it: &mut Interp, a: &mut Args, parts: &mut [Part]) -> R<Common> {
    let gdir = match a.opt("gradient_dir") {
        Some(v) => it.point(&v)?,
        None => p(1.0, 0.0),
    };
    fit_gradients(parts, gdir);
    if let Some(v) = a.opt("opacity") {
        let o = it.num(&v)? as f32;
        for part in parts.iter_mut() {
            part.style.fill_opacity *= o;
            part.style.stroke_opacity *= o;
        }
    }
    let sc = match a.opt("scale") {
        Some(v) => Some(it.num(&v)?),
        None => None,
    };
    let rot = match a.opt("rotate") {
        Some(v) => Some(it.num(&v)?),
        None => None,
    };
    if sc.is_some() || rot.is_some() {
        let c = parts_bbox(parts).center();
        let mut xf = Affine::translate(-c);
        if let Some(k) = sc {
            xf = xf.then(Affine::scale(k, k));
        }
        if let Some(r) = rot {
            xf = xf.then(Affine::rotate(r.to_radians()));
        }
        xf = xf.then(Affine::translate(c));
        transform_parts(parts, &xf);
    }
    let b = parts_bbox(parts);
    if let Some(d) = placement(it, a, b)? {
        translate_parts(parts, d);
    }
    let z = it.num_opt(a, "z", 0.0)?;
    let fixed = it.bool_opt(a, "fixed", false)?;
    Ok(Common { z, fixed })
}

/// Offset that moves a box of the given bounds to where the options ask.
pub fn placement(it: &mut Interp, a: &mut Args, b: BBox) -> R<Option<P>> {
    if b.is_empty() {
        return Ok(None);
    }
    let buff = it.num_opt(a, "buff", 0.25)?;
    let c = b.center();
    let mut target: Option<P> = None;
    if let Some(v) = a.opt("at") {
        let mut q = it.point(&v)?;
        // anchor="left" puts the left edge (not the centre) at `at`, and so on
        if let Some(an) = a.opt("anchor") {
            let an = it.str_of(&an)?;
            let (w2, h2) = (b.width() / 2.0, b.height() / 2.0);
            for part in an.split(['_', ' ', '-']) {
                match part {
                    "left" => q.x += w2,
                    "right" => q.x -= w2,
                    "top" | "up" => q.y -= h2,
                    "bottom" | "down" => q.y += h2,
                    "center" | "centre" => {}
                    _ => return it.err(format!("unknown anchor '{an}'"), Some("use left, right, top, bottom or a pair like top_left".into())),
                }
            }
        }
        target = Some(q);
    }
    let rel = [("below", p(0.0, -1.0)), ("above", p(0.0, 1.0)), ("left_of", p(-1.0, 0.0)), ("right_of", p(1.0, 0.0))];
    for (key, dir) in rel {
        if let Some(v) = a.opt(key) {
            let ob = match &v {
                Value::Obj(_) | Value::Geo(_) | Value::GeoGroup(_) => it.obj_bbox(&v)?,
                other => {
                    let q = it.point(other)?;
                    BBox { min: q, max: q }
                }
            };
            target = Some(next_to(&b, &ob, dir, buff));
        }
    }
    if let Some(v) = a.opt("edge") {
        let e = it.str_of(&v)?;
        let fb = it.scene().frame_box();
        let (w2, h2) = (b.width() / 2.0, b.height() / 2.0);
        let base = target.unwrap_or(c);
        let mut q = base;
        let mut ok = false;
        for part in e.split(['_', ' ', '-']) {
            match part {
                "top" | "up" => {
                    q.y = fb.max.y - buff - h2;
                    ok = true;
                }
                "bottom" | "down" => {
                    q.y = fb.min.y + buff + h2;
                    ok = true;
                }
                "left" => {
                    q.x = fb.min.x + buff + w2;
                    ok = true;
                }
                "right" => {
                    q.x = fb.max.x - buff - w2;
                    ok = true;
                }
                _ => {}
            }
        }
        if !ok {
            return it.err(format!("unknown edge '{e}'"), Some("use top, bottom, left, right, top_left, top_right, bottom_left or bottom_right".into()));
        }
        target = Some(q);
    }
    let shift = match a.opt("shift") {
        Some(v) => it.point(&v)?,
        None => P::ZERO,
    };
    match target {
        Some(t) => Ok(Some(t - c + shift)),
        None if shift != P::ZERO => Ok(Some(shift)),
        None => Ok(None),
    }
}

/// Centre for a box `b` placed next to `ob` in direction `dir`.
pub fn next_to(b: &BBox, ob: &BBox, dir: P, buff: f64) -> P {
    let oc = ob.center();
    let (w2, h2) = (b.width() / 2.0, b.height() / 2.0);
    let mut q = oc;
    if dir.x > 0.0 {
        q.x = ob.max.x + buff + w2;
    } else if dir.x < 0.0 {
        q.x = ob.min.x - buff - w2;
    }
    if dir.y > 0.0 {
        q.y = ob.max.y + buff + h2;
    } else if dir.y < 0.0 {
        q.y = ob.min.y - buff - h2;
    }
    q
}

/// Register finished parts as a new object (or return them as geometry while a
/// dynamic object is being re-evaluated).
pub fn make(it: &mut Interp, kind: &str, parts: Vec<Part>, common: Common, text: Option<String>, font_px: Option<f64>, meta: Vec<f64>) -> Value {
    if !it.building() {
        return Value::Geo(Rc::new(parts));
    }
    it.header_done = true;
    let pivot = parts_bbox(&parts).center();
    let name = it.auto_name(kind);
    let line = it.line;
    let s = it.scene_mut();
    let id = s.add_object(Object {
        name,
        kind: kind.to_string(),
        content: Content::Parts(parts),
        parent: None,
        z: common.z,
        fixed: common.fixed,
        pivot,
        text,
        font_px,
        axes: None,
        line,
        meta,
    });
    Value::Obj(id)
}

/// Build a group object from objects (or plain geometry while re-evaluating).
pub fn make_group(it: &mut Interp, kind: &str, items: Vec<Value>, common: Common) -> R<Value> {
    if !it.building() {
        // Keep one entry per child so a dynamic group can hand each child its own geometry.
        let mut kids = Vec::new();
        for v in items {
            match v {
                Value::Nil => {}
                Value::Geo(_) | Value::GeoGroup(_) => kids.push(v),
                other => kids.push(Value::Geo(Rc::new(geo_parts(it, &other)?))),
            }
        }
        return Ok(Value::GeoGroup(Rc::new(kids)));
    }
    let mut ids = Vec::new();
    for v in &items {
        match v {
            Value::Obj(id) => ids.push(*id),
            Value::Nil => {}
            other => return it.err(format!("a group can only contain objects, got a {}", other.type_name()), None),
        }
    }
    let name = it.auto_name(kind);
    let line = it.line;
    let t = it.t;
    it.sync();
    let s = it.scene_mut();
    let mut b = BBox::EMPTY;
    for id in &ids {
        b = b.union(&s.bbox_at(*id, t));
    }
    let gid = s.add_object(Object {
        name,
        kind: kind.to_string(),
        content: Content::Group(ids.clone()),
        parent: None,
        z: common.z,
        fixed: common.fixed,
        pivot: if b.is_empty() { P::ZERO } else { b.center() },
        text: None,
        font_px: None,
        axes: None,
        line,
        meta: Vec::new(),
    });
    for id in ids {
        if let Some(old) = s.objects[id].parent {
            if let Content::Group(ch) = &mut s.objects[old].content {
                ch.retain(|c| *c != id);
            }
        }
        s.objects[id].parent = Some(gid);
        if common.fixed {
            s.objects[id].fixed = true;
        }
    }
    Ok(Value::Obj(gid))
}

/// Geometry of a value in scene coordinates.
pub fn geo_parts(it: &mut Interp, v: &Value) -> R<Vec<Part>> {
    match v {
        Value::Geo(_) | Value::GeoGroup(_) => Ok(flatten_geo(v)),
        Value::Obj(id) => {
            let t = it.t;
            it.sync();
            Ok(it.scene().object_items(*id, t).into_iter().map(|i| Part { path: i.path, xf: i.xf, style: i.style, key: i.key, arrow: None }).collect())
        }
        Value::Nil => Ok(Vec::new()),
        other => it.err(format!("expected an object, got a {}", other.type_name()), None),
    }
}

/// All parts of re-evaluated geometry, in drawing order.
pub fn flatten_geo(v: &Value) -> Vec<Part> {
    match v {
        Value::Geo(g) => (**g).clone(),
        Value::GeoGroup(kids) => kids.iter().flat_map(flatten_geo).collect(),
        _ => Vec::new(),
    }
}

/// Dynamic geometry moved by a fixed offset (a dynamic object placed or arranged
/// after it was made).
struct Shifted {
    inner: Rc<dyn DynGeo>,
    d: P,
}

impl DynGeo for Shifted {
    fn eval(&self, scene: &Scene, t: f64) -> Result<Vec<Part>, String> {
        let mut parts = self.inner.eval(scene, t)?;
        translate_parts(&mut parts, self.d);
        Ok(parts)
    }
}

/// Move an object's static geometry (and its children) by `d`.
pub fn translate_obj(s: &mut Scene, id: ObjId, d: P) {
    let content = &mut s.objects[id].content;
    match content {
        Content::Parts(parts) => translate_parts(parts, d),
        Content::Group(ch) => {
            for c in ch.clone() {
                translate_obj(s, c, d);
            }
        }
        Content::Dyn(inner) => {
            let inner = inner.clone();
            *content = Content::Dyn(Rc::new(Shifted { inner, d }));
        }
    }
    let o = &mut s.objects[id];
    o.pivot = o.pivot + d;
    if let Some(ax) = &mut o.axes {
        ax.origin = ax.origin + d;
    }
    if o.meta.len() >= 4 && matches!(o.kind.as_str(), "line" | "arrow" | "vector" | "double_arrow") {
        o.meta[0] += d.x;
        o.meta[1] += d.y;
        o.meta[2] += d.x;
        o.meta[3] += d.y;
    }
}

/// Start or end point of a line-like object.
pub fn endpoint(s: &Scene, id: ObjId, t: f64, end: bool) -> Option<P> {
    let o = &s.objects[id];
    let xf = s.world_xf(id, t);
    if o.meta.len() >= 4 && matches!(o.kind.as_str(), "line" | "arrow" | "vector" | "double_arrow") {
        let q = if end { p(o.meta[2], o.meta[3]) } else { p(o.meta[0], o.meta[1]) };
        return Some(xf.apply(q));
    }
    if matches!(o.kind.as_str(), "curve" | "plot" | "parametric" | "arc") {
        let parts = s.parts_at(id, t);
        let part = parts.first()?;
        let sp = if end { part.path.subs.last()? } else { part.path.subs.first()? };
        let q = if end { sp.end() } else { sp.start() };
        return Some(xf.apply(part.xf.apply(q)));
    }
    None
}

// ---------- dispatch ----------

pub fn call(it: &mut Interp, name: &'static str, vals: Vec<(Option<String>, Value)>) -> R<Value> {
    let mut a = Args::new(name, vals);
    let v = call_inner(it, name, &mut a)?;
    a.finish(it)?;
    Ok(v)
}

fn call_inner(it: &mut Interp, name: &'static str, a: &mut Args) -> R<Value> {
    if let Some(v) = math_fn(it, name, a)? {
        return Ok(v);
    }
    if let Some(v) = super::mathobj::call(it, name, a)? {
        return Ok(v);
    }
    if let Some(v) = anim_fn(it, name, a)? {
        return Ok(v);
    }
    let th = it.scene().theme.clone();
    let fg = th.fg;
    match name {
        "scene" => {
            if !it.building() {
                return it.err("scene() cannot be used inside a dynamic object", None);
            }
            if it.header_done {
                return it.err("scene() must come before any object or animation", Some("move scene(...) to the top of the script".into()));
            }
            if let Some(v) = a.opt("aspect") {
                let s = it.str_of(&v)?;
                let asp = Aspect::parse(&s).ok_or(()).or_else(|_| it.err(format!("unknown aspect '{s}'"), Some("use \"16:9\", \"1:1\" or \"9:16\"".into())))?;
                if it.opts.aspect.is_none() {
                    it.scene_mut().aspect = asp;
                }
            }
            if let Some(v) = a.opt("theme") {
                let s = it.str_of(&v)?;
                let k = match s.as_str() {
                    "dark" => ThemeKind::Dark,
                    "light" => ThemeKind::Light,
                    _ => return it.err(format!("unknown theme '{s}'"), Some("use \"dark\" or \"light\"".into())),
                };
                if it.opts.theme.is_none() {
                    let theme = Theme::new(k);
                    let sc = it.scene_mut();
                    sc.bg = theme.bg;
                    sc.theme = theme;
                }
            }
            if let Some(v) = a.opt("fps") {
                let f = it.num(&v)?;
                if !(1.0..=120.0).contains(&f) {
                    return it.err("fps must be between 1 and 120", None);
                }
                if it.opts.fps.is_none() {
                    it.scene_mut().fps = f;
                }
            }
            if let Some(v) = a.opt("background") {
                let c = it.color_of(&v)?;
                it.scene_mut().bg = c;
            }
            Ok(Value::Nil)
        }
        "value" => {
            if !it.building() {
                return it.err("value() cannot be created inside a dynamic object", None);
            }
            let v = it.num_arg(a, 0, "x", Some(0.0))?;
            let id = it.scene_mut().add_tracker("", v);
            Ok(Value::Tracker(id))
        }
        "circle" => {
            let r = it.num_arg(a, 0, "r", Some(1.0))?;
            let st = shape_style(it, a, th_named(&th, "blue"), false)?;
            let mut parts = vec![Part::new(geom::circle_path(P::ZERO, r), st)];
            let c = finish_parts(it, a, &mut parts)?;
            Ok(make(it, "circle", parts, c, None, None, vec![]))
        }
        "dot" => {
            let at = match a.arg(0, "at") {
                Some(v) => it.point(&v)?,
                None => P::ZERO,
            };
            let r = it.num_opt(a, "r", 0.08)?;
            let color = it.color_opt(a, "color")?.unwrap_or(fg);
            let mut parts = vec![Part::new(geom::circle_path(at, r), Style::fill(color))];
            let c = finish_parts(it, a, &mut parts)?;
            Ok(make(it, "dot", parts, c, None, None, vec![]))
        }
        "ellipse" => {
            let w = it.num_arg(a, 0, "w", Some(2.0))?;
            let h = it.num_arg(a, 1, "h", Some(1.0))?;
            let st = shape_style(it, a, th_named(&th, "blue"), false)?;
            let mut parts = vec![Part::new(geom::ellipse_path(P::ZERO, w / 2.0, h / 2.0), st)];
            let c = finish_parts(it, a, &mut parts)?;
            Ok(make(it, "ellipse", parts, c, None, None, vec![]))
        }
        "rect" | "square" => {
            let (w, h) = if name == "square" {
                let s = it.num_arg(a, 0, "side", Some(2.0))?;
                (s, s)
            } else {
                (it.num_arg(a, 0, "w", Some(2.0))?, it.num_arg(a, 1, "h", Some(1.0))?)
            };
            let r = it.num_opt(a, "radius", 0.0)?;
            let st = shape_style(it, a, th_named(&th, "blue"), false)?;
            let (min, max) = (p(-w / 2.0, -h / 2.0), p(w / 2.0, h / 2.0));
            let path = if r > 0.0 { geom::round_rect_path(min, max, r) } else { geom::rect_path(min, max) };
            let mut parts = vec![Part::new(path, st)];
            let c = finish_parts(it, a, &mut parts)?;
            Ok(make(it, name, parts, c, None, None, vec![]))
        }
        "polygon" => {
            let pts_v = match a.arg(0, "points") {
                Some(v) => v,
                None => return it.err("polygon() needs a list of points", Some("polygon([(0,0), (3,0), (0,2)])".into())),
            };
            let l = it.list_of(&pts_v)?;
            let pts: Vec<P> = l.iter().map(|v| it.point(v)).collect::<R<_>>()?;
            if pts.len() < 2 {
                return it.err("polygon() needs at least two points", None);
            }
            let st = shape_style(it, a, th_named(&th, "blue"), false)?;
            let mut parts = vec![Part::new(geom::polygon_path(&pts, true), st)];
            let c = finish_parts(it, a, &mut parts)?;
            Ok(make(it, "polygon", parts, c, None, None, vec![]))
        }
        "regular_polygon" => {
            let n = it.num_arg(a, 0, "n", Some(6.0))?.round().max(3.0) as usize;
            let r = it.num_arg(a, 1, "r", Some(1.0))?;
            let start = it.num_opt(a, "start_angle", 90.0)?;
            let st = shape_style(it, a, th_named(&th, "blue"), false)?;
            let mut parts = vec![Part::new(shapes::regular_polygon(P::ZERO, r, n, start.to_radians()), st)];
            let c = finish_parts(it, a, &mut parts)?;
            Ok(make(it, "regular_polygon", parts, c, None, None, vec![]))
        }
        "line" | "arrow" | "double_arrow" | "vector" => {
            let (pa, pb) = if name == "vector" {
                let v = it.pt_arg(a, 0, "v")?;
                let from = match a.opt("from") {
                    Some(x) => it.point(&x)?,
                    None => P::ZERO,
                };
                (from, from + v)
            } else {
                let va = a.arg(0, "from");
                let vb = a.arg(1, "to");
                match (va, vb) {
                    (Some(x), Some(y)) => endpoints(it, &x, &y)?,
                    _ => return it.err(format!("{name}() needs two points: {name}(a, b)"), None),
                }
            };
            let default = if name == "line" { fg } else { th_named(&th, "yellow") };
            let st = shape_style(it, a, default, false)?;
            let tip = match a.opt("tip") {
                Some(v) => Some(it.num(&v)?),
                None => None,
            };
            let mut parts = if name == "line" {
                vec![Part::new(geom::polygon_path(&[pa, pb], false), st)]
            } else {
                shapes::arrow(pa, pb, &st, name == "double_arrow", tip)
            };
            let before = parts_bbox(&parts).center();
            let c = finish_parts(it, a, &mut parts)?;
            let d = parts_bbox(&parts).center() - before;
            let (qa, qb) = (pa + d, pb + d);
            Ok(make(it, name, parts, c, None, None, vec![qa.x, qa.y, qb.x, qb.y]))
        }
        "arc" | "sector" => {
            let r = it.num_arg(a, 0, "r", Some(1.0))?;
            let a0 = it.num_opt(a, "start", 0.0)?.to_radians();
            let a1 = it.num_opt(a, "end", 90.0)?.to_radians();
            let center = match a.opt("center") {
                Some(v) => Some(it.point(&v)?),
                None => None,
            };
            let st = shape_style(it, a, th_named(&th, "blue"), name == "sector")?;
            let path = if name == "sector" {
                let r_in = it.num_opt(a, "inner", 0.0)?;
                shapes::sector_path(P::ZERO, r_in, r, a0, a1)
            } else {
                shapes::arc_path(P::ZERO, r, a0, a1)
            };
            let mut parts = vec![Part::new(path, st)];
            if let Some(cn) = center {
                translate_parts(&mut parts, cn);
            }
            let c = finish_parts(it, a, &mut parts)?;
            Ok(make(it, name, parts, c, None, None, vec![]))
        }
        "curve" => {
            let pts_v = match a.arg(0, "points") {
                Some(v) => v,
                None => return it.err("curve() needs a list of points", None),
            };
            let l = it.list_of(&pts_v)?;
            let pts: Vec<P> = l.iter().map(|v| it.point(v)).collect::<R<_>>()?;
            if pts.len() < 2 {
                return it.err("curve() needs at least two points", None);
            }
            let closed = it.bool_opt(a, "closed", false)?;
            let smooth = it.bool_opt(a, "smooth", true)?;
            let st = shape_style(it, a, th_named(&th, "blue"), false)?;
            let path = if smooth { geom::smooth_path(&pts, closed) } else { geom::polygon_path(&pts, closed) };
            let mut parts = vec![Part::new(path, st)];
            let c = finish_parts(it, a, &mut parts)?;
            Ok(make(it, "curve", parts, c, None, None, vec![]))
        }
        "brace" => brace(it, a),
        "angle" => angle(it, a),
        "group" => {
            let mut items = Vec::new();
            for v in a.rest(0) {
                match v {
                    Value::List(l) => items.extend(l.iter().cloned()),
                    v => items.push(v),
                }
            }
            let arrange = match a.opt("arrange") {
                Some(v) => Some(it.point(&v).or_else(|_| it.str_of(&v).and_then(|s| dir_name(it, &s)))?),
                None => None,
            };
            let buff = it.num_opt(a, "buff", 0.25)?;
            if let Some(dir) = arrange {
                arrange_items(it, &items, dir, buff)?;
            }
            let z = it.num_opt(a, "z", 0.0)?;
            let fixed = it.bool_opt(a, "fixed", false)?;
            let g = make_group(it, "group", items, Common { z, fixed })?;
            place_object(it, a, &g)?;
            Ok(g)
        }
        "copy" => {
            let src = match a.arg(0, "obj") {
                Some(v) => v,
                None => return it.err("copy() needs an object", None),
            };
            let mut parts = geo_parts(it, &src)?;
            let (text, font_px) = match &src {
                Value::Obj(id) => (it.scene().objects[*id].text.clone(), it.scene().objects[*id].font_px),
                _ => (None, None),
            };
            if let Some(cv) = it.color_opt(a, "color")? {
                for part in parts.iter_mut() {
                    if part.style.fill.is_some() {
                        part.style.fill = Some(Paint::Solid(cv));
                    }
                    if part.style.stroke.is_some() {
                        part.style.stroke = Some(Paint::Solid(cv));
                    }
                }
            }
            let c = finish_parts(it, a, &mut parts)?;
            let kind = match &src {
                Value::Obj(id) => it.scene().objects[*id].kind.clone(),
                _ => "copy".into(),
            };
            Ok(make(it, &kind, parts, c, text, font_px, vec![]))
        }
        "text" => {
            let s = match a.arg(0, "s") {
                Some(v) => it.to_display(&v)?,
                None => return it.err("text() needs a string", None),
            };
            let size = it.num_opt(a, "size", 40.0)?;
            let font_name = it.str_opt(a, "font")?.unwrap_or_else(|| "sans".into());
            let tf = crate::text::TextFont::parse(&font_name)
                .ok_or(())
                .or_else(|_| it.err(format!("unknown font '{font_name}'"), Some("use sans, bold, serif, italic or serif-bold".into())))?;
            let align = match it.str_opt(a, "align")?.as_deref() {
                None | Some("center") => crate::text::Align::Center,
                Some("left") => crate::text::Align::Left,
                Some("right") => crate::text::Align::Right,
                Some(o) => return it.err(format!("unknown alignment '{o}'"), Some("use left, center or right".into())),
            };
            let lh = it.num_opt(a, "line_height", 1.3)?;
            let color = it.color_opt(a, "color")?.unwrap_or(fg);
            let missing = crate::text::missing_chars(&s, tf);
            if !missing.is_empty() {
                let list: String = missing.iter().take(5).collect();
                return it.err(
                    format!("the text font has no glyph for '{list}'"),
                    Some("use tex(...) for math symbols; text supports Latin and Greek letters".into()),
                );
            }
            let lay = crate::text::layout(&s, tf, size / 135.0, align, lh, color);
            let mut parts = lay.parts;
            center_parts(&mut parts);
            let c = finish_parts(it, a, &mut parts)?;
            Ok(make(it, "text", parts, c, Some(s), Some(size), vec![]))
        }
        "tex" | "number" => {
            let src = if name == "tex" {
                match a.arg(0, "s") {
                    Some(v) => it.str_of(&v)?,
                    None => return it.err("tex() needs a TeX string", Some("tex(\"\\frac{a}{b}\")".into())),
                }
            } else {
                let x = it.num_arg(a, 0, "x", None)?;
                let digits = it.num_opt(a, "digits", 2.0)?.clamp(0.0, 10.0) as usize;
                let unit = it.str_opt(a, "unit")?.unwrap_or_default();
                let prefix = it.str_opt(a, "prefix")?.unwrap_or_default();
                format!("{prefix}{}{unit}", fmt_num(x, Some(digits)))
            };
            let size = it.num_opt(a, "size", 48.0)?;
            let display = it.bool_opt(a, "display", true)?;
            let color = it.color_opt(a, "color")?.unwrap_or(fg);
            let theme = it.scene().theme.clone();
            let resolve = |n: &str| -> Option<Color> {
                if n.starts_with('#') {
                    Color::parse_hex(n)
                } else {
                    named_color(n, &theme)
                }
            };
            let (mut parts, lay) = match crate::tex::typeset(&src, display, size / 135.0, color, &resolve) {
                Ok(r) => r,
                Err(e) => {
                    let near: String = src.chars().skip(e.pos).take(12).collect();
                    let msg =
                        format!("in TeX at character {}: {}{}", e.pos + 1, e.msg, if near.is_empty() { String::new() } else { format!(" (near \"{near}\")") });
                    // point at the character inside a one-line string literal
                    if let (Some((line, col)), "tex") = (it.str_arg_pos, name) {
                        if !src.chars().take(e.pos).any(|c| c == '\n' || c == '"') {
                            return Err(super::error::ScriptError::new(line, col + 1 + e.pos, msg, e.hint.clone()));
                        }
                    }
                    return it.err(msg, e.hint.clone());
                }
            };
            // centre horizontally and on the math axis so equal-height formulas line up
            let em = size / 135.0;
            let b = parts_bbox(&parts);
            if !b.is_empty() {
                translate_parts(&mut parts, p(-lay.width * em / 2.0, -b.center().y));
            }
            let c = finish_parts(it, a, &mut parts)?;
            Ok(make(it, name, parts, c, Some(src), Some(size), vec![]))
        }
        _ => it.err(format!("unknown function '{name}'"), None),
    }
}

fn th_named(th: &crate::color::Theme, n: &str) -> Color {
    named_color(n, th).unwrap_or(th.fg)
}

fn dir_name(it: &Interp, s: &str) -> R<P> {
    Ok(match s {
        "right" => p(1.0, 0.0),
        "left" => p(-1.0, 0.0),
        "up" => p(0.0, 1.0),
        "down" => p(0.0, -1.0),
        _ => return it.err(format!("unknown direction '{s}'"), Some("use right, left, up or down".into())),
    })
}

/// Centre parts on the origin.
pub fn center_parts(parts: &mut [Part]) {
    let b = parts_bbox(parts);
    if !b.is_empty() {
        translate_parts(parts, -b.center());
    }
}

/// Placement options applied to an existing object (used for groups).
pub fn place_object(it: &mut Interp, a: &mut Args, v: &Value) -> R<()> {
    // Groups are placed once, when they are made; they do not follow other objects.
    let saved = it.dyn_flag;
    let b = it.obj_bbox(v)?;
    if let Some(d) = placement(it, a, b)? {
        if let Value::Obj(id) = v {
            translate_obj(it.scene_mut(), *id, d);
        }
    }
    it.dyn_flag = saved;
    Ok(())
}

fn arrange_items(it: &mut Interp, items: &[Value], dir: P, buff: f64) -> R<()> {
    if !it.building() {
        return Ok(());
    }
    let mut prev: Option<BBox> = None;
    for v in items {
        let id = it.obj_of(v)?;
        let b = it.scene().bbox_at(id, it.t);
        let nb = match prev {
            None => b,
            Some(pb) => {
                let c = next_to(&b, &pb, dir, buff);
                // keep the cross-axis centre aligned with the first item
                let c = if dir.x != 0.0 { p(c.x, pb.center().y) } else { p(pb.center().x, c.y) };
                let d = c - b.center();
                translate_obj(it.scene_mut(), id, d);
                BBox { min: b.min + d, max: b.max + d }
            }
        };
        prev = Some(nb);
    }
    Ok(())
}

fn endpoints(it: &mut Interp, x: &Value, y: &Value) -> R<(P, P)> {
    let is_obj = |v: &Value| matches!(v, Value::Obj(_) | Value::Geo(_) | Value::GeoGroup(_));
    let ba = if is_obj(x) { Some(it.obj_bbox(x)?) } else { None };
    let bb = if is_obj(y) { Some(it.obj_bbox(y)?) } else { None };
    let mut pa = match &ba {
        Some(b) => b.center(),
        None => it.point(x)?,
    };
    let mut pb = match &bb {
        Some(b) => b.center(),
        None => it.point(y)?,
    };
    let d = (pb - pa).norm();
    // start and end on the border of objects, not their centres
    if let Some(b) = ba {
        pa = pa + d * (box_exit(&b, d) + 0.08);
    }
    if let Some(b) = bb {
        pb = pb - d * (box_exit(&b, -d) + 0.08);
    }
    Ok((pa, pb))
}

/// Distance from a box centre to its border along `d`, for round-ish objects.
fn box_exit(b: &BBox, d: P) -> f64 {
    let (w, h) = (b.width() / 2.0, b.height() / 2.0);
    if (w - h).abs() < 0.15 * w.max(h) {
        return w.max(h);
    }
    let tx = if d.x.abs() > 1e-9 { w / d.x.abs() } else { f64::INFINITY };
    let ty = if d.y.abs() > 1e-9 { h / d.y.abs() } else { f64::INFINITY };
    tx.min(ty)
}

fn brace(it: &mut Interp, a: &mut Args) -> R<Value> {
    let first = match a.arg(0, "target") {
        Some(v) => v,
        None => return it.err("brace() needs an object or two points", Some("brace(eq, dir=down) or brace((0,0), (2,0))".into())),
    };
    let dir_v = a.opt("dir");
    let buff = it.num_opt(a, "gap", 0.12)?;
    let (pa, pb) = match &first {
        Value::Obj(_) | Value::Geo(_) | Value::GeoGroup(_) => {
            let b = it.obj_bbox(&first)?;
            let dir = match dir_v {
                Some(v) => it.point(&v).or_else(|_| it.str_of(&v).and_then(|s| dir_name(it, &s)))?,
                None => p(0.0, -1.0),
            };
            if dir.y < 0.0 {
                (p(b.min.x, b.min.y - buff), p(b.max.x, b.min.y - buff))
            } else if dir.y > 0.0 {
                (p(b.max.x, b.max.y + buff), p(b.min.x, b.max.y + buff))
            } else if dir.x > 0.0 {
                (p(b.max.x + buff, b.min.y), p(b.max.x + buff, b.max.y))
            } else {
                (p(b.min.x - buff, b.max.y), p(b.min.x - buff, b.min.y))
            }
        }
        _ => {
            let pa = it.point(&first)?;
            let pb = it.pt_arg(a, 1, "to")?;
            if dir_v.is_some() {
                return it.err(
                    "dir= only applies when bracing an object",
                    Some("between two points the brace bulges to the right of the direction a -> b; swap the points to flip it".into()),
                );
            }
            (pa, pb)
        }
    };
    let color = it.color_opt(a, "color")?.unwrap_or(it.fg());
    let label = a.opt("label");
    let size = it.num_opt(a, "size", 40.0)?;
    let mut parts = vec![Part::new(shapes::brace(pa, pb), Style::fill(color))];
    if let Some(lv) = label {
        let src = it.str_of(&lv)?;
        let theme = it.scene().theme.clone();
        let resolve = |n: &str| named_color(n, &theme);
        let (mut lp, _) = crate::tex::typeset(&src, false, size / 135.0, color, &resolve)
            .map_err(|e| super::error::ScriptError::new(it.line, it.col, format!("in brace label: {}", e.msg), e.hint.clone()))?;
        let (tip, dir) = shapes::brace_tip(pa, pb);
        let lb = parts_bbox(&lp);
        let c = next_to(&lb, &BBox { min: tip, max: tip }, dir, 0.12);
        let c = if dir.y.abs() > 0.5 { p(tip.x, c.y) } else { p(c.x, tip.y) };
        translate_parts(&mut lp, c - lb.center());
        parts.extend(lp);
    }
    let c = finish_parts(it, a, &mut parts)?;
    Ok(make(it, "brace", parts, c, None, None, vec![]))
}

fn angle(it: &mut Interp, a: &mut Args) -> R<Value> {
    let pa = it.pt_arg(a, 0, "a")?;
    let o = it.pt_arg(a, 1, "vertex")?;
    let pb = it.pt_arg(a, 2, "b")?;
    let r = it.num_opt(a, "r", 0.5)?;
    let d1 = (pa - o).norm();
    let d2 = (pb - o).norm();
    let ang = m::acos(d1.dot(d2).clamp(-1.0, 1.0));
    let right = match a.opt("right") {
        Some(v) => it.truthy(&v)?,
        None => (ang - core::f64::consts::FRAC_PI_2).abs() < 1e-3,
    };
    let mut st = shape_style(it, a, it.fg(), false)?;
    st.fill = None;
    let path = if right { shapes::right_angle(o, d1, d2, r * 0.6) } else { shapes::angle_arc(o, d1, d2, r) };
    let mut parts = vec![Part::new(path, st.clone())];
    if let Some(lv) = a.opt("label") {
        let src = it.str_of(&lv)?;
        let size = it.num_opt(a, "size", 36.0)?;
        let color = st.stroke.as_ref().map(|p| p.base_color()).unwrap_or(it.fg());
        let theme = it.scene().theme.clone();
        let resolve = |n: &str| named_color(n, &theme);
        let (mut lp, _) = crate::tex::typeset(&src, false, size / 135.0, color, &resolve)
            .map_err(|e| super::error::ScriptError::new(it.line, it.col, format!("in angle label: {}", e.msg), e.hint.clone()))?;
        let mut bis = (d1 + d2).norm();
        if bis == P::ZERO {
            bis = d1.perp();
        }
        let lb = parts_bbox(&lp);
        let off = r + 0.12 + lb.width().max(lb.height()) / 2.0;
        translate_parts(&mut lp, o + bis * off - lb.center());
        parts.extend(lp);
    }
    let c = finish_parts(it, a, &mut parts)?;
    Ok(make(it, "angle", parts, c, None, None, vec![]))
}

// ---------- animations ----------

fn anim(kind: AnimKind, label: &str) -> Anim {
    Anim { kind, duration: None, ease: None, delay: 0.0, lag: None, label: label.to_string() }
}

fn anim_opts(it: &mut Interp, a: &mut Args, an: &mut Anim) -> R<()> {
    if let Some(v) = a.opt("duration") {
        let d = it.num(&v)?;
        if d < 0.0 {
            return it.err("duration cannot be negative", None);
        }
        an.duration = Some(d);
    }
    if let Some(v) = a.opt("ease") {
        let s = it.str_of(&v)?;
        an.ease = Some(Ease::parse(&s).ok_or(()).or_else(|_| {
            let hint = crate::tex::symbols::suggest(&s, crate::ease::EASE_NAMES.iter().copied())
                .map(|x| format!("did you mean '{x}'?"))
                .unwrap_or_else(|| format!("easings: {}", crate::ease::EASE_NAMES.join(", ")));
            it.err(format!("unknown easing '{s}'"), Some(hint))
        })?);
    }
    if let Some(v) = a.opt("delay") {
        an.delay = it.num(&v)?.max(0.0);
    }
    if let Some(v) = a.opt("lag") {
        an.lag = Some(it.num(&v)?.max(0.0));
    }
    Ok(())
}

/// Apply `f` to one object or to each object of a list (played together).
fn per_obj(it: &mut Interp, v: Option<Value>, fname: &str, f: &mut dyn FnMut(&mut Interp, ObjId) -> R<AnimKind>) -> R<AnimKind> {
    match v {
        Some(Value::List(l)) => {
            let mut kids = Vec::new();
            for x in l.iter() {
                let id = it.obj_of(x)?;
                kids.push(Rc::new(anim(f(it, id)?, fname)));
            }
            Ok(AnimKind::Group(kids))
        }
        Some(v) => {
            let id = it.obj_of(&v)?;
            f(it, id)
        }
        None => it.err(format!("{fname}() needs an object"), None),
    }
}

fn anim_fn(it: &mut Interp, name: &'static str, a: &mut Args) -> R<Option<Value>> {
    let yellow = it.named("yellow");
    let kind = match name {
        "play" => {
            let mut kids = Vec::new();
            for v in a.rest(0) {
                collect_anims(it, &v, &mut kids)?;
            }
            AnimKind::Group(kids)
        }
        "wait" => {
            let mut an = anim(AnimKind::Wait, "wait");
            an.duration = Some(it.num_arg(a, 0, "t", Some(1.0))?.max(0.0));
            return Ok(Some(Value::Anim(Rc::new(an))));
        }
        "create" | "write" | "uncreate" | "show" | "hide" => {
            let v = a.arg(0, "obj");
            per_obj(it, v, name, &mut |_, id| {
                Ok(match name {
                    "create" => AnimKind::Create(id),
                    "write" => AnimKind::Write(id),
                    "uncreate" => AnimKind::Uncreate(id),
                    "show" => AnimKind::Show(id),
                    _ => AnimKind::Hide(id),
                })
            })?
        }
        "fade_in" | "fade_out" => {
            let v = a.arg(0, "obj");
            let shift = match a.opt("shift") {
                Some(s) => it.point(&s)?,
                None => P::ZERO,
            };
            let scale = it.num_opt(a, "scale", 1.0)?;
            per_obj(it, v, name, &mut |_, obj| {
                Ok(if name == "fade_in" { AnimKind::FadeIn { obj, shift, scale } } else { AnimKind::FadeOut { obj, shift, scale } })
            })?
        }
        "grow" | "shrink" => {
            let v = a.arg(0, "obj");
            let at = match a.opt(if name == "grow" { "from" } else { "to" }) {
                Some(x) => Some(it.point(&x)?),
                None => None,
            };
            per_obj(it, v, name, &mut |_, obj| Ok(if name == "grow" { AnimKind::Grow { obj, from: at } } else { AnimKind::Shrink { obj, to: at } }))?
        }
        "move" | "shift" => {
            let v = a.arg(0, "obj");
            let (to, by) = if name == "shift" {
                (None, Some(it.pt_arg(a, 1, "by")?))
            } else {
                let to = match a.arg(1, "to") {
                    Some(x) => Some(it.point(&x)?),
                    None => None,
                };
                let by = match a.opt("by") {
                    Some(x) => Some(it.point(&x)?),
                    None => None,
                };
                if to.is_none() && by.is_none() {
                    return Err(super::error::ScriptError::new(
                        it.line,
                        it.col,
                        "move() needs a target: move(obj, (x, y)) or move(obj, by=(dx, dy))".into(),
                        None,
                    ));
                }
                (to, by)
            };
            per_obj(it, v, name, &mut |_, obj| Ok(AnimKind::Move { obj, to, by }))?
        }
        "rotate" => {
            let v = a.arg(0, "obj");
            let degrees = it.num_arg(a, 1, "degrees", Some(90.0))?;
            per_obj(it, v, name, &mut |_, obj| Ok(AnimKind::Rotate { obj, degrees }))?
        }
        "scale" => {
            let v = a.arg(0, "obj");
            let k = match a.arg(1, "k") {
                Some(Value::Pt(q)) => q,
                Some(x) => {
                    let s = it.num(&x)?;
                    p(s, s)
                }
                None => p(2.0, 2.0),
            };
            per_obj(it, v, name, &mut |_, obj| Ok(AnimKind::Scale { obj, k }))?
        }
        "recolor" => {
            let v = a.arg(0, "obj");
            let c = match a.arg(1, "color") {
                Some(x) => it.color_of(&x)?,
                None => return it.err("recolor() needs a colour", Some("recolor(obj, red)".into())),
            };
            per_obj(it, v, name, &mut |_, obj| Ok(AnimKind::Recolor { obj, color: c }))?
        }
        "indicate" | "circumscribe" | "highlight" | "flash" => {
            let v = a.arg(0, "obj");
            let c = it.color_opt(a, "color")?.unwrap_or(yellow);
            let sc = if name == "indicate" { it.num_opt(a, "scale", 1.2)? } else { 1.0 };
            per_obj(it, v, name, &mut |_, obj| {
                Ok(match name {
                    "indicate" => AnimKind::Indicate { obj, color: c, scale: sc },
                    "circumscribe" => AnimKind::Circumscribe { obj, color: c },
                    "highlight" => AnimKind::Highlight { obj, color: c },
                    _ => AnimKind::Flash { obj, color: c },
                })
            })?
        }
        "morph" => {
            let x = a.arg(0, "from");
            let y = a.arg(1, "to");
            match (x, y) {
                (Some(x), Some(y)) => {
                    let ia = it.obj_of(&x)?;
                    let ib = it.obj_of(&y)?;
                    if ia == ib {
                        return it.err("morph() needs two different objects", None);
                    }
                    AnimKind::Morph { a: ia, b: ib }
                }
                _ => return it.err("morph() needs two objects: morph(a, b)", None),
            }
        }
        "set" => {
            let tv = a.arg(0, "tracker");
            let tracker = match tv {
                Some(Value::Tracker(id)) => id,
                Some(o) => return it.err(format!("set() needs a value tracker, got a {}", o.type_name()), Some("create one with  k = value(0)".into())),
                None => return it.err("set() needs a tracker and a value: set(k, 3)", None),
            };
            let value = it.num_arg(a, 1, "to", None)?;
            AnimKind::Set { tracker, value }
        }
        "camera" => {
            let center = match a.opt("center") {
                Some(v) => Some(it.point(&v)?),
                None => None,
            };
            let zoom = match a.opt("zoom") {
                Some(v) => Some(it.num(&v)?.max(0.01)),
                None => None,
            };
            if center.is_none() && zoom.is_none() {
                return it.err("camera() needs center= or zoom=", None);
            }
            AnimKind::Camera { center, zoom }
        }
        "apply_matrix" => {
            let v = a.arg(0, "obj");
            let mv = match a.arg(1, "m") {
                Some(m) => m,
                None => return it.err("apply_matrix() needs a 2x2 matrix like [[1, 1], [0, 1]]", None),
            };
            let rows = it.list_of(&mv)?;
            if rows.len() != 2 {
                return it.err("the matrix must have 2 rows", Some("[[a, b], [c, d]]".into()));
            }
            let r0 = it.list_of(&rows[0])?;
            let r1 = it.list_of(&rows[1])?;
            if r0.len() != 2 || r1.len() != 2 {
                return it.err("each matrix row must have 2 numbers", None);
            }
            let mm = [it.num(&r0[0])?, it.num(&r0[1])?, it.num(&r1[0])?, it.num(&r1[1])?];
            per_obj(it, v, name, &mut |_, obj| Ok(AnimKind::Apply { obj, m: mm }))?
        }
        _ => return Ok(None),
    };
    let mut an = anim(kind, name);
    anim_opts(it, a, &mut an)?;
    if it.building() {
        it.header_done = true;
    }
    Ok(Some(Value::Anim(Rc::new(an))))
}

fn collect_anims(it: &mut Interp, v: &Value, out: &mut Vec<Rc<Anim>>) -> R<()> {
    match v {
        Value::Anim(a) => out.push(Rc::clone(a)),
        Value::List(l) => {
            for x in l.iter() {
                collect_anims(it, x, out)?;
            }
        }
        Value::Nil => {}
        other => return it.err(format!("play() takes animations, got a {}", other.type_name()), Some("e.g. play(create(c), write(t))".into())),
    }
    Ok(())
}

// ---------- math, points, lists ----------

fn math_fn(it: &mut Interp, name: &'static str, a: &mut Args) -> R<Option<Value>> {
    let one = |it: &mut Interp, a: &mut Args| -> R<f64> {
        match a.arg(0, "x") {
            Some(v) => it.num(&v),
            None => it.err(format!("{}() needs a number", a.fname), None),
        }
    };
    let v = match name {
        "sin" => Value::Num(m::sin(one(it, a)?)),
        "cos" => Value::Num(m::cos(one(it, a)?)),
        "tan" => Value::Num(m::tan(one(it, a)?)),
        "asin" => Value::Num(m::asin(one(it, a)?)),
        "acos" => Value::Num(m::acos(one(it, a)?)),
        "atan" => Value::Num(m::atan(one(it, a)?)),
        "sinh" => Value::Num(m::sinh(one(it, a)?)),
        "cosh" => Value::Num(m::cosh(one(it, a)?)),
        "tanh" => Value::Num(m::tanh(one(it, a)?)),
        "sqrt" => Value::Num(one(it, a)?.sqrt()),
        "abs" => match a.arg(0, "x") {
            Some(Value::Pt(q)) => Value::Num(q.len()),
            Some(v) => Value::Num(it.num(&v)?.abs()),
            None => return it.err("abs() needs a number", None),
        },
        "exp" => Value::Num(m::exp(one(it, a)?)),
        "ln" | "log" => Value::Num(m::ln(one(it, a)?)),
        "log10" => Value::Num(m::log10(one(it, a)?)),
        "log2" => Value::Num(m::log2(one(it, a)?)),
        "floor" => Value::Num(one(it, a)?.floor()),
        "ceil" => Value::Num(one(it, a)?.ceil()),
        "round" => {
            let x = one(it, a)?;
            let d = it.num_opt(a, "digits", 0.0)?;
            let k = m::pow(10.0, d);
            Value::Num((x * k).round() / k)
        }
        "sign" => {
            let x = one(it, a)?;
            Value::Num(if x > 0.0 {
                1.0
            } else if x < 0.0 {
                -1.0
            } else {
                0.0
            })
        }
        "atan2" => {
            let y = it.num_arg(a, 0, "y", None)?;
            let x = it.num_arg(a, 1, "x", None)?;
            Value::Num(m::atan2(y, x))
        }
        "mod" => {
            let x = it.num_arg(a, 0, "x", None)?;
            let y = it.num_arg(a, 1, "y", None)?;
            Value::Num(x - y * (x / y).floor())
        }
        "min" | "max" | "sum" => {
            let mut xs = a.rest(0);
            if xs.len() == 1 {
                if let Value::List(l) = &xs[0] {
                    xs = (**l).clone();
                }
            }
            if xs.is_empty() {
                if name == "sum" {
                    return Ok(Some(Value::Num(0.0)));
                }
                return it.err(format!("{name}() needs at least one number"), None);
            }
            if name == "sum" && xs.iter().all(|x| matches!(x, Value::Pt(_))) {
                let mut s = P::ZERO;
                for x in &xs {
                    s = s + it.point(x)?;
                }
                return Ok(Some(Value::Pt(s)));
            }
            let mut acc = it.num(&xs[0])?;
            for x in &xs[1..] {
                let v = it.num(x)?;
                acc = match name {
                    "min" => acc.min(v),
                    "max" => acc.max(v),
                    _ => acc + v,
                };
            }
            Value::Num(acc)
        }
        "clamp" => {
            let x = it.num_arg(a, 0, "x", None)?;
            let lo = it.num_arg(a, 1, "lo", None)?;
            let hi = it.num_arg(a, 2, "hi", None)?;
            Value::Num(x.max(lo).min(hi))
        }
        "lerp" => {
            let x = a.arg(0, "a");
            let y = a.arg(1, "b");
            let t = it.num_arg(a, 2, "t", None)?;
            match (x, y) {
                (Some(Value::Color(c0)), Some(Value::Color(c1))) => Value::Color(c0.lerp(c1, t as f32)),
                (Some(x @ (Value::Pt(_) | Value::List(_))), Some(y)) => {
                    let (pa, pb) = (it.point(&x)?, it.point(&y)?);
                    Value::Pt(pa.lerp(pb, t))
                }
                (Some(x), Some(y)) => {
                    let (u, w) = (it.num(&x)?, it.num(&y)?);
                    Value::Num(u + (w - u) * t)
                }
                _ => return it.err("lerp() needs lerp(a, b, t)", None),
            }
        }
        "factorial" => {
            let n = one(it, a)?.round();
            if !(0.0..=170.0).contains(&n) {
                return it.err("factorial() needs a whole number from 0 to 170", None);
            }
            Value::Num((1..=n as u64).map(|k| k as f64).product())
        }
        "choose" => {
            let n = it.num_arg(a, 0, "n", None)?.round();
            let k = it.num_arg(a, 1, "k", None)?.round();
            if k < 0.0 || k > n {
                Value::Num(0.0)
            } else {
                let mut r = 1.0;
                for i in 0..k as u64 {
                    r = r * (n - i as f64) / (i as f64 + 1.0);
                }
                Value::Num(r.round())
            }
        }
        "random" => {
            // deterministic: a hash of the seed, in [0, 1)
            let seed = it.num_arg(a, 0, "seed", None)?;
            let mut x = seed.to_bits() ^ 0x9E37_79B9_7F4A_7C15;
            x ^= x >> 33;
            x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
            x ^= x >> 33;
            x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
            x ^= x >> 33;
            Value::Num((x >> 11) as f64 / (1u64 << 53) as f64)
        }
        "point" => {
            let x = it.num_arg(a, 0, "x", None)?;
            let y = it.num_arg(a, 1, "y", None)?;
            Value::Pt(p(x, y))
        }
        "polar" => {
            let r = it.num_arg(a, 0, "r", None)?;
            let d = it.num_arg(a, 1, "degrees", None)?.to_radians();
            Value::Pt(p(r * m::cos(d), r * m::sin(d)))
        }
        "dist" => {
            let x = it.pt_arg(a, 0, "a")?;
            let y = it.pt_arg(a, 1, "b")?;
            Value::Num(x.dist(y))
        }
        "angle_of" => {
            let v = it.pt_arg(a, 0, "v")?;
            Value::Num(v.angle().to_degrees())
        }
        "rotated" => {
            let v = it.pt_arg(a, 0, "v")?;
            let d = it.num_arg(a, 1, "degrees", None)?;
            let about = match a.opt("about") {
                Some(x) => it.point(&x)?,
                None => P::ZERO,
            };
            Value::Pt(about + (v - about).rotate(d.to_radians()))
        }
        "norm" => {
            let v = it.pt_arg(a, 0, "v")?;
            Value::Pt(v.norm())
        }
        "midpoint" => {
            let x = it.pt_arg(a, 0, "a")?;
            let y = it.pt_arg(a, 1, "b")?;
            Value::Pt(x.lerp(y, 0.5))
        }
        "rgb" => {
            let r = it.num_arg(a, 0, "r", None)?;
            let g = it.num_arg(a, 1, "g", None)?;
            let b = it.num_arg(a, 2, "b", None)?;
            let k = if r > 1.0 || g > 1.0 || b > 1.0 { 255.0 } else { 1.0 };
            let alpha = it.num_opt(a, "alpha", 1.0)?;
            Value::Color(Color::rgba((r / k) as f32, (g / k) as f32, (b / k) as f32, alpha as f32))
        }
        "mix" => {
            let x = a.arg(0, "a");
            let y = a.arg(1, "b");
            let t = it.num_arg(a, 2, "t", Some(0.5))?;
            match (x, y) {
                (Some(x), Some(y)) => {
                    let (c0, c1) = (it.color_of(&x)?, it.color_of(&y)?);
                    Value::Color(c0.lerp(c1, t as f32))
                }
                _ => return it.err("mix() needs two colours: mix(blue, red, 0.3)", None),
            }
        }
        "len" => match a.arg(0, "x") {
            Some(Value::List(l)) => Value::Num(l.len() as f64),
            Some(Value::Str(s)) => Value::Num(s.chars().count() as f64),
            Some(Value::Obj(id)) => match &it.scene().objects[id].content {
                Content::Group(c) => Value::Num(c.len() as f64),
                _ => Value::Num(1.0),
            },
            Some(o) => return it.err(format!("len() needs a list, got a {}", o.type_name()), None),
            None => return it.err("len() needs a list", None),
        },
        "range" => {
            let x = it.num_arg(a, 0, "a", None)?;
            let (lo, hi) = match a.arg(1, "b") {
                Some(v) => (x, it.num(&v)?),
                None => (0.0, x),
            };
            let step = it.num_arg(a, 2, "step", Some(1.0))?;
            if step == 0.0 {
                return it.err("range() step cannot be 0", None);
            }
            if ((hi - lo) / step).abs() > 1_000_000.0 {
                return it.err("range is too large", None);
            }
            let mut out = Vec::new();
            let mut v = lo;
            while (step > 0.0 && v < hi - 1e-9) || (step < 0.0 && v > hi + 1e-9) {
                out.push(Value::Num(v));
                v += step;
            }
            Value::List(Rc::new(out))
        }
        "reverse" => {
            let l = match a.arg(0, "list") {
                Some(v) => it.list_of(&v)?,
                None => return it.err("reverse() needs a list", None),
            };
            let mut v = (*l).clone();
            v.reverse();
            Value::List(Rc::new(v))
        }
        "append" => {
            let l = match a.arg(0, "list") {
                Some(v) => it.list_of(&v)?,
                None => return it.err("append() needs a list and a value", None),
            };
            let mut v = (*l).clone();
            v.extend(a.rest(1));
            Value::List(Rc::new(v))
        }
        "swap" => {
            let l = match a.arg(0, "list") {
                Some(v) => it.list_of(&v)?,
                None => return it.err("swap() needs a list and two indices: swap(list, i, j)", None),
            };
            let i = it.num_arg(a, 1, "i", None)?;
            let j = it.num_arg(a, 2, "j", None)?;
            let n = l.len() as f64;
            if i < 0.0 || j < 0.0 || i >= n || j >= n {
                return it.err(format!("swap() index out of range for a list of length {n}"), None);
            }
            let mut v = (*l).clone();
            v.swap(i as usize, j as usize);
            Value::List(Rc::new(v))
        }
        "str" => {
            let v = match a.arg(0, "x") {
                Some(v) => v,
                None => return it.err("str() needs a value", None),
            };
            Value::Str(Rc::from(it.to_display(&v)?.as_str()))
        }
        "fmt" => {
            let x = it.num_arg(a, 0, "x", None)?;
            let d = it.num_arg(a, 1, "digits", Some(2.0))?.clamp(0.0, 10.0) as usize;
            Value::Str(Rc::from(fmt_num(x, Some(d)).as_str()))
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}

/// Methods on values: `ax.c2p(x, y)`, `g.node(i)`, `t.cell(r, c)`, `grp.get(i)`.
pub fn method(it: &mut Interp, target: &Value, name: &str, vals: Vec<(Option<String>, Value)>) -> R<Value> {
    let mut a = Args::new("method", vals);
    let r = method_inner(it, target, name, &mut a)?;
    a.finish(it)?;
    Ok(r)
}

fn method_inner(it: &mut Interp, target: &Value, name: &str, a: &mut Args) -> R<Value> {
    let id = match target {
        Value::Obj(id) => *id,
        Value::Geo(_) | Value::GeoGroup(_) => return it.err(format!("'.{name}()' is not available on objects built inside a dynamic object"), None),
        other => return it.err(format!("a {} has no method '{name}'", other.type_name()), None),
    };
    match name {
        "c2p" | "n2p" => {
            let ax = match it.scene().objects[id].axes {
                Some(ax) => ax,
                None => return it.err(format!("'.{name}()' needs axes, a number line or a plane"), None),
            };
            let x = it.num_arg(a, 0, "x", None)?;
            let y = it.num_arg(a, 1, "y", Some(0.0))?;
            let q = ax.c2p(x, y);
            Ok(Value::Pt(axes_world(it, id, q)))
        }
        "p2c" => {
            let ax = match it.scene().objects[id].axes {
                Some(ax) => ax,
                None => return it.err("'.p2c()' needs axes or a plane", None),
            };
            let q = it.pt_arg(a, 0, "p")?;
            let t = it.t;
            let inv = it.scene().world_xf(id, t).invert().unwrap_or(Affine::IDENTITY);
            let (x, y) = ax.p2c(inv.apply(q));
            Ok(Value::Pt(p(x, y)))
        }
        "get" | "node" | "cell" | "edge" => {
            let children = match &it.scene().objects[id].content {
                Content::Group(c) => c.clone(),
                _ => return it.err(format!("'.{name}()' needs a group"), None),
            };
            let meta = it.scene().objects[id].meta.clone();
            let i = match name {
                "cell" => {
                    let r = it.num_arg(a, 0, "row", None)? as usize;
                    let c = it.num_arg(a, 1, "col", None)? as usize;
                    let cols = meta.get(1).copied().unwrap_or(1.0) as usize;
                    r * cols + c
                }
                "edge" => {
                    let k = it.num_arg(a, 0, "k", None)? as usize;
                    meta.first().copied().unwrap_or(0.0) as usize + k
                }
                _ => it.num_arg(a, 0, "i", None)? as usize,
            };
            match children.get(i) {
                Some(c) => Ok(Value::Obj(*c)),
                None => it.err(format!("index {i} is out of range (the object has {} parts)", children.len()), None),
            }
        }
        _ => it.err(format!("unknown method '{name}'"), Some("methods: c2p(x, y), n2p(x), p2c(point), get(i), node(i), edge(k), cell(row, col)".into())),
    }
}

/// Axes coordinates are stored in the axes' own space; follow the axes if they move.
pub fn axes_world(it: &mut Interp, id: ObjId, q: P) -> P {
    let animated = it.scene().tracks.keys().any(|(t, _)| *t == crate::scene::Target::Obj(id));
    if animated {
        it.dyn_flag = true;
        it.sync();
    }
    let t = it.t;
    it.scene().world_xf(id, t).apply(q)
}
