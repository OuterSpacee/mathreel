//! Tokenizer for the scene language.

use super::error::ScriptError;

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    // keywords
    Fn,
    Return,
    For,
    In,
    If,
    Else,
    And,
    Or,
    Not,
    True,
    False,
    // punctuation
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Dot,
    DotDot,
    Assign,
    Arrow,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Newline,
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub line: usize,
    pub col: usize,
}

pub fn describe(t: &Tok) -> String {
    match t {
        Tok::Num(n) => format!("number {n}"),
        Tok::Str(_) => "a string".into(),
        Tok::Ident(s) => format!("'{s}'"),
        Tok::Newline => "end of line".into(),
        Tok::Eof => "end of script".into(),
        other => format!("'{}'", symbol(other)),
    }
}

fn symbol(t: &Tok) -> &'static str {
    match t {
        Tok::Fn => "fn",
        Tok::Return => "return",
        Tok::For => "for",
        Tok::In => "in",
        Tok::If => "if",
        Tok::Else => "else",
        Tok::And => "and",
        Tok::Or => "or",
        Tok::Not => "not",
        Tok::True => "true",
        Tok::False => "false",
        Tok::LParen => "(",
        Tok::RParen => ")",
        Tok::LBracket => "[",
        Tok::RBracket => "]",
        Tok::LBrace => "{",
        Tok::RBrace => "}",
        Tok::Comma => ",",
        Tok::Dot => ".",
        Tok::DotDot => "..",
        Tok::Assign => "=",
        Tok::Arrow => "=>",
        Tok::Plus => "+",
        Tok::Minus => "-",
        Tok::Star => "*",
        Tok::Slash => "/",
        Tok::Percent => "%",
        Tok::Caret => "^",
        Tok::Eq => "==",
        Tok::Ne => "!=",
        Tok::Lt => "<",
        Tok::Le => "<=",
        Tok::Gt => ">",
        Tok::Ge => ">=",
        _ => "?",
    }
}

