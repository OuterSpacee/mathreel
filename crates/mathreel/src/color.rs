//! Colours, themes and named palette entries.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
        Color { r, g, b, a }
    }
    pub const fn hex(v: u32) -> Color {
        Color { r: ((v >> 16) & 0xff) as f32 / 255.0, g: ((v >> 8) & 0xff) as f32 / 255.0, b: (v & 0xff) as f32 / 255.0, a: 1.0 }
    }
    pub const TRANSPARENT: Color = Color::rgba(0.0, 0.0, 0.0, 0.0);
    pub fn with_alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    pub fn lerp(self, o: Color, t: f32) -> Color {
        Color { r: self.r + (o.r - self.r) * t, g: self.g + (o.g - self.g) * t, b: self.b + (o.b - self.b) * t, a: self.a + (o.a - self.a) * t }
    }
    /// Parse `#rgb`, `#rrggbb` or `#rrggbbaa`.
    pub fn parse_hex(s: &str) -> Option<Color> {
        let h = s.strip_prefix('#')?;
        let digits: Option<Vec<u32>> = h.chars().map(|c| c.to_digit(16)).collect();
        let d = digits?;
        let byte = |i: usize| (d[i] * 16 + d[i + 1]) as f32 / 255.0;
        match d.len() {
            3 => Some(Color::rgba((d[0] * 17) as f32 / 255.0, (d[1] * 17) as f32 / 255.0, (d[2] * 17) as f32 / 255.0, 1.0)),
            6 => Some(Color::rgba(byte(0), byte(2), byte(4), 1.0)),
            8 => Some(Color::rgba(byte(0), byte(2), byte(4), byte(6))),
            _ => None,
        }
    }
    pub fn to_hex(self) -> String {
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        if self.a >= 0.999 {
            format!("#{:02x}{:02x}{:02x}", c(self.r), c(self.g), c(self.b))
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", c(self.r), c(self.g), c(self.b), c(self.a))
        }
    }
    /// Relative luminance (WCAG), used for contrast checks.
    pub fn luminance(self) -> f32 {
        fn lin(c: f32) -> f32 {
            if c <= 0.04045 {
                c / 12.92
            } else {
                libm::powf((c + 0.055) / 1.055, 2.4)
            }
        }
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeKind {
    Dark,
    Light,
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub kind: ThemeKind,
    pub bg: Color,
    pub fg: Color,
    /// Colour of secondary elements (grid lines, axes ticks).
    pub muted: Color,
    pub grid: Color,
}

impl Theme {
    pub fn new(kind: ThemeKind) -> Theme {
        match kind {
            ThemeKind::Dark => Theme { kind, bg: Color::hex(0x0f1115), fg: Color::hex(0xeef1f5), muted: Color::hex(0x9aa3b2), grid: Color::hex(0x2c4a63) },
            ThemeKind::Light => Theme { kind, bg: Color::hex(0xfbfaf6), fg: Color::hex(0x1b1f27), muted: Color::hex(0x5f6673), grid: Color::hex(0xb9cfe0) },
        }
    }
}

/// Named colours. Each name has a dark-theme and a light-theme value so that one script
/// looks right in both themes.
pub const NAMED: &[(&str, u32, u32)] = &[
    ("blue", 0x58a6ff, 0x1f6fd1),
    ("teal", 0x3ccbb4, 0x0b9585),
    ("green", 0x7ee08f, 0x2a9d4b),
    ("yellow", 0xf9d65c, 0xb98a00),
    ("gold", 0xe9b44c, 0xb07b12),
    ("orange", 0xfa9b4b, 0xdc6a12),
    ("red", 0xf6655f, 0xd23a36),
    ("pink", 0xf484bd, 0xcc3f8a),
    ("purple", 0xae8cff, 0x7552dc),
    ("brown", 0xc29a6b, 0x8a5a2b),
    ("gray", 0x9aa3b2, 0x6b7280),
    ("grey", 0x9aa3b2, 0x6b7280),
];

pub fn named_color(name: &str, theme: &Theme) -> Option<Color> {
    match name {
        "white" => return Some(Color::hex(0xffffff)),
        "black" => return Some(Color::hex(0x000000)),
        "fg" => return Some(theme.fg),
        "bg" => return Some(theme.bg),
        "muted" => return Some(theme.muted),
        "none" | "transparent" => return Some(Color::TRANSPARENT),
        _ => {}
    }
    for (n, d, l) in NAMED {
        if *n == name {
            return Some(Color::hex(if theme.kind == ThemeKind::Dark { *d } else { *l }));
        }
    }
    None
}

pub fn color_names() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = NAMED.iter().map(|x| x.0).collect();
    v.extend(["white", "black", "fg", "bg", "muted", "none"]);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_hex() {
        assert_eq!(Color::parse_hex("#ff0000").unwrap(), Color::rgba(1.0, 0.0, 0.0, 1.0));
        assert_eq!(Color::parse_hex("#fff").unwrap().to_hex(), "#ffffff");
        assert!(Color::parse_hex("#ggg").is_none());
        assert_eq!(Color::parse_hex("#00000080").unwrap().to_hex(), "#00000080");
    }
}
