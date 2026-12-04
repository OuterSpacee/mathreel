//! Scene graph, animated properties and frame evaluation.
//!
//! A scene is a list of objects (each a list of styled parts, or a group of other
//! objects) plus property tracks. A track holds timed segments (`Seg`); the value of a
//! property at time `t` comes from the last segment that started at or before `t`,
//! interpolated from the value the property had when that segment started.

use crate::color::{Color, Theme};
use crate::ease::Ease;
use crate::geom::{align_paths, lerp_paths, Affine, BBox, Path, P};
use crate::raster::{Cap, Join, Paint};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

pub type ObjId = usize;

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub fill: Option<Paint>,
    pub fill_opacity: f32,
    pub stroke: Option<Paint>,
    pub stroke_opacity: f32,
    /// Stroke width in pixels at 1080p (scaled with output resolution and camera zoom).
    pub stroke_width: f64,
    pub cap: Cap,
    pub join: Join,
    /// Dash pattern in scene units.
    pub dash: Option<(Vec<f64>, f64)>,
}

impl Default for Style {
    fn default() -> Self {
        Style { fill: None, fill_opacity: 1.0, stroke: None, stroke_opacity: 1.0, stroke_width: 4.0, cap: Cap::Round, join: Join::Round, dash: None }
    }
}

impl Style {
    pub fn stroke(c: Color, width: f64) -> Style {
        Style { stroke: Some(Paint::Solid(c)), stroke_width: width, ..Style::default() }
    }
    pub fn fill(c: Color) -> Style {
        Style { fill: Some(Paint::Solid(c)), stroke: None, ..Style::default() }
    }
    pub fn has_stroke(&self) -> bool {
        self.stroke.is_some() && self.stroke_width > 0.0 && self.stroke_opacity > 0.0
    }
    pub fn has_fill(&self) -> bool {
        self.fill.is_some() && self.fill_opacity > 0.0
    }
    /// Main visible colour (for descriptions).
    pub fn main_color(&self) -> Option<Color> {
        if self.has_fill() {
            self.fill.as_ref().map(|p| p.base_color())
        } else if self.has_stroke() {
            self.stroke.as_ref().map(|p| p.base_color())
        } else {
            None
        }
    }
    fn lerp(&self, o: &Style, t: f64) -> Style {
        let tf = t as f32;
        let lp = |a: &Option<Paint>, ao: f32, b: &Option<Paint>, bo: f32| -> (Option<Paint>, f32) {
            match (a, b) {
                (Some(x), Some(y)) => (Some(x.lerp(y, tf)), ao + (bo - ao) * tf),
                (Some(x), None) => (Some(x.clone()), ao * (1.0 - tf)),
                (None, Some(y)) => (Some(y.clone()), bo * tf),
                (None, None) => (None, 0.0),
            }
        };
        let (fill, fill_opacity) = lp(&self.fill, self.fill_opacity, &o.fill, o.fill_opacity);
        let (stroke, stroke_opacity) = lp(&self.stroke, self.stroke_opacity, &o.stroke, o.stroke_opacity);
        let sw = |s: &Style| if s.stroke.is_some() { s.stroke_width } else { 0.0 };
        Style {
            fill,
            fill_opacity,
            stroke,
            stroke_opacity,
            stroke_width: sw(self) + (sw(o) - sw(self)) * t,
            cap: if t < 0.5 { self.cap } else { o.cap },
            join: if t < 0.5 { self.join } else { o.join },
            dash: if t < 0.5 { self.dash.clone() } else { o.dash.clone() },
        }
    }
}

/// One drawable piece of an object: a path with a transform and a style.
#[derive(Clone, Debug)]
pub struct Part {
    pub path: Arc<Path>,
    pub xf: Affine,
    pub style: Style,
    /// Identity used to match parts when morphing equations (0 = none).
    pub key: u64,
    /// Set on the pieces of an arrow, so a shearing transform moves the arrow's ends
    /// but keeps its head in its normal shape.
    pub arrow: Option<ArrowRole>,
}

