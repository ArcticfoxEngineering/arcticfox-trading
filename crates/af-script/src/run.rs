use crate::parse::Op;
use crate::{Script, AT_BAR, PER_BAR};
use af_sdk::sys::*;
use af_sdk::{ta, Bars, Ctx};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Open,
    High,
    Low,
    Close,
    Volume,
    Trades,
    BidVolume,
    AskVolume,
    Delta,
    Hl2,
    Hlc3,
    Ohlc4,
    Tr,
    Index,
    Poc,
    Time,
    Hour,
    Minute,
    Second,
    Date,
    Year,
    Month,
    MonthDay,
    Weekday,
    NewDay,
    NewWeek,
    NewMonth,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum One {
    Bars,
    First,
    Last,
    Tick,
    Point,
    Secs,
    From,
    Until,
    Bids,
    Asks,
    LastPx,
    LastQty,
    BidWallPx,
    BidWallQty,
    AskWallPx,
    AskWallQty,
    Balance,
    Pos,
    PosPx,
    OpenPl,
    ClosedPl,
    OrderQty,
    Working,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fix {
    Num(f64),
    In(usize),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Src {
    Fix(Fix),
    Slot(usize),
    Of(Field),
    Price(usize),
    Study(Fix, Fix),
    Chart(Fix, Fix, Fix),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum F {
    Sma,
    Ema,
    Rma,
    Wma,
    Average,
    Linreg,
    Slope,
    Sum,
    Cum,
    Highest,
    Lowest,
    HighestBars,
    LowestBars,
    Change,
    Stdev,
    Median,
    Rank,
    Corr,
    Over,
    Under,
    Cross,
    Count,
    Since,
    When,
    PivotHigh,
    PivotLow,
    Nz,
    IsNa,
    Pow,
    Round,
    RoundTick,
    Rgb,
    Mix,
    Min,
    Max,
    Avg,
    VolAt,
    BidAt,
    AskAt,
    Levels,
    LevelPx,
    LevelBid,
    LevelAsk,
    BookBidPx,
    BookBidQty,
    BookAskPx,
    BookAskQty,
}
#[derive(Debug)]
pub enum Node {
    Num(f64),
    Get(Src),
    Back(Src, Box<Node>),
    In(usize),
    One(One),
    Neg(Box<Node>),
    Not(Box<Node>),
    Bin(Op, Box<(Node, Node)>),
    Pick(Box<(Node, Node, Node)>),
    Put(Vec<(usize, Node)>, Box<Node>),
    Math(fn(f64) -> f64, Box<Node>),
    Fun(F, Vec<Src>, Vec<Node>, usize),
    Body(Vec<Stm>),
}
#[derive(Debug)]
pub enum Tx {
    Lit(String),
    Num(Node, Option<Node>),
    Price(Node),
    Time(Node),
    In(usize),
    Choice(usize, Vec<String>),
    Symbol,
    Join(Vec<Tx>),
    Pick(Node, Box<Tx>, Box<Tx>),
}
#[derive(Debug)]
pub enum Stm {
    Set(usize, Node),
    Start(usize, Node),
    Do(Node),
    If(Node, Vec<Stm>, Vec<Stm>),
    For(usize, Node, Node, Node, Vec<Stm>, usize),
    While(Node, Vec<Stm>, usize),
    Break,
    Next,
    Ret(Node),
    Plot(usize, Node, Paint),
    Shade(usize, Node),
    Label(Node, Tx, Node, Node, u32),
    Status(usize, Tx, [Node; 4]),
    Line(u32, [Node; 4], Node, Node, u32),
    Alert(usize, Node, Tx, Node),
    Order(usize, i32, bool, Vec<Option<Node>>),
    Log(usize, Tx),
}

#[derive(Debug)]
pub enum Paint {
    Set,
    Two(Node),
    Any(Node),
}

#[derive(Default)]
pub struct State {
    v: Vec<Vec<f64>>,
    said: Vec<i64>,
    error: Option<String>,
    began: Option<Instant>,
    rounds: u32,
    drawn: i32,
}
const PRICES: [Field; 11] = [Field::Open, Field::High, Field::Low, Field::Close, Field::Volume, Field::Trades, Field::Ohlc4, Field::Hlc3, Field::Hl2, Field::BidVolume, Field::AskVolume];
enum Flow {
    On,
    Break,
    Next,
    Ret(f64),
}

pub fn civil(d: i64) -> (i64, i64, i64) {
    let z = d + 719_468;
    let e = z.div_euclid(146_097);
    let n = z.rem_euclid(146_097);
    let y = (n - n / 1460 + n / 36_524 - n / 146_096) / 365;
    let k = n - (365 * y + y / 4 - y / 100);
    let m = (5 * k + 2) / 153;
    (y + e * 400 + (m >= 10) as i64, if m < 10 { m + 3 } else { m - 9 }, k - (153 * m + 2) / 5 + 1)
}
pub fn brief(v: f64, max: usize) -> String {
    if !v.is_finite() {
        return "-".into();
    }
    let s = format!("{v:.max$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').into() } else { s }
}
fn yes(v: f64) -> bool {
    !v.is_nan() && v != 0.0
}
fn truth(b: bool) -> f64 {
    b as u8 as f64
}
fn same(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
}

const LIMIT: Duration = Duration::from_secs(8);
const ROUNDS: u32 = 3_000_000;

pub struct Run<'a, 'b> {
    s: &'a Script,
    sc: &'a Ctx<'b>,
    st: &'a mut State,
    b: Bars<'a>,
    i: usize,
    live: bool,
}
pub fn bar(s: &Script, sc: &mut Ctx, st: &mut State) {
    let i = sc.index();
    let full = sc.is_full_recalc();
    if i == sc.update_start() {
        if full {
            *st = State { said: std::mem::take(&mut st.said), ..Default::default() };
        }
        st.began = Some(Instant::now());
        for (k, p) in s.plots.iter().enumerate() {
            if let Some(f) = p.shift { sc.shift(k, match f { Fix::Num(v) => v, Fix::In(n) => sc.input(n) } as i32); }
        }
        st.v.resize(s.slots, vec![]);
        st.said.resize(s.sites, i64::MIN);
    }
    for v in &mut st.v {
        v.truncate(i);
        v.push(if i > 0 { v[i - 1] } else { f64::NAN });
    }
    for k in 0..s.plots.len() {
        sc.out(k)[i] = f64::NAN;
        sc.second(k, i, false);
    }
    if s.draws && !full {
        sc.draw(AfDraw { id: AT_BAR + i as i32 * PER_BAR, ..Default::default() }, "");
        if sc.is_last_bar() { for k in 0..s.status { sc.text_fixed(k as i32 + 1, 0, 0.0, "", 0, 9); } }
    }
    (st.rounds, st.drawn) = (0, 0);
    if i % 256 == 0 && st.began.is_some_and(|t| t.elapsed() > LIMIT) {
        st.error = Some(format!("too slow: {i} of {} bars in {} seconds", sc.len(), LIMIT.as_secs()));
    }
    if st.error.is_none() {
        let mut r = Run { s, b: sc.bars(), i, live: sc.is_last_bar() && !full, sc, st };
        r.exec(&s.code);
    }
    if let Some(e) = &st.error {
        sc.fail(e);
    }
}

fn level_of(v: &[AfLevel], p: i32) -> Option<&AfLevel> {
    let size = if v.len() > 1 { v.iter().fold(0, |g, l| { let (mut a, mut b) = (g, l.px.abs()); while b != 0 { (a, b) = (b, a % b); } a }).max(1) } else { 1 };
    v.iter().find(|l| l.px == p - p.rem_euclid(size))
}

impl Run<'_, '_> {
    fn exec(&mut self, v: &[Stm]) -> Flow {
        for s in v {
            match s {
                Stm::Set(k, n) => self.st.v[*k][self.i] = self.num(n),
                Stm::Start(k, n) => if self.i == 0 { self.st.v[*k][0] = self.num(n) },
                Stm::Do(n) => { self.num(n); }
                Stm::If(c, a, b) => {
                    let (mut c, mut a, mut b) = (c, a, b);
                    let go = loop {
                        if yes(self.num(c)) { break a; }
                        match &b[..] { [Stm::If(x, y, z)] => (c, a, b) = (x, y, z), _ => break b }
                    };
                    match self.exec(go) { Flow::On => {} f => return f }
                }
                Stm::For(k, a, b, c, body, line) => {
                    let (mut x, to, by) = (self.num(a), self.num(b), self.num(c));
                    if by == 0.0 { return self.stop(*line, "a step of 0 never gets to the end"); }
                    while if by > 0.0 { x <= to } else { x >= to } {
                        if self.long() { return self.stop(*line, "this loop goes on for too long"); }
                        self.st.v[*k][self.i] = x;
                        match self.exec(body) { Flow::On | Flow::Next => {} Flow::Break => break, f => return f }
                        x += by;
                    }
                }
                Stm::While(c, body, line) => while yes(self.num(c)) {
                    if self.long() { return self.stop(*line, "this loop does not end"); }
                    match self.exec(body) { Flow::On | Flow::Next => {} Flow::Break => break, f => return f }
                },
                Stm::Break => return Flow::Break,
                Stm::Next => return Flow::Next,
                Stm::Ret(n) => return Flow::Ret(self.num(n)),
                Stm::Plot(k, n, color) => {
                    self.sc.out(*k)[self.i] = self.num(n);
                    match color {
                        Paint::Set => {}
                        Paint::Two(c) => { let on = yes(self.num(c)); self.sc.second(*k, self.i, !on); }
                        Paint::Any(c) => { let c = self.num(c); if !c.is_nan() { self.sc.color(*k, self.i, c as u32); } }
                    }
                }
                Stm::Shade(k, n) => { let c = self.num(n); if !c.is_nan() { self.sc.out(*k)[self.i] = 1.0; self.sc.color(*k, self.i, c as u32); } }
                Stm::Label(y, t, c, size, place) => {
                    let (y, c, size) = (self.num(y), self.color(c), self.num(size));
                    if y.is_nan() { self.touch(t); continue; }
                    let t = self.text(t);
                    if let Some(id) = self.id() { self.sc.text(id, self.i, y, &t, c, size.clamp(5.0, 60.0) as u32, *place); }
                }
                Stm::Status(k, t, [x, y, c, size]) => {
                    let (x, y, c, size) = (self.num(x), self.num(y), self.color(c), self.num(size));
                    if self.i + 1 < self.sc.len() { self.touch(t); continue; }
                    let t = self.text(t);
                    self.sc.text_fixed(*k as i32 + 1, x.clamp(0.0, 100.0) as i32, y.clamp(0.0, 100.0), &t, c, size.clamp(5.0, 60.0) as u32);
                }
                Stm::Line(kind, p, c, w, pattern) => {
                    let p = [0, 1, 2, 3].map(|k| self.num(&p[k]));
                    let (c, w) = (self.color(c), self.num(w));
                    if p.iter().any(|v| v.is_nan()) { continue; }
                    let at = |back: f64| (self.i as f64 - back).max(0.0) as i32;
                    let rect = *kind == AF_RECT;
                    let d = AfDraw { kind: *kind, bar1: at(p[0]), y1: p[1], bar2: at(p[2]), y2: p[3], color: c, background: if rect { w.clamp(0.0, 100.0) as u32 } else { u32::MAX }, width: if rect { 1 } else { w.clamp(1.0, 20.0) as u32 }, align: if rect { 32 } else { *pattern }, ..Default::default() };
                    if let Some(id) = self.id() { self.sc.draw(AfDraw { id, ..d }, ""); }
                }
                Stm::Alert(k, c, t, sound) => {
                    let (on, n) = (yes(self.num(c)), self.num(sound));
                    if on && self.once(*k) { let t = self.text(t); self.sc.alert(&t, nzero(n) as i32); } else { self.touch(t); }
                }
                Stm::Order(k, action, sells, v) => {
                    let n: Vec<Option<f64>> = v.iter().map(|n| n.as_ref().map(|n| self.num(n)).filter(|v| !v.is_nan())).collect();
                    if (0..3).any(|k| v[k].is_some() && n[k].is_none()) || !self.once(*k) { continue; }
                    let q = n[0].unwrap_or_else(|| self.sc.position().map_or(1.0, |p| p.order_qty)).abs();
                    let kind = match (n[1], n[2]) { (Some(_), Some(_)) => 3, (Some(_), None) => 1, (None, Some(_)) => 2, _ => 0 };
                    self.sc.order(AfOrder { action: *action, kind, qty: if *sells { -q } else { q }, price: n[2].or(n[1]).unwrap_or(0.0), limit: n[1].unwrap_or(0.0), target: n[3].unwrap_or(0.0), stop: n[4].unwrap_or(0.0) });
                }
                Stm::Log(k, t) => if self.once(*k) { let t = self.text(t); self.sc.log(&format!("{} | {t}", self.s.name)); } else { self.touch(t); },
            }
            if self.st.error.is_some() { return Flow::Ret(f64::NAN); }
        }
        Flow::On
    }
    fn once(&mut self, k: usize) -> bool {
        let t = self.sc.datetime(self.i);
        let on = self.live && self.st.said[k] != t;
        if on || self.i + 1 == self.sc.len() && !self.live { self.st.said[k] = t; }
        on
    }
    fn long(&mut self) -> bool {
        self.st.rounds += 1;
        self.st.rounds > ROUNDS || self.st.rounds % 4096 == 0 && self.st.began.is_some_and(|t| t.elapsed() > LIMIT)
    }
    fn stop(&mut self, line: usize, why: &str) -> Flow {
        self.st.error = Some(format!("line {line}: {why}"));
        Flow::Ret(f64::NAN)
    }
    fn id(&mut self) -> Option<i32> {
        self.st.drawn += 1;
        (self.st.drawn <= PER_BAR).then(|| AT_BAR + self.i as i32 * PER_BAR + self.st.drawn - 1)
    }
    fn color(&mut self, n: &Node) -> u32 {
        let c = self.num(n);
        if c.is_nan() { 0xdbe6f5 } else { c as u32 }
    }
    fn fix(&self, f: Fix) -> f64 {
        match f { Fix::Num(v) => v, Fix::In(k) => self.sc.input(k) }
    }
    fn text(&mut self, t: &Tx) -> String {
        match t {
            Tx::Lit(s) => s.clone(),
            Tx::Num(n, None) => { let v = self.num(n); brief(v, 4) }
            Tx::Num(n, Some(d)) => { let (v, d) = (self.num(n), self.num(d).clamp(0.0, 10.0) as usize); if v.is_finite() { format!("{v:.d$}") } else { "-".into() } }
            Tx::Price(n) => { let v = self.num(n); let t = self.sc.tick_size(); let d = (0..8).find(|d| { let x = t * 10f64.powi(*d); (x - x.round()).abs() < 1e-6 }).unwrap_or(8) as usize; if v.is_finite() { format!("{v:.d$}") } else { "-".into() } }
            Tx::Time(n) => { let v = self.num(n); if v.is_finite() { format!("{:02}:{:02}", v as i64 / 3600, v as i64 / 60 % 60) } else { "-".into() } }
            Tx::In(k) => self.sc.input_str(*k),
            Tx::Choice(k, v) => v.get(self.sc.input(*k).max(0.0) as usize).cloned().unwrap_or_default(),
            Tx::Symbol => self.sc.name(0, 0, -1).unwrap_or_default(),
            Tx::Join(v) => v.iter().map(|t| self.text(t)).collect(),
            Tx::Pick(c, a, b) => { let on = yes(self.num(c)); let (s, o) = if on { (a, b) } else { (b, a) }; self.touch(o); self.text(s) }
        }
    }
    fn touch(&mut self, t: &Tx) {
        match t {
            Tx::Num(n, d) => { self.num(n); if let Some(d) = d { self.num(d); } }
            Tx::Price(n) | Tx::Time(n) => { self.num(n); }
            Tx::Join(v) => for t in v { self.touch(t); },
            Tx::Pick(c, a, b) => { self.num(c); self.touch(a); self.touch(b); }
            _ => {}
        }
    }
    fn at(&self, s: Src, k: usize) -> f64 {
        match s {
            Src::Fix(f) => self.fix(f),
            Src::Slot(n) => self.st.v[n][k],
            Src::Of(f) => self.field(f, k),
            Src::Price(n) => self.field(PRICES[(self.sc.input(n).max(0.0) as usize).min(10)], k),
            Src::Study(a, b) if self.fix(a) == 0.0 => self.field(PRICES[(self.fix(b).max(0.0) as usize).min(10)], k),
            Src::Study(a, b) => self.sc.study(self.fix(a) as i32, self.fix(b) as i32).and_then(|v| v.get(k)).copied().unwrap_or(f64::NAN),
            Src::Chart(c, id, w) => {
                let (c, id, w) = (self.fix(c) as i32, self.fix(id) as i32, self.fix(w) as i32);
                if id == 0 { self.sc.chart(c, w) } else { self.sc.chart_study(c, id, w) }.and_then(|v| v.get(k)).copied().unwrap_or(f64::NAN)
            }
        }
    }
    fn field(&self, f: Field, k: usize) -> f64 {
        let b = &self.b;
        let split = |k: usize| civil(b.day[k] as i64);
        let new = |g: &dyn Fn(usize) -> i64| truth(k == 0 || g(k) != g(k - 1));
        match f {
            Field::Open => b.o[k],
            Field::High => b.h[k],
            Field::Low => b.l[k],
            Field::Close => b.c[k],
            Field::Volume => b.v[k],
            Field::Trades => b.nt[k],
            Field::BidVolume => b.bv[k],
            Field::AskVolume => b.av[k],
            Field::Delta => b.av[k] - b.bv[k],
            Field::Hl2 => (b.h[k] + b.l[k]) / 2.0,
            Field::Hlc3 => (b.h[k] + b.l[k] + b.c[k]) / 3.0,
            Field::Ohlc4 => (b.o[k] + b.h[k] + b.l[k] + b.c[k]) / 4.0,
            Field::Tr => ta::true_range(b.h, b.l, b.c, k),
            Field::Index => k as f64,
            Field::Poc => self.sc.vap(k).iter().max_by_key(|l| l.bid as u64 + l.ask as u64).map_or(f64::NAN, |l| l.px as f64 * self.sc.tick_size()),
            Field::Time => b.time[k] as f64,
            Field::Hour => (b.time[k] / 3600) as f64,
            Field::Minute => (b.time[k] / 60 % 60) as f64,
            Field::Second => (b.time[k] % 60) as f64,
            Field::Date => b.day[k] as f64,
            Field::Year => split(k).0 as f64,
            Field::Month => split(k).1 as f64,
            Field::MonthDay => split(k).2 as f64,
            Field::Weekday => (b.day[k] + 4).rem_euclid(7) as f64,
            Field::NewDay => new(&|k| b.day[k] as i64),
            Field::NewWeek => new(&|k| af_chart::time::week(b.day[k] as i64).0),
            Field::NewMonth => new(&|k| { let d = split(k); d.0 * 12 + d.1 }),
        }
    }
    fn one(&self, o: One) -> f64 {
        let sc = self.sc;
        let q = |f: fn(&AfQuote) -> f64| sc.quote().map_or(f64::NAN, |q| f(&q));
        let p = |f: fn(&AfPosition) -> f64| sc.position().map_or(0.0, |p| f(&p));
        let h = |f: fn(&AfHeatBar) -> f64| sc.heat_bar(self.i, 10).map_or(f64::NAN, |h| f(&h));
        let some = |v: f64| if v == 0.0 { f64::NAN } else { v };
        match o {
            One::Bars => sc.len() as f64,
            One::First => truth(self.i == 0),
            One::Last => truth(self.i + 1 == sc.len()),
            One::Tick => sc.tick_size(),
            One::Point => sc.point_value(),
            One::Secs => sc.bar_seconds() as f64,
            One::From => sc.session().0 as f64,
            One::Until => sc.session().1 as f64,
            One::Bids => q(|q| q.bid_total),
            One::Asks => q(|q| q.ask_total),
            One::LastPx => q(|q| q.last),
            One::LastQty => q(|q| q.last_size),
            One::BidWallPx => some(h(|h| h.bid_wall_px)),
            One::BidWallQty => h(|h| h.bid_wall_qty),
            One::AskWallPx => some(h(|h| h.ask_wall_px)),
            One::AskWallQty => h(|h| h.ask_wall_qty),
            One::Balance => h(|h| h.imbalance),
            One::Pos => p(|p| p.qty),
            One::PosPx => some(p(|p| p.price)),
            One::OpenPl => p(|p| p.open_pl),
            One::ClosedPl => p(|p| p.closed_pl),
            One::OrderQty => p(|p| p.order_qty),
            One::Working => p(|p| p.working as f64),
        }
    }
    fn num(&mut self, n: &Node) -> f64 {
        match n {
            Node::Num(v) => *v,
            Node::Get(s) => self.at(*s, self.i),
            Node::Back(s, k) => {
                let k = self.num(k);
                if k >= 0.0 && k <= self.i as f64 { self.at(*s, self.i - k as usize) } else { f64::NAN }
            }
            Node::In(k) => self.sc.input(*k),
            Node::One(o) => self.one(*o),
            Node::Neg(a) => -self.num(a),
            Node::Not(a) => truth(!yes(self.num(a))),
            Node::Bin(op, x) => {
                let (a, b) = (self.num(&x.0), self.num(&x.1));
                match op {
                    Op::Add => a + b,
                    Op::Sub => a - b,
                    Op::Mul => a * b,
                    Op::Div => if b == 0.0 { f64::NAN } else { a / b },
                    Op::Mod => if b == 0.0 { f64::NAN } else { a.rem_euclid(b) },
                    Op::Pow => a.powf(b),
                    Op::Lt => truth(a < b && !same(a, b)),
                    Op::Le => truth(a < b || same(a, b)),
                    Op::Gt => truth(a > b && !same(a, b)),
                    Op::Ge => truth(a > b || same(a, b)),
                    Op::Eq => truth(same(a, b)),
                    Op::Ne => truth(!a.is_nan() && !b.is_nan() && !same(a, b)),
                    Op::And => truth(yes(a) && yes(b)),
                    Op::Or => truth(yes(a) || yes(b)),
                }
            }
            Node::Pick(x) => { let (c, a, b) = (self.num(&x.0), self.num(&x.1), self.num(&x.2)); if yes(c) { a } else { b } }
            Node::Put(v, n) => {
                for (k, n) in v { self.st.v[*k][self.i] = self.num(n); }
                self.num(n)
            }
            Node::Math(f, a) => f(self.num(a)),
            Node::Fun(f, s, a, own) => {
                let mut x = [f64::NAN; 4];
                if matches!(f, F::Min | F::Max | F::Avg) {
                    let (mut v, mut sum) = (self.num(&a[0]), 0.0);
                    sum += v;
                    for n in &a[1..] { let q = self.num(n); sum += q; v = if q.is_nan() || v.is_nan() { f64::NAN } else if *f == F::Min { v.min(q) } else { v.max(q) }; }
                    return if *f == F::Avg { sum / a.len() as f64 } else { v };
                }
                for (x, n) in x.iter_mut().zip(a) { *x = self.num(n); }
                self.fun(*f, s, x, *own)
            }
            Node::Body(v) => match self.exec(v) { Flow::Ret(v) => v, _ => f64::NAN },
        }
    }
    fn unit(&self) -> f64 {
        let t: f64 = self.sc.vap(self.i).iter().map(|l| l.bid as f64 + l.ask as f64).sum();
        let u = self.b.v[self.i] / t;
        if u.is_finite() && !(0.7..1.4).contains(&u) { u } else { 1.0 }
    }
    fn window(&self, s: Src, n: f64) -> Option<Vec<f64>> {
        let n = if n >= 1.0 { n as usize } else { return None };
        if n > self.i + 1 { return None; }
        let from = self.i + 1 - n;
        Some(match s {
            Src::Slot(k) => self.st.v[k][from..=self.i].to_vec(),
            Src::Of(Field::Close) => self.b.c[from..=self.i].to_vec(),
            Src::Of(Field::High) => self.b.h[from..=self.i].to_vec(),
            Src::Of(Field::Low) => self.b.l[from..=self.i].to_vec(),
            s => (from..=self.i).map(|k| self.at(s, k)).collect(),
        })
    }
    fn fun(&mut self, f: F, s: &[Src], x: [f64; 4], own: usize) -> f64 {
        const NO: f64 = f64::NAN;
        let i = self.i;
        let now = |r: &Self, k: usize| r.at(s[k], i);
        let last = |r: &Self, k: usize| if i > 0 { r.at(s[k], i - 1) } else { NO };
        let before = if own < self.st.v.len() && i > 0 { self.st.v[own][i - 1] } else { NO };
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let win = |r: &Self, k: usize| r.window(s[k], x[0]);
        let place = |v: Vec<f64>, up: bool| v.iter().rev().enumerate().fold((0usize, NO), |(b, m), (k, q)| if m.is_nan() || (if up { *q > m } else { *q < m }) { (k, *q) } else { (b, m) });
        let level = |r: &Self| if x[0] >= 0.0 && nzero(x[1]) <= i as f64 { r.sc.vap(i - nzero(x[1]).max(0.0) as usize).get(x[0] as usize).copied() } else { None };
        let at_px = |r: &Self| if x[0].is_finite() && nzero(x[1]) <= i as f64 { let p = (x[0] / r.sc.tick_size()).round() as i32; level_of(r.sc.vap(i - nzero(x[1]).max(0.0) as usize), p).copied().unwrap_or_default() } else { AfLevel::default() };
        let book = |r: &Self, asks: bool| if nzero(x[0]) >= 0.0 { r.sc.depth(asks).get(nzero(x[0]) as usize).copied() } else { None };
        let keep = |r: &mut Self, v: f64| { r.st.v[own][i] = v; v };
        match f {
            F::Sma => win(self, 0).map_or(NO, |v| mean(&v)),
            F::Sum => win(self, 0).map_or(NO, |v| v.iter().sum()),
            F::Ema => {
                let (q, n) = (now(self, 0), x[0].max(1.0));
                let v = if q.is_nan() { before } else if before.is_nan() { q } else { before + 2.0 / (n + 1.0) * (q - before) };
                keep(self, v)
            }
            F::Rma => {
                let (q, n) = (now(self, 0), x[0].max(1.0).floor());
                let v = if before.is_nan() { self.window(s[0], n).map_or(NO, |v| mean(&v)) } else if q.is_nan() { before } else { before + (q - before) / n };
                keep(self, v)
            }
            F::Wma => win(self, 0).map_or(NO, |v| { let n = v.len() as f64; v.iter().enumerate().map(|(k, q)| q * (k + 1) as f64).sum::<f64>() / (n * (n + 1.0) / 2.0) }),
            F::Average => {
                let kind = x[1] as i32;
                let v = match kind {
                    ta::MA_EXP => return self.fun(F::Ema, s, x, own),
                    ta::MA_WILDERS | ta::MA_SMOOTHED => return self.fun(F::Rma, s, x, own),
                    ta::MA_LINREG => win(self, 0).map_or(NO, |v| ta::linreg(&v, v.len() - 1, v.len())),
                    ta::MA_WEIGHTED => return self.fun(F::Wma, s, x, own),
                    ta::MA_SIMPLE_SKIP_ZEROS => win(self, 0).map_or(NO, |v| { let v: Vec<f64> = v.into_iter().filter(|q| *q != 0.0 && !q.is_nan()).collect(); if v.is_empty() { NO } else { mean(&v) } }),
                    _ => win(self, 0).map_or(NO, |v| mean(&v)),
                };
                keep(self, v)
            }
            F::Linreg => win(self, 0).map_or(NO, |v| if v.len() == 1 { v[0] } else { ta::linreg_at(&v, v.len() - 1, v.len(), nzero(x[1])) }),
            F::Slope => win(self, 0).map_or(NO, |v| ta::slope(&v, v.len() - 1, v.len())),
            F::Cum => { let v = nzero(before) + nzero(now(self, 0)); keep(self, v) }
            F::Highest => win(self, 0).map_or(NO, |v| place(v, true).1),
            F::Lowest => win(self, 0).map_or(NO, |v| place(v, false).1),
            F::HighestBars => win(self, 0).map_or(NO, |v| place(v, true).0 as f64),
            F::LowestBars => win(self, 0).map_or(NO, |v| place(v, false).0 as f64),
            F::Change => if x[0] >= 0.0 && x[0] <= i as f64 { now(self, 0) - self.at(s[0], i - x[0] as usize) } else { NO },
            F::Stdev => win(self, 0).map_or(NO, |v| { let m = mean(&v); (v.iter().map(|q| (q - m) * (q - m)).sum::<f64>() / v.len() as f64).sqrt() }),
            F::Median => win(self, 0).filter(|v| v.iter().all(|q| !q.is_nan())).map_or(NO, |mut v| { v.sort_by(f64::total_cmp); let n = v.len(); (v[(n - 1) / 2] + v[n / 2]) / 2.0 }),
            F::Rank => { let q = now(self, 0); self.window(s[0], x[0] + 1.0).filter(|_| !q.is_nan()).map_or(NO, |v| 100.0 * v[..v.len() - 1].iter().filter(|p| **p < q).count() as f64 / (v.len() - 1).max(1) as f64) }
            F::Corr => match (win(self, 0), win(self, 1)) {
                (Some(a), Some(b)) => {
                    let (ma, mb) = (mean(&a), mean(&b));
                    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
                    for (p, q) in a.iter().zip(&b) { ab += (p - ma) * (q - mb); aa += (p - ma) * (p - ma); bb += (q - mb) * (q - mb); }
                    if aa * bb > 0.0 { ab / (aa * bb).sqrt() } else { NO }
                }
                _ => NO,
            },
            F::Over | F::Under | F::Cross => {
                let (a, b, p, q) = (now(self, 0), now(self, 1), last(self, 0), last(self, 1));
                truth(f != F::Under && p <= q && a > b || f != F::Over && p >= q && a < b)
            }
            F::Count => win(self, 0).map_or(NO, |v| v.iter().filter(|q| yes(**q)).count() as f64),
            F::Since => { let at = if yes(now(self, 0)) { i as f64 } else { before }; keep(self, at); i as f64 - at }
            F::When => {
                let mut at = if yes(now(self, 0)) { i as f64 } else { before };
                keep(self, at);
                for _ in 0..nzero(x[0]).max(0.0) as usize { if at.is_nan() { break; } at = if at >= 1.0 { self.st.v[own][at as usize - 1] } else { NO }; }
                if at.is_nan() { NO } else { self.at(s[1], at as usize) }
            }
            F::PivotHigh | F::PivotLow => {
                let (l, r) = (nzero(x[0]).max(0.0) as usize, nzero(x[1]).max(0.0) as usize);
                if i < l + r { return NO; }
                let (at, up) = (i - r, f == F::PivotHigh);
                let q = self.at(s[0], at);
                let beats = |p: f64, or_same: bool| if p == q { or_same } else if up { q > p } else { q < p };
                if (at - l..at).all(|k| beats(self.at(s[0], k), false)) && (at + 1..=i).all(|k| beats(self.at(s[0], k), true)) { q } else { NO }
            }
            F::Nz => if x[0].is_nan() { nzero(x[1]) } else { x[0] },
            F::IsNa => truth(x[0].is_nan()),
            F::Pow => x[0].powf(x[1]),
            F::Round => { let k = 10f64.powi(nzero(x[1]) as i32); (x[0] * k).round() / k }
            F::RoundTick => { let t = self.sc.tick_size(); (x[0] / t).round() * t }
            F::Rgb => { let c = |v: f64| nzero(v).clamp(0.0, 255.0) as u32; ((c(x[0]) << 16) | (c(x[1]) << 8) | c(x[2])) as f64 }
            F::Mix => {
                if x[0].is_nan() || x[1].is_nan() { return NO; }
                let (a, b, k) = (x[0] as u32, x[1] as u32, nzero(x[2]).clamp(0.0, 1.0));
                [16, 8, 0].iter().fold(0u32, |c, h| { let (p, q) = ((a >> h & 255) as f64, (b >> h & 255) as f64); c | (((p + (q - p) * k).round() as u32) << h) }) as f64
            }
            F::VolAt => { let l = at_px(self); (l.bid as f64 + l.ask as f64) * self.unit() }
            F::BidAt => at_px(self).bid as f64 * self.unit(),
            F::AskAt => at_px(self).ask as f64 * self.unit(),
            F::Levels => if nzero(x[0]) <= i as f64 { self.sc.vap(i - nzero(x[0]).max(0.0) as usize).len() as f64 } else { 0.0 },
            F::LevelPx => level(self).map_or(NO, |l| l.px as f64 * self.sc.tick_size()),
            F::LevelBid => level(self).map_or(NO, |l| l.bid as f64 * self.unit()),
            F::LevelAsk => level(self).map_or(NO, |l| l.ask as f64 * self.unit()),
            F::BookBidPx => book(self, false).map_or(NO, |l| l.price),
            F::BookBidQty => book(self, false).map_or(NO, |l| l.size),
            F::BookAskPx => book(self, true).map_or(NO, |l| l.price),
            F::BookAskQty => book(self, true).map_or(NO, |l| l.size),
            F::Min | F::Max | F::Avg => NO,
        }
    }
}
fn nzero(v: f64) -> f64 {
    if v.is_nan() { 0.0 } else { v }
}
