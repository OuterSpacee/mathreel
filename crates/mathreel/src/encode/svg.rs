//! Self-contained animated SVG and an HTML player.
//!
//! Every frame is a `<g>` of `<use>` elements pointing at shared path definitions
//! (glyph outlines and shapes are stored once). Runs of identical frames are merged. The
//! SVG animates with CSS alone; the HTML page adds play/pause and a scrubber.

use crate::geom::{Affine, Path};
use crate::raster::{Cap, Join, Paint};
use crate::render::View;
use crate::scene::{Item, Scene};
use std::collections::HashMap;
use std::fmt::Write;

struct Defs {
    paths: HashMap<String, usize>,
    grads: HashMap<String, usize>,
    out: String,
}

fn num(v: f64, dec: usize) -> String {
    let s = format!("{:.*}", dec, v);
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if s == "-0" {
        "0".into()
    } else {
        s
    }
}

fn path_d(path: &Path, dec: usize) -> String {
    let mut d = String::new();
    for sp in &path.subs {
        if sp.pts.is_empty() {
            continue;
        }
        let p0 = sp.pts[0];
        let _ = write!(d, "M{} {}", num(p0.x, dec), num(p0.y, dec));
        let mut i = 1;
        while i + 2 < sp.pts.len() {
            let (c1, c2, p1) = (sp.pts[i], sp.pts[i + 1], sp.pts[i + 2]);
            let prev = sp.pts[i - 1];
            let straight = (c1 - prev).cross(p1 - prev).abs() < 1e-9 && (c2 - prev).cross(p1 - prev).abs() < 1e-9;
            if straight {
                let _ = write!(d, "L{} {}", num(p1.x, dec), num(p1.y, dec));
            } else {
                let _ = write!(d, "C{} {} {} {} {} {}", num(c1.x, dec), num(c1.y, dec), num(c2.x, dec), num(c2.y, dec), num(p1.x, dec), num(p1.y, dec));
            }
            i += 3;
        }
        if sp.closed {
            d.push('Z');
        }
    }
    d
}

fn color_attr(c: crate::color::Color) -> (String, f32) {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    (format!("#{r:02x}{g:02x}{b:02x}"), c.a)
}

impl Defs {
    fn path(&mut self, path: &Path, dec: usize) -> usize {
        let d = path_d(path, dec);
        let n = self.paths.len() + self.grads.len();
        if let Some(id) = self.paths.get(&d) {
            return *id;
        }
        let _ = write!(self.out, "<path id=\"p{n}\" d=\"{d}\"/>");
        self.paths.insert(d, n);
        n
    }
    /// Returns (paint attribute value, extra opacity).
    fn paint(&mut self, p: &Paint) -> (String, f32) {
        match p {
            Paint::Solid(c) => color_attr(*c),
            Paint::Linear { p0, p1, stops } => {
                let mut body = format!(
                    "<linearGradient gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">",
                    num(p0.x, 4),
                    num(p0.y, 4),
                    num(p1.x, 4),
                    num(p1.y, 4)
                );
                stops_xml(&mut body, stops);
                body.push_str("</linearGradient>");
                (format!("url(#g{})", self.grad(body)), 1.0)
            }
            Paint::Radial { c, r, stops } => {
                let mut body = format!("<radialGradient gradientUnits=\"userSpaceOnUse\" cx=\"{}\" cy=\"{}\" r=\"{}\">", num(c.x, 4), num(c.y, 4), num(*r, 4));
                stops_xml(&mut body, stops);
                body.push_str("</radialGradient>");
                (format!("url(#g{})", self.grad(body)), 1.0)
            }
        }
    }
    fn grad(&mut self, body: String) -> usize {
        if let Some(id) = self.grads.get(&body) {
            return *id;
        }
        let n = self.paths.len() + self.grads.len();
        let tagged = body.replacen("Gradient ", &format!("Gradient id=\"g{n}\" "), 1);
        self.out.push_str(&tagged);
        self.grads.insert(body, n);
        n
    }
}

fn stops_xml(body: &mut String, stops: &[(f32, crate::color::Color)]) {
    for (t, c) in stops {
        let (hex, a) = color_attr(*c);
        let _ = write!(body, "<stop offset=\"{}\" stop-color=\"{hex}\"", num(*t as f64, 3));
        if a < 1.0 {
            let _ = write!(body, " stop-opacity=\"{}\"", num(a as f64, 3));
        }
        body.push_str("/>");
    }
}

