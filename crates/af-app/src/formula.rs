use af_core::store::{civil, days_from_civil};
use std::cmp::Ordering::{self, *};
use std::rc::Rc;
use How::*;
use Val::*;

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Val {
    #[default]
    Blank,
    N(f64),
    S(String),
    B(bool),
    E(&'static str),
}
type R<T = Val> = Result<T, Val>;
pub const NAME: Val = E("#NAME?");
pub const REF: Val = E("#REF!");
pub const NA: Val = E("#N/A");
const DIV0: Val = E("#DIV/0!");
const VALUE: Val = E("#VALUE!");
const NUM: Val = E("#NUM!");
pub const LATER: Val = E("");
const ERRORS: [&str; 7] = ["#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A", "#NULL!"];

pub const EPOCH: f64 = 25_569.0;
const LAST_ROW: usize = 1_048_575;
const LAST_COL: usize = 701;

impl Val {
    fn n(&self) -> R<f64> {
        match self {
            N(v) => Ok(*v),
            B(b) => Ok(*b as u8 as f64),
            Blank => Ok(0.0),
            S(s) => number(s).ok_or(VALUE),
            E(_) => Err(self.clone()),
        }
    }
    pub fn num(&self) -> f64 {
        self.n().unwrap_or(f64::NAN)
    }
    pub fn text(&self) -> String {
        match self {
            Blank => String::new(),
            N(v) if v.is_nan() => "#N/A".into(),
            N(v) if *v != 0.0 && (v.abs() < 1e-7 || v.abs() >= 1e15) => {
                let s = format!("{v:.6E}");
                let (m, e) = s.split_once('E').unwrap_or((&s, "0"));
                format!("{}E{e}", m.trim_end_matches('0').trim_end_matches('.'))
            }
            N(v) => af_ui::ui::num_text(*v),
            S(s) => s.clone(),
            B(b) => if *b { "TRUE" } else { "FALSE" }.into(),
            E(e) => e.to_string(),
        }
    }
    fn yes(&self) -> R<bool> {
        match self {
            S(s) if s.trim().eq_ignore_ascii_case("TRUE") => Ok(true),
            S(s) if s.trim().eq_ignore_ascii_case("FALSE") => Ok(false),
            v => v.n().map(|x| x != 0.0 && !x.is_nan()),
        }
    }
    fn bad(&self) -> bool {
        matches!(self, E(_)) || matches!(self, N(v) if !v.is_finite())
    }
}

fn number(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() { return None; }
    if let Some(p) = s.strip_suffix('%') { return number(p).map(|v| v / 100.0); }
    let plain = |s: &str| if s.bytes().all(|c| b"0123456789.+-eE".contains(&c)) { s.parse::<f64>().ok().filter(|v| v.is_finite()) } else { None };
    if let Some(v) = plain(s) { return Some(v); }
    if s.contains(',') {
        let (w, f) = s.split_once('.').unwrap_or((s, ""));
        let mut g = w.trim_start_matches(['+', '-']).split(',');
        let ok = g.next().is_some_and(|x| (1..=3).contains(&x.len())) && g.all(|x| x.len() == 3) && !f.contains(',');
        return if ok { plain(&s.replace(',', "")) } else { None };
    }
    let (d, t) = match s.split_once(' ') { Some((d, t)) => (d, t.trim()), None if s.contains(':') => ("", s), None => (s, "") };
    let day = if d.is_empty() { 0.0 } else { crate::grid::parse_ymd(d)? + EPOCH };
    let time = if t.is_empty() { 0.0 } else if t.contains(':') { crate::grid::parse_hms(t)? / 86_400.0 } else { return None };
    Some(day + time)
}
pub fn read(t: &str) -> Val {
    let s = t.trim();
    if s.is_empty() { return Blank; }
    if let Some(v) = number(s) { return N(v); }
    if s.eq_ignore_ascii_case("TRUE") || s.eq_ignore_ascii_case("FALSE") { return B(s.len() == 4); }
    ERRORS.iter().find(|e| **e == s).map_or_else(|| S(t.into()), |e| E(*e))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Name {
    Sg(Option<u32>, u32),
    Word(String),
}
const SERIES: [&[&str]; 11] = [&["O", "OPEN"], &["H", "HIGH"], &["L", "LOW"], &["C", "CLOSE", "LAST"], &["V", "VOLUME"], &["NT", "T"], &["OHLC"], &["HLC"], &["HL"], &["BV"], &["AV"]];
impl Name {
    fn read(w: &str) -> Name {
        let sg = |w: &str| w.strip_prefix("SG")?.parse::<u32>().ok();
        if let Some(k) = SERIES.iter().position(|s| s.contains(&w)) { return Name::Sg(Some(0), k as u32 + 1); }
        if let Some(n) = sg(w) { return Name::Sg(None, n); }
        let of = || { let (id, s) = w.strip_prefix("ID")?.split_once('.')?; Some(Name::Sg(Some(id.parse().ok()?), sg(s)?)) };
        of().unwrap_or_else(|| Name::Word(w.into()))
    }
}
impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Name::Sg(None, n) => write!(f, "SG{n}"),
            Name::Sg(Some(id), n) => write!(f, "ID{id}.SG{n}"),
            Name::Word(w) => f.write_str(w),
        }
    }
}


#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ref {
    pub c: usize,
    pub r: usize,
    fix_c: bool,
    fix_r: bool,
}
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind { One, Range, Cols, Rows }
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub sheet: Option<Rc<str>>,
    pub a: Ref,
    pub b: Ref,
    kind: Kind,
}
fn part(w: &str) -> Option<(Ref, Kind)> {
    let row = |d: &str| if !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()) { d.parse::<usize>().ok()?.checked_sub(1).filter(|r| *r <= LAST_ROW) } else { None };
    let (fix, r) = w.strip_prefix('$').map_or((false, w), |r| (true, r));
    let n = r.bytes().take_while(u8::is_ascii_alphabetic).count();
    let (l, d) = r.split_at(n);
    if n == 0 { return Some((Ref { c: 0, r: row(d)?, fix_c: false, fix_r: fix }, Kind::Rows)); }
    if n > 2 || l.eq_ignore_ascii_case("SG") { return None; }
    let c = l.bytes().fold(0, |a, b| a * 26 + (b.to_ascii_uppercase() - b'A') as usize + 1) - 1;
    if d.is_empty() { return Some((Ref { c, r: 0, fix_c: fix, fix_r: false }, Kind::Cols)); }
    let (fix_r, d) = d.strip_prefix('$').map_or((false, d), |d| (true, d));
    Some((Ref { c, r: row(d)?, fix_c: fix, fix_r }, Kind::One))
}
fn link(s: &str) -> Option<(Link, usize)> {
    let b = s.as_bytes();
    let word = |i: usize| i + b.get(i..).map_or(0, |r| r.iter().take_while(|c| c.is_ascii_alphanumeric() || b"$_.".contains(c) || !c.is_ascii()).count());
    let space = |i: usize| i + b.get(i..).map_or(0, |r| r.iter().take_while(|c| **c == b' ').count());
    let (sheet, i): (Option<Rc<str>>, usize) = if *b.first()? == b'\'' {
        let n = 1 + s[1..].find('\'')?;
        if b.get(n + 1) != Some(&b'!') { return None; }
        (Some(Rc::from(&s[1..n])), n + 2)
    } else {
        let n = word(0);
        if n > 0 && b.get(n) == Some(&b'!') && b.get(n + 1) != Some(&b'=') { (Some(Rc::from(&s[..n])), n + 1) } else { (None, 0) }
    };
    let n = word(i);
    let (a, kind) = part(&s[i..n])?;
    let k = space(n);
    if b.get(k) == Some(&b':') {
        let k = space(k + 1);
        let e = word(k);
        if let Some((mut z, _)) = part(&s[k..e]).filter(|x| x.1 == kind) {
            if kind == Kind::Cols { z.r = LAST_ROW; }
            if kind == Kind::Rows { z.c = LAST_COL; }
            return Some((Link { sheet, a, b: z, kind: if kind == Kind::One { Kind::Range } else { kind } }, e));
        }
    }
    (kind == Kind::One).then_some((Link { sheet, a, b: a, kind }, n))
}
pub fn cell_ref(w: &str) -> Option<(usize, usize)> {
    part(w).filter(|p| p.1 == Kind::One).map(|p| (p.0.c, p.0.r))
}
pub fn col_name(c: usize) -> String {
    let l = |k: usize| (b'A' + k as u8) as char;
    if c < 26 { l(c).into() } else { format!("{}{}", l((c / 26 - 1).min(25)), l(c % 26)) }
}
pub fn cell_name(c: usize, r: usize) -> String {
    format!("{}{}", col_name(c), r + 1)
}
impl std::fmt::Display for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        if let Some(s) = &self.sheet {
            if s.chars().all(|c| c.is_alphanumeric() || c == '_') { write!(f, "{s}!")? } else { write!(f, "'{s}'!")? }
        }
        let one = |p: &Ref| {
            let c = format!("{}{}", if p.fix_c { "$" } else { "" }, col_name(p.c));
            let r = format!("{}{}", if p.fix_r { "$" } else { "" }, p.r + 1);
            match self.kind { Kind::Cols => c, Kind::Rows => r, _ => c + &r }
        };
        f.write_str(&one(&self.a))?;
        if self.kind != Kind::One { write!(f, ":{}", one(&self.b))?; }
        Ok(())
    }
}
impl Link {
    pub fn moved(&self, dr: i64, dc: i64) -> Option<Link> {
        let go = |v: usize, d: i64, fix: bool, last: usize| if fix { Some(v) } else { usize::try_from(v as i64 + d).ok().filter(|v| *v <= last) };
        let mut l = self.clone();
        for p in [&mut l.a, &mut l.b] {
            if self.kind != Kind::Cols { p.r = go(p.r, dr, p.fix_r, LAST_ROW)?; }
            if self.kind != Kind::Rows { p.c = go(p.c, dc, p.fix_c, LAST_COL)?; }
        }
        Some(l)
    }
    pub fn carried(&self, dr: i64, dc: i64) -> Link {
        let mut l = self.clone();
        for p in [&mut l.a, &mut l.b] { (p.r, p.c) = ((p.r as i64 + dr).max(0) as usize, (p.c as i64 + dc).max(0) as usize); }
        l
    }
    pub fn inside(&self, from: (usize, usize), to: (usize, usize)) -> bool {
        matches!(self.kind, Kind::One | Kind::Range) && [self.a, self.b].iter().all(|p| (from.0..=to.0).contains(&p.r) && (from.1..=to.1).contains(&p.c))
    }
    pub fn after(&self, row: bool, to: &dyn Fn(usize) -> Option<usize>) -> Option<Link> {
        let mut l = self.clone();
        if self.kind == Kind::Cols && row || self.kind == Kind::Rows && !row { return Some(l); }
        let (a, b) = if row { (&mut l.a.r, &mut l.b.r) } else { (&mut l.a.c, &mut l.b.c) };
        let (lo, hi) = ((*a).min(*b), (*a).max(*b));
        let (x, y) = ((lo..=hi).find_map(to)?, (lo..=hi).rev().find_map(to)?);
        (*a, *b) = if *a <= *b { (x, y) } else { (y, x) };
        Some(l)
    }
}
pub fn refs(f: &str, g: &dyn Fn(&Link) -> Option<Link>) -> String {
    if !f.starts_with('=') { return f.into(); }
    let (mut o, mut s) = (String::new(), f);
    while let Some(c) = s.chars().next() {
        let hit = link(s);
        let n = match &hit {
            _ if c == '"' => s[1..].find('"').map_or(s.len(), |k| k + 2),
            Some((_, n)) => *n,
            None => s.find(|c: char| !(c.is_alphanumeric() || "$_.".contains(c))).unwrap_or(s.len()).max(c.len_utf8()),
        };
        match hit.map(|h| (g(&h.0), h.0)) {
            Some((None, _)) => o += "#REF!",
            Some((Some(new), old)) if new != old => o += &new.to_string(),
            _ => o += &s[..n],
        }
        s = &s[n..];
    }
    o
}


#[derive(Debug, Clone)]
pub enum Expr {
    Lit(Val),
    Name(Name, i32),
    Cells(Link),
    Neg(Box<Expr>),
    Bin(char, Box<Expr>, Box<Expr>),
    Call(usize, Vec<Expr>),
}
const OPS: [(&str, u8, char); 13] = [("&", 2, '&'), (">=", 1, '≥'), ("<=", 1, '≤'), ("<>", 1, '≠'), ("!=", 1, '≠'), (">", 1, '>'), ("<", 1, '<'), ("=", 1, '='), ("+", 3, '+'), ("-", 3, '-'), ("*", 4, '*'), ("/", 4, '/'), ("^", 5, '^')];

