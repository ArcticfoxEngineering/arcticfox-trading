pub mod parse;
pub mod run;
use af_sdk::sys::*;
use af_sdk::Ctx;
use parse::{fault, At, Ex, Fault, Kd, Lit, Op, St, KEYS};
use run::{Field, Fix, Node, One, Paint, Src, State, Stm, Tx, F};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::rc::Rc;

const AT_BAR: i32 = 100;
const PER_BAR: i32 = 64;
const SLOTS: usize = 500;

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "line {}: {}", self.at.0, self.text)
    }
}

pub struct Input {
    pub name: String,
    pub kind: u32,
    pub def: f64,
    pub min: f64,
    pub max: f64,
    text: CString,
}
#[derive(Default)]
pub struct Plot {
    pub name: String,
    pub style: u32,
    pub color: u32,
    pub color2: u32,
    pub width: u32,
    pattern: u32,
    auto: u32,
    quiet: bool,
    shift: Option<Fix>,
}
#[derive(Default)]
pub struct Script {
    pub name: String,
    pub flags: u32,
    pub inputs: Vec<Input>,
    pub plots: Vec<Plot>,
    code: Vec<Stm>,
    slots: usize,
    sites: usize,
    status: usize,
    draws: bool,
}

pub fn starter(s: Rc<Script>) -> Rc<dyn Fn() -> Box<dyn FnMut(*mut AfStudyCtx)>> {
    Rc::new(move || {
        let (s, mut st) = (s.clone(), State::default());
        Box::new(move |c| af_sdk::run_guarded(c, |sc| s.run(sc, &mut st)))
    })
}

pub fn failed(why: String) -> Rc<dyn Fn() -> Box<dyn FnMut(*mut AfStudyCtx)>> {
    Rc::new(move || { let why = why.clone(); Box::new(move |c| af_sdk::run_guarded(c, |sc| sc.fail(&why))) })
}

impl Script {
    pub fn run(&self, sc: &mut Ctx, st: &mut State) {
        if !sc.set_defaults() {
            return run::bar(self, sc, st);
        }
        sc.declare(self.flags);
        for (k, i) in self.inputs.iter().enumerate() {
            let t: &'static CStr = unsafe { std::mem::transmute::<&CStr, &'static CStr>(&i.text) };
            match i.kind {
                AF_INPUT_INT => { sc.input_int(k, &i.name, i.def as i32, i.min as i32..=i.max as i32); }
                AF_INPUT_BOOL => { sc.input_bool(k, &i.name, i.def != 0.0); }
                AF_INPUT_COLOR => { sc.input_color(k, &i.name, i.def as u32); }
                AF_INPUT_LIST => { sc.input_list(k, &i.name, i.def as i32, t); }
                AF_INPUT_TIME => { sc.input_time(k, &i.name, i.def as i32); }
                AF_INPUT_DATE => { sc.input_date(k, &i.name); }
                AF_INPUT_TEXT => sc.input_text(k, &i.name, t),
                AF_INPUT_CHART => { sc.input_chart(k, &i.name, 0); }
                AF_INPUT_STUDY => { sc.input_study(k, &i.name); }
                AF_INPUT_SUBGRAPH => {}
                _ => { sc.input_float(k, &i.name, i.def, i.min..=i.max); }
            }
        }
        for (k, p) in self.plots.iter().enumerate() {
            sc.subgraph_style(k, &p.name, p.style, p.color, p.color2, p.width);
            sc.pattern(k, p.pattern);
            sc.auto_color(k, p.auto);
            if p.quiet { sc.quiet(k); }
        }
    }
}


