//! Minimal JSON value with a parser and a compact serializer (no dependencies).

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    /// Objects keep insertion order so output is deterministic.
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(v) => v.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn obj(pairs: Vec<(&str, Json)>) -> Json {
        Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }
    pub fn str(s: impl Into<String>) -> Json {
        Json::Str(s.into())
    }
    pub fn num(v: f64) -> Json {
        Json::Num(v)
    }

    fn write(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Num(n) => {
                if !n.is_finite() {
                    out.push_str("null");
                } else if n.fract() == 0.0 && n.abs() < 1e15 {
                    out.push_str(&format!("{}", *n as i64));
                } else {
                    let r = (n * 1e4).round() / 1e4;
                    out.push_str(&format!("{r}"));
                }
            }
            Json::Str(s) => write_str(s, out),
            Json::Arr(v) => {
                out.push('[');
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    x.write(out);
                }
                out.push(']');
            }
            Json::Obj(v) => {
                out.push('{');
                for (i, (k, x)) in v.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_str(k, out);
                    out.push(':');
                    x.write(out);
                }
                out.push('}');
            }
        }
    }

    pub fn parse(s: &str) -> Result<Json, String> {
        let b: Vec<char> = s.chars().collect();
        let mut p = 0;
        let v = parse_value(&b, &mut p)?;
        skip_ws(&b, &mut p);
        if p != b.len() {
            return Err(format!("unexpected data at position {p}"));
        }
        Ok(v)
    }
}

impl core::fmt::Display for Json {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut s = String::new();
        self.write(&mut s);
        f.write_str(&s)
    }
}

fn write_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn skip_ws(b: &[char], p: &mut usize) {
    while *p < b.len() && b[*p].is_whitespace() {
        *p += 1;
    }
}

fn parse_value(b: &[char], p: &mut usize) -> Result<Json, String> {
    skip_ws(b, p);
    if *p >= b.len() {
        return Err("unexpected end of JSON".into());
    }
    match b[*p] {
        '{' => {
            *p += 1;
            let mut v = Vec::new();
            skip_ws(b, p);
            if *p < b.len() && b[*p] == '}' {
                *p += 1;
                return Ok(Json::Obj(v));
            }
            loop {
                skip_ws(b, p);
                let k = match parse_value(b, p)? {
                    Json::Str(s) => s,
                    _ => return Err("object keys must be strings".into()),
                };
                skip_ws(b, p);
                if *p >= b.len() || b[*p] != ':' {
                    return Err("expected ':'".into());
                }
                *p += 1;
                let x = parse_value(b, p)?;
                v.push((k, x));
                skip_ws(b, p);
                if *p < b.len() && b[*p] == ',' {
                    *p += 1;
                    continue;
                }
                if *p < b.len() && b[*p] == '}' {
                    *p += 1;
                    return Ok(Json::Obj(v));
                }
                return Err("expected ',' or '}'".into());
            }
        }
        '[' => {
            *p += 1;
            let mut v = Vec::new();
            skip_ws(b, p);
            if *p < b.len() && b[*p] == ']' {
                *p += 1;
                return Ok(Json::Arr(v));
            }
            loop {
                v.push(parse_value(b, p)?);
                skip_ws(b, p);
                if *p < b.len() && b[*p] == ',' {
                    *p += 1;
                    continue;
                }
                if *p < b.len() && b[*p] == ']' {
                    *p += 1;
                    return Ok(Json::Arr(v));
                }
                return Err("expected ',' or ']'".into());
            }
        }
        '"' => {
            *p += 1;
            let mut s = String::new();
            while *p < b.len() {
                let c = b[*p];
                *p += 1;
                match c {
                    '"' => return Ok(Json::Str(s)),
                    '\\' => {
                        if *p >= b.len() {
                            break;
                        }
                        let e = b[*p];
                        *p += 1;
                        match e {
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            'r' => s.push('\r'),
                            'b' => s.push('\u{8}'),
                            'f' => s.push('\u{c}'),
                            'u' => {
                                let hex: String = b.get(*p..*p + 4).ok_or("bad \\u escape")?.iter().collect();
                                *p += 4;
                                let mut code = u32::from_str_radix(&hex, 16).map_err(|_| "bad \\u escape")?;
                                if (0xD800..0xDC00).contains(&code) && b.get(*p) == Some(&'\\') && b.get(*p + 1) == Some(&'u') {
                                    let hex2: String = b.get(*p + 2..*p + 6).ok_or("bad \\u escape")?.iter().collect();
                                    let lo = u32::from_str_radix(&hex2, 16).map_err(|_| "bad \\u escape")?;
                                    *p += 6;
                                    code = 0x10000 + ((code - 0xD800) << 10) + (lo - 0xDC00);
                                }
                                s.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                            }
                            other => s.push(other),
                        }
                    }
                    c => s.push(c),
                }
            }
            Err("unterminated string".into())
        }
        't' | 'f' | 'n' => {
            let rest: String = b[*p..(*p + 5).min(b.len())].iter().collect();
            if rest.starts_with("true") {
                *p += 4;
                Ok(Json::Bool(true))
            } else if rest.starts_with("false") {
                *p += 5;
                Ok(Json::Bool(false))
            } else if rest.starts_with("null") {
                *p += 4;
                Ok(Json::Null)
            } else {
                Err("invalid literal".into())
            }
        }
        _ => {
            let start = *p;
            while *p < b.len() && (b[*p].is_ascii_digit() || matches!(b[*p], '-' | '+' | '.' | 'e' | 'E')) {
                *p += 1;
            }
            let t: String = b[start..*p].iter().collect();
            t.parse::<f64>().map(Json::Num).map_err(|_| format!("invalid number '{t}'"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let s = r#"{"a":[1,2.5,true,null],"b":"x\"y\n","c":{}}"#;
        let v = Json::parse(s).unwrap();
        assert_eq!(v.to_string(), s);
        assert_eq!(Json::parse(r#""é""#).unwrap(), Json::Str("é".into()));
    }
}