struct P<'a> {
    s: &'a str,
    i: usize,
    deep: usize,
}
impl<'a> P<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.i..]
    }
    fn ws(&mut self) {
        self.i = self.s.len() - self.rest().trim_start().len();
    }
    fn eat(&mut self, c: char) -> bool {
        self.ws();
        let hit = self.rest().starts_with(c);
        if hit { self.i += c.len_utf8(); }
        hit
    }
    fn need(&mut self, c: char) -> Result<(), String> {
        if self.eat(c) { Ok(()) } else { Err(format!("'{c}' expected at position {}", self.i + 1)) }
    }
    fn expr(&mut self, min: u8) -> Result<Expr, String> {
        self.deep += 1;
        let r = self.chain(min);
        self.deep -= 1;
        r
    }
    fn chain(&mut self, min: u8) -> Result<Expr, String> {
        let most = |n: usize| if n > 300 { Err("the formula is too long".to_string()) } else { Ok(()) };
        most(self.deep)?;
        let mut a = self.unary()?;
        for n in 0.. {
            most(self.deep + n)?;
            self.ws();
            let Some(&(w, pr, op)) = OPS.iter().find(|o| self.rest().starts_with(o.0)).filter(|o| o.1 >= min) else { break };
            self.i += w.len();
            a = Expr::Bin(op, Box::new(a), Box::new(self.expr(pr + 1)?));
        }
        Ok(a)
    }
    fn unary(&mut self) -> Result<Expr, String> {
        let mut minus = 0;
        loop { if self.eat('-') { minus += 1; } else if !self.eat('+') { break; } }
        let mut a = self.atom()?;
        while self.eat('%') { a = Expr::Bin('/', Box::new(a), Box::new(Expr::Lit(N(100.0)))); }
        for _ in 0..if minus > 2 { 2 - minus % 2 } else { minus } { a = Expr::Neg(Box::new(a)); }
        Ok(a)
    }
    fn atom(&mut self) -> Result<Expr, String> {
        self.ws();
        let s = self.rest();
        let Some(c) = s.chars().next() else { return Err("the formula ends too early".into()) };
        if let Some(e) = ERRORS.iter().find(|e| s.starts_with(**e)) { self.i += e.len(); return Ok(Expr::Lit(E(*e))); }
        if let Some((l, n)) = link(s) {
            self.i += n;
            if l.kind == Kind::One && self.rest().trim_start().starts_with(':') { return Err("a range needs two cells, like A1:B5".into()); }
            return Ok(Expr::Cells(l));
        }
        match c {
            '(' => { self.i += 1; let e = self.expr(0)?; self.need(')')?; Ok(e) }
            '"' => {
                let (mut t, mut p) = (String::new(), &s[1..]);
                loop {
                    let n = p.find('"').ok_or("a text is not closed with \"")?;
                    t += &p[..n];
                    p = &p[n + 1..];
                    let Some(q) = p.strip_prefix('"') else { break };
                    t.push('"');
                    p = q;
                }
                self.i = self.s.len() - p.len();
                Ok(Expr::Lit(S(t)))
            }
            '0'..='9' | '.' => {
                let count = |k: usize, dot: bool| s[k..].bytes().take_while(|c| c.is_ascii_digit() || dot && *c == b'.').count();
                let mut n = count(0, true);
                if s[n..].starts_with(['e', 'E']) {
                    let k = n + 1 + s[n + 1..].starts_with(['+', '-']) as usize;
                    let d = count(k, false);
                    if d > 0 { n = k + d; }
                }
                self.i += n;
                s[..n].parse().map(|v| Expr::Lit(N(v))).map_err(|_| format!("{} is not a number", &s[..n]))
            }
            _ if c.is_ascii_alphabetic() || c == '_' => {
                let n = s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.')).unwrap_or(s.len());
                let w = s[..n].to_uppercase();
                self.i += n;
                if self.eat('(') { return self.call(&w); }
                let mut off = 0;
                if self.eat('[') {
                    let minus = self.eat('-');
                    let Ok(Expr::Lit(N(k))) = self.atom() else { return Err(format!("{w}[ ] needs a number of bars, like {w}[-1]")) };
                    self.need(']')?;
                    off = if minus { -(k as i32) } else { k as i32 };
                }
                Ok(match w.as_str() {
                    "TRUE" => Expr::Lit(B(true)),
                    "FALSE" => Expr::Lit(B(false)),
                    "PI" => Expr::Lit(N(std::f64::consts::PI)),
                    _ => Expr::Name(Name::read(&w), off),
                })
            }
            _ => Err(format!("unexpected '{c}' at position {}", self.i + 1)),
        }
    }
    fn call(&mut self, w: &str) -> Result<Expr, String> {
        let f = FUNCS.iter().position(|f| f.0 == w).ok_or(format!("there is no function {w}"))?;
        let mut a = vec![];
        if !self.eat(')') {
            loop {
                self.ws();
                a.push(if self.rest().starts_with([',', ';', ')']) { Expr::Lit(Blank) } else { self.expr(0)? });
                if self.eat(')') { break; }
                if !self.eat(',') && !self.eat(';') { return Err(format!("'{}' expected in {w}( ) at position {}", if self.rest().is_empty() { ")" } else { "," }, self.i + 1)); }
            }
        }
        let (lo, hi) = counts(FUNCS[f].1);
        if a.len() < lo || a.len() > hi { return Err(format!("{w}({}) does not take {} value{}", FUNCS[f].1, a.len(), if a.len() == 1 { "" } else { "s" })); }
        Ok(Expr::Call(f, a))
    }
}
fn counts(s: &str) -> (usize, usize) {
    if s.is_empty() { return (0, 0); }
    let v: Vec<&str> = s.split(", ").collect();
    (v.iter().take_while(|a| !a.starts_with('[') && **a != "...").count(), if v.contains(&"...") { 255 } else { v.len() })
}

pub fn parse(f: &str) -> Result<Expr, String> {
    let s = f.trim();
    let mut p = P { s, i: s.len() - s.trim_start_matches('=').len(), deep: 0 };
    let e = p.expr(0)?;
    p.ws();
    if p.rest().is_empty() { Ok(e) } else { Err(format!("'{}' was not understood", p.rest())) }
}
pub fn hint(t: &str) -> Option<String> {
    let (mut open, mut quoted) = (vec![], false);
    for (i, c) in t.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => open.push(i),
            ')' if !quoted => { open.pop(); }
            _ => {}
        }
    }
    let w = t[..*open.last()?].rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '.').next()?;
    FUNCS.iter().find(|f| f.0.eq_ignore_ascii_case(w)).map(|f| format!("{}({})", f.0, f.1))
}
fn walk<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr)) {
    f(e);
    match e {
        Expr::Neg(a) => walk(a, f),
        Expr::Bin(_, a, b) => { walk(a, f); walk(b, f); }
        Expr::Call(_, a) => for e in a { walk(e, f); },
        _ => {}
    }
}
pub fn unknown(e: &Expr, env: &dyn Env) -> Option<String> {
    let mut o = None;
    walk(e, &mut |e| if o.is_none() {
        o = match e {
            Expr::Name(n, _) => env.why(n),
            Expr::Cells(l) if env.size(l.sheet.as_deref()).is_none() => Some(match &l.sheet {
                Some(s) => format!("there is no sheet {s} here"),
                None => format!("{l} is a cell of a spreadsheet, a chart has names such as C, C[-1], SG1 and ID2.SG1"),
            }),
            Expr::Call(f, _) if matches!(FUNCS[*f].2, Host) && env.func(FUNCS[*f].0, &[]).is_none() => Some(format!("{} works in spreadsheets only", FUNCS[*f].0)),
            _ => None,
        }
    });
    o
}
pub fn looks(e: &Expr) -> Option<&'static str> {
    let Expr::Call(f, _) = e else { return None };
    match FUNCS[*f].0 {
        "NOW" => Some("yyyy-mm-dd hh:mm:ss"),
        "TODAY" | "DATE" | "DATEVALUE" | "EDATE" | "EOMONTH" => Some("yyyy-mm-dd"),
        "TIME" | "TIMEVALUE" => Some("hh:mm:ss"),
        _ => None,
    }
}


pub trait Env {
    fn name(&self, _n: &Name, _off: i32) -> Option<f64> {
        None
    }
    fn why(&self, n: &Name) -> Option<String> {
        Some(format!("{n} is not known here: a cell is written like B3, a text in quotation marks"))
    }
    fn cell(&self, _sheet: Option<&str>, _col: usize, _row: usize) -> Val {
        REF
    }
    fn size(&self, _sheet: Option<&str>) -> Option<(usize, usize)> {
        None
    }
    fn here(&self) -> (usize, usize, usize) {
        (0, 0, 0)
    }
    fn func(&self, _f: &str, _a: &[Val]) -> Option<Val> {
        None
    }
    fn now(&self) -> f64 {
        crate::data::now() as f64 / 86_400e9 + EPOCH
    }
}
pub fn settle<K: Copy>(k: K, known: &dyn Fn(K) -> bool, work: &dyn Fn(K) -> Vec<K>) {
    let mut st = vec![k];
    while let Some(&k) = st.last() {
        if known(k) { st.pop(); } else { st.extend(work(k)); }
    }
}

#[derive(Clone, Copy)]
struct Ctx<'a> {
    env: &'a dyn Env,
    off: i32,
    at: Option<(usize, usize)>,
}
#[derive(Clone, Debug)]
struct Area {
    sheet: Option<Rc<str>>,
    c: usize,
    r: usize,
    w: usize,
    h: usize,
}

