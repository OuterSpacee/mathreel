//! Recursive-descent parser for the scene language.

use super::ast::*;
use super::error::ScriptError;
use super::lexer::{describe, Tok, Token};
use std::rc::Rc;

pub struct Parser {
    toks: Vec<Token>,
    i: usize,
}

type R<T> = Result<T, ScriptError>;

pub fn parse(src: &str) -> R<Vec<Stmt>> {
    let toks = super::lexer::lex(src)?;
    let mut p = Parser { toks, i: 0 };
    p.block_items(false)
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.i].tok
    }
    fn peek_at(&self, k: usize) -> &Tok {
        &self.toks[(self.i + k).min(self.toks.len() - 1)].tok
    }
    fn pos(&self) -> (usize, usize) {
        (self.toks[self.i].line, self.toks[self.i].col)
    }
    fn next(&mut self) -> Token {
        let t = self.toks[self.i].clone();
        if self.i + 1 < self.toks.len() {
            self.i += 1;
        }
        t
    }
    fn err<T>(&self, msg: String, hint: Option<String>) -> R<T> {
        let (l, c) = self.pos();
        Err(ScriptError::new(l, c, msg, hint))
    }
    fn expect(&mut self, t: Tok, what: &str) -> R<Token> {
        if *self.peek() == t {
            Ok(self.next())
        } else {
            self.err(format!("expected {what}, found {}", describe(self.peek())), None)
        }
    }
    fn skip_newlines(&mut self) {
        while *self.peek() == Tok::Newline {
            self.next();
        }
    }

    /// Statements until `}` (if `braced`) or end of input.
    fn block_items(&mut self, braced: bool) -> R<Vec<Stmt>> {
        let mut out = Vec::new();
        loop {
            self.skip_newlines();
            match self.peek() {
                Tok::Eof => {
                    if braced {
                        return self.err("missing '}' to close the block".into(), Some("add '}'".into()));
                    }
                    return Ok(out);
                }
                Tok::RBrace => {
                    if braced {
                        self.next();
                        return Ok(out);
                    }
                    return self.err("unexpected '}'".into(), Some("remove it or add a matching '{'".into()));
                }
                _ => {
                    out.push(self.statement()?);
                    match self.peek() {
                        Tok::Newline | Tok::Eof | Tok::RBrace => {}
                        other => {
                            return self.err(
                                format!("expected end of line, found {}", describe(other)),
                                Some("put one statement per line, or separate statements with ';'".into()),
                            )
                        }
                    }
                }
            }
        }
    }

    fn block(&mut self) -> R<Vec<Stmt>> {
        self.skip_newlines_before_brace();
        self.expect(Tok::LBrace, "'{'")?;
        self.block_items(true)
    }

    fn skip_newlines_before_brace(&mut self) {
        let mut k = 0;
        while *self.peek_at(k) == Tok::Newline {
            k += 1;
        }
        if *self.peek_at(k) == Tok::LBrace {
            self.skip_newlines();
        }
    }

    fn statement(&mut self) -> R<Stmt> {
        let (line, col) = self.pos();
        let kind = match self.peek().clone() {
            Tok::Fn => {
                self.next();
                let name = match self.next().tok {
                    Tok::Ident(s) => s,
                    other => return Err(ScriptError::new(line, col, format!("expected a function name after 'fn', found {}", describe(&other)), None)),
                };
                self.expect(Tok::LParen, "'(' after the function name")?;
                let params = self.params(Tok::RParen)?;
                let body = if *self.peek() == Tok::Assign {
                    self.next();
                    FnBody::Expr(self.expr()?)
                } else {
                    FnBody::Block(self.block()?)
                };
                StmtKind::Fn(Rc::new(FnDef { name, params, body, line }))
            }
            Tok::Return => {
                self.next();
                if matches!(self.peek(), Tok::Newline | Tok::RBrace | Tok::Eof) {
                    StmtKind::Return(None)
                } else {
                    StmtKind::Return(Some(self.expr()?))
                }
            }
            Tok::For => {
                self.next();
                let var = match self.next().tok {
                    Tok::Ident(s) => s,
                    other => {
                        return Err(ScriptError::new(
                            line,
                            col,
                            format!("expected a loop variable, found {}", describe(&other)),
                            Some("for i in 0..5 { ... }".into()),
                        ))
                    }
                };
                self.expect(Tok::In, "'in'")?;
                let it = self.expr()?;
                let body = self.block()?;
                StmtKind::For(var, it, body)
            }
            Tok::If => {
                self.next();
                let mut arms = Vec::new();
                let cond = self.expr()?;
                let body = self.block()?;
                arms.push((cond, body));
                let mut els = None;
                loop {
                    // allow "else" on the next line
                    let mut k = 0;
                    while *self.peek_at(k) == Tok::Newline {
                        k += 1;
                    }
                    if *self.peek_at(k) != Tok::Else {
                        break;
                    }
                    self.skip_newlines();
                    self.next();
                    if *self.peek() == Tok::If {
                        self.next();
                        let c = self.expr()?;
                        let b = self.block()?;
                        arms.push((c, b));
                    } else {
                        els = Some(self.block()?);
                        break;
                    }
                }
                StmtKind::If(arms, els)
            }
            Tok::Ident(name) if (name == "par" || name == "seq") && *self.peek_at(1) == Tok::LBrace => {
                self.next();
                let body = self.block()?;
                if name == "par" {
                    StmtKind::Par(body)
                } else {
                    StmtKind::Seq(body)
                }
            }
            Tok::Ident(name) if *self.peek_at(1) == Tok::Assign => {
                self.next();
                self.next();
                let e = self.expr()?;
                StmtKind::Assign(name, e)
            }
            _ => StmtKind::Expr(self.expr()?),
        };
        Ok(Stmt { kind, line, col })
    }

    fn params(&mut self, close: Tok) -> R<Vec<Param>> {
        let mut out = Vec::new();
        if *self.peek() == close {
            self.next();
            return Ok(out);
        }
        loop {
            let name = match self.next().tok {
                Tok::Ident(s) => s,
                other => return self.err(format!("expected a parameter name, found {}", describe(&other)), None),
            };
            let default = if *self.peek() == Tok::Assign {
                self.next();
                Some(self.expr()?)
            } else {
                None
            };
            out.push(Param { name, default });
            match self.next().tok {
                Tok::Comma => continue,
                t if t == close => return Ok(out),
                other => return self.err(format!("expected ',' or ')', found {}", describe(&other)), None),
            }
        }
    }

    pub fn expr(&mut self) -> R<Expr> {
        // lambda: ident => expr
        if let Tok::Ident(name) = self.peek().clone() {
            if *self.peek_at(1) == Tok::Arrow {
                let (line, col) = self.pos();
                self.next();
                self.next();
                let body = self.expr()?;
                return Ok(Expr {
                    kind: ExprKind::Lambda(Rc::new(FnDef {
                        name: "lambda".into(),
                        params: vec![Param { name, default: None }],
                        body: FnBody::Expr(body),
                        line,
                    })),
                    line,
                    col,
                });
            }
        }
        self.range()
    }

    fn range(&mut self) -> R<Expr> {
        let a = self.or()?;
        if *self.peek() == Tok::DotDot {
            let (line, col) = (a.line, a.col);
            self.next();
            let b = self.or()?;
            return Ok(Expr { kind: ExprKind::Range(Box::new(a), Box::new(b)), line, col });
        }
        Ok(a)
    }

    fn bin(&mut self, ops: &[(Tok, BinOp)], next: fn(&mut Parser) -> R<Expr>) -> R<Expr> {
        let mut a = next(self)?;
        while let Some(op) = ops.iter().find(|(t, _)| t == self.peek()).map(|x| x.1) {
            self.next();
            let b = next(self)?;
            let (line, col) = (a.line, a.col);
            a = Expr { kind: ExprKind::Binary(op, Box::new(a), Box::new(b)), line, col };
        }
        Ok(a)
    }

    fn or(&mut self) -> R<Expr> {
        self.bin(&[(Tok::Or, BinOp::Or)], Parser::and)
    }
    fn and(&mut self) -> R<Expr> {
        self.bin(&[(Tok::And, BinOp::And)], Parser::not)
    }
    fn not(&mut self) -> R<Expr> {
        if *self.peek() == Tok::Not {
            let (line, col) = self.pos();
            self.next();
            let e = self.not()?;
            return Ok(Expr { kind: ExprKind::Unary(UnOp::Not, Box::new(e)), line, col });
        }
        self.cmp()
    }
    fn cmp(&mut self) -> R<Expr> {
        self.bin(
            &[(Tok::Eq, BinOp::Eq), (Tok::Ne, BinOp::Ne), (Tok::Lt, BinOp::Lt), (Tok::Le, BinOp::Le), (Tok::Gt, BinOp::Gt), (Tok::Ge, BinOp::Ge)],
            Parser::add,
        )
    }
    fn add(&mut self) -> R<Expr> {
        self.bin(&[(Tok::Plus, BinOp::Add), (Tok::Minus, BinOp::Sub)], Parser::mul)
    }
    fn mul(&mut self) -> R<Expr> {
        self.bin(&[(Tok::Star, BinOp::Mul), (Tok::Slash, BinOp::Div), (Tok::Percent, BinOp::Mod)], Parser::unary)
    }
    fn unary(&mut self) -> R<Expr> {
        if *self.peek() == Tok::Minus {
            let (line, col) = self.pos();
            self.next();
            let e = self.unary()?;
            return Ok(Expr { kind: ExprKind::Unary(UnOp::Neg, Box::new(e)), line, col });
        }
        if *self.peek() == Tok::Plus {
            self.next();
            return self.unary();
        }
        self.power()
    }
    fn power(&mut self) -> R<Expr> {
        let a = self.postfix()?;
        if *self.peek() == Tok::Caret {
            self.next();
            let b = self.unary()?; // right associative, allows 2^-x
            let (line, col) = (a.line, a.col);
            return Ok(Expr { kind: ExprKind::Binary(BinOp::Pow, Box::new(a), Box::new(b)), line, col });
        }
        Ok(a)
    }

    fn postfix(&mut self) -> R<Expr> {
        let mut e = self.primary()?;
        loop {
            match self.peek() {
                Tok::LParen => {
                    self.next();
                    let args = self.args()?;
                    let (line, col) = (e.line, e.col);
                    e = Expr { kind: ExprKind::Call(Box::new(e), args), line, col };
                }
                Tok::LBracket => {
                    self.next();
                    let idx = self.expr()?;
                    self.expect(Tok::RBracket, "']'")?;
                    let (line, col) = (e.line, e.col);
                    e = Expr { kind: ExprKind::Index(Box::new(e), Box::new(idx)), line, col };
                }
                Tok::Dot => {
                    self.next();
                    let name = match self.next().tok {
                        Tok::Ident(s) => s,
                        other => return self.err(format!("expected a property name after '.', found {}", describe(&other)), None),
                    };
                    let (line, col) = (e.line, e.col);
                    e = Expr { kind: ExprKind::Member(Box::new(e), name), line, col };
                }
                _ => break,
            }
        }
        Ok(e)
    }

    fn args(&mut self) -> R<Vec<Arg>> {
        let mut out: Vec<Arg> = Vec::new();
        if *self.peek() == Tok::RParen {
            self.next();
            return Ok(out);
        }
        loop {
            let named = matches!(self.peek(), Tok::Ident(_)) && *self.peek_at(1) == Tok::Assign;
            let arg = if named {
                let name = match self.next().tok {
                    Tok::Ident(s) => s,
                    _ => unreachable!(),
                };
                self.next();
                Arg { name: Some(name), value: self.expr()? }
            } else {
                if out.iter().any(|a| a.name.is_some()) {
                    return self.err("positional argument after a named argument".into(), Some("put positional arguments first".into()));
                }
                Arg { name: None, value: self.expr()? }
            };
            out.push(arg);
            match self.next().tok {
                Tok::Comma => {
                    if *self.peek() == Tok::RParen {
                        self.next();
                        return Ok(out);
                    }
                }
                Tok::RParen => return Ok(out),
                other => {
                    return self.err(
                        format!("expected ',' or ')' in the argument list, found {}", describe(&other)),
                        Some("check for a missing comma or parenthesis".into()),
                    )
                }
            }
        }
    }

    fn primary(&mut self) -> R<Expr> {
        let (line, col) = self.pos();
        let t = self.next();
        let kind = match t.tok {
            Tok::Num(v) => ExprKind::Num(v),
            Tok::Str(s) => ExprKind::Str(Rc::from(s.as_str())),
            Tok::True => ExprKind::Bool(true),
            Tok::False => ExprKind::Bool(false),
            Tok::Ident(s) => ExprKind::Ident(s),
            Tok::LParen => {
                // (a, b) => expr lambda with several parameters
                if self.is_lambda_params() {
                    let params = self.params(Tok::RParen)?;
                    self.expect(Tok::Arrow, "'=>'")?;
                    let body = self.expr()?;
                    return Ok(Expr { kind: ExprKind::Lambda(Rc::new(FnDef { name: "lambda".into(), params, body: FnBody::Expr(body), line })), line, col });
                }
                let first = self.expr()?;
                if *self.peek() == Tok::Comma {
                    let mut items = vec![first];
                    while *self.peek() == Tok::Comma {
                        self.next();
                        if *self.peek() == Tok::RParen {
                            break;
                        }
                        items.push(self.expr()?);
                    }
                    self.expect(Tok::RParen, "')'")?;
                    ExprKind::Tuple(items)
                } else {
                    self.expect(Tok::RParen, "')'")?;
                    return Ok(first);
                }
            }
            Tok::LBracket => {
                let mut items = Vec::new();
                if *self.peek() != Tok::RBracket {
                    loop {
                        items.push(self.expr()?);
                        if *self.peek() == Tok::Comma {
                            self.next();
                            if *self.peek() == Tok::RBracket {
                                break;
                            }
                            continue;
                        }
                        break;
                    }
                }
                self.expect(Tok::RBracket, "']'")?;
                ExprKind::List(items)
            }
            other => {
                let hint = match other {
                    Tok::Newline | Tok::Eof => Some("the expression is incomplete".to_string()),
                    Tok::Assign => Some("use '==' to compare, or 'name = value' on its own line to assign".to_string()),
                    _ => None,
                };
                return Err(ScriptError::new(line, col, format!("expected a value, found {}", describe(&other)), hint));
            }
        };
        Ok(Expr { kind, line, col })
    }

    /// After '(' : is this `(a, b) => ...`?
    fn is_lambda_params(&self) -> bool {
        let mut k = 0;
        if *self.peek_at(0) == Tok::RParen {
            return *self.peek_at(1) == Tok::Arrow;
        }
        loop {
            if !matches!(self.peek_at(k), Tok::Ident(_)) {
                return false;
            }
            k += 1;
            match self.peek_at(k) {
                Tok::Comma => k += 1,
                Tok::RParen => return *self.peek_at(k + 1) == Tok::Arrow,
                _ => return false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_program() {
        let src = r#"
scene(aspect="16:9")
r = 2
fn label(p, s="x") {
  return tex(s, at=p + (0, 0.4))
}
c = circle(r, at=(0, 0), color=blue)
for i in 0..3 {
  play(fade_in(c), duration=0.5)
}
if r > 1 { wait(1) } else { wait(2) }
par {
  write(c)
  seq { wait(0.5); fade_out(c) }
}
f = x => x^2 - 1
g = (x, y) => (y, -x)
"#;
        let s = parse(src).unwrap();
        assert_eq!(s.len(), 9);
    }
    #[test]
    fn error_has_position_and_hint() {
        let e = parse("c = circle(1 at=(0,0))").unwrap_err();
        assert_eq!(e.line, 1);
        assert!(e.msg.contains("expected ',' or ')'"), "{}", e.msg);
        let e = parse("x = \n").unwrap_err();
        assert!(e.hint.unwrap().contains("incomplete"));
    }
    #[test]
    fn power_binds_tighter_than_unary_minus() {
        let s = parse("x = -2^2").unwrap();
        match &s[0].kind {
            StmtKind::Assign(_, e) => assert!(matches!(e.kind, ExprKind::Unary(UnOp::Neg, _))),
            _ => panic!(),
        }
    }
}
