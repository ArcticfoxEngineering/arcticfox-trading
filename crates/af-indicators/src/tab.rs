pub use crate::base::*;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq)]
enum Ty { Int, Float, Yes, List, Time, Date, Study, Sub, Chart, Color, Text }
struct In { no: usize, ty: Ty, def: f64, lo: f64, hi: f64, name: &'static str, choices: CString }
struct Sg { no: usize, style: u32, name: &'static str, two: bool, color: Option<u32>, color2: Option<u32>, width: u32, auto: u32, quiet: bool }
#[derive(Default)]
struct Row {
    region: u32,
    bars: u32,
    under: bool,
    ins: Vec<In>,
    subs: Vec<Sg>,
    more: Vec<(usize, usize, usize)>,
}

const SOURCES: &str = "Open;High;Low;Last;Volume;# of Trades;OHLC Avg;HLC Avg;HL Avg;Bid Volume;Ask Volume";
const PERIODS: &str = "Minutes;Days;Weeks;Months;Years";
const COLORS: [u32; 8] = [BLUE, ORANGE, PURPLE, GREEN, RED, YELLOW, GRAY, WHITE];

fn alerts() -> &'static str {
    static A: OnceLock<String> = OnceLock::new();
    A.get_or_init(|| std::iter::once("No Alert".to_string()).chain((1..=50).map(|k| format!("Alert {k}"))).collect::<Vec<_>>().join(";"))
}
fn table() -> &'static HashMap<&'static str, Row> {
    static T: OnceLock<HashMap<&'static str, Row>> = OnceLock::new();
    T.get_or_init(|| {
        let mut m: HashMap<&str, Row> = HashMap::new();
        let mut at = "";
        for l in include_str!("studies.txt").lines().chain([include_str!("own.txt"), include_str!("built.txt")].into_iter().flat_map(str::lines).filter(|l| !l.starts_with('#'))) {
            let p: Vec<&str> = l.split('|').collect();
            match p[0] {
                "S" => { at = p[1]; m.insert(at, Row { region: p[2].parse().unwrap_or(0), bars: p[3].parse().unwrap_or(0), under: p[4] == "1", ..Default::default() }); }
                "i" => {
                    let Ok(no) = p[1].parse::<usize>() else { continue };
                    let row = m.get_mut(at).unwrap();
                    let num = |s: &str, d: f64| s.parse::<f64>().unwrap_or(d);
                    let (ty, choices) = match p[2] { "f" => (Ty::Float, ""), "yes" => (Ty::Yes, ""), "list" => (Ty::List, p[7]), "src" => (Ty::List, SOURCES), "ma" => (Ty::List, "Exponential;Linear Regression;Simple;Weighted;Wilders;Simple - Skip Zeros;Smoothed"), "per" => (Ty::List, PERIODS), "time" => (Ty::Time, ""), "date" => (Ty::Date, ""), "study" | "sg" => (Ty::Study, ""), "chart" | "cst" | "csg" => (Ty::Chart, ""), "color" => (Ty::Color, ""), "sub" => (Ty::Int, ""), "text" => (Ty::Text, ""), "alert" => (Ty::List, alerts()), _ => (Ty::Int, "") };
                    let wide = if ty == Ty::Float { 1e12 } else { 2e9 };
                    let c = |s: &str| CString::new(s).unwrap_or_default();
                    let mut defs = p[3].split(',').map(|v| num(v, 0.0));
                    row.ins.push(In { no, ty, def: defs.next().unwrap_or(0.0), lo: num(p[4], if p[2] == "int" && num(p[3], 0.0) > 0.0 { 0.0 } else { -wide }), hi: num(p[5], wide), name: p[6], choices: c(choices) });
                    let parts: &[(Ty, &str)] = match p[2] { "sg" => &[(Ty::Sub, "Subgraph")], "cst" => &[(Ty::Int, "Study ID")], "csg" => &[(Ty::Int, "Study ID"), (Ty::Int, "Subgraph Number")], _ => &[] };
                    for (k, (t, n)) in parts.iter().enumerate() { let at = 63 - row.more.len(); row.more.push((no, k, at)); let sub = n.starts_with("Subgraph"); row.ins.push(In { no: at, ty: *t, def: defs.next().unwrap_or(if sub { 0.0 } else { 1.0 }) + sub as u8 as f64, lo: 0.0, hi: 1e6, name: String::leak(format!("#{no} {n}")), choices: c("") }); }
                }
                "g" => if let Ok(no) = p[1].parse() { m.get_mut(at).unwrap().subs.push(Sg { no, style: p[2].parse().unwrap_or(0), name: p[3], two: p[4] == "1", color: p[5].parse().ok(), color2: p[6].parse().ok(), width: p[7].parse().unwrap_or(1), auto: p[8].parse().unwrap_or(0), quiet: p[9] == "1" }); },
                _ => {}
            }
        }
        m
    })
}
pub struct St<'a, 'b> {
    pub sc: &'a Ctx<'b>,
    pub b: Bars<'a>,
    pub i: usize,
    r: &'static Row,
    free: usize,
}
pub fn study<'a, 'b>(sc: &'a mut Ctx<'b>, name: &str, state: usize) -> Option<St<'a, 'b>> {
    let r = table().get(name).unwrap_or_else(|| panic!("no study {name} in the table"));
    let free = r.subs.iter().map(|s| s.no + 1).max().unwrap_or(0);
    if sc.set_defaults() {
        if r.region > 0 { sc.declare(AF_DECL_SEPARATE_PANE); }
        if ["Clock - RealTime", "CountDown Timer", "Chart Recalculation - Periodic", "Trade Management by Study", "Trading: Profit/Loss Text"].contains(&name) { sc.declare(af_sdk::sys::AF_DECL_CLOCK); }
        if r.under { sc.declare(AF_DECL_UNDERNEATH); }
        if r.bars > 0 { sc.declare(AF_DECL_BARS | if r.bars > 1 { AF_DECL_MAIN_PRICE } else { 0 }); }
        for x in &r.ins {
            let ch: &'static CStr = unsafe { &*(x.choices.as_c_str() as *const CStr) };
            let (lo, hi) = (x.lo.min(x.def), x.hi.max(x.def));
            match x.ty {
                Ty::Int => { sc.input_int(x.no, x.name, x.def as i32, lo as i32..=hi as i32); }
                Ty::Float => { sc.input_float(x.no, x.name, x.def, lo..=hi); }
                Ty::Yes => { sc.input_bool(x.no, x.name, x.def != 0.0); }
                Ty::List => { sc.input_list(x.no, x.name, x.def as i32, ch); }
                Ty::Time => { sc.input_time(x.no, x.name, x.def as i32); }
                Ty::Date => { sc.input_date(x.no, x.name); }
                Ty::Study => { sc.input_part(x.no, x.name, af_sdk::sys::AF_INPUT_STUDY, x.def as i32); }
                Ty::Sub => { sc.input_part(x.no, x.name, af_sdk::sys::AF_INPUT_SUBGRAPH, x.def as i32); }
                Ty::Chart => { sc.input_chart(x.no, x.name, if name == "Close Chart" { 0 } else { x.def.max(1.0) as i32 }); }
                Ty::Color => { sc.input_color(x.no, x.name, x.def as u32); }
                Ty::Text => sc.input_text(x.no, x.name, ch),
            }
        }
        for (k, s) in r.subs.iter().enumerate() { let (a, b) = if s.two { (s.color.unwrap_or(GREEN), s.color2.unwrap_or(RED).max(1)) } else { (s.color.unwrap_or(COLORS[k % 8]), 0) }; sc.subgraph_style(s.no, s.name, s.style, a, b, s.width);
            sc.auto_color(s.no, s.auto);
            if s.quiet { sc.quiet(s.no); } }
        for k in 0..1 + state.div_ceil(6) { sc.subgraph(free + k, "", Draw::Hidden, 0, 1); }
        return None;
    }
    let sc: &Ctx = sc;
    Some(St { b: sc.bars(), i: sc.index(), sc, r, free })
}
impl<'a> St<'a, '_> {
    pub fn has(&self, no: usize) -> bool {
        self.r.subs.iter().any(|x| x.no == no)
    }
    pub fn f(&self, no: usize) -> f64 {
        self.sc.input(no)
    }
    pub fn int(&self, no: usize) -> i32 {
        self.f(no) as i32
    }
    pub fn n(&self, no: usize) -> usize {
        self.f(no).max(1.0) as usize
    }
    pub fn yes(&self, no: usize) -> bool {
        self.f(no) != 0.0
    }
    pub fn src(&self, no: usize) -> &'a [f64] {
        self.data(self.int(no))
    }
    pub fn data(&self, what: i32) -> &'a [f64] {
        if let Some(a) = Some(self.sc.based_on()).filter(|b| *b > 0).and_then(|b| self.sc.study(b, what + 1)) { return a; }
        let (b, i) = (&self.b, self.i);
        match what {
            0 => b.o,
            1 => b.h,
            2 => b.l,
            3 => b.c,
            4 => b.v,
            5 => b.nt,
            9 => b.bv,
            10 => b.av,
            w => {
                let a = self.sc.ex(self.free, (w - 6).clamp(0, 2) as usize);
                let of = |i: usize| match w { 6 => (b.o[i] + b.h[i] + b.l[i] + b.c[i]) / 4.0, 7 => (b.h[i] + b.l[i] + b.c[i]) / 3.0, _ => (b.h[i] + b.l[i]) / 2.0 };
                a[i] = of(i);
                for k in (0..i).rev() { let v = of(k); if a[k] == v { break; } a[k] = v; }
                a
            }
        }
    }
    pub fn sub(&self, no: usize, k: usize) -> i32 {
        self.part(no, k)
    }
    fn part(&self, no: usize, k: usize) -> i32 {
        self.r.more.iter().find(|m| m.0 == no && m.1 == k).map_or(1, |m| self.int(m.2))
    }
    pub fn sg(&self, no: usize) -> Option<&'a [f64]> {
        self.sg_of(no, self.part(no, 0))
    }
    pub fn sg_of(&self, no: usize, sub: i32) -> Option<&'a [f64]> {
        if self.int(no) == 0 { Some(self.data(sub - 1)) } else { self.sc.study(self.int(no), sub) }
    }
    pub fn csg(&self, no: usize) -> Option<&'a [f64]> {
        self.sc.chart_study(self.int(no), self.part(no, 0), self.part(no, 1))
    }
    pub fn chart(&self, no: usize, what: i32) -> Option<&'a [f64]> {
        self.sc.chart(self.int(no), what)
    }
    pub fn o(&self, no: usize) -> &'static mut [f64] {
        self.sc.out(no)
    }
    pub fn x(&self, k: usize) -> &'static mut [f64] {
        self.sc.ex(self.free + 1 + k / 6, k % 6)
    }
    pub fn set(&self, no: usize, v: f64) {
        self.sc.out(no)[self.i] = v;
    }
    pub fn sets(&self, v: &[(usize, f64)]) {
        for (n, v) in v { self.set(*n, *v); }
    }
    pub fn ma(&self, kind: i32, a: &[f64], out: &mut [f64], n: usize) -> f64 {
        ta::movavg(kind, a, out, self.i, n);
        out[self.i]
    }
    pub fn color(&self, no: usize, c: u32) {
        self.sc.color(no, self.i, c);
    }
    pub fn tint(&self, no: usize, up: bool) {
        self.sc.second(no, self.i, !up);
    }
    pub fn price(&self, v: f64) -> String {
        let t = self.tick();
        let d = (0..8).find(|d| { let x = t * 10f64.powi(*d); (x - x.round()).abs() < 1e-6 && x > 0.5 }).unwrap_or(8);
        format!("{v:.0$}", d as usize)
    }
    pub fn rays(&self, k: usize, from: usize, p: f64, (no, second): (usize, bool), value: bool, label: &str) {
        let (i, price, older, head) = (self.i, self.x(k), self.x(k + 1), self.x(k + 2));
        let look = self.sc.look(no);
        let color = if second { look.1 } else { look.0 };
        let newest = head[0] == (from + 1) as f64;
        if newest && price[from].to_bits() != p.to_bits() {
            head[0] = older[from];
            self.sc.line(self.ray_id(k, from), (from, 0.0), (from, 0.0), color, 1, false);
            self.sc.text(-self.ray_id(k, from), from, 0.0, "", color, 8, 0);
        }
        if p.is_finite() && head[0] != (from + 1) as f64 { older[from] = head[0]; head[0] = (from + 1) as f64; }
        price[from] = p;
        let (mut at, mut newer) = (head[0] as usize, None);
        while at > 0 {
            let (j, next) = (at - 1, older[at - 1]);
            let (y, cut) = (price[j], j < i && (self.b.l[i]..=self.b.h[i]).contains(&price[j]));
            match newer { _ if !cut => newer = Some(j), Some(n) => older[n] = next, None => head[0] = next }
            if cut || self.sc.is_last_bar() {
                self.sc.line(self.ray_id(k, j), (j, y), (i, y), color, look.2, !cut);
                let t = match (value && !cut, cut) { (true, _) => format!("{label} {}", self.price(y)), (_, false) => label.to_string(), _ => String::new() };
                if value || !label.is_empty() { self.sc.text(-self.ray_id(k, j), i, y, t.trim(), color, 8, 2 | 8); }
            }
            at = next as usize;
        }
    }
    fn ray_id(&self, k: usize, bar: usize) -> i32 {
        bar as i32 + 1 + k as i32 * 20_000_000
    }
    pub fn zones(&self, k: usize, prices: &[f64], no: usize, band: bool, always: bool) {
        let (i, p, at) = (self.i, self.x(k), self.x(k + 1));
        let ((color, _, width), half) = (self.sc.look(no), self.tick() / 2.0);
        let mut n = p[0] as usize;
        while n > 0 && at[n] as usize / 64 == i { n -= 1; }
        let mut open = 0;
        for j in 1..=n {
            let (y, id) = (p[j], at[j]);
            let cut = !always && (self.b.l[i]..=self.b.h[i]).contains(&y);
            if cut || self.sc.is_last_bar() {
                let from = id as usize / 64;
                if band {
                    let d = af_sdk::sys::AfDraw { id: id as i32 + 1, kind: af_sdk::sys::AF_RECT, bar1: from as i32, bar2: if cut { i } else { i + 5000 } as i32, y1: y - half, y2: y + half, color, background: u32::MAX, width: 1, align: 0, ..Default::default() };
                    self.sc.draw(d, "");
                } else { self.sc.line(id as i32 + 1, (from, y), (i, y), color, width, !cut); }
            }
            if !cut { open += 1; (p[open], at[open]) = (y, id); }
        }
        for (j, y) in prices.iter().enumerate().take(64) { if open + 1 < p.len() { open += 1; (p[open], at[open]) = (*y, (i * 64 + j) as f64); } }
        p[0] = open as f64;
    }
    pub fn note(&self, no: usize, text: &str) {
        let (color, back, size) = self.sc.look(no);
        let d = af_sdk::sys::AfDraw { id: i32::MAX, kind: af_sdk::sys::AF_TEXT_FIXED, bar1: 13, bar2: 0, y1: 90.0, y2: 0.0, color, background: if back == 0 { u32::MAX } else { back }, width: size.max(8), align: 16, ..Default::default() };
        self.sc.draw(d, text);
    }
    pub fn inside(&self, what: i32) -> f64 {
        let (i, b) = (self.i, &self.b);
        self.sc.chart(0, what).map_or_else(|| match what { 8 | 11 => b.av[i], 9 | 10 => b.bv[i], 16 | 17 => 0.0, _ => b.av[i] - b.bv[i] }, |a| a[i])
    }
    pub fn new_session(&self, both: bool) -> bool {
        let i = self.i;
        self.new_day() || both && self.in_session(i) && !self.in_session(i - 1)
    }
    pub fn label(&self, no: usize, text: &str, clear: bool, above: bool, bold: bool) {
        self.label_in(no, text, clear, above, bold, None);
    }
    pub fn label_in(&self, no: usize, text: &str, clear: bool, above: bool, bold: bool, own: Option<u32>) {
        let (color, back, size) = self.sc.look(no);
        let color = own.unwrap_or(color);
        let d = af_sdk::sys::AfDraw { id: i32::MAX, kind: af_sdk::sys::AF_TEXT_FIXED, bar1: (self.f(0) / 1.5).round() as i32, bar2: 0, y1: self.f(1), y2: 0.0, color, background: if clear || back == 0 { u32::MAX } else { back }, width: size.max(8), align: if bold { 16 } else { 0 } + if above { 0 } else { 32 }, ..Default::default() };
        self.sc.draw(d, text);
    }
    pub fn text(&self, no: usize) -> String {
        self.sc.input_str(no)
    }
    pub fn own(&self, no: usize) -> u32 {
        self.sc.look(no).0
    }
    pub fn recent(&self, no: usize) -> bool {
        self.f(no) <= 0.0 || (self.sc.last_day() - self.b.day[self.i]) as f64 <= self.f(no)
    }
    pub fn period(&self, unit: i32, len: i32, i: usize) -> i64 {
        let (d, n) = (self.b.day[i] as i64, len.max(1) as i64);
        match unit {
            0 => {
                let start = self.sc.evening().unwrap_or(self.sc.session()).0 as i64;
                d * ((1440 + n - 1) / n) + (self.b.time[i] as i64 - start).rem_euclid(86_400) / 60 / n
            }
            1 => d.div_euclid(n),
            2 => (d - 4).div_euclid(7 * n),
            _ => { let (y, m, _) = date(d); if unit == 3 { (y * 12 + m - 1).div_euclid(n) } else { y.div_euclid(n) } }
        }
    }
    pub fn track(&self, k: usize, new: bool, on: bool) -> [f64; 4] {
        let (i, b) = (self.i, &self.b);
        let (own, new) = ([b.o[i], b.h[i], b.l[i], b.c[i]], new || i == 0);
        let old = if new { [f64::NAN; 4] } else { [0, 1, 2, 3].map(|j| self.x(k + j)[i - 1]) };
        let v = if !on { old } else if old[0].is_nan() { own } else { [old[0], old[1].max(own[1]), old[2].min(own[2]), own[3]] };
        for j in 0..4 { self.x(k + j)[i] = v[j]; }
        self.x(k + 4)[i] = if new { i as f64 } else { self.x(k + 4)[i - 1] };
        v
    }
    pub fn earlier(&self, k: usize) -> impl Iterator<Item = (usize, usize, [f64; 4])> + '_ {
        let mut at = self.x(k + 4)[self.i] as usize;
        std::iter::from_fn(move || {
            let end = at.checked_sub(1)?;
            at = self.x(k + 4)[end] as usize;
            Some((at, end, [0, 1, 2, 3].map(|j| self.x(k + j)[end])))
        })
    }
    pub fn prior(&self, k: usize, unit: i32, len: i32, part: f64, skip: bool) -> Option<[f64; 4]> {
        let need = len.max(1) as f64 * [1.0, 1440.0, 10_080.0, 43_200.0, 525_600.0][unit.clamp(0, 4) as usize] * part / 100.0;
        let me = self.period(unit, len, self.i);
        let time = |a: usize, z: usize| (self.b.t[z] - self.b.t[a]) as f64 / 6e10 + self.sc.bar_seconds() as f64 / 60.0;
        self.earlier(k).take(if skip { 32 } else { 1 }).find(|p| if skip { time(p.0, p.1) >= need } else { self.period(unit, len, p.0) == me - 1 }).map(|p| p.2)
    }
    pub fn in_session(&self, i: usize) -> bool {
        let ((a, z), t) = (self.sc.session(), self.b.time[i]);
        if a <= z { (a..=z).contains(&t) } else { t >= a || t <= z }
    }
    pub fn ahead(&self, no: usize, bars: i32) {
        if self.sc.is_last_bar() { let y = self.o(no)[self.i]; self.sc.ahead(no, bars.max(0) as usize).fill(y); }
    }
    pub fn later(&self, k: usize) -> i64 {
        self.local(self.i) + (k as i64 + 1) * self.sc.bar_seconds() as i64
    }
    pub fn local(&self, k: usize) -> i64 {
        self.date(k) * 86_400 + self.b.time[k] as i64
    }
    pub fn round(&self, v: f64, on: bool) -> f64 {
        if on { (v / self.tick()).round() * self.tick() } else { v }
    }
    pub fn flat(&self, no: usize, from: usize, v: f64) {
        let (o, i) = (self.o(no), self.i);
        if i > from && o[i - 1] == v { o[i] = v; } else { o[from..=i].fill(v); }
    }
    pub fn date(&self, i: usize) -> i64 {
        (self.b.t[i] / 1_000_000_000 - self.b.time[i] as i64 + 43_200).div_euclid(86_400)
    }
    pub fn tick(&self) -> f64 {
        self.sc.tick_size().abs().max(1e-12)
    }
    pub fn new_day(&self) -> bool {
        self.i == 0 || self.b.day[self.i] != self.b.day[self.i - 1]
    }
    pub fn tr(&self) -> f64 {
        ta::true_range(self.b.h, self.b.l, self.b.c, self.i)
    }
}
pub fn date(day: i64) -> (i64, i64, i64) {
    let z = day + 719_468;
    let e = z.rem_euclid(146_097);
    let y = (e - e / 1460 + e / 36_524 - e / 146_096) / 365;
    let left = e - (365 * y + y / 4 - y / 100);
    let m = (5 * left + 2) / 153;
    (z.div_euclid(146_097) * 400 + y + (m >= 10) as i64, if m < 10 { m + 3 } else { m - 9 }, left - (153 * m + 2) / 5 + 1)
}
#[test]
fn months_of_days() {
    for (d, want) in [(0, (1970, 1, 1)), (30, (1970, 1, 31)), (31, (1970, 2, 1)), (59, (1970, 3, 1)), (11_016, (2000, 2, 29)), (11_017, (2000, 3, 1)), (20_809, (2026, 12, 22)), (-1, (1969, 12, 31))] { assert_eq!(date(d), want, "{d}"); }
}
pub fn was(a: &[f64], i: usize) -> f64 {
    if i > 0 { a[i - 1] } else { f64::NAN }
}
pub fn back(a: &[f64], i: usize, n: usize) -> f64 {
    if i >= n { a[i - n] } else { f64::NAN }
}
pub fn sum32(a: &[f64]) -> f32 { a.iter().fold(0.0, |t, x| t + *x as f32) }
pub fn single(v: f64) -> f64 { v as f32 as f64 }
pub fn over(a: f64, b: f64) -> f64 {
    if b == 0.0 || !b.is_finite() { 0.0 } else { a / b }
}
pub fn hh(a: &[f64], i: usize, n: usize) -> f64 {
    ta::highest(a, i, n.min(i + 1))
}
pub fn ll(a: &[f64], i: usize, n: usize) -> f64 {
    ta::lowest(a, i, n.min(i + 1))
}
macro_rules! studies {
    ($($f:ident, $name:literal, $state:expr, |$s:ident, $i:ident| $body:block)+) => { $(pub fn $f(sc: &mut Ctx) { let Some($s) = study(sc, $name, $state) else { return }; let $i = $s.i; $body })+ };
}
pub(crate) use studies;