pub fn eval(e: &Expr, env: &dyn Env, off: i32) -> Val {
    value(e, Ctx { env, off, at: None })
}
fn value(e: &Expr, x: Ctx) -> Val {
    match e {
        Expr::Lit(v) => v.clone(),
        Expr::Name(n, k) => x.env.name(n, k + x.off).map_or(NAME, N),
        Expr::Cells(l) if l.kind == Kind::One => x.env.cell(l.sheet.as_deref(), l.a.c, l.a.r + if l.a.fix_r { 0 } else { x.env.here().2 } + (-x.off).max(0) as usize),
        Expr::Cells(l) => area_of(l, x).map_or_else(|e| e, |a| pick(&a, x)),
        Expr::Neg(a) => value(a, x).n().map_or_else(|e| e, |v| N(-v)),
        Expr::Bin(op, a, b) => operate(*op, value(a, x), value(b, x)),
        Expr::Call(f, a) => {
            let a = Args { a, x };
            let r = match FUNCS[*f].2 {
                Num(g) => a.n(0).and_then(|v| real(g(v), v)),
                Fun(_, g) => g(&a),
                Part(_, g) => g(&a).map(|r| pick(&r, x)),
                Host => (0..a.a.len()).map(|i| a.v(i)).collect::<R<Vec<Val>>>().and_then(|v| x.env.func(FUNCS[*f].0, &v).ok_or(NAME)),
            };
            r.unwrap_or_else(|e| e)
        }
    }
}
fn real(v: f64, from: f64) -> R {
    if v.is_finite() || from.is_nan() { Ok(N(v)) } else { Err(NUM) }
}
fn operate(op: char, x: Val, y: Val) -> Val {
    if matches!(x, E(_)) { return x; }
    if matches!(y, E(_)) { return y; }
    match op {
        '&' => return S(x.text() + &y.text()),
        '=' | '≠' | '<' | '>' | '≤' | '≥' => {
            return B(order(&x, &y).is_some_and(|o| match op { '=' => o == Equal, '≠' => o != Equal, '<' => o == Less, '>' => o == Greater, '≤' => o != Greater, _ => o != Less }));
        }
        _ => {}
    }
    let (x, y) = match (x.n(), y.n()) { (Ok(x), Ok(y)) => (x, y), (Err(e), _) | (_, Err(e)) => return e };
    if op == '/' && y == 0.0 || op == '^' && x == 0.0 && y < 0.0 { return DIV0; }
    let v = match op { '+' => x + y, '-' => x - y, '*' => x * y, '/' => x / y, _ => x.powf(y) };
    real(v, x + y).unwrap_or_else(|e| e)
}
fn near(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-11 * a.abs().max(b.abs()).max(0.1)
}
pub fn order(x: &Val, y: &Val) -> Option<Ordering> {
    match (x, y) {
        (S(a), S(b)) => Some(a.to_lowercase().cmp(&b.to_lowercase())),
        (S(a), Blank) => Some(a.as_str().cmp("")),
        (Blank, S(b)) => Some("".cmp(b.as_str())),
        (S(_), _) => Some(Greater),
        (_, S(_)) => Some(Less),
        _ => { let (a, b) = (x.num(), y.num()); if near(a, b) { Some(Equal) } else { a.partial_cmp(&b) } }
    }
}
fn area_of(l: &Link, x: Ctx) -> R<Area> {
    x.env.size(l.sheet.as_deref()).ok_or(REF)?;
    let down = if l.kind == Kind::Cols { 0 } else { x.env.here().2 };
    let row = |p: &Ref| p.r + if p.fix_r { 0 } else { down };
    let ((r0, r1), (c0, c1)) = ((row(&l.a), row(&l.b)), (l.a.c, l.b.c));
    Ok(Area { sheet: l.sheet.clone(), c: c0.min(c1), r: r0.min(r1), w: c0.abs_diff(c1) + 1, h: r0.abs_diff(r1) + 1 })
}
fn area(e: &Expr, x: Ctx) -> Option<R<Area>> {
    match e {
        Expr::Cells(l) => Some(area_of(l, x)),
        Expr::Call(f, a) => match FUNCS[*f].2 { Part(_, g) => Some(g(&Args { a, x })), _ => None },
        _ => None,
    }
}
impl Area {
    fn span(&self, x: Ctx) -> (usize, usize) {
        let (w, h) = x.env.size(self.sheet.as_deref()).unwrap_or((0, 0));
        let (w, h) = (w.saturating_sub(self.c), h.saturating_sub(self.r));
        (if self.w > LAST_COL { w } else { self.w }, self.h.min(if self.h > LAST_ROW { h } else { h.max(2_000) }))
    }
}
fn pick(a: &Area, x: Ctx) -> Val {
    let (r, c) = x.at.unwrap_or((0, 0));
    let (r, c) = (if a.h == 1 { 0 } else { r }, if a.w == 1 { 0 } else { c });
    if r >= a.h || c >= a.w { NA } else { x.env.cell(a.sheet.as_deref(), a.c + c, a.r + r) }
}
fn shape(e: &Expr, x: Ctx) -> (usize, usize) {
    let most = |a: (usize, usize), b: (usize, usize)| (a.0.max(b.0), a.1.max(b.1));
    match e {
        Expr::Cells(l) if l.kind == Kind::One => (1, 1),
        Expr::Neg(a) => shape(a, x),
        Expr::Bin(_, a, b) => most(shape(a, x), shape(b, x)),
        Expr::Call(f, a) if !matches!(FUNCS[*f].2, Part(..)) => {
            let whole = match FUNCS[*f].2 { Fun(m, _) => m, Host => ALL, _ => 0 };
            a.iter().enumerate().filter(|(i, _)| (whole >> (*i).min(31)) & 1 == 0).fold((1, 1), |m, (_, e)| most(m, shape(e, x)))
        }
        _ => match area(e, x) { Some(Ok(a)) => a.span(x), _ => (1, 1) },
    }
}

struct Args<'a> {
    a: &'a [Expr],
    x: Ctx<'a>,
}
impl Args<'_> {
    fn raw(&self, i: usize) -> R {
        match self.a.get(i).map_or(Blank, |e| value(e, self.x)) { E("") => Err(LATER), v => Ok(v) }
    }
    fn v(&self, i: usize) -> R {
        match self.raw(i)? { e @ E(_) => Err(e), v => Ok(v) }
    }
    fn n(&self, i: usize) -> R<f64> {
        self.v(i)?.n()
    }
    fn s(&self, i: usize) -> R<String> {
        Ok(self.v(i)?.text())
    }
    fn chars(&self, i: usize) -> R<Vec<char>> {
        Ok(self.s(i)?.chars().collect())
    }
    fn yes(&self, i: usize) -> R<bool> {
        self.v(i)?.yes()
    }
    fn has(&self, i: usize) -> bool {
        self.a.get(i).is_some_and(|e| !matches!(e, Expr::Lit(Blank)))
    }
    fn or(&self, i: usize, d: f64) -> R<f64> {
        if self.has(i) { self.n(i) } else { Ok(d) }
    }
    fn count(&self, i: usize, d: f64) -> R<usize> {
        let v = self.or(i, d)?;
        if v >= 0.0 { Ok(v as usize) } else { Err(VALUE) }
    }
    fn area(&self, i: usize) -> R<Area> {
        self.a.get(i).and_then(|e| area(e, self.x)).unwrap_or(Err(VALUE))
    }
    fn cell(&self, a: &Area, r: usize, c: usize) -> R {
        match self.x.env.cell(a.sheet.as_deref(), a.c + c, a.r + r) { e @ E(_) => Err(e), v => Ok(v) }
    }
    fn read(&self, a: &Area) -> R<Vec<Val>> {
        let (w, h) = a.span(self.x);
        let v: Vec<Val> = (0..w * h).map(|k| self.x.env.cell(a.sheet.as_deref(), a.c + k % w, a.r + k / w)).collect();
        if v.contains(&LATER) { Err(LATER) } else { Ok(v) }
    }
    fn each(&self, i: usize, f: &mut dyn FnMut(Val, bool) -> R<()>) -> R<()> {
        let e = &self.a[i];
        if let Some(a) = area(e, self.x) { return self.read(&a?)?.into_iter().try_for_each(|v| f(v, true)); }
        let (w, h) = shape(e, self.x);
        if (w, h) == (1, 1) { return f(self.raw(i)?, false); }
        let v: Vec<Val> = (0..w * h).map(|k| value(e, Ctx { at: Some((k / w, k % w)), ..self.x })).collect();
        if v.contains(&LATER) { return Err(LATER); }
        v.into_iter().try_for_each(|v| f(v, true))
    }
    fn all(&self, f: &mut dyn FnMut(Val, bool) -> R<()>) -> R<()> {
        (0..self.a.len()).try_for_each(|i| self.each(i, f))
    }
    fn list(&self, i: usize) -> R<Vec<Val>> {
        let mut o = vec![];
        self.each(i, &mut |v, _| { o.push(v); Ok(()) })?;
        Ok(o)
    }
    fn add(&self, i: usize, o: &mut Vec<f64>) -> R<()> {
        self.each(i, &mut |v, cells| {
            match v { N(x) => o.push(x), E(_) => return Err(v), _ if cells => {} v => o.push(v.n()?) }
            Ok(())
        })
    }
    fn nums(&self) -> R<Vec<f64>> {
        let mut o = vec![];
        for i in 0..self.a.len() { self.add(i, &mut o)?; }
        Ok(o)
    }
    fn sorted(&self, i: usize) -> R<Vec<f64>> {
        let mut o = vec![];
        self.add(i, &mut o)?;
        o.sort_by(f64::total_cmp);
        Ok(o)
    }
    fn truths(&self) -> R<(usize, usize)> {
        let (mut n, mut t) = (0, 0);
        self.all(&mut |v, cells| {
            match v { E(_) => return Err(v), S(_) | Blank if cells => {} v => { n += 1; t += v.yes()? as usize; } }
            Ok(())
        })?;
        if n == 0 { Err(VALUE) } else { Ok((n, t)) }
    }
    fn pairs(&self, i: usize, j: usize) -> R<Vec<(f64, f64)>> {
        let (a, b) = (self.list(i)?, self.list(j)?);
        if a.len() != b.len() { return Err(NA); }
        if let Some(e) = a.iter().chain(&b).find(|v| matches!(v, E(_))) { return Err(e.clone()); }
        Ok(a.into_iter().zip(b).filter_map(|p| match p { (N(x), N(y)) => Some((x, y)), _ => None }).collect())
    }
    fn fitting(&self, i: usize) -> R<((usize, usize), Vec<bool>)> {
        let t = self.area(i)?;
        let mut on = vec![];
        for k in (i..self.a.len() - 1).step_by(2) {
            let (a, want) = (self.area(k)?, Want::new(self.v(k + 1)?));
            if (a.w, a.h) != (t.w, t.h) { return Err(VALUE); }
            let v = self.read(&a)?;
            on.resize(on.len().max(v.len()), true);
            for (k, o) in on.iter_mut().enumerate() { *o &= want.fits(v.get(k).unwrap_or(&Blank)); }
        }
        Ok(((t.w, t.h), on))
    }
    fn chosen(&self, tail: bool) -> R<Vec<f64>> {
        let ((w, h), on) = if tail { Args { a: &self.a[..2], x: self.x }.fitting(0)? } else { self.fitting(1)? };
        let of = self.area(if tail && self.has(2) { 2 } else { 0 })?;
        if !tail && (of.w, of.h) != (w, h) { return Err(VALUE); }
        let v = self.read(&Area { w, h, ..of })?;
        let mut o = vec![];
        for (v, _) in v.into_iter().zip(on).filter(|x| x.1) { match v { N(x) => o.push(x), E(_) => return Err(v), _ => {} } }
        Ok(o)
    }
}

struct Want {
    op: char,
    v: Val,
    p: Vec<char>,
}
fn low(s: &str) -> Vec<char> {
    s.to_lowercase().chars().collect()
}
impl Want {
    fn same(v: Val) -> Want {
        Want { op: '=', p: if let S(s) = &v { low(s) } else { vec![] }, v }
    }
    fn new(v: Val) -> Want {
        let S(t) = &v else { return Want::same(v) };
        let (op, r) = OPS.iter().filter(|o| o.1 == 1 && o.0 != "!=").find_map(|o| Some((o.2, t.strip_prefix(o.0)?))).unwrap_or(('=', t));
        Want { op, ..Want::same(read(r)) }
    }
    fn fits(&self, x: &Val) -> bool {
        let same = match (&self.v, x) {
            (Blank, x) => *x == Blank || matches!(x, S(s) if s.is_empty()),
            (S(_), S(t)) => like(&self.p, &low(t)),
            (N(a), N(b)) => near(*a, *b),
            (B(a), B(b)) => a == b,
            _ => false,
        };
        match self.op {
            '=' => same,
            '≠' => !same,
            op => std::mem::discriminant(x) == std::mem::discriminant(&self.v) && operate(op, x.clone(), self.v.clone()) == B(true),
        }
    }
}
fn like(p: &[char], t: &[char]) -> bool {
    match p {
        [] => t.is_empty(),
        ['*', r @ ..] => (0..=t.len()).any(|k| like(r, &t[k..])),
        ['?', r @ ..] => !t.is_empty() && like(r, &t[1..]),
        ['~', c, r @ ..] | [c, r @ ..] => t.first() == Some(c) && like(r, &t[1..]),
    }
}
fn find(v: Val, list: &[Val], how: f64) -> R<usize> {
    let v = if v == Blank { N(0.0) } else { v };
    if how == 0.0 { let w = Want::same(v); return list.iter().position(|x| w.fits(x)).ok_or(NA); }
    let stop = if how > 0.0 { Greater } else { Less };
    list.iter().rposition(|x| std::mem::discriminant(x) == std::mem::discriminant(&v) && order(x, &v).is_some_and(|o| o != stop)).ok_or(NA)
}
fn lookup(a: &Args, down: bool) -> R {
    let (t, k) = (a.area(1)?, a.count(2, 0.0)?);
    if k == 0 { return Err(VALUE); }
    if k > if down { t.w } else { t.h } { return Err(REF); }
    let first = if down { Area { w: 1, ..t.clone() } } else { Area { h: 1, ..t.clone() } };
    let nearest = a.a.len() < 4 || a.yes(3)?;
    let p = find(a.v(0)?, &a.read(&first)?, nearest as u8 as f64)?;
    if down { a.cell(&t, p, k - 1) } else { a.cell(&t, k - 1, p) }
}
fn cross(a: &Args, up: bool, down: bool) -> R {
    let two = |i: usize| -> R<(Val, Val)> {
        if let Expr::Cells(l) = &a.a[i] { if l.kind != Kind::One { let t = a.area(i)?; return Ok((a.cell(&t, t.h - 1, t.w - 1)?, a.cell(&t, 0, 0)?)); } }
        let was = Args { a: a.a, x: Ctx { off: a.x.off - 1, ..a.x } };
        Ok((was.v(i)?, a.v(i)?))
    };
    let ((a0, a1), (b0, b1)) = (two(0)?, two(1)?);
    if a0 == Blank || b0 == Blank { return Ok(B(false)); }
    let (was, is) = (order(&a0, &b0), order(&a1, &b1));
    Ok(B(up && matches!(was, Some(Less | Equal)) && is == Some(Greater) || down && matches!(was, Some(Greater | Equal)) && is == Some(Less)))
}