pub fn lex(src: &str) -> Result<Vec<Token>, ScriptError> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line = 1;
    let mut col = 1;
    // bracket depth: newlines inside () and [] are ignored
    let mut depth: Vec<char> = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        let (tl, tc) = (line, col);
        let push = |out: &mut Vec<Token>, tok: Tok| out.push(Token { tok, line: tl, col: tc });
        if c == '\n' {
            if depth.iter().all(|d| *d == '{') {
                push(&mut out, Tok::Newline);
            }
            i += 1;
            line += 1;
            col = 1;
            continue;
        }
        if c == '\r' || c == ' ' || c == '\t' {
            i += 1;
            col += 1;
            continue;
        }
        if c == '#' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == ';' {
            push(&mut out, Tok::Newline);
            i += 1;
            col += 1;
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit()) {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
                i += 1;
            }
            if i + 1 < chars.len() && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            } else if i < chars.len() && chars[i] == '.' && !(i + 1 < chars.len() && chars[i + 1] == '.') {
                // "1." is a number
                i += 1;
            }
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                    j += 1;
                }
                if j < chars.len() && chars[j].is_ascii_digit() {
                    i = j;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            let text: String = chars[start..i].iter().filter(|c| **c != '_').collect();
            let v: f64 = text.parse().map_err(|_| ScriptError::new(tl, tc, format!("invalid number '{text}'"), None))?;
            col += i - start;
            push(&mut out, Tok::Num(v));
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            col += i - start;
            let tok = match word.as_str() {
                "fn" | "def" => Tok::Fn,
                "return" => Tok::Return,
                "for" => Tok::For,
                "in" => Tok::In,
                "if" => Tok::If,
                "else" => Tok::Else,
                "and" => Tok::And,
                "or" => Tok::Or,
                "not" => Tok::Not,
                "true" => Tok::True,
                "false" => Tok::False,
                _ => Tok::Ident(word),
            };
            push(&mut out, tok);
            continue;
        }
        if c == '"' || c == '\'' {
            // Strings are raw (no escapes) so TeX can be written naturally; only \" and \'
            // (matching the quote) are unescaped. Triple quotes allow multi-line text.
            let q = c;
            let triple = i + 2 < chars.len() && chars[i + 1] == q && chars[i + 2] == q;
            let mut j = i + if triple { 3 } else { 1 };
            let mut s = String::new();
            let (mut l2, mut c2) = (line, col + if triple { 3 } else { 1 });
            loop {
                if j >= chars.len() {
                    return Err(ScriptError::new(tl, tc, "unterminated string".into(), Some(format!("close the string with {q}"))));
                }
                let ch = chars[j];
                if triple {
                    if ch == q && j + 2 < chars.len() && chars[j + 1] == q && chars[j + 2] == q {
                        j += 3;
                        c2 += 3;
                        break;
                    }
                } else {
                    if ch == q {
                        j += 1;
                        c2 += 1;
                        break;
                    }
                    if ch == '\n' {
                        return Err(ScriptError::new(
                            tl,
                            tc,
                            "unterminated string".into(),
                            Some(format!("close the string with {q} on the same line, or use triple quotes for multi-line text")),
                        ));
                    }
                }
                if ch == '\\' && j + 1 < chars.len() && chars[j + 1] == q {
                    s.push(q);
                    j += 2;
                    c2 += 2;
                    continue;
                }
                s.push(ch);
                if ch == '\n' {
                    l2 += 1;
                    c2 = 1;
                } else {
                    c2 += 1;
                }
                j += 1;
            }
            push(&mut out, Tok::Str(s));
            i = j;
            line = l2;
            col = c2;
            continue;
        }
        let two = if i + 1 < chars.len() { Some(chars[i + 1]) } else { None };
        let (tok, n) = match (c, two) {
            ('=', Some('=')) => (Tok::Eq, 2),
            ('=', Some('>')) => (Tok::Arrow, 2),
            ('!', Some('=')) => (Tok::Ne, 2),
            ('<', Some('=')) => (Tok::Le, 2),
            ('>', Some('=')) => (Tok::Ge, 2),
            ('.', Some('.')) => (Tok::DotDot, 2),
            ('*', Some('*')) => (Tok::Caret, 2),
            ('=', _) => (Tok::Assign, 1),
            ('<', _) => (Tok::Lt, 1),
            ('>', _) => (Tok::Gt, 1),
            ('.', _) => (Tok::Dot, 1),
            ('(', _) => (Tok::LParen, 1),
            (')', _) => (Tok::RParen, 1),
            ('[', _) => (Tok::LBracket, 1),
            (']', _) => (Tok::RBracket, 1),
            ('{', _) => (Tok::LBrace, 1),
            ('}', _) => (Tok::RBrace, 1),
            (',', _) => (Tok::Comma, 1),
            ('+', _) => (Tok::Plus, 1),
            ('-', _) => (Tok::Minus, 1),
            ('*', _) => (Tok::Star, 1),
            ('/', _) => (Tok::Slash, 1),
            ('%', _) => (Tok::Percent, 1),
            ('^', _) => (Tok::Caret, 1),
            ('!', _) => (Tok::Not, 1),
            _ => {
                return Err(ScriptError::new(tl, tc, format!("unexpected character '{c}'"), None));
            }
        };
        match tok {
            Tok::LParen => depth.push('('),
            Tok::LBracket => depth.push('['),
            Tok::LBrace => depth.push('{'),
            Tok::RParen | Tok::RBracket | Tok::RBrace => {
                depth.pop();
            }
            _ => {}
        }
        push(&mut out, tok);
        i += n;
        col += n;
    }
    out.push(Token { tok: Tok::Newline, line, col });
    out.push(Token { tok: Tok::Eof, line, col });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lexes_basics() {
        let t = lex("x = circle(1.5, at=(0, -2)) # hi\nplay(write(x))").unwrap();
        assert!(matches!(t[0].tok, Tok::Ident(ref s) if s == "x"));
        assert!(t.iter().any(|t| t.tok == Tok::Newline));
        let s = lex(r#"tex("\frac{a}{b} \\ c")"#).unwrap();
        assert!(matches!(&s[2].tok, Tok::Str(v) if v == r"\frac{a}{b} \\ c"));
    }
    #[test]
    fn newlines_inside_parens_are_ignored() {
        let t = lex("f(1,\n 2)").unwrap();
        assert_eq!(t.iter().filter(|t| t.tok == Tok::Newline).count(), 1);
    }
    #[test]
    fn reports_position() {
        let e = lex("x = 1\ny = \"abc").unwrap_err();
        assert_eq!((e.line, e.col), (2, 5));
    }
}