/// How a part belongs to an arrow (coordinates are in the part's own space).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ArrowRole {
    /// The shaft from `a` to `b`, cut back by `trim_a`/`trim_b` where a head sits.
    Shaft { a: P, b: P, trim_a: f64, trim_b: f64 },
    /// A head with its point at `tip`, pointing along the unit vector `dir`.
    Head { tip: P, dir: P, len: f64 },
}

impl ArrowRole {
    /// The piece redrawn under `m` with the ends moved by `m` and the head kept in shape
    /// (scaled by the transform's mean scale factor).
    pub fn rebuild(&self, m: &Affine) -> Path {
        let s = m.mean_scale();
        match *self {
            ArrowRole::Shaft { a, b, trim_a, trim_b } => {
                let (a, b) = (m.apply(a), m.apply(b));
                let d = (b - a).norm();
                crate::geom::polygon_path(&[a + d * (trim_a * s), b - d * (trim_b * s)], false)
            }
            ArrowRole::Head { tip, dir, len } => crate::shapes::arrow_head_path(m.apply(tip), m.apply_vec(dir), len * s),
        }
    }
}

/// True when `m` keeps shapes (rotation, uniform scale, reflection, translation).
fn is_similarity(m: &Affine) -> bool {
    let tol = 1e-9 * (m.a.abs() + m.b.abs() + m.c.abs() + m.d.abs()).max(1e-12);
    ((m.a - m.d).abs() <= tol && (m.b + m.c).abs() <= tol) || ((m.a + m.d).abs() <= tol && (m.b - m.c).abs() <= tol)
}

impl Part {
    pub fn new(path: Path, style: Style) -> Part {
        Part { path: Arc::new(path), xf: Affine::IDENTITY, style, key: 0, arrow: None }
    }
    pub fn bbox(&self) -> BBox {
        self.path.bbox().transform(&self.xf)
    }
}

/// Mapping from axes coordinates to scene coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxesMap {
    pub x_range: (f64, f64),
    pub y_range: (f64, f64),
    pub origin: P,
    /// Scene units per axis unit.
    pub sx: f64,
    pub sy: f64,
    pub log_x: bool,
    pub log_y: bool,
}

impl AxesMap {
    pub fn c2p(&self, x: f64, y: f64) -> P {
        let fx = if self.log_x { crate::m::log10(x.max(1e-300)) } else { x };
        let fy = if self.log_y { crate::m::log10(y.max(1e-300)) } else { y };
        P { x: self.origin.x + fx * self.sx, y: self.origin.y + fy * self.sy }
    }
    pub fn p2c(&self, q: P) -> (f64, f64) {
        ((q.x - self.origin.x) / self.sx, (q.y - self.origin.y) / self.sy)
    }
}

/// Geometry that is recomputed every frame (objects whose arguments depend on value
/// trackers or on other objects' positions).
pub trait DynGeo {
    fn eval(&self, scene: &Scene, t: f64) -> Result<Vec<Part>, String>;
}

#[derive(Clone)]
pub enum Content {
    Parts(Vec<Part>),
    Dyn(Rc<dyn DynGeo>),
    Group(Vec<ObjId>),
}