fn snap(v: f64) -> f64 {
    let r = v.round();
    if (v - r).abs() < 1e-11 * v.abs().max(1.0) { r } else { v }
}
fn half(v: f64) -> f64 {
    (snap(v * 2.0) / 2.0).round()
}
fn digits(a: &Args, how: fn(f64) -> f64) -> R {
    let (x, k) = (a.n(0)?, 10f64.powi(a.or(1, 0.0)? as i32));
    real(how(x * k) / k, x)
}
fn mean(v: &[f64]) -> R<f64> {
    if v.is_empty() { Err(DIV0) } else { Ok(v.iter().sum::<f64>() / v.len() as f64) }
}
fn var(v: &[f64], less: usize) -> R<f64> {
    let m = mean(v)?;
    if v.len() <= less { Err(DIV0) } else { Ok(v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (v.len() - less) as f64) }
}
fn moments(p: &[(f64, f64)]) -> R<[f64; 5]> {
    let (x, y): (Vec<f64>, Vec<f64>) = p.iter().copied().unzip();
    let (mx, my) = (mean(&x)?, mean(&y)?);
    let sum = |f: &dyn Fn(f64, f64) -> f64| p.iter().map(|(x, y)| f(x - mx, y - my)).sum::<f64>();
    Ok([mx, my, sum(&|x, _| x * x), sum(&|_, y| y * y), sum(&|x, y| x * y)])
}
fn over(a: f64, b: f64) -> R {
    if b == 0.0 { Err(DIV0) } else { real(a / b, a + b) }
}
fn quantile(v: &[f64], p: f64) -> R {
    if v.is_empty() || !(0.0..=1.0).contains(&p) { return Err(NUM); }
    let k = snap(p * (v.len() - 1) as f64);
    let (a, b) = (v[k.floor() as usize], v[k.ceil() as usize]);
    Ok(N(a + (b - a) * k.fract()))
}
fn place(v: Vec<f64>, k: f64, largest: bool) -> R {
    let k = k as usize;
    if k == 0 || k > v.len() { return Err(NUM); }
    Ok(N(v[if largest { v.len() - k } else { k - 1 }]))
}
fn extreme(v: &[f64], f: fn(f64, f64) -> f64) -> R {
    Ok(N(if v.is_empty() { 0.0 } else { v.iter().copied().fold(f64::NAN, f) }))
}
fn random() -> f64 {
    thread_local!(static SEED: std::cell::Cell<u64> = std::cell::Cell::new(crate::data::now() as u64 | 1));
    let mut x = SEED.get();
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    SEED.set(x);
    (x >> 11) as f64 / (1u64 << 53) as f64
}


fn seek(a: &Args, wild: bool) -> R {
    let (mut p, mut t, from) = (a.chars(0)?, a.chars(1)?, a.count(2, 1.0)?);
    if from == 0 || from > t.len() + 1 { return Err(VALUE); }
    if wild {
        (p, t) = (low(&p.iter().collect::<String>()), low(&t.iter().collect::<String>()));
        p.push('*');
    }
    let from = (from - 1).min(t.len());
    (from..=t.len()).find(|k| if wild { like(&p, &t[*k..]) } else { t[*k..].starts_with(&p) }).map(|k| N(k as f64 + 1.0)).ok_or(VALUE)
}
fn some(c: &[char]) -> R {
    Ok(S(c.iter().collect()))
}
fn day(y: i64, m: i64, d: f64) -> f64 {
    let y = if (0..1900).contains(&y) { y + 1900 } else { y };
    days_from_civil(y + (m - 1).div_euclid(12), (m - 1).rem_euclid(12) as u32 + 1, 1) as f64 + d.trunc() - 1.0 + EPOCH
}
fn date(v: f64) -> R<[i64; 4]> {
    if !(0.0..2_958_466.0).contains(&v) { return Err(NUM); }
    let s = (v * 86_400.0).round() as i64;
    let (y, m, d) = civil(s.div_euclid(86_400) - EPOCH as i64);
    Ok([y, m as i64, d as i64, s.rem_euclid(86_400)])
}
fn date_part(a: &Args, f: fn([i64; 4]) -> i64) -> R {
    Ok(N(f(date(a.n(0)?)?) as f64))
}
fn months(a: &Args, more: i64, d: Option<f64>) -> R {
    let ([y, m, own, _], n) = (date(a.n(0)?)?, a.n(1)? as i64 + more);
    let v = d.map_or_else(|| day(y, m + n, own as f64).min(day(y, m + n + 1, 0.0)), |d| day(y, m + n, d));
    if v < 0.0 { Err(NUM) } else { Ok(N(v)) }
}
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
fn weekday(v: f64) -> usize {
    (v.floor() as i64 - 1).rem_euclid(7) as usize
}
fn date_format(v: f64, p: &str) -> String {
    let Ok([y, mo, d, t]) = date(v) else { return "#NUM!".into() };
    let c: Vec<char> = p.chars().collect();
    let low: Vec<char> = c.iter().map(char::to_ascii_lowercase).collect();
    const NOON: [char; 5] = ['a', 'm', '/', 'p', 'm'];
    let h = if low.windows(5).any(|w| w == NOON) { (t / 3600 + 11) % 12 + 1 } else { t / 3600 };
    let (mut o, mut i, mut last) = (String::new(), 0, ' ');
    while i < c.len() {
        let k = low[i];
        if low[i..].starts_with(&NOON) { o += if t < 43_200 { "AM" } else { "PM" }; i += 5; continue; }
        if k == '"' { let n = c[i + 1..].iter().take_while(|x| **x != '"').count(); o.extend(&c[i + 1..i + 1 + n]); i += n + 2; continue; }
        let n = low[i..].iter().take_while(|x| **x == k).count();
        let two = |v: i64| if n > 1 { format!("{v:02}") } else { v.to_string() };
        let next = low[i + n..].iter().find(|x| x.is_alphabetic());
        o += &match k {
            'y' if n < 3 => format!("{:02}", y % 100),
            'y' => format!("{y:04}"),
            'm' if last == 'h' || next == Some(&'s') => two(t / 60 % 60),
            'm' if n > 2 => { let m = MONTHS[mo as usize - 1]; if n == 3 { &m[..3] } else { m }.to_string() }
            'm' => two(mo),
            'd' if n > 2 => { let w = DAYS[weekday(day(y, mo, d as f64))]; if n == 3 { &w[..3] } else { w }.to_string() }
            'd' => two(d),
            'h' => two(h),
            's' => two(t % 60),
            _ => c[i..i + n].iter().collect(),
        };
        if "ymdhs".contains(k) { last = k; }
        i += n;
    }
    o
}
fn commas(w: &str) -> String {
    let mut o = String::new();
    for (i, c) in w.chars().enumerate() { if i > 0 && (w.len() - i) % 3 == 0 { o.push(','); } o.push(c); }
    o
}
fn fixed(v: f64, n: usize) -> String {
    let k = 10f64.powi(n as i32);
    let r = half(v * k) / k;
    format!("{:.*}", n, if r.is_finite() { r } else { v })
}
pub fn format(v: f64, p: &str) -> String {
    if p.is_empty() || p == "@" || p.eq_ignore_ascii_case("general") || !v.is_finite() { return N(v).text(); }
    let q: Vec<&str> = p.split(';').collect();
    let (p, v) = match q.len() { 1 => (p, v), _ if v < 0.0 => (q[1], -v), n if n > 2 && v == 0.0 => (q[2], v), _ => (q[0], v) };
    let bare = p.split('"').step_by(2).collect::<String>().to_lowercase();
    if bare.contains(['y', 'm', 'd', 'h', 's']) { return date_format(v, p); }
    let mark = |c: char| "0#?".contains(c);
    let mut quoted = false;
    let at: Vec<usize> = p.char_indices().filter(|(_, c)| { quoted ^= *c == '"'; !quoted && mark(*c) }).map(|x| x.0).collect();
    let words = |s: &str| s.replace(['"', '\\'], "");
    let (Some(&a), Some(&z)) = (at.first(), at.last()) else { return words(p) };
    let a = if p[..a].ends_with('.') { a - 1 } else { a };
    let (body, exp) = match p[a..=z].split_once(['E', 'e']) { Some((b, e)) => (b, e.matches(mark).count()), None => (&p[a..=z], 0) };
    let (w, f) = body.split_once('.').unwrap_or((body, ""));
    let (most, least) = (f.matches(mark).count(), f.matches('0').count());
    let mut x = v.abs() * 100f64.powi(bare.matches('%').count() as i32);
    let mut e = 0;
    if exp > 0 && x > 0.0 {
        e = x.log10().floor() as i32;
        x /= 10f64.powi(e);
        if fixed(x, most).starts_with("10") { (x, e) = (x / 10.0, e + 1); }
    }
    let s = fixed(x, most);
    let (i, mut d) = s.split_once('.').map_or((s.as_str(), String::new()), |(i, d)| (i, d.to_string()));
    while d.len() > least && d.ends_with('0') { d.pop(); }
    let zeros = w.matches('0').count();
    let i = if i == "0" && zeros == 0 { String::new() } else { format!("{i:0>zeros$}") };
    let i = if w.contains(',') { commas(&i) } else { i };
    let sign = if v < 0.0 && s.contains(|c: char| ('1'..='9').contains(&c)) { "-" } else { "" };
    let d = if d.is_empty() { d } else { format!(".{d}") };
    let e = if exp > 0 { format!("E{}{:0exp$}", if e < 0 { '-' } else { '+' }, e.abs()) } else { String::new() };
    format!("{sign}{}{i}{d}{e}{}", words(&p[..a]), words(&p[z + 1..]))
}


enum How {
    Num(fn(f64) -> f64),
    Fun(u32, fn(&Args) -> R),
    Part(u32, fn(&Args) -> R<Area>),
    Host,
}
const ALL: u32 = u32::MAX;
const TURNS: u32 = 0x5555_5555;
const BEHIND: u32 = 0xAAAA_AAAB;

