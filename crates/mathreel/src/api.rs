//! High-level entry points shared by the command line, the MCP server and WebAssembly.
//! Everything here returns bytes or data; nothing touches the file system.

use crate::color::Color;
use crate::encode::{self, gif::GifWriter, gif::Palette, ApngWriter};
use crate::geom::{BBox, P};
use crate::json::Json;
use crate::lang::{compile, Options, ScriptError};
use crate::raster::{Canvas, Paint};
use crate::render::{render, View};
use crate::scene::{Content, ObjId, Scene};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Output formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Gif,
    Apng,
    Png,
    Svg,
    Html,
    Mp4,
    Frames,
}

impl Format {
    pub fn parse(s: &str) -> Option<Format> {
        Some(match s {
            "gif" => Format::Gif,
            "apng" => Format::Apng,
            "png" => Format::Png,
            "svg" => Format::Svg,
            "html" => Format::Html,
            "mp4" => Format::Mp4,
            "frames" => Format::Frames,
            _ => return None,
        })
    }
    /// Guess from a file name.
    pub fn from_path(path: &str) -> Option<Format> {
        let lower = path.to_ascii_lowercase();
        let ext = lower.rsplit('.').next()?;
        if lower.ends_with(".apng") {
            return Some(Format::Apng);
        }
        Format::parse(ext)
    }
    /// Default short side in pixels.
    pub fn default_res(self) -> u32 {
        match self {
            Format::Gif => 360,
            Format::Apng => 480,
            Format::Png | Format::Frames => 1080,
            Format::Svg | Format::Html => 1080,
            Format::Mp4 => 1080,
        }
    }
}

pub fn build(src: &str, opts: &Options) -> Result<Scene, ScriptError> {
    compile(src, opts)
}

/// Times of all frames (from 0 to the end, inclusive).
pub fn frame_times(scene: &Scene) -> Vec<f64> {
    let n = (scene.duration * scene.fps - 1e-6).ceil().max(0.0) as usize;
    (0..=n).map(|i| (i as f64 / scene.fps).min(scene.duration)).collect()
}

pub struct Renderer<'a> {
    pub scene: &'a Scene,
    pub view: View,
    canvas: Canvas,
}