const COLORS: [(&str, u32); 13] = [
    ("green", 0x2be3a0), ("red", 0xff4d73), ("blue", 0x3b9dff), ("yellow", 0xffe066), ("orange", 0xff9d4d), ("purple", 0xc77dff), ("cyan", 0x22d3ee),
    ("pink", 0xff7ac6), ("lime", 0xa3ff12), ("white", 0xffffff), ("gray", 0x8a93a6), ("grey", 0x8a93a6), ("black", 0x000000),
];
const FIELDS: [(&str, Field); 27] = [
    ("open", Field::Open), ("high", Field::High), ("low", Field::Low), ("close", Field::Close), ("volume", Field::Volume), ("trades", Field::Trades), ("bid_volume", Field::BidVolume), ("ask_volume", Field::AskVolume),
    ("delta", Field::Delta), ("hl2", Field::Hl2), ("hlc3", Field::Hlc3), ("ohlc4", Field::Ohlc4), ("tr", Field::Tr), ("bar_index", Field::Index), ("poc", Field::Poc), ("time", Field::Time), ("hour", Field::Hour),
    ("minute", Field::Minute), ("second", Field::Second), ("date", Field::Date), ("year", Field::Year), ("month", Field::Month), ("month_day", Field::MonthDay), ("weekday", Field::Weekday), ("new_day", Field::NewDay),
    ("new_week", Field::NewWeek), ("new_month", Field::NewMonth),
];
const ONES: [(&str, One); 23] = [
    ("bars", One::Bars), ("first_bar", One::First), ("last_bar", One::Last), ("tick", One::Tick), ("point_value", One::Point), ("bar_seconds", One::Secs), ("session_start", One::From), ("session_end", One::Until),
    ("book_bids", One::Bids), ("book_asks", One::Asks), ("last_price", One::LastPx), ("last_size", One::LastQty), ("bid_wall_price", One::BidWallPx), ("bid_wall_size", One::BidWallQty), ("ask_wall_price", One::AskWallPx),
    ("ask_wall_size", One::AskWallQty), ("book_balance", One::Balance), ("position", One::Pos), ("position_price", One::PosPx), ("open_profit", One::OpenPl), ("closed_profit", One::ClosedPl),
    ("order_quantity", One::OrderQty), ("working_orders", One::Working),
];
const PRICES: [(&str, &str); 11] = [
    ("open", "Open"), ("high", "High"), ("low", "Low"), ("close", "Last"), ("volume", "Volume"), ("trades", "# of Trades"), ("ohlc4", "OHLC Avg"), ("hlc3", "HLC Avg"), ("hl2", "HL Avg"), ("bid_volume", "Bid Volume"), ("ask_volume", "Ask Volume"),
];
const AVERAGES: [&str; 7] = ["Exponential", "Linear Regression", "Simple", "Weighted", "Wilders", "Simple - Skip Zeros", "Smoothed"];
const CHART: [(&str, f64); 8] = [("open", 0.0), ("high", 1.0), ("low", 2.0), ("close", 3.0), ("volume", 4.0), ("trades", 5.0), ("bid_volume", 6.0), ("ask_volume", 7.0)];
fn sign(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v.signum() }
}
type Math = fn(f64) -> f64;
const MATH: [(&str, Math); 15] = [
    ("abs", f64::abs), ("sign", sign), ("sqrt", f64::sqrt), ("exp", f64::exp), ("ln", f64::ln), ("log10", f64::log10), ("sin", f64::sin), ("cos", f64::cos), ("tan", f64::tan), ("asin", f64::asin), ("acos", f64::acos),
    ("atan", f64::atan), ("floor", f64::floor), ("ceil", f64::ceil), ("int", f64::trunc),
];
const FUNS: [(&str, F, &str); 48] = [
    ("sma", F::Sma, "x! n"), ("ema", F::Ema, "x! n"), ("rma", F::Rma, "x! n"), ("wma", F::Wma, "x! n"), ("average", F::Average, "x! n type"), ("linreg", F::Linreg, "x! n ahead=0"), ("slope", F::Slope, "x! n"),
    ("sum", F::Sum, "x! n"), ("cum", F::Cum, "x!"), ("highest", F::Highest, "x! n"), ("lowest", F::Lowest, "x! n"), ("highest_bars", F::HighestBars, "x! n"), ("lowest_bars", F::LowestBars, "x! n"),
    ("change", F::Change, "x! n=1"), ("stdev", F::Stdev, "x! n"), ("median", F::Median, "x! n"), ("percent_rank", F::Rank, "x! n"), ("correlation", F::Corr, "x! y! n"), ("crossover", F::Over, "a! b!"),
    ("crossunder", F::Under, "a! b!"), ("cross", F::Cross, "a! b!"), ("count", F::Count, "cond! n"), ("bars_since", F::Since, "cond!"), ("value_when", F::When, "cond! x! k=0"), ("pivot_high", F::PivotHigh, "x! left right"),
    ("pivot_low", F::PivotLow, "x! left right"), ("nz", F::Nz, "x y=0"), ("is_na", F::IsNa, "x"), ("pow", F::Pow, "x y"), ("round", F::Round, "x digits=0"), ("round_tick", F::RoundTick, "x"), ("rgb", F::Rgb, "r g b"),
    ("mix", F::Mix, "a b amount=0.5"), ("min", F::Min, "..."), ("max", F::Max, "..."), ("avg", F::Avg, "..."), ("volume_at", F::VolAt, "price back=0"), ("bid_volume_at", F::BidAt, "price back=0"),
    ("ask_volume_at", F::AskAt, "price back=0"), ("levels", F::Levels, "back=0"), ("level_price", F::LevelPx, "k back=0"), ("level_bid", F::LevelBid, "k back=0"), ("level_ask", F::LevelAsk, "k back=0"),
    ("book_bid_price", F::BookBidPx, "k=0"), ("book_bid_size", F::BookBidQty, "k=0"), ("book_ask_price", F::BookAskPx, "k=0"), ("book_ask_size", F::BookAskQty, "k=0"), ("trunc", F::Round, "x digits=0"),
];
const ACTS: [&str; 18] = ["indicator", "plot", "hline", "mark", "fill", "bar_color", "background", "label", "line", "box", "status", "alert", "log", "buy", "sell", "close_position", "cancel_orders", "input"];

pub struct Group {
    pub name: &'static str,
    pub words: Vec<(&'static str, &'static str)>,
}
pub fn help() -> Vec<Group> {
    let mut v: Vec<Group> = vec![];
    for l in include_str!("words.txt").lines() {
        if let Some(n) = l.strip_prefix("# ") { v.push(Group { name: n, words: vec![] }); }
        else if let (Some(g), Some(w)) = (v.last_mut(), l.split_once(" :: ")) { g.words.push(w); }
    }
    v
}
pub fn samples() -> Vec<(&'static str, &'static str)> {
    include_str!("samples.afi").split("//// ").skip(1).filter_map(|s| s.split_once('\n')).map(|(n, t)| (n.trim(), t)).collect()
}
pub fn names(how: &str) -> Vec<String> {
    let (mut v, mut deep, mut w) = (vec![], 0, String::new());
    for c in how.chars().chain([' ']) {
        if deep == 0 && (c.is_ascii_alphanumeric() || c == '_' || c == '.') { w.push(c); continue; }
        if !w.is_empty() { v.push(std::mem::take(&mut w)); }
        deep += (c == '(') as i32 - (c == ')') as i32;
    }
    v
}
fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase()
}
fn apart(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let new = (corner + (x != y) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], new);
        }
    }
    row[b.len()]
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tint {
    Remark,
    Text,
    Number,
    Key,
    Word,
    Color(u32),
}
pub fn tints(line: &str) -> Vec<(usize, usize, Tint)> {
    thread_local!(static WORDS: std::collections::HashSet<String> = help().iter().skip(1).flat_map(|g| &g.words).flat_map(|w| names(w.0)).chain(["indicator", "na", "true", "false", "pi", "input"].map(String::from)).collect());
    let c: Vec<char> = line.chars().collect();
    let (mut v, mut i) = (vec![], 0);
    while i < c.len() {
        let run = |from: usize, f: &dyn Fn(char) -> bool| from + c[from..].iter().take_while(|x| f(**x)).count();
        let j = match c[i] {
            '/' if c.get(i + 1) == Some(&'/') => { v.push((i, c.len(), Tint::Remark)); c.len() }
            '"' => { let j = (run(i + 1, &|x| x != '"') + 1).min(c.len()); v.push((i, j, Tint::Text)); j }
            '#' => { let j = run(i + 1, &|x| x.is_ascii_hexdigit()); let s: String = c[i + 1..j].iter().collect(); v.push((i, j, if j == i + 7 { Tint::Color(u32::from_str_radix(&s, 16).unwrap_or(0)) } else { Tint::Number })); j }
            x if x.is_ascii_digit() => { let j = run(i, &|x| x.is_ascii_digit() || x == '.' || x == ':'); v.push((i, j, Tint::Number)); j }
            x if x.is_alphabetic() || x == '_' => {
                let j = run(i, &|x| x.is_alphanumeric() || x == '_' || x == '.');
                let w: String = c[i..j].iter().collect();
                if KEYS.contains(&w.as_str()) { v.push((i, j, Tint::Key)); } else if let Some(k) = COLORS.iter().find(|k| k.0 == w && k.1 != 0) { v.push((i, j, Tint::Color(k.1))); } else if WORDS.with(|s| s.contains(&w)) { v.push((i, j, Tint::Word)); }
                j
            }
            _ => i + 1,
        };
        i = j;
    }
    v
}