fn item_svg(defs: &mut Defs, it: &Item, dev: &Affine, zoom: f64, ref_scale: f64, unit: f64, out: &mut String) {
    let st = &it.style;
    if !st.has_fill() && !st.has_stroke() {
        return;
    }
    let xf = it.xf.then(*dev);
    // glyph outlines live in em units and need more precision than scene-sized shapes
    let b = it.path.bbox();
    let dec = if b.width().max(b.height()) < 5.0 { 4 } else { 3 };
    let id = defs.path(&it.path, dec);
    let _ = write!(
        out,
        "<use href=\"#p{id}\" transform=\"matrix({} {} {} {} {} {})\"",
        num(xf.a, 5),
        num(xf.b, 5),
        num(xf.c, 5),
        num(xf.d, 5),
        num(xf.e, 2),
        num(xf.f, 2)
    );
    if st.has_fill() {
        let (v, a) = defs.paint(st.fill.as_ref().unwrap());
        let _ = write!(out, " fill=\"{v}\"");
        let o = st.fill_opacity.min(1.0) * a;
        if o < 0.999 {
            let _ = write!(out, " fill-opacity=\"{}\"", num(o as f64, 3));
        }
    } else {
        out.push_str(" fill=\"none\"");
    }
    if st.has_stroke() {
        let (v, a) = defs.paint(st.stroke.as_ref().unwrap());
        let s = xf.mean_scale().max(1e-9);
        let w = st.stroke_width * ref_scale * zoom / s;
        let _ = write!(out, " stroke=\"{v}\" stroke-width=\"{}\"", num(w, 4));
        let o = st.stroke_opacity.min(1.0) * a;
        if o < 0.999 {
            let _ = write!(out, " stroke-opacity=\"{}\"", num(o as f64, 3));
        }
        match st.cap {
            Cap::Round => out.push_str(" stroke-linecap=\"round\""),
            Cap::Square => out.push_str(" stroke-linecap=\"square\""),
            Cap::Butt => {}
        }
        match st.join {
            Join::Round => out.push_str(" stroke-linejoin=\"round\""),
            Join::Bevel => out.push_str(" stroke-linejoin=\"bevel\""),
            Join::Miter => {}
        }
        if let Some((arr, off)) = &st.dash {
            let k = unit * zoom / s;
            let list: Vec<String> = arr.iter().map(|d| num(d * k, 4)).collect();
            let _ = write!(out, " stroke-dasharray=\"{}\"", list.join(" "));
            if *off != 0.0 {
                let _ = write!(out, " stroke-dashoffset=\"{}\"", num(off * k, 4));
            }
        }
    }
    out.push_str("/>");
}

pub struct Flipbook {
    pub w: u32,
    pub h: u32,
    pub duration: f64,
    pub defs: String,
    /// (start time, end time, body)
    pub frames: Vec<(f64, f64, String)>,
    pub bg: String,
}

/// Render the scene into deduplicated vector frames.
pub fn flipbook(scene: &Scene, fps: f64) -> Flipbook {
    let view = View::new(scene, 1080);
    let mut defs = Defs { paths: HashMap::new(), grads: HashMap::new(), out: String::new() };
    let fps = fps.clamp(1.0, 60.0);
    let n = (scene.duration * fps - 1e-6).ceil().max(0.0) as usize;
    let mut frames: Vec<(f64, f64, String)> = Vec::new();
    for i in 0..=n {
        let t = (i as f64 / fps).min(scene.duration);
        let fr = scene.frame(t);
        let cam = view.device_xf(fr.cam_center, fr.cam_zoom);
        let fixed = view.device_xf(crate::geom::P::ZERO, 1.0);
        let mut body = String::new();
        for it in &fr.items {
            let (dev, zoom) = if it.fixed { (fixed, 1.0) } else { (cam, fr.cam_zoom) };
            item_svg(&mut defs, it, &dev, zoom, 1.0, view.px_per_unit, &mut body);
        }
        let end = ((i + 1) as f64 / fps).min(scene.duration.max(1.0 / fps));
        match frames.last_mut() {
            Some(last) if last.2 == body => last.1 = end.max(last.1),
            _ => frames.push((t, end.max(t + 1.0 / fps), body)),
        }
    }
    let total = frames.last().map(|f| f.1).unwrap_or(1.0 / fps);
    Flipbook { w: view.w, h: view.h, duration: total, defs: defs.out, frames, bg: color_attr(scene.bg).0 }
}

