//! Parser for the supported TeX math subset.

use super::symbols::{self, Class};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontStyle {
    Default,
    Roman,
    Bold,
    Italic,
    Blackboard,
    Calligraphic,
    Fraktur,
    Sans,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MStyle {
    Display,
    Text,
    Script,
    ScriptScript,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrayKind {
    Matrix,
    Cases,
    Aligned,
    Gathered,
    Array,
}

#[derive(Clone, Debug)]
pub enum Node {
    Glyph {
        c: char,
        class: Class,
        style: FontStyle,
    },
    Group(Vec<Node>),
    Scripts {
        base: Box<Node>,
        sup: Option<Box<Node>>,
        sub: Option<Box<Node>>,
        limits: Option<bool>,
    },
    Frac {
        num: Box<Node>,
        den: Box<Node>,
        rule: bool,
        style: Option<MStyle>,
        delims: Option<(char, char)>,
    },
    Sqrt {
        index: Option<Box<Node>>,
        body: Box<Node>,
    },
    LeftRight {
        left: Option<char>,
        right: Option<char>,
        body: Vec<Node>,
    },
    Delim {
        c: Option<char>,
        size: u8,
        class: Class,
    },
    Accent {
        c: char,
        stretchy: bool,
        body: Box<Node>,
    },
    Overline(Box<Node>),
    Underline(Box<Node>),
    Brace {
        over: bool,
        body: Box<Node>,
    },
    OpName {
        name: String,
        limits: bool,
    },
    Text {
        s: String,
        style: FontStyle,
    },
    Space(f64),
    Color {
        color: String,
        body: Vec<Node>,
    },
    /// `hlines` lists row boundaries with a horizontal rule (0 = above the first row).
    Array {
        kind: ArrayKind,
        rows: Vec<Vec<Vec<Node>>>,
        delims: (Option<char>, Option<char>),
        cols: Vec<char>,
        small: bool,
        hlines: Vec<usize>,
    },
    Boxed(Vec<Node>),
    /// `\cancel` (/), `\bcancel` (\) and `\xcancel` (both).
    Cancel {
        body: Vec<Node>,
        up: bool,
        down: bool,
    },
    Phantom {
        body: Vec<Node>,
        h: bool,
        v: bool,
    },
    StyleChange(MStyle),
    Stack {
        top: Box<Node>,
        base: Box<Node>,
        over: bool,
    },
    XArrow {
        c: char,
        top: Option<Box<Node>>,
        bottom: Option<Box<Node>>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TexError {
    pub msg: String,
    /// Character index in the TeX source.
    pub pos: usize,
    pub hint: Option<String>,
}

impl core::fmt::Display for TexError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} (at character {})", self.msg, self.pos + 1)?;
        if let Some(h) = &self.hint {
            write!(f, "; {h}")?;
        }
        Ok(())
    }
}

type R<T> = Result<T, TexError>;

/// Rows of cells of nodes.
type Rows = Vec<Vec<Vec<Node>>>;

struct Parser {
    s: Vec<char>,
    i: usize,
    depth: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    Eof,
    Brace,
    Right,
    End,
}

/// What ended a list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ended {
    Eof,
    Brace,
    Right,
    End,
    Amp,
    Newline,
}

fn err<T>(msg: impl Into<String>, pos: usize, hint: Option<String>) -> R<T> {
    Err(TexError { msg: msg.into(), pos, hint })
}

