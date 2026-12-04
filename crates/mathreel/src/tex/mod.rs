//! TeX math: parsing and layout to drawable parts.

pub mod layout;
pub mod parse;
pub mod symbols;

use crate::color::Color;
use crate::font::{font, glyph_key, FontId};
use crate::geom::{p, rect_path, Affine};
use crate::raster::Paint;
use crate::scene::{Part, Style};
pub use parse::TexError;
use std::sync::Arc;

/// Key shared by all rules (fraction bars, radical overbars) for morph matching.
pub const RULE_KEY: u64 = 1;

/// Typeset `src` and return parts in scene units with the baseline at y = 0 and the
/// left edge at x = 0. `em` is the font size in scene units. Colour names inside the
/// formula are resolved with `resolve`.
pub fn typeset(src: &str, display: bool, em: f64, color: Color, resolve: &dyn Fn(&str) -> Option<Color>) -> Result<(Vec<Part>, layout::MathLayout), TexError> {
    let nodes = parse::parse(src)?;
    let lay = layout::layout(&nodes, display)?;
    let f = font(FontId::Math);
    let mut parts = Vec::with_capacity(lay.items.len());
    for it in &lay.items {
        let c = match &it.color {
            Some(name) => match resolve(name) {
                Some(c) => c,
                None => {
                    return Err(TexError {
                        msg: format!("unknown colour '{name}' in \\color"),
                        pos: src.find(name.as_str()).map(|b| src[..b].chars().count()).unwrap_or(0),
                        hint: Some("use a colour name such as red, blue, yellow, or a hex value like #ff8800".into()),
                    })
                }
            },
            None => color,
        };
        let style = Style { fill: Some(Paint::Solid(c)), stroke: None, ..Style::default() };
        match it.kind {
            layout::ItemKind::Glyph { gid, size } => {
                let path = f.outline(gid);
                if path.is_empty() {
                    continue;
                }
                let k = size * em;
                parts.push(Part {
                    path: Arc::clone(&path),
                    xf: Affine::scale(k, k).then(Affine::translate(p(it.x * em, it.y * em))),
                    style,
                    key: glyph_key(FontId::Math, gid),
                    arrow: None,
                });
            }
            layout::ItemKind::Line { dx, dy, t } => {
                let len = (dx * dx + dy * dy).sqrt().max(1e-9);
                let (nx, ny) = (-dy / len * t / 2.0 * em, dx / len * t / 2.0 * em);
                let (ax, ay) = (it.x * em, it.y * em);
                let (bx, by) = ((it.x + dx) * em, (it.y + dy) * em);
                let path = crate::geom::polygon_path(&[p(ax + nx, ay + ny), p(bx + nx, by + ny), p(bx - nx, by - ny), p(ax - nx, ay - ny)], true);
                let mut part = Part::new(path, style);
                part.key = RULE_KEY;
                parts.push(part);
            }
            layout::ItemKind::Rule { w, h } => {
                let path = rect_path(p(0.0, 0.0), p(w * em, h * em));
                let mut part = Part::new(path, style);
                part.xf = Affine::translate(p(it.x * em, it.y * em));
                part.key = RULE_KEY;
                parts.push(part);
            }
        }
    }
    Ok((parts, lay))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typesets_to_parts() {
        let (parts, lay) = typeset(r"e^{i\pi} + 1 = 0", true, 0.5, Color::hex(0xffffff), &|_| None).unwrap();
        assert_eq!(parts.len(), 7);
        assert!(lay.width > 3.0);
    }
    #[test]
    fn unknown_color_is_an_error() {
        let r = typeset(r"\color{nope}{x}", true, 0.5, Color::hex(0xffffff), &|_| None);
        assert!(r.unwrap_err().msg.contains("nope"));
    }
}
