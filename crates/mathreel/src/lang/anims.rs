//! Turning animation values into timed property segments.

use super::interp::{Interp, R};
use super::value::{Anim, AnimKind};
use crate::color::Color;
use crate::ease::Ease;
use crate::geom::{p, round_rect_path, P};
use crate::raster::Paint;
use crate::scene::{Content, Morph, ObjId, Object, Op, Part, Prop, Style, Target, Vis, V};
use std::rc::Rc;

/// Timing inherited from an enclosing `play(...)`.
#[derive(Clone, Copy)]
pub struct Inherit {
    pub duration: Option<f64>,
    pub ease: Option<Ease>,
}

fn default_duration(it: &Interp, k: &AnimKind) -> f64 {
    match k {
        AnimKind::Write(id) => {
            let n = glyph_count(it, *id) as f64;
            (0.6 + 0.07 * n).clamp(1.0, 2.5)
        }
        AnimKind::Show(_) | AnimKind::Hide(_) => 0.0,
        AnimKind::FadeIn { .. } | AnimKind::FadeOut { .. } => 0.8,
        AnimKind::Indicate { .. } | AnimKind::Flash { .. } => 0.9,
        AnimKind::Highlight { .. } => 1.5,
        AnimKind::Morph { .. } => 1.2,
        AnimKind::Camera { .. } => 1.5,
        AnimKind::Group(_) => 1.0,
        _ => 1.0,
    }
}

fn glyph_count(it: &Interp, id: ObjId) -> usize {
    let s = it.scene();
    s.descendants(id)
        .iter()
        .map(|d| match &s.objects[*d].content {
            Content::Parts(p) => p.len(),
            Content::Dyn(_) => 4,
            Content::Group(_) => 0,
        })
        .sum()
}

