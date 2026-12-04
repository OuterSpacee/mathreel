//! Plain text layout (single or multiple lines) with kerning.

use crate::color::Color;
use crate::font::{font, glyph_key, FontId};
use crate::geom::{p, Affine};
use crate::raster::Paint;
use crate::scene::{Part, Style};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFont {
    Sans,
    SansBold,
    Serif,
    SerifItalic,
    SerifBold,
}

impl TextFont {
    pub fn parse(s: &str) -> Option<TextFont> {
        Some(match s {
            "sans" => TextFont::Sans,
            "bold" | "sans-bold" => TextFont::SansBold,
            "serif" => TextFont::Serif,
            "italic" | "serif-italic" => TextFont::SerifItalic,
            "serif-bold" => TextFont::SerifBold,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct TextLayout {
    pub parts: Vec<Part>,
    pub width: f64,
    /// Distance from the first baseline to the top of the text block.
    pub ascent: f64,
    pub height: f64,
}

fn map_char(c: char, f: TextFont) -> (FontId, char) {
    match f {
        TextFont::Sans => (FontId::Sans, c),
        TextFont::SansBold => (FontId::SansBold, c),
        TextFont::Serif => (FontId::Math, c),
        TextFont::SerifItalic => {
            let m = if c.is_ascii_lowercase() {
                if c == 'h' {
                    '\u{210E}'
                } else {
                    char::from_u32(0x1D44E + (c as u32 - 'a' as u32)).unwrap()
                }
            } else if c.is_ascii_uppercase() {
                char::from_u32(0x1D434 + (c as u32 - 'A' as u32)).unwrap()
            } else {
                c
            };
            (FontId::Math, m)
        }
        TextFont::SerifBold => {
            let m = if c.is_ascii_lowercase() {
                char::from_u32(0x1D41A + (c as u32 - 'a' as u32)).unwrap()
            } else if c.is_ascii_uppercase() {
                char::from_u32(0x1D400 + (c as u32 - 'A' as u32)).unwrap()
            } else if c.is_ascii_digit() {
                char::from_u32(0x1D7CE + (c as u32 - '0' as u32)).unwrap()
            } else {
                c
            };
            (FontId::Math, m)
        }
    }
}

/// Characters that cannot be drawn with the chosen font.
pub fn missing_chars(s: &str, f: TextFont) -> Vec<char> {
    let mut out = Vec::new();
    for c in s.chars() {
        if c == '\n' || c == ' ' || c == '\t' {
            continue;
        }
        let (fid, m) = map_char(c, f);
        if font(fid).glyph(m).is_none() && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// Lay out text. `size` is the em size in scene units. The first baseline is at y = 0.
pub fn layout(s: &str, tf: TextFont, size: f64, align: Align, line_height: f64, color: Color) -> TextLayout {
    let style = Style { fill: Some(Paint::Solid(color)), stroke: None, ..Style::default() };
    let lines: Vec<&str> = s.split('\n').collect();
    let mut line_parts: Vec<(Vec<Part>, f64)> = Vec::new();
    let mut max_w: f64 = 0.0;
    for line in &lines {
        let mut parts = Vec::new();
        let mut x = 0.0;
        let mut prev: Option<(FontId, u16)> = None;
        for c in line.chars() {
            let (fid, m) = map_char(if c == '\t' { ' ' } else { c }, tf);
            let f = font(fid);
            let Some(gid) = f.glyph(m) else { continue };
            if let Some((pf, pg)) = prev {
                if pf == fid && fid != FontId::Math {
                    x += f.kern(pg, gid) * size;
                }
            }
            let path = f.outline(gid);
            if !path.is_empty() {
                parts.push(Part {
                    path: Arc::clone(&path),
                    xf: Affine::scale(size, size).then(Affine::translate(p(x, 0.0))),
                    style: style.clone(),
                    key: glyph_key(fid, gid),
                    arrow: None,
                });
            }
            x += f.advance(gid) * size;
            prev = Some((fid, gid));
        }
        max_w = max_w.max(x);
        line_parts.push((parts, x));
    }
    let fid = map_char('x', tf).0;
    let f = font(fid);
    let ascent = f.cap_height() * size;
    let lh = line_height * size;
    let mut parts = Vec::new();
    for (i, (mut lp, w)) in line_parts.into_iter().enumerate() {
        let dx = match align {
            Align::Left => 0.0,
            Align::Center => (max_w - w) / 2.0,
            Align::Right => max_w - w,
        };
        let t = Affine::translate(p(dx, -(i as f64) * lh));
        for part in &mut lp {
            part.xf = part.xf.then(t);
        }
        parts.extend(lp);
    }
    let height = ascent + (lines.len() as f64 - 1.0) * lh + (-f.descender() * size);
    TextLayout { parts, width: max_w, ascent, height }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kerning_tightens_av() {
        let a = layout("AV", TextFont::Sans, 1.0, Align::Left, 1.2, Color::hex(0));
        let b = layout("AX", TextFont::Sans, 1.0, Align::Left, 1.2, Color::hex(0));
        assert!(a.width < b.width);
    }
    #[test]
    fn multiline_centered() {
        let t = layout("long line\nx", TextFont::Sans, 1.0, Align::Center, 1.3, Color::hex(0));
        assert!(t.height > 2.0);
        assert!(missing_chars("hi ✓", TextFont::Sans) == vec!['✓']);
    }
}