static FUNCS: &[(&str, &str, How)] = &[
    ("AND", "condition, ...", Fun(ALL, |a| a.truths().map(|(n, t)| B(n == t)))),
    ("OR", "condition, ...", Fun(ALL, |a| a.truths().map(|(_, t)| B(t > 0)))),
    ("XOR", "condition, ...", Fun(ALL, |a| a.truths().map(|(_, t)| B(t % 2 == 1)))),
    ("NOT", "condition", Fun(0, |a| Ok(B(!a.yes(0)?)))),
    ("TRUE", "", Fun(0, |_| Ok(B(true)))),
    ("FALSE", "", Fun(0, |_| Ok(B(false)))),
    ("IF", "condition, value, [otherwise]", Fun(0, |a| if a.yes(0)? { a.v(1) } else if a.a.len() > 2 { a.v(2) } else { Ok(B(false)) })),
    ("IFS", "condition, value, ...", Fun(0, |a| { for i in (0..a.a.len()).step_by(2) { if a.yes(i)? { return a.v(i + 1); } } Err(NA) })),
    ("IFERROR", "value, otherwise", Fun(0, |a| { let v = a.raw(0)?; if v.bad() { a.v(1) } else { Ok(v) } })),
    ("IFNA", "value, otherwise", Fun(0, |a| { let v = a.raw(0)?; if v == NA || matches!(v, N(x) if x.is_nan()) { a.v(1) } else { Ok(v) } })),
    ("SWITCH", "value, case, result, ...", Fun(0, |a| {
        let (v, n) = (a.v(0)?, a.a.len());
        for i in (1..n - 1).step_by(2) { if order(&v, &a.v(i)?) == Some(Equal) { return a.v(i + 1); } }
        if n % 2 == 0 { a.v(n - 1) } else { Err(NA) }
    })),
    ("CROSSOVER", "value, other value", Fun(ALL, |a| cross(a, true, true))),
    ("CROSSFROMBELOW", "value, other value", Fun(ALL, |a| cross(a, true, false))),
    ("CROSSFROMABOVE", "value, other value", Fun(ALL, |a| cross(a, false, true))),
    ("ISBLANK", "value", Fun(0, |a| Ok(B(a.raw(0)? == Blank)))),
    ("ISNUMBER", "value", Fun(0, |a| Ok(B(matches!(a.raw(0)?, N(v) if v.is_finite()))))),
    ("ISTEXT", "value", Fun(0, |a| Ok(B(matches!(a.raw(0)?, S(_)))))),
    ("ISNONTEXT", "value", Fun(0, |a| Ok(B(!matches!(a.raw(0)?, S(_)))))),
    ("ISLOGICAL", "value", Fun(0, |a| Ok(B(matches!(a.raw(0)?, B(_)))))),
    ("ISERROR", "value", Fun(0, |a| Ok(B(a.raw(0)?.bad())))),
    ("ISERR", "value", Fun(0, |a| { let v = a.raw(0)?; Ok(B(v.bad() && v != NA && !matches!(v, N(_)))) })),
    ("ISNA", "value", Fun(0, |a| { let v = a.raw(0)?; Ok(B(v == NA || matches!(v, N(x) if x.is_nan()))) })),
    ("ISEVEN", "number", Fun(0, |a| Ok(B(a.n(0)?.trunc() % 2.0 == 0.0)))),
    ("ISODD", "number", Fun(0, |a| Ok(B(a.n(0)?.trunc() % 2.0 != 0.0)))),
    ("NA", "", Fun(0, |_| Err(NA))),
    ("N", "value", Fun(0, |a| Ok(N(match a.v(0)? { S(_) => 0.0, v => v.n()? })))),
    ("T", "value", Fun(0, |a| Ok(match a.v(0)? { S(s) => S(s), _ => S(String::new()) }))),
    ("TYPE", "value", Fun(0, |a| Ok(N(match a.raw(0)? { S(_) => 2.0, B(_) => 4.0, E(_) => 16.0, _ => 1.0 })))),
    ("ABS", "number", Num(f64::abs)),
    ("SIGN", "number", Num(|x| if x == 0.0 { 0.0 } else { x.signum() })),
    ("SQRT", "number", Num(f64::sqrt)),
    ("EXP", "number", Num(f64::exp)),
    ("LN", "number", Num(f64::ln)),
    ("LOG10", "number", Num(f64::log10)),
    ("LOG", "number, [base]", Fun(0, |a| { let (x, b) = (a.n(0)?, a.or(1, 10.0)?); real(if b == 10.0 { x.log10() } else if b == 2.0 { x.log2() } else { x.ln() / b.ln() }, x) })),
    ("POWER", "number, power", Fun(0, |a| match operate('^', a.v(0)?, a.v(1)?) { e @ E(_) => Err(e), v => Ok(v) })),
    ("SIN", "angle", Num(f64::sin)),
    ("COS", "angle", Num(f64::cos)),
    ("TAN", "angle", Num(f64::tan)),
    ("ASIN", "number", Num(f64::asin)),
    ("ACOS", "number", Num(f64::acos)),
    ("ATAN", "number", Num(f64::atan)),
    ("ATAN2", "x, y", Fun(0, |a| { let (x, y) = (a.n(0)?, a.n(1)?); if x == 0.0 && y == 0.0 { Err(DIV0) } else { Ok(N(y.atan2(x))) } })),
    ("SINH", "number", Num(f64::sinh)),
    ("COSH", "number", Num(f64::cosh)),
    ("TANH", "number", Num(f64::tanh)),
    ("ASINH", "number", Num(f64::asinh)),
    ("ACOSH", "number", Num(f64::acosh)),
    ("ATANH", "number", Num(f64::atanh)),
    ("DEGREES", "angle", Num(f64::to_degrees)),
    ("RADIANS", "degrees", Num(f64::to_radians)),
    ("PI", "", Fun(0, |_| Ok(N(std::f64::consts::PI)))),
    ("MOD", "number, divisor", Fun(0, |a| { let (x, y) = (a.n(0)?, a.n(1)?); if y == 0.0 { return Err(DIV0); } let r = x - y * snap(x / y).floor(); real(if r.abs() < 1e-11 * y.abs() { 0.0 } else { r }, x + y) })),
    ("QUOTIENT", "number, divisor", Fun(0, |a| { let (x, y) = (a.n(0)?, a.n(1)?); if y == 0.0 { Err(DIV0) } else { real(snap(x / y).trunc(), x + y) } })),
    ("FACT", "number", Num(|x| if (0.0..171.0).contains(&x) { (1..=x as u32).map(f64::from).product() } else { f64::NAN })),
    ("RAND", "", Fun(0, |_| Ok(N(random())))),
    ("RANDBETWEEN", "lowest, highest", Fun(0, |a| { let (x, y) = (a.n(0)?.ceil(), a.n(1)?.floor()); if x > y { Err(NUM) } else { Ok(N(x + (random() * (y - x + 1.0)).floor())) } })),
    ("INT", "number", Num(|x| snap(x).floor())),
    ("TRUNC", "number, [digits]", Fun(0, |a| digits(a, |x| snap(x).trunc()))),
    ("ROUND", "number, [digits]", Fun(0, |a| digits(a, half))),
    ("ROUNDUP", "number, [digits]", Fun(0, |a| digits(a, |x| snap(x).abs().ceil() * x.signum()))),
    ("ROUNDDOWN", "number, [digits]", Fun(0, |a| digits(a, |x| snap(x).trunc()))),
    ("MROUND", "number, step", Fun(0, |a| { let (x, s) = (a.n(0)?, a.n(1)?); if x * s < 0.0 { Err(NUM) } else if s == 0.0 { Ok(N(0.0)) } else { real(half(x / s) * s, x + s) } })),
    ("CEILING", "number, [step]", Fun(0, |a| { let (x, s) = (a.n(0)?, a.or(1, 1.0)?); if x > 0.0 && s < 0.0 { Err(NUM) } else if s == 0.0 { Ok(N(0.0)) } else { real(snap(x / s).ceil() * s, x + s) } })),
    ("FLOOR", "number, [step]", Fun(0, |a| { let (x, s) = (a.n(0)?, a.or(1, 1.0)?); if x > 0.0 && s < 0.0 { Err(NUM) } else if s == 0.0 { Err(DIV0) } else { real(snap(x / s).floor() * s, x + s) } })),
    ("EVEN", "number", Num(|x| (snap(x).abs() / 2.0).ceil() * 2.0 * x.signum())),
    ("ODD", "number", Num(|x| (((snap(x).abs() + 1.0) / 2.0).ceil() * 2.0 - 1.0) * x.signum())),
    ("SUM", "number, ...", Fun(ALL, |a| Ok(N(a.nums()?.iter().sum())))),
    ("SUMSQ", "number, ...", Fun(ALL, |a| Ok(N(a.nums()?.iter().map(|x| x * x).sum())))),
    ("PRODUCT", "number, ...", Fun(ALL, |a| { let v = a.nums()?; Ok(N(if v.is_empty() { 0.0 } else { v.iter().product() })) })),
    ("SUMPRODUCT", "range, ...", Fun(ALL, |a| {
        let v = (0..a.a.len()).map(|i| a.list(i)).collect::<R<Vec<_>>>()?;
        if v.iter().any(|x| x.len() != v[0].len()) { return Err(VALUE); }
        if let Some(e) = v.iter().flatten().find(|x| matches!(x, E(_))) { return Err(e.clone()); }
        Ok(N((0..v[0].len()).map(|k| v.iter().map(|x| if let N(n) = x[k] { n } else { 0.0 }).product::<f64>()).sum()))
    })),
    ("SUMIF", "range, condition, [sum range]", Fun(0b101, |a| Ok(N(a.chosen(true)?.iter().sum())))),
    ("SUMIFS", "sum range, range, condition, ...", Fun(BEHIND, |a| Ok(N(a.chosen(false)?.iter().sum())))),
    ("COUNT", "value, ...", Fun(ALL, |a| { let mut n = 0; a.all(&mut |v, cells| { n += match v { N(x) => !x.is_nan(), v => !cells && v.n().is_ok() } as usize; Ok(()) })?; Ok(N(n as f64)) })),
    ("COUNTA", "value, ...", Fun(ALL, |a| { let mut n = 0; a.all(&mut |v, _| { n += (v != Blank) as usize; Ok(()) })?; Ok(N(n as f64)) })),
    ("COUNTBLANK", "range", Fun(ALL, |a| Ok(N(a.list(0)?.iter().filter(|v| matches!(v, Blank) || matches!(v, S(s) if s.is_empty())).count() as f64)))),
    ("COUNTIF", "range, condition", Fun(1, |a| Ok(N(a.fitting(0)?.1.iter().filter(|x| **x).count() as f64)))),
    ("COUNTIFS", "range, condition, ...", Fun(TURNS, |a| Ok(N(a.fitting(0)?.1.iter().filter(|x| **x).count() as f64)))),
    ("MIN", "number, ...", Fun(ALL, |a| extreme(&a.nums()?, f64::min))),
    ("MAX", "number, ...", Fun(ALL, |a| extreme(&a.nums()?, f64::max))),
    ("MINIFS", "range of numbers, range, condition, ...", Fun(BEHIND, |a| extreme(&a.chosen(false)?, f64::min))),
    ("MAXIFS", "range of numbers, range, condition, ...", Fun(BEHIND, |a| extreme(&a.chosen(false)?, f64::max))),
    ("AVERAGE", "number, ...", Fun(ALL, |a| mean(&a.nums()?).map(N))),
    ("AVERAGEIF", "range, condition, [average range]", Fun(0b101, |a| mean(&a.chosen(true)?).map(N))),
    ("AVERAGEIFS", "average range, range, condition, ...", Fun(BEHIND, |a| mean(&a.chosen(false)?).map(N))),
    ("MEDIAN", "number, ...", Fun(ALL, |a| { let mut v = a.nums()?; v.sort_by(f64::total_cmp); quantile(&v, 0.5) })),
    ("MODE", "number, ...", Fun(ALL, |a| {
        let v = a.nums()?;
        let times = |x: f64| v.iter().filter(|y| near(**y, x)).count();
        let most = v.iter().map(|x| times(*x)).max().unwrap_or(0);
        if most < 2 { return Err(NA); }
        Ok(N(*v.iter().find(|x| times(**x) == most).unwrap()))
    })),
    ("STDEV", "number, ...", Fun(ALL, |a| var(&a.nums()?, 1).map(|v| N(v.sqrt())))),
    ("STDEV.S", "number, ...", Fun(ALL, |a| var(&a.nums()?, 1).map(|v| N(v.sqrt())))),
    ("STDEVP", "number, ...", Fun(ALL, |a| var(&a.nums()?, 0).map(|v| N(v.sqrt())))),
    ("STDEV.P", "number, ...", Fun(ALL, |a| var(&a.nums()?, 0).map(|v| N(v.sqrt())))),
    ("VAR", "number, ...", Fun(ALL, |a| var(&a.nums()?, 1).map(N))),
    ("VAR.S", "number, ...", Fun(ALL, |a| var(&a.nums()?, 1).map(N))),
    ("VARP", "number, ...", Fun(ALL, |a| var(&a.nums()?, 0).map(N))),
    ("VAR.P", "number, ...", Fun(ALL, |a| var(&a.nums()?, 0).map(N))),
    ("AVEDEV", "number, ...", Fun(ALL, |a| { let v = a.nums()?; let m = mean(&v)?; mean(&v.iter().map(|x| (x - m).abs()).collect::<Vec<_>>()).map(N) })),
    ("DEVSQ", "number, ...", Fun(ALL, |a| { let v = a.nums()?; var(&v, 0).map(|x| N(x * v.len() as f64)) })),
    ("LARGE", "range, place", Fun(1, |a| place(a.sorted(0)?, a.n(1)?, true))),
    ("SMALL", "range, place", Fun(1, |a| place(a.sorted(0)?, a.n(1)?, false))),
    ("RANK", "number, range, [lowest first]", Fun(0b10, |a| {
        let (x, v, up) = (a.n(0)?, a.sorted(1)?, a.a.len() > 2 && a.yes(2)?);
        if !v.iter().any(|y| near(*y, x)) { return Err(NA); }
        Ok(N(v.iter().filter(|y| !near(**y, x) && (**y < x) == up).count() as f64 + 1.0))
    })),
    ("PERCENTILE", "range, part", Fun(1, |a| quantile(&a.sorted(0)?, a.n(1)?))),
    ("QUARTILE", "range, quarter", Fun(1, |a| quantile(&a.sorted(0)?, a.n(1)?.trunc() / 4.0))),
    ("CORREL", "range, range", Fun(ALL, |a| { let m = moments(&a.pairs(0, 1)?)?; over(m[4], (m[2] * m[3]).sqrt()) })),
    ("RSQ", "range of y, range of x", Fun(ALL, |a| { let m = moments(&a.pairs(1, 0)?)?; over(m[4] * m[4], m[2] * m[3]) })),
    ("COVAR", "range, range", Fun(ALL, |a| { let p = a.pairs(0, 1)?; over(moments(&p)?[4], p.len() as f64) })),
    ("SLOPE", "range of y, range of x", Fun(ALL, |a| { let m = moments(&a.pairs(1, 0)?)?; over(m[4], m[2]) })),
    ("INTERCEPT", "range of y, range of x", Fun(ALL, |a| { let m = moments(&a.pairs(1, 0)?)?; Ok(N(m[1] - over(m[4], m[2])?.n()? * m[0])) })),
    ("FORECAST", "x, range of y, range of x", Fun(0b110, |a| { let m = moments(&a.pairs(2, 1)?)?; Ok(N(m[1] + over(m[4], m[2])?.n()? * (a.n(0)? - m[0]))) })),
    ("CHOOSE", "number, value, ...", Fun(0, |a| match a.count(0, 0.0)? { k if k > 0 && k < a.a.len() => a.v(k), _ => Err(VALUE) })),
    ("VLOOKUP", "value, range, column, [nearest]", Fun(0b10, |a| lookup(a, true))),
    ("HLOOKUP", "value, range, row, [nearest]", Fun(0b10, |a| lookup(a, false))),
    ("LOOKUP", "value, range, [range of results]", Fun(0b110, |a| {
        let t = a.area(1)?;
        let across = t.w > t.h;
        let k = find(a.v(0)?, &a.read(&if across { Area { h: 1, ..t.clone() } } else { Area { w: 1, ..t.clone() } })?, 1.0)?;
        let z = if a.has(2) { a.area(2)? } else if across { Area { r: t.r + t.h - 1, h: 1, ..t } } else { Area { c: t.c + t.w - 1, w: 1, ..t } };
        if z.h == 1 { a.cell(&z, 0, k) } else { a.cell(&z, k, 0) }
    })),
    ("MATCH", "value, range, [1 last below / 0 equal / -1 last above]", Fun(0b10, |a| { let t = a.area(1)?; if t.w > 1 && t.h > 1 { return Err(NA); } find(a.v(0)?, &a.read(&t)?, a.or(2, 1.0)?).map(|k| N(k as f64 + 1.0)) })),
    ("INDEX", "range, row, [column]", Part(1, |a| {
        let (t, mut r, mut c) = (a.area(0)?, a.count(1, 0.0)?, a.count(2, 0.0)?);
        if t.h == 1 && a.a.len() < 3 { (r, c) = (1, r); }
        if r > t.h || c > t.w { return Err(REF); }
        Ok(Area { r: t.r + r.saturating_sub(1), h: if r == 0 { t.h } else { 1 }, c: t.c + c.saturating_sub(1), w: if c == 0 { t.w } else { 1 }, ..t })
    })),
    ("OFFSET", "cells, rows, columns, [height], [width]", Part(1, |a| {
        let t = a.area(0)?;
        let (r, c, h, w) = (t.r as f64 + a.n(1)?.trunc(), t.c as f64 + a.n(2)?.trunc(), a.or(3, t.h as f64)?.trunc(), a.or(4, t.w as f64)?.trunc());
        if !(r >= 0.0 && c >= 0.0 && h >= 1.0 && w >= 1.0 && r + h <= LAST_ROW as f64 + 1.0 && c + w <= LAST_COL as f64 + 1.0) { return Err(REF); }
        Ok(Area { r: r as usize, c: c as usize, h: h as usize, w: w as usize, ..t })
    })),
    ("INDIRECT", "name of cells", Part(0, |a| {
        let s = a.s(0)?;
        let (mut l, _) = link(s.trim()).filter(|l| l.1 == s.trim().len()).ok_or(REF)?;
        (l.a.fix_r, l.b.fix_r) = (true, true);
        area_of(&l, a.x)
    })),
    ("ROW", "[cells]", Fun(ALL, |a| Ok(N(if a.a.is_empty() { a.x.env.here().1 } else { a.area(0)?.r } as f64 + 1.0)))),
    ("COLUMN", "[cells]", Fun(ALL, |a| Ok(N(if a.a.is_empty() { a.x.env.here().0 } else { a.area(0)?.c } as f64 + 1.0)))),
    ("ROWS", "range", Fun(ALL, |a| Ok(N(a.area(0)?.h as f64)))),
    ("COLUMNS", "range", Fun(ALL, |a| Ok(N(a.area(0)?.w as f64)))),
    ("LEN", "text", Fun(0, |a| Ok(N(a.chars(0)?.len() as f64)))),
    ("LEFT", "text, [letters]", Fun(0, |a| { let (t, n) = (a.chars(0)?, a.count(1, 1.0)?); some(&t[..n.min(t.len())]) })),
    ("RIGHT", "text, [letters]", Fun(0, |a| { let (t, n) = (a.chars(0)?, a.count(1, 1.0)?); some(&t[t.len() - n.min(t.len())..]) })),
    ("MID", "text, start, letters", Fun(0, |a| { let (t, k, n) = (a.chars(0)?, a.count(1, 0.0)?, a.count(2, 0.0)?); if k == 0 { return Err(VALUE); } let k = (k - 1).min(t.len()); some(&t[k..k + n.min(t.len() - k)]) })),
    ("FIND", "text, inside, [start]", Fun(0, |a| seek(a, false))),
    ("SEARCH", "text, inside, [start]", Fun(0, |a| seek(a, true))),
    ("SUBSTITUTE", "text, old, new, [which]", Fun(0, |a| {
        let (t, old, new, k) = (a.s(0)?, a.s(1)?, a.s(2)?, a.count(3, 0.0)?);
        if old.is_empty() { return Ok(S(t)); }
        if k == 0 { return if a.has(3) { Err(VALUE) } else { Ok(S(t.replace(&old, &new))) }; }
        Ok(S(match t.match_indices(&old).nth(k - 1) { Some((i, _)) => format!("{}{new}{}", &t[..i], &t[i + old.len()..]), None => t }))
    })),
    ("REPLACE", "text, start, letters, new text", Fun(0, |a| { let (t, k, n) = (a.chars(0)?, a.count(1, 0.0)?, a.count(2, 0.0)?); if k == 0 { return Err(VALUE); } let k = (k - 1).min(t.len()); let e = k + n.min(t.len() - k); Ok(S(t[..k].iter().collect::<String>() + &a.s(3)? + &t[e..].iter().collect::<String>())) })),
    ("TRIM", "text", Fun(0, |a| Ok(S(a.s(0)?.split_whitespace().collect::<Vec<_>>().join(" "))))),
    ("UPPER", "text", Fun(0, |a| Ok(S(a.s(0)?.to_uppercase())))),
    ("LOWER", "text", Fun(0, |a| Ok(S(a.s(0)?.to_lowercase())))),
    ("PROPER", "text", Fun(0, |a| { let mut old = false; Ok(S(a.chars(0)?.into_iter().map(|c| { let s: String = if old { c.to_lowercase().collect() } else { c.to_uppercase().collect() }; old = c.is_alphabetic(); s }).collect())) })),
    ("REPT", "text, times", Fun(0, |a| { let (t, n) = (a.s(0)?, a.count(1, 0.0)?); if t.len().saturating_mul(n) > 32_767 { Err(VALUE) } else { Ok(S(t.repeat(n))) } })),
    ("EXACT", "text, text", Fun(0, |a| Ok(B(a.s(0)? == a.s(1)?)))),
    ("CHAR", "code", Fun(0, |a| char::from_u32(a.count(0, 0.0)? as u32).filter(|c| *c != '\0').map(|c| S(c.into())).ok_or(VALUE))),
    ("CODE", "text", Fun(0, |a| a.chars(0)?.first().map(|c| N(*c as u32 as f64)).ok_or(VALUE))),
    ("CONCATENATE", "text, ...", Fun(ALL, joined)),
    ("CONCAT", "text, ...", Fun(ALL, joined)),
    ("TEXTJOIN", "between, leave out empty ones, text, ...", Fun(!3, |a| {
        let (sep, skip, mut o) = (a.s(0)?, a.yes(1)?, vec![]);
        for i in 2..a.a.len() { a.each(i, &mut |v, _| { if matches!(v, E(_)) { return Err(v); } let t = v.text(); if !skip || !t.is_empty() { o.push(t); } Ok(()) })?; }
        Ok(S(o.join(&sep)))
    })),
    ("TEXT", "value, format", Fun(0, |a| { let (v, p) = (a.v(0)?, a.s(1)?); Ok(S(match (&v, v.n()) { (B(_), _) | (_, Err(_)) => v.text(), (_, Ok(x)) => format(x, &p) })) })),
    ("VALUE", "text", Fun(0, |a| Ok(N(a.n(0)?)))),
    ("FIXED", "number, [digits], [no commas]", Fun(0, |a| {
        let (x, n) = (a.n(0)?, a.count(1, 2.0)?.min(30));
        let s = fixed(x.abs(), n);
        let (w, f) = s.find('.').map_or((s.as_str(), ""), |k| s.split_at(k));
        let w = if a.a.len() > 2 && a.yes(2)? { w.to_string() } else { commas(w) };
        Ok(S(format!("{}{w}{f}", if x < 0.0 && s.contains(|c: char| ('1'..='9').contains(&c)) { "-" } else { "" })))
    })),
    ("NOW", "", Fun(0, |a| Ok(N(a.x.env.now())))),
    ("TODAY", "", Fun(0, |a| Ok(N(a.x.env.now().floor())))),
    ("DATE", "year, month, day", Fun(0, |a| { let v = day(a.n(0)? as i64, a.n(1)? as i64, a.n(2)?); if v >= 0.0 { Ok(N(v)) } else { Err(NUM) } })),
    ("TIME", "hour, minute, second", Fun(0, |a| { let v = (a.n(0)?.trunc() * 3600.0 + a.n(1)?.trunc() * 60.0 + a.n(2)?.trunc()) / 86_400.0; if v >= 0.0 { Ok(N(v.fract())) } else { Err(NUM) } })),
    ("YEAR", "date", Fun(0, |a| date_part(a, |d| d[0]))),
    ("MONTH", "date", Fun(0, |a| date_part(a, |d| d[1]))),
    ("DAY", "date", Fun(0, |a| date_part(a, |d| d[2]))),
    ("HOUR", "time", Fun(0, |a| date_part(a, |d| d[3] / 3600))),
    ("MINUTE", "time", Fun(0, |a| date_part(a, |d| d[3] / 60 % 60))),
    ("SECOND", "time", Fun(0, |a| date_part(a, |d| d[3] % 60))),
    ("WEEKDAY", "date, [1 Sunday is 1 / 2 Monday is 1 / 3 Monday is 0]", Fun(0, |a| { let (v, how) = (a.n(0)?, a.or(1, 1.0)?); date(v)?; let d = weekday(v) as f64; match how as i32 { 1 => Ok(N(d + 1.0)), 2 => Ok(N((d + 6.0) % 7.0 + 1.0)), 3 => Ok(N((d + 6.0) % 7.0)), _ => Err(NUM) } })),
    ("DATEVALUE", "text", Fun(0, |a| Ok(N(a.n(0)?.floor())))),
    ("TIMEVALUE", "text", Fun(0, |a| Ok(N(a.n(0)?.rem_euclid(1.0))))),
    ("EDATE", "date, months", Fun(0, |a| months(a, 0, None))),
    ("EOMONTH", "date, months", Fun(0, |a| months(a, 1, Some(0.0)))),
    ("DAYS", "end, start", Fun(0, |a| Ok(N(a.n(0)?.floor() - a.n(1)?.floor())))),
    ("QUOTE", "symbol, field", Host),
    ("CHART", "chart number, formula", Host),
];
fn joined(a: &Args) -> R {
    let mut o = String::new();
    a.all(&mut |v, _| { if matches!(v, E(_)) { return Err(v); } o += &v.text(); Ok(()) })?;
    Ok(S(o))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct T;
    impl Env for T {
        fn name(&self, n: &Name, off: i32) -> Option<f64> {
            let v = match n {
                Name::Sg(Some(0), 4) => [10.0, 11.0, 13.0],
                Name::Sg(None, 1) => [11.0, 11.0, 12.0],
                Name::Sg(Some(2), 1) => [5.0; 3],
                Name::Sg(None, 2) => [f64::NAN; 3],
                _ => return None,
            };
            Some(usize::try_from(2 + off).ok().and_then(|i| v.get(i)).copied().unwrap_or(f64::NAN))
        }
        fn why(&self, n: &Name) -> Option<String> {
            self.name(n, 0).is_none().then(|| format!("no {n}"))
        }
        fn cell(&self, s: Option<&str>, c: usize, r: usize) -> Val {
            if s.is_some() { return if s == Some("Two") { N((c * 10 + r) as f64) } else { REF }; }
            let t = |s: &str| S(s.into());
            let v = [[N(5.0), N(3.0), N(8.0), N(3.0)], [t("ES"), t("NQ"), t("es mini"), t("CL")], [N(1.0), N(2.0), N(3.0), N(4.0)], [B(true), NA, t(""), t("12")]];
            v.get(c).and_then(|v| v.get(r)).cloned().unwrap_or(Blank)
        }
        fn size(&self, s: Option<&str>) -> Option<(usize, usize)> {
            s.is_none_or(|s| s == "Two").then_some((4, 4))
        }
        fn here(&self) -> (usize, usize, usize) {
            (6, 8, 0)
        }
        fn now(&self) -> f64 {
            46_379.75
        }
    }
    fn val(f: &str) -> Val {
        eval(&parse(f).unwrap_or_else(|e| panic!("{f}: {e}")), &T, 0)
    }
    fn nums(v: &[(&str, f64)]) {
        for (f, x) in v { let r = val(f); assert!(matches!(r, N(_)) && near(r.num(), *x), "{f} gives {r:?}, not {x}"); }
    }
    fn texts(v: &[(&str, &str)]) {
        for (f, x) in v { assert_eq!(val(f).text(), *x, "{f}"); }
    }

    #[test]
    fn numbers_and_order_of_operations() {
        nums(&[("=1+2*3^2", 19.0), ("=-(2-5)*2", 6.0), ("=10-4-3", 3.0), ("=2*-3", -6.0), ("=-2^2", 4.0), ("=2^-1", 0.5), ("=2^3^2", 64.0), ("=50%", 0.5), ("=200*5%", 10.0), ("=1.5E3+1e-1", 1500.1), ("=--TRUE", 1.0), ("=\"5\"+1", 6.0), ("=PI*0", 0.0)]);
        texts(&[("=1=1", "TRUE"), ("=0.1+0.2=0.3", "TRUE"), ("=0.1*3<=0.3", "TRUE"), ("=2>=3", "FALSE"), ("=\"a\"<\"B\"", "TRUE"), ("=\"ES\"=\"es\"", "TRUE"), ("=\"a\">5", "TRUE"), ("=\"a\"<>\"b\"", "TRUE"), ("=\"a \"\"b\"\"\"&1", "a \"b\"1"), ("=1/8&\"\"", "0.125")]);
    }
    #[test]
    fn bars_offsets_and_crossings() {
        nums(&[("=C[-1]", 11.0), ("=ID2.SG1 * 2", 10.0), ("=MAX(C, C[-1], SG2)", 13.0)]);
        texts(&[
            ("=C > SG1", "TRUE"), ("=AND(C > SG1, C[-1] <= SG1[-1])", "TRUE"), ("=CROSSFROMBELOW(C, SG1)", "TRUE"), ("=CROSSFROMABOVE(C, SG1)", "FALSE"), ("=CROSSOVER(SG1, C)", "TRUE"), ("=CROSSFROMBELOW(C, 11.5)", "TRUE"),
            ("=OR(C > SG1, C > SG2)", "TRUE"), ("=SG2 <> 1", "FALSE"),
            ("=CROSSFROMBELOW(A1:A2, 4)", "TRUE"), ("=CROSSFROMBELOW(A3, 4)", "TRUE"), ("=CROSSFROMABOVE(A2, 4)", "TRUE"), ("=CROSSFROMBELOW(A4, 1)", "FALSE"),
        ]);
        assert!(val("=C[-9]").num().is_nan() && val("=NOPE > 1") == NAME);
    }
    #[test]
    fn ranges_and_other_sheets() {
        nums(&[("=SUM(A1:A4)", 19.0), ("=SUM($A$1:A4, 1, \"2\")", 22.0), ("=SUM(Two!A1:B2)", 22.0), ("=Two!B3+1", 13.0), ("='Two'!$B$3", 12.0), ("=SUM(A:A)", 19.0), ("=SUM(1:1)", 6.0), ("=SUM(A1:A4*C1:C4)", 47.0), ("=SUM(IF(A1:A4>3,C1:C4,0))", 4.0), ("=ROWS(A2:B4)", 3.0), ("=COLUMNS(A2:B4)", 2.0), ("=ROW()", 9.0), ("=COLUMN()", 7.0), ("=ROW(B3)", 3.0), ("=COLUMN(B3)", 2.0), ("=COUNT(A1:D4)", 8.0), ("=COUNTA(A1:D4)", 16.0), ("=COUNTBLANK(A1:A6)", 2.0), ("=COUNTBLANK(D1:D4)", 1.0)]);
        texts(&[("=Nope!A1", "#REF!"), ("=B1 & \"!\"", "ES!"), ("=D2+1", "#N/A"), ("=SUM(D1:D4)", "#N/A"), ("=B1+1", "#VALUE!"), ("=#REF!+1", "#REF!")]);
    }
    #[test]
    fn logic_and_errors() {
        nums(&[("=IF(2>1, 7, 8)", 7.0), ("=IF(2<1, 7, 8)", 8.0), ("=IFERROR(1/0, 5)", 5.0), ("=IFERROR(3, 5)", 3.0), ("=IFNA(NA(), 2)", 2.0), ("=IFS(FALSE,1,TRUE,2)", 2.0), ("=SWITCH(\"b\",\"a\",1,\"B\",2)", 2.0), ("=SWITCH(9,1,1,7)", 7.0), ("=N(TRUE)", 1.0), ("=N(\"x\")", 0.0), ("=TYPE(\"x\")", 2.0), ("=IF(1,,5)+1", 1.0)]);
        texts(&[
            ("=1/0", "#DIV/0!"), ("=SQRT(-1)", "#NUM!"), ("=LN(0)", "#NUM!"), ("=NA()", "#N/A"), ("=IFNA(1/0,2)", "#DIV/0!"), ("=IFS(FALSE,1)", "#N/A"), ("=SWITCH(9,1,1)", "#N/A"), ("=AND(1/0, TRUE)", "#DIV/0!"),
            ("=XOR(TRUE,TRUE,TRUE)", "TRUE"), ("=XOR(TRUE,TRUE)", "FALSE"), ("=OR(FALSE,0)", "FALSE"), ("=NOT(0)", "TRUE"), ("=AND(A1:A4)", "TRUE"), ("=TRUE()", "TRUE"), ("=FALSE()", "FALSE"), ("=IF(FALSE,1)", "FALSE"),
            ("=ISERROR(1/0)", "TRUE"), ("=ISERROR(SG2)", "TRUE"), ("=ISERR(NA())", "FALSE"), ("=ISNA(D2)", "TRUE"), ("=ISBLANK(A5)", "TRUE"), ("=ISBLANK(D3)", "FALSE"), ("=ISNUMBER(A1)", "TRUE"), ("=ISNUMBER(B1)", "FALSE"), ("=ISTEXT(B1)", "TRUE"),
            ("=ISNONTEXT(B1)", "FALSE"), ("=ISLOGICAL(D1)", "TRUE"), ("=ISEVEN(4)", "TRUE"), ("=ISODD(4)", "FALSE"), ("=T(5)", ""), ("=T(\"a\")", "a"),
        ]);
    }
    #[test]
    fn mathematics_and_rounding() {
        nums(&[
            ("=ABS(-2)", 2.0), ("=SIGN(-7)", -1.0), ("=SQRT(9)", 3.0), ("=EXP(0)", 1.0), ("=LN(EXP(2))", 2.0), ("=LOG10(1000)", 3.0), ("=LOG(1000)", 3.0), ("=LOG(8,2)", 3.0), ("=POWER(2,10)", 1024.0), ("=SIN(0)", 0.0), ("=COS(0)", 1.0), ("=TAN(0)", 0.0),
            ("=DEGREES(PI())", 180.0), ("=RADIANS(180)-PI", 0.0), ("=DEGREES(ASIN(1))", 90.0), ("=DEGREES(ACOS(0))", 90.0), ("=DEGREES(ATAN(1))", 45.0), ("=DEGREES(ATAN2(1,1))", 45.0), ("=ASINH(SINH(1))", 1.0), ("=ACOSH(COSH(1))", 1.0), ("=ATANH(TANH(1))", 1.0),
            ("=MOD(-1,5)", 4.0), ("=MOD(1,-5)", -4.0), ("=MOD(0.3,0.1)", 0.0), ("=QUOTIENT(-7,2)", -3.0), ("=FACT(5)", 120.0), ("=INT(-1.5)", -2.0), ("=INT(0.3/0.1)", 3.0), ("=TRUNC(-1.58,1)", -1.5), ("=ROUND(3.14159, 2)", 3.14), ("=ROUND(2.675,2)", 2.68), ("=ROUND(-2.5,0)", -3.0),
            ("=ROUND(1234,-2)", 1200.0), ("=ROUNDUP(3.01)", 4.0), ("=ROUNDUP(-3.01,0)", -4.0), ("=ROUNDDOWN(3.99,0)", 3.0), ("=MROUND(26.3,0.25)", 26.25), ("=CEILING(26.3,0.25)", 26.5), ("=FLOOR(26.3,0.25)", 26.25), ("=FLOOR(0.3,0.1)", 0.3), ("=CEILING(-2.5,-1)", -3.0), ("=FLOOR(-2.5,1)", -3.0),
            ("=EVEN(3)", 4.0), ("=EVEN(-3)", -4.0), ("=ODD(2)", 3.0), ("=ODD(0)", 1.0), ("=RANDBETWEEN(4,4)", 4.0),
        ]);
        texts(&[("=MOD(1,0)", "#DIV/0!"), ("=QUOTIENT(1,0)", "#DIV/0!"), ("=ASIN(2)", "#NUM!"), ("=FACT(-1)", "#NUM!"), ("=MROUND(5,-1)", "#NUM!"), ("=POWER(0,-1)", "#DIV/0!"), ("=AND(RAND()>=0,RAND()<1)", "TRUE")]);
    }
    #[test]
    fn conditions_and_statistics() {
        nums(&[
            ("=COUNTIF(A1:A4,3)", 2.0), ("=COUNTIF(A1:A4,\">3\")", 2.0), ("=COUNTIF(A1:A4,\"<>3\")", 2.0), ("=COUNTIF(B1:B4,\"es*\")", 2.0), ("=COUNTIF(B1:B4,\"?Q\")", 1.0), ("=COUNTIF(B1:B4,\"CL\")", 1.0), ("=COUNTIF(A1:A6,\"\")", 2.0), ("=COUNTIFS(A1:A4,\">3\",C1:C4,\"<3\")", 1.0),
            ("=SUMIF(A1:A4,\">3\")", 13.0), ("=SUMIF(B1:B4,\"es*\",A1:A4)", 13.0), ("=SUMIFS(C1:C4,A1:A4,3,C1:C4,\">2\")", 4.0), ("=AVERAGEIF(A1:A4,3,C1:C4)", 3.0), ("=AVERAGEIFS(C1:C4,A1:A4,3)", 3.0), ("=MINIFS(C1:C4,A1:A4,3)", 2.0), ("=MAXIFS(C1:C4,A1:A4,3)", 4.0),
            ("=SUMPRODUCT(1/COUNTIF(A1:A4,A1:A4))", 3.0), ("=SUMPRODUCT(A1:A4,C1:C4)", 47.0), ("=SUMPRODUCT((A1:A4=3)*C1:C4)", 6.0),
            ("=MIN(A1:A4)", 3.0), ("=MAX(A1:A4)", 8.0), ("=MIN(A5:A6)", 0.0), ("=AVERAGE(A1:A6)", 4.75), ("=MEDIAN(A1:A4)", 4.0), ("=MODE(A1:A4)", 3.0), ("=PRODUCT(A1:A2,2)", 30.0), ("=SUMSQ(3,4)", 25.0), ("=VAR(A1:A4)", 5.583_333_333_333_333), ("=VAR.S(A1:A4)-VAR(A1:A4)", 0.0), ("=VARP(A1:A4)", 4.1875), ("=VAR.P(A1:A4)", 4.1875),
            ("=STDEV(A1:A4)", 2.362_907_813_126_304_4), ("=STDEV.S(A1:A4)^2-VAR(A1:A4)", 0.0), ("=STDEVP(A1:A4)^2", 4.1875), ("=STDEV.P(A1:A4)^2", 4.1875), ("=AVEDEV(1,3)", 1.0), ("=DEVSQ(1,3)", 2.0), ("=LARGE(A1:A4,2)", 5.0), ("=SMALL(A1:A4,3)", 5.0), ("=RANK(5,A1:A4)", 2.0), ("=RANK(5,A1:A4,1)", 3.0), ("=PERCENTILE(C1:C4,0.5)", 2.5), ("=QUARTILE(C1:C4,1)", 1.75),
            ("=CORREL(A1:A4,C1:C4)", -0.054_635_836_470_815_31), ("=RSQ(A1:A4,C1:C4)-CORREL(A1:A4,C1:C4)^2", 0.0), ("=COVAR(A1:A4,C1:C4)", -0.125), ("=SLOPE(A1:A4,C1:C4)", -0.1), ("=INTERCEPT(A1:A4,C1:C4)", 5.0), ("=FORECAST(10,A1:A4,C1:C4)", 4.0),
        ]);
        texts(&[("=AVERAGE(A5:A6)", "#DIV/0!"), ("=STDEV(1)", "#DIV/0!"), ("=LARGE(A1:A4,9)", "#NUM!"), ("=RANK(99,A1:A4)", "#N/A"), ("=MODE(1,2)", "#N/A"), ("=SUMIFS(C1:C4,A1:A3,3)", "#VALUE!"), ("=CORREL(A1:A4,C1:C3)", "#N/A")]);
    }
    #[test]
    fn looking_things_up() {
        nums(&[
            ("=VLOOKUP(\"nq\",B1:C4,2,FALSE)", 2.0), ("=VLOOKUP(2.5,C1:D4,1)", 2.0), ("=HLOOKUP(3,Two!A1:D3,2)", 1.0), ("=HLOOKUP(20,Two!A1:D3,3,0)", 22.0), ("=LOOKUP(3.5,C1:C4,A1:A4)", 8.0), ("=LOOKUP(2,C1:C4)", 2.0), ("=MATCH(8,A1:A4,0)", 3.0), ("=MATCH(2.5,C1:C4)", 2.0),
            ("=MATCH(\"C*\",B1:B4,0)", 4.0), ("=INDEX(A1:C4,2,3)", 2.0), ("=INDEX(A1:D1,3)", 1.0), ("=SUM(INDEX(A1:C4,0,3))", 10.0), ("=INDEX(C1:C4,MATCH(\"cl\",B1:B4,0))", 4.0), ("=OFFSET(A1,2,2)", 3.0), ("=SUM(OFFSET(A1,0,0,3))", 16.0), ("=SUM(OFFSET(A1,1,0,,3))", 5.0), ("=CHOOSE(2,5,6,7)", 6.0), ("=SUM(CHOOSE(2,A1:A4,C1:C4))", 10.0), ("=INDIRECT(\"C\"&3)", 3.0), ("=SUM(INDIRECT(\"Two!A1:B2\"))", 22.0),
        ]);
        texts(&[("=VLOOKUP(\"x\",B1:C4,2,FALSE)", "#N/A"), ("=VLOOKUP(\"nq\",B1:C4,3,FALSE)", "#REF!"), ("=VLOOKUP(1,B1:C4,0)", "#VALUE!"), ("=MATCH(0,C1:C4)", "#N/A"), ("=INDEX(A1:C4,9,1)", "#REF!"), ("=OFFSET(A1,-1,0)", "#REF!"), ("=CHOOSE(9,1)", "#VALUE!"), ("=INDIRECT(\"x\")", "#REF!")]);
    }
    #[test]
    fn working_with_texts() {
        texts(&[
            ("=LEFT(\"ESH7-CME\",4)", "ESH7"), ("=LEFT(\"abc\")", "a"), ("=RIGHT(\"ESH7-CME\",3)", "CME"), ("=RIGHT(\"ab\",9)", "ab"), ("=MID(\"ESH7-CME\",3,2)", "H7"), ("=MID(\"abc\",9,2)", ""), ("=FIND(\"-\",\"ESH7-CME\")", "5"), ("=FIND(\"c\",\"ABC\")", "#VALUE!"), ("=SEARCH(\"b?\",\"ABC\")", "2"), ("=FIND(\"a\",\"abca\",2)", "4"),
            ("=SUBSTITUTE(\"a-b-c\",\"-\",\"+\")", "a+b+c"), ("=SUBSTITUTE(\"a-b-c\",\"-\",\"+\",2)", "a-b+c"), ("=REPLACE(\"abcdef\",2,3,\"X\")", "aXef"), ("=TRIM(\"  a   b \")", "a b"), ("=UPPER(\"aB\")&LOWER(\"aB\")", "ABab"), ("=PROPER(\"es mini\")", "Es Mini"), ("=REPT(\"ab\",3)", "ababab"), ("=EXACT(\"a\",\"A\")", "FALSE"),
            ("=CHAR(65)", "A"), ("=CODE(\"A\")", "65"), ("=LEN(\"süd\")", "3"), ("=CONCATENATE(\"a\",1,TRUE)", "a1TRUE"), ("=CONCAT(B1:B2)", "ESNQ"), ("=TEXTJOIN(\", \",TRUE,B1:B2,\"\",\"x\")", "ES, NQ, x"), ("=VALUE(\"1,250.5\")", "1250.5"), ("=VALUE(\"5%\")", "0.05"), ("=VALUE(\"nan\")", "#VALUE!"), ("=VALUE(\"\")", "#VALUE!"),
            ("=FIXED(1234.567)", "1,234.57"), ("=FIXED(-1234.5,0,TRUE)", "-1235"),
            ("=TEXT(1234.5,\"#,##0.00\")", "1,234.50"), ("=TEXT(0.256,\"0.0%\")", "25.6%"), ("=TEXT(-5,\"0.00\")", "-5.00"), ("=TEXT(-5,\"0;(0);zero\")", "(5)"), ("=TEXT(0,\"0;(0);zero\")", "zero"), ("=TEXT(2.5,\"0\")", "3"), ("=TEXT(1.5,\"0.##\")", "1.5"), ("=TEXT(7,\"000\")", "007"), ("=TEXT(12345,\"0.00E+00\")", "1.23E+04"), ("=TEXT(3,\"0 \"\"pts\"\"\")", "3 pts"), ("=TEXT(\"abc\",\"0\")", "abc"),
        ]);
    }
    #[test]
    fn dates_and_times() {
        nums(&[
            ("=DATE(2026,12,23)", 46_379.0), ("=DATE(2027,14,0)", 46_418.0 + 365.0), ("=TIME(18,0,0)", 0.75), ("=TODAY()", 46_379.0), ("=NOW()", 46_379.75), ("=YEAR(NOW())", 2026.0), ("=MONTH(NOW())", 12.0), ("=DAY(NOW())", 23.0), ("=HOUR(NOW())", 18.0), ("=MINUTE(TIME(9,31,7))", 31.0), ("=SECOND(TIME(9,31,7))", 7.0),
            ("=WEEKDAY(TODAY())", 4.0), ("=WEEKDAY(TODAY(),2)", 3.0), ("=WEEKDAY(TODAY(),3)", 2.0), ("=DATEVALUE(\"2026-12-23\")", 46_379.0), ("=TIMEVALUE(\"2026-12-23 06:00\")", 0.25), ("=EDATE(DATE(2027,1,31),1)", 46_446.0), ("=EOMONTH(DATE(2028,1,5),1)", 46_812.0), ("=DAYS(\"2026-12-23\",\"2026-12-20\")", 3.0),
        ]);
        texts(&[("=TEXT(NOW(),\"yyyy-mm-dd hh:mm:ss\")", "2026-12-23 18:00:00"), ("=TEXT(NOW(),\"ddd d mmm yy h:mm AM/PM\")", "Wed 23 Dec 26 6:00 PM"), ("=TEXT(TIME(9,5,0),\"h:m\")", "9:5"), ("=YEAR(-1)", "#NUM!")]);
        assert_eq!((looks(&parse("=NOW()").unwrap()).is_some(), looks(&parse("=NOW()+1").unwrap())), (true, None));
    }
    #[test]
    fn cells_move_and_stay() {
        let mv = |f: &str, r, c| refs(f, &|l| l.moved(r, c));
        assert_eq!(mv("=A1+$B$2+C$3*SUM(A1:A5)&\"A1\"", 1, 2), "=C2+$B$2+E$3*SUM(C2:C6)&\"A1\"");
        assert_eq!(mv("=ID2.SG1+LOG10(4)+SG1+Two!A1+'My A1'!$A1", 3, 3), "=ID2.SG1+LOG10(4)+SG1+Two!D4+'My A1'!$A4");
        assert_eq!((mv("A1", 1, 1), mv("=a1+B2", -1, 0), mv("=SUM(A:B)+SUM($1:2)", 1, 1)), ("A1".into(), "=#REF!+B1".into(), "=SUM(B:C)+SUM($1:3)".into()));
        let gone = |f: &str| refs(f, &|l| l.after(true, &|r| match r { 0 => Some(0), 1 | 2 => None, r => Some(r - 2) }));
        assert_eq!((gone("=A1+A4+SUM(A1:A3)+SUM(A2:A5)"), gone("=A2+SUM(A2:A3)+SUM(A:A)")), ("=A1+A2+SUM(A1:A1)+SUM(A2:A3)".into(), "=#REF!+SUM(#REF!)+SUM(A:A)".into()));
        assert_eq!((cell_ref("$AB$12"), cell_name(27, 11), cell_ref("SG1"), cell_ref("A0")), (Some((27, 11)), "AB12".into(), None, None));
    }
    #[test]
    fn mistakes_are_explained() {
        for (f, w) in [("=C >", "ends too early"), ("=(1+2", "')' expected"), ("=1 2", "was not understood"), ("", "ends too early"), ("=CROSSUP(C,SG1)", "no function CROSSUP"), ("=ROUND(1,2,3)", "ROUND(number, [digits]) does not take 3 values"), ("=MOD(1)", "1 value"), ("=\"a", "not closed"), ("=A1:", "two cells"), ("=MAX(1,2", "')' expected"), ("=C[x]", "C[-1]")] {
            let e = parse(f).unwrap_err();
            assert!(e.contains(w), "{f}: {e}");
        }
        let why = |f: &str| unknown(&parse(f).unwrap(), &T);
        assert_eq!((why("=AND(C>1, NOPE>1)"), why("=ID9.SG1"), why("=C+SG1+A1+Two!A1")), (Some("no NOPE".into()), Some("no ID9.SG1".into()), None));
        assert!(why("=Nope!A1").is_some() && why("=QUOTE(\"ES\",\"LAST\")").is_some());
        assert_eq!((hint("=1+ROUND(2,MAX(1,2)"), hint("=1+")), (Some("ROUND(number, [digits])".into()), None));
        assert!(parse(&format!("=1{}", "+1".repeat(5000))).is_err() && parse(&"(".repeat(5000)).is_err());
    }
    #[test]
    fn typed_texts_become_values() {
        assert_eq!([read("12.5"), read(" 5% "), read("1,250"), read("1E3"), read("-3")].map(|v| v.num()), [12.5, 0.05, 1250.0, 1000.0, -3.0]);
        assert_eq!((read("true"), read("#N/A"), read(""), read("2026-12-23 12:00")), (B(true), NA, Blank, N(46_379.5)));
        assert!(["nan", "inf", "ESH7-CME", "1,25", "1.5,000", "12 34", "e5"].iter().all(|t| matches!(read(t), S(_))));
        assert_eq!((N(1.5e-9).text(), N(1e20).text(), N(1e-6).text()), ("1.5E-9".into(), "1E20".into(), "0.000001".into()));
    }
    #[test]
    fn long_chains_do_not_use_the_stack() {
        let done = std::cell::RefCell::new(vec![false; 100_000]);
        settle(0usize, &|k| done.borrow()[k], &|k| if k + 1 < 100_000 && !done.borrow()[k + 1] { vec![k + 1] } else { done.borrow_mut()[k] = true; vec![] });
        assert!(done.borrow().iter().all(|d| *d));
    }
}
