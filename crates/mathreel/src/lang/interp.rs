//! Tree-walking interpreter. Running a script builds a [`Scene`]: constructors register
//! objects, animations add timed segments at the timeline cursor.

use super::ast::*;
use super::error::ScriptError;
use super::value::*;
use crate::color::{named_color, Theme, ThemeKind};
use crate::geom::{p, BBox, P};
use crate::m;
use crate::scene::{Aspect, Content, DynGeo, Mark, ObjId, Part, Scene};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Overrides from the command line (they win over the script header).
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub theme: Option<ThemeKind>,
    pub aspect: Option<Aspect>,
    pub fps: Option<f64>,
}

pub enum SceneRef<'a> {
    Build(&'a mut Scene),
    Render(&'a Scene),
}

pub struct Interp<'a> {
    pub scene: SceneRef<'a>,
    /// Timeline cursor while building; frame time while rendering.
    pub t: f64,
    /// Set when an expression reads a tracker or an object's position.
    pub dyn_flag: bool,
    pub opts: Options,
    pub steps: u64,
    pub depth: usize,
    pub header_done: bool,
    pub auto_names: BTreeMap<String, usize>,
    /// Position of the statement or call being evaluated (for errors and object lines).
    pub line: usize,
    pub col: usize,
    pub top_level: bool,
    /// Depth of nested `par { }` blocks (timeline marks are only recorded outside them).
    pub par_depth: usize,
    /// Source position of the first argument of the built-in being called, if it is a
    /// string literal (used to point at the exact character of a TeX error).
    pub str_arg_pos: Option<(usize, usize)>,
}

pub const MAX_STEPS: u64 = 5_000_000;

pub enum Flow {
    Normal,
    Return(Value),
}

pub type R<T> = Result<T, ScriptError>;

/// Compile a script into a scene.
pub fn compile(src: &str, opts: &Options) -> Result<Scene, ScriptError> {
    let prog = super::parser::parse(src)?;
    let theme = Theme::new(opts.theme.unwrap_or(ThemeKind::Dark));
    let mut scene = Scene::new(theme, opts.aspect.unwrap_or(Aspect::Wide));
    if let Some(f) = opts.fps {
        scene.fps = f;
    }
    {
        let mut it = Interp {
            scene: SceneRef::Build(&mut scene),
            t: 0.0,
            dyn_flag: false,
            opts: opts.clone(),
            steps: 0,
            depth: 0,
            header_done: false,
            auto_names: BTreeMap::new(),
            line: 1,
            col: 1,
            top_level: true,
            par_depth: 0,
            str_arg_pos: None,
        };
        let env = Env::root();
        it.exec_top(&prog, &env)?;
        let end = it.t;
        let s = it.scene_mut();
        s.duration = s.duration.max(end);
    }
    scene.prepare();
    if scene.duration <= 0.0 {
        // a still image: give it one frame
        scene.duration = 1.0 / scene.fps;
    }
    Ok(scene)
}

/// Re-evaluates a constructor call every frame.
pub struct Thunk {
    pub call: Expr,
    pub env: Env,
    pub opts: Options,
}

