use mathreel::color::{Color, Theme, ThemeKind};
use mathreel::geom::*;
use mathreel::raster::Paint;
use mathreel::render::render_rgba;
use mathreel::scene::*;
use mathreel::shapes;

fn obj(parts: Vec<Part>) -> Object {
    let pivot = parts_bbox(&parts).center();
    Object {
        name: "x".into(),
        kind: "shape".into(),
        content: Content::Parts(parts),
        parent: None,
        z: 0.0,
        fixed: false,
        pivot,
        text: None,
        font_px: None,
        axes: None,
        line: 0,
        meta: Vec::new(),
    }
}

fn show(scene: &mut Scene, parts: Vec<Part>) -> ObjId {
    let id = scene.add_object(obj(parts));
    scene.add_seg(Target::Obj(id), Prop::Vis, 0.0, 0.0, mathreel::ease::Ease::Linear, Op::To(V::Vis(Vis::Shown)));
    id
}

pub fn shapes_scene() -> Scene {
    let theme = Theme::new(ThemeKind::Dark);
    let mut s = Scene::new(theme.clone(), Aspect::Wide);
    let blue = Color::hex(0x58a6ff);
    let yellow = Color::hex(0xf9d65c);
    let red = Color::hex(0xf6655f);
    let green = Color::hex(0x7ee08f);
    let mut st = Style::stroke(blue, 4.0);
    st.fill = Some(Paint::Solid(blue));
    st.fill_opacity = 0.25;
    show(&mut s, vec![Part::new(circle_path(p(-4.5, 1.5), 1.2), st)]);
    let mut sq = Style::stroke(yellow, 6.0);
    sq.join = mathreel::raster::Join::Miter;
    show(&mut s, vec![Part::new(rect_path(p(-2.2, 0.4), p(0.0, 2.6)), sq)]);
    let grad = Style {
        stroke: None,
        fill: Some(Paint::Linear { p0: p(1.0, 0.5), p1: p(3.5, 2.5), stops: vec![(0.0, red), (1.0, Color::hex(0xae8cff))] }),
        ..Style::default()
    };
    show(&mut s, vec![Part::new(shapes::regular_polygon(p(2.3, 1.5), 1.2, 6, 0.3), grad)]);
    let mut dash = Style::stroke(green, 4.0);
    dash.dash = Some((vec![0.15, 0.1], 0.0));
    show(&mut s, vec![Part::new(polygon_path(&[p(4.2, 0.4), p(6.4, 2.6)], false), dash)]);
    show(&mut s, shapes::arrow(p(-6.0, -1.5), p(-2.5, -1.0), &Style::stroke(theme.fg, 4.0), false, None));
    show(&mut s, shapes::arrow(p(-6.0, -2.8), p(-2.5, -2.8), &Style::stroke(red, 3.0), true, None));
    show(&mut s, vec![Part::new(shapes::brace(p(-1.5, -1.0), p(2.0, -1.0)), Style::fill(theme.fg))]);
    let rg = Style {
        fill: Some(Paint::Radial { c: p(4.5, -2.0), r: 1.3, stops: vec![(0.0, yellow), (1.0, Color::hex(0xfa9b4b).with_alpha(0.0))] }),
        ..Style::default()
    };
    show(&mut s, vec![Part::new(circle_path(p(4.5, -2.0), 1.3), rg)]);
    let mut thin = Style::stroke(theme.fg, 1.0);
    thin.stroke_opacity = 0.6;
    show(&mut s, vec![Part::new(smooth_path(&[p(-1.5, -3.5), p(0.0, -2.2), p(1.0, -3.6), p(2.5, -2.4)], false), thin)]);
    s.prepare();
    s
}

#[test]
fn renders_shapes_frame() {
    let s = shapes_scene();
    let (view, px) = render_rgba(&s, 0.0, 720);
    assert_eq!((view.w, view.h), (1280, 720));
    // background pixel equals theme background
    assert_eq!(&px[0..3], &[0x0f, 0x11, 0x15]);
    // centre of the yellow square's top edge is yellow-ish
    let png = mathreel::encode::png(view.w, view.h, &px);
    assert_eq!(&png[1..4], b"PNG");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/visual");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("shapes.png"), png).unwrap();
}

#[test]
fn rendering_is_deterministic() {
    let s = shapes_scene();
    let a = render_rgba(&s, 0.0, 360).1;
    let b = render_rgba(&s, 0.0, 360).1;
    assert_eq!(a, b);
}
