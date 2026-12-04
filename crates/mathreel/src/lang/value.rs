//! Runtime values and environments.

use super::ast::FnDef;
use crate::color::Color;
use crate::ease::Ease;
use crate::geom::P;
use crate::scene::{ObjId, Part};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone)]
pub enum Value {
    Nil,
    Num(f64),
    Bool(bool),
    Str(Rc<str>),
    Pt(P),
    List(Rc<Vec<Value>>),
    Color(Color),
    Obj(ObjId),
    /// Geometry built while re-evaluating a dynamic object for one frame.
    Geo(Rc<Vec<Part>>),
    /// A group built while re-evaluating a dynamic object: one entry per child
    /// (`Geo` or another `GeoGroup`), in the same order as the group's children.
    GeoGroup(Rc<Vec<Value>>),
    Tracker(usize),
    Func(Rc<Closure>),
    /// A built-in function used as a value, e.g. `plot(ax, sin)`.
    Builtin(&'static str),
    Anim(Rc<Anim>),
}

pub struct Closure {
    pub def: Rc<FnDef>,
    pub env: Env,
}

impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Nil => "nothing",
            Value::Num(_) => "number",
            Value::Bool(_) => "boolean",
            Value::Str(_) => "string",
            Value::Pt(_) => "point",
            Value::List(_) => "list",
            Value::Color(_) => "colour",
            Value::Obj(_) | Value::Geo(_) | Value::GeoGroup(_) => "object",
            Value::Tracker(_) => "tracker",
            Value::Func(_) | Value::Builtin(_) => "function",
            Value::Anim(_) => "animation",
        }
    }
}

/// A variable scope. Function calls get a new frame; blocks share their function's frame.
#[derive(Clone)]
pub struct Env(pub Rc<Frame>);

pub struct Frame {
    pub vars: RefCell<Vec<(String, Value)>>,
    pub parent: Option<Env>,
}

impl Env {
    pub fn root() -> Env {
        Env(Rc::new(Frame { vars: RefCell::new(Vec::new()), parent: None }))
    }
    pub fn child(&self) -> Env {
        Env(Rc::new(Frame { vars: RefCell::new(Vec::new()), parent: Some(self.clone()) }))
    }
    pub fn get(&self, name: &str) -> Option<Value> {
        if let Some((_, v)) = self.0.vars.borrow().iter().rev().find(|(n, _)| n == name) {
            return Some(v.clone());
        }
        self.0.parent.as_ref().and_then(|p| p.get(name))
    }
    pub fn set(&self, name: &str, v: Value) {
        let mut vars = self.0.vars.borrow_mut();
        if let Some(slot) = vars.iter_mut().find(|(n, _)| n == name) {
            slot.1 = v;
        } else {
            vars.push((name.to_string(), v));
        }
    }
    /// Copy of every visible binding in one frame (used to freeze dynamic objects).
    pub fn snapshot(&self) -> Env {
        let mut all: Vec<(String, Value)> = Vec::new();
        let mut cur = Some(self.clone());
        while let Some(e) = cur {
            for (n, v) in e.0.vars.borrow().iter() {
                if !all.iter().any(|(m, _)| m == n) {
                    all.push((n.clone(), v.clone()));
                }
            }
            cur = e.0.parent.clone();
        }
        Env(Rc::new(Frame { vars: RefCell::new(all), parent: None }))
    }
    pub fn names(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = Some(self.clone());
        while let Some(e) = cur {
            for (n, _) in e.0.vars.borrow().iter() {
                out.push(n.clone());
            }
            cur = e.0.parent.clone();
        }
        out
    }
}

#[derive(Clone)]
pub enum AnimKind {
    Create(ObjId),
    Write(ObjId),
    Uncreate(ObjId),
    FadeIn { obj: ObjId, shift: P, scale: f64 },
    FadeOut { obj: ObjId, shift: P, scale: f64 },
    Grow { obj: ObjId, from: Option<P> },
    Shrink { obj: ObjId, to: Option<P> },
    Show(ObjId),
    Hide(ObjId),
    Move { obj: ObjId, to: Option<P>, by: Option<P> },
    Rotate { obj: ObjId, degrees: f64 },
    Scale { obj: ObjId, k: P },
    Recolor { obj: ObjId, color: Color },
    Indicate { obj: ObjId, color: Color, scale: f64 },
    Circumscribe { obj: ObjId, color: Color },
    Highlight { obj: ObjId, color: Color },
    Flash { obj: ObjId, color: Color },
    Morph { a: ObjId, b: ObjId },
    Set { tracker: usize, value: f64 },
    Camera { center: Option<P>, zoom: Option<f64> },
    Apply { obj: ObjId, m: [f64; 4] },
    Wait,
    Group(Vec<Rc<Anim>>),
}

#[derive(Clone)]
pub struct Anim {
    pub kind: AnimKind,
    pub duration: Option<f64>,
    pub ease: Option<Ease>,
    pub delay: f64,
    pub lag: Option<f64>,
    pub label: String,
}
