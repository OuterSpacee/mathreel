use mathreel::api;
use mathreel::color::ThemeKind;
use mathreel::lang::{compile, Options};
use mathreel::scene::Aspect;

fn opts() -> Options {
    Options::default()
}

fn err(src: &str) -> mathreel::lang::ScriptError {
    match compile(src, &opts()) {
        Ok(_) => panic!("expected an error for:\n{src}"),
        Err(e) => e,
    }
}

#[test]
fn every_example_compiles_and_lints_clean() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut n = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("reel") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        let scene = compile(&src, &opts()).unwrap_or_else(|e| panic!("{}: {}", path.display(), e.report(&src)));
        assert!(scene.duration > 1.0, "{} is too short", path.display());
        let issues = api::lint(&scene);
        let bad: Vec<String> = issues.iter().filter(|i| i.level != "info").map(|i| i.text()).collect();
        assert!(bad.is_empty(), "{}: {:?}", path.display(), bad);
        n += 1;
    }
    assert!(n >= 10, "expected at least 10 examples, found {n}");
}

#[test]
fn every_glyph_the_examples_draw_is_in_the_math_font() {
    use mathreel::font::{font, FontId};
    use mathreel::tex::{layout, parse};
    let math = font(FontId::Math);
    let math_key = (FontId::Math as u64 + 1) << 32;
    // A glyph is missing if the font has no glyph for the character, maps it to .notdef
    // (drawn as a box) or has a glyph without an outline (drawn as nothing).
    let check = |what: &str, src: &str| {
        for display in [true, false] {
            let nodes = parse::parse(src).unwrap_or_else(|e| panic!("{what}: {src:?}: {e}"));
            let lay = layout::layout(&nodes, display).unwrap_or_else(|e| panic!("{what}: {src:?}: {e}"));
            for it in &lay.items {
                if let layout::ItemKind::Glyph { gid, .. } = it.kind {
                    assert!(gid != 0 && !math.outline(gid).is_empty(), "{what}: glyph {gid} of {src:?} has no outline in the math font");
                }
            }
        }
    };
    // number() redraws its value every frame, so check every character it can print
    check("number()", "-0123456789.");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("reel") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let scene = compile(&std::fs::read_to_string(&path).unwrap(), &opts()).unwrap();
        for (id, obj) in scene.objects.iter().enumerate() {
            if let (Some(src), "tex" | "number") = (&obj.text, obj.kind.as_str()) {
                check(&name, src);
            }
            // labels drawn by axes, braces and other objects
            for k in 0..=4 {
                for part in scene.parts_at(id, scene.duration * k as f64 / 4.0) {
                    if part.key & !0xffff_ffff == math_key {
                        assert!(part.key & 0xffff_ffff != 0, "{name}: object '{}' draws .notdef", obj.name);
                    }
                }
            }
        }
    }
}

#[test]
fn unknown_function_names_it_with_position_and_suggestion() {
    let e = err("c = circle(1)\nshow(c)\nplay(fadein(c))");
    assert_eq!((e.line, e.col), (3, 6));
    assert!(e.msg.contains("unknown function 'fadein'"), "{}", e.msg);
    assert_eq!(e.hint.as_deref(), Some("did you mean 'fade_in'?"));
}

#[test]
fn unknown_option_suggests_the_right_one() {
    let e = err("c = circle(1, colr=red)");
    assert!(e.msg.contains("circle() has no option 'colr'"), "{}", e.msg);
    assert_eq!(e.hint.as_deref(), Some("did you mean 'color'?"));
}

#[test]
fn tex_errors_name_the_command_and_position() {
    let e = err("t = tex(\"a + \\fracc{1}{2}\")");
    assert_eq!(e.line, 1);
    assert!(e.msg.contains("\\fracc") && e.msg.contains("character 5"), "{}", e.msg);
    assert!(e.hint.unwrap().contains("\\frac"));
}

