use mathreel::color::{Theme, ThemeKind};
use mathreel::geom::*;
use mathreel::render::render_rgba;
use mathreel::scene::*;

fn add(s: &mut Scene, mut parts: Vec<Part>, at: P) {
    let b = parts_bbox(&parts);
    translate_parts(&mut parts, at - b.center());
    let pivot = at;
    let id = s.add_object(Object {
        name: "m".into(),
        kind: "tex".into(),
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
    });
    s.add_seg(Target::Obj(id), Prop::Vis, 0.0, 0.0, mathreel::ease::Ease::Linear, Op::To(V::Vis(Vis::Shown)));
}

fn sheet(name: &str, formulas: &[&str], cols: usize) {
    let theme = Theme::new(ThemeKind::Dark);
    let mut s = Scene::new(theme.clone(), Aspect::Wide);
    let rows = formulas.len().div_ceil(cols);
    let (fw, fh) = s.frame_units();
    for (i, f) in formulas.iter().enumerate() {
        let (r, c) = (i / cols, i % cols);
        let x = -fw / 2.0 + fw * (c as f64 + 0.5) / cols as f64;
        let y = fh / 2.0 - fh * (r as f64 + 0.5) / rows as f64;
        let (parts, _) =
            mathreel::tex::typeset(f, true, 48.0 / 135.0, theme.fg, &|n| mathreel::color::named_color(n, &theme)).unwrap_or_else(|e| panic!("{f}: {e}"));
        add(&mut s, parts, p(x, y));
    }
    s.prepare();
    let (view, px) = render_rgba(&s, 0.0, 1080);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/visual");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), mathreel::encode::png(view.w, view.h, &px)).unwrap();
}

#[test]
fn math_sheet() {
    sheet(
        "math1.png",
        &[
            r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}",
            r"\sum_{k=1}^{n} k = \frac{n(n+1)}{2}",
            r"\int_0^{\infty} e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}",
            r"e^{i\pi} + 1 = 0",
            r"f'(x) = \lim_{h \to 0} \frac{f(x+h) - f(x)}{h}",
            r"\left( \sum_{i=1}^{n} a_i b_i \right)^2 \le \sum a_i^2 \sum b_i^2",
            r"A = \begin{pmatrix} a & b \\ c & d \end{pmatrix}",
            r"|x| = \begin{cases} x & x \ge 0 \\ -x & x < 0 \end{cases}",
            r"\nabla \cdot \vec{E} = \frac{\rho}{\varepsilon_0}",
            r"\sqrt[3]{x^3 + y^3} \ne x + y",
            r"\hat{x}\,\bar{y}\,\tilde{z}\,\dot{a}\,\ddot{b}\,\widehat{xyz}",
            r"\mathbb{R}^n,\ \mathcal{L},\ \mathfrak{g},\ \mathbf{v}",
        ],
        3,
    );
    sheet(
        "math2.png",
        &[
            r"\begin{aligned} (a+b)^2 &= (a+b)(a+b) \\ &= a^2 + 2ab + b^2 \end{aligned}",
            r"\underbrace{1 + 2 + \cdots + n}_{n \text{ terms}}",
            r"\overbrace{a + b}^{\text{sum}} = c",
            r"\binom{n}{k} = \frac{n!}{k!\,(n-k)!}",
            r"\det\begin{vmatrix} 1 & 2 \\ 3 & 4 \end{vmatrix} = -2",
            r"\left[ \frac{\partial^2 u}{\partial x^2} \right] \quad \left\{ x \mid x > 0 \right\}",
            r"\prod_{p} \frac{1}{1 - p^{-s}} = \zeta(s)",
            r"\oint_C \mathbf{F} \cdot d\mathbf{r} = \iint_S (\nabla \times \mathbf{F}) \cdot d\mathbf{S}",
            r"a \xrightarrow{f} b \Rightarrow \overline{AB} \perp \overrightarrow{CD}",
            r"\textcolor{blue}{a^2} + \textcolor{red}{b^2} = \textcolor{yellow}{c^2}",
            r"\Big( \big( x \big) \Big) \quad \bigg\{ \Bigg[",
            r"\boxed{E = mc^2} \quad \alpha\beta\gamma\delta\theta\lambda\omega\Omega",
        ],
        3,
    );
}
