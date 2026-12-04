//! Turning a [`Frame`] into pixels.

use crate::geom::{Affine, P};
use crate::raster::{Canvas, DevStroke};
use crate::scene::{Frame, Scene};

/// Output resolution and the mapping from scene units to pixels.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub w: u32,
    pub h: u32,
    /// Pixels per scene unit at zoom 1.
    pub px_per_unit: f64,
}

impl View {
    pub fn new(scene: &Scene, short_side: u32) -> View {
        let (w, h) = scene.aspect.pixels(short_side);
        View { w, h, px_per_unit: short_side as f64 / 8.0 }
    }
    pub fn short(&self) -> f64 {
        self.w.min(self.h) as f64
    }
    /// Scene-to-device transform for a camera.
    pub fn device_xf(&self, center: P, zoom: f64) -> Affine {
        let s = self.px_per_unit * zoom;
        Affine { a: s, b: 0.0, c: 0.0, d: -s, e: self.w as f64 / 2.0 - center.x * s, f: self.h as f64 / 2.0 + center.y * s }
    }
}

pub fn render(frame: &Frame, view: &View, canvas: &mut Canvas) {
    canvas.clear(frame.bg);
    let cam = view.device_xf(frame.cam_center, frame.cam_zoom);
    let fixed = view.device_xf(P::ZERO, 1.0);
    let ref_scale = view.short() / 1080.0;
    for it in &frame.items {
        let (dev, zoom) = if it.fixed { (fixed, 1.0) } else { (cam, frame.cam_zoom) };
        let xf = it.xf.then(dev);
        let path = it.path.transform(&xf);
        let to_paint = xf.invert().unwrap_or(Affine::IDENTITY);
        let st = &it.style;
        if st.has_fill() {
            canvas.fill(&path, st.fill.as_ref().unwrap(), &to_paint, st.fill_opacity.min(1.0));
        }
        if st.has_stroke() {
            let unit = view.px_per_unit * zoom;
            let ds = DevStroke {
                width: (st.stroke_width * ref_scale * zoom) as f32,
                cap: st.cap,
                join: st.join,
                dash: st.dash.as_ref().map(|(arr, off)| (arr.iter().map(|d| (*d * unit) as f32).collect(), (*off * unit) as f32)),
            };
            canvas.stroke(&path, &ds, st.stroke.as_ref().unwrap(), &to_paint, st.stroke_opacity.min(1.0));
        }
    }
}

/// Render the scene at time `t` to straight RGBA8 pixels.
pub fn render_rgba(scene: &Scene, t: f64, short_side: u32) -> (View, Vec<u8>) {
    let view = View::new(scene, short_side);
    let mut canvas = Canvas::new(view.w as usize, view.h as usize, scene.bg);
    render(&scene.frame(t), &view, &mut canvas);
    (view, canvas.to_rgba8())
}