#[test]
fn syntax_error_reports_line_and_column() {
    let e = err("x = 1\ny = (2, 3\nz = 4");
    assert_eq!(e.line, 3);
    let r = e.report("x = 1\ny = (2, 3\nz = 4");
    assert!(r.contains("^"), "{r}");
}

#[test]
fn runaway_loops_stop_with_a_clear_error() {
    let e = err("s = 0\nfor i in 0..100000 { for j in 0..100000 { s = s + 1 } }");
    assert!(e.msg.contains("too long"), "{}", e.msg);
}

#[test]
fn recursion_depth_is_limited() {
    let e = err("fn f(n) { return f(n + 1) }\nx = f(0)");
    assert!(e.msg.contains("too deeply"), "{}", e.msg);
}

#[test]
fn timeline_sequences_and_parallel_blocks() {
    let s = compile(
        "c = circle(1)\nd = square(1)\ncreate(c, duration=2)\npar {\n fade_in(d, duration=1)\n seq { wait(0.5); rotate(c, 90, duration=2) }\n}\nwait(1)",
        &opts(),
    )
    .unwrap();
    assert!((s.duration - 5.5).abs() < 1e-9, "duration {}", s.duration);
    // play() with lag staggers its animations
    let s = compile("a = dot((0,0))\nb = dot((1,0))\nplay(fade_in(a), fade_in(b), lag=0.5, duration=1)", &opts()).unwrap();
    assert!((s.duration - 1.5).abs() < 1e-9, "duration {}", s.duration);
}

#[test]
fn objects_are_hidden_until_shown() {
    let s = compile("c = circle(1)\nwait(1)\nfade_in(c)\nwait(1)", &opts()).unwrap();
    assert!(!s.is_visible(0, 0.5));
    assert!(s.is_visible(0, 1.5));
}

#[test]
fn trackers_drive_dependent_objects() {
    let s = compile("k = value(0)\nd = dot((k, 0))\nshow(d)\nset(k, 4, duration=2, ease=\"linear\")", &opts()).unwrap();
    let x = |t: f64| s.bbox_at(0, t).center().x;
    assert!(x(0.0).abs() < 1e-6);
    assert!((x(1.0) - 2.0).abs() < 1e-6);
    assert!((x(2.0) - 4.0).abs() < 1e-6);
}

#[test]
fn groups_follow_trackers() {
    // bar_chart children: bar 0, bar 1, the axis, then the group itself
    let s = compile(
        "k = value(1)\nc = bar_chart([k, 2], max=4, numbers=true, at=(1, 0.5))\nshow(c)\nset(k, 3, duration=2, ease=\"linear\")\nplay(indicate(c[0]))",
        &opts(),
    )
    .unwrap();
    let bar = |t: f64| s.bbox_at(0, t);
    // bar height (plus its number, whose glyph height varies a little) grows with the
    // tracker: 1/4, then 3/4 of the 5-unit chart
    let grow = bar(2.0).height() - bar(0.0).height();
    assert!((grow - 2.5).abs() < 0.02, "grew by {grow}");
    // placement made at build time is kept: the baseline does not move
    assert!((bar(2.0).min.y - bar(0.0).min.y).abs() < 1e-9);
    assert!((bar(0.0).center().x - bar(2.0).center().x).abs() < 1e-9);
    // the other bar and the axis stay where they were
    assert_eq!(s.bbox_at(1, 0.0), s.bbox_at(1, 2.0));
    assert_eq!(s.bbox_at(2, 0.0), s.bbox_at(2, 2.0));
    // the chart was centred on (1, 0.5) when it was made
    let g = s.bbox_at(3, 0.0).center();
    assert!((g.x - 1.0).abs() < 1e-6 && (g.y - 0.5).abs() < 1e-6, "{g:?}");

    // a group built by a user function from a tracker, then arranged
    let s = compile("fn pair(r) { return group(circle(r), square(1)) }\nk = value(0.5)\ng = pair(k)\nshow(g)\nset(k, 1.5, duration=1)", &opts()).unwrap();
    let w = |t: f64| s.bbox_at(0, t).width();
    assert!((w(0.0) - 1.0).abs() < 0.05 && (w(1.0) - 3.0).abs() < 0.05, "{} {}", w(0.0), w(1.0));
}

