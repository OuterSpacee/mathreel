//! TeX-style math layout driven by the OpenType MATH table.
//!
//! The algorithms follow the TeXbook (Appendix G) as adapted to OpenType math fonts:
//! atom classes and inter-atom spacing, script styles, fraction/radical/limit placement
//! from MATH constants, and size variants or glyph assemblies for growing delimiters.
//! Units are ems of the base font size; y points up, the baseline is y = 0.

use super::parse::{ArrayKind, FontStyle, MStyle, Node, TexError};
use super::symbols::Class;
use crate::font::{font, FontId};
use ttf_parser::GlyphId;

#[derive(Clone, Debug, PartialEq)]
pub enum ItemKind {
    Glyph {
        gid: u16,
        size: f64,
    },
    Rule {
        w: f64,
        h: f64,
    },
    /// A straight stroke from (x, y) to (x + dx, y + dy), `t` thick.
    Line {
        dx: f64,
        dy: f64,
        t: f64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct MathItem {
    pub kind: ItemKind,
    pub x: f64,
    pub y: f64,
    pub color: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct MBox {
    pub w: f64,
    pub h: f64,
    pub d: f64,
    pub items: Vec<MathItem>,
    /// Italic correction of a single-glyph box.
    ic: f64,
    /// Top accent attachment (x) for single-glyph boxes.
    accent_x: Option<f64>,
    is_char: bool,
    is_large_op: bool,
}

impl MBox {
    fn empty() -> MBox {
        MBox::default()
    }
    fn shift(&mut self, dx: f64, dy: f64) {
        for it in &mut self.items {
            it.x += dx;
            it.y += dy;
        }
    }
    fn push_box(&mut self, mut b: MBox, dx: f64, dy: f64) {
        b.shift(dx, dy);
        self.items.extend(b.items);
    }
    fn rule(w: f64, h: f64, x: f64, y: f64, color: &Option<String>) -> MathItem {
        MathItem { kind: ItemKind::Rule { w, h }, x, y, color: color.clone() }
    }
}

/// MATH table constants in em.
struct Consts {
    script_scale: f64,
    script_script_scale: f64,
    axis: f64,
    accent_base_height: f64,
    sub_shift_down: f64,
    sub_top_max: f64,
    sub_baseline_drop_min: f64,
    sup_shift_up: f64,
    sup_shift_up_cramped: f64,
    sup_bottom_min: f64,
    sup_baseline_drop_max: f64,
    sub_sup_gap_min: f64,
    sup_bottom_max_with_sub: f64,
    space_after_script: f64,
    upper_limit_gap_min: f64,
    upper_limit_rise_min: f64,
    lower_limit_gap_min: f64,
    lower_limit_drop_min: f64,
    stack_top_shift_up: f64,
    stack_top_display_shift_up: f64,
    stack_bottom_shift_down: f64,
    stack_bottom_display_shift_down: f64,
    stack_gap_min: f64,
    stack_display_gap_min: f64,
    frac_num_shift_up: f64,
    frac_num_display_shift_up: f64,
    frac_den_shift_down: f64,
    frac_den_display_shift_down: f64,
    frac_num_gap_min: f64,
    frac_num_display_gap_min: f64,
    frac_rule: f64,
    frac_den_gap_min: f64,
    frac_den_display_gap_min: f64,
    overbar_gap: f64,
    overbar_rule: f64,
    overbar_extra: f64,
    underbar_gap: f64,
    underbar_rule: f64,
    underbar_extra: f64,
    radical_gap: f64,
    radical_display_gap: f64,
    radical_rule: f64,
    radical_extra: f64,
    radical_kern_before: f64,
    radical_kern_after: f64,
    radical_degree_raise: f64,
    display_op_min_height: f64,
    delimited_sub_formula_min_height: f64,
    min_connector_overlap: f64,
}

/// TeX's text-style fraction shifts as a share of the display-style ones (Computer
/// Modern: num2 / num1 = 0.394 / 0.677, denom2 / denom1 = 0.345 / 0.686).
const TEXT_FRAC_NUM_RATIO: f64 = 0.582;
const TEXT_FRAC_DEN_RATIO: f64 = 0.503;

/// Least clear space between a base and the accent above it, in em. Some math fonts
/// set accents almost on top of lowercase letters, which merges the two at video sizes.
const ACCENT_GAP_MIN: f64 = 0.1;

fn consts() -> &'static Consts {
    static C: std::sync::OnceLock<Consts> = std::sync::OnceLock::new();
    C.get_or_init(|| {
        let f = font(FontId::Math);
        let math = f.face.tables().math.expect("math font has a MATH table");
        let c = math.constants.expect("MATH constants");
        let u = f.upem;
        let v = |x: ttf_parser::math::MathValue| x.value as f64 / u;
        // Text-style fraction shifts are capped at TeX's proportions of the display-style
        // ones (num2/num1 and denom2/denom1 of Computer Modern). STIX Two Math asks for
        // nearly display-sized shifts in text style, which pulls inline and nested
        // fractions far apart; the gap minimums below still keep both parts clear of the bar.
        let num_display = v(c.fraction_numerator_display_style_shift_up());
        let den_display = v(c.fraction_denominator_display_style_shift_down());
        Consts {
            script_scale: c.script_percent_scale_down() as f64 / 100.0,
            script_script_scale: c.script_script_percent_scale_down() as f64 / 100.0,
            axis: v(c.axis_height()),
            accent_base_height: v(c.accent_base_height()),
            sub_shift_down: v(c.subscript_shift_down()),
            sub_top_max: v(c.subscript_top_max()),
            sub_baseline_drop_min: v(c.subscript_baseline_drop_min()),
            sup_shift_up: v(c.superscript_shift_up()),
            sup_shift_up_cramped: v(c.superscript_shift_up_cramped()),
            sup_bottom_min: v(c.superscript_bottom_min()),
            sup_baseline_drop_max: v(c.superscript_baseline_drop_max()),
            sub_sup_gap_min: v(c.sub_superscript_gap_min()),
            sup_bottom_max_with_sub: v(c.superscript_bottom_max_with_subscript()),
            space_after_script: v(c.space_after_script()),
            upper_limit_gap_min: v(c.upper_limit_gap_min()),
            upper_limit_rise_min: v(c.upper_limit_baseline_rise_min()),
            lower_limit_gap_min: v(c.lower_limit_gap_min()),
            lower_limit_drop_min: v(c.lower_limit_baseline_drop_min()),
            stack_top_shift_up: v(c.stack_top_shift_up()),
            stack_top_display_shift_up: v(c.stack_top_display_style_shift_up()),
            stack_bottom_shift_down: v(c.stack_bottom_shift_down()),
            stack_bottom_display_shift_down: v(c.stack_bottom_display_style_shift_down()),
            stack_gap_min: v(c.stack_gap_min()),
            stack_display_gap_min: v(c.stack_display_style_gap_min()),
            frac_num_shift_up: v(c.fraction_numerator_shift_up()).min(TEXT_FRAC_NUM_RATIO * num_display),
            frac_num_display_shift_up: num_display,
            frac_den_shift_down: v(c.fraction_denominator_shift_down()).min(TEXT_FRAC_DEN_RATIO * den_display),
            frac_den_display_shift_down: den_display,
            frac_num_gap_min: v(c.fraction_numerator_gap_min()),
            frac_num_display_gap_min: v(c.fraction_num_display_style_gap_min()),
            frac_rule: v(c.fraction_rule_thickness()),
            frac_den_gap_min: v(c.fraction_denominator_gap_min()),
            frac_den_display_gap_min: v(c.fraction_denom_display_style_gap_min()),
            overbar_gap: v(c.overbar_vertical_gap()),
            overbar_rule: v(c.overbar_rule_thickness()),
            overbar_extra: v(c.overbar_extra_ascender()),
            underbar_gap: v(c.underbar_vertical_gap()),
            underbar_rule: v(c.underbar_rule_thickness()),
            underbar_extra: v(c.underbar_extra_descender()),
            radical_gap: v(c.radical_vertical_gap()),
            radical_display_gap: v(c.radical_display_style_vertical_gap()),
            radical_rule: v(c.radical_rule_thickness()),
            radical_extra: v(c.radical_extra_ascender()),
            radical_kern_before: v(c.radical_kern_before_degree()),
            radical_kern_after: v(c.radical_kern_after_degree()),
            radical_degree_raise: c.radical_degree_bottom_raise_percent() as f64 / 100.0,
            display_op_min_height: c.display_operator_min_height() as f64 / u,
            delimited_sub_formula_min_height: c.delimited_sub_formula_min_height() as f64 / u,
            min_connector_overlap: math.variants.map(|v| v.min_connector_overlap as f64 / u).unwrap_or(0.0),
        }
    })
}

#[derive(Clone, Debug)]
struct Ctx {
    style: MStyle,
    cramped: bool,
    color: Option<String>,
    /// Target size for \middle delimiters inside \left...\right.
    middle: Option<(f64, f64)>,
}

impl Ctx {
    fn scale(&self) -> f64 {
        let c = consts();
        match self.style {
            MStyle::Display | MStyle::Text => 1.0,
            MStyle::Script => c.script_scale,
            MStyle::ScriptScript => c.script_script_scale,
        }
    }
    fn is_script(&self) -> bool {
        self.style >= MStyle::Script
    }
    fn with(&self, style: MStyle, cramped: bool) -> Ctx {
        Ctx { style, cramped, ..self.clone() }
    }
    fn sup(&self) -> Ctx {
        let s = match self.style {
            MStyle::Display | MStyle::Text => MStyle::Script,
            _ => MStyle::ScriptScript,
        };
        self.with(s, self.cramped)
    }
    fn sub(&self) -> Ctx {
        self.with(self.sup().style, true)
    }
    fn num(&self) -> Ctx {
        let s = match self.style {
            MStyle::Display => MStyle::Text,
            MStyle::Text => MStyle::Script,
            _ => MStyle::ScriptScript,
        };
        self.with(s, self.cramped)
    }
    fn den(&self) -> Ctx {
        self.with(self.num().style, true)
    }
    fn cramp(&self) -> Ctx {
        self.with(self.style, true)
    }
}

type R<T> = Result<T, TexError>;

fn terr<T>(msg: String) -> R<T> {
    Err(TexError { msg, pos: 0, hint: None })
}

// ---------------------------------------------------------------------------------------
// Character mapping
// ---------------------------------------------------------------------------------------

fn styled_char(c: char, style: FontStyle) -> char {
    let off = |base: u32, k: u32| char::from_u32(base + k).unwrap_or(c);
    let is_upper = c.is_ascii_uppercase();
    let is_lower = c.is_ascii_lowercase();
    let is_digit = c.is_ascii_digit();
    let k_up = (c as u32).wrapping_sub('A' as u32);
    let k_lo = (c as u32).wrapping_sub('a' as u32);
    let k_dg = (c as u32).wrapping_sub('0' as u32);
    match style {
        FontStyle::Default | FontStyle::Italic => {
            if is_upper {
                return off(0x1D434, k_up);
            }
            if is_lower {
                return if c == 'h' { '\u{210E}' } else { off(0x1D44E, k_lo) };
            }
            let cu = c as u32;
            if (0x3B1..=0x3C9).contains(&cu) {
                return off(0x1D6FC, cu - 0x3B1);
            }
            match c {
                'ϵ' => '\u{1D716}',
                'ϑ' => '\u{1D717}',
                'ϰ' => '\u{1D718}',
                'ϕ' => '\u{1D719}',
                'ϱ' => '\u{1D71A}',
                'ϖ' => '\u{1D71B}',
                'ı' => '\u{1D6A4}',
                '∂' => '\u{1D715}',
                'ȷ' => '\u{1D6A5}',
                _ => c,
            }
        }
        FontStyle::Roman | FontStyle::Sans => c,
        FontStyle::Bold => {
            if is_upper {
                off(0x1D400, k_up)
            } else if is_lower {
                off(0x1D41A, k_lo)
            } else if is_digit {
                off(0x1D7CE, k_dg)
            } else {
                let cu = c as u32;
                if (0x391..=0x3A9).contains(&cu) {
                    off(0x1D6A8, cu - 0x391)
                } else if (0x3B1..=0x3C9).contains(&cu) {
                    off(0x1D6C2, cu - 0x3B1)
                } else {
                    c
                }
            }
        }
        FontStyle::Blackboard => {
            if is_upper {
                match c {
                    'C' => 'ℂ',
                    'H' => 'ℍ',
                    'N' => 'ℕ',
                    'P' => 'ℙ',
                    'Q' => 'ℚ',
                    'R' => 'ℝ',
                    'Z' => 'ℤ',
                    _ => off(0x1D538, k_up),
                }
            } else if is_lower {
                off(0x1D552, k_lo)
            } else if is_digit {
                off(0x1D7D8, k_dg)
            } else {
                c
            }
        }
        FontStyle::Calligraphic => {
            if is_upper {
                match c {
                    'B' => 'ℬ',
                    'E' => 'ℰ',
                    'F' => 'ℱ',
                    'H' => 'ℋ',
                    'I' => 'ℐ',
                    'L' => 'ℒ',
                    'M' => 'ℳ',
                    'R' => 'ℛ',
                    _ => off(0x1D49C, k_up),
                }
            } else if is_lower {
                match c {
                    'e' => 'ℯ',
                    'g' => 'ℊ',
                    'o' => 'ℴ',
                    _ => off(0x1D4B6, k_lo),
                }
            } else {
                c
            }
        }
        FontStyle::Fraktur => {
            if is_upper {
                match c {
                    'C' => 'ℭ',
                    'H' => 'ℌ',
                    'I' => 'ℑ',
                    'R' => 'ℜ',
                    'Z' => 'ℨ',
                    _ => off(0x1D504, k_up),
                }
            } else if is_lower {
                off(0x1D51E, k_lo)
            } else {
                c
            }
        }
    }
}

fn gid_for(c: char) -> R<u16> {
    match font(FontId::Math).glyph(c) {
        Some(g) => Ok(g),
        None => terr(format!("the character '{c}' (U+{:04X}) is not available in the math font", c as u32)),
    }
}

/// A single glyph as a box (scale = em size relative to the base size).
fn glyph_box(gid: u16, scale: f64, ctx: &Ctx) -> MBox {
    let f = font(FontId::Math);
    let (_, ymin, _, ymax) = f.bounds(gid);
    let adv = f.advance(gid);
    let math = f.face.tables().math;
    let gi = math.and_then(|m| m.glyph_info);
    let ic = gi.and_then(|g| g.italic_corrections).and_then(|ic| ic.get(GlyphId(gid))).map(|v| v.value as f64 / f.upem).unwrap_or(0.0);
    let ax = gi.and_then(|g| g.top_accent_attachments).and_then(|t| t.get(GlyphId(gid))).map(|v| v.value as f64 / f.upem * scale);
    MBox {
        w: adv * scale,
        h: ymax.max(0.0) * scale,
        d: (-ymin).max(0.0) * scale,
        items: vec![MathItem { kind: ItemKind::Glyph { gid, size: scale }, x: 0.0, y: 0.0, color: ctx.color.clone() }],
        ic: ic * scale,
        accent_x: ax,
        is_char: true,
        is_large_op: false,
    }
}

fn char_box(c: char, style: FontStyle, ctx: &Ctx) -> R<MBox> {
    let sc = styled_char(c, style);
    let gid = gid_for(sc)?;
    Ok(glyph_box(gid, ctx.scale(), ctx))
}

// ---------------------------------------------------------------------------------------
// Stretchy glyphs
// ---------------------------------------------------------------------------------------

/// Build a glyph (variant or assembly) at least `target` long (em at current scale).
fn stretch(c: char, target: f64, vertical: bool, ctx: &Ctx) -> R<MBox> {
    let f = font(FontId::Math);
    let base = gid_for(c)?;
    let scale = ctx.scale();
    let Some(variants) = f.face.tables().math.and_then(|m| m.variants) else {
        return Ok(glyph_box(base, scale, ctx));
    };
    let cons = if vertical { variants.vertical_constructions } else { variants.horizontal_constructions };
    let Some(con) = cons.get(GlyphId(base)) else {
        return Ok(glyph_box(base, scale, ctx));
    };
    let mut last = base;
    for v in con.variants {
        last = v.variant_glyph.0;
        if v.advance_measurement as f64 / f.upem * scale >= target {
            return Ok(glyph_box(last, scale, ctx));
        }
    }
    let Some(asm) = con.assembly else {
        return Ok(glyph_box(last, scale, ctx));
    };
    let parts: Vec<ttf_parser::math::GlyphPart> = asm.parts.into_iter().collect();
    if parts.is_empty() {
        return Ok(glyph_box(last, scale, ctx));
    }
    let min_ov = consts().min_connector_overlap * scale;
    let u = f.upem;
    // choose the number of extender repetitions
    let mut reps = 0;
    let build = |reps: usize| -> Vec<ttf_parser::math::GlyphPart> {
        let mut out = Vec::new();
        for p in &parts {
            if p.part_flags.extender() {
                for _ in 0..reps {
                    out.push(*p);
                }
            } else {
                out.push(*p);
            }
        }
        out
    };
    let has_ext = parts.iter().any(|p| p.part_flags.extender());
    let mut seq = build(0);
    loop {
        let sum: f64 = seq.iter().map(|p| p.full_advance as f64 / u * scale).sum();
        let max_len = sum - (seq.len().saturating_sub(1)) as f64 * min_ov;
        if max_len >= target || !has_ext || reps > 200 {
            break;
        }
        reps += 1;
        seq = build(reps);
    }
    let sum: f64 = seq.iter().map(|p| p.full_advance as f64 / u * scale).sum();
    let n = seq.len();
    let mut overlap = if n > 1 { ((sum - target) / (n - 1) as f64).max(min_ov) } else { 0.0 };
    for w in seq.windows(2) {
        let allowed = (w[0].end_connector_length.min(w[1].start_connector_length)) as f64 / u * scale;
        overlap = overlap.min(allowed.max(min_ov));
    }
    let mut b = MBox::empty();
    let mut pos = 0.0;
    for (i, p) in seq.iter().enumerate() {
        let gid = p.glyph_id.0;
        let adv = p.full_advance as f64 / u * scale;
        if vertical {
            let (_, ymin, _, _) = f.bounds(gid);
            b.items.push(MathItem { kind: ItemKind::Glyph { gid, size: scale }, x: 0.0, y: pos - ymin * scale, color: ctx.color.clone() });
            b.w = b.w.max(f.advance(gid) * scale);
        } else {
            b.items.push(MathItem { kind: ItemKind::Glyph { gid, size: scale }, x: pos, y: 0.0, color: ctx.color.clone() });
            let (_, ymin, _, ymax) = f.bounds(gid);
            b.h = b.h.max(ymax * scale);
            b.d = b.d.max(-ymin * scale);
        }
        pos += adv;
        if i + 1 < n {
            pos -= overlap;
        }
    }
    if vertical {
        b.h = pos;
        b.d = 0.0;
    } else {
        b.w = pos;
    }
    b.ic = asm.italics_correction.value as f64 / u * scale;
    Ok(b)
}

/// Vertical delimiter of total size >= `target`, centred on the math axis.
fn delimiter(c: Option<char>, target: f64, ctx: &Ctx) -> R<MBox> {
    let Some(c) = c else {
        // null delimiter
        return Ok(MBox { w: 0.12 * ctx.scale(), ..MBox::empty() });
    };
    let mut b = stretch(c, target, true, ctx)?;
    let axis = consts().axis * ctx.scale();
    let shift = axis - (b.h - b.d) / 2.0;
    b.shift(0.0, shift);
    b.h += shift;
    b.d -= shift;
    b.is_char = false;
    Ok(b)
}

// ---------------------------------------------------------------------------------------
// Spacing
// ---------------------------------------------------------------------------------------

fn class_index(c: Class) -> usize {
    match c {
        Class::Ord => 0,
        Class::Op(_) => 1,
        Class::Bin => 2,
        Class::Rel => 3,
        Class::Open => 4,
        Class::Close => 5,
        Class::Punct => 6,
        Class::Inner => 7,
    }
}

/// TeX inter-atom spacing table. 0 none, 1 thin, 2 medium, 3 thick; negative values apply
/// only in display and text styles.
const SPACING: [[i8; 8]; 8] = [
    [0, 1, -2, -3, 0, 0, 0, -1],
    [1, 1, 0, -3, 0, 0, 0, -1],
    [-2, -2, 0, 0, -2, 0, 0, -2],
    [-3, -3, 0, 0, -3, 0, 0, -3],
    [0, 0, 0, 0, 0, 0, 0, 0],
    [0, 1, -2, -3, 0, 0, 0, -1],
    [-1, -1, 0, -1, -1, -1, -1, -1],
    [-1, 1, -2, -3, -1, 0, -1, -1],
];

fn space_between(a: Class, b: Class, ctx: &Ctx) -> f64 {
    let v = SPACING[class_index(a)][class_index(b)];
    if v < 0 && ctx.is_script() {
        return 0.0;
    }
    let mu = match v.abs() {
        1 => 3.0,
        2 => 4.0,
        3 => 5.0,
        _ => 0.0,
    };
    mu / 18.0 * ctx.scale()
}

// ---------------------------------------------------------------------------------------
// Lists
// ---------------------------------------------------------------------------------------

enum Atom {
    Box(Class, MBox),
    Space(f64),
}

fn hlist(nodes: &[Node], ctx: &Ctx) -> R<MBox> {
    hlist_opts(nodes, ctx, false)
}

fn hlist_opts(nodes: &[Node], ctx: &Ctx, lead_ord: bool) -> R<MBox> {
    let mut atoms: Vec<Atom> = Vec::new();
    let mut ctx = ctx.clone();
    if lead_ord {
        atoms.push(Atom::Box(Class::Ord, MBox::empty()));
    }
    collect_atoms(nodes, &mut ctx, &mut atoms)?;
    // Bin atoms become Ord where they cannot be binary (TeXbook rules 5 and 6).
    let mut prev: Option<Class> = None;
    let idx: Vec<usize> = atoms.iter().enumerate().filter(|(_, a)| matches!(a, Atom::Box(..))).map(|(i, _)| i).collect();
    for k in 0..idx.len() {
        let i = idx[k];
        let cls = if let Atom::Box(c, _) = &atoms[i] { *c } else { continue };
        let mut new_cls = cls;
        if cls == Class::Bin {
            let bad_prev = matches!(prev, None | Some(Class::Bin) | Some(Class::Op(_)) | Some(Class::Rel) | Some(Class::Open) | Some(Class::Punct));
            let next = idx.get(k + 1).and_then(|&j| if let Atom::Box(c, _) = &atoms[j] { Some(*c) } else { None });
            let bad_next = matches!(next, None | Some(Class::Rel) | Some(Class::Close) | Some(Class::Punct));
            if bad_prev || bad_next {
                new_cls = Class::Ord;
            }
        }
        if let Atom::Box(c, _) = &mut atoms[i] {
            *c = new_cls;
        }
        prev = Some(new_cls);
    }
    let mut out = MBox::empty();
    let mut x = 0.0;
    let mut last: Option<Class> = None;
    for a in atoms {
        match a {
            Atom::Space(s) => x += s,
            Atom::Box(cls, b) => {
                if let Some(l) = last {
                    x += space_between(l, cls, &ctx);
                }
                out.h = out.h.max(b.h);
                out.d = out.d.max(b.d);
                let w = b.w;
                out.push_box(b, x, 0.0);
                x += w;
                last = Some(cls);
            }
        }
    }
    out.w = x;
    Ok(out)
}

fn collect_atoms(nodes: &[Node], ctx: &mut Ctx, atoms: &mut Vec<Atom>) -> R<()> {
    for n in nodes {
        match n {
            Node::StyleChange(s) => {
                ctx.style = *s;
            }
            Node::Space(s) => atoms.push(Atom::Space(s * ctx.scale())),
            Node::Color { color, body } => {
                let saved = ctx.color.clone();
                ctx.color = Some(color.clone());
                collect_atoms(body, ctx, atoms)?;
                ctx.color = saved;
            }
            _ => {
                let (cls, b) = atom(n, ctx)?;
                atoms.push(Atom::Box(cls, b));
            }
        }
    }
    Ok(())
}

fn node_class(n: &Node) -> Class {
    match n {
        Node::Glyph { class, .. } => *class,
        Node::OpName { limits, .. } => Class::Op(*limits),
        Node::Frac { .. } | Node::LeftRight { .. } => Class::Inner,
        Node::Delim { class, .. } => *class,
        Node::Scripts { base, .. } => node_class(base),
        Node::Stack { base, .. } => node_class(base),
        Node::XArrow { .. } => Class::Rel,
        Node::Group(v) if v.len() == 1 => match node_class(&v[0]) {
            Class::Op(l) => Class::Op(l),
            _ => Class::Ord,
        },
        _ => Class::Ord,
    }
}

fn atom(n: &Node, ctx: &Ctx) -> R<(Class, MBox)> {
    let cls = node_class(n);
    let b = match n {
        Node::Glyph { c, class, style } => {
            if let Class::Op(_) = class {
                large_op(*c, ctx)?
            } else {
                let mut b = char_box(*c, *style, ctx)?;
                // italic correction becomes part of the width (TeXbook rule 17)
                b.w += b.ic;
                b
            }
        }
        Node::Scripts { base, sup, sub, limits } => {
            return scripts(base, sup.as_deref(), sub.as_deref(), *limits, ctx).map(|b| (cls, b));
        }
        _ => node_box(n, ctx)?,
    };
    Ok((cls, b))
}

fn large_op(c: char, ctx: &Ctx) -> R<MBox> {
    let mut b = if ctx.style == MStyle::Display {
        let k = consts();
        stretch(c, k.display_op_min_height, true, ctx).map(|mut b| {
            // stretch() returns assembled boxes with depth 0; normalise via bounds
            if b.items.len() == 1 {
                if let ItemKind::Glyph { gid, .. } = b.items[0].kind {
                    b = glyph_box(gid, ctx.scale(), ctx);
                }
            }
            b
        })?
    } else {
        char_box(c, FontStyle::Roman, ctx)?
    };
    // centre on the axis
    let axis = consts().axis * ctx.scale();
    let shift = axis - (b.h - b.d) / 2.0;
    b.shift(0.0, shift);
    b.h += shift;
    b.d -= shift;
    b.is_large_op = true;
    b.is_char = false;
    Ok(b)
}

fn group_box(nodes: &[Node], ctx: &Ctx) -> R<MBox> {
    if nodes.len() == 1 {
        if let Node::Glyph { c, class, style } = &nodes[0] {
            if !matches!(class, Class::Op(_)) {
                return char_box(*c, *style, ctx);
            }
        }
    }
    hlist(nodes, ctx)
}

fn node_box(n: &Node, ctx: &Ctx) -> R<MBox> {
    let k = consts();
    let s = ctx.scale();
    match n {
        Node::Glyph { .. } | Node::Scripts { .. } => atom(n, ctx).map(|x| x.1),
        Node::Group(v) => {
            if v.len() == 1 {
                return atom(&v[0], ctx).map(|x| x.1);
            }
            hlist(v, ctx)
        }
        Node::Space(w) => Ok(MBox { w: w * s, ..MBox::empty() }),
        Node::StyleChange(_) => Ok(MBox::empty()),
        Node::Color { color, body } => {
            let mut c = ctx.clone();
            c.color = Some(color.clone());
            hlist(body, &c)
        }
        Node::OpName { name, .. } => {
            let mut b = MBox::empty();
            let f = font(FontId::Math);
            let mut x = 0.0;
            for ch in name.chars() {
                let g = char_box(ch, FontStyle::Roman, ctx)?;
                b.h = b.h.max(g.h);
                b.d = b.d.max(g.d);
                let w = g.w;
                b.push_box(g, x, 0.0);
                x += w;
            }
            let _ = f;
            b.w = x;
            Ok(b)
        }
        Node::Text { s: text, style } => {
            let f = font(FontId::Math);
            let mut b = MBox::empty();
            let mut x = 0.0;
            for ch in text.chars() {
                if ch == ' ' {
                    x += 0.3333 * s;
                    continue;
                }
                let c = match style {
                    FontStyle::Bold => styled_char(ch, FontStyle::Bold),
                    FontStyle::Italic => styled_char(ch, FontStyle::Italic),
                    _ => ch,
                };
                let c = if f.glyph(c).is_some() { c } else { ch };
                let g = glyph_box(gid_for(c)?, s, ctx);
                b.h = b.h.max(g.h);
                b.d = b.d.max(g.d);
                let w = g.w;
                b.push_box(g, x, 0.0);
                x += w;
            }
            b.w = x;
            Ok(b)
        }
        Node::Frac { num, den, rule, style, delims } => fraction(num, den, *rule, *style, *delims, ctx),
        Node::Sqrt { index, body } => radical(index.as_deref(), body, ctx),
        Node::LeftRight { left, right, body } => left_right(*left, *right, body, ctx),
        Node::Delim { c, size, .. } => {
            if *size == 0 {
                let target = match ctx.middle {
                    Some((h, d)) => h + d,
                    None => 1.0 * s,
                };
                let mut b = delimiter(*c, target, ctx)?;
                if c.is_none() {
                    b.w = 0.0;
                }
                return Ok(b);
            }
            let target = [0.0, 1.2, 1.8, 2.4, 3.0][*size as usize] * s;
            delimiter(*c, target, ctx)
        }
        Node::Accent { c, stretchy, body } => accent(*c, *stretchy, body, ctx),
        Node::Overline(body) => {
            let b = node_box(body, &ctx.cramp())?;
            let t = k.overbar_rule * s;
            let gap = k.overbar_gap * s;
            let mut out = MBox { w: b.w, h: b.h + gap + t + k.overbar_extra * s, d: b.d, ..MBox::empty() };
            let (bw, bh) = (b.w, b.h);
            out.push_box(b, 0.0, 0.0);
            out.items.push(MBox::rule(bw, t, 0.0, bh + gap, &ctx.color));
            Ok(out)
        }
        Node::Underline(body) => {
            let b = node_box(body, ctx)?;
            let t = k.underbar_rule * s;
            let gap = k.underbar_gap * s;
            let mut out = MBox { w: b.w, h: b.h, d: b.d + gap + t + k.underbar_extra * s, ..MBox::empty() };
            let (bw, bd) = (b.w, b.d);
            out.push_box(b, 0.0, 0.0);
            out.items.push(MBox::rule(bw, t, 0.0, -bd - gap - t, &ctx.color));
            Ok(out)
        }
        Node::Brace { over, body } => {
            let b = node_box(body, ctx)?;
            let c = if *over { '\u{23DE}' } else { '\u{23DF}' };
            let mut br = stretch(c, b.w, false, ctx)?;
            // centre the brace over the body
            let dx = (b.w - br.w) / 2.0;
            let gap = 0.12 * s;
            // place by the ink: brace glyphs can sit well above or below their baseline
            let (_, iy0, _, iy1) = ink_bounds(&br);
            let mut out = MBox { w: b.w, ..MBox::empty() };
            if *over {
                let y = b.h + gap - iy0;
                out.h = y + iy1;
                out.d = b.d;
                br.shift(dx, y);
            } else {
                let y = -b.d - gap - iy1;
                out.h = b.h;
                out.d = -(y + iy0);
                br.shift(dx, y);
            }
            out.items.extend(br.items);
            out.push_box(b, 0.0, 0.0);
            out.is_large_op = false;
            Ok(out)
        }
        Node::Array { kind, rows, delims, cols, small, hlines } => array(*kind, rows, *delims, cols, *small, hlines, ctx),
        Node::Cancel { body, up, down } => {
            let b = hlist(body, ctx)?;
            let t = 0.045 * s;
            let ext = 0.1 * s;
            let (w, h, d) = (b.w, b.h, b.d);
            let mut out = MBox { w, h: h + ext, d: d + ext, ..MBox::empty() };
            let c = ctx.color.clone();
            out.push_box(b, 0.0, 0.0);
            if *up {
                out.items.push(MathItem { kind: ItemKind::Line { dx: w + 2.0 * ext, dy: h + d + 2.0 * ext, t }, x: -ext, y: -d - ext, color: c.clone() });
            }
            if *down {
                out.items.push(MathItem { kind: ItemKind::Line { dx: w + 2.0 * ext, dy: -(h + d + 2.0 * ext), t }, x: -ext, y: h + ext, color: c });
            }
            Ok(out)
        }
        Node::Boxed(body) => {
            let b = hlist(body, ctx)?;
            let pad = 0.3 * s;
            let t = 0.05 * s;
            let w = b.w + 2.0 * (pad + t);
            let top = b.h + pad;
            let bot = -b.d - pad;
            let mut out = MBox { w, h: top + t, d: -bot + t, ..MBox::empty() };
            let c = &ctx.color;
            out.items.push(MBox::rule(w, t, 0.0, top, c));
            out.items.push(MBox::rule(w, t, 0.0, bot - t, c));
            out.items.push(MBox::rule(t, top - bot, 0.0, bot, c));
            out.items.push(MBox::rule(t, top - bot, w - t, bot, c));
            out.push_box(b, pad + t, 0.0);
            Ok(out)
        }
        Node::Phantom { body, h, v } => {
            let b = hlist(body, ctx)?;
            Ok(MBox { w: if *h { b.w } else { 0.0 }, h: if *v { b.h } else { 0.0 }, d: if *v { b.d } else { 0.0 }, ..MBox::empty() })
        }
        Node::Stack { top, base, over } => {
            let b = node_box(base, ctx)?;
            let t = node_box(top, &ctx.sup())?;
            let gap = k.upper_limit_gap_min * s;
            let w = b.w.max(t.w);
            let mut out = MBox { w, h: b.h, d: b.d, ..MBox::empty() };
            let (tw, th, td) = (t.w, t.h, t.d);
            let bw = b.w;
            if *over {
                let y = b.h + gap + td;
                out.h = y + th;
                out.push_box(t, (w - tw) / 2.0, y);
            } else {
                let y = -b.d - gap - th;
                out.d = -y + td;
                out.push_box(t, (w - tw) / 2.0, y);
            }
            out.push_box(b, (w - bw) / 2.0, 0.0);
            Ok(out)
        }
        Node::XArrow { c, top, bottom } => {
            let tb = match top {
                Some(t) => Some(node_box(t, &ctx.sup())?),
                None => None,
            };
            let bb = match bottom {
                Some(t) => Some(node_box(t, &ctx.sub())?),
                None => None,
            };
            let content = tb.as_ref().map(|b| b.w).unwrap_or(0.0).max(bb.as_ref().map(|b| b.w).unwrap_or(0.0));
            let mut arrow = stretch(*c, content + 0.8 * s, false, ctx)?;
            let axis = k.axis * s;
            let (_, ymin, _, ymax) = arrow_bounds(&arrow);
            let shift = axis - (ymax + ymin) / 2.0;
            arrow.shift(0.0, shift);
            let w = arrow.w.max(content + 0.6 * s);
            let ah = ymax + shift;
            let ad = -(ymin + shift);
            let mut out = MBox { w, h: ah, d: ad, ..MBox::empty() };
            let aw = arrow.w;
            out.push_box(arrow, (w - aw) / 2.0, 0.0);
            if let Some(t) = tb {
                let y = ah + 0.1 * s + t.d;
                out.h = y + t.h;
                let tw = t.w;
                out.push_box(t, (w - tw) / 2.0, y);
            }
            if let Some(b) = bb {
                let y = -ad - 0.1 * s - b.h;
                out.d = -y + b.d;
                let bw = b.w;
                out.push_box(b, (w - bw) / 2.0, y);
            }
            Ok(out)
        }
    }
}

fn arrow_bounds(b: &MBox) -> (f64, f64, f64, f64) {
    let f = font(FontId::Math);
    let mut ymin = f64::INFINITY;
    let mut ymax = f64::NEG_INFINITY;
    for it in &b.items {
        if let ItemKind::Glyph { gid, size } = it.kind {
            let (_, y0, _, y1) = f.bounds(gid);
            ymin = ymin.min(it.y + y0 * size);
            ymax = ymax.max(it.y + y1 * size);
        }
    }
    if !ymin.is_finite() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    (0.0, ymin, b.w, ymax)
}

fn scripts(base: &Node, sup: Option<&Node>, sub: Option<&Node>, limits: Option<bool>, ctx: &Ctx) -> R<MBox> {
    let k = consts();
    let s = ctx.scale();
    let base_class = node_class(base);
    let is_brace = matches!(base, Node::Brace { .. });
    let use_limits = match (base_class, limits) {
        (_, Some(l)) => l,
        (Class::Op(l), None) => l && ctx.style == MStyle::Display,
        _ => false,
    } || is_brace;
    let mut b = match base {
        Node::Glyph { c, class: Class::Op(_), .. } => large_op(*c, ctx)?,
        Node::Glyph { c, style, .. } => char_box(*c, *style, ctx)?,
        Node::Group(v) => group_box(v, ctx)?,
        _ => node_box(base, ctx)?,
    };
    if use_limits {
        let sup_b = match sup {
            Some(n) => Some(node_box(n, &ctx.sup())?),
            None => None,
        };
        let sub_b = match sub {
            Some(n) => Some(node_box(n, &ctx.sub())?),
            None => None,
        };
        let w = b.w.max(sup_b.as_ref().map(|x| x.w).unwrap_or(0.0)).max(sub_b.as_ref().map(|x| x.w).unwrap_or(0.0));
        let ic = if b.is_large_op { b.ic } else { 0.0 };
        let mut out = MBox { w, h: b.h, d: b.d, ..MBox::empty() };
        if let Some(t) = sup_b {
            let y = b.h + (k.upper_limit_rise_min * s).max(k.upper_limit_gap_min * s + t.d);
            out.h = y + t.h;
            let tw = t.w;
            out.push_box(t, (w - tw) / 2.0 + ic / 2.0, y);
        }
        if let Some(t) = sub_b {
            let y = -b.d - (k.lower_limit_drop_min * s).max(k.lower_limit_gap_min * s + t.h);
            out.d = -y + t.d;
            let tw = t.w;
            out.push_box(t, (w - tw) / 2.0 - ic / 2.0, y);
        }
        let bw = b.w;
        b.is_char = false;
        out.push_box(b, (w - bw) / 2.0, 0.0);
        return Ok(out);
    }
    let is_char = b.is_char;
    let ic = b.ic;
    let large = b.is_large_op;
    let sup_ctx = ctx.sup();
    let sub_ctx = ctx.sub();
    let sup_b = match sup {
        Some(n) => Some(node_box(n, &sup_ctx)?),
        None => None,
    };
    let sub_b = match sub {
        Some(n) => Some(node_box(n, &sub_ctx)?),
        None => None,
    };
    let (base_h, base_d) = if is_char { (0.0, 0.0) } else { (b.h, b.d) };
    let mut u = 0.0;
    let mut v = 0.0;
    if let Some(t) = &sup_b {
        let shift = if ctx.cramped { k.sup_shift_up_cramped } else { k.sup_shift_up } * s;
        u = shift.max(base_h - k.sup_baseline_drop_max * s).max(k.sup_bottom_min * s + t.d);
    }
    if let Some(t) = &sub_b {
        v = (k.sub_shift_down * s).max(base_d + k.sub_baseline_drop_min * s).max(t.h - k.sub_top_max * s);
    }
    if let (Some(t), Some(bt)) = (&sup_b, &sub_b) {
        v = v.max(base_d + k.sub_baseline_drop_min * s);
        let gap = (u - t.d) - (bt.h - v);
        if gap < k.sub_sup_gap_min * s {
            v += k.sub_sup_gap_min * s - gap;
            let delta = k.sup_bottom_max_with_sub * s - (u - t.d);
            if delta > 0.0 {
                u += delta;
                v -= delta;
            }
        }
    }
    let bw = b.w;
    let mut out = MBox { w: bw, h: b.h, d: b.d, ..MBox::empty() };
    out.push_box(b, 0.0, 0.0);
    let mut w = bw;
    let space = k.space_after_script * s;
    if let Some(t) = sup_b {
        let x = if large { bw } else { bw + ic };
        out.h = out.h.max(u + t.h);
        out.d = out.d.max(t.d - u);
        w = w.max(x + t.w);
        out.push_box(t, x, u);
    }
    if let Some(t) = sub_b {
        let x = if large { bw - ic } else { bw };
        out.h = out.h.max(t.h - v);
        out.d = out.d.max(v + t.d);
        w = w.max(x + t.w);
        out.push_box(t, x, -v);
    }
    out.w = w + space;
    Ok(out)
}

fn fraction(num: &Node, den: &Node, rule: bool, style: Option<MStyle>, delims: Option<(char, char)>, ctx: &Ctx) -> R<MBox> {
    let k = consts();
    let ctx = match style {
        Some(st) => ctx.with(st, ctx.cramped),
        None => ctx.clone(),
    };
    let s = ctx.scale();
    let display = ctx.style == MStyle::Display;
    let nb = node_box(num, &ctx.num())?;
    let db = node_box(den, &ctx.den())?;
    let axis = k.axis * s;
    let (mut u, mut v);
    let mut out;
    if rule {
        let t = k.frac_rule * s;
        u = if display { k.frac_num_display_shift_up } else { k.frac_num_shift_up } * s;
        v = if display { k.frac_den_display_shift_down } else { k.frac_den_shift_down } * s;
        let gn = if display { k.frac_num_display_gap_min } else { k.frac_num_gap_min } * s;
        let gd = if display { k.frac_den_display_gap_min } else { k.frac_den_gap_min } * s;
        u = u.max(axis + t / 2.0 + gn + nb.d);
        v = v.max(db.h + gd - axis + t / 2.0);
        let pad = 0.12 * s;
        let inner = nb.w.max(db.w);
        let w = inner + 2.0 * pad;
        out = MBox { w, h: u + nb.h, d: v + db.d, ..MBox::empty() };
        out.items.push(MBox::rule(inner + pad * 0.6, t, pad * 0.7, axis - t / 2.0, &ctx.color));
        let (nw, dw) = (nb.w, db.w);
        out.push_box(nb, pad + (inner - nw) / 2.0, u);
        out.push_box(db, pad + (inner - dw) / 2.0, -v);
    } else {
        u = if display { k.stack_top_display_shift_up } else { k.stack_top_shift_up } * s;
        v = if display { k.stack_bottom_display_shift_down } else { k.stack_bottom_shift_down } * s;
        let gap_min = if display { k.stack_display_gap_min } else { k.stack_gap_min } * s;
        let gap = (u - nb.d) - (db.h - v);
        if gap < gap_min {
            u += (gap_min - gap) / 2.0;
            v += (gap_min - gap) / 2.0;
        }
        let inner = nb.w.max(db.w);
        out = MBox { w: inner, h: u + nb.h, d: v + db.d, ..MBox::empty() };
        let (nw, dw) = (nb.w, db.w);
        out.push_box(nb, (inner - nw) / 2.0, u);
        out.push_box(db, (inner - dw) / 2.0, -v);
    }
    if let Some((l, r)) = delims {
        let target = if display { k.delimited_sub_formula_min_height * s } else { (out.h + out.d) * 0.9 };
        let target = target.max(out.h + out.d);
        let lb = delimiter(Some(l), target, &ctx)?;
        let rb = delimiter(Some(r), target, &ctx)?;
        let mut wrapped = MBox { w: 0.0, h: out.h.max(lb.h), d: out.d.max(lb.d), ..MBox::empty() };
        let lw = lb.w;
        let ow = out.w;
        wrapped.push_box(lb, 0.0, 0.0);
        wrapped.push_box(out, lw, 0.0);
        let rw = rb.w;
        wrapped.push_box(rb, lw + ow, 0.0);
        wrapped.w = lw + ow + rw;
        return Ok(wrapped);
    }
    Ok(out)
}

fn radical(index: Option<&Node>, body: &Node, ctx: &Ctx) -> R<MBox> {
    let k = consts();
    let s = ctx.scale();
    let b = node_box(body, &ctx.cramp())?;
    let t = k.radical_rule * s;
    let mut gap = if ctx.style == MStyle::Display { k.radical_display_gap } else { k.radical_gap } * s;
    let target = b.h + b.d + gap + t;
    let mut g = stretch('√', target, true, ctx)?;
    // normalise single glyphs to their ink box
    let (gh, gd) = glyph_extent(&g);
    let total = gh + gd;
    if total > target {
        gap += (total - target) / 2.0;
    }
    // place the glyph so its top is at the top of the rule
    let top = b.h + gap + t;
    g.shift(0.0, top - gh);
    let glyph_bottom = top - total;
    let mut out = MBox::empty();
    let mut x = 0.0;
    if let Some(ix) = index {
        let ib = node_box(ix, &ctx.with(MStyle::ScriptScript, false))?;
        x += k.radical_kern_before * s;
        let mut raise = glyph_bottom + k.radical_degree_raise * total + ib.d;
        let iw = ib.w;
        let ix0 = x;
        x += iw + k.radical_kern_after * s;
        x = x.max(0.0);
        // The degree overlaps the sign horizontally; keep it clear of the sign's hook,
        // which is taller in some fonts than the raise from the MATH table allows for.
        if let Some(hook) = ink_top_between(&g, ix0 - x, ix0 + iw - x) {
            raise = raise.max(hook + 0.06 * s + ib.d);
        }
        out.h = out.h.max(raise + ib.h);
        out.push_box(ib, ix0, raise);
    }
    let gw = g.w;
    out.push_box(g, x, 0.0);
    x += gw;
    out.items.push(MBox::rule(b.w, t, x, top - t, &ctx.color));
    out.h = out.h.max(top + k.radical_extra * s);
    out.d = b.d.max(-glyph_bottom);
    let bw = b.w;
    out.push_box(b, x, 0.0);
    out.w = x + bw;
    Ok(out)
}

/// Highest point of the glyph ink of `b` between `x0` and `x1`, if any ink is there.
fn ink_top_between(b: &MBox, x0: f64, x1: f64) -> Option<f64> {
    let f = font(FontId::Math);
    let mut top: Option<f64> = None;
    for it in &b.items {
        if let ItemKind::Glyph { gid, size } = it.kind {
            for sub in &f.outline(gid).subs {
                for q in sub.flatten(8) {
                    let (x, y) = (it.x + q.x * size, it.y + q.y * size);
                    if x >= x0 && x <= x1 {
                        top = Some(top.map_or(y, |t: f64| t.max(y)));
                    }
                }
            }
        }
    }
    top
}

/// Height and depth of a box's glyph ink (for single glyphs and assemblies).
fn glyph_extent(b: &MBox) -> (f64, f64) {
    let (_, ymin, _, ymax) = arrow_bounds(b);
    (ymax, -ymin)
}

fn left_right(left: Option<char>, right: Option<char>, body: &[Node], ctx: &Ctx) -> R<MBox> {
    let k = consts();
    let s = ctx.scale();
    let inner = hlist(body, ctx)?;
    let axis = k.axis * s;
    let delta = (inner.h - axis).max(inner.d + axis);
    // TeX: \delimiterfactor = 901, \delimitershortfall = 5pt
    let target = (delta * 2.0 * 0.901).max(2.0 * delta - 0.5 * s);
    let mut c2 = ctx.clone();
    c2.middle = Some((target / 2.0, target / 2.0));
    let inner = if body.iter().any(|n| matches!(n, Node::Delim { size: 0, .. })) { hlist(body, &c2)? } else { inner };
    let lb = delimiter(left, target, ctx)?;
    let rb = delimiter(right, target, ctx)?;
    let mut out = MBox { h: inner.h.max(lb.h).max(rb.h), d: inner.d.max(lb.d).max(rb.d), ..MBox::empty() };
    let mut x = 0.0;
    let lw = lb.w;
    out.push_box(lb, x, 0.0);
    x += lw;
    // Open-Inner and Inner-Close spacing is zero in TeX, so no extra space here.
    let iw = inner.w;
    out.push_box(inner, x, 0.0);
    x += iw;
    let rw = rb.w;
    out.push_box(rb, x, 0.0);
    x += rw;
    out.w = x;
    Ok(out)
}

fn accent(c: char, stretchy: bool, body: &Node, ctx: &Ctx) -> R<MBox> {
    let k = consts();
    let s = ctx.scale();
    let b = match body {
        Node::Glyph { c, style, class } if !matches!(class, Class::Op(_)) => char_box(*c, *style, ctx)?,
        Node::Group(v) => group_box(v, &ctx.cramp())?,
        _ => node_box(body, &ctx.cramp())?,
    };
    let mut a = if stretchy { stretch(c, b.w * 0.95, false, ctx)? } else { glyph_box(gid_for(c)?, s, ctx) };
    let (ax0, ay0, ax1, _) = ink_bounds(&a);
    let accent_attach = a.accent_x.unwrap_or((ax0 + ax1) / 2.0);
    let base_attach = if b.is_char { b.accent_x.unwrap_or(b.w / 2.0) } else { b.w / 2.0 };
    let raise = (b.h - k.accent_base_height * s).max(0.0);
    // keep a small gap between base and accent
    let ay = raise.max(b.h + ACCENT_GAP_MIN * s - ay0);
    let dx = base_attach - accent_attach;
    a.shift(dx, ay);
    let (_, _, _, top) = ink_bounds(&a);
    let mut out = MBox { w: b.w, h: b.h.max(top), d: b.d, ..MBox::empty() };
    out.ic = b.ic;
    out.items.extend(a.items);
    let bic = b.ic;
    out.push_box(b, 0.0, 0.0);
    out.w += bic;
    Ok(out)
}

fn ink_bounds(b: &MBox) -> (f64, f64, f64, f64) {
    let f = font(FontId::Math);
    let mut r = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for it in &b.items {
        match it.kind {
            ItemKind::Glyph { gid, size } => {
                let (x0, y0, x1, y1) = f.bounds(gid);
                r.0 = r.0.min(it.x + x0 * size);
                r.1 = r.1.min(it.y + y0 * size);
                r.2 = r.2.max(it.x + x1 * size);
                r.3 = r.3.max(it.y + y1 * size);
            }
            ItemKind::Rule { w, h } => {
                r.0 = r.0.min(it.x);
                r.1 = r.1.min(it.y);
                r.2 = r.2.max(it.x + w);
                r.3 = r.3.max(it.y + h);
            }
            ItemKind::Line { dx, dy, .. } => {
                r.0 = r.0.min(it.x).min(it.x + dx);
                r.1 = r.1.min(it.y).min(it.y + dy);
                r.2 = r.2.max(it.x).max(it.x + dx);
                r.3 = r.3.max(it.y).max(it.y + dy);
            }
        }
    }
    if !r.0.is_finite() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    r
}

#[allow(clippy::too_many_arguments)]
fn array(kind: ArrayKind, rows: &[Vec<Vec<Node>>], delims: (Option<char>, Option<char>), cols: &[char], small: bool, hlines: &[usize], ctx: &Ctx) -> R<MBox> {
    let k = consts();
    let s = ctx.scale();
    let cell_ctx = match kind {
        ArrayKind::Aligned | ArrayKind::Gathered => ctx.with(MStyle::Display, ctx.cramped),
        _ if small => ctx.with(MStyle::Script, ctx.cramped),
        _ => ctx.with(MStyle::Text, ctx.cramped),
    };
    let ncols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    let align_spec: Vec<char> = cols.iter().filter(|c| **c != '|').cloned().collect();
    let col_align = |j: usize| -> char {
        match kind {
            ArrayKind::Matrix => 'c',
            ArrayKind::Cases => 'l',
            ArrayKind::Aligned => {
                if j % 2 == 0 {
                    'r'
                } else {
                    'l'
                }
            }
            ArrayKind::Gathered => 'c',
            ArrayKind::Array => *align_spec.get(j).unwrap_or(&'c'),
        }
    };
    let mut boxes: Vec<Vec<MBox>> = Vec::new();
    for r in rows {
        let mut row = Vec::new();
        for (j, cell) in r.iter().enumerate() {
            let lead = kind == ArrayKind::Aligned && j % 2 == 1;
            row.push(hlist_opts(cell, &cell_ctx, lead)?);
        }
        boxes.push(row);
    }
    let mut widths = vec![0.0f64; ncols];
    for row in &boxes {
        for (j, b) in row.iter().enumerate() {
            widths[j] = widths[j].max(b.w);
        }
    }
    let gap = |j: usize| -> f64 {
        match kind {
            ArrayKind::Aligned => {
                if j % 2 == 1 {
                    2.0 * s
                } else {
                    0.0
                }
            }
            ArrayKind::Cases => 1.0 * s,
            _ => (if small { 0.5 } else { 1.0 }) * s,
        }
    };
    let (strut_h, strut_d, row_gap) = match kind {
        ArrayKind::Aligned | ArrayKind::Gathered => (0.75 * s, 0.3 * s, 0.35 * s),
        _ if small => (0.6 * s, 0.25 * s, 0.0),
        _ => (0.84 * s, 0.36 * s, 0.0),
    };
    let mut row_h = Vec::new();
    for row in &boxes {
        let h = row.iter().map(|b| b.h).fold(strut_h, f64::max);
        let d = row.iter().map(|b| b.d).fold(strut_d, f64::max);
        row_h.push((h, d));
    }
    let total: f64 = row_h.iter().map(|(h, d)| h + d).sum::<f64>() + row_gap * (rows.len().saturating_sub(1)) as f64;
    let axis = k.axis * s;
    let top = axis + total / 2.0;
    let mut out = MBox::empty();
    let mut y = top;
    let mut col_x = Vec::new();
    let mut x = 0.0;
    for (j, wj) in widths.iter().enumerate().take(ncols) {
        col_x.push(x);
        x += wj;
        if j + 1 < ncols {
            x += gap(j);
        }
    }
    let inner_w = x;
    let nrows = boxes.len();
    // y of each row boundary: 0 is the top, nrows the bottom
    let mut bounds = vec![top; nrows + 1];
    for (i, row) in boxes.into_iter().enumerate() {
        let (h, d) = row_h[i];
        if i > 0 {
            bounds[i] = y + row_gap / 2.0;
        }
        y -= h;
        for (j, b) in row.into_iter().enumerate() {
            let al = col_align(j);
            let dx = match al {
                'l' => 0.0,
                'r' => widths[j] - b.w,
                _ => (widths[j] - b.w) / 2.0,
            };
            out.push_box(b, col_x[j] + dx, y);
        }
        bounds[i + 1] = y - d;
        y -= d + row_gap;
    }
    out.w = inner_w;
    // rules above the first or below the last row get a little air
    let pad_top = if hlines.contains(&0) { 0.15 * s } else { 0.0 };
    let pad_bot = if hlines.iter().any(|k| *k >= nrows) { 0.15 * s } else { 0.0 };
    if !hlines.is_empty() {
        let t = 0.04 * s;
        let bar = |side: usize| (side == 0 && cols.first() == Some(&'|')) || (side == 1 && cols.last() == Some(&'|'));
        let x0 = if bar(0) { -0.25 * s } else { -0.1 * s };
        let x1 = if bar(1) { inner_w + 0.25 * s } else { inner_w + 0.1 * s };
        for &k in hlines {
            let k = k.min(nrows);
            let yk = if k == 0 {
                top + pad_top
            } else if k == nrows {
                bounds[k] - pad_bot
            } else {
                bounds[k]
            };
            out.items.push(MBox::rule(x1 - x0, t, x0, yk - t / 2.0, &ctx.color));
        }
    }
    out.h = top + pad_top;
    out.d = total - top + pad_bot;
    // vertical rules for array column specs
    if kind == ArrayKind::Array && cols.contains(&'|') {
        let mut j = 0;
        let t = 0.04 * s;
        for c in cols {
            if *c == '|' {
                let xr = if j == 0 {
                    -0.25 * s
                } else if j >= ncols {
                    inner_w + 0.25 * s
                } else {
                    col_x[j] - gap(j - 1) / 2.0
                };
                out.items.push(MBox::rule(t, total + pad_top + pad_bot, xr - t / 2.0, top - total - pad_bot, &ctx.color));
            } else {
                j += 1;
            }
        }
    }
    if delims.0.is_none() && delims.1.is_none() {
        return Ok(out);
    }
    let delta = (out.h - axis).max(out.d + axis);
    let target = (delta * 2.0 * 0.901).max(2.0 * delta - 0.5 * s);
    let pad = if kind == ArrayKind::Matrix { 0.1 * s } else { 0.15 * s };
    let lb = delimiter(delims.0, target, ctx)?;
    let rb = delimiter(delims.1, target, ctx)?;
    let mut res = MBox { h: out.h.max(lb.h), d: out.d.max(lb.d), ..MBox::empty() };
    let lw = lb.w;
    res.push_box(lb, 0.0, 0.0);
    let ow = out.w;
    res.push_box(out, lw + pad, 0.0);
    let rx = lw + pad + ow + if delims.1.is_some() { pad } else { 0.0 };
    let rw = rb.w;
    res.push_box(rb, rx, 0.0);
    res.w = rx + rw;
    Ok(res)
}

/// Layout result in em units of the base size.
#[derive(Clone, Debug)]
pub struct MathLayout {
    pub items: Vec<MathItem>,
    pub width: f64,
    pub height: f64,
    pub depth: f64,
}

pub fn layout(nodes: &[Node], display: bool) -> Result<MathLayout, TexError> {
    let ctx = Ctx { style: if display { MStyle::Display } else { MStyle::Text }, cramped: false, color: None, middle: None };
    let b = hlist(nodes, &ctx)?;
    Ok(MathLayout { items: b.items, width: b.w, height: b.h, depth: b.d })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tex::parse::parse;

    fn lay(s: &str) -> MathLayout {
        layout(&parse(s).unwrap(), true).unwrap_or_else(|e| panic!("{s}: {e}"))
    }

    #[test]
    fn hline_and_cancel() {
        let rules = |l: &MathLayout| l.items.iter().filter(|i| matches!(i.kind, ItemKind::Rule { .. })).count();
        let lines = |l: &MathLayout| l.items.iter().filter(|i| matches!(i.kind, ItemKind::Line { .. })).count();
        // two bars and three horizontal rules
        assert_eq!(rules(&lay(r"\begin{array}{|c|} \hline a \\ \hline b \\ \hline \end{array}")), 5);
        assert_eq!(rules(&lay(r"\begin{bmatrix} a \\ \hline b \end{bmatrix}")), 1);
        assert_eq!(lines(&lay(r"\cancel{x}")), 1);
        assert_eq!(lines(&lay(r"\xcancel{x}")), 2);
        assert!(parse(r"a \hline b").is_err());
    }

    #[test]
    fn every_symbol_has_a_glyph() {
        for (name, c, class) in super::super::symbols::SYMBOLS {
            let st = if matches!(class, Class::Op(_)) { FontStyle::Roman } else { FontStyle::Default };
            let ch = styled_char(*c, st);
            assert!(font(FontId::Math).glyph(ch).is_some(), "\\{name} -> {ch:?} missing from the font");
        }
        for (name, c, _) in super::super::symbols::ACCENTS {
            assert!(font(FontId::Math).glyph(*c).is_some(), "accent \\{name} missing");
        }
    }

    #[test]
    fn fraction_is_taller_than_letter() {
        let a = lay("x");
        let f = lay(r"\frac{a}{b}");
        assert!(f.height > a.height * 1.5 && f.depth > 0.3);
    }

    #[test]
    fn superscript_is_raised_and_smaller() {
        let l = lay("x^2");
        let two = l.items.iter().find(|i| matches!(i.kind, ItemKind::Glyph { size, .. } if size < 1.0)).unwrap();
        assert!(two.y > 0.3);
    }

    #[test]
    fn delimiters_grow() {
        let small = lay(r"\left( x \right)");
        let big = lay(r"\left( \frac{\frac{a}{b}}{\frac{c}{d}} \right)");
        assert!(big.height + big.depth > 2.0 * (small.height + small.depth));
    }

    #[test]
    fn unary_minus_has_no_space() {
        let a = lay("-x");
        let b = lay("y-x");
        // binary minus adds medium spaces on both sides
        assert!(b.width - lay("y").width - a.width > 0.3);
    }

    #[test]
    fn matrices_and_cases_layout() {
        let m = lay(r"\begin{bmatrix} 1 & 0 \\ 0 & 1 \end{bmatrix}");
        assert!(m.width > 2.0 && m.height > 0.9);
        lay(r"|x| = \begin{cases} x & x \ge 0 \\ -x & x < 0 \end{cases}");
        lay(r"\begin{aligned} a &= b + c \\ &= d \end{aligned}");
        lay(r"\sqrt[3]{x+1} + \overbrace{a+b}^{n} + \underbrace{c}_{m}");
        lay(r"\sum_{k=0}^{\infty} \frac{x^k}{k!} = e^x");
        lay(r"\int_{-\infty}^{\infty} e^{-x^2}\,dx");
        lay(r"\hat{a}\vec{v}\widehat{xyz}\bar{x}\dot{y}\ddot{z}\tilde{n}");
        lay(r"\mathbb{R}\mathcal{F}\mathfrak{g}\mathbf{v}\mathrm{d}x");
        lay(r"\binom{n}{k} \xrightarrow{f} \overset{!}{=}");
    }
}