/// Schedule `a` starting at `start`; returns the end time.
pub fn schedule(it: &mut Interp, a: &Rc<Anim>, start: f64, inh: Option<Inherit>) -> R<f64> {
    let inh = inh.unwrap_or(Inherit { duration: None, ease: None });
    let start = start + a.delay;
    if let AnimKind::Group(children) = &a.kind {
        let lag = a.lag.unwrap_or(0.0);
        let child_inh = Inherit { duration: a.duration.or(inh.duration), ease: a.ease.or(inh.ease) };
        let mut end = start;
        let mut t0 = start;
        for c in children.iter() {
            let e = schedule(it, c, t0, Some(child_inh))?;
            end = end.max(e);
            t0 += (e - t0 - c.delay).max(0.0) * lag;
        }
        return Ok(end);
    }
    if let AnimKind::Wait = a.kind {
        let d = a.duration.or(inh.duration).unwrap_or(1.0);
        return Ok(start + d.max(0.0));
    }
    let dur = a.duration.or(inh.duration).unwrap_or_else(|| default_duration(it, &a.kind)).max(0.0);
    let ease = a.ease.or(inh.ease).unwrap_or(Ease::Smooth);
    let end = start + dur;
    it.sync();
    let s = it.scene_mut();
    let seg = |s: &mut crate::scene::Scene, id: ObjId, prop: Prop, t: f64, d: f64, e: Ease, op: Op| s.add_seg(Target::Obj(id), prop, t, d, e, op);
    let show = |s: &mut crate::scene::Scene, id: ObjId, t: f64| s.add_seg(Target::Obj(id), Prop::Vis, t, 0.0, Ease::Linear, Op::To(V::Vis(Vis::Shown)));
    let hide = |s: &mut crate::scene::Scene, id: ObjId, t: f64| s.add_seg(Target::Obj(id), Prop::Vis, t, 0.0, Ease::Linear, Op::To(V::Vis(Vis::Hidden)));
    match &a.kind {
        AnimKind::Create(id) | AnimKind::Write(id) => {
            let lag = a.lag.unwrap_or(if matches!(a.kind, AnimKind::Write(_)) { 0.12 } else { 0.0 });
            show(s, *id, start);
            seg(s, *id, Prop::Draw, start, dur, ease, Op::FromTo(V::Draw(0.0, lag), V::Draw(1.0, lag)));
        }
        AnimKind::Uncreate(id) => {
            let lag = a.lag.unwrap_or(0.0);
            seg(s, *id, Prop::Draw, start, dur, ease, Op::FromTo(V::Draw(1.0, lag), V::Draw(0.0, lag)));
            hide(s, *id, end);
            seg(s, *id, Prop::Draw, end, 0.0, Ease::Linear, Op::To(V::Draw(1.0, 0.0)));
        }
        AnimKind::FadeIn { obj, shift, scale } => {
            show(s, *obj, start);
            seg(s, *obj, Prop::Opacity, start, dur, ease, Op::FromTo(V::Num(0.0), V::Num(1.0)));
            if *shift != P::ZERO {
                seg(s, *obj, Prop::Shift, start, 0.0, Ease::Linear, Op::By(V::Pt(-*shift)));
                seg(s, *obj, Prop::Shift, start, dur, ease, Op::By(V::Pt(*shift)));
            }
            if *scale != 1.0 && *scale > 0.0 {
                seg(s, *obj, Prop::Scale, start, 0.0, Ease::Linear, Op::Times(V::Pt(p(*scale, *scale))));
                seg(s, *obj, Prop::Scale, start, dur, ease, Op::Times(V::Pt(p(1.0 / scale, 1.0 / scale))));
            }
        }
        AnimKind::FadeOut { obj, shift, scale } => {
            seg(s, *obj, Prop::Opacity, start, dur, ease, Op::To(V::Num(0.0)));
            hide(s, *obj, end);
            seg(s, *obj, Prop::Opacity, end, 0.0, Ease::Linear, Op::To(V::Num(1.0)));
            if *shift != P::ZERO {
                seg(s, *obj, Prop::Shift, start, dur, ease, Op::By(V::Pt(*shift)));
                seg(s, *obj, Prop::Shift, end, 0.0, Ease::Linear, Op::By(V::Pt(-*shift)));
            }
            if *scale != 1.0 && *scale > 0.0 {
                seg(s, *obj, Prop::Scale, start, dur, ease, Op::Times(V::Pt(p(*scale, *scale))));
                seg(s, *obj, Prop::Scale, end, 0.0, Ease::Linear, Op::Times(V::Pt(p(1.0 / scale, 1.0 / scale))));
            }
        }
        AnimKind::Grow { obj, from } => {
            let cur = s.value(Target::Obj(*obj), Prop::Scale, start).pt();
            show(s, *obj, start);
            seg(s, *obj, Prop::Scale, start, dur, ease, Op::FromTo(V::Pt(p(0.0, 0.0)), V::Pt(cur)));
            if let Some(f) = from {
                let c = s.bbox_at(*obj, start).center();
                seg(s, *obj, Prop::Shift, start, 0.0, Ease::Linear, Op::By(V::Pt(*f - c)));
                seg(s, *obj, Prop::Shift, start, dur, ease, Op::By(V::Pt(c - *f)));
            }
        }
        AnimKind::Shrink { obj, to } => {
            let cur = s.value(Target::Obj(*obj), Prop::Scale, start).pt();
            seg(s, *obj, Prop::Scale, start, dur, ease, Op::To(V::Pt(p(0.0, 0.0))));
            hide(s, *obj, end);
            seg(s, *obj, Prop::Scale, end, 0.0, Ease::Linear, Op::To(V::Pt(cur)));
            if let Some(f) = to {
                let c = s.bbox_at(*obj, start).center();
                seg(s, *obj, Prop::Shift, start, dur, ease, Op::By(V::Pt(*f - c)));
                seg(s, *obj, Prop::Shift, end, 0.0, Ease::Linear, Op::By(V::Pt(c - *f)));
            }
        }
        AnimKind::Show(id) => show(s, *id, start),
        AnimKind::Hide(id) => hide(s, *id, start),
        AnimKind::Move { obj, to, by } => {
            let d = match (to, by) {
                (Some(t), _) => *t - s.bbox_at(*obj, start).center(),
                (None, Some(b)) => *b,
                (None, None) => P::ZERO,
            };
            seg(s, *obj, Prop::Shift, start, dur, ease, Op::By(V::Pt(d)));
        }
        AnimKind::Rotate { obj, degrees } => {
            seg(s, *obj, Prop::Rot, start, dur, ease, Op::By(V::Num(degrees.to_radians())));
        }
        AnimKind::Scale { obj, k } => {
            seg(s, *obj, Prop::Scale, start, dur, ease, Op::Times(V::Pt(*k)));
        }
        AnimKind::Recolor { obj, color } => {
            seg(s, *obj, Prop::Mix, start, dur, ease, Op::To(V::Mix(*color, 1.0)));
        }
        AnimKind::Indicate { obj, color, scale } => {
            seg(s, *obj, Prop::Scale, start, dur, Ease::ThereAndBack, Op::Times(V::Pt(p(*scale, *scale))));
            let prev = s.value(Target::Obj(*obj), Prop::Mix, start);
            seg(s, *obj, Prop::Mix, start, dur, Ease::ThereAndBack, Op::To(V::Mix(*color, 1.0)));
            // make sure the colour returns exactly to what it was
            seg(s, *obj, Prop::Mix, end, 0.0, Ease::Linear, Op::To(prev));
        }
        AnimKind::Circumscribe { obj, color } => {
            let b = s.bbox_at(*obj, start).pad(0.15);
            let path = round_rect_path(b.min, b.max, 0.08);
            let style = Style { stroke: Some(Paint::Solid(*color)), stroke_width: 5.0, ..Style::default() };
            let id = add_helper(s, "circumscribe", vec![Part::new(path, style)], *obj);
            show(s, id, start);
            seg(s, id, Prop::Draw, start, dur * 0.6, ease, Op::FromTo(V::Draw(0.0, 0.0), V::Draw(1.0, 0.0)));
            seg(s, id, Prop::Opacity, start + dur * 0.6, dur * 0.4, ease, Op::To(V::Num(0.0)));
            hide(s, id, end);
        }
        AnimKind::Highlight { obj, color } => {
            let b = s.bbox_at(*obj, start).pad(0.12);
            let path = round_rect_path(b.min, b.max, 0.06);
            let style = Style { fill: Some(Paint::Solid(*color)), fill_opacity: 0.28, stroke: None, ..Style::default() };
            let id = add_helper(s, "highlight", vec![Part::new(path, style)], *obj);
            s.objects[id].z = s.objects[*obj].z - 0.5;
            show(s, id, start);
            seg(s, id, Prop::Opacity, start, dur * 0.2, ease, Op::FromTo(V::Num(0.0), V::Num(1.0)));
            seg(s, id, Prop::Opacity, start + dur * 0.8, dur * 0.2, ease, Op::To(V::Num(0.0)));
            hide(s, id, end);
        }
        AnimKind::Flash { obj, color } => {
            let c = s.bbox_at(*obj, start).center();
            let style = Style { stroke: Some(Paint::Solid(*color)), stroke_width: 4.0, ..Style::default() };
            let mut parts = Vec::new();
            for i in 0..12 {
                let ang = i as f64 * core::f64::consts::TAU / 12.0;
                let d = p(crate::m::cos(ang), crate::m::sin(ang));
                parts.push(Part::new(crate::geom::polygon_path(&[c + d * 0.25, c + d * 0.65], false), style.clone()));
            }
            let id = add_helper(s, "flash", parts, *obj);
            show(s, id, start);
            seg(s, id, Prop::Draw, start, dur * 0.5, ease, Op::FromTo(V::Draw(0.0, 0.0), V::Draw(1.0, 0.0)));
            seg(s, id, Prop::Opacity, start + dur * 0.4, dur * 0.6, ease, Op::To(V::Num(0.0)));
            seg(s, id, Prop::Scale, start, dur, Ease::Out, Op::Times(V::Pt(p(1.4, 1.4))));
            hide(s, id, end);
        }
        AnimKind::Morph { a: oa, b: ob } => {
            // match glyphs by identity when both sides are made of glyphs (text, TeX)
            let all_keyed = |items: Vec<crate::scene::Item>| !items.is_empty() && items.iter().all(|i| i.key != 0);
            let keyed = all_keyed(s.object_items(*oa, start)) && all_keyed(s.object_items(*ob, start));
            hide(s, *oa, start);
            hide(s, *ob, start);
            show(s, *ob, end);
            s.morphs.push(Morph { a: *oa, b: *ob, start, dur, ease, keyed });
            s.duration = s.duration.max(end);
        }
        AnimKind::Set { tracker, value } => {
            s.add_seg(Target::Tracker(*tracker), Prop::Value, start, dur, ease, Op::To(V::Num(*value)));
        }
        AnimKind::Camera { center, zoom } => {
            if let Some(c) = center {
                s.add_seg(Target::Camera, Prop::CamCenter, start, dur, ease, Op::To(V::Pt(*c)));
            }
            if let Some(z) = zoom {
                s.add_seg(Target::Camera, Prop::CamZoom, start, dur, ease, Op::To(V::Num(*z)));
            }
            s.duration = s.duration.max(end);
        }
        AnimKind::Apply { obj, m } => {
            seg(s, *obj, Prop::Matrix, start, dur, ease, Op::Times(V::Mat(*m)));
        }
        AnimKind::Wait | AnimKind::Group(_) => unreachable!(),
    }
    s.duration = s.duration.max(end);
    Ok(end)
}

/// Helper objects (circumscribe boxes, flashes) are drawn in scene space above everything.
fn add_helper(s: &mut crate::scene::Scene, kind: &str, parts: Vec<Part>, near: ObjId) -> ObjId {
    let pivot = crate::scene::parts_bbox(&parts).center();
    let fixed = s.objects[near].fixed;
    let line = s.objects[near].line;
    s.add_object(Object {
        name: format!("_{kind}"),
        kind: kind.to_string(),
        content: Content::Parts(parts),
        parent: None,
        z: 50.0,
        fixed,
        pivot,
        text: None,
        font_px: None,
        axes: None,
        line,
        meta: Vec::new(),
    })
}

pub fn color_or(c: Option<Color>, d: Color) -> Color {
    c.unwrap_or(d)
}