#[test]
fn apply_matrix_keeps_arrow_heads_in_shape() {
    let s = compile("v = vector((0, 2), width=6)\nshow(v)\napply_matrix(v, [[1, 1], [0, 1]], duration=1)\nwait(0.5)", &opts()).unwrap();
    // points of the head (tip, corner, notch, corner) and the shaft's end, in scene units
    let parts = |t: f64| {
        let f = s.frame(t);
        let pts = |i: &mathreel::scene::Item| -> Vec<mathreel::geom::P> { i.path.subs[0].pts.iter().map(|q| i.xf.apply(*q)).collect() };
        let head = f.items.iter().find(|i| i.style.has_fill()).map(pts).unwrap();
        let shaft = f.items.iter().find(|i| !i.style.has_fill()).map(pts).unwrap();
        (head, *shaft.last().unwrap())
    };
    let (h0, _) = parts(0.0);
    let (h1, shaft_end) = parts(1.2);
    let tip = h1[0];
    // the end point moves with the matrix: (0, 2) -> (2, 2)
    assert!((tip.x - 2.0).abs() < 1e-9 && (tip.y - 2.0).abs() < 1e-9, "{tip:?}");
    // the head is symmetric and as long as before (a shear has determinant 1)
    let (c1, notch, c2) = (h1[3], h1[6], h1[9]);
    assert!((tip.dist(c1) - tip.dist(c2)).abs() < 1e-9);
    assert!((tip.dist(c1) - h0[0].dist(h0[3])).abs() < 1e-9);
    assert!((tip.dist(notch) - h0[0].dist(h0[6])).abs() < 1e-9);
    // it points along the new direction and the shaft ends under it
    let dir = (tip - notch).norm();
    assert!((dir.x - dir.y).abs() < 1e-9 && dir.x > 0.0);
    assert!(tip.dist(shaft_end) < tip.dist(notch));
}

#[test]
fn labels_follow_moving_objects() {
    let s = compile("c = circle(0.5)\nl = tex(\"A\", above=c)\nshow(c)\nshow(l)\nmove(c, by=(3, 0), duration=1)", &opts()).unwrap();
    let lx = |t: f64| s.bbox_at(1, t).center().x;
    assert!(lx(0.0).abs() < 1e-6);
    assert!((lx(1.0) - 3.0).abs() < 1e-6);
}

#[test]
fn functions_loops_and_lists() {
    let s = compile(
        "fn sq(x) = x * x\nfn sum_to(n) {\n  t = 0\n  for i in 1..n + 1 { t = t + sq(i) }\n  return t\n}\nv = sum_to(3)\nif v == 14 { d = dot((v, 0)) } else { d = dot((0, 0)) }\nshow(d)",
        &opts(),
    )
    .unwrap();
    assert!((s.bbox_at(0, 0.0).center().x - 14.0).abs() < 1e-9);
}

#[test]
fn morph_matches_glyphs_by_identity() {
    let s = compile("a = tex(\"x + 1\")\nb = tex(\"1 + x\", at=(0, -2))\nshow(a)\nmorph(a, b, duration=1)", &opts()).unwrap();
    assert!(s.morphs[0].keyed);
    let mid = s.frame(0.5);
    // every glyph of both formulas matches, so nothing is fading
    assert!(mid.items.iter().all(|i| i.style.fill_opacity > 0.99));
}