#[derive(Clone)]
enum Bind {
    Slot(usize),
    In(usize),
    Text(usize),
    Price(usize),
    List(usize, Vec<String>),
    Study(usize),
}
struct Scope {
    names: HashMap<String, Bind>,
    from: usize,
    now_and_then: bool,
}
struct Fun {
    ours: bool,
    params: Vec<String>,
    body: Vec<St>,
}
struct Comp {
    s: Script,
    scopes: Vec<Scope>,
    funs: HashMap<String, Rc<Fun>>,
    inside: Vec<String>,
    blocks: usize,
    loops: usize,
    calls: usize,
}
type Res<T> = Result<T, Fault>;
type Args = [(Option<String>, Ex)];

pub fn compile(src: &str, name: &str) -> Res<Script> {
    let mut c = Comp { s: Script { name: name.into(), ..Default::default() }, scopes: vec![Scope { names: HashMap::new(), from: 0, now_and_then: false }], funs: HashMap::new(), inside: vec![], blocks: 0, loops: 0, calls: 0 };
    let own = parse::parse(include_str!("prelude.afi"))?;
    let code = parse::parse(src)?;
    for (mine, s) in own.iter().map(|s| (true, s)).chain(code.iter().map(|s| (false, s))) {
        let St::Fun(at, n, p, b) = s else { continue };
        if !mine && c.taken(n) { return fault(*at, format!("{n} is a word of the language already: choose another name")); }
        if let Some(p) = p.iter().find(|p| !mine && c.taken(p)) { return fault(*at, format!("{p} is a word of the language already: choose another name for it in {n}()")); }
        if c.funs.insert(n.clone(), Rc::new(Fun { ours: mine, params: p.clone(), body: b.clone() })).is_some() { return fault(*at, format!("there are two functions with the name {n}")); }
    }
    c.s.code = c.block(&code)?;
    if c.s.plots.is_empty() && !c.s.draws && c.s.sites == 0 {
        return fault((1, 1), "the script shows nothing yet: add a line like plot(close, \"Close\")");
    }
    Ok(c.s)
}

impl Comp {
    fn slot(&mut self) -> usize {
        self.s.slots += 1;
        self.s.slots - 1
    }
    fn site(&mut self) -> usize {
        self.s.sites += 1;
        self.s.sites - 1
    }
    fn look(&self, n: &str) -> Option<&Bind> {
        self.scopes.last()?.names.get(n).or_else(|| self.scopes[0].names.get(n))
    }
    fn taken(&self, n: &str) -> bool {
        FIELDS.iter().any(|f| f.0 == n) || ONES.iter().any(|f| f.0 == n) || COLORS.iter().any(|f| f.0 == n) || FUNS.iter().any(|f| f.0 == n) || MATH.iter().any(|f| f.0 == n) || ACTS.contains(&n) || KEYS.contains(&n)
            || matches!(n, "na" | "true" | "false" | "pi" | "symbol" | "text" | "price_text" | "time_text" | "study" | "chart" | "chart_study")
            || self.funs.get(n).is_some_and(|f| f.ours)
    }
    fn unknown<T>(&self, at: At, n: &str, call: bool) -> Res<T> {
        let mine = self.scopes.iter().flat_map(|s| s.names.keys().cloned()).chain(self.funs.keys().cloned());
        let all = help().into_iter().skip(1).flat_map(|g| g.words).flat_map(|w| names(w.0)).chain(mine);
        let near = all.map(|w| (apart(&w, n), w)).filter(|w| w.0 <= 2.min(n.len() / 2)).min();
        let tail = match near { Some((_, w)) => format!(" Did you mean {w}?"), None if call => String::new(), None => format!(" A value that goes on from bar to bar begins with: var {n} = 0") };
        fault(at, format!("{n}{} is not known here.{tail}", if call { "()" } else { "" }))
    }
    fn block(&mut self, v: &[St]) -> Res<Vec<Stm>> {
        let mut o = vec![];
        for s in v { self.stmt(s, &mut o)?; }
        if self.s.slots > SLOTS { return fault((1, 1), "the script is too large: it uses too many names and functions"); }
        Ok(o)
    }
    fn part(&mut self, v: &[St], round: bool) -> Res<Vec<Stm>> {
        self.blocks += 1;
        self.loops += round as usize;
        let r = self.block(v);
        self.blocks -= 1;
        self.loops -= round as usize;
        r
    }
    fn top(&self) -> bool {
        self.scopes.len() == 1 && self.blocks == 0
    }
    fn own(&mut self, at: At, n: &str) -> Res<(usize, bool)> {
        if self.taken(n) { return fault(at, format!("{n} is a word of the language and cannot get a value: choose another name")); }
        match self.scopes.last().and_then(|s| s.names.get(n)) {
            Some(Bind::Slot(k)) => Ok((*k, false)),
            Some(_) => fault(at, format!("{n} is a setting: only the user changes it")),
            None => {
                let k = self.slot();
                self.scopes.last_mut().unwrap().names.insert(n.into(), Bind::Slot(k));
                Ok((k, true))
            }
        }
    }
    fn stmt(&mut self, s: &St, o: &mut Vec<Stm>) -> Res<()> {
        match s {
            St::Set(at, n, op, var, e) => {
                if let Kd::Call(f, args) = &e.k {
                    if f == "input" || f.starts_with("input.") {
                        if !self.top() || *var || op.is_some() { return fault(*at, "settings stand by themselves, outside of if, loops and functions: length = input(\"Length\", 20)"); }
                        return self.input(*at, n, f, e.at, args);
                    }
                }
                if *var && self.blocks > 0 { return fault(*at, "var stands at the start, outside of if and loops"); }
                if self.is_text(e) { return fault(e.at, "a name can only keep numbers. Write the text at the place where it is shown"); }
                let v = self.num(e)?;
                let (k, new) = self.own(*at, n)?;
                if op.is_some() && new { return fault(*at, format!("{n} has no value to start with. Write before it: var {n} = 0")); }
                o.push(match op {
                    Some(op) => Stm::Set(k, Node::Bin(*op, Box::new((Node::Get(Src::Slot(k)), v)))),
                    None if *var => Stm::Start(k, v),
                    None => Stm::Set(k, v),
                });
            }
            St::If(c, a, b) => {
                let (mut c, mut a, mut b) = (c, a, b);
                let mut parts = vec![];
                let mut rest = loop {
                    parts.push((self.num(c)?, self.part(a, false)?));
                    match &b[..] {
                        [St::If(x, y, z)] => { (c, a, b) = (x, y, z); self.blocks += 1; }
                        _ => break self.part(b, false)?,
                    }
                };
                self.blocks -= parts.len() - 1;
                let (c, a) = parts.remove(0);
                for (c, a) in parts.into_iter().rev() { rest = vec![Stm::If(c, a, rest)]; }
                o.push(Stm::If(c, a, rest));
            }
            St::For(at, n, a, b, c, body) => {
                let (a, b) = (self.num(a)?, self.num(b)?);
                let c = match c { Some(c) => self.num(c)?, None => Node::Num(1.0) };
                let k = self.own(*at, n)?.0;
                let body = self.part(body, true)?;
                o.push(Stm::For(k, a, b, c, body, at.0));
            }
            St::While(c, body) => {
                self.blocks += 1;
                let e = self.num(c);
                self.blocks -= 1;
                let body = self.part(body, true)?;
                o.push(Stm::While(e?, body, c.at.0));
            }
            St::Break(at) | St::Next(at) => {
                if self.loops == 0 { return fault(*at, "this only works inside of a loop"); }
                o.push(if matches!(s, St::Break(_)) { Stm::Break } else { Stm::Next });
            }
            St::Return(at, e) => {
                if self.scopes.len() == 1 { return fault(*at, "return only works inside of a function"); }
                let v = match e { Some(e) => self.num(e)?, None => Node::Num(f64::NAN) };
                o.push(Stm::Ret(v));
                self.blocks += 1;
                let from = self.s.slots;
                if let Some(s) = self.scopes.last_mut().filter(|s| !s.now_and_then) { (s.now_and_then, s.from) = (true, from); }
            }
            St::Fun(at, ..) => if !self.top() { return fault(*at, "a function cannot stand inside of something else"); },
            St::Do(e) => {
                let Kd::Call(n, args) = &e.k else { return Ok(()) };
                if ACTS.contains(&n.as_str()) || n.starts_with("input.") { return self.act(e.at, n, args, o); }
                if !self.funs.contains_key(n) || self.taken(n) {
                    return if self.taken(n) { fault(e.at, format!("the value of {n}() is not used: keep it with name = {n}(...)")) } else { self.unknown(e.at, n, true) };
                }
                let v = self.call(e.at, n, args)?;
                o.push(Stm::Do(v));
            }
        }
        Ok(())
    }

