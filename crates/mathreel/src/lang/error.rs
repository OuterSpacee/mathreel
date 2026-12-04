//! Script errors with position, cause and a fix hint.

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptError {
    pub line: usize,
    pub col: usize,
    pub msg: String,
    pub hint: Option<String>,
}

impl ScriptError {
    pub fn new(line: usize, col: usize, msg: String, hint: Option<String>) -> ScriptError {
        ScriptError { line, col, msg, hint }
    }

    /// Human-readable report with the offending source line and a caret.
    pub fn report(&self, src: &str) -> String {
        let mut s = format!("error: {} (line {}, column {})", self.msg, self.line, self.col);
        if let Some(text) = src.lines().nth(self.line.saturating_sub(1)) {
            let num = self.line.to_string();
            s.push_str(&format!("\n {num} | {text}\n {} | {}^", " ".repeat(num.len()), " ".repeat(self.col.saturating_sub(1))));
        }
        if let Some(h) = &self.hint {
            s.push_str(&format!("\nhint: {h}"));
        }
        s
    }

    pub fn to_json(&self) -> crate::json::Json {
        use crate::json::Json;
        let mut o = vec![
            ("line".to_string(), Json::Num(self.line as f64)),
            ("column".to_string(), Json::Num(self.col as f64)),
            ("message".to_string(), Json::Str(self.msg.clone())),
        ];
        if let Some(h) = &self.hint {
            o.push(("hint".to_string(), Json::Str(h.clone())));
        }
        Json::Obj(o)
    }
}

impl core::fmt::Display for ScriptError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.msg)?;
        if let Some(h) = &self.hint {
            write!(f, " (hint: {h})")?;
        }
        Ok(())
    }
}