#[test]
fn rendering_is_deterministic() {
    let src = "t = tex(\"\\sum_{k=1}^n k = \\frac{n(n+1)}{2}\")\nc = circle(1.5, color=teal, fill=[blue, purple], at=(-4, 0))\nwrite(t)\nplay(create(c), rotate(c, 120))\nwait(0.2)";
    let a = compile(src, &opts()).unwrap();
    let b = compile(src, &opts()).unwrap();
    let ga = api::gif(&a, 120, &mut |_, _| {});
    let gb = api::gif(&b, 120, &mut |_, _| {});
    assert_eq!(ga, gb);
    assert_eq!(api::png_at(&a, 0.7, 240), api::png_at(&b, 0.7, 240));
    assert_eq!(api::svg(&a, 10.0), api::svg(&b, 10.0));
}

#[test]
fn themes_and_aspects() {
    let light = Options { theme: Some(ThemeKind::Light), aspect: Some(Aspect::Tall), fps: Some(24.0) };
    let s = compile("show(circle(1))", &light).unwrap();
    assert_eq!(s.bg.to_hex(), "#fbfaf6");
    assert_eq!(s.aspect.pixels(1080), (1080, 1920));
    assert_eq!(s.fps, 24.0);
    // the script header is overridden by command-line options but used otherwise
    let s = compile("scene(aspect=\"1:1\", theme=\"light\")\nshow(circle(1))", &opts()).unwrap();
    assert_eq!(s.aspect, Aspect::Square);
    assert_eq!(s.theme.kind, ThemeKind::Light);
    let e = err("show(circle(1))\nscene(aspect=\"1:1\")");
    assert!(e.msg.contains("must come before"), "{}", e.msg);
}

#[test]
fn outputs_have_the_right_containers() {
    let s = compile("c = circle(1)\ncreate(c, duration=0.5)", &opts()).unwrap();
    let gif = api::gif(&s, 64, &mut |_, _| {});
    assert_eq!(&gif[..6], b"GIF89a");
    let apng = api::apng(&s, 64, &mut |_, _| {});
    assert_eq!(&apng[1..4], b"PNG");
    assert!(apng.windows(4).any(|w| w == b"acTL"), "APNG needs an acTL chunk");
    let svg = api::svg(&s, 10.0);
    assert!(svg.starts_with("<svg") && svg.contains("@keyframes") && svg.ends_with("</svg>"));
    let html = api::html(&s, 10.0, "t");
    assert!(html.contains("<script>") && html.contains("data-s="));
    let sheet = api::contact_sheet(&s, 64, 4, 6);
    assert_eq!(&sheet[1..4], b"PNG");
}

#[test]
fn inspect_reports_visible_objects() {
    let s = compile("c = circle(1, at=(2, 0))\nt = text(\"hi\")\nshow(c)\nwait(1)", &opts()).unwrap();
    let j = api::inspect(&s, 0.5);
    let txt = j.to_string();
    assert!(txt.contains("\"name\":\"c\"") && txt.contains("\"center\":[2,0]"), "{txt}");
    assert!(!txt.contains("\"name\":\"t\""), "hidden text must not be listed: {txt}");
}

#[test]
fn lint_finds_layout_problems() {
    let s = compile("a = text(\"overlapping\", at=(0, 0))\nb = text(\"labels\", at=(0.1, 0))\nc = circle(1, at=(7, 0))\nd = text(\"tiny\", size=12, at=(0, -3))\nshow(a)\nshow(b)\nshow(c)\nshow(d)\nwait(2)", &opts()).unwrap();
    let codes: Vec<&str> = api::lint(&s).iter().map(|i| i.code).collect();
    assert!(codes.contains(&"overlap"), "{codes:?}");
    assert!(codes.contains(&"off-frame"), "{codes:?}");
    assert!(codes.contains(&"small-text"), "{codes:?}");
}

#[test]
fn spec_is_short() {
    // a rough upper bound: 600 tokens is about 2,400 characters of English
    assert!(mathreel::SPEC.len() < 3200, "spec is {} bytes", mathreel::SPEC.len());
}