    fn bind<'e>(&self, at: At, n: &str, sig: &str, args: &'e Args) -> Res<Vec<Option<&'e Ex>>> {
        let p: Vec<&str> = sig.split_whitespace().collect();
        let word = |s: &str| s.split(['!', '=']).next().unwrap_or("").to_string();
        let how = || format!("{n}({})", p.iter().filter(|s| !s.contains('=')).map(|s| word(s)).collect::<Vec<_>>().join(", "));
        let mut v = vec![None; p.len()];
        for (k, (name, e)) in args.iter().enumerate() {
            let at_k = match name {
                Some(w) => match p.iter().position(|s| word(s) == *w) { Some(k) => k, None => return fault(e.at, format!("{n}() has no value with the name {w}. It has: {}", p.iter().map(|s| word(s)).collect::<Vec<_>>().join(", "))) },
                None => k,
            };
            if at_k >= p.len() { return fault(e.at, format!("too many values: {} is what {n}() takes", how())); }
            if v[at_k].replace(e).is_some() { return fault(e.at, format!("{} is given twice", word(p[at_k]))); }
        }
        match p.iter().zip(&v).find(|(s, v)| v.is_none() && !s.contains('=')) { Some((s, _)) => fault(at, format!("{} is missing: write {}", word(s), how())), None => Ok(v) }
    }
    fn fixed(&self, n: &str) -> Option<f64> {
        Some(match n { "na" => f64::NAN, "true" => 1.0, "false" => 0.0, "pi" => std::f64::consts::PI, n => COLORS.iter().find(|c| c.0 == n)?.1 as f64 })
    }
    fn plain(&self, e: &Ex) -> Option<f64> {
        match &e.k {
            Kd::Num(v, _) => Some(*v),
            Kd::Neg(a) => self.plain(a).map(|v| -v),
            Kd::Id(n) => self.fixed(n),
            Kd::Call(n, a) if n == "rgb" && a.len() == 3 => { let c = |k: usize| self.plain(&a[k].1).map(|v| v.clamp(0.0, 255.0) as u32); Some(((c(0)? << 16) | (c(1)? << 8) | c(2)?) as f64) }
            _ => None,
        }
    }
    fn fix(&self, e: &Ex) -> Res<Fix> {
        if let Some(v) = self.plain(e) { return Ok(Fix::Num(v)); }
        match &e.k { Kd::Id(n) => if let Some(Bind::In(k)) = self.look(n) { return Ok(Fix::In(*k)); }, _ => {} }
        fault(e.at, "a plain number or a setting is needed here")
    }
    fn id(&self, at: At, n: &str) -> Res<Node> {
        if let Some(v) = self.fixed(n) { return Ok(Node::Num(v)); }
        if let Some(f) = FIELDS.iter().find(|f| f.0 == n) { return Ok(Node::Get(Src::Of(f.1))); }
        if let Some(f) = ONES.iter().find(|f| f.0 == n) { return Ok(Node::One(f.1)); }
        match self.look(n) {
            Some(Bind::Slot(k)) => Ok(Node::Get(Src::Slot(*k))),
            Some(Bind::In(k) | Bind::List(k, _)) => Ok(Node::In(*k)),
            Some(Bind::Price(k)) => Ok(Node::Get(Src::Price(*k))),
            Some(Bind::Study(k)) => Ok(Node::Get(Src::Study(Fix::In(*k), Fix::In(*k + 1)))),
            Some(Bind::Text(_)) => fault(at, format!("{n} is a text, a number is needed here")),
            None if self.taken(n) || self.funs.contains_key(n) => fault(at, format!("{n} is a function: write {n}(...)")),
            None => self.unknown(at, n, false),
        }
    }
    fn num(&mut self, e: &Ex) -> Res<Node> {
        Ok(match &e.k {
            Kd::Num(v, _) => Node::Num(*v),
            Kd::Str(_) => return fault(e.at, "a number is needed here, not a text"),
            Kd::Id(n) => self.id(e.at, n)?,
            Kd::Neg(a) => match self.num(a)? { Node::Num(v) => Node::Num(-v), n => Node::Neg(Box::new(n)) },
            Kd::Not(a) => Node::Not(Box::new(self.num(a)?)),
            Kd::Bin(op, a, b) => {
                let b = match (op, self.choice(a, b)?, self.choice(b, a)?) {
                    (Op::Eq | Op::Ne, Some(x), _) | (Op::Eq | Op::Ne, _, Some(x)) => x,
                    _ => (self.num(a)?, self.num(b)?),
                };
                Node::Bin(*op, Box::new(b))
            }
            Kd::Pick(a, b, c) => Node::Pick(Box::new((self.num(a)?, self.num(b)?, self.num(c)?))),
            Kd::Back(a, b) => {
                let (s, put) = self.series(a)?;
                let b = self.num(b)?;
                wrap(put.into_iter().collect(), Node::Back(s, Box::new(b)))
            }
            Kd::Call(n, args) => self.call(e.at, n, args)?,
        })
    }
    fn choice(&self, a: &Ex, b: &Ex) -> Res<Option<(Node, Node)>> {
        let (Kd::Id(n), Kd::Str(t)) = (&a.k, &b.k) else { return Ok(None) };
        let Some(Bind::List(k, v)) = self.look(n) else { return Ok(None) };
        match v.iter().position(|c| c.eq_ignore_ascii_case(t)) { Some(i) => Ok(Some((Node::In(*k), Node::Num(i as f64)))), None => fault(b.at, format!("{n} has no choice \"{t}\". It has: {}", v.join(", "))) }
    }
    fn series(&mut self, e: &Ex) -> Res<(Src, Option<(usize, Node)>)> {
        if let Some(v) = self.plain(e) { return Ok((Src::Fix(Fix::Num(v)), None)); }
        match &e.k {
            Kd::Id(n) => {
                if let Some(f) = FIELDS.iter().find(|f| f.0 == n) { return Ok((Src::Of(f.1), None)); }
                match self.look(n) {
                    Some(Bind::Slot(k)) => {
                        let s = self.scopes.last().unwrap();
                        if s.now_and_then && *k >= s.from { return fault(e.at, EVERY); }
                        return Ok((Src::Slot(*k), None));
                    }
                    Some(Bind::In(k) | Bind::List(k, _)) => return Ok((Src::Fix(Fix::In(*k)), None)),
                    Some(Bind::Price(k)) => return Ok((Src::Price(*k), None)),
                    Some(Bind::Study(k)) => return Ok((Src::Study(Fix::In(*k), Fix::In(*k + 1)), None)),
                    _ => {}
                }
            }
            Kd::Call(n, args) if matches!(n.as_str(), "study" | "chart" | "chart_study") => {
                let sig = match n.as_str() { "study" => "id subgraph", "chart" => "number what", _ => "number id subgraph" };
                let a: Vec<&Ex> = self.bind(e.at, n, sig, args)?.into_iter().flatten().collect();
                let s = match n.as_str() {
                    "study" => Src::Study(self.fix(a[0])?, self.fix(a[1])?),
                    "chart" => {
                        let what = match &a[1].k { Kd::Id(w) => CHART.iter().find(|c| c.0 == w).map(|c| c.1), _ => None };
                        let Some(w) = what else { return fault(a[1].at, "open, high, low, close, volume, trades, bid_volume or ask_volume is needed here") };
                        Src::Chart(self.fix(a[0])?, Fix::Num(0.0), Fix::Num(w))
                    }
                    _ => Src::Chart(self.fix(a[0])?, self.fix(a[1])?, self.fix(a[2])?),
                };
                return Ok((s, None));
            }
            _ => {}
        }
        let v = self.num(e)?;
        if self.blocks > 0 { return fault(e.at, EVERY); }
        let k = self.slot();
        Ok((Src::Slot(k), Some((k, v))))
    }
    fn call(&mut self, at: At, n: &str, args: &Args) -> Res<Node> {
        if let Some(f) = self.funs.get(n).cloned() { return self.inline(at, n, &f, args); }
        if let Some(m) = MATH.iter().find(|m| m.0 == n) {
            let a = self.bind(at, n, "x", args)?;
            return Ok(Node::Math(m.1, Box::new(self.num(a[0].unwrap())?)));
        }
        if matches!(n, "study" | "chart" | "chart_study") { return Ok(Node::Get(self.series(&Ex { at, k: Kd::Call(n.into(), args.to_vec()) })?.0)); }
        let Some((_, f, sig)) = FUNS.iter().find(|f| f.0 == n).copied() else {
            if ACTS.contains(&n) || n.starts_with("input.") { return fault(at, format!("{n}() gives no value here: it stands on a line of its own{}", if n.starts_with("input") { ", as name = input(...)" } else { "" })); }
            if matches!(n, "text" | "price_text" | "time_text") { return fault(at, "a number is needed here, not a text"); }
            return if self.taken(n) { fault(at, format!("{n} is no function: write it without ( )")) } else { self.unknown(at, n, true) };
        };
        if sig == "..." {
            if args.is_empty() { return fault(at, format!("{n}() needs at least one value")); }
            let v = args.iter().map(|a| self.num(&a.1)).collect::<Res<Vec<_>>>()?;
            return Ok(Node::Fun(f, vec![], v, usize::MAX));
        }
        let a = self.bind(at, n, sig, args)?;
        let (mut put, mut s, mut v) = (vec![], vec![], vec![]);
        for (p, e) in sig.split_whitespace().zip(a) {
            if p.ends_with('!') {
                let (src, first) = self.series(e.unwrap())?;
                s.push(src);
                put.extend(first);
            } else {
                v.push(match e { Some(e) => self.num(e)?, None => Node::Num(p.split_once('=').and_then(|d| d.1.parse().ok()).unwrap_or(f64::NAN)) });
            }
        }
        let own = if matches!(f, F::Ema | F::Rma | F::Average | F::Cum | F::Since | F::When) {
            if self.blocks > 0 { return fault(at, EVERY); }
            self.slot()
        } else { usize::MAX };
        Ok(wrap(put, Node::Fun(f, s, v, own)))
    }
    fn inline(&mut self, at: At, n: &str, f: &Fun, args: &Args) -> Res<Node> {
        if self.inside.iter().any(|x| x == n) { return fault(at, format!("{n}() uses itself, which is not possible")); }
        self.calls += 1;
        if self.calls > 3000 || self.inside.len() > 30 { return fault(at, "the functions of this script use each other too many times"); }
        let v = self.bind(at, n, &f.params.join(" "), args)?.into_iter().map(|e| self.num(e.unwrap())).collect::<Res<Vec<_>>>()?;
        let mut scope = Scope { names: HashMap::new(), from: self.s.slots, now_and_then: self.blocks > 0 };
        let mut o = vec![];
        for (p, v) in f.params.iter().zip(v) {
            let k = self.slot();
            scope.names.insert(p.clone(), Bind::Slot(k));
            o.push(Stm::Set(k, v));
        }
        self.scopes.push(scope);
        self.inside.push(n.into());
        let (loops, blocks) = (std::mem::take(&mut self.loops), self.blocks);
        let r = self.block(&f.body);
        (self.loops, self.blocks) = (loops, blocks);
        self.inside.pop();
        self.scopes.pop();
        o.extend(r.map_err(|e| if f.ours || self.blocks > 0 && e.text == EVERY { Fault { at, text: e.text } } else { e })?);
        Ok(Node::Body(o))
    }

    fn is_text(&self, e: &Ex) -> bool {
        match &e.k {
            Kd::Str(_) => true,
            Kd::Id(n) => n == "symbol" || matches!(self.look(n), Some(Bind::Text(_))),
            Kd::Bin(Op::Add, a, b) | Kd::Pick(_, a, b) => self.is_text(a) || self.is_text(b),
            Kd::Call(n, _) => matches!(n.as_str(), "text" | "price_text" | "time_text"),
            _ => false,
        }
    }
    fn text(&mut self, e: &Ex) -> Res<Tx> {
        Ok(match &e.k {
            Kd::Str(s) => Tx::Lit(s.clone()),
            Kd::Id(n) if n == "symbol" => Tx::Symbol,
            Kd::Id(n) if matches!(self.look(n), Some(Bind::Text(_) | Bind::List(..))) => match self.look(n) { Some(Bind::List(k, v)) => Tx::Choice(*k, v.clone()), Some(Bind::Text(k)) => Tx::In(*k), _ => Tx::Symbol },
            Kd::Bin(Op::Add, a, b) if self.is_text(e) => Tx::Join(vec![self.text(a)?, self.text(b)?]),
            Kd::Pick(c, a, b) if self.is_text(e) => Tx::Pick(self.num(c)?, Box::new(self.text(a)?), Box::new(self.text(b)?)),
            Kd::Call(n, args) if n == "text" => {
                let a = self.bind(e.at, n, "x digits=", args)?;
                if self.is_text(a[0].unwrap()) { return self.text(a[0].unwrap()); }
                Tx::Num(self.num(a[0].unwrap())?, match a[1] { Some(d) => Some(self.num(d)?), None => None })
            }
            Kd::Call(n, args) if n == "price_text" || n == "time_text" => { let a = self.bind(e.at, n, "x", args)?; let v = self.num(a[0].unwrap())?; if n == "price_text" { Tx::Price(v) } else { Tx::Time(v) } }
            _ => Tx::Num(self.num(e)?, None),
        })
    }
    fn name(&self, e: Option<&Ex>, or: &str) -> Res<String> {
        match e { None => Ok(or.into()), Some(Ex { k: Kd::Str(s), .. }) if !s.trim().is_empty() => Ok(s.trim().into()), Some(e) => fault(e.at, "a name in quotes is needed here") }
    }

    fn input(&mut self, at: At, n: &str, f: &str, call: At, args: &Args) -> Res<()> {
        if self.taken(n) { return fault(at, format!("{n} is a word of the language: choose another name")); }
        if self.look(n).is_some() { return fault(at, format!("{n} is there already")); }
        let k = self.s.inputs.len();
        if k + 2 > AF_MAX_INPUTS { return fault(at, format!("an indicator has at most {AF_MAX_INPUTS} settings")); }
        let c = |s: &str| CString::new(s.replace('\0', "")).unwrap_or_default();
        let list = |v: &[&str]| c(&v.join(";"));
        let mut i = Input { name: String::new(), kind: AF_INPUT_FLOAT, def: 0.0, min: -1e12, max: 1e12, text: c("") };
        let bind = match f {
            "input" => {
                let a = self.bind(call, f, "name value a= b= min= max= choices=", args)?;
                i.name = self.name(a[0], n)?;
                let e = a[1].unwrap();
                let num = |e: Option<&Ex>| match e { None => Ok(None), Some(e) => match self.plain(e) { Some(v) => Ok(Some(v)), None => fault(e.at, "a plain number is needed here") } };
                if let Kd::Str(t) = &e.k {
                    let Some(Ex { k: Kd::Str(all), at }) = a[2].or(a[6]) else {
                        i.kind = AF_INPUT_TEXT;
                        i.text = c(t);
                        self.s.inputs.push(i);
                        self.scopes[0].names.insert(n.into(), Bind::Text(k));
                        return Ok(());
                    };
                    let v: Vec<String> = all.split(';').map(|s| s.trim().to_string()).collect();
                    let Some(d) = v.iter().position(|c| c.eq_ignore_ascii_case(t.trim())) else { return fault(*at, format!("\"{t}\" is not one of the choices")) };
                    (i.kind, i.def, i.text) = (AF_INPUT_LIST, d as f64, c(&v.join(";")));
                    Bind::List(k, v)
                } else if let Some(p) = match &e.k { Kd::Id(w) => PRICES.iter().position(|p| p.0 == w), _ => None } {
                    (i.kind, i.def, i.text) = (AF_INPUT_LIST, p as f64, list(&PRICES.map(|p| p.1)));
                    Bind::Price(k)
                } else {
                    let Some(v) = self.plain(e).filter(|v| v.is_finite()) else { return fault(e.at, "a setting starts with a plain value: a number, true, false, a colour, a time, a text or a price like close") };
                    let lit = match &e.k { Kd::Num(_, l) => Some(*l), Kd::Neg(a) => match a.k { Kd::Num(_, l) => Some(l), _ => None }, _ => None };
                    i.def = v;
                    let (lo, hi) = (num(a[2].or(a[4]))?, num(a[3].or(a[5]))?);
                    match (&e.k, lit) {
                        (Kd::Id(w), _) if w == "true" || w == "false" => i.kind = AF_INPUT_BOOL,
                        (_, Some(Lit::Time)) => i.kind = AF_INPUT_TIME,
                        (_, Some(Lit::Int)) => (i.kind, i.min, i.max) = (AF_INPUT_INT, lo.unwrap_or(-1e9), hi.unwrap_or(1e9)),
                        (_, Some(Lit::Dec)) => (i.min, i.max) = (lo.unwrap_or(i.min), hi.unwrap_or(i.max)),
                        _ => i.kind = AF_INPUT_COLOR,
                    }
                    if i.min > i.max || i.kind <= AF_INPUT_FLOAT && !(i.min..=i.max).contains(&v) { return fault(e.at, "this value is not between the smallest and the largest one"); }
                    Bind::In(k)
                }
            }
            "input.average" => {
                let a = self.bind(call, f, "name value=", args)?;
                i.name = self.name(a[0], n)?;
                let t = self.name(a[1], "Exponential")?;
                let Some(d) = AVERAGES.iter().position(|x| plain(x) == plain(&t)) else { return fault(call, format!("there is no average \"{t}\". There are: {}", AVERAGES.join(", "))) };
                (i.kind, i.def, i.text) = (AF_INPUT_LIST, d as f64, list(&AVERAGES));
                Bind::List(k, AVERAGES.map(String::from).to_vec())
            }
            "input.study" | "input.chart" | "input.date" => {
                let a = self.bind(call, f, "name", args)?;
                i.name = self.name(a[0], n)?;
                i.kind = match f { "input.study" => AF_INPUT_STUDY, "input.chart" => AF_INPUT_CHART, _ => AF_INPUT_DATE };
                if f == "input.study" { Bind::Study(k) } else { Bind::In(k) }
            }
            _ => return fault(call, format!("there is no {f}: use input, input.average, input.study, input.chart or input.date")),
        };
        self.s.inputs.push(i);
        if let Bind::Study(_) = bind { self.s.inputs.push(Input { name: String::new(), kind: AF_INPUT_SUBGRAPH, def: 1.0, min: 1.0, max: 60.0, text: c("") }); }
        self.scopes[0].names.insert(n.into(), bind);
        Ok(())
    }

    fn plot(&mut self, at: At, p: Plot) -> Res<usize> {
        if self.loops > 0 { return fault(at, "this cannot stand inside of a loop: it has one value at each bar"); }
        if self.s.plots.len() >= 60 { return fault(at, "an indicator has at most 60 plots"); }
        self.s.plots.push(p);
        Ok(self.s.plots.len() - 1)
    }
    fn paint(&mut self, e: Option<&Ex>, or: u32) -> Res<(u32, u32, Paint)> {
        let Some(e) = e else { return Ok((or, 0, Paint::Set)) };
        if let Some(v) = self.plain(e) { return Ok((if v.is_nan() { or } else { v as u32 }, 0, Paint::Set)); }
        if let Kd::Pick(c, a, b) = &e.k {
            let known = |e: &Ex| self.plain(e).filter(|v| !v.is_nan()).map(|v| v as u32);
            if let (Some(a), Some(b)) = (known(a), known(b)) { return Ok((a, b.max(1), Paint::Two(self.num(c)?))); }
        }
        let first = match &e.k { Kd::Pick(_, a, b) => self.color(a).or(self.color(b)), _ => self.color(e) };
        Ok((first.unwrap_or(or), 0, Paint::Any(self.num(e)?)))
    }
    fn color(&self, e: &Ex) -> Option<u32> {
        if let Kd::Id(n) = &e.k { if let Some(Bind::In(k)) = self.look(n) { return Some(self.s.inputs[*k].def as u32); } }
        self.plain(e).filter(|v| !v.is_nan()).map(|v| v as u32)
    }
    fn whole(&self, e: Option<&Ex>, or: u32, lo: u32, hi: u32) -> Res<u32> {
        match e { None => Ok(or), Some(e) => match self.plain(e) { Some(v) if v.is_finite() => Ok((v.max(0.0) as u32).clamp(lo, hi)), _ => fault(e.at, "a plain number is needed here: the user changes it in the settings of the plot") } }
    }
    fn word<'e>(&self, e: &'e Ex) -> Res<&'e str> {
        match &e.k { Kd::Id(n) | Kd::Str(n) => Ok(n), _ => fault(e.at, "a word is needed here") }
    }
    fn style(&self, e: Option<&Ex>, or: u32) -> Res<u32> {
        let Some(e) = e else { return Ok(or) };
        let w = plain(self.word(e)?);
        match DRAW_STYLES.iter().position(|s| plain(s) == w) {
            Some(k) => Ok(k as u32),
            None => fault(e.at, format!("there is no style {}. Some of them: line, bar, point, dash, stair_step, arrow_up, arrow_down, triangle_up, diamond, square, hidden", self.word(e)?)),
        }
    }
    fn pattern(&self, e: Option<&Ex>) -> Res<u32> {
        let Some(e) = e else { return Ok(0) };
        match ["solid", "dash", "dot", "dashdot", "dashdotdot"].iter().position(|s| *s == plain(self.word(e).unwrap_or(""))) { Some(k) => Ok(k as u32), None => fault(e.at, "solid, dash, dot, dash_dot or dash_dot_dot is needed here") }
    }
    fn act(&mut self, at: At, n: &str, args: &Args, o: &mut Vec<Stm>) -> Res<()> {
        let blue = 0x3b9dff;
        let white = || Node::Num(f64::NAN);
        match n {
            "indicator" => {
                if !self.top() { return fault(at, "indicator(...) is the first line of a script"); }
                for (_, e) in args {
                    match &e.k {
                        Kd::Str(s) if !s.trim().is_empty() => self.s.name = s.trim().into(),
                        Kd::Id(w) if w == "over" => {}
                        Kd::Id(w) if w == "below" => self.s.flags |= AF_DECL_SEPARATE_PANE,
                        Kd::Id(w) if w == "behind" => self.s.flags |= AF_DECL_UNDERNEATH,
                        Kd::Id(w) if w == "bars" => self.s.flags |= AF_DECL_BARS,
                        Kd::Id(w) if w == "clock" => self.s.flags |= AF_DECL_CLOCK,
                        _ => return fault(e.at, "write a name in quotes, then over, below, behind, bars or clock"),
                    }
                }
            }
            "plot" | "hline" => {
                let a = self.bind(at, n, "value name= color= width= style= color2= pattern= auto= shift=", args)?;
                let v = self.num(a[0].unwrap())?;
                let line = n == "hline";
                let (color, mut two, paint) = self.paint(a[2], if line { 0x8a93a6 } else { blue })?;
                if let Some(c) = a[5] { two = match self.color(c) { Some(c) => c.max(1), None => return fault(c.at, "a colour that is fixed is needed here") }; }
                let auto = match a[7] { None => 0, Some(e) => match self.word(e)? { "slope" => 1, "zero" => 2, "bars" => 3, _ => return fault(e.at, "slope, zero or bars is needed here") } };
                let name = self.name(a[1], if line { "Level" } else { "Plot" })?;
                let p = Plot { name, style: self.style(a[4], AF_DRAW_LINE)?, color, color2: if auto > 0 && two == 0 { 0xff4d73 } else { two }, width: self.whole(a[3], 1, 1, 50)?, pattern: self.pattern(a[6])?, auto, quiet: line, shift: match a[8] { Some(e) => Some(self.fix(e)?), None => None } };
                let k = self.plot(at, p)?;
                o.push(Stm::Plot(k, v, paint));
            }
            "mark" => {
                let a = self.bind(at, n, "cond price name= color= width= style=", args)?;
                let v = Node::Pick(Box::new((self.num(a[0].unwrap())?, self.num(a[1].unwrap())?, Node::Num(f64::NAN))));
                let style = self.style(a[5], AF_DRAW_ARROW_UP)?;
                let (color, color2, paint) = self.paint(a[3], if DRAW_STYLES[style as usize].contains("Down") { 0xff4d73 } else { 0x2be3a0 })?;
                let k = self.plot(at, Plot { name: self.name(a[2], "Mark")?, style, color, color2, width: self.whole(a[4], 2, 1, 50)?, quiet: true, ..Default::default() })?;
                o.push(Stm::Plot(k, v, paint));
            }
            "fill" => {
                let a = self.bind(at, n, "a b name= color= color2=", args)?;
                let (x, y) = (self.num(a[0].unwrap())?, self.num(a[1].unwrap())?);
                let (Some(c1), c2) = (a[3].map_or(Some(blue), |e| self.color(e)), a[4].map(|e| self.color(e))) else { return fault(at, "fill() needs colours that are fixed") };
                let c2 = match c2 { Some(None) => return fault(at, "fill() needs colours that are fixed"), Some(Some(c)) => c, None => c1 };
                let name = self.name(a[2], "Fill")?;
                let p = |name: String, style, color| Plot { name, style, color, width: 1, quiet: true, ..Default::default() };
                let k = self.plot(at, p(name.clone(), AF_DRAW_FILL_TOP, c1))?;
                let q = self.plot(at, p(format!("{name} Bottom"), AF_DRAW_FILL_BOTTOM, c2))?;
                o.extend([Stm::Plot(k, x, Paint::Set), Stm::Plot(q, y, Paint::Set)]);
            }
            "bar_color" | "background" => {
                let a = self.bind(at, n, "color", args)?;
                let e = a[0].unwrap();
                let (style, name) = if n == "background" { (AF_DRAW_BACKGROUND, "Background") } else { (AF_DRAW_COLOR_BAR, "Bar Color") };
                let c = self.num(e)?;
                let color = match &e.k { Kd::Pick(_, a, b) => self.color(a).or(self.color(b)), _ => self.color(e) }.unwrap_or(blue);
                let k = self.plot(at, Plot { name: name.into(), style, color, width: 1, quiet: true, ..Default::default() })?;
                o.push(Stm::Shade(k, c));
            }
            "label" => {
                let a = self.bind(at, n, "price text color= size= place= gap=", args)?;
                let place = match a[4] { None => 1 | 8, Some(e) => match self.word(e)? { "above" => 1 | 8, "below" => 1 | 4, "center" => 1, _ => return fault(e.at, "above, below or center is needed here") } } | self.whole(a[5], 0, 0, 50)? << 8;
                let s = Stm::Label(self.num(a[0].unwrap())?, self.text(a[1].unwrap())?, self.or(a[2], white())?, self.or(a[3], Node::Num(9.0))?, place);
                self.s.draws = true;
                o.push(s);
            }
            "status" => {
                let a = self.bind(at, n, "text x= y= color= size=", args)?;
                if self.s.status >= AT_BAR as usize - 1 { return fault(at, "there are too many status(...) lines"); }
                let s = Stm::Status(self.s.status, self.text(a[0].unwrap())?, [self.or(a[1], Node::Num(2.0))?, self.or(a[2], Node::Num(3.0))?, self.or(a[3], white())?, self.or(a[4], Node::Num(10.0))?]);
                self.s.status += 1;
                self.s.draws = true;
                o.push(s);
            }
            "line" | "box" => {
                let a = self.bind(at, n, if n == "line" { "bars1 price1 bars2 price2 color= width= pattern= extend=" } else { "bars1 price1 bars2 price2 color= transparency=" }, args)?;
                let mut p = vec![];
                for e in &a[..4] { p.push(self.num(e.unwrap())?); }
                let p: [Node; 4] = p.try_into().unwrap_or_else(|_| [white(), white(), white(), white()]);
                let c = self.or(a[4], Node::Num(blue as f64))?;
                let s = if n == "line" {
                    let on = match a[7] { None => false, Some(e) => match self.plain(e) { Some(v) => v != 0.0, None => return fault(e.at, "true or false is needed here") } };
                    Stm::Line(if on { AF_RAY } else { AF_LINE }, p, c, self.or(a[5], Node::Num(1.0))?, self.pattern(a[6])?)
                } else { Stm::Line(AF_RECT, p, c, self.or(a[5], Node::Num(80.0))?, 0) };
                self.s.draws = true;
                o.push(s);
            }
            "alert" => {
                let only = args.first().is_some_and(|a| a.0.is_none() && self.is_text(&a.1));
                let a = self.bind(at, n, if only { "text sound=" } else { "cond text= sound=" }, args)?;
                let (cond, t, s) = if only { (Node::Num(1.0), a[0], a[1]) } else { (self.num(a[0].unwrap())?, a[1], a[2]) };
                let t = match t { Some(t) => self.text(t)?, None => Tx::Lit(self.s.name.clone()) };
                let s = self.or(s, Node::Num(0.0))?;
                let k = self.site();
                o.push(Stm::Alert(k, cond, t, s));
            }
            "log" => {
                let a = self.bind(at, n, "text", args)?;
                let t = self.text(a[0].unwrap())?;
                let k = self.site();
                o.push(Stm::Log(k, t));
            }
            "buy" | "sell" | "close_position" | "cancel_orders" => {
                let (action, sig) = match n { "close_position" => (AF_ORDER_FLATTEN, ""), "cancel_orders" => (AF_ORDER_CANCEL, ""), _ => (AF_ORDER_ENTER, "quantity= limit= stop= target= loss=") };
                let mut v = vec![];
                for e in self.bind(at, n, sig, args)? { v.push(match e { Some(e) => Some(self.num(e)?), None => None }); }
                v.resize_with(5, || None);
                let k = self.site();
                o.push(Stm::Order(k, action, n == "sell", v));
            }
            _ => return fault(at, "a setting needs a name: length = input(\"Length\", 20)"),
        }
        Ok(())
    }
    fn or(&mut self, e: Option<&Ex>, or: Node) -> Res<Node> {
        match e { Some(e) => self.num(e), None => Ok(or) }
    }
}
const EVERY: &str = "this needs every bar: keep it in a name before the if, the loop or the return, and use the name here";

fn wrap(put: Vec<(usize, Node)>, n: Node) -> Node {
    if put.is_empty() { n } else { Node::Put(put, Box::new(n)) }
}