#[derive(Clone)]
pub struct Object {
    pub name: String,
    pub kind: String,
    pub content: Content,
    pub parent: Option<ObjId>,
    pub z: f64,
    pub fixed: bool,
    pub pivot: P,
    /// Source text for text and TeX objects.
    pub text: Option<String>,
    /// Font size (px at 1080p) for text objects.
    pub font_px: Option<f64>,
    pub axes: Option<AxesMap>,
    /// Line of the script that created this object (for messages).
    pub line: usize,
    /// Kind-specific numbers (line end points, graph vertex count, table size).
    pub meta: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vis {
    Unset,
    Shown,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Prop {
    Shift,
    Rot,
    Scale,
    Opacity,
    Mix,
    Draw,
    Vis,
    Matrix,
    Value,
    CamCenter,
    CamZoom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum V {
    Num(f64),
    Pt(P),
    Mix(Color, f64),
    Draw(f64, f64),
    Vis(Vis),
    Mat([f64; 4]),
}

impl V {
    fn add(self, d: V) -> V {
        match (self, d) {
            (V::Num(a), V::Num(b)) => V::Num(a + b),
            (V::Pt(a), V::Pt(b)) => V::Pt(a + b),
            (a, _) => a,
        }
    }
    fn mul(self, d: V) -> V {
        match (self, d) {
            (V::Num(a), V::Num(b)) => V::Num(a * b),
            (V::Pt(a), V::Pt(b)) => V::Pt(P { x: a.x * b.x, y: a.y * b.y }),
            (V::Mat(a), V::Mat(b)) => {
                // b applied after a
                V::Mat([b[0] * a[0] + b[1] * a[2], b[0] * a[1] + b[1] * a[3], b[2] * a[0] + b[3] * a[2], b[2] * a[1] + b[3] * a[3]])
            }
            (a, _) => a,
        }
    }
    fn lerp(self, b: V, t: f64) -> V {
        match (self, b) {
            (V::Num(x), V::Num(y)) => V::Num(x + (y - x) * t),
            (V::Pt(x), V::Pt(y)) => V::Pt(x.lerp(y, t)),
            (V::Mix(c0, a0), V::Mix(c1, a1)) => {
                let c0 = if a0 <= 0.0 { c1 } else { c0 };
                let c1 = if a1 <= 0.0 { c0 } else { c1 };
                V::Mix(c0.lerp(c1, t as f32), a0 + (a1 - a0) * t)
            }
            (V::Draw(p0, _), V::Draw(p1, l1)) => V::Draw(p0 + (p1 - p0) * t, l1),
            (V::Mat(a), V::Mat(b)) => {
                let mut r = [0.0; 4];
                for i in 0..4 {
                    r[i] = a[i] + (b[i] - a[i]) * t;
                }
                V::Mat(r)
            }
            (V::Vis(_), V::Vis(v)) => V::Vis(v),
            (_, b) => b,
        }
    }
    pub fn num(self) -> f64 {
        match self {
            V::Num(x) => x,
            _ => 0.0,
        }
    }
    pub fn pt(self) -> P {
        match self {
            V::Pt(x) => x,
            _ => P::ZERO,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Op {
    To(V),
    By(V),
    Times(V),
    FromTo(V, V),
}

#[derive(Clone, Debug)]
pub struct Seg {
    pub start: f64,
    pub dur: f64,
    pub ease: Ease,
    pub op: Op,
    pub order: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub segs: Vec<Seg>,
    froms: Vec<V>,
    dirty: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    Obj(ObjId),
    Tracker(usize),
    Camera,
}

#[derive(Clone, Debug)]
pub struct Morph {
    pub a: ObjId,
    pub b: ObjId,
    pub start: f64,
    pub dur: f64,
    pub ease: Ease,
    /// Match parts by key (equations, text) instead of by index.
    pub keyed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aspect {
    Wide,
    Square,
    Tall,
}

impl Aspect {
    pub fn parse(s: &str) -> Option<Aspect> {
        match s {
            "16:9" | "wide" | "landscape" => Some(Aspect::Wide),
            "1:1" | "square" => Some(Aspect::Square),
            "9:16" | "tall" | "portrait" => Some(Aspect::Tall),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Aspect::Wide => "16:9",
            Aspect::Square => "1:1",
            Aspect::Tall => "9:16",
        }
    }
    /// Frame size in scene units; the short side is always 8.
    pub fn frame_units(self) -> (f64, f64) {
        match self {
            Aspect::Wide => (8.0 * 16.0 / 9.0, 8.0),
            Aspect::Square => (8.0, 8.0),
            Aspect::Tall => (8.0, 8.0 * 16.0 / 9.0),
        }
    }
    /// Pixel size for a given short side.
    pub fn pixels(self, short: u32) -> (u32, u32) {
        let long = ((short as u64 * 16 + 4) / 9) as u32;
        let long = long + (long & 1);
        match self {
            Aspect::Wide => (long, short),
            Aspect::Square => (short, short),
            Aspect::Tall => (short, long),
        }
    }
}

/// Marks a point on the timeline (end of a top-level step), for previews.
#[derive(Clone, Debug)]
pub struct Mark {
    pub time: f64,
    pub label: String,
}

#[derive(Clone)]
pub struct Scene {
    pub objects: Vec<Object>,
    pub tracks: BTreeMap<(Target, Prop), Track>,
    pub tracker_base: Vec<f64>,
    pub tracker_names: Vec<String>,
    pub morphs: Vec<Morph>,
    pub theme: Theme,
    pub bg: Color,
    pub aspect: Aspect,
    pub fps: f64,
    pub duration: f64,
    pub marks: Vec<Mark>,
    seg_order: usize,
}

/// A part resolved to scene coordinates at a given time, ready to draw.
#[derive(Clone, Debug)]
pub struct Item {
    pub path: Arc<Path>,
    pub xf: Affine,
    pub style: Style,
    pub obj: ObjId,
    pub z: f64,
    pub fixed: bool,
    pub key: u64,
}

impl Item {
    pub fn bbox(&self) -> BBox {
        let b = self.path.bbox().transform(&self.xf);
        if self.style.has_stroke() && !self.style.has_fill() {
            // approximate half the stroke width in scene units at 1080p
            b.pad(self.style.stroke_width * 0.5 * 8.0 / 1080.0)
        } else {
            b
        }
    }
}

pub struct Frame {
    pub items: Vec<Item>,
    pub cam_center: P,
    pub cam_zoom: f64,
    pub bg: Color,
}

fn ease_progress(seg: &Seg, t: f64) -> f64 {
    if seg.dur <= 0.0 {
        return seg.ease.apply(1.0);
    }
    seg.ease.apply(((t - seg.start) / seg.dur).clamp(0.0, 1.0))
}

fn apply_op(from: V, op: &Op, p: f64) -> V {
    match op {
        Op::To(v) => from.lerp(*v, p),
        Op::By(d) => from.lerp(from.add(*d), p),
        Op::Times(k) => from.lerp(from.mul(*k), p),
        Op::FromTo(a, b) => a.lerp(*b, p),
    }
}

pub fn base_value(prop: Prop) -> V {
    match prop {
        Prop::Shift => V::Pt(P::ZERO),
        Prop::Rot => V::Num(0.0),
        Prop::Scale => V::Pt(P { x: 1.0, y: 1.0 }),
        Prop::Opacity => V::Num(1.0),
        Prop::Mix => V::Mix(Color::TRANSPARENT, 0.0),
        Prop::Draw => V::Draw(1.0, 0.0),
        Prop::Vis => V::Vis(Vis::Unset),
        Prop::Matrix => V::Mat([1.0, 0.0, 0.0, 1.0]),
        Prop::Value => V::Num(0.0),
        Prop::CamCenter => V::Pt(P::ZERO),
        Prop::CamZoom => V::Num(1.0),
    }
}

impl Track {
    fn prepare(&mut self, base: V) {
        if !self.dirty && self.froms.len() == self.segs.len() {
            return;
        }
        self.segs.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap().then(a.order.cmp(&b.order)));
        self.froms.clear();
        for i in 0..self.segs.len() {
            let t = self.segs[i].start;
            let v = Self::value_upto(&self.segs[..i], &self.froms, base, t);
            self.froms.push(v);
        }
        self.dirty = false;
    }
    fn value_upto(segs: &[Seg], froms: &[V], base: V, t: f64) -> V {
        let mut k = None;
        for (i, s) in segs.iter().enumerate() {
            if s.start <= t + 1e-12 {
                k = Some(i);
            } else {
                break;
            }
        }
        match k {
            None => base,
            Some(i) => apply_op(froms[i], &segs[i].op, ease_progress(&segs[i], t)),
        }
    }
    fn value(&self, base: V, t: f64) -> V {
        Self::value_upto(&self.segs, &self.froms, base, t)
    }
}

impl Scene {
    pub fn new(theme: Theme, aspect: Aspect) -> Scene {
        let bg = theme.bg;
        Scene {
            objects: Vec::new(),
            tracks: BTreeMap::new(),
            tracker_base: Vec::new(),
            tracker_names: Vec::new(),
            morphs: Vec::new(),
            theme,
            bg,
            aspect,
            fps: 30.0,
            duration: 0.0,
            marks: Vec::new(),
            seg_order: 0,
        }
    }

    pub fn frame_units(&self) -> (f64, f64) {
        self.aspect.frame_units()
    }

    pub fn frame_box(&self) -> BBox {
        let (w, h) = self.frame_units();
        BBox { min: P { x: -w / 2.0, y: -h / 2.0 }, max: P { x: w / 2.0, y: h / 2.0 } }
    }

    pub fn add_object(&mut self, obj: Object) -> ObjId {
        self.objects.push(obj);
        self.objects.len() - 1
    }

    pub fn add_tracker(&mut self, name: &str, v: f64) -> usize {
        self.tracker_base.push(v);
        self.tracker_names.push(name.to_string());
        self.tracker_base.len() - 1
    }

    pub fn add_seg(&mut self, target: Target, prop: Prop, start: f64, dur: f64, ease: Ease, op: Op) {
        let order = self.seg_order;
        self.seg_order += 1;
        let tr = self.tracks.entry((target, prop)).or_default();
        tr.segs.push(Seg { start, dur: dur.max(0.0), ease, op, order });
        tr.dirty = true;
        self.duration = self.duration.max(start + dur.max(0.0));
    }

    /// Make all tracks ready for evaluation (call after building).
    pub fn prepare(&mut self) {
        let keys: Vec<(Target, Prop)> = self.tracks.keys().cloned().collect();
        for k in keys {
            let base = self.base_for(k.0, k.1);
            self.tracks.get_mut(&k).unwrap().prepare(base);
        }
    }

    fn base_for(&self, target: Target, prop: Prop) -> V {
        match (target, prop) {
            (Target::Tracker(i), Prop::Value) => V::Num(self.tracker_base[i]),
            _ => base_value(prop),
        }
    }

    /// Value of a property at time `t`. Tracks must be prepared.
    pub fn value(&self, target: Target, prop: Prop, t: f64) -> V {
        let base = self.base_for(target, prop);
        match self.tracks.get(&(target, prop)) {
            None => base,
            Some(tr) => {
                if tr.dirty {
                    let mut c = tr.clone();
                    c.prepare(base);
                    c.value(base, t)
                } else {
                    tr.value(base, t)
                }
            }
        }
    }

    pub fn tracker_value(&self, id: usize, t: f64) -> f64 {
        self.value(Target::Tracker(id), Prop::Value, t).num()
    }

    /// Local transform of an object (not including its parents).
    pub fn local_xf(&self, id: ObjId, t: f64) -> Affine {
        let o = Target::Obj(id);
        let shift = self.value(o, Prop::Shift, t).pt();
        let rot = self.value(o, Prop::Rot, t).num();
        let sc = self.value(o, Prop::Scale, t).pt();
        let mat = match self.value(o, Prop::Matrix, t) {
            V::Mat(m) => m,
            _ => [1.0, 0.0, 0.0, 1.0],
        };
        let pv = self.objects[id].pivot;
        let mut xf = Affine::translate(-pv);
        if sc.x != 1.0 || sc.y != 1.0 {
            xf = xf.then(Affine::scale(sc.x, sc.y));
        }
        if rot != 0.0 {
            xf = xf.then(Affine::rotate(rot));
        }
        xf = xf.then(Affine::translate(pv + shift));
        if mat != [1.0, 0.0, 0.0, 1.0] {
            xf = xf.then(Affine::linear(mat[0], mat[1], mat[2], mat[3]));
        }
        xf
    }

    /// Transform from an object's own coordinates to scene coordinates.
    pub fn world_xf(&self, id: ObjId, t: f64) -> Affine {
        let local = self.local_xf(id, t);
        match self.objects[id].parent {
            Some(p) => local.then(self.world_xf(p, t)),
            None => local,
        }
    }

    pub fn parts_at(&self, id: ObjId, t: f64) -> Vec<Part> {
        match &self.objects[id].content {
            Content::Parts(p) => p.clone(),
            Content::Dyn(d) => d.eval(self, t).unwrap_or_default(),
            Content::Group(_) => Vec::new(),
        }
    }

    /// Resolved items of an object and its descendants at time `t`, ignoring the
    /// object's own visibility (descendants explicitly hidden are skipped).
    pub fn object_items(&self, id: ObjId, t: f64) -> Vec<Item> {
        let mut out = Vec::new();
        let parent_xf = match self.objects[id].parent {
            Some(p) => self.world_xf(p, t),
            None => Affine::IDENTITY,
        };
        self.collect_opts(id, t, &parent_xf, true, &mut out, None, true);
        out
    }

    fn collect(&self, id: ObjId, t: f64, parent_xf: &Affine, parent_drawn: bool, out: &mut Vec<Item>, z_in: Option<f64>) {
        self.collect_opts(id, t, parent_xf, parent_drawn, out, z_in, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_opts(&self, id: ObjId, t: f64, parent_xf: &Affine, parent_drawn: bool, out: &mut Vec<Item>, z_in: Option<f64>, force: bool) {
        let obj = &self.objects[id];
        let target = Target::Obj(id);
        let vis = match self.value(target, Prop::Vis, t) {
            _ if force => Vis::Shown,
            V::Vis(v) => v,
            _ => Vis::Unset,
        };
        let drawn = match vis {
            Vis::Shown => true,
            Vis::Hidden => false,
            Vis::Unset => parent_drawn,
        };
        let xf = self.local_xf(id, t).then(*parent_xf);
        let z = if obj.z != 0.0 { obj.z } else { z_in.unwrap_or(0.0) };
        let start = out.len();
        match &obj.content {
            Content::Group(children) => {
                for c in children {
                    self.collect(*c, t, &xf, drawn, out, Some(z));
                }
            }
            _ => {
                if drawn {
                    for part in self.parts_at(id, t) {
                        let full = part.xf.then(xf);
                        let (path, xf) = match &part.arrow {
                            Some(role) if !is_similarity(&full) => (Arc::new(role.rebuild(&full)), Affine::IDENTITY),
                            _ => (part.path, full),
                        };
                        out.push(Item { path, xf, style: part.style, obj: id, z, fixed: obj.fixed, key: part.key });
                    }
                }
            }
        }
        if out.len() == start {
            return;
        }
        if obj.fixed {
            for it in &mut out[start..] {
                it.fixed = true;
            }
        }
        // Group-level effects apply to everything collected under this object.
        let opacity = self.value(target, Prop::Opacity, t).num() as f32;
        if opacity < 1.0 {
            for it in &mut out[start..] {
                it.style.fill_opacity *= opacity.max(0.0);
                it.style.stroke_opacity *= opacity.max(0.0);
            }
        }
        if let V::Mix(c, a) = self.value(target, Prop::Mix, t) {
            if a > 0.0 {
                let a = a as f32;
                for it in &mut out[start..] {
                    let f = |x: Color| {
                        let m = x.lerp(c, a);
                        m.with_alpha(x.a)
                    };
                    it.style.fill = it.style.fill.as_ref().map(|p| p.map_colors(f));
                    it.style.stroke = it.style.stroke.as_ref().map(|p| p.map_colors(f));
                }
            }
        }
        if let V::Draw(p, lag) = self.value(target, Prop::Draw, t) {
            if p < 1.0 {
                let mut items: Vec<Item> = out.drain(start..).collect();
                apply_draw(&mut items, p, lag);
                out.extend(items);
            }
        }
    }

    /// Everything to draw at time `t`, sorted by z.
    pub fn frame(&self, t: f64) -> Frame {
        let mut items = Vec::new();
        for (id, obj) in self.objects.iter().enumerate() {
            if obj.parent.is_none() {
                self.collect(id, t, &Affine::IDENTITY, false, &mut items, None);
            }
        }
        for m in &self.morphs {
            if t >= m.start && t < m.start + m.dur {
                let p = m.ease.apply(((t - m.start) / m.dur.max(1e-9)).clamp(0.0, 1.0));
                let a = self.object_items(m.a, m.start);
                let b = self.object_items(m.b, t);
                items.extend(morph_items(&a, &b, p, m.keyed));
            }
        }
        items.sort_by(|a, b| a.z.partial_cmp(&b.z).unwrap_or(core::cmp::Ordering::Equal));
        Frame {
            items,
            cam_center: self.value(Target::Camera, Prop::CamCenter, t).pt(),
            cam_zoom: self.value(Target::Camera, Prop::CamZoom, t).num().max(1e-6),
            bg: self.bg,
        }
    }

    /// Bounding box (scene units) of an object at time `t`, whether or not it is visible.
    pub fn bbox_at(&self, id: ObjId, t: f64) -> BBox {
        let mut b = BBox::EMPTY;
        for it in self.object_items(id, t) {
            b = b.union(&it.path.bbox().transform(&it.xf));
        }
        if b.is_empty() {
            let c = self.world_xf(id, t).apply(self.objects[id].pivot);
            return BBox { min: c, max: c };
        }
        b
    }

    pub fn is_visible(&self, id: ObjId, t: f64) -> bool {
        let mut cur = Some(id);
        let mut explicit = None;
        while let Some(i) = cur {
            match self.value(Target::Obj(i), Prop::Vis, t) {
                V::Vis(Vis::Shown) if explicit.is_none() => explicit = Some(true),
                V::Vis(Vis::Hidden) if explicit.is_none() => explicit = Some(false),
                V::Vis(Vis::Hidden) => return false,
                _ => {}
            }
            cur = self.objects[i].parent;
        }
        explicit.unwrap_or(false)
    }

    /// All descendants of an object (including itself) in drawing order.
    pub fn descendants(&self, id: ObjId) -> Vec<ObjId> {
        let mut out = vec![id];
        if let Content::Group(ch) = &self.objects[id].content {
            for c in ch {
                out.extend(self.descendants(*c));
            }
        }
        out
    }
}

/// Progress of part `i` of `n` given overall progress `p` and a lag ratio.
pub fn part_progress(p: f64, i: usize, n: usize, lag: f64) -> f64 {
    if n <= 1 {
        return p.clamp(0.0, 1.0);
    }
    let total = 1.0 + (n - 1) as f64 * lag;
    (p * total - i as f64 * lag).clamp(0.0, 1.0)
}

/// Draw-on effect: strokes are revealed along their length; fill-only shapes get their
/// outline drawn first and then fill in.
fn apply_draw(items: &mut Vec<Item>, p: f64, lag: f64) {
    let n = items.len();
    let mut out = Vec::with_capacity(n);
    for (i, mut it) in items.drain(..).enumerate() {
        let q = part_progress(p, i, n, lag);
        if q <= 0.0 {
            continue;
        }
        if q >= 1.0 {
            out.push(it);
            continue;
        }
        if it.style.has_stroke() {
            // Fill (if any) fades in under the full outline while the stroke is revealed.
            if it.style.has_fill() {
                let mut f = it.clone();
                f.style.stroke = None;
                f.style.fill_opacity *= (q * q) as f32;
                out.push(f);
                it.style.fill = None;
            }
            it.path = Arc::new(it.path.partial(0.0, q));
            out.push(it);
        } else if it.style.has_fill() {
            let color = it.style.fill.clone().unwrap();
            let border_q = (2.0 * q).min(1.0);
            let fill_q = (2.0 * q - 1.0).clamp(0.0, 1.0);
            if fill_q > 0.0 {
                let mut f = it.clone();
                f.style.fill_opacity *= fill_q as f32;
                out.push(f);
            }
            let mut b = it.clone();
            b.path = Arc::new(it.path.partial(0.0, border_q));
            b.style.fill = None;
            b.style.stroke = Some(color);
            b.style.stroke_opacity = it.style.fill_opacity * (1.0 - fill_q as f32);
            b.style.stroke_width = 2.0;
            b.style.dash = None;
            out.push(b);
        }
    }
    *items = out;
}

fn lerp_affine(a: &Affine, b: &Affine, t: f64) -> Affine {
    let l = |x: f64, y: f64| x + (y - x) * t;
    Affine { a: l(a.a, b.a), b: l(a.b, b.b), c: l(a.c, b.c), d: l(a.d, b.d), e: l(a.e, b.e), f: l(a.f, b.f) }
}

/// Interpolate between two sets of items. Matched parts move and reshape; unmatched
/// parts of `a` fade out and unmatched parts of `b` fade in.
pub fn morph_items(a: &[Item], b: &[Item], p: f64, keyed: bool) -> Vec<Item> {
    let mut pairs: Vec<(Option<usize>, Option<usize>)> = Vec::new();
    if keyed {
        let mut used = vec![false; b.len()];
        let mut a_match = vec![None; a.len()];
        for (i, ia) in a.iter().enumerate() {
            if ia.key == 0 {
                continue;
            }
            // nearest unused part of b with the same key, preferring order
            if let Some(j) = (0..b.len()).find(|&j| !used[j] && b[j].key == ia.key) {
                used[j] = true;
                a_match[i] = Some(j);
            }
        }
        for (i, m) in a_match.iter().enumerate() {
            pairs.push((Some(i), *m));
        }
        for (j, u) in used.iter().enumerate() {
            if !u {
                pairs.push((None, Some(j)));
            }
        }
    } else {
        let n = a.len().max(b.len());
        if a.len() == 1 && b.len() > 1 || b.len() == 1 && a.len() > 1 {
            // one shape into many (or the reverse): merge into a single path
            let merge = |items: &[Item]| -> Item {
                let mut path = Path::new();
                for it in items {
                    path.append(&it.path.transform(&it.xf));
                }
                let mut first = items[0].clone();
                first.path = Arc::new(path);
                first.xf = Affine::IDENTITY;
                first
            };
            let ma = merge(a);
            let mb = merge(b);
            return morph_items(&[ma], &[mb], p, false);
        }
        for i in 0..n {
            pairs.push(((i < a.len()).then_some(i), (i < b.len()).then_some(i)));
        }
    }
    let mut out = Vec::new();
    let pf = p as f32;
    for (ia, ib) in pairs {
        match (ia, ib) {
            (Some(i), Some(j)) => {
                let (x, y) = (&a[i], &b[j]);
                let style = x.style.lerp(&y.style, p);
                let z = x.z + (y.z - x.z) * p;
                if Arc::ptr_eq(&x.path, &y.path) || *x.path == *y.path {
                    out.push(Item { path: Arc::clone(&x.path), xf: lerp_affine(&x.xf, &y.xf, p), style, obj: y.obj, z, fixed: y.fixed, key: y.key });
                } else {
                    let (pa, pb) = align_paths(&x.path.transform(&x.xf), &y.path.transform(&y.xf));
                    out.push(Item { path: Arc::new(lerp_paths(&pa, &pb, p)), xf: Affine::IDENTITY, style, obj: y.obj, z, fixed: y.fixed, key: y.key });
                }
            }
            (Some(i), None) => {
                let mut it = a[i].clone();
                let k = (1.0 - pf / 0.6).clamp(0.0, 1.0);
                it.style.fill_opacity *= k;
                it.style.stroke_opacity *= k;
                out.push(it);
            }
            (None, Some(j)) => {
                let mut it = b[j].clone();
                let k = ((pf - 0.4) / 0.6).clamp(0.0, 1.0);
                it.style.fill_opacity *= k;
                it.style.stroke_opacity *= k;
                out.push(it);
            }
            (None, None) => {}
        }
    }
    out
}

/// Placement helpers shared by constructors.
pub fn parts_bbox(parts: &[Part]) -> BBox {
    let mut b = BBox::EMPTY;
    for p in parts {
        b = b.union(&p.bbox());
    }
    b
}

pub fn translate_parts(parts: &mut [Part], d: P) {
    let t = Affine::translate(d);
    for p in parts {
        p.xf = p.xf.then(t);
    }
}

pub fn transform_parts(parts: &mut [Part], xf: &Affine) {
    for p in parts {
        p.xf = p.xf.then(*xf);
    }
}
