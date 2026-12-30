use crate::built;
use crate::chart::{Chart, Library};
use crate::dlg::{foot, Dlg};
use crate::formula::{self, Expr};
use crate::model::*;
use crate::orders;
use crate::trade::{Attach, Fill, Trade};
use crate::App;
use af_chart::bars::{Period, Series};
use af_core::store::{self, DAY};
use af_core::*;
use af_sdk_sys::AfOrder;
use af_ui::gfx::lerp;
use af_ui::{col, rect, Align, Hwnd, Rect, Row, Ui};
use std::collections::HashMap;
use std::time::{Duration, Instant};

enum Feed {
    Bars(Series),
    Recs(Vec<Bar>, usize),
}
fn end(s: &Series, k: usize) -> Nanos {
    let next = s.bars.get(k + 1).map_or(Nanos::MAX, |b| b.ts);
    match s.period { Period::Secs(x) => next.min(s.bars[k].ts + x * 1_000_000_000), _ => next }
}
fn twin(c: &Chart, lib: &Library) -> Chart {
    let mut f = c.file();
    f.studies.retain(|s| lib.find(&s.def).is_some_and(|d| !d.native || built::ids().any(|i| i == s.def) && !matches!(s.def.as_str(), built::KAGI | built::BREAK)));
    f.drawings.clear();
    let mut n = Chart::new(c.key, f, lib, &mut vec![]);
    (n.book, n.ghost, n.loaded, n.s) = (c.book, c.ghost, true, c.s.like());
    n
}
#[derive(Default)]
struct Others {
    now: HashMap<u32, Chart>,
    all: Vec<(u32, Series)>,
}
impl Others {
    fn new(c: &Chart, charts: &HashMap<u32, Chart>, lib: &Library) -> Others {
        let mut v = vec![c];
        let mut k = 0;
        while k < v.len() {
            let c = v[k];
            let own = c.studies.iter().any(|s| s.def.own && !s.set.hide);
            let listed = |n: u32| c.studies.iter().flat_map(|s| s.set.texts.values()).any(|t| t.split(',').any(|x| x.trim().parse() == Ok(n)));
            for q in charts.values().filter(|q| q.key != c.key) { if v.iter().all(|x| x.key != q.key) && (built::shows(c, q) || q.book == c.book && q.ghost.is_none() && (own || listed(q.num))) { v.push(q); } }
            k += 1;
        }
        let v = &v[1..];
        Others { now: v.iter().map(|q| (q.key, twin(q, lib))).collect(), all: v.iter().rev().map(|q| { let mut s = q.s.like(); while s.next(&q.s) {} (q.key, s) }).collect() }
    }
    fn until(&mut self, t: Nanos) {
        for (key, all) in &self.all {
            let Some(mut q) = self.now.remove(key) else { continue };
            let n = q.s.len();
            while q.s.len() < all.len() && end(all, q.s.len()) <= t { q.s.next(all); }
            if q.s.len() > n { q.calc(n == 0, &self.now, None, None); q.asked.clear(); }
            self.now.insert(*key, q);
        }
    }
}
pub struct Run {
    pub key: u32,
    c: Chart,
    feed: Feed,
    others: Others,
    t: Trade,
    day: u32,
    set: Settings,
    sym: String,
    cond: Option<Expr>,
    want: Option<bool>,
    wait: Vec<AfOrder>,
    entry: bool,
    at: Vec<usize>,
    equity: Vec<f64>,
    paid: Vec<u32>,
    refused: (usize, String),
    last: Ticks,
}
impl Run {
    pub fn new(c: &Chart, charts: &HashMap<u32, Chart>, lib: &Library, set: &Settings, recs: Option<Vec<Bar>>) -> Run {
        let mut n = twin(c, lib);
        n.auto = true;
        if recs.is_some() { n.s = Series::new(c.s.period, c.s.opts); }
        let sym = c.trade_symbol();
        let mut t = Trade::default();
        (t.quiet, t.replay, t.rules) = (true, true, c.ticket.rules);
        t.value(&sym, c.set.look(), c.s.bars.first().map(|b| b.o));
        let cond = formula::parse(&c.set.alert.formula).ok().filter(|_| !c.set.alert.formula.trim().is_empty());
        Run { key: c.key, c: n, feed: match recs { Some(r) => Feed::Recs(r, 0), None => { let mut all = c.s.like(); while all.next(&c.s) {} Feed::Bars(all) } }, others: Others::new(c, charts, lib), t, day: 0, set: Settings { locked: false, confirm: false, ..set.clone() }, sym, cond, want: None, wait: vec![], entry: false, at: vec![], equity: vec![], paid: vec![], refused: Default::default(), last: 0 }
    }
    pub fn done(&self) -> f64 {
        match &self.feed { Feed::Bars(s) => self.c.s.len() as f64 / s.len().max(1) as f64, Feed::Recs(v, k) => *k as f64 / v.len().max(1) as f64 }
    }
    pub fn step(&mut self, budget: Duration) -> bool {
        let from = Instant::now();
        loop {
            let more = match &mut self.feed { Feed::Bars(s) => self.c.s.next(s), Feed::Recs(v, k) => { *k += 1; *k <= v.len() } };
            if !more { break; }
            if matches!(self.feed, Feed::Bars(_)) { self.bar(); } else { self.record(); }
            if from.elapsed() > budget { return false; }
        }
        self.t.flatten(&self.sym);
        self.book(self.c.s.len().saturating_sub(1));
        true
    }
    fn bar(&mut self) {
        let i = self.c.s.len() - 1;
        let b = self.c.s.bars[i].clone();
        self.t.clock = Some(b.ts);
        self.t.pass(&self.sym, b.o);
        self.guard(b.ts);
        if std::mem::take(&mut self.entry) { self.enter(); }
        for o in std::mem::take(&mut self.wait) { self.obey(o); }
        self.c.s.bars[i] = Bar { h: b.o, l: b.o, c: b.o, ..b.clone() };
        self.calc(i == 0);
        self.c.s.bars[i] = b.clone();
        for o in std::mem::take(&mut self.c.orders) { self.obey(o); }
        self.walk(&b);
        let over = match &self.feed { Feed::Bars(s) => end(s, i), _ => b.ts };
        self.others.until(over);
        self.calc(false);
        self.wait = std::mem::take(&mut self.c.orders);
        if let Some(e) = &self.cond { let on = self.c.value_at(e, None, i, None); self.condition(on); }
        let more = self.now();
        self.wait.extend(more);
        self.book(i);
    }
    fn record(&mut self) {
        let Feed::Recs(v, k) = &self.feed else { return };
        let r = v[*k - 1].clone();
        let n = self.c.s.len();
        self.t.clock = Some(r.ts);
        self.t.pass(&self.sym, r.o);
        self.guard(r.ts);
        self.walk(&r);
        self.c.s.push(&r);
        let len = self.c.s.len();
        let fresh = len != n;
        if fresh || r.c != self.last || r.h != r.l {
            self.others.until(r.ts);
            self.calc(n == 0);
            for o in std::mem::take(&mut self.c.orders) { self.obey(o); }
        }
        if let (true, Some(e), true) = (fresh, &self.cond, len > 1) { let on = self.c.value_at(e, None, len - 2, None); self.condition(on); for o in self.now() { self.obey(o); } if std::mem::take(&mut self.entry) { self.enter(); } }
        self.last = r.c;
        if len > 0 { self.book(len - 1); }
    }
    fn guard(&mut self, ts: Nanos) {
        if self.set.loss_limit <= 0.0 && self.set.flat_time <= 0.0 { return; }
        let at = ts.div_euclid(1_000_000_000) + af_chart::time::offset(self.c.s.opts.sess.zone, ts);
        let day = at.div_euclid(86_400) as u32;
        if day != self.day { (self.day, self.set.locked) = (day, false); }
        self.t.guard(&mut self.set, day, at.rem_euclid(86_400) as f64);
    }
    fn calc(&mut self, full: bool) {
        self.c.calc(full, &self.others.now, None, Some(&self.t));
        self.c.asked.clear();
    }
    fn walk(&mut self, b: &Bar) {
        let (x, y) = if b.c >= b.o { (b.l, b.h) } else { (b.h, b.l) };
        let mut p = b.o;
        for to in [x, y, b.c] {
            while p != to && (self.t.working(&self.sym).next().is_some() || self.set.loss_limit > 0.0 && self.t.position(&self.sym).is_some_and(|p| p.net_qty != 0)) {
                p += (to - p).signum();
                self.t.pass(&self.sym, p);
                if self.set.loss_limit > 0.0 { self.guard(b.ts); }
            }
            p = to;
        }
        self.t.pass(&self.sym, b.c);
    }
    fn condition(&mut self, v: f64) {
        self.want = if !v.is_finite() { None } else { Some(v != 0.0) };
    }
    fn now(&mut self) -> Vec<AfOrder> {
        let have = self.t.position(&self.sym).map_or(0, |p| p.net_qty);
        match self.want.take() {
            Some(true) if have == 0 && self.wait.is_empty() && self.t.working(&self.sym).next().is_none() => { self.entry = true; vec![] }
            Some(false) if have > 0 => vec![AfOrder { action: af_sdk_sys::AF_ORDER_FLATTEN, ..Default::default() }],
            _ => vec![],
        }
    }
    fn obey(&mut self, o: AfOrder) {
        if let Some((side, qty, kind, att)) = orders::obey(&mut self.t, &self.sym, self.c.set.tick, &o) { self.submit(side, qty, kind, att); }
    }
    fn enter(&mut self) {
        let t = self.c.ticket;
        self.submit(Side::Buy, t.qty.max(1.0) as u32, OrderKind::Market, t.attached());
    }
    fn submit(&mut self, side: Side, qty: u32, kind: OrderKind, att: Attach) {
        if let Err(e) = self.t.submit(&self.set, &self.sym, side, qty, kind, att) { self.refused = (self.refused.0 + 1, e); }
    }
    fn book(&mut self, i: usize) {
        self.at.resize(self.t.fills.len(), i);
        let v = self.c.set.tick_value;
        let p = self.t.position(&self.sym).map_or(0.0, |p| p.closed_pnl + if p.net_qty == 0 { 0.0 } else { (self.c.s.bars[i].c as f64 - p.avg_px) * p.net_qty as f64 * v });
        let n: u32 = self.t.fills.iter().map(|f| f.qty).sum();
        self.equity.resize(i, self.equity.last().copied().unwrap_or(0.0));
        self.equity.truncate(i);
        self.equity.push(p);
        self.paid.resize(i, self.paid.last().copied().unwrap_or(0));
        self.paid.truncate(i);
        self.paid.push(n);
        self.t.slim();
    }
    pub fn report(self) -> Report {
        let c = &self.c;
        let how = if matches!(self.feed, Feed::Bars(_)) { "Bar by bar: orders of a bar are carried out from the open of the next one." } else { "Trade by trade, as in a replay." };
        let how = if self.others.all.is_empty() { how.to_string() } else { format!("{how} Other charts: their closed bars only.") };
        Report {
            key: self.key, sym: c.set.symbol.clone(), title: c.title(), how, deals: deals(&self.t.fills, &self.at), equity: self.equity, paid: self.paid, times: (0..c.s.len()).map(|i| (c.s.local(i), c.s.bars[i].ts)).collect(),
            tick: c.set.tick, format: c.set.format, value: c.set.tick_value, refused: self.refused, days: c.s.bars.first().zip(c.s.bars.last()).map_or(0.0, |(a, b)| (b.ts - a.ts) as f64 / DAY as f64),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Deal {
    pub long: bool,
    pub qty: u32,
    pub from: usize,
    pub to: usize,
    pub enter: Ticks,
    pub exit: Ticks,
}
fn deals(fills: &[Fill], at: &[usize]) -> Vec<Deal> {
    let mut open: std::collections::VecDeque<(Side, u32, usize, Ticks)> = Default::default();
    let mut v = vec![];
    for (f, bar) in fills.iter().zip(at) {
        let mut left = f.qty;
        while left > 0 && open.front().is_some_and(|o| o.0 != f.side) {
            let o = open.front_mut().unwrap();
            let n = left.min(o.1);
            v.push(Deal { long: o.0 == Side::Buy, qty: n, from: o.2, to: *bar, enter: o.3, exit: f.px });
            (left, o.1) = (left - n, o.1 - n);
            if o.1 == 0 { open.pop_front(); }
        }
        if left > 0 { open.push_back((f.side, left, *bar, f.px)); }
    }
    v
}

pub struct Report {
    pub key: u32,
    sym: String,
    title: String,
    how: String,
    deals: Vec<Deal>,
    equity: Vec<f64>,
    paid: Vec<u32>,
    times: Vec<(i64, Nanos)>,
    tick: f64,
    format: usize,
    value: f64,
    refused: (usize, String),
    days: f64,
}
impl Report {
    fn profit(&self, d: &Deal, cost: f64) -> f64 {
        (d.exit - d.enter) as f64 * if d.long { 1.0 } else { -1.0 } * d.qty as f64 * self.value - 2.0 * cost * d.qty as f64
    }
    fn curve(&self, cost: f64) -> Vec<f64> {
        self.equity.iter().zip(&self.paid).map(|(e, n)| e - *n as f64 * cost).collect()
    }
    pub fn facts(&self, cost: f64) -> Vec<(&'static str, String)> {
        let v: Vec<f64> = self.deals.iter().map(|d| self.profit(d, cost)).collect();
        let (win, loss): (Vec<f64>, Vec<f64>) = v.iter().partition(|x| **x > 0.0);
        let sum = |v: &[f64]| v.iter().sum::<f64>();
        let mean = |v: &[f64]| if v.is_empty() { 0.0 } else { sum(v) / v.len() as f64 };
        let most = |v: &[f64], f: fn(f64, f64) -> f64| v.iter().copied().reduce(f).unwrap_or(0.0);
        let (mut top, mut down) = (0.0f64, 0.0f64);
        for e in self.curve(cost) { top = top.max(e); down = down.max(top - e); }
        let row = |f: &dyn Fn(f64) -> bool| v.iter().fold((0, 0), |(best, now), x| { let now = if f(*x) { now + 1 } else { 0 }; (now.max(best), now) }).0;
        let long = self.deals.iter().filter(|d| d.long).count();
        let bars = self.deals.iter().map(|d| (d.to - d.from) as f64).collect::<Vec<_>>();
        let pc = |n: usize| if v.is_empty() { 0.0 } else { 100.0 * n as f64 / v.len() as f64 };
        vec![
            ("Net Profit", format!("{:.2}", sum(&v))), ("Trades", format!("{}  ({long} long, {} short)", v.len(), v.len() - long)), ("Winning Trades", format!("{}  ({:.1}%)", win.len(), pc(win.len()))), ("Profit Factor", if loss.is_empty() || sum(&loss) == 0.0 { "-".into() } else { format!("{:.2}", -sum(&win) / sum(&loss)) }),
            ("Average Trade", format!("{:.2}", mean(&v))), ("Average Win / Loss", format!("{:.2} / {:.2}", mean(&win), mean(&loss))), ("Largest Win / Loss", format!("{:.2} / {:.2}", most(&win, f64::max), most(&loss, f64::min))), ("Maximum Drawdown", format!("{down:.2}")),
            ("Wins / Losses In A Row", format!("{} / {}", row(&|x| x > 0.0), row(&|x| x <= 0.0))), ("Bars In A Trade", format!("{:.1}", mean(&bars))), ("Period", format!("{} bars, {:.1} days", self.times.len(), self.days)), ("Orders Not Taken", if self.refused.0 == 0 { "0".into() } else { format!("{}: {}", self.refused.0, self.refused.1) }),
        ]
    }
    fn time(&self, i: usize) -> String {
        self.times.get(i).map_or(String::new(), |t| crate::draw::date_time(t.0))
    }
    fn rows(&self, cost: f64) -> Vec<Vec<String>> {
        let mut all = 0.0;
        self.deals.iter().enumerate().map(|(k, d)| {
            let p = self.profit(d, cost);
            all += p;
            let px = |p: Ticks| show(p as f64 * self.tick, self.format);
            vec![(k + 1).to_string(), if d.long { "Long" } else { "Short" }.into(), d.qty.to_string(), self.time(d.from), px(d.enter), self.time(d.to), px(d.exit), (d.to - d.from).to_string(), format!("{p:.2}"), format!("{all:.2}")]
        }).collect()
    }
    fn text(&self, cost: f64) -> String {
        let mut t = format!("Back Test\t{}\n{}\nCosts per contract and side\t{cost}\n\n", self.title, self.how);
        for (a, b) in self.facts(cost) { t += &format!("{a}\t{b}\n"); }
        t += &format!("\n{}\n", COLS.map(|c| c.0).join("\t"));
        for r in self.rows(cost) { t += &(r.join("\t") + "\n"); }
        t
    }
}
const COLS: [(&str, i32); 10] = [("#", 40), ("Side", 50), ("Quantity", 60), ("Entry Time", 145), ("Entry Price", 85), ("Exit Time", 145), ("Exit Price", 85), ("Bars", 46), ("Profit/Loss", 85), ("Total", 90)];

pub struct TestUi {
    v: Vec<Report>,
    cur: usize,
    cost: f64,
    sel: Option<usize>,
}
impl TestUi {
    pub fn new(v: Vec<Report>) -> TestUi {
        TestUi { v, cur: 0, cost: 0.0, sel: None }
    }
    pub fn title(&self) -> String {
        format!("Back Test - {}", self.v.get(self.cur).map_or("", |r| &r.title))
    }
    pub fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let t = u.t;
        let mut r = u.c.bounds().inset(u.px(12));
        let b = r.bottom(u.px(32));
        r.bottom(u.px(10));
        let mut head = r.top(u.px(28));
        r.top(u.px(10));
        if self.v.len() > 1 {
            let names: Vec<String> = self.v.iter().map(|r| format!("{}   {}", r.title, r.facts(self.cost)[0].1)).collect();
            let id = u.id("which");
            if u.combo(id, head.left(u.px(330)), &mut self.cur, &names) { self.sel = None; let w = self.title(); af_ui::sys::set_title(u.w, &w); }
            head.left(u.px(16));
        }
        let Some(p) = self.v.get(self.cur) else { return false };
        u.dim(head.left(u.px(190)), "Costs per contract and side");
        let id = u.id("cost");
        if u.num(id, head.left(u.px(80)), &mut self.cost, 0.1, 0.0, 10_000.0) { u.again(); }
        head.left(u.px(16));
        u.dim(head, &p.how);
        let mut top = r.top(u.px(280));
        r.top(u.px(10));
        let mut q = top.left(u.px(330));
        top.left(u.px(12));
        for (k, (n, v)) in p.facts(self.cost).into_iter().enumerate() {
            let mut l = q.top(u.px(23));
            u.dim(l.left(u.px(150)), n);
            let (f, c) = (if k == 0 { u.bold() } else { u.font() }, if k == 0 { if v.starts_with('-') { t.down } else { t.up } } else { t.text });
            u.c.text_in(l, &v, f, c, Align::Left);
        }
        curve(u, top, &p.curve(self.cost));
        let rows = p.rows(self.cost);
        let cols = COLS.map(|(n, w)| col(n, w, if matches!(n, "Side" | "Entry Time" | "Exit Time") { Align::Left } else { Align::Right }));
        let id = u.id("deals");
        let hit = u.table(id, r, &cols, rows.len(), &mut self.sel, &mut |i| {
            let d = &rows[i];
            Row { cells: d.clone(), tint: vec![(1, if d[1] == "Long" { t.up } else { t.down }), (8, if d[8].starts_with('-') { t.down } else { t.up })], ..Default::default() }
        });
        let go = hit.dbl.and_then(|i| p.deals.get(i)).and_then(|d| p.times.get(d.from)).map(|t| (p.key, t.1));
        let save = foot(u, b, &["Close", "Save As Text", "Copy"]);
        match save {
            Some(0) => return false,
            Some(1) => {
                let f = std::path::PathBuf::from("BackTests").join(format!("{}.txt", store::file_stem(&p.title)));
                let r = std::fs::create_dir_all("BackTests").and_then(|_| write_safe(&f, &p.text(self.cost)));
                a.say(match r { Ok(()) => format!("Saved {}", std::path::absolute(&f).unwrap_or(f).display()), Err(e) => format!("{}: {e}", f.display()) });
            }
            Some(_) => { let t = p.text(self.cost); af_ui::sys::clip_text(u.w, &t); a.say("Copied"); }
            None => {}
        }
        if let Some((k, ts)) = go.filter(|g| a.charts.contains_key(&g.0)) {
            a.activate(k);
            if a.charts[&k].set.symbol == p.sym { a.goto(k, ts); } else { a.go = Some((k, ts)); a.set_symbol(k, &p.sym, "", 0.0); }
        }
        true
    }
}
fn curve(u: &mut Ui, r: Rect, v: &[f64]) {
    let t = u.t;
    u.c.round(r, u.px(4), Some(t.field), Some(t.line));
    let q = r.inset(u.px(10));
    if v.len() < 2 || q.w < 20 { return; }
    let (lo, hi) = v.iter().fold((0.0f64, 0.0f64), |m, x| (m.0.min(*x), m.1.max(*x)));
    let y = |x: f64| q.b() as f32 - ((x - lo) / (hi - lo).max(1e-9)) as f32 * q.h as f32;
    let n = q.w.min(v.len() as i32);
    let mut top = 0.0f64;
    let (mut a, mut last) = (0, None);
    for k in 0..n {
        let e = ((k as i64 + 1) * v.len() as i64 / n as i64) as usize;
        for x in &v[a..e] { top = top.max(*x); }
        let (x, p) = (q.x as f32 + k as f32 * q.w as f32 / n as f32, v[e - 1]);
        a = e;
        let w = (q.w as f32 / n as f32).ceil() as i32;
        let (y0, y1) = (y(top) as i32, y(p) as i32);
        if y1 > y0 { u.c.fill_a(rect(x as i32, y0, w, y1 - y0), t.down, 0.16); }
        if let Some((x0, p0)) = last { u.c.line(x0, p0, x, y(p), 1.6 * u.s, if p >= 0.0 { t.up } else { t.down }, 1.0); }
        last = Some((x, y(p)));
    }
    let z = y(0.0) as i32;
    u.c.hline(q.x, q.r(), z, lerp(t.line, t.dim, 0.5));
    let f = u.small();
    for (v, y) in [(hi, q.y), (lo, q.b() - f.px - u.px(3))] { if v != 0.0 { u.c.text(q.x + u.px(2), y, &format!("{v:.0}"), f, t.dim); } }
}

impl App {
    pub fn backtest(&mut self, k: u32, scan: bool, trades: bool) {
        if !self.tests.is_empty() || self.testing() {
            self.tests.clear();
            self.reports.clear();
            if self.testing() { self.scan_stop(); }
            return self.say("The back test was stopped");
        }
        self.wake_all();
        let c = &self.charts[&k];
        if scan {
            if c.set.watch.is_empty() { self.say("Add symbols first: Chart > Associated Watch List"); return self.cmd(33705); }
            self.scan = Some(crate::cmd::Scan { key: k, test: Some(c.set.symbol.clone()), ..Default::default() });
        } else {
            if c.s.len() < 3 || c.set.flow { return self.say("There are no bars to test"); }
            let recs = if trades {
                let v = crate::data::tape(&self.set.data_dir, c);
                if v.is_empty() { return self.say("There is no intraday data for this chart"); }
                Some(v)
            } else { None };
            self.tests.push(Run::new(c, &self.charts, &self.lib, &self.set, recs));
        }
        self.say("The back test has started. The same command stops it");
    }
    fn testing(&self) -> bool {
        self.scan.as_ref().is_some_and(|x| x.test.is_some())
    }
    pub fn test_tick(&mut self) {
        let Some(mut r) = self.tests.pop() else { return };
        let done = r.step(Duration::from_millis(25));
        let what = self.charts.get(&r.key).map_or(String::new(), |c| c.title());
        self.status = format!("Back test of {what}: {:.0}%", r.done() * 100.0);
        self.flash = crate::data::now();
        af_ui::sys::redraw(self.main);
        if !done { return self.tests.push(r); }
        self.reports.push(r.report());
        self.test_over();
    }
    pub fn test_over(&mut self) {
        if !self.tests.is_empty() || self.testing() || self.reports.is_empty() { return; }
        let v = std::mem::take(&mut self.reports);
        if v.iter().all(|r| r.deals.is_empty()) { self.note("Back test: no indicator of the chart sent an order. Trading indicators, scripts with buy() and sell(), Spreadsheet System for Trading, or the alert condition of the chart can be tested"); }
        let old: Vec<Hwnd> = self.dlgs.iter().filter(|d| matches!(d.1 .0, Dlg::Test(_))).map(|d| *d.0).collect();
        for w in old { af_ui::sys::destroy(w); }
        self.open_dlg(Dlg::Test(Box::new(TestUi::new(v))));
        self.say("The back test is done");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_chart::bars::{Opts, Period};

    fn bar(k: i64, o: i64, h: i64, l: i64, c: i64) -> Bar {
        Bar { ts: k * 60_000_000_000, o, h, l, c, vol: 10, trades: 1, bid_vol: 5, ask_vol: 5, near: [0; 2] }
    }
    fn chart(v: &[Bar], formula: &str) -> Chart {
        let set = ChartSet { symbol: "ESH7-CME".into(), tick: 0.25, tick_value: 12.5, kind: 1, alert: Alert { formula: formula.into(), ..Default::default() }, ..Default::default() };
        let mut c = Chart::new(1, ChartFile { set, ..Default::default() }, &Library::default(), &mut vec![]);
        c.s = Series::new(Period::Secs(60), Opts::default());
        for b in v { c.s.push(b); }
        c
    }
    fn test(c: &Chart, recs: Option<Vec<Bar>>) -> Report {
        let mut r = Run::new(c, &HashMap::new(), &Library::default(), &Settings::default(), recs);
        while !r.step(Duration::from_secs(5)) {}
        r.report()
    }

    #[test]
    fn a_condition_buys_at_the_next_open_and_sells_when_it_ends() {
        let v = [bar(0, 98, 99, 97, 98), bar(1, 98, 104, 98, 103), bar(2, 105, 112, 104, 110), bar(3, 110, 110, 95, 96), bar(4, 94, 97, 93, 95)];
        let c = chart(&v, "=C > 25");
        let r = test(&c, None);
        assert_eq!(r.deals, [Deal { long: true, qty: 1, from: 2, to: 4, enter: 106, exit: 93 }]);
        assert_eq!((r.profit(&r.deals[0], 0.0), r.profit(&r.deals[0], 2.5)), (-162.5, -167.5));
        assert_eq!(r.curve(0.0), [0.0, 0.0, 50.0, -125.0, -162.5]);
        assert_eq!(r.curve(2.5)[4], -167.5);
        let f = r.facts(0.0);
        assert_eq!((f[0].1.as_str(), f[1].1.as_str(), f[7].1.as_str()), ("-162.50", "1  (1 long, 0 short)", "212.50"));
        assert!(r.text(1.0).contains("Net Profit\t-164.50") && r.rows(0.0)[0][8] == "-162.50");
        let mut run = Run::new(&c, &HashMap::new(), &Library::default(), &Settings::default(), None);
        while !run.step(Duration::from_secs(5)) {}
        assert_eq!(run.t.fills.iter().map(|f| f.ts).collect::<Vec<_>>(), [v[2].ts, v[4].ts], "the time of the bars, not of the computer");
        let mut recs = vec![];
        for b in &v { for p in [b.o, b.h, b.l, b.c] { recs.push(Bar { ts: b.ts + recs.len() as i64, ..bar(0, p, p, p, p) }); } }
        let q = test(&c, Some(recs));
        assert_eq!(q.deals, [Deal { long: true, qty: 1, from: 2, to: 4, enter: 106, exit: 93 }]);
        assert!(q.how.starts_with("Trade by trade"));
    }

    #[test]
    fn entries_and_exits_are_paired_oldest_first() {
        let f = |side, px, qty| Fill { ts: 0, sym: String::new(), side, px, qty, tag: String::new() };
        let v = [f(Side::Buy, 10, 2), f(Side::Buy, 12, 1), f(Side::Sell, 15, 4), f(Side::Buy, 11, 1)];
        let d = |long, qty, from, to, enter, exit| Deal { long, qty, from, to, enter, exit };
        assert_eq!(deals(&v, &[0, 3, 5, 9]), [d(true, 2, 0, 5, 10, 15), d(true, 1, 3, 5, 12, 15), d(false, 1, 5, 9, 15, 11)]);
    }

    #[test]
    fn another_chart_shows_only_bars_that_are_over() {
        let mut l = Library::default();
        l.defs = vec![std::rc::Rc::new(crate::prof::def(built::OVERLAY))];
        let mut c = chart(&(0..6).map(|k| bar(k, 10, 10, 10, 10)).collect::<Vec<_>>(), "");
        c.num = 1;
        c.studies.push(l.fresh(built::OVERLAY, 1).unwrap());
        let k = c.studies[0].def.inputs.iter().position(|d| d.no == 20).unwrap();
        c.studies[0].set.inputs[k] = 2.0;
        let mut o = chart(&[], "");
        (o.key, o.num, o.s) = (2, 2, Series::new(Period::Secs(180), Opts::default()));
        for k in 0..3 { o.s.push(&bar(k * 3, 100, 100 * (k + 1), 100, 100 * (k + 1))); }
        let mut r = Run::new(&c, &HashMap::from([(2, o)]), &l, &Settings::default(), None);
        let mut seen = vec![];
        for _ in 0..6 {
            let Feed::Bars(s) = &r.feed else { panic!() };
            assert!(r.c.s.next(s));
            r.bar();
            seen.push(r.c.studies[0].out.arr.get(&4).and_then(|a| a.last().copied()).filter(|v| v.is_finite()).unwrap_or(0.0));
        }
        assert_eq!(seen, [0.0, 0.0, 25.0, 25.0, 25.0, 50.0]);
    }

    #[test]
    fn a_day_with_too_much_loss_ends_and_the_next_one_goes_on() {
        const DAY_BARS: i64 = 1440;
        let mut v = vec![];
        for d in 1..3 { v.extend([bar(d * DAY_BARS, 100, 100, 100, 100), bar(d * DAY_BARS + 1, 100, 100, 80, 98), bar(d * DAY_BARS + 2, 98, 98, 98, 98), bar(d * DAY_BARS + 3, 98, 98, 98, 98)]); }
        let c = chart(&v, "=C > 1");
        let set = Settings { loss_limit: 125.0, loss_flatten: true, symbols: vec![], ..Default::default() };
        let mut r = Run::new(&c, &HashMap::new(), &Library::default(), &set, None);
        while !r.step(Duration::from_secs(5)) {}
        let p = r.report();
        assert_eq!(p.deals.iter().map(|d| (d.from, d.enter, d.to, d.exit)).collect::<Vec<_>>(), [(1, 101, 1, 90), (4, 101, 5, 90)], "{:?}", p.deals);
        assert!(p.refused.0 > 0);
    }

    #[test]
    fn the_condition_sends_the_attached_orders_and_studies_see_the_profit() {
        let v = [bar(0, 100, 100, 100, 100), bar(1, 100, 104, 100, 104), bar(2, 104, 112, 104, 112), bar(3, 112, 112, 112, 112)];
        let mut c = chart(&v, "=C < 27");
        (c.ticket.attach, c.ticket.qty, c.ticket.legs) = (true, 2.0, [[0.0, 8.0, 8.0], [0.0; 3], [0.0; 3]]);
        let mut r = Run::new(&c, &HashMap::new(), &Library::default(), &Settings::default(), None);
        for _ in 0..2 { let Feed::Bars(s) = &r.feed else { panic!() }; r.c.s.next(s); r.bar(); }
        assert_eq!((r.t.position("ESH7-CME").unwrap().open_pnl, r.t.working("ESH7-CME").count()), (2.0 * 3.0 * 12.5, 2));
        while !r.step(Duration::from_secs(5)) {}
        assert_eq!(r.report().deals, [Deal { long: true, qty: 2, from: 1, to: 2, enter: 101, exit: 109 }]);
    }

    #[test]
    fn a_stop_is_met_inside_the_bar() {
        let c = chart(&[bar(0, 100, 100, 100, 100)], "");
        let mut r = Run::new(&c, &HashMap::new(), &Library::default(), &Settings::default(), None);
        r.t.pass("ESH7-CME", 100);
        r.obey(AfOrder { qty: 1.0, stop: 1.0, target: 2.0, ..Default::default() });
        r.walk(&bar(1, 100, 112, 96, 111));
        assert_eq!(r.t.fills.iter().map(|f| f.px).collect::<Vec<_>>(), [101, 96]);
        r.t.pass("ESH7-CME", 100);
        r.obey(AfOrder { qty: 1.0, stop: 1.0, target: 2.0, ..Default::default() });
        r.walk(&bar(2, 100, 110, 90, 92));
        assert_eq!(r.t.fills.iter().map(|f| f.px).collect::<Vec<_>>(), [101, 96, 101, 109]);
    }
}