thread_local! {
    static DYN_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Thunk {
    fn eval_value(&self, scene: &Scene, t: f64) -> Result<Value, String> {
        let depth = DYN_DEPTH.with(|d| d.get());
        if depth > 24 {
            return Err("objects depend on each other in a cycle".into());
        }
        DYN_DEPTH.with(|d| d.set(depth + 1));
        let mut it = Interp {
            scene: SceneRef::Render(scene),
            t,
            dyn_flag: false,
            opts: self.opts.clone(),
            steps: 0,
            depth: 0,
            header_done: true,
            auto_names: BTreeMap::new(),
            line: self.call.line,
            col: self.call.col,
            top_level: false,
            par_depth: 0,
            str_arg_pos: None,
        };
        let r = it.eval(&self.call, &self.env);
        DYN_DEPTH.with(|d| d.set(depth));
        r.map_err(|e| e.to_string())
    }
}

impl DynGeo for Thunk {
    fn eval(&self, scene: &Scene, t: f64) -> Result<Vec<Part>, String> {
        match self.eval_value(scene, t)? {
            v @ (Value::Geo(_) | Value::GeoGroup(_)) => Ok(super::builtins::flatten_geo(&v)),
            Value::Obj(id) => {
                Ok(scene.object_items(id, t).into_iter().map(|i| Part { path: i.path, xf: i.xf, style: i.style, key: i.key, arrow: None }).collect())
            }
            other => Err(format!("expected an object, got {}", other.type_name())),
        }
    }
}

/// Scene address, frame time bits, and the value the call produced there.
type FrameCache = std::cell::RefCell<Option<(usize, u64, Result<Value, String>)>>;

/// A group-building call re-evaluated once per frame and shared by the group's children.
pub struct GroupThunk {
    thunk: Thunk,
    /// Last result, keyed by scene address and frame time.
    cache: FrameCache,
}

impl GroupThunk {
    fn value(&self, scene: &Scene, t: f64) -> Result<Value, String> {
        let key = (scene as *const Scene as usize, t.to_bits());
        if let Some((s, tb, v)) = &*self.cache.borrow() {
            if (*s, *tb) == key {
                return v.clone();
            }
        }
        let v = self.thunk.eval_value(scene, t);
        *self.cache.borrow_mut() = Some((key.0, key.1, v.clone()));
        v
    }

    /// Geometry of the child at `path` (indices into nested groups).
    fn child(&self, scene: &Scene, t: f64, path: &[usize]) -> Result<Vec<Part>, String> {
        let mut v = self.value(scene, t)?;
        for &i in path {
            v = match v {
                Value::GeoGroup(kids) => kids.get(i).cloned().unwrap_or(Value::Nil),
                _ => Value::Nil,
            };
        }
        Ok(super::builtins::flatten_geo(&v))
    }
}

/// One child of a dynamic group. `off` carries any move made when the group was built
/// (placement, arrangement), which the per-frame re-evaluation does not repeat.
struct ChildThunk {
    root: Rc<GroupThunk>,
    path: Vec<usize>,
    off: P,
}

impl DynGeo for ChildThunk {
    fn eval(&self, scene: &Scene, t: f64) -> Result<Vec<Part>, String> {
        let mut parts = self.root.child(scene, t, &self.path)?;
        if self.off != P::ZERO {
            crate::scene::translate_parts(&mut parts, self.off);
        }
        Ok(parts)
    }
}

impl<'a> Interp<'a> {
    pub fn scene(&self) -> &Scene {
        match &self.scene {
            SceneRef::Build(s) => s,
            SceneRef::Render(s) => s,
        }
    }
    pub fn scene_mut(&mut self) -> &mut Scene {
        match &mut self.scene {
            SceneRef::Build(s) => s,
            SceneRef::Render(_) => unreachable!("scene is read-only while rendering"),
        }
    }
    pub fn building(&self) -> bool {
        matches!(self.scene, SceneRef::Build(_))
    }
    pub fn theme(&self) -> Theme {
        self.scene().theme.clone()
    }

    pub fn err<T>(&self, msg: impl Into<String>, hint: Option<String>) -> R<T> {
        Err(ScriptError::new(self.line, self.col, msg.into(), hint))
    }

    fn tick(&mut self) -> R<()> {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            return self
                .err("the script runs too long (more than 5 million steps)", Some("check for a loop that never ends or loops that are too large".into()));
        }
        Ok(())
    }

    /// Make sure property values reflect the segments added so far.
    pub fn sync(&mut self) {
        if let SceneRef::Build(s) = &mut self.scene {
            s.prepare();
        }
    }

    fn exec_top(&mut self, prog: &[Stmt], env: &Env) -> R<()> {
        for st in prog {
            self.top_level = true;
            if let Flow::Return(_) = self.exec(st, env)? {
                return self.err("'return' outside of a function", None);
            }
        }
        Ok(())
    }

    fn mark(&mut self, label: String) {
        if self.building() && self.par_depth == 0 {
            let t = self.t;
            let s = self.scene_mut();
            if s.marks.last().is_none_or(|m| m.time < t - 1e-9) {
                s.marks.push(Mark { time: t, label });
            }
        }
    }

    fn anim_label(&self, a: &Anim) -> String {
        let s = self.scene();
        let name = |id: ObjId| crate::api::display_name(s, id);
        match &a.kind {
            AnimKind::Group(kids) => {
                // "move(dot) x12" instead of twelve copies
                let mut parts: Vec<(String, usize)> = Vec::new();
                for k in kids.iter() {
                    let l = self.anim_label(k);
                    match parts.last_mut() {
                        Some((last, n)) if *last == l => *n += 1,
                        _ => parts.push((l, 1)),
                    }
                }
                let parts: Vec<String> = parts.into_iter().map(|(l, n)| if n > 1 { format!("{l} x{n}") } else { l }).collect();
                let mut out = parts.join(" + ");
                if out.chars().count() > 60 {
                    out = out.chars().take(57).collect::<String>() + "...";
                }
                out
            }
            AnimKind::Wait => format!("wait({})", fmt_num(a.duration.unwrap_or(1.0), None)),
            AnimKind::Set { tracker, value } => {
                let n = &s.tracker_names[*tracker];
                format!("set({}, {})", if n.is_empty() { "value" } else { n }, fmt_num(*value, None))
            }
            AnimKind::Camera { .. } => "camera".into(),
            AnimKind::Morph { a: x, b: y } => format!("morph({}, {})", name(*x), name(*y)),
            AnimKind::Create(o) | AnimKind::Write(o) | AnimKind::Uncreate(o) | AnimKind::Show(o) | AnimKind::Hide(o) => format!("{}({})", a.label, name(*o)),
            AnimKind::FadeIn { obj, .. }
            | AnimKind::FadeOut { obj, .. }
            | AnimKind::Grow { obj, .. }
            | AnimKind::Shrink { obj, .. }
            | AnimKind::Move { obj, .. }
            | AnimKind::Rotate { obj, .. }
            | AnimKind::Scale { obj, .. }
            | AnimKind::Recolor { obj, .. }
            | AnimKind::Indicate { obj, .. }
            | AnimKind::Circumscribe { obj, .. }
            | AnimKind::Highlight { obj, .. }
            | AnimKind::Flash { obj, .. }
            | AnimKind::Apply { obj, .. } => format!("{}({})", a.label, name(*obj)),
        }
    }

    pub fn exec_block(&mut self, stmts: &[Stmt], env: &Env) -> R<Flow> {
        for st in stmts {
            if let Flow::Return(v) = self.exec(st, env)? {
                return Ok(Flow::Return(v));
            }
        }
        Ok(Flow::Normal)
    }

    fn exec(&mut self, st: &Stmt, env: &Env) -> R<Flow> {
        self.tick()?;
        self.line = st.line;
        self.col = st.col;
        let top = self.top_level;
        self.top_level = false;
        let r = self.exec_inner(st, env, top);
        self.top_level = top;
        r
    }

    fn exec_inner(&mut self, st: &Stmt, env: &Env, _top: bool) -> R<Flow> {
        match &st.kind {
            StmtKind::Assign(name, e) => {
                if is_reserved(name) {
                    return self.err(format!("'{name}' is a built-in name and cannot be assigned"), Some("choose another variable name".into()));
                }
                let v = self.eval(e, env)?;
                if let (Value::Obj(id), true) = (&v, self.building()) {
                    let id = *id;
                    let s = self.scene_mut();
                    if s.objects[id].name.is_empty() || s.objects[id].name.starts_with('_') {
                        s.objects[id].name = name.clone();
                    }
                }
                if let (Value::Tracker(id), true) = (&v, self.building()) {
                    let id = *id;
                    let s = self.scene_mut();
                    if s.tracker_names[id].is_empty() {
                        s.tracker_names[id] = name.clone();
                    }
                }
                env.set(name, v);
            }
            StmtKind::Expr(e) => {
                let v = self.eval(e, env)?;
                self.line = st.line;
                self.col = st.col;
                self.play_value(&v)?;
            }
            StmtKind::Fn(def) => {
                if is_reserved(&def.name) {
                    return self.err(format!("'{}' is a built-in name", def.name), Some("choose another function name".into()));
                }
                env.set(&def.name, Value::Func(Rc::new(Closure { def: Rc::clone(def), env: env.clone() })));
            }
            StmtKind::For(var, iter, body) => {
                let it = self.eval(iter, env)?;
                let items: Vec<Value> = match it {
                    Value::List(l) => (*l).clone(),
                    Value::Num(n) => (0..n.max(0.0) as i64).map(|i| Value::Num(i as f64)).collect(),
                    Value::Tracker(_) => {
                        let n = self.num(&it)?;
                        (0..n.max(0.0) as i64).map(|i| Value::Num(i as f64)).collect()
                    }
                    other => return self.err(format!("cannot loop over a {}", other.type_name()), Some("use a range like 0..5 or a list".into())),
                };
                for item in items {
                    self.tick()?;
                    env.set(var, item);
                    if let Flow::Return(v) = self.exec_block(body, env)? {
                        return Ok(Flow::Return(v));
                    }
                }
            }
            StmtKind::If(arms, els) => {
                for (c, body) in arms {
                    let cv = self.eval(c, env)?;
                    if self.truthy(&cv)? {
                        return self.exec_block(body, env);
                    }
                }
                if let Some(b) = els {
                    return self.exec_block(b, env);
                }
            }
            StmtKind::Return(e) => {
                let v = match e {
                    Some(e) => self.eval(e, env)?,
                    None => Value::Nil,
                };
                return Ok(Flow::Return(v));
            }
            StmtKind::Par(body) => {
                let start = self.t;
                let mut end = start;
                self.par_depth += 1;
                for s in body {
                    self.t = start;
                    match self.exec(s, env) {
                        Ok(Flow::Normal) => {}
                        Ok(Flow::Return(v)) => {
                            self.par_depth -= 1;
                            return Ok(Flow::Return(v));
                        }
                        Err(e) => {
                            self.par_depth -= 1;
                            return Err(e);
                        }
                    }
                    end = end.max(self.t);
                }
                self.par_depth -= 1;
                self.t = end;
                if end > start {
                    self.mark("par".into());
                }
            }
            StmtKind::Seq(body) => {
                return self.exec_block(body, env);
            }
        }
        Ok(Flow::Normal)
    }

    /// A statement whose value is an animation plays it.
    fn play_value(&mut self, v: &Value) -> R<()> {
        match v {
            Value::Anim(a) => {
                if self.building() {
                    let end = super::anims::schedule(self, a, self.t, None)?;
                    self.t = end;
                    let label = self.anim_label(a);
                    self.mark(label);
                }
                Ok(())
            }
            Value::List(items) => {
                // a list of animations plays them together
                if items.iter().all(|x| matches!(x, Value::Anim(_))) && !items.is_empty() {
                    let anims: Vec<Rc<Anim>> = items.iter().map(|x| if let Value::Anim(a) = x { Rc::clone(a) } else { unreachable!() }).collect();
                    let g = Rc::new(Anim { kind: AnimKind::Group(anims), duration: None, ease: None, delay: 0.0, lag: None, label: "group".into() });
                    return self.play_value(&Value::Anim(g));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    pub fn truthy(&mut self, v: &Value) -> R<bool> {
        Ok(match v {
            Value::Bool(b) => *b,
            Value::Num(n) => *n != 0.0,
            Value::Nil => false,
            Value::Tracker(_) => self.num(v)? != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::List(l) => !l.is_empty(),
            _ => true,
        })
    }

    /// Numeric value (trackers are read at the current time).
    pub fn num(&mut self, v: &Value) -> R<f64> {
        match v {
            Value::Num(n) => Ok(*n),
            Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
            Value::Tracker(id) => {
                self.dyn_flag = true;
                self.sync();
                Ok(self.scene().tracker_value(*id, self.t))
            }
            other => self.err(format!("expected a number, got a {}", other.type_name()), None),
        }
    }

    pub fn point(&mut self, v: &Value) -> R<P> {
        match v {
            Value::Pt(q) => Ok(*q),
            Value::List(l) if l.len() == 2 => {
                let x = self.num(&l[0])?;
                let y = self.num(&l[1])?;
                Ok(p(x, y))
            }
            Value::Obj(_) | Value::Geo(_) | Value::GeoGroup(_) => self.obj_bbox(v).map(|b| b.center()),
            other => self.err(format!("expected a point like (1, 2), got a {}", other.type_name()), None),
        }
    }

    /// Bounding box of an object at the current time (marks the expression dynamic).
    pub fn obj_bbox(&mut self, v: &Value) -> R<BBox> {
        match v {
            Value::Obj(id) => {
                self.dyn_flag = true;
                self.sync();
                let t = self.t;
                Ok(self.scene().bbox_at(*id, t))
            }
            Value::Geo(g) => Ok(crate::scene::parts_bbox(g)),
            Value::GeoGroup(_) => Ok(crate::scene::parts_bbox(&super::builtins::flatten_geo(v))),
            other => self.err(format!("expected an object, got a {}", other.type_name()), None),
        }
    }

    pub fn eval(&mut self, e: &Expr, env: &Env) -> R<Value> {
        self.tick()?;
        match &e.kind {
            ExprKind::Num(n) => Ok(Value::Num(*n)),
            ExprKind::Str(s) => Ok(Value::Str(Rc::clone(s))),
            ExprKind::Bool(b) => Ok(Value::Bool(*b)),
            ExprKind::Ident(name) => self.lookup(name, env, e),
            ExprKind::Tuple(items) => {
                let vals: Vec<Value> = items.iter().map(|x| self.eval(x, env)).collect::<R<_>>()?;
                if vals.len() == 2 && vals.iter().all(|v| matches!(v, Value::Num(_) | Value::Tracker(_))) {
                    let x = self.num(&vals[0])?;
                    let y = self.num(&vals[1])?;
                    return Ok(Value::Pt(p(x, y)));
                }
                Ok(Value::List(Rc::new(vals)))
            }
            ExprKind::List(items) => {
                let vals: Vec<Value> = items.iter().map(|x| self.eval(x, env)).collect::<R<_>>()?;
                Ok(Value::List(Rc::new(vals)))
            }
            ExprKind::Unary(op, x) => {
                let v = self.eval(x, env)?;
                self.at(e);
                match op {
                    UnOp::Neg => match v {
                        Value::Pt(q) => Ok(Value::Pt(-q)),
                        other => Ok(Value::Num(-self.num(&other)?)),
                    },
                    UnOp::Not => Ok(Value::Bool(!self.truthy(&v)?)),
                }
            }
            ExprKind::Binary(op, a, b) => {
                if *op == BinOp::And || *op == BinOp::Or {
                    let av = self.eval(a, env)?;
                    let at = self.truthy(&av)?;
                    if (*op == BinOp::And && !at) || (*op == BinOp::Or && at) {
                        return Ok(Value::Bool(at));
                    }
                    let bv = self.eval(b, env)?;
                    return Ok(Value::Bool(self.truthy(&bv)?));
                }
                let av = self.eval(a, env)?;
                let bv = self.eval(b, env)?;
                self.at(e);
                self.binary(*op, av, bv)
            }
            ExprKind::Range(a, b) => {
                let av = self.eval(a, env)?;
                let bv = self.eval(b, env)?;
                self.at(e);
                let (lo, hi) = (self.num(&av)?, self.num(&bv)?);
                if hi - lo > 1_000_000.0 {
                    return self.err("range is too large", None);
                }
                let mut out = Vec::new();
                let mut x = lo;
                while x < hi - 1e-9 {
                    out.push(Value::Num(x));
                    x += 1.0;
                }
                Ok(Value::List(Rc::new(out)))
            }
            ExprKind::Index(target, idx) => {
                let tv = self.eval(target, env)?;
                let iv = self.eval(idx, env)?;
                self.at(e);
                let i = self.num(&iv)?;
                self.index(&tv, i)
            }
            ExprKind::Member(target, name) => {
                let tv = self.eval(target, env)?;
                self.at(e);
                self.member(&tv, name)
            }
            ExprKind::Lambda(def) => Ok(Value::Func(Rc::new(Closure { def: Rc::clone(def), env: env.clone() }))),
            ExprKind::Call(callee, args) => self.eval_call(e, callee, args, env),
        }
    }

    fn at(&mut self, e: &Expr) {
        self.line = e.line;
        self.col = e.col;
    }

    fn lookup(&mut self, name: &str, env: &Env, e: &Expr) -> R<Value> {
        if let Some(v) = env.get(name) {
            return Ok(v);
        }
        if let Some(v) = self.constant(name) {
            return Ok(v);
        }
        if let Some(b) = super::builtins::builtin_name(name) {
            return Ok(Value::Builtin(b));
        }
        self.at(e);
        let mut cands = env.names();
        cands.extend(super::builtins::all_names().iter().map(|s| s.to_string()));
        cands.extend(crate::color::color_names().iter().map(|s| s.to_string()));
        let hint = crate::tex::symbols::suggest(name, cands.iter().map(|s| s.as_str())).map(|s| format!("did you mean '{s}'?"));
        self.err(format!("unknown name '{name}'"), hint.or(Some("define it first with  name = value".into())))
    }

    fn constant(&self, name: &str) -> Option<Value> {
        let v = match name {
            "pi" | "PI" => Value::Num(core::f64::consts::PI),
            "tau" | "TAU" => Value::Num(core::f64::consts::TAU),
            "e" | "E" => Value::Num(core::f64::consts::E),
            "inf" => Value::Num(f64::INFINITY),
            "up" | "UP" => Value::Pt(p(0.0, 1.0)),
            "down" | "DOWN" => Value::Pt(p(0.0, -1.0)),
            "left" | "LEFT" => Value::Pt(p(-1.0, 0.0)),
            "right" | "RIGHT" => Value::Pt(p(1.0, 0.0)),
            "ul" | "UL" => Value::Pt(p(-1.0, 1.0)),
            "ur" | "UR" => Value::Pt(p(1.0, 1.0)),
            "dl" | "DL" => Value::Pt(p(-1.0, -1.0)),
            "dr" | "DR" => Value::Pt(p(1.0, -1.0)),
            "origin" | "ORIGIN" => Value::Pt(P::ZERO),
            "nil" | "none" if name == "nil" => Value::Nil,
            _ => {
                return named_color(name, &self.scene().theme).map(Value::Color);
            }
        };
        Some(v)
    }

    fn binary(&mut self, op: BinOp, a: Value, b: Value) -> R<Value> {
        use BinOp::*;
        match op {
            Eq | Ne => {
                let eq = self.values_equal(&a, &b)?;
                return Ok(Value::Bool(if op == Eq { eq } else { !eq }));
            }
            _ => {}
        }
        match (&a, &b) {
            (Value::Str(x), _) if op == Add => {
                let s = format!("{}{}", x, self.to_display(&b)?);
                return Ok(Value::Str(Rc::from(s.as_str())));
            }
            (_, Value::Str(y)) if op == Add => {
                let s = format!("{}{}", self.to_display(&a)?, y);
                return Ok(Value::Str(Rc::from(s.as_str())));
            }
            (Value::List(x), Value::List(y)) if op == Add => {
                let mut v = (**x).clone();
                v.extend(y.iter().cloned());
                return Ok(Value::List(Rc::new(v)));
            }
            (Value::Pt(x), Value::Pt(y)) => {
                return match op {
                    Add => Ok(Value::Pt(*x + *y)),
                    Sub => Ok(Value::Pt(*x - *y)),
                    Mul => Ok(Value::Pt(p(x.x * y.x, x.y * y.y))),
                    _ => self.err(format!("cannot apply '{}' to two points", op_name(op)), None),
                };
            }
            (Value::Pt(x), _) => {
                let k = self.num(&b)?;
                return match op {
                    Mul => Ok(Value::Pt(*x * k)),
                    Div => Ok(Value::Pt(*x / k)),
                    _ => self.err(
                        format!("cannot apply '{}' to a point and a number", op_name(op)),
                        Some("points support + - with points and * / with numbers".into()),
                    ),
                };
            }
            (_, Value::Pt(y)) => {
                let k = self.num(&a)?;
                return match op {
                    Mul => Ok(Value::Pt(*y * k)),
                    _ => self.err(format!("cannot apply '{}' to a number and a point", op_name(op)), None),
                };
            }
            (Value::Color(x), Value::Color(y)) if op == Add => {
                return Ok(Value::Color(x.lerp(*y, 0.5)));
            }
            _ => {}
        }
        let x = self.num(&a).or_else(|_| self.err(format!("cannot apply '{}' to a {} and a {}", op_name(op), a.type_name(), b.type_name()), None))?;
        let y = self.num(&b).or_else(|_| self.err(format!("cannot apply '{}' to a {} and a {}", op_name(op), a.type_name(), b.type_name()), None))?;
        Ok(match op {
            Add => Value::Num(x + y),
            Sub => Value::Num(x - y),
            Mul => Value::Num(x * y),
            Div => Value::Num(x / y),
            Mod => Value::Num(x - y * (x / y).floor()),
            Pow => Value::Num(m::pow(x, y)),
            Lt => Value::Bool(x < y),
            Le => Value::Bool(x <= y),
            Gt => Value::Bool(x > y),
            Ge => Value::Bool(x >= y),
            _ => unreachable!(),
        })
    }

    fn values_equal(&mut self, a: &Value, b: &Value) -> R<bool> {
        Ok(match (a, b) {
            (Value::Str(x), Value::Str(y)) => x == y,
            (Value::Pt(x), Value::Pt(y)) => x == y,
            (Value::Obj(x), Value::Obj(y)) => x == y,
            (Value::Nil, Value::Nil) => true,
            (Value::Bool(x), Value::Bool(y)) => x == y,
            (Value::Num(_) | Value::Tracker(_), Value::Num(_) | Value::Tracker(_)) => self.num(a)? == self.num(b)?,
            _ => false,
        })
    }

    pub fn to_display(&mut self, v: &Value) -> R<String> {
        Ok(match v {
            Value::Num(n) => fmt_num(*n, None),
            Value::Tracker(_) => fmt_num(self.num(v)?, None),
            Value::Str(s) => s.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Pt(q) => format!("({}, {})", fmt_num(q.x, None), fmt_num(q.y, None)),
            Value::Nil => "nil".into(),
            Value::Color(c) => c.to_hex(),
            Value::List(l) => {
                let parts: Vec<String> = l.iter().map(|x| self.to_display(x)).collect::<R<_>>()?;
                format!("[{}]", parts.join(", "))
            }
            other => format!("<{}>", other.type_name()),
        })
    }

    fn index(&mut self, target: &Value, i: f64) -> R<Value> {
        match target {
            Value::List(l) => {
                let n = l.len() as i64;
                let k = i.floor() as i64;
                let k = if k < 0 { n + k } else { k };
                if k < 0 || k >= n {
                    return self.err(format!("index {} is out of range for a list of length {n}", i), None);
                }
                Ok(l[k as usize].clone())
            }
            Value::Obj(id) => {
                let ch = match &self.scene().objects[*id].content {
                    Content::Group(c) => c.clone(),
                    _ => return self.err("only groups can be indexed", Some("index a group made with group(...) or a list".into())),
                };
                let n = ch.len() as i64;
                let k = i.floor() as i64;
                let k = if k < 0 { n + k } else { k };
                if k < 0 || k >= n {
                    return self.err(format!("index {} is out of range for a group of {n} objects", i), None);
                }
                Ok(Value::Obj(ch[k as usize]))
            }
            Value::GeoGroup(kids) => {
                let n = kids.len() as i64;
                let k = i.floor() as i64;
                let k = if k < 0 { n + k } else { k };
                if k < 0 || k >= n {
                    return self.err(format!("index {} is out of range for a group of {n} objects", i), None);
                }
                Ok(kids[k as usize].clone())
            }
            Value::Pt(q) => match i as i64 {
                0 => Ok(Value::Num(q.x)),
                1 => Ok(Value::Num(q.y)),
                _ => self.err("a point has only indices 0 and 1", None),
            },
            Value::Str(s) => {
                let chars: Vec<char> = s.chars().collect();
                let k = i.floor() as usize;
                chars.get(k).map(|c| Value::Str(Rc::from(c.to_string().as_str()))).ok_or(()).or_else(|_| self.err("string index out of range", None))
            }
            other => self.err(format!("a {} cannot be indexed", other.type_name()), None),
        }
    }

    fn member(&mut self, target: &Value, name: &str) -> R<Value> {
        match target {
            Value::Pt(q) => match name {
                "x" => Ok(Value::Num(q.x)),
                "y" => Ok(Value::Num(q.y)),
                _ => self.err(format!("a point has no property '{name}'"), Some("use .x or .y".into())),
            },
            Value::Tracker(_) => match name {
                "value" => Ok(Value::Num(self.num(target)?)),
                _ => self.err(format!("a tracker has no property '{name}'"), Some("use the tracker directly in expressions, or .value".into())),
            },
            Value::List(l) => match name {
                "len" | "length" => Ok(Value::Num(l.len() as f64)),
                _ => self.err(format!("a list has no property '{name}'"), Some("use len(list) or list[i]".into())),
            },
            Value::Obj(_) | Value::Geo(_) | Value::GeoGroup(_) => {
                let b = self.obj_bbox(target)?;
                let c = b.center();
                let v = match name {
                    "center" | "pos" => Value::Pt(c),
                    "x" => Value::Num(c.x),
                    "y" => Value::Num(c.y),
                    "top" => Value::Pt(p(c.x, b.max.y)),
                    "bottom" => Value::Pt(p(c.x, b.min.y)),
                    "left" => Value::Pt(p(b.min.x, c.y)),
                    "right" => Value::Pt(p(b.max.x, c.y)),
                    "ul" => Value::Pt(p(b.min.x, b.max.y)),
                    "ur" => Value::Pt(b.max),
                    "dl" => Value::Pt(b.min),
                    "dr" => Value::Pt(p(b.max.x, b.min.y)),
                    "width" => Value::Num(b.width()),
                    "height" => Value::Num(b.height()),
                    "start" | "end" => {
                        if let Value::Obj(id) = target {
                            let id = *id;
                            let t = self.t;
                            match super::builtins::endpoint(self.scene(), id, t, name == "end") {
                                Some(q) => Value::Pt(q),
                                None => return self.err(format!("'{name}' is only defined for lines, arrows and curves"), None),
                            }
                        } else {
                            return self.err(format!("'{name}' is not available here"), None);
                        }
                    }
                    _ => {
                        return self.err(
                            format!("objects have no property '{name}'"),
                            Some("use center, x, y, top, bottom, left, right, ul, ur, dl, dr, width, height, start, end".into()),
                        )
                    }
                };
                Ok(v)
            }
            other => self.err(format!("a {} has no property '{name}'", other.type_name()), None),
        }
    }

    fn eval_call(&mut self, e: &Expr, callee: &Expr, args: &[Arg], env: &Env) -> R<Value> {
        // method call: ax.c2p(x, y)
        if let ExprKind::Member(target, method) = &callee.kind {
            let tv = self.eval(target, env)?;
            let mut vals = Vec::new();
            for a in args {
                vals.push((a.name.clone(), self.eval(&a.value, env)?));
            }
            self.at(e);
            return super::builtins::method(self, &tv, method, vals);
        }
        let saved = self.dyn_flag;
        self.dyn_flag = false;
        let n_before = self.scene().objects.len();
        // resolve the callee
        let (func, builtin) = match &callee.kind {
            ExprKind::Ident(name) => match env.get(name) {
                Some(v) => (Some(v), None),
                None => match super::builtins::builtin_name(name) {
                    Some(b) => (None, Some(b)),
                    None => {
                        self.at(callee);
                        let mut cands: Vec<String> = super::builtins::all_names().iter().map(|s| s.to_string()).collect();
                        cands.extend(env.names());
                        let hint = crate::tex::symbols::suggest(name, cands.iter().map(|s| s.as_str()))
                            .map(|s| format!("did you mean '{s}'?"))
                            .unwrap_or_else(|| "run `mathreel spec` for the list of functions".into());
                        return self.err(format!("unknown function '{name}'"), Some(hint));
                    }
                },
            },
            _ => (Some(self.eval(callee, env)?), None),
        };
        let mut vals = Vec::with_capacity(args.len());
        for a in args {
            vals.push((a.name.clone(), self.eval(&a.value, env)?));
        }
        let args_dyn = self.dyn_flag;
        self.at(e);
        self.str_arg_pos = args.first().filter(|a| a.name.is_none() || a.name.as_deref() == Some("s")).and_then(|a| match a.value.kind {
            ExprKind::Str(_) => Some((a.value.line, a.value.col)),
            _ => None,
        });
        let result = match (func, builtin) {
            (_, Some(b)) => super::builtins::call(self, b, vals)?,
            (Some(Value::Builtin(b)), _) => super::builtins::call(self, b, vals)?,
            (Some(Value::Func(c)), _) => self.call_closure(&c, vals)?,
            (Some(other), _) => return self.err(format!("a {} cannot be called", other.type_name()), None),
            (None, None) => unreachable!(),
        };
        let total_dyn = self.dyn_flag;
        let is_builtin = builtin.is_some();
        let mut made_dynamic = false;
        if self.building() {
            if let Value::Obj(id) = result {
                if id >= n_before && (args_dyn || (is_builtin && total_dyn)) {
                    self.make_dynamic(id, e, env, n_before);
                    made_dynamic = true;
                }
            }
        }
        self.dyn_flag = if made_dynamic || matches!(result, Value::Obj(_)) && is_builtin { saved } else { saved || total_dyn };
        Ok(result)
    }

    fn make_dynamic(&mut self, id: ObjId, call: &Expr, env: &Env, n_before: usize) {
        let thunk = Thunk { call: call.clone(), env: env.snapshot(), opts: self.opts.clone() };
        if !matches!(self.scene().objects[id].content, Content::Group(_)) {
            self.scene_mut().objects[id].content = Content::Dyn(Rc::new(thunk));
            return;
        }
        // A group keeps its children as objects (so they can still be animated one by
        // one); each child made by this call takes its geometry from one shared
        // re-evaluation of the call per frame.
        fn leaves(s: &Scene, id: ObjId, path: &mut Vec<usize>, out: &mut Vec<(ObjId, Vec<usize>)>) {
            match &s.objects[id].content {
                Content::Group(ch) => {
                    for (i, c) in ch.iter().enumerate() {
                        path.push(i);
                        leaves(s, *c, path, out);
                        path.pop();
                    }
                }
                _ => out.push((id, path.clone())),
            }
        }
        self.sync();
        let t = self.t;
        let root = Rc::new(GroupThunk { thunk, cache: std::cell::RefCell::new(None) });
        let mut found = Vec::new();
        leaves(self.scene(), id, &mut Vec::new(), &mut found);
        let mut updates = Vec::new();
        for (leaf, path) in found {
            if leaf < n_before {
                continue;
            }
            let s = self.scene();
            let built = crate::scene::parts_bbox(&s.parts_at(leaf, t));
            let fresh = crate::scene::parts_bbox(&root.child(s, t, &path).unwrap_or_default());
            let mut off = if built.is_empty() || fresh.is_empty() { P::ZERO } else { built.center() - fresh.center() };
            if off.x.abs() < 1e-9 && off.y.abs() < 1e-9 {
                off = P::ZERO;
            }
            updates.push((leaf, ChildThunk { root: root.clone(), path, off }));
        }
        for (leaf, c) in updates {
            self.scene_mut().objects[leaf].content = Content::Dyn(Rc::new(c));
        }
    }

    pub fn call_value(&mut self, f: &Value, vals: Vec<(Option<String>, Value)>) -> R<Value> {
        match f {
            Value::Func(c) => self.call_closure(c, vals),
            Value::Builtin(b) => super::builtins::call(self, b, vals),
            other => self.err(format!("expected a function, got a {}", other.type_name()), Some("write a function like  x => x^2".into())),
        }
    }

    pub fn call_closure(&mut self, c: &Closure, vals: Vec<(Option<String>, Value)>) -> R<Value> {
        self.depth += 1;
        if self.depth > 200 {
            return self.err("functions call each other too deeply (more than 200 levels)", Some("check for infinite recursion".into()));
        }
        let env = c.env.child();
        let def = &c.def;
        let mut positional = Vec::new();
        for (name, v) in vals {
            match name {
                None => positional.push(v),
                Some(n) => {
                    if !def.params.iter().any(|p| p.name == n) {
                        self.depth -= 1;
                        return self.err(
                            format!("{}() has no parameter '{n}'", def.name),
                            Some(format!("parameters: {}", def.params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", "))),
                        );
                    }
                    env.set(&n, v);
                }
            }
        }
        if positional.len() > def.params.len() {
            self.depth -= 1;
            return self.err(format!("{}() takes {} arguments but got {}", def.name, def.params.len(), positional.len()), None);
        }
        for (i, prm) in def.params.iter().enumerate() {
            if i < positional.len() {
                env.set(&prm.name, positional[i].clone());
            } else if env.0.vars.borrow().iter().any(|(n, _)| *n == prm.name) {
                // given by name
            } else if let Some(d) = &prm.default {
                let v = self.eval(d, &env)?;
                env.set(&prm.name, v);
            } else {
                self.depth -= 1;
                return self.err(format!("{}() is missing the argument '{}'", def.name, prm.name), None);
            }
        }
        let (line, col) = (self.line, self.col);
        let r = match &def.body {
            FnBody::Expr(e) => self.eval(e, &env),
            FnBody::Block(stmts) => match self.exec_block(stmts, &env) {
                Ok(Flow::Return(v)) => Ok(v),
                Ok(Flow::Normal) => Ok(Value::Nil),
                Err(e) => Err(e),
            },
        };
        self.line = line;
        self.col = col;
        self.depth -= 1;
        r
    }

    /// A unique automatic name such as `circle_2`.
    pub fn auto_name(&mut self, kind: &str) -> String {
        let n = self.auto_names.entry(kind.to_string()).or_insert(0);
        *n += 1;
        format!("_{kind}{}", n)
    }
}

pub fn fmt_num(n: f64, digits: Option<usize>) -> String {
    match digits {
        Some(d) => {
            let s = format!("{:.*}", d, n);
            if s.starts_with('-') && s[1..].chars().all(|c| c == '0' || c == '.') {
                s[1..].to_string()
            } else {
                s
            }
        }
        None => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", n as i64)
            } else {
                let s = format!("{:.4}", n);
                s.trim_end_matches('0').trim_end_matches('.').to_string()
            }
        }
    }
}

fn op_name(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Mod => "%",
        BinOp::Pow => "^",
        BinOp::Eq => "==",
        BinOp::Ne => "!=",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::And => "and",
        BinOp::Or => "or",
    }
}

fn is_reserved(name: &str) -> bool {
    matches!(name, "par" | "seq")
}