fn svg_body(fb: &Flipbook, animated_css: bool) -> String {
    let mut s = String::new();
    let _ = write!(
        s,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 {} {}\" width=\"{}\" height=\"{}\">",
        fb.w,
        fb.h,
        fb.w / 2,
        fb.h / 2
    );
    let d = fb.duration.max(1e-3);
    if animated_css {
        s.push_str("<style>.f{visibility:hidden}");
        let mut lens: Vec<String> = Vec::new();
        for (a, b, _) in &fb.frames {
            let pct = num(((b - a) / d * 100.0).min(100.0), 4);
            if !lens.contains(&pct) {
                lens.push(pct);
            }
        }
        for (k, pct) in lens.iter().enumerate() {
            let _ = write!(s, "@keyframes v{k}{{0%{{visibility:visible}}{pct}%,100%{{visibility:hidden}}}}");
        }
        s.push_str("</style>");
        let _ = write!(s, "<rect width=\"100%\" height=\"100%\" fill=\"{}\"/><defs>{}</defs>", fb.bg, fb.defs);
        for (a, b, body) in &fb.frames {
            let pct = num(((b - a) / d * 100.0).min(100.0), 4);
            let k = lens.iter().position(|x| *x == pct).unwrap_or(0);
            if fb.frames.len() == 1 {
                let _ = write!(s, "<g>{body}</g>");
            } else {
                let _ = write!(s, "<g class=\"f\" style=\"animation:v{k} {}s step-end {}s infinite\">{body}</g>", num(d, 4), num(*a, 4));
            }
        }
    } else {
        let _ = write!(s, "<rect width=\"100%\" height=\"100%\" fill=\"{}\"/><defs>{}</defs>", fb.bg, fb.defs);
        for (a, b, body) in &fb.frames {
            let _ = write!(s, "<g data-s=\"{}\" data-e=\"{}\" style=\"display:none\">{body}</g>", num(*a, 4), num(*b, 4));
        }
    }
    s.push_str("</svg>");
    s
}

pub fn svg(scene: &Scene, fps: f64) -> String {
    let fb = flipbook(scene, fps);
    svg_body(&fb, true)
}

pub fn html(scene: &Scene, fps: f64, title: &str) -> String {
    let fb = flipbook(scene, fps);
    let svg = svg_body(&fb, false).replacen("width=\"", "id=\"stage\" style=\"width:100%;height:auto;display:block\" data-w=\"", 1);
    let title = title.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title}</title>
<style>
body{{margin:0;background:{bg};color:#ccd;font:14px system-ui,sans-serif;display:flex;flex-direction:column;align-items:center}}
main{{width:min(100vw,{maxw}px)}}
.bar{{display:flex;gap:10px;align-items:center;padding:8px 4px}}
button{{font:inherit;padding:4px 12px;border-radius:6px;border:1px solid #556;background:#223;color:#eef;cursor:pointer}}
input[type=range]{{flex:1}}
</style></head><body><main>
{svg}
<div class="bar"><button id="pp" aria-label="Play or pause">Pause</button><input id="scrub" type="range" min="0" max="{dur}" step="0.001" value="0" aria-label="Time"><span id="tm">0.00s</span></div>
</main>
<script>
(()=>{{const fr=[...document.querySelectorAll('#stage g[data-s]')],D={dur},pp=document.getElementById('pp'),sc=document.getElementById('scrub'),tm=document.getElementById('tm');
let t=0,playing=true,last=null,cur=null;
function show(x){{let f=fr[fr.length-1];for(const g of fr){{if(x>=+g.dataset.s&&x<+g.dataset.e){{f=g;break}}}}if(f!==cur){{if(cur)cur.style.display='none';f.style.display='';cur=f}}sc.value=x;tm.textContent=x.toFixed(2)+'s'}}
function tick(now){{if(playing){{if(last!==null)t=(t+(now-last)/1000)%D;last=now;show(t)}}requestAnimationFrame(tick)}}
pp.onclick=()=>{{playing=!playing;last=null;pp.textContent=playing?'Pause':'Play'}};
sc.oninput=()=>{{t=+sc.value;playing=false;pp.textContent='Play';show(t)}};
show(0);requestAnimationFrame(tick);}})();
</script></body></html>
"#,
        title = title,
        bg = fb.bg,
        maxw = fb.w / 2,
        svg = svg,
        dur = num(fb.duration, 4),
    )
}