pub fn parse(src: &str) -> R<Vec<Node>> {
    let mut p = Parser { s: src.chars().collect(), i: 0, depth: 0 };
    let (rows, hlines) = p.parse_rows(Stop::Eof)?;
    if rows.len() == 1 && rows[0].len() == 1 && hlines.is_empty() {
        return Ok(rows.into_iter().next().unwrap().into_iter().next().unwrap());
    }
    let aligned = rows.iter().any(|r| r.len() > 1);
    Ok(vec![Node::Array {
        kind: if aligned { ArrayKind::Aligned } else { ArrayKind::Gathered },
        rows,
        delims: (None, None),
        cols: Vec::new(),
        small: false,
        hlines,
    }])
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }
    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    fn at_hline(&self) -> bool {
        self.s[self.i..].starts_with(&['\\', 'h', 'l', 'i', 'n', 'e']) && !self.s.get(self.i + 6).is_some_and(|c| c.is_ascii_alphabetic())
    }

    /// Parse rows separated by `\\` and cells separated by `&`. Also returns the row
    /// boundaries that have an `\hline`.
    fn parse_rows(&mut self, stop: Stop) -> R<(Rows, Vec<usize>)> {
        let mut rows: Rows = Vec::new();
        let mut hlines = Vec::new();
        loop {
            self.skip_ws();
            while self.at_hline() {
                self.i += 6;
                hlines.push(rows.len());
                self.skip_ws();
            }
            // ignore a trailing \\ (or \hline) before the end
            let at_end = match stop {
                Stop::Eof => self.peek().is_none(),
                Stop::End => self.s[self.i..].starts_with(&['\\', 'e', 'n', 'd']),
                _ => false,
            };
            if at_end && !rows.is_empty() {
                break;
            }
            let mut row = Vec::new();
            loop {
                let (cell, ended) = self.parse_list(stop, true)?;
                row.push(cell);
                match ended {
                    Ended::Amp => continue,
                    Ended::Newline => break,
                    _ => {
                        rows.push(row);
                        return Ok((rows, hlines));
                    }
                }
            }
            rows.push(row);
        }
        Ok((rows, hlines))
    }

    fn parse_list(&mut self, stop: Stop, allow_rows: bool) -> R<(Vec<Node>, Ended)> {
        self.depth += 1;
        if self.depth > 64 {
            return err("formula nests too deeply", self.i, None);
        }
        let mut out: Vec<Node> = Vec::new();
        let ended;
        loop {
            self.skip_ws();
            let Some(c) = self.peek() else {
                if stop == Stop::Brace {
                    return err("missing closing brace '}'", self.s.len(), Some("add '}'".into()));
                }
                if stop == Stop::Right {
                    return err("\\left without matching \\right", self.s.len(), Some("add \\right) or \\right.".into()));
                }
                if stop == Stop::End {
                    return err("\\begin without matching \\end", self.s.len(), None);
                }
                ended = Ended::Eof;
                break;
            };
            let start = self.i;
            match c {
                '}' => {
                    if stop == Stop::Brace {
                        self.i += 1;
                        ended = Ended::Brace;
                        break;
                    }
                    return err("unexpected '}'", start, Some("remove it or add a matching '{'".into()));
                }
                '{' => {
                    self.i += 1;
                    let (body, _) = self.parse_list(Stop::Brace, false)?;
                    out.push(Node::Group(body));
                }
                '^' | '_' => {
                    self.i += 1;
                    let arg = self.parse_arg(start)?;
                    let base = match out.pop() {
                        Some(n) => n,
                        None => Node::Group(vec![]),
                    };
                    let (base, mut sup, mut sub, limits) = match base {
                        Node::Scripts { base, sup, sub, limits } => (*base, sup, sub, limits),
                        other => (other, None, None, None),
                    };
                    if c == '^' {
                        if sup.is_some() {
                            return err("double superscript", start, Some("use braces: x^{ab}".into()));
                        }
                        sup = Some(Box::new(arg));
                    } else {
                        if sub.is_some() {
                            return err("double subscript", start, Some("use braces: x_{ab}".into()));
                        }
                        sub = Some(Box::new(arg));
                    }
                    out.push(Node::Scripts { base: Box::new(base), sup, sub, limits });
                }
                '\'' => {
                    // primes: f' f'' as a superscript of prime glyphs
                    let mut n = 0;
                    while self.peek() == Some('\'') {
                        n += 1;
                        self.i += 1;
                    }
                    let primes: Vec<Node> = (0..n).map(|_| Node::Glyph { c: '′', class: Class::Ord, style: FontStyle::Default }).collect();
                    // The prime glyphs of OpenType math fonts are already raised, so they
                    // follow the base at full size.
                    out.extend(primes);
                }
                '&' => {
                    if allow_rows && (stop == Stop::End || stop == Stop::Eof) {
                        self.i += 1;
                        ended = Ended::Amp;
                        break;
                    }
                    return err("'&' is only allowed inside a matrix or aligned environment", start, Some("use \\& for a literal ampersand".into()));
                }
                '\\' => {
                    if self.s.get(self.i + 1) == Some(&'\\') {
                        if allow_rows && (stop == Stop::End || stop == Stop::Eof) {
                            self.i += 2;
                            ended = Ended::Newline;
                            break;
                        }
                        return err("line break '\\\\' is only allowed at the top level or inside an environment", start, None);
                    }
                    let name = self.read_command()?;
                    if name == "right" {
                        if stop == Stop::Right {
                            ended = Ended::Right;
                            break;
                        }
                        return err("\\right without matching \\left", start, Some("add \\left( before it".into()));
                    }
                    if name == "end" {
                        if stop == Stop::End {
                            // rewind so the environment parser reads the name
                            self.i = start;
                            ended = Ended::End;
                            break;
                        }
                        return err("\\end without matching \\begin", start, None);
                    }
                    self.command(&name, start, &mut out)?;
                }
                '%' => {
                    // comment to end of line
                    while let Some(ch) = self.peek() {
                        self.i += 1;
                        if ch == '\n' {
                            break;
                        }
                    }
                }
                '#' | '$' => {
                    return err(format!("'{c}' is not allowed in math"), start, Some(format!("use \\{c} for a literal '{c}'")));
                }
                '~' => {
                    self.i += 1;
                    out.push(Node::Space(0.3333));
                }
                _ => {
                    self.i += 1;
                    let mapped = match c {
                        '-' => '−',
                        '*' => '∗',
                        _ => c,
                    };
                    out.push(Node::Glyph { c: mapped, class: symbols::char_class(mapped), style: FontStyle::Default });
                }
            }
        }
        self.depth -= 1;
        Ok((out, ended))
    }

    fn read_command(&mut self) -> R<String> {
        // at '\'
        self.i += 1;
        let Some(c) = self.peek() else {
            return err("a backslash at the end of the formula", self.i - 1, Some("remove the trailing '\\'".into()));
        };
        if c.is_ascii_alphabetic() {
            let mut name = String::new();
            while let Some(ch) = self.peek() {
                if ch.is_ascii_alphabetic() {
                    name.push(ch);
                    self.i += 1;
                } else {
                    break;
                }
            }
            // \begin{align*}: the star belongs to the environment, handled elsewhere
            Ok(name)
        } else {
            self.i += 1;
            Ok(c.to_string())
        }
    }

    /// A required argument: `{...}` or a single token.
    fn parse_arg(&mut self, cmd_pos: usize) -> R<Node> {
        self.skip_ws();
        let Some(c) = self.peek() else {
            return err("missing argument", cmd_pos, Some("add an argument in braces, e.g. {x}".into()));
        };
        let start = self.i;
        match c {
            '{' => {
                self.i += 1;
                let (body, _) = self.parse_list(Stop::Brace, false)?;
                Ok(Node::Group(body))
            }
            '\\' => {
                let name = self.read_command()?;
                let mut out = Vec::new();
                self.command(&name, start, &mut out)?;
                Ok(if out.len() == 1 { out.pop().unwrap() } else { Node::Group(out) })
            }
            '}' | '^' | '_' | '&' => err("missing argument", cmd_pos, Some("add an argument in braces, e.g. {x}".into())),
            _ => {
                self.i += 1;
                let mapped = if c == '-' { '−' } else { c };
                Ok(Node::Glyph { c: mapped, class: symbols::char_class(mapped), style: FontStyle::Default })
            }
        }
    }

    fn arg_list(&mut self, cmd_pos: usize) -> R<Vec<Node>> {
        match self.parse_arg(cmd_pos)? {
            Node::Group(v) => Ok(v),
            n => Ok(vec![n]),
        }
    }

    /// Raw text inside braces (for \text, \color, \begin).
    fn raw_arg(&mut self, cmd_pos: usize) -> R<String> {
        self.skip_ws();
        if self.peek() != Some('{') {
            return err("expected '{' after command", cmd_pos, Some("write the argument in braces".into()));
        }
        self.i += 1;
        let mut depth = 1;
        let mut out = String::new();
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(out);
                    }
                }
                '\\' => {
                    // keep escaped braces and backslash-space literal
                    if let Some(n) = self.peek() {
                        if n == '{' || n == '}' || n == '$' || n == '%' || n == '&' || n == '#' || n == '_' {
                            self.i += 1;
                            out.push(n);
                            continue;
                        }
                    }
                }
                _ => {}
            }
            out.push(c);
        }
        err("missing closing brace '}'", self.s.len(), Some("add '}'".into()))
    }

    fn optional_arg(&mut self) -> R<Option<Vec<Node>>> {
        self.skip_ws();
        if self.peek() != Some('[') {
            return Ok(None);
        }
        let start = self.i;
        self.i += 1;
        // parse until matching ']' at depth 0
        let mut depth = 0;
        let mut j = self.i;
        while j < self.s.len() {
            match self.s[j] {
                '{' => depth += 1,
                '}' => depth -= 1,
                ']' if depth == 0 => break,
                _ => {}
            }
            j += 1;
        }
        if j >= self.s.len() {
            return err("missing ']'", start, Some("close the optional argument with ']'".into()));
        }
        let inner: String = self.s[self.i..j].iter().collect();
        let mut sub = Parser { s: inner.chars().collect(), i: 0, depth: self.depth };
        let (nodes, _) = sub.parse_list(Stop::Eof, false).map_err(|mut e| {
            e.pos += self.i;
            e
        })?;
        self.i = j + 1;
        Ok(Some(nodes))
    }

    fn delimiter(&mut self, cmd_pos: usize) -> R<Option<char>> {
        self.skip_ws();
        let Some(c) = self.peek() else {
            return err("missing delimiter", cmd_pos, Some("e.g. \\left( ... \\right)".into()));
        };
        let start = self.i;
        if c == '\\' {
            let name = self.read_command()?;
            let ch = match name.as_str() {
                "{" | "lbrace" => '{',
                "}" | "rbrace" => '}',
                "langle" => '⟨',
                "rangle" => '⟩',
                "lfloor" => '⌊',
                "rfloor" => '⌋',
                "lceil" => '⌈',
                "rceil" => '⌉',
                "|" | "Vert" | "lVert" | "rVert" => '‖',
                "vert" | "lvert" | "rvert" | "mid" => '|',
                "lbrack" => '[',
                "rbrack" => ']',
                "uparrow" => '↑',
                "downarrow" => '↓',
                "updownarrow" => '↕',
                "backslash" => '\\',
                "llbracket" => '⟦',
                "rrbracket" => '⟧',
                _ => {
                    return err(
                        format!("'\\{name}' is not a delimiter"),
                        start,
                        Some("use one of ( ) [ ] \\{ \\} | \\| \\langle \\rangle \\lfloor \\rfloor \\lceil \\rceil .".into()),
                    )
                }
            };
            return Ok(Some(ch));
        }
        self.i += 1;
        match c {
            '.' => Ok(None),
            '(' | ')' | '[' | ']' | '|' | '/' | '<' | '>' => Ok(Some(match c {
                '<' => '⟨',
                '>' => '⟩',
                _ => c,
            })),
            _ => err(format!("'{c}' is not a delimiter"), start, Some("use one of ( ) [ ] \\{ \\} | \\| \\langle \\rangle or '.' for none".into())),
        }
    }

    fn command(&mut self, name: &str, start: usize, out: &mut Vec<Node>) -> R<()> {
        if let Some(sp) = symbols::space_command(name) {
            out.push(Node::Space(sp));
            return Ok(());
        }
        if let Some((c, class)) = symbols::lookup_symbol(name) {
            out.push(Node::Glyph { c, class, style: FontStyle::Default });
            return Ok(());
        }
        if let Some((_, limits)) = symbols::OPERATOR_NAMES.iter().find(|o| o.0 == name) {
            out.push(Node::OpName { name: name.to_string(), limits: *limits });
            return Ok(());
        }
        if let Some((_, c, stretchy)) = symbols::ACCENTS.iter().find(|a| a.0 == name) {
            let body = self.parse_arg(start)?;
            out.push(Node::Accent { c: *c, stretchy: *stretchy, body: Box::new(body) });
            return Ok(());
        }
        match name {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let num = self.parse_arg(start)?;
                let den = self.parse_arg(start)?;
                let style = match name {
                    "dfrac" | "cfrac" => Some(MStyle::Display),
                    "tfrac" => Some(MStyle::Text),
                    _ => None,
                };
                out.push(Node::Frac { num: Box::new(num), den: Box::new(den), rule: true, style, delims: None });
            }
            "binom" | "dbinom" | "tbinom" => {
                let num = self.parse_arg(start)?;
                let den = self.parse_arg(start)?;
                let style = match name {
                    "dbinom" => Some(MStyle::Display),
                    "tbinom" => Some(MStyle::Text),
                    _ => None,
                };
                out.push(Node::Frac { num: Box::new(num), den: Box::new(den), rule: false, style, delims: Some(('(', ')')) });
            }
            "sqrt" => {
                let index = self.optional_arg()?;
                let body = self.parse_arg(start)?;
                out.push(Node::Sqrt { index: index.map(|v| Box::new(Node::Group(v))), body: Box::new(body) });
            }
            "left" => {
                let left = self.delimiter(start)?;
                let (body, _) = self.parse_list(Stop::Right, false)?;
                let right = self.delimiter(start)?;
                out.push(Node::LeftRight { left, right, body });
            }
            "middle" => {
                let d = self.delimiter(start)?;
                out.push(Node::Delim { c: d, size: 0, class: Class::Rel });
            }
            "big" | "Big" | "bigg" | "Bigg" | "bigl" | "bigr" | "Bigl" | "Bigr" | "biggl" | "biggr" | "Biggl" | "Biggr" | "bigm" | "Bigm" => {
                let size = match name.trim_end_matches(['l', 'r', 'm']) {
                    "big" => 1,
                    "Big" => 2,
                    "bigg" => 3,
                    _ => 4,
                };
                let d = self.delimiter(start)?;
                let class = if name.ends_with('l') {
                    Class::Open
                } else if name.ends_with('r') {
                    Class::Close
                } else if name.ends_with('m') {
                    Class::Rel
                } else {
                    Class::Ord
                };
                out.push(Node::Delim { c: d, size, class });
            }
            "overline" => {
                let b = self.parse_arg(start)?;
                out.push(Node::Overline(Box::new(b)));
            }
            "underline" => {
                let b = self.parse_arg(start)?;
                out.push(Node::Underline(Box::new(b)));
            }
            "overbrace" | "underbrace" => {
                let b = self.parse_arg(start)?;
                out.push(Node::Scripts {
                    base: Box::new(Node::Brace { over: name == "overbrace", body: Box::new(b) }),
                    sup: None,
                    sub: None,
                    limits: Some(true),
                });
            }
            "mathrm" | "mathbf" | "mathit" | "mathbb" | "mathcal" | "mathscr" | "mathfrak" | "mathsf" | "boldsymbol" | "bm" => {
                let style = match name {
                    "mathrm" => FontStyle::Roman,
                    "mathbf" | "boldsymbol" | "bm" => FontStyle::Bold,
                    "mathit" => FontStyle::Italic,
                    "mathbb" => FontStyle::Blackboard,
                    "mathcal" | "mathscr" => FontStyle::Calligraphic,
                    "mathfrak" => FontStyle::Fraktur,
                    _ => FontStyle::Sans,
                };
                let body = self.arg_list(start)?;
                out.push(Node::Group(restyle(body, style)));
            }
            "operatorname" => {
                let s = self.raw_arg(start)?;
                out.push(Node::OpName { name: s, limits: false });
            }
            "text" | "textrm" | "mbox" | "textbf" | "textit" | "textsf" => {
                let s = self.raw_arg(start)?;
                let style = match name {
                    "textbf" => FontStyle::Bold,
                    "textit" => FontStyle::Italic,
                    _ => FontStyle::Roman,
                };
                out.push(Node::Text { s, style });
            }
            "color" | "textcolor" => {
                let color = self.raw_arg(start)?;
                if name == "textcolor" {
                    let body = self.arg_list(start)?;
                    out.push(Node::Color { color, body });
                } else {
                    // \color{c}{body} or \color{c} rest-of-group
                    self.skip_ws();
                    if self.peek() == Some('{') {
                        let body = self.arg_list(start)?;
                        out.push(Node::Color { color, body });
                    } else {
                        let save = self.i;
                        let (rest, ended) = self.parse_list(Stop::Brace, false).or_else(|_| {
                            self.i = save;
                            self.parse_list(Stop::Eof, false)
                        })?;
                        if ended == Ended::Brace {
                            self.i -= 1; // let the enclosing group see its '}'
                        }
                        out.push(Node::Color { color, body: rest });
                    }
                }
            }
            "boxed" => {
                let body = self.arg_list(start)?;
                out.push(Node::Boxed(body));
            }
            "cancel" | "bcancel" | "xcancel" => {
                let body = self.arg_list(start)?;
                out.push(Node::Cancel { body, up: name != "bcancel", down: name != "cancel" });
            }
            "hline" => return err("\\hline only works at the start of a row in an array or matrix", start, None),
            "phantom" | "hphantom" | "vphantom" => {
                let body = self.arg_list(start)?;
                out.push(Node::Phantom { body, h: name != "vphantom", v: name != "hphantom" });
            }
            "displaystyle" => out.push(Node::StyleChange(MStyle::Display)),
            "textstyle" => out.push(Node::StyleChange(MStyle::Text)),
            "scriptstyle" => out.push(Node::StyleChange(MStyle::Script)),
            "limits" | "nolimits" => {
                let l = name == "limits";
                match out.pop() {
                    Some(Node::Scripts { base, sup, sub, .. }) => out.push(Node::Scripts { base, sup, sub, limits: Some(l) }),
                    Some(n) => out.push(Node::Scripts { base: Box::new(n), sup: None, sub: None, limits: Some(l) }),
                    None => return err(format!("\\{name} must follow an operator"), start, Some("e.g. \\sum\\limits_{i=1}^n".into())),
                }
            }
            "overset" | "underset" | "stackrel" => {
                let top = self.parse_arg(start)?;
                let base = self.parse_arg(start)?;
                out.push(Node::Stack { top: Box::new(top), base: Box::new(base), over: name != "underset" });
            }
            "xrightarrow" | "xleftarrow" => {
                let bottom = self.optional_arg()?.map(|v| Box::new(Node::Group(v)));
                let top = self.parse_arg(start)?;
                out.push(Node::XArrow { c: if name == "xrightarrow" { '→' } else { '←' }, top: Some(Box::new(top)), bottom });
            }
            "not" => {
                // negate the next relation using precomposed glyphs where available
                let next = self.parse_arg(start)?;
                let negated = match &next {
                    Node::Glyph { c: '=', .. } => Some('≠'),
                    Node::Glyph { c: '∈', .. } => Some('∉'),
                    Node::Glyph { c: '<', .. } => Some('≮'),
                    Node::Glyph { c: '>', .. } => Some('≯'),
                    Node::Glyph { c: '≤', .. } => Some('≰'),
                    Node::Glyph { c: '≥', .. } => Some('≱'),
                    Node::Glyph { c: '⊂', .. } => Some('⊄'),
                    Node::Glyph { c: '⊆', .. } => Some('⊈'),
                    Node::Glyph { c: '∼', .. } => Some('≁'),
                    Node::Glyph { c: '≡', .. } => Some('≢'),
                    Node::Glyph { c: '∣', .. } => Some('∤'),
                    _ => None,
                };
                match negated {
                    Some(c) => out.push(Node::Glyph { c, class: Class::Rel, style: FontStyle::Default }),
                    None => {
                        return err(
                            "\\not is supported only before = \\in < > \\leq \\geq \\subset \\subseteq \\sim \\equiv \\mid",
                            start,
                            Some("use a negated symbol such as \\neq or \\notin".into()),
                        )
                    }
                }
            }
            "pmod" => {
                let body = self.arg_list(start)?;
                out.push(Node::Space(1.0));
                let mut inner = vec![Node::OpName { name: "mod".into(), limits: false }, Node::Space(0.3333)];
                inner.extend(body);
                out.push(Node::LeftRight { left: Some('('), right: Some(')'), body: inner });
            }
            "bmod" => {
                out.push(Node::Space(0.2222));
                out.push(Node::OpName { name: "mod".into(), limits: false });
                out.push(Node::Space(0.2222));
            }
            "begin" => {
                let env = self.raw_arg(start)?;
                self.environment(&env, start, out)?;
            }
            "hspace" => {
                let s = self.raw_arg(start)?;
                let v = parse_length(&s).ok_or_else(|| TexError {
                    msg: format!("cannot read length '{s}'"),
                    pos: start,
                    hint: Some("use em units, e.g. \\hspace{1em}".into()),
                })?;
                out.push(Node::Space(v));
            }
            "label" => {
                let _ = self.raw_arg(start)?;
            }
            "nonumber" | "notag" => {}
            "\\" => unreachable!(),
            _ => {
                let all = symbols::all_commands();
                let hint = symbols::suggest(name, all.iter().cloned())
                    .map(|s| format!("did you mean \\{s}?"))
                    .or_else(|| Some("see `mathreel spec` for the supported TeX commands".into()));
                return err(format!("unknown TeX command \\{name}"), start, hint);
            }
        }
        Ok(())
    }

    fn environment(&mut self, env: &str, start: usize, out: &mut Vec<Node>) -> R<()> {
        let (kind, delims, small) = match env {
            "matrix" => (ArrayKind::Matrix, (None, None), false),
            "smallmatrix" => (ArrayKind::Matrix, (None, None), true),
            "pmatrix" => (ArrayKind::Matrix, (Some('('), Some(')')), false),
            "bmatrix" => (ArrayKind::Matrix, (Some('['), Some(']')), false),
            "Bmatrix" => (ArrayKind::Matrix, (Some('{'), Some('}')), false),
            "vmatrix" => (ArrayKind::Matrix, (Some('|'), Some('|')), false),
            "Vmatrix" => (ArrayKind::Matrix, (Some('‖'), Some('‖')), false),
            "cases" => (ArrayKind::Cases, (Some('{'), None), false),
            "aligned" | "align" | "align*" | "split" | "equation" | "equation*" => (ArrayKind::Aligned, (None, None), false),
            "gathered" | "gather" | "gather*" => (ArrayKind::Gathered, (None, None), false),
            "array" => (ArrayKind::Array, (None, None), false),
            _ => {
                let hint = symbols::suggest(env, symbols::ENVIRONMENTS.iter().cloned())
                    .map(|s| format!("did you mean {{{s}}}?"))
                    .unwrap_or_else(|| format!("supported: {}", symbols::ENVIRONMENTS.join(", ")));
                return err(format!("unknown environment {{{env}}}"), start, Some(hint));
            }
        };
        let cols: Vec<char> = if kind == ArrayKind::Array {
            let spec = self.raw_arg(start)?;
            spec.chars().filter(|c| matches!(c, 'l' | 'c' | 'r' | '|')).collect()
        } else {
            Vec::new()
        };
        let (rows, hlines) = self.parse_rows(Stop::End)?;
        // now at \end
        self.skip_ws();
        if !self.s[self.i..].starts_with(&['\\', 'e', 'n', 'd']) {
            return err(format!("missing \\end{{{env}}}"), start, None);
        }
        let end_pos = self.i;
        self.i += 4;
        let name = self.raw_arg(end_pos)?;
        if name != env {
            return err(format!("\\begin{{{env}}} ended by \\end{{{name}}}"), end_pos, Some(format!("use \\end{{{env}}}")));
        }
        out.push(Node::Array { kind, rows, delims, cols, small, hlines });
        Ok(())
    }
}

