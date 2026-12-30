
pub type At = (usize, usize);
#[derive(Debug, Clone, PartialEq)]
pub struct Fault {
    pub at: At,
    pub text: String,
}
pub fn fault<T>(at: At, text: impl Into<String>) -> Result<T, Fault> {
    Err(Fault { at, text: text.into() })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lit {
    Int,
    Dec,
    Color,
    Time,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Num(f64, Lit),
    Str(String),
    Id(String),
    Sym(&'static str),
    End,
    Eof,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
}
#[derive(Debug, Clone)]
pub struct Ex {
    pub at: At,
    pub k: Kd,
}
#[derive(Debug, Clone)]
pub enum Kd {
    Num(f64, Lit),
    Str(String),
    Id(String),
    Neg(Box<Ex>),
    Not(Box<Ex>),
    Bin(Op, Box<Ex>, Box<Ex>),
    Pick(Box<Ex>, Box<Ex>, Box<Ex>),
    Back(Box<Ex>, Box<Ex>),
    Call(String, Vec<(Option<String>, Ex)>),
}
#[derive(Debug, Clone)]
pub enum St {
    Set(At, String, Option<Op>, bool, Ex),
    Do(Ex),
    If(Ex, Vec<St>, Vec<St>),
    For(At, String, Ex, Ex, Option<Ex>, Vec<St>),
    While(Ex, Vec<St>),
    Break(At),
    Next(At),
    Return(At, Option<Ex>),
    Fun(At, String, Vec<String>, Vec<St>),
}

pub const KEYS: [&str; 15] = ["if", "else", "for", "to", "step", "while", "break", "continue", "function", "return", "var", "and", "or", "not", "in"];
const SYMS: [&str; 32] = [
    "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "+", "-", "*", "/", "%", "^", "<", ">", "=", "!", "?", ":", "(", ")", "[", "]", "{", "}", ",", ";", "\u{2264}", "\u{2265}",
];

pub fn lex(src: &str) -> Result<Vec<(Tok, At)>, Fault> {
    let mut v: Vec<(Tok, At)> = vec![];
    let (mut open, mut asks) = (0usize, 0usize);
    let mut last = 1;
    for (ln, line) in src.lines().enumerate() {
        last = ln + 1;
        let c: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < c.len() {
            let at = (ln + 1, i + 1);
            let run = |from: usize, f: &dyn Fn(char) -> bool| c[from..].iter().take_while(|x| f(**x)).count();
            match c[i] {
                ' ' | '\t' | '\r' | '\u{feff}' => i += 1,
                '/' if c.get(i + 1) == Some(&'/') => break,
                '"' => {
                    let n = run(i + 1, &|x| x != '"');
                    if i + 1 + n >= c.len() {
                        return fault(at, "the text is not closed with \"");
                    }
                    v.push((Tok::Str(c[i + 1..i + 1 + n].iter().collect()), at));
                    i += n + 2;
                }
                '#' => {
                    let n = run(i + 1, &|x| x.is_ascii_hexdigit());
                    let s: String = c[i + 1..i + 1 + n].iter().collect();
                    if n != 6 {
                        return fault(at, "a colour is written with six digits, like #2be3a0");
                    }
                    v.push((Tok::Num(u32::from_str_radix(&s, 16).unwrap_or(0) as f64, Lit::Color), at));
                    i += 7;
                }
                x if x.is_ascii_digit() || x == '.' && c.get(i + 1).is_some_and(char::is_ascii_digit) => {
                    let n = run(i, &|x| x.is_ascii_digit());
                    let m = if c.get(i + n) == Some(&':') { run(i + n + 1, &|x| x.is_ascii_digit()) } else { 0 };
                    let num = |a: usize, b: usize| c[a..b].iter().collect::<String>();
                    if asks == 0 && (1..=2).contains(&n) && m == 2 {
                        let (h, min): (f64, f64) = (num(i, i + n).parse().unwrap_or(99.0), num(i + n + 1, i + n + 3).parse().unwrap_or(99.0));
                        if h > 23.0 || min > 59.0 {
                            return fault(at, "this is no time of the day");
                        }
                        v.push((Tok::Num(h * 3600.0 + min * 60.0, Lit::Time), at));
                        i += n + 3;
                        continue;
                    }
                    let dot = c.get(i + n) == Some(&'.');
                    let k = if dot { n + 1 + run(i + n + 1, &|x| x.is_ascii_digit()) } else { n };
                    let Ok(x) = num(i, i + k).parse::<f64>() else { return fault(at, "this number is not valid") };
                    v.push((Tok::Num(x, if dot { Lit::Dec } else { Lit::Int }), at));
                    i += k;
                }
                x if x.is_alphabetic() || x == '_' => {
                    let mut n = run(i, &|x| x.is_alphanumeric() || x == '_');
                    while c.get(i + n) == Some(&'.') && c.get(i + n + 1).is_some_and(|x| x.is_alphabetic()) {
                        n += 1 + run(i + n + 1, &|x| x.is_alphanumeric() || x == '_');
                    }
                    v.push((Tok::Id(c[i..i + n].iter().collect()), at));
                    i += n;
                }
                _ => {
                    let rest: String = c[i..(i + 2).min(c.len())].iter().collect();
                    let Some(s) = SYMS.iter().find(|s| rest.starts_with(**s)) else { return fault(at, format!("'{}' has no meaning here", c[i])) };
                    i += s.chars().count();
                    match *s {
                        "(" | "[" => open += 1,
                        ")" | "]" => open = open.saturating_sub(1),
                        "?" => asks += 1,
                        ":" => asks = asks.saturating_sub(1),
                        _ => {}
                    }
                    v.push((match *s { ";" => Tok::End, "\u{2264}" => Tok::Sym("<="), "\u{2265}" => Tok::Sym(">="), s => Tok::Sym(s) }, at));
                }
            }
        }
        let on = match v.last() { Some((Tok::Sym(s), _)) => !matches!(*s, ")" | "]" | "{" | "}"), Some((Tok::Id(s), _)) => matches!(s.as_str(), "and" | "or" | "not"), _ => false };
        if open == 0 && !on {
            v.push((Tok::End, (ln + 1, c.len() + 1)));
            asks = 0;
        }
    }
    v.push((Tok::Eof, (last, 1)));
    Ok(v)
}

struct P {
    v: Vec<(Tok, At)>,
    i: usize,
    deep: usize,
    links: usize,
}
impl P {
    fn tok(&self) -> &Tok {
        &self.v[self.i].0
    }
    fn at(&self) -> At {
        self.v[self.i].1
    }
    fn sym(&mut self, s: &str) -> bool {
        let hit = matches!(self.tok(), Tok::Sym(x) if *x == s);
        self.i += hit as usize;
        hit
    }
    fn word(&mut self, s: &str) -> bool {
        let hit = matches!(self.tok(), Tok::Id(x) if x == s);
        self.i += hit as usize;
        hit
    }
    fn need(&mut self, s: &str) -> Result<(), Fault> {
        if self.sym(s) { Ok(()) } else { fault(self.at(), format!("'{s}' expected, but there is {}", self.now())) }
    }
    fn now(&self) -> String {
        match self.tok() {
            Tok::Num(..) => "a number".into(),
            Tok::Str(s) => format!("\"{s}\""),
            Tok::Id(s) => format!("'{s}'"),
            Tok::Sym(s) => format!("'{s}'"),
            Tok::End => "the end of the line".into(),
            Tok::Eof => "the end of the script".into(),
        }
    }
    fn ends(&mut self) {
        while *self.tok() == Tok::End {
            self.i += 1;
        }
    }
    fn name(&mut self) -> Result<String, Fault> {
        match self.tok().clone() {
            Tok::Id(s) if !KEYS.contains(&s.as_str()) => {
                self.i += 1;
                Ok(s)
            }
            _ => fault(self.at(), format!("a name expected, but there is {}", self.now())),
        }
    }
    fn down<T>(&mut self, f: impl FnOnce(&mut P) -> Result<T, Fault>) -> Result<T, Fault> {
        if self.deep > 60 {
            return fault(self.at(), "too many brackets in each other");
        }
        self.deep += 1;
        let r = f(self);
        self.deep -= 1;
        r
    }
    fn link(&mut self) -> Result<(), Fault> {
        self.links += 1;
        if self.links > 400 { return fault(self.at(), "this line is too long: keep parts of it in names"); }
        Ok(())
    }
    fn block(&mut self) -> Result<Vec<St>, Fault> {
        self.ends();
        let from = self.at();
        self.need("{")?;
        let mut v = vec![];
        loop {
            self.ends();
            if self.sym("}") {
                return Ok(v);
            }
            if *self.tok() == Tok::Eof {
                return fault(from, "this { has no }");
            }
            v.push(self.down(P::stmt)?);
        }
    }
    fn stmt(&mut self) -> Result<St, Fault> {
        self.links = 0;
        let at = self.at();
        let next = self.v.get(self.i + 1).map(|t| t.0.clone());
        let s = match self.tok().clone() {
            Tok::Id(w) => match w.as_str() {
                "if" => {
                    self.i += 1;
                    return self.branch();
                }
                "for" => {
                    self.i += 1;
                    let n = self.name()?;
                    self.need("=")?;
                    let a = self.expr()?;
                    if !self.word("to") {
                        return fault(self.at(), "a loop is written: for i = 0 to 10 { ... }");
                    }
                    let b = self.expr()?;
                    let c = if self.word("step") { Some(self.expr()?) } else { None };
                    return Ok(St::For(at, n, a, b, c, self.block()?));
                }
                "while" => {
                    self.i += 1;
                    let e = self.expr()?;
                    return Ok(St::While(e, self.block()?));
                }
                "function" => {
                    self.i += 1;
                    let n = self.name()?;
                    self.need("(")?;
                    let mut p = vec![];
                    while !self.sym(")") {
                        if !p.is_empty() {
                            self.need(",")?;
                        }
                        p.push(self.name()?);
                    }
                    return Ok(St::Fun(at, n, p, self.block()?));
                }
                "var" => {
                    self.i += 1;
                    let n = self.name()?;
                    self.need("=")?;
                    St::Set(at, n, None, true, self.expr()?)
                }
                "return" => {
                    self.i += 1;
                    let none = matches!(self.tok(), Tok::End | Tok::Eof | Tok::Sym("}"));
                    St::Return(at, if none { None } else { Some(self.expr()?) })
                }
                "break" => {
                    self.i += 1;
                    St::Break(at)
                }
                "continue" => {
                    self.i += 1;
                    St::Next(at)
                }
                "else" => return fault(at, "this else has no if before it"),
                _ => match next {
                    Some(Tok::Sym(o @ ("=" | "+=" | "-=" | "*=" | "/="))) => {
                        let n = self.name()?;
                        self.i += 1;
                        let op = match o { "+=" => Some(Op::Add), "-=" => Some(Op::Sub), "*=" => Some(Op::Mul), "/=" => Some(Op::Div), _ => None };
                        St::Set(at, n, op, false, self.expr()?)
                    }
                    _ => self.act()?,
                },
            },
            _ => self.act()?,
        };
        match self.tok() {
            Tok::End | Tok::Eof | Tok::Sym("}") => Ok(s),
            _ => fault(self.at(), format!("{} does not fit here", self.now())),
        }
    }
    fn act(&mut self) -> Result<St, Fault> {
        let e = self.expr()?;
        if matches!(e.k, Kd::Call(..)) { Ok(St::Do(e)) } else { fault(e.at, "this value is not used: keep it with name = ... or show it with plot(...)") }
    }
    fn branch(&mut self) -> Result<St, Fault> {
        let mut parts = vec![];
        let mut rest = loop {
            self.links = 0;
            let e = self.expr()?;
            parts.push((e, self.block()?));
            let back = self.i;
            self.ends();
            if !self.word("else") {
                self.i = back;
                break vec![];
            }
            if !self.word("if") { break self.block()?; }
            if parts.len() > 200 { return fault(self.at(), "more than 200 times else if in a row"); }
        };
        let first = parts.remove(0);
        for (e, a) in parts.into_iter().rev() { rest = vec![St::If(e, a, rest)]; }
        Ok(St::If(first.0, first.1, rest))
    }
    fn expr(&mut self) -> Result<Ex, Fault> {
        self.down(|p| {
            let at = p.at();
            let a = p.bin(0)?;
            if !p.sym("?") {
                return Ok(a);
            }
            let b = p.expr()?;
            p.need(":")?;
            let c = p.expr()?;
            Ok(Ex { at, k: Kd::Pick(Box::new(a), Box::new(b), Box::new(c)) })
        })
    }
    fn op(&self, level: u8) -> Option<Op> {
        let s = match self.tok() { Tok::Sym(s) => *s, Tok::Id(s) if s == "and" => "&&", Tok::Id(s) if s == "or" => "||", _ => return None };
        let (l, o) = match s {
            "||" => (0, Op::Or),
            "&&" => (1, Op::And),
            "<" => (3, Op::Lt),
            "<=" => (3, Op::Le),
            ">" => (3, Op::Gt),
            ">=" => (3, Op::Ge),
            "==" => (3, Op::Eq),
            "!=" => (3, Op::Ne),
            "+" => (4, Op::Add),
            "-" => (4, Op::Sub),
            "*" => (5, Op::Mul),
            "/" => (5, Op::Div),
            "%" => (5, Op::Mod),
            _ => return None,
        };
        (l == level).then_some(o)
    }
    fn bin(&mut self, level: u8) -> Result<Ex, Fault> {
        let at = self.at();
        if level == 2 && (self.word("not") || self.sym("!")) {
            return Ok(Ex { at, k: Kd::Not(Box::new(self.down(|p| p.bin(2))?)) });
        }
        if level == 6 {
            return self.sign();
        }
        let mut a = self.bin(level + 1)?;
        while let Some(o) = self.op(level) {
            self.link()?;
            self.i += 1;
            let b = self.bin(level + 1)?;
            a = Ex { at, k: Kd::Bin(o, Box::new(a), Box::new(b)) };
            if level == 3 && self.op(3).is_some() {
                return fault(self.at(), "two comparisons are joined with and: a < b and b < c");
            }
        }
        if level == 3 && matches!(self.tok(), Tok::Sym("=")) {
            return fault(self.at(), "equal is written with two signs: ==");
        }
        Ok(a)
    }
    fn sign(&mut self) -> Result<Ex, Fault> {
        let at = self.at();
        if self.sym("-") {
            return Ok(Ex { at, k: Kd::Neg(Box::new(self.down(P::sign)?)) });
        }
        self.sym("+");
        let a = self.post()?;
        if self.sym("^") {
            let b = self.down(P::sign)?;
            return Ok(Ex { at, k: Kd::Bin(Op::Pow, Box::new(a), Box::new(b)) });
        }
        Ok(a)
    }
    fn post(&mut self) -> Result<Ex, Fault> {
        let at = self.at();
        let mut a = self.atom()?;
        while self.sym("[") {
            self.link()?;
            let b = self.expr()?;
            self.need("]")?;
            a = Ex { at, k: Kd::Back(Box::new(a), Box::new(b)) };
        }
        Ok(a)
    }
    fn atom(&mut self) -> Result<Ex, Fault> {
        let at = self.at();
        let k = match self.tok().clone() {
            Tok::Num(v, l) => {
                self.i += 1;
                Kd::Num(v, l)
            }
            Tok::Str(s) => {
                self.i += 1;
                Kd::Str(s)
            }
            Tok::Sym("(") => {
                self.i += 1;
                let e = self.expr()?;
                self.need(")")?;
                return Ok(e);
            }
            Tok::Id(w) if !KEYS.contains(&w.as_str()) => {
                self.i += 1;
                if self.sym("(") { Kd::Call(w, self.args()?) } else { Kd::Id(w) }
            }
            _ => return fault(at, format!("a value expected, but there is {}", self.now())),
        };
        Ok(Ex { at, k })
    }
    fn args(&mut self) -> Result<Vec<(Option<String>, Ex)>, Fault> {
        let mut v = vec![];
        while !self.sym(")") {
            if !v.is_empty() {
                self.need(",")?;
            }
            let named = matches!(self.tok(), Tok::Id(_)) && matches!(self.v.get(self.i + 1), Some((Tok::Sym("="), _)));
            let n = if named { let n = self.name()?; self.i += 1; Some(n) } else { None };
            v.push((n, self.expr()?));
        }
        Ok(v)
    }
}

pub fn parse(src: &str) -> Result<Vec<St>, Fault> {
    let mut p = P { v: lex(src)?, i: 0, deep: 0, links: 0 };
    let mut v = vec![];
    loop {
        p.ends();
        match p.tok() {
            Tok::Eof => return Ok(v),
            Tok::Sym("}") => return fault(p.at(), "this } has no {"),
            _ => v.push(p.stmt()?),
        }
    }
}