impl<'a> Renderer<'a> {
    pub fn new(scene: &'a Scene, short: u32) -> Renderer<'a> {
        let short = short.clamp(16, 4320) & !1;
        let view = View::new(scene, short);
        let canvas = Canvas::new(view.w as usize, view.h as usize, scene.bg);
        Renderer { scene, view, canvas }
    }
    pub fn rgba(&mut self, t: f64) -> Vec<u8> {
        render(&self.scene.frame(t), &self.view, &mut self.canvas);
        self.canvas.to_rgba8()
    }
}

/// One frame as PNG.
pub fn png_at(scene: &Scene, t: f64, short: u32) -> Vec<u8> {
    let mut r = Renderer::new(scene, short);
    let px = r.rgba(t);
    encode::png(r.view.w, r.view.h, &px)
}

/// The frames a GIF palette is built from: up to 24, evenly spaced.
pub fn palette_times(times: &[f64]) -> Vec<f64> {
    let k = times.len().div_ceil(24).max(1);
    times.iter().step_by(k).cloned().collect()
}

/// Render to GIF. A single-threaded loop; the command line renders the same frames on
/// all cores and feeds them to the same encoder, with identical output.
pub fn gif(scene: &Scene, short: u32, progress: &mut dyn FnMut(usize, usize)) -> Vec<u8> {
    let times = frame_times(scene);
    let mut r = Renderer::new(scene, short);
    let samples: Vec<Vec<u8>> = palette_times(&times).iter().map(|t| r.rgba(*t)).collect();
    let refs: Vec<&[u8]> = samples.iter().map(|s| s.as_slice()).collect();
    let pal = Palette::build(&refs);
    drop(samples);
    let mut w = GifWriter::new(r.view.w, r.view.h, pal, scene.fps);
    for (i, t) in times.iter().enumerate() {
        let px = r.rgba(*t);
        w.add(&px);
        progress(i + 1, times.len());
    }
    w.finish()
}

pub fn apng(scene: &Scene, short: u32, progress: &mut dyn FnMut(usize, usize)) -> Vec<u8> {
    let times = frame_times(scene);
    let mut r = Renderer::new(scene, short);
    let mut w = ApngWriter::new(r.view.w, r.view.h, times.len() as u32, scene.fps);
    for (i, t) in times.iter().enumerate() {
        let px = r.rgba(*t);
        w.add(&px);
        progress(i + 1, times.len());
    }
    w.finish()
}

/// Times for a preview: the end of each top-level step, or evenly spaced frames.
pub fn preview_times(scene: &Scene, max: usize) -> Vec<(f64, String)> {
    let mut out: Vec<(f64, String)> = Vec::new();
    for m in &scene.marks {
        let t = (m.time - 1e-3).max(0.0);
        if out.last().is_none_or(|l| (l.0 - t).abs() > 1e-3) {
            out.push((t, m.label.clone()));
        }
    }
    if out.len() > max && max >= 2 {
        // keep the first and last step and spread the rest evenly
        let n = out.len();
        out = (0..max).map(|i| out[i * (n - 1) / (max - 1)].clone()).collect();
    }
    if out.is_empty() {
        let n = max.max(1);
        out = (0..n)
            .map(|i| {
                let t = if n == 1 { scene.duration } else { scene.duration * i as f64 / (n - 1) as f64 };
                (t.min(scene.duration - 1e-3).max(0.0), String::new())
            })
            .collect();
    }
    out
}

/// A contact sheet: thumbnails of key moments in a grid, labelled with time and step.
pub fn contact_sheet(scene: &Scene, thumb: u32, cols: usize, max: usize) -> Vec<u8> {
    let times = preview_times(scene, max);
    let mut r = Renderer::new(scene, thumb);
    let (tw, th) = (r.view.w as usize, r.view.h as usize);
    let cols = cols.clamp(1, times.len().max(1));
    let rows = times.len().div_ceil(cols);
    let pad = 10;
    let label_h = 30;
    let (sw, sh) = (cols * (tw + pad) + pad, rows * (th + label_h + pad) + pad);
    let sheet_bg = if scene.theme.kind == crate::color::ThemeKind::Dark { Color::hex(0x05070a) } else { Color::hex(0xe4e2dc) };
    let mut out = vec![0u8; sw * sh * 4];
    let bg8 = to8(sheet_bg);
    for px in out.chunks_exact_mut(4) {
        px.copy_from_slice(&bg8);
    }
    for (i, (t, label)) in times.iter().enumerate() {
        let px = r.rgba(*t);
        let (cx, cy) = (pad + (i % cols) * (tw + pad), pad + (i / cols) * (th + label_h + pad));
        for y in 0..th {
            let src = &px[y * tw * 4..(y + 1) * tw * 4];
            let o = ((cy + y) * sw + cx) * 4;
            out[o..o + tw * 4].copy_from_slice(src);
        }
        let text = if label.is_empty() { format!("{}  t={:.2}s", i + 1, t) } else { format!("{}  t={:.2}s  {}", i + 1, t, label) };
        let lbl = label_image(&text, tw, label_h, sheet_bg, scene.theme.fg);
        for y in 0..label_h {
            let o = ((cy + th + y) * sw + cx) * 4;
            out[o..o + tw * 4].copy_from_slice(&lbl[y * tw * 4..(y + 1) * tw * 4]);
        }
    }
    encode::png(sw as u32, sh as u32, &out)
}

fn to8(c: Color) -> [u8; 4] {
    [(c.r * 255.0).round() as u8, (c.g * 255.0).round() as u8, (c.b * 255.0).round() as u8, 255]
}

/// Render one line of text into an RGBA strip.
fn label_image(s: &str, w: usize, h: usize, bg: Color, fg: Color) -> Vec<u8> {
    let mut c = Canvas::new(w, h, bg);
    let size = h as f64 * 0.55;
    let lay = crate::text::layout(s, crate::text::TextFont::Sans, size, crate::text::Align::Left, 1.2, fg);
    let xf = crate::geom::Affine { a: 1.0, b: 0.0, c: 0.0, d: -1.0, e: 4.0, f: h as f64 * 0.7 };
    for part in &lay.parts {
        let full = part.xf.then(xf);
        let path = part.path.transform(&full);
        if path.bbox().min.x > w as f64 {
            break;
        }
        c.fill(&path, &Paint::Solid(fg), &crate::geom::Affine::IDENTITY, 1.0);
    }
    c.to_rgba8()
}

/// Description of what is on screen at time `t`.
pub fn inspect(scene: &Scene, t: f64) -> Json {
    let t = t.clamp(0.0, scene.duration);
    let fb = scene.frame_box();
    let mut objs = Vec::new();
    for (id, o) in scene.objects.iter().enumerate() {
        if o.name.starts_with('_') && o.parent.is_some() {
            continue;
        }
        if !scene.is_visible(id, t) {
            continue;
        }
        // only report top-most visible ancestors' children when they are named
        if let Some(par) = o.parent {
            if scene.is_visible(par, t) && o.name.starts_with('_') {
                continue;
            }
        }
        let items = scene.object_items(id, t);
        if items.is_empty() {
            continue;
        }
        let mut b = BBox::EMPTY;
        for it in &items {
            b = b.union(&it.bbox());
        }
        let color = items.iter().find_map(|i| i.style.main_color());
        let opacity = items.iter().map(|i| i.style.fill_opacity.max(i.style.stroke_opacity)).fold(0.0f32, f32::max);
        let mut e = vec![
            ("name", Json::str(display_name(scene, id))),
            ("kind", Json::str(o.kind.clone())),
            ("line", Json::num(o.line as f64)),
            ("bbox", Json::Arr(vec![Json::num(r2(b.min.x)), Json::num(r2(b.min.y)), Json::num(r2(b.max.x)), Json::num(r2(b.max.y))])),
            ("center", Json::Arr(vec![Json::num(r2(b.center().x)), Json::num(r2(b.center().y))])),
        ];
        if let Some(c) = color {
            e.push(("color", Json::str(c.to_hex())));
        }
        if opacity < 0.999 {
            e.push(("opacity", Json::num(r2(opacity as f64))));
        }
        if let Some(tx) = &o.text {
            e.push(("text", Json::str(tx.clone())));
        }
        let inside = b.min.x >= fb.min.x - 0.01 && b.max.x <= fb.max.x + 0.01 && b.min.y >= fb.min.y - 0.01 && b.max.y <= fb.max.y + 0.01;
        if !inside {
            e.push(("off_frame", Json::Bool(true)));
        }
        if let Some(par) = o.parent {
            e.push(("parent", Json::str(display_name(scene, par))));
        }
        objs.push(Json::obj(e));
    }
    let step = scene.marks.iter().find(|m| m.time >= t - 1e-9).map(|m| m.label.clone()).unwrap_or_default();
    let mut trackers = Vec::new();
    for (i, n) in scene.tracker_names.iter().enumerate() {
        trackers.push((if n.is_empty() { format!("value{i}") } else { n.clone() }, Json::num(r2(scene.tracker_value(i, t)))));
    }
    let fr = scene.frame(t);
    Json::obj(vec![
        ("time", Json::num(r2(t))),
        ("duration", Json::num(r2(scene.duration))),
        ("step", Json::str(step)),
        (
            "camera",
            Json::obj(vec![("center", Json::Arr(vec![Json::num(r2(fr.cam_center.x)), Json::num(r2(fr.cam_center.y))])), ("zoom", Json::num(r2(fr.cam_zoom)))]),
        ),
        ("frame", Json::Arr(vec![Json::num(r2(fb.min.x)), Json::num(r2(fb.min.y)), Json::num(r2(fb.max.x)), Json::num(r2(fb.max.y))])),
        ("values", Json::Obj(trackers)),
        ("objects", Json::Arr(objs)),
    ])
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// The script name of an object, or its kind and line for unnamed ones.
pub fn display_name(scene: &Scene, id: ObjId) -> String {
    let o = &scene.objects[id];
    if o.name.starts_with('_') || o.name.is_empty() {
        format!("{}@{}", o.kind, o.line)
    } else {
        o.name.clone()
    }
}

/// Plain-text rendering of an inspect result.
pub fn inspect_text(j: &Json) -> String {
    let mut s = String::new();
    let g = |k: &str| j.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
    s.push_str(&format!("t = {:.2}s of {:.2}s", g("time"), g("duration")));
    if let Some(st) = j.get("step").and_then(|v| v.as_str()) {
        if !st.is_empty() {
            s.push_str(&format!("  (step: {st})"));
        }
    }
    s.push('\n');
    if let Some(Json::Obj(v)) = j.get("values") {
        for (k, x) in v {
            s.push_str(&format!("value {k} = {}\n", x));
        }
    }
    if let Some(Json::Arr(objs)) = j.get("objects") {
        if objs.is_empty() {
            s.push_str("nothing visible\n");
        }
        for o in objs {
            let name = o.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let kind = o.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            let c = o.get("center").map(|v| v.to_string()).unwrap_or_default();
            let b = o.get("bbox").map(|v| v.to_string()).unwrap_or_default();
            s.push_str(&format!("{name:<14} {kind:<12} center {c:<14} bbox {b}"));
            if let Some(col) = o.get("color").and_then(|v| v.as_str()) {
                s.push_str(&format!("  {col}"));
            }
            if let Some(op) = o.get("opacity").and_then(|v| v.as_f64()) {
                s.push_str(&format!("  opacity {op}"));
            }
            if let Some(tx) = o.get("text").and_then(|v| v.as_str()) {
                let short: String = tx.chars().take(40).collect();
                s.push_str(&format!("  \"{short}\""));
            }
            if o.get("off_frame").is_some() {
                s.push_str("  OFF-FRAME");
            }
            s.push('\n');
        }
    }
    s
}

#[derive(Clone, Debug)]
pub struct Issue {
    pub level: &'static str,
    pub code: &'static str,
    pub message: String,
    pub line: usize,
    pub time: Option<f64>,
}

impl Issue {
    pub fn to_json(&self) -> Json {
        let mut v = vec![
            ("level", Json::str(self.level)),
            ("code", Json::str(self.code)),
            ("message", Json::str(self.message.clone())),
            ("line", Json::num(self.line as f64)),
        ];
        if let Some(t) = self.time {
            v.push(("time", Json::num(r2(t))));
        }
        Json::obj(v)
    }
    pub fn text(&self) -> String {
        let at = self.time.map(|t| format!(" at t={t:.2}s")).unwrap_or_default();
        format!("{}: line {}{}: {} [{}]", self.level, self.line, at, self.message, self.code)
    }
}

fn is_text(scene: &Scene, id: ObjId) -> bool {
    matches!(scene.objects[id].kind.as_str(), "text" | "tex" | "number")
}

/// Layout and readability checks over the whole timeline.
pub fn lint(scene: &Scene) -> Vec<Issue> {
    let mut issues: Vec<Issue> = Vec::new();
    let fb = scene.frame_box();
    let step = (1.0 / scene.fps).max(0.1);
    let n = (scene.duration / step).ceil() as usize;
    let times: Vec<f64> = (0..=n).map(|i| (i as f64 * step).min(scene.duration)).collect();
    let ids: Vec<ObjId> = (0..scene.objects.len())
        .filter(|i| !scene.objects[*i].kind.starts_with("circumscribe") && !matches!(scene.objects[*i].kind.as_str(), "highlight" | "flash"))
        .collect();
    let mut seen = vec![false; scene.objects.len()];
    let mut visible_time = vec![0.0f64; scene.objects.len()];
    let mut first_visible = vec![None; scene.objects.len()];
    let mut reported: std::collections::BTreeSet<(&'static str, usize, usize)> = Default::default();
    for &t in &times {
        let fr = scene.frame(t);
        let zoom = fr.cam_zoom;
        let view = BBox { min: fr.cam_center + (fb.min - P::ZERO) * (1.0 / zoom), max: fr.cam_center + (fb.max - P::ZERO) * (1.0 / zoom) };
        let mut text_boxes: Vec<(ObjId, BBox)> = Vec::new();
        for &id in &ids {
            if !scene.is_visible(id, t) {
                continue;
            }
            let o = &scene.objects[id];
            // opacity check: ignore fully faded objects
            let items = scene.object_items(id, t);
            if items.is_empty() || items.iter().all(|i| i.style.fill_opacity < 0.05 && i.style.stroke_opacity < 0.05) {
                continue;
            }
            seen[id] = true;
            visible_time[id] += step;
            first_visible[id].get_or_insert(t);
            let mut b = BBox::EMPTY;
            for it in &items {
                b = b.union(&it.bbox());
            }
            let frame = if o.fixed { fb } else { view };
            let out = (frame.min.x - b.min.x).max(b.max.x - frame.max.x).max(frame.min.y - b.min.y).max(b.max.y - frame.max.y);
            let top_level = o.parent.is_none() || !scene.is_visible(o.parent.unwrap(), t) || !o.name.starts_with('_');
            let solid = items.iter().any(|i| i.style.fill_opacity.max(i.style.stroke_opacity) > 0.9);
            if out > 0.05 && solid && top_level && !matches!(o.kind.as_str(), "plane" | "vector_field" | "camera") && reported.insert(("off-frame", id, 0)) {
                issues.push(Issue {
                    level: "warning",
                    code: "off-frame",
                    message: format!("'{}' ({}) extends {:.2} units outside the frame", display_name(scene, id), o.kind, out),
                    line: o.line,
                    time: Some(t),
                });
            }
            if is_text(scene, id) {
                if let Some(px) = o.font_px {
                    let xf = scene.world_xf(id, t);
                    let eff = px * xf.mean_scale() * if o.fixed { 1.0 } else { zoom };
                    if eff < 20.0 && reported.insert(("small-text", id, 0)) {
                        issues.push(Issue {
                            level: "warning",
                            code: "small-text",
                            message: format!("'{}' is drawn at {:.0}px (at 1080p); text under 20px is hard to read", display_name(scene, id), eff),
                            line: o.line,
                            time: Some(t),
                        });
                    }
                }
                text_boxes.push((id, b));
            }
        }
        for i in 0..text_boxes.len() {
            for j in i + 1..text_boxes.len() {
                let (ia, ba) = text_boxes[i];
                let (ib, bb) = text_boxes[j];
                if scene.descendants(ia).contains(&ib) || scene.descendants(ib).contains(&ia) {
                    continue;
                }
                let inter = ba.intersect(&bb);
                if !inter.is_empty() && inter.area() > 0.12 * ba.area().min(bb.area()) && reported.insert(("overlap", ia.min(ib), ia.max(ib))) {
                    issues.push(Issue {
                        level: "warning",
                        code: "overlap",
                        message: format!("text '{}' overlaps text '{}'", display_name(scene, ia), display_name(scene, ib)),
                        line: scene.objects[ib].line,
                        time: Some(t),
                    });
                }
            }
        }
    }
    for &id in &ids {
        let o = &scene.objects[id];
        if o.name.starts_with('_') && o.parent.is_some() {
            continue;
        }
        let any_seen = scene.descendants(id).iter().any(|d| seen[*d]);
        if !any_seen {
            // objects used only as morph sources/targets are fine
            let in_morph = scene.morphs.iter().any(|m| m.a == id || m.b == id);
            let in_group = o.parent.is_some_and(|p| seen[p]);
            if !in_morph && !in_group && !o.name.starts_with('_') {
                issues.push(Issue {
                    level: "info",
                    code: "never-shown",
                    message: format!("'{}' is created but never shown; use show(), create(), write() or fade_in()", display_name(scene, id)),
                    line: o.line,
                    time: None,
                });
            }
        } else if is_text(scene, id) && visible_time[id] < 0.8 && scene.duration > 1.5 {
            let words = o.text.as_deref().map(|t| t.split_whitespace().count()).unwrap_or(1);
            issues.push(Issue {
                level: "warning",
                code: "brief-text",
                message: format!(
                    "'{}' ({} word{}) is on screen for only {:.1}s",
                    display_name(scene, id),
                    words,
                    if words == 1 { "" } else { "s" },
                    visible_time[id]
                ),
                line: o.line,
                time: first_visible[id],
            });
        }
    }
    if scene.duration <= 1.0 / scene.fps + 1e-9
        && scene.objects.iter().any(|o| o.parent.is_none())
        && !(0..scene.objects.len()).any(|i| scene.is_visible(i, 0.0))
    {
        issues.push(Issue {
            level: "warning",
            code: "empty",
            message: "nothing is shown; objects stay hidden until show(), create(), write() or fade_in()".into(),
            line: 1,
            time: None,
        });
    }
    issues.sort_by(|a, b| a.line.cmp(&b.line).then(a.code.cmp(b.code)));
    issues
}

/// Summary of a compiled scene (for --json output and MCP).
pub fn summary(scene: &Scene) -> Json {
    let (w, h) = scene.frame_units();
    let n_top = scene
        .objects
        .iter()
        .filter(|o| o.parent.is_none() && !o.name.starts_with("_circ") && !o.name.starts_with("_flash") && !o.name.starts_with("_highlight"))
        .count();
    let groups = scene.objects.iter().filter(|o| matches!(o.content, Content::Group(_))).count();
    Json::obj(vec![
        ("duration", Json::num(r2(scene.duration))),
        ("fps", Json::num(scene.fps)),
        ("frames", Json::num(frame_times(scene).len() as f64)),
        ("aspect", Json::str(scene.aspect.name())),
        ("theme", Json::str(if scene.theme.kind == crate::color::ThemeKind::Dark { "dark" } else { "light" })),
        ("frame_units", Json::Arr(vec![Json::num(r2(w)), Json::num(r2(h))])),
        ("objects", Json::num(n_top as f64)),
        ("groups", Json::num(groups as f64)),
        ("steps", Json::Arr(scene.marks.iter().map(|m| Json::obj(vec![("time", Json::num(r2(m.time))), ("label", Json::str(m.label.clone()))])).collect())),
    ])
}

pub fn error_json(e: &ScriptError) -> Json {
    Json::obj(vec![("ok", Json::Bool(false)), ("error", e.to_json())])
}

/// Animated SVG (CSS only, no script).
pub fn svg(scene: &Scene, fps: f64) -> String {
    encode::svg::svg(scene, fps)
}

/// Self-contained HTML page with the animation and play/pause/scrub controls.
pub fn html(scene: &Scene, fps: f64, title: &str) -> String {
    encode::svg::html(scene, fps, title)
}

/// Typeset one formula to a tightly cropped PNG.
pub fn tex_png(formula: &str, size: f64, opts: &Options, res: u32) -> Result<Vec<u8>, ScriptError> {
    let script = |sz: f64| format!("show(tex(\"{}\", size={sz}))", formula.replace('"', "\\\""));
    let mut scene = compile(&script(size), opts)?;
    let (fw, fh) = scene.frame_units();
    let b = scene.bbox_at(0, 0.0);
    let k = (0.94 * fw / b.width().max(1e-9)).min(0.94 * fh / b.height().max(1e-9)).min(1.0);
    if k < 1.0 {
        scene = compile(&script(size * k), opts)?;
    }
    let b = scene.bbox_at(0, 0.0);
    let mut r = Renderer::new(&scene, res);
    let px = r.rgba(0.0);
    let (w, h) = (r.view.w as i64, r.view.h as i64);
    let ppu = r.view.px_per_unit;
    let pad = (16.0 * res as f64 / 1080.0).ceil() as i64;
    let x0 = ((b.min.x * ppu + w as f64 / 2.0).floor() as i64 - pad).clamp(0, w - 1);
    let x1 = ((b.max.x * ppu + w as f64 / 2.0).ceil() as i64 + pad).clamp(x0 + 1, w);
    let y0 = ((h as f64 / 2.0 - b.max.y * ppu).floor() as i64 - pad).clamp(0, h - 1);
    let y1 = ((h as f64 / 2.0 - b.min.y * ppu).ceil() as i64 + pad).clamp(y0 + 1, h);
    let (cw, ch) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut out = Vec::with_capacity(cw * ch * 4);
    for y in y0..y1 {
        let row = (y * w) as usize * 4;
        out.extend_from_slice(&px[row + x0 as usize * 4..row + x1 as usize * 4]);
    }
    Ok(encode::png(cw as u32, ch as u32, &out))
}