fn parse_length(s: &str) -> Option<f64> {
    let s = s.trim();
    let (num, unit) = s.split_at(s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len()));
    let v: f64 = num.trim().parse().ok()?;
    Some(match unit {
        "em" | "" => v,
        "ex" => v * 0.43,
        "pt" => v / 10.0,
        "mu" => v / 18.0,
        _ => return None,
    })
}

/// Apply a font style to the letters of a list.
fn restyle(nodes: Vec<Node>, style: FontStyle) -> Vec<Node> {
    nodes
        .into_iter()
        .map(|n| match n {
            Node::Glyph { c, class, style: s } => Node::Glyph { c, class, style: if s == FontStyle::Default { style } else { s } },
            Node::Group(v) => Node::Group(restyle(v, style)),
            Node::Scripts { base, sup, sub, limits } => Node::Scripts {
                base: Box::new(restyle(vec![*base], style).pop().unwrap()),
                sup: sup.map(|b| Box::new(restyle(vec![*b], style).pop().unwrap())),
                sub: sub.map(|b| Box::new(restyle(vec![*b], style).pop().unwrap())),
                limits,
            },
            Node::Color { color, body } => Node::Color { color, body: restyle(body, style) },
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_formulas() {
        for f in [
            r"a^2+b^2=c^2",
            r"\frac{-b \pm \sqrt{b^2-4ac}}{2a}",
            r"\sum_{i=1}^{n} i = \frac{n(n+1)}{2}",
            r"\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}",
            r"\left( \frac{a}{b} \right)^2",
            r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}",
            r"f(x) = \begin{cases} 1 & x > 0 \\ 0 & \text{otherwise} \end{cases}",
            r"\hat{x} + \vec{v} + \overline{AB}",
            r"x &= 1 \\ y &= 2",
            r"\color{red}{x} + \textcolor{blue}{y}",
            r"\lim_{h \to 0} \frac{f(x+h)-f(x)}{h}",
            r"f'(x) + f''(x)",
            r"\mathbb{R}^n \to \mathcal{L}",
        ] {
            parse(f).unwrap_or_else(|e| panic!("{f}: {e}"));
        }
    }

    #[test]
    fn unknown_command_names_it_and_its_position() {
        let e = parse(r"x + \alpah").unwrap_err();
        assert!(e.msg.contains("\\alpah"), "{e}");
        assert_eq!(e.pos, 4);
        assert_eq!(e.hint.as_deref(), Some("did you mean \\alpha?"));
    }

    #[test]
    fn structural_errors() {
        assert!(parse(r"\frac{a}").is_err());
        assert!(parse(r"{x").unwrap_err().msg.contains("missing closing brace"));
        assert!(parse(r"\left( x").is_err());
        assert!(parse(r"x^2^3").unwrap_err().msg.contains("double superscript"));
        assert!(parse(r"\begin{foo}x\end{foo}").unwrap_err().msg.contains("unknown environment"));
        assert!(parse(r"\begin{pmatrix} 1 \end{bmatrix}").is_err());
    }
}
