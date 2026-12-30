use crate::bm;
use crate::chart::Chart;
use crate::data::Hub;
use crate::flow::Spot;
use crate::model::{bigv, show, Sub};
use crate::prof::In;
use crate::trade::Trade;
use af_chart::heatmap::signals::{classes, Firm, Setup, Signals, Slot, Stand, Sums, SLOT};
use af_chart::heatmap::tape::{Candle, Candles, Cut, Dark, Grid, Kind, Profile, Quotes, Tape};
use af_chart::profile::value_area;
use af_core::Nanos;
use af_ui::gfx::lerp;
use af_ui::gl::Gl;
use af_ui::{rect, Align, Font, Rect, Rgb};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::{Duration, Instant};

const TEXT: &str = include_str!("heat.txt");
pub const PRE: &str = "arcticfox.hm_";
pub const SEC: Nanos = 1_000_000_000;

pub fn text(id: &str) -> Option<(&'static str, &'static str, bool)> {
    crate::opt::part(TEXT, id).map(|p| (p.0, p.1, p.2 == "below"))
}
pub fn ids() -> impl Iterator<Item = &'static str> {
    TEXT.split("==|").skip(1).filter_map(|p| p.split('|').next())
}
pub fn is(id: &str) -> Option<&str> {
    id.strip_prefix(PRE)
}

#[derive(Clone, Copy)]
pub struct View {
    pub r: Rect,
    pub left: Nanos,
    pub right: Nanos,
    pub now: Nanos,
    pub npp: f64,
    pub ppt: f64,
    pub mid: f64,
    pub s: f32,
    pub step: i32,
    pub group: i32,
}
impl View {
    pub fn x(&self, t: Nanos) -> f32 {
        self.r.r() as f32 - ((self.right - t) as f64 / self.npp) as f32
    }
    pub fn y(&self, p: f64) -> f32 {
        (self.r.y as f64 + self.r.h as f64 / 2.0 - (p - self.mid) * self.ppt).clamp(-30_000.0, 30_000.0) as f32
    }
    pub fn stretch(&self, px: f32) -> i64 {
        ((px * self.s) as f64 * self.npp / 250e6).max(1.0).ceil() as u64 as i64
    }
}

pub struct Cx<'a> {
    pub gl: &'a mut Gl,
    pub v: View,
    pub ch: &'a Chart,
    pub hub: &'a Hub,
    pub hubs: &'a HashMap<String, Hub>,
    pub tr: &'a Trade,
    pub grid: &'a Grid,
    pub back: Rgb,
    pub at: Option<(i32, i32)>,
    pub spots: &'a mut Vec<(Rect, Spot)>,
    pub corner: [i32; 4],
    pub inset: i32,
    pub names: Rect,
    pub panels: Vec<Rect>,
}
impl Cx<'_> {
    pub fn px(&self, v: f32) -> i32 {
        (v * self.v.s).round() as i32
    }
    pub fn num(&self) -> Font {
        Font { face: "Bahnschrift", px: self.px(12.0), weight: 400 }
    }
    pub fn small(&self) -> Font {
        Font { face: "Segoe UI", px: self.px(12.0), weight: 400 }
    }
    pub fn price(&self, p: f64) -> String {
        show(p * self.ch.set.tick, self.ch.set.format)
    }
    pub fn unit(&self) -> f64 {
        if self.ch.set.vol_unit > 0.0 { self.ch.set.vol_unit } else { 1.0 }
    }
    pub fn free(&self, y: f32) -> i32 {
        let (n, h) = (self.names, self.px(9.0));
        if n.w > 0 && y as i32 + h > n.y && (y as i32) - h < n.b() { n.r() + self.px(6.0) } else { self.v.r.x + self.px(6.0) }
    }
    fn place(&mut self, mut r: Rect, n: i32) -> Option<Rect> {
        let v = self.v.r;
        if r.b() <= v.y || r.y >= v.b() || r.r() <= v.x || r.x >= v.r() { return None; }
        r.x = r.x.min(v.r() - r.w).max(v.x);
        let y = r.y.min(v.b() - r.h).max(v.y);
        let step = r.h / 2 + 1;
        let q = (0..=4 * n).map(|k| Rect { y: y + (k + 1) / 2 * if k % 2 == 1 { step } else { -step }, ..r })
            .find(|q| q.y >= v.y && q.b() <= v.b() && !self.gl.taken.iter().chain([&self.names]).any(|p| p.and(*q).w > 0 && p.and(*q).h > 0))?;
        self.gl.taken.push(q);
        Some(q)
    }
    pub fn say(&mut self, x: i32, y: i32, t: &str, f: Font, c: Rgb) -> i32 {
        let r = rect(x, y, self.gl.text_w(t, f) + self.px(4.0), self.px(15.0));
        let Some(r) = (0..4).find_map(|k| self.place(Rect { x: r.x + k * r.w / 2, ..r }, 1)) else { return x };
        self.gl.late.push((r, t.into(), f, c, 0.5));
        r.r()
    }
    pub fn tag(&mut self, x: i32, y: i32, t: &str, c: Rgb, al: Align) {
        let f = self.num();
        let (w, h) = (self.gl.text_w(t, f) + self.px(8.0), self.px(16.0));
        let r = rect(match al { Align::Left => x, Align::Center => x - w / 2, Align::Right => x - w }, y - h / 2, w, h);
        let Some(r) = self.place(r, 2) else { return };
        self.gl.late.push((r, t.into(), f, c, 0.66));
    }
    pub fn path(&mut self, pts: &[(f32, f32)], b: &Sub, a: f32) {
        let (s, w) = (self.v.s, (b.width as f32 * self.v.s).max(1.0));
        let on: &[f32] = match b.line { 0 => &[], 1 => &[7.0, 4.0], 2 => &[2.0, 3.0], 3 => &[7.0, 3.0, 2.0, 3.0], _ => &[7.0, 3.0, 2.0, 3.0, 2.0, 3.0] };
        let (mut k, mut left) = (0, on.first().map_or(0.0, |x| x * s));
        for p in pts.windows(2) {
            let ((mut x0, mut y0), (x1, y1)) = (p[0], p[1]);
            if on.is_empty() { self.gl.line(x0, y0, x1, y1, w, b.color, a); continue; }
            loop {
                let l = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
                let d = l.min(left);
                let (x, y) = if l > 1e-3 { (x0 + (x1 - x0) * d / l, y0 + (y1 - y0) * d / l) } else { (x1, y1) };
                if k % 2 == 0 { self.gl.line(x0, y0, x, y, w, b.color, a); }
                (left, x0, y0) = (left - d, x, y);
                if left <= 1e-2 { k += 1; left = on[k % on.len()] * s; }
                if l - d <= 1e-2 { break; }
            }
        }
    }
    pub fn level(&mut self, x0: f32, x1: f32, p: f64, b: &Sub, a: f32) {
        let (y, r) = (self.v.y(p), self.v.r);
        let (x0, x1) = (x0.max(r.x as f32), x1.min(r.r() as f32));
        if x1 > x0 && y > r.y as f32 && y < r.b() as f32 { self.path(&[(x0, y), (x1, y)], b, a); }
    }
    pub fn panel(&mut self, corner: usize, w: i32, h: i32, title: &str) -> Rect {
        let (r, k, m) = (self.v.r, corner.min(3), self.px(8.0));
        let head = if title.is_empty() { 0 } else { self.px(19.0) };
        let all = h + head;
        let x = if k % 2 == 0 { r.x + m } else { (r.r() - m - w - self.inset).max(r.x + m) };
        let y = if k < 2 { r.y + self.corner[k] } else { r.b() - self.corner[k] - all };
        let (mut b, gap) = (rect(x, y, w, all), self.px(6.0));
        let taken = |b: Rect, p: Rect| b.x < p.r() && p.x < b.r() && b.y < p.b() && p.y < b.b();
        while let Some(p) = self.panels.iter().chain([&self.names]).find(|p| p.w > 0 && taken(b, **p)).copied() { b.y = if k < 2 { p.b() + gap } else { p.y - gap - all }; }
        self.panels.push(b);
        self.gl.panels.push(b);
        self.gl.fill(b, 0x0b1220, 0.84);
        self.gl.frame(b, lerp(0x0b1220, 0xffffff, 0.16), 1.0);
        if head > 0 { let f = self.small(); self.gl.text_in(rect(b.x + m, b.y, w - m, head), title, f, 0x9fb0c8, Align::Left); }
        rect(b.x, b.y + head, w, h)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Need {
    near: Option<i32>,
    hold: Option<(i32, i32)>,
    size: Option<(u32, u32)>,
    stay: Option<(Nanos, i32)>,
}
fn need(name: &str, i: &In, unit: f64) -> Option<Need> {
    let n = Need::default();
    let int = |no: u32| i.v(no).clamp(0.0, 1e6) as i32;
    Some(match name {
        "absorption" => Need { hold: Some((int(1).max(1), int(2))), ..n },
        "imbalance" | "liquidity" | "pulse" | "liquidity_marks" => Need { near: Some(int(16).max(1)), ..n },
        "flow_map" => Need { stay: Some(((i.v(31).clamp(0.5, 3600.0) * 1e9) as Nanos, int(16).clamp(1, 10_000))), ..n },
        "cvd" if i.v(18) > 0.0 || i.v(19) > 0.0 => Need { size: Some(((i.v(18) / unit) as u32, (i.v(19) / unit) as u32)), ..n },
        "cvd" | "sweeps" | "large_lots" | "stop_runs" | "stops_icebergs" | "stops_icebergs_bars" | "strength" | "vwap" | "ema_zones" | "trend_channel" | "divergence" | "signals" | "zones" => n,
        _ => return None,
    })
}
fn share(v: &mut Vec<Need>, n: Need) -> usize {
    fn fits<T: PartialEq>(a: Option<T>, b: Option<T>) -> bool { a.is_none() || b.is_none() || a == b }
    if let Some(k) = v.iter().position(|o| fits(o.near, n.near) && fits(o.hold, n.hold) && fits(o.size, n.size) && fits(o.stay, n.stay)) {
        let o = &mut v[k];
        *o = Need { near: o.near.or(n.near), hold: o.hold.or(n.hold), size: o.size.or(n.size), stay: o.stay.or(n.stay) };
        return k;
    }
    v.push(n);
    v.len() - 1
}

pub struct Engine {
    pub sig: Signals,
    pub sums: Vec<Sums>,
}
impl Engine {
    pub fn sum(&mut self, size: i64) -> usize {
        let k = self.sums.iter().position(|s| s.size == size).unwrap_or_else(|| {
            if self.sums.len() > 7 { self.sums.remove(0); }
            self.sums.push(Sums::new(size));
            self.sums.len() - 1
        });
        self.sums[k].run(&self.sig);
        k
    }
    pub fn hours(&self) -> f64 {
        self.sig.slots.front().zip(self.sig.slots.back()).map_or(0.1, |(a, b)| (b.n - a.n) as f64 / 14_400.0).max(0.1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Zone {
    lo: i32,
    hi: i32,
    from: Nanos,
    last: Nanos,
    n: u32,
    vol: u64,
    buy: bool,
}
#[derive(Default)]
pub struct Own {
    least: [Option<(Instant, f64)>; 3],
    said: Option<Nanos>,
    broken: HashMap<(Nanos, i32), (Nanos, Option<Nanos>)>,
    pub prof: Option<Profile>,
    early: (Nanos, Nanos, i32, BTreeMap<i32, [u64; 2]>),
    bars: Option<Candles>,
    pub quotes: Vec<(String, Quotes)>,
    slow: Option<Instant>,
    zones: Vec<Zone>,
    levels: Vec<(i32, u32, bool, Option<Nanos>)>,
    lines: Vec<(f64, u32, String, Option<Rgb>, Option<usize>)>,
    turns: Vec<Turn>,
    emas: Emas,
    channel: Channel,
    pub signs: Vec<crate::gauge::Sign>,
    pub series: VecDeque<(Nanos, f64, f64)>,
    pub book: [BTreeMap<i32, u32>; 2],
    pub near: Option<f64>,
    made: u32,
    flow: Vec<Firm>,
    zstamp: Option<[u64; 10]>,
    vw: Option<((Nanos, Nanos, usize), Vec<(Nanos, [f64; 3])>)>,
}
impl Own {
    pub fn due(&mut self, ms: u128) -> bool {
        let r = self.slow.is_none_or(|t| t.elapsed().as_millis() >= ms);
        if r { self.slow = Some(Instant::now()); }
        r
    }
    pub fn least(&mut self, k: usize, set: f64, per_hour: f64, hours: f64, all: &mut dyn Iterator<Item = u32>) -> f64 {
        if set > 0.0 { return set; }
        if let Some((_, v)) = self.least[k].filter(|l| l.0.elapsed().as_millis() < 2000) { return v; }
        let mut q: Vec<u32> = all.collect();
        let n = (per_hour.max(0.0) * hours).ceil() as usize;
        let v = if n < q.len() { *q.select_nth_unstable_by(n, |a, b| b.cmp(a)).1 as f64 } else { 1.0 };
        self.least[k] = Some((Instant::now(), v));
        v
    }
    pub fn tell(&mut self, i: &In, now: Nanos, newest: Option<(Nanos, String)>, out: &mut Vec<(String, String, usize)>) {
        let old = *self.said.get_or_insert(now);
        let Some((t, s)) = newest.filter(|n| n.0 > old) else { return };
        self.said = Some(t);
        if i.pick(40) > 0 && now - t < 20 * SEC { out.push((i.d.name.clone(), s, i.pick(40))); }
    }
}

fn through(known: &mut HashMap<(Nanos, i32), (Nanos, Option<Nanos>)>, s: &Sums, t: Nanos, px: i32, below: bool) -> Option<Nanos> {
    let (e, dt) = (known.entry((t, px)).or_insert((t, None)), s.dt());
    if e.1.is_some() { return e.1; }
    let a = s.v.partition_point(|q| q.n * dt <= e.0);
    e.1 = s.v.range(a..).find(|q| q.open != 0 && if below { q.low < px } else { q.high > px }).map(|q| q.n * dt);
    if let Some(b) = s.v.back() { e.0 = e.0.max((b.n - 1) * dt); }
    e.1
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape { Ring, Diamond, Up, Down, Block, Plus, Cross }
pub struct Mark {
    pub t: Nanos,
    pub p: f64,
    pub q: f64,
    pub look: Sub,
    pub shape: Shape,
    pub text: String,
    pub end: Option<Option<Nanos>>,
}
pub fn marks(cx: &mut Cx, mut v: Vec<Mark>, size: f64, words: bool) {
    let (r, s) = (cx.v.r, cx.v.s);
    let most = v.iter().map(|m| m.q).fold(1e-9, f64::max);
    v.retain(|m| m.look.style != 5);
    v.sort_by(|a, b| b.q.total_cmp(&a.q));
    v.truncate(600);
    let mut texts = 0;
    for m in &v {
        let (x, y, c) = (cx.v.x(m.t), cx.v.y(m.p), m.look.color);
        let d = ((size / 2.0 * (m.q / most).sqrt()) as f32 * s).max(3.0 * s);
        if y < r.y as f32 - d || y > r.b() as f32 + d { continue; }
        if let Some(e) = m.end {
            let x1 = e.map_or(r.r() as f32, |t| cx.v.x(t)).min(r.r() as f32);
            let x0 = x.max(r.x as f32);
            if x1 > x0 { cx.gl.area(x0, y - 0.6 * s, x1 - x0, 1.2 * s, c, if e.is_some() { 0.35 } else { 0.75 }); }
        }
        if x < r.x as f32 - d || x > r.r() as f32 + d { continue; }
        let th = (m.look.width as f32 * s).max(1.0);
        match m.shape {
            Shape::Ring => { cx.gl.disc(x, y, d, 0.0, c, 0.30); cx.gl.disc(x, y, d, th, c, 0.95); }
            Shape::Diamond => { let p = [(x, y - d), (x + d, y), (x, y + d), (x - d, y)]; cx.gl.poly(&p, c, 0.55); for k in 0..4 { let (a, b) = (p[k], p[(k + 1) % 4]); cx.gl.line(a.0, a.1, b.0, b.1, th, 0xffffff, 0.8); } }
            Shape::Up | Shape::Down => {
                let k = if m.shape == Shape::Up { 1.0 } else { -1.0 };
                let p = [(x, y - d * k), (x + d, y + d * k * 0.8), (x - d, y + d * k * 0.8)];
                cx.gl.poly(&p, c, 0.85);
                for k in 0..3 { let (a, b) = (p[k], p[(k + 1) % 3]); cx.gl.line(a.0, a.1, b.0, b.1, 1.2 * s, 0x0b1118, 0.9); }
            }
            Shape::Block => {
                let p = [(x - d, y), (x - d * 0.35, y - d * 0.7), (x + d * 0.45, y - d * 0.55), (x + d, y)];
                cx.gl.poly(&p, 0xffffff, 0.9);
                cx.gl.poly(&[(x - d, y), (x + d, y), (x + d * 0.45, y + d), (x - d * 0.5, y + d)], c, 0.85);
            }
            Shape::Plus | Shape::Cross => {
                let d = d * 0.8;
                let l = if m.shape == Shape::Plus { [(x - d, y, x + d, y), (x, y - d, x, y + d)] } else { [(x - d, y - d, x + d, y + d), (x - d, y + d, x + d, y - d)] };
                for l in l { cx.gl.line(l.0, l.1, l.2, l.3, th + 2.0 * s, 0x0b1118, 0.7); }
                for l in l { cx.gl.line(l.0, l.1, l.2, l.3, th, c, 1.0); }
            }
        }
        if words && texts < 40 && !m.text.is_empty() {
            texts += 1;
            let below = m.shape == Shape::Up;
            cx.tag(x as i32, y as i32 + ((d + 10.0 * s) * if below { 1.0 } else { -1.0 }) as i32, &m.text, lerp(c, 0xffffff, 0.45), Align::Center);
        }
    }
}

fn join<'a>(v: impl Iterator<Item = &'a Dark>, gap: Nanos) -> Vec<(Dark, f64)> {
    let mut o: Vec<(Dark, f64, Nanos)> = vec![];
    for d in v {
        match o.iter_mut().rev().take(8).find(|x| x.0.kind == d.kind && x.0.buy == d.buy && d.ts - x.2 <= gap && (d.kind == Kind::Stop || x.0.px == d.px)) {
            Some(x) => { let q = x.0.qty as f64 + d.qty as f64; x.1 += (d.px as f64 - x.1) * d.qty as f64 / q; (x.0.qty, x.2) = (x.0.qty.saturating_add(d.qty), d.ts); }
            None => o.push((*d, d.px as f64, d.ts)),
        }
    }
    o.into_iter().map(|x| (x.0, x.1)).collect()
}
pub fn hidden(tape: &Tape, sig: &Signals, what: usize, from: usize, t0: Nanos, t1: Nanos) -> Vec<Dark> {
    let part = |v: &VecDeque<Dark>, k: Kind| { let a = v.partition_point(|d| d.ts < t0); v.range(a..).take_while(|d| d.ts <= t1).filter(|d| d.kind == k).copied().collect::<Vec<_>>() };
    let mut v = if what == 2 { vec![] } else { part(&tape.dark, Kind::Stop) };
    if what != 1 {
        let told = tape.dark.iter().any(|d| d.kind != Kind::Liquidation);
        v.extend(if from == 1 || from == 0 && told { part(&tape.dark, Kind::Iceberg) } else { part(&sig.ices, Kind::Iceberg) });
        v.sort_by_key(|d| d.ts);
    }
    v
}

pub fn session(ch: &Chart) -> Option<Nanos> {
    let d = *ch.s.day.last()?;
    ch.s.bars.get(ch.s.day.partition_point(|q| *q < d)).map(|b| b.ts)
}
pub fn anchor(ch: &Chart, i: &In) -> Option<Nanos> {
    if i.v(45) <= 0.0 { return session(ch); }
    let local = i.v(45) as i64 * 86_400 + i.v(46) as i64;
    Some((local - af_chart::time::offset(ch.s.opts.sess.zone, local * SEC)) * SEC)
}
fn handle(cx: &mut Cx, id: u32, t: Nanos, c: Rgb) {
    let (r, d) = (cx.v.r, cx.px(6.0));
    if r.w < 2 * d + 8 || r.h < cx.px(24.0) { return; }
    let x = cx.v.x(t).clamp((r.x + d + 3) as f32, (r.r() - d - 3) as f32);
    let y = r.b() - cx.px(12.0);
    cx.path(&[(x, r.y as f32), (x, y as f32)], &Sub { color: c, width: 1.0, line: 2, ..Sub::default() }, 0.7);
    cx.gl.disc(x, y as f32, d as f32, 0.0, 0x0b1118, 0.9);
    cx.gl.disc(x, y as f32, d as f32, 2.0 * cx.v.s, c, 1.0);
    cx.spots.push((rect(x as i32 - d - 3, y - d - 3, 2 * d + 6, 2 * d + 6), Spot::Anchor(id)));
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    from: (Nanos, i32),
    to: (Nanos, i32),
    seen: Nanos,
    delta: i64,
    top: bool,
}
fn turns(s: &Sums, w: usize, back: usize, far: i32) -> Vec<Turn> {
    let v: Vec<_> = s.v.iter().filter(|q| q.open != 0).collect();
    let (mut cum, mut c) = (0i64, vec![]);
    for q in &v { cum += q.vol[1] as i64 - q.vol[0] as i64; c.push(cum); }
    let mut out = vec![];
    for top in [true, false] {
        let p = |k: usize| if top { v[k].high } else { -v[k].low };
        let mut old: Vec<usize> = vec![];
        for k in w..v.len().saturating_sub(w) {
            if !((k - w..k).all(|j| p(j) < p(k)) && (k + 1..=k + w).all(|j| p(j) <= p(k))) { continue; }
            let sign = if top { 1 } else { -1 };
            if let Some(j) = old.iter().rev().take(back).copied().find(|j| p(k) - p(*j) >= far && (c[k] - c[*j]) * sign < 0) {
                let at = |k: usize| (v[k].n * s.dt() + s.dt() / 2, if top { v[k].high } else { v[k].low });
                out.push(Turn { from: at(j), to: at(k), seen: (v[k + w].n + 1) * s.dt(), delta: c[k] - c[j], top });
            }
            old.push(k);
        }
    }
    out.sort_by_key(|t| t.seen);
    out
}

fn zones(ev: &[(Nanos, i32, u64, bool)], height: i32) -> Vec<Zone> {
    let mut v: Vec<Zone> = vec![];
    for (t, p, q, buy) in ev.iter().copied() {
        match v.iter_mut().rev().take(60).find(|z| z.buy == buy && t - z.last < 600 * SEC && z.hi.max(p) - z.lo.min(p) <= height) {
            Some(z) => { (z.lo, z.hi, z.last, z.n) = (z.lo.min(p), z.hi.max(p), t, z.n + 1); z.vol += q; }
            None => v.push(Zone { lo: p, hi: p, from: t, last: t, n: 1, vol: q, buy }),
        }
    }
    v
}

fn since(g: &Grid, px: i32, qty: u32) -> Option<Nanos> {
    let r = (px - g.p0).div_euclid(g.group);
    if r < 0 || r as usize >= g.rows { return None; }
    let mut c = g.col;
    while g.has(c - 1) && g.column(c - 1)[r as usize] as f64 >= qty as f64 * 0.5 { c -= 1; }
    if !g.has(c - 1) { return None; }
    Some(c * g.dt)
}

fn own_prices(t: &str) -> Vec<(f64, String)> {
    t.split([';', '\n']).filter_map(|p| { let p = p.trim(); let (n, name) = p.split_once(char::is_whitespace).unwrap_or((p, "")); Some((n.replace(',', ".").parse::<f64>().ok()?, name.trim().to_string())) }).collect()
}

fn file_prices(t: &str, symbol: &str) -> Vec<(f64, String, Option<Rgb>, Option<usize>)> {
    let t = t.trim_start_matches('\u{feff}');
    let cells = |l: &str| l.split([',', ';', '\t']).map(|c| c.trim().trim_matches('"').to_string()).collect::<Vec<_>>();
    let head: Vec<String> = t.lines().next().map_or(vec![], |l| cells(l).iter().map(|c| c.to_ascii_lowercase()).collect());
    let col = |name: &str| head.iter().position(|c| c == name);
    let Some(level) = col("price level") else {
        return t.lines().filter_map(|l| {
            let (p, name) = l.split_once([',', ';', '\t']).unwrap_or((l, ""));
            Some((p.trim().parse::<f64>().ok()?, name.trim().to_string(), None, None))
        }).collect();
    };
    let (of, color, draw, style) = (col("symbol"), col("background color"), col("draw"), col("line style"));
    t.lines().skip(1).filter_map(|l| {
        let c = cells(l);
        let at = |k: Option<usize>| k.and_then(|k| c.get(k)).map_or("", String::as_str);
        let name = at(of);
        if !symbol.to_ascii_uppercase().starts_with(&name.to_ascii_uppercase()) || at(draw).eq_ignore_ascii_case("no") { return None; }
        let rgb = at(color).strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok());
        let line = ["solid", "dash", "dot", "dash-dot"].iter().position(|x| at(style).eq_ignore_ascii_case(x));
        Some((at(Some(level)).parse::<f64>().ok()?, String::new(), rgb, line))
    }).collect()
}
fn read_prices(path: &str, symbol: &str) -> Vec<(f64, String, Option<Rgb>, Option<usize>)> {
    let path = path.trim().trim_matches('"');
    if path.is_empty() || std::fs::metadata(path).map_or(true, |m| !m.is_file() || m.len() > 256 * 1024) { return vec![]; }
    std::fs::read_to_string(path).map_or_else(|_| vec![], |t| file_prices(&t, symbol))
}
#[derive(Default)]
pub struct Extras {
    sym: String,
    pub engines: Vec<Engine>,
    pub by: HashMap<u32, usize>,
    step: i32,
    auto: Option<(u32, usize, [u32; 3])>,
    pub own: HashMap<u32, Own>,
    pub bm: HashMap<u32, bm::Run>,
    pub catching: bool,
    merged: Option<(Nanos, (String, [BTreeMap<i64, u32>; 2]))>,
    pub alerts: Vec<(String, String, usize)>,
    pub behind: Option<f32>,
}
impl Extras {
    pub fn prepare(&mut self, ch: &Chart, hub: &Hub, now: Nanos) {
        let t = &hub.tape;
        if self.sym != ch.set.symbol { *self = Extras { sym: ch.set.symbol.clone(), bm: std::mem::take(&mut self.bm), ..Default::default() }; }
        self.own.retain(|k, o| o.made == t.made && ch.studies.iter().any(|s| s.set.id == *k));
        let unit = if ch.set.vol_unit > 0.0 { ch.set.vol_unit } else { 1.0 };
        let mut needs = vec![];
        self.by = ch.studies.iter().filter(|s| !s.set.hide).filter_map(|s| Some((s.set.id, share(&mut needs, need(is(&s.def.id)?, &s.ins(), unit)?)))).collect();
        self.behind = None;
        if needs.is_empty() { return self.engines.clear(); }
        if hub.bids.is_empty() && hub.asks.is_empty() { return; }
        let st = hub.step();
        self.step = if self.step == 0 || self.auto.is_some_and(|a| a.0 != t.made) { st } else { self.step.min(st) };
        let n = t.deals.len();
        if self.auto.is_none_or(|a| a.0 != t.made || a.1 < 3000 && n > a.1 * 8 + 100) {
            let mut q: Vec<u32> = hub.bids.values().rev().take(200).chain(hub.asks.values().take(200)).copied().collect();
            let k = (q.len() * 9 / 10).min(q.len().max(1) - 1);
            let (a, b) = classes(t);
            self.auto = Some((t.made, n, [a, b, if q.is_empty() { u32::MAX } else { *q.select_nth_unstable(k).1 }]));
        }
        let [small, large, mark] = self.auto.unwrap().2;
        let first = t.first().unwrap_or(now);
        let mut old = std::mem::take(&mut self.engines);
        for n in needs {
            let ((bounce, band), size) = (n.hold.unwrap_or((4, 1)), n.size.unwrap_or_default());
            let small = if size.0 > 0 { size.0 } else { small };
            let large = if size.1 > 0 { size.1 } else { large }.max(small);
            let set = Setup { step: self.step, near: n.near.unwrap_or(20), bounce, band, small, large, mark, stay: n.stay };
            let e = old.iter().position(|e| e.sig.set == set && !e.sig.stale(t)).map(|k| old.swap_remove(k));
            self.engines.push(e.unwrap_or_else(|| Engine { sig: Signals::new(set, first, t), sums: vec![] }));
        }
        for e in &mut self.engines {
            if !e.sig.run(t, now, Duration::from_millis(3)) {
                let at = e.sig.slots.back().map_or(first, |s| s.n * 250_000_000);
                self.behind = Some(((at - first) as f64 / (now - first).max(1) as f64) as f32);
            }
        }
    }
    pub fn run_engines(&mut self, ch: &Chart, hub: &Hub, hubs: &HashMap<String, Hub>) -> Option<(String, Made)> {
        let both = self.multibook(ch, hub, hubs).map(|m| (m.0, Made::Book(m.1)));
        self.catching = false;
        let mine = || ch.studies.iter().filter(|s| !s.set.hide && !ch.set.hide_studies).filter_map(|s| Some((s, is(&s.def.id)?.strip_prefix("bm_").filter(|k| !of_two(k))?)));
        let flows: Vec<(u32, String)> = mine().filter_map(|(s, k)| Some((s.set.id, format!("{} {}", k.strip_prefix("of_")?, engine_settings(s, &hub.sym, k).replace(';', " "))))).collect();
        let mut want: Vec<(u32, &str, String)> = mine().filter(|(_, k)| !k.starts_with("of_")).map(|(s, k)| (s.set.id, k, engine_settings(s, &hub.sym, k))).collect();
        if let Some(first) = flows.first() { want.push((first.0, "of", flows.iter().map(|t| t.1.as_str()).collect::<Vec<_>>().join("|"))); }
        self.bm.retain(|id, _| want.iter().any(|w| w.0 == *id));
        if want.is_empty() { return both; }
        hub.bm_want.set(true);
        if hub.bm.is_none() { return both; }
        let mut book = None;
        for (id, key, settings) in want {
            let spec = bm::spec(hub, key, &settings);
            if self.bm.get(&id).is_none_or(|r| r.spec != spec || r.stale(hub)) {
                match bm::Run::new(key, &settings, hub) { Some(r) => { self.bm.insert(id, r); } None => { self.bm.remove(&id); } }
            }
            let Some(r) = self.bm.get_mut(&id) else { continue };
            r.run(hub);
            self.catching |= r.behind;
            for (_, text) in r.said.drain(..) { self.alerts.push((key.replace('_', " "), text, 0)); }
            if key != "of" { continue; }
            let kind = |k: &str| settings.split('|').any(|one| one.starts_with(k));
            let changes = std::mem::take(&mut r.changes);
            if kind("bysize") || hub.singles.is_empty() { continue; }
            let (mid, invert) = ((2.0 * r.mid) as i64, kind("invert"));
            let shown = changes.into_iter().map(|(ts, bid, p, q)| (ts, bid, if invert && p < 0 { mid + p } else { p }, q)).collect();
            book = Some((format!("{spec}|{}", r.born), Made::Changes(shown)));
        }
        book.or(both)
    }
    fn multibook(&mut self, ch: &Chart, hub: &Hub, hubs: &HashMap<String, Hub>) -> Option<(String, [BTreeMap<i64, u32>; 2])> {
        let s = ch.studies.iter().find(|s| !s.set.hide && !ch.set.hide_studies && is(&s.def.id) == Some("bm_multibook"))?;
        let others: Vec<(&String, &Hub)> = partners("bm_multibook", &s.ins(), &hub.sym).iter().filter_map(|p| hubs.get_key_value(p)).filter(|(_, h)| !h.bids.is_empty()).collect();
        if others.is_empty() { return None; }
        let set = engine_settings(s, &hub.sym, "multibook");
        let given = set.split(';').find_map(|w| w.trim().strip_prefix("multiplier=")?.trim().parse::<f64>().ok()).filter(|m| *m > 0.0);
        let micro = |x: &str| x.starts_with('M');
        let now = hub.clock();
        let name = format!("multibook|{set}|{}", others.iter().map(|o| o.0.as_str()).collect::<Vec<_>>().join(" "));
        if self.merged.as_ref().is_none_or(|m| m.1 .0 != name || now - m.0 >= 250_000_000) {
            let mut book = indicators::heat::multibook::Multibook::new(hub.tick, 1.0);
            for (k, (sym, h)) in std::iter::once((&hub.sym, hub)).chain(others).enumerate() {
                let relative = if k == 0 { 1.0 } else { given.unwrap_or(match (micro(&hub.sym), micro(sym)) { (false, true) => 10.0, (true, false) => 0.1, _ => 1.0 }) };
                book.add_source(h.tick, relative);
                for (bid, side) in [(true, &h.bids), (false, &h.asks)] { for (p, q) in side { book.seed(k, bid, *p as i32, (*q).min(i32::MAX as u32) as i32); } }
            }
            if book.rebuild().is_ok() {
                let side = |bid| book.visible(bid).iter().map(|(p, q)| (*p as i64, book.shown_size(*q).max(0) as u32)).filter(|x| x.1 > 0).collect();
                self.merged = Some((now, (name, [side(true), side(false)])));
            }
        }
        self.merged.as_ref().map(|m| m.1.clone())
    }
    pub fn draw(&mut self, cx: &mut Cx, pass: usize) {
        let ch = cx.ch;
        for st in ch.studies.iter().filter(|s| !s.set.hide) {
            let Some(name) = is(&st.def.id) else {
                if crate::opt::text(&st.def.id).is_some() { crate::opt::on_heat(cx, &st.def.id, &st.ins(), &st.out.gex.show, pass); }
                continue;
            };
            let (i, id) = (st.ins(), st.set.id);
            let own = self.own.entry(id).or_insert_with(|| Own { made: cx.hub.tape.made, ..Default::default() });
            let e = self.by.get(&id).and_then(|k| self.engines.get_mut(*k));
            let out = &mut self.alerts;
            match (name, pass, e) {
                ("absorption", 1, Some(e)) => absorption(cx, &i, e, own, out),
                ("sweeps", 1, Some(e)) => sweeps(cx, &i, e, own, out),
                ("large_lots", 1, Some(e)) => large_lots(cx, &i, e, own, out),
                ("large_lots", 2, Some(e)) if i.v(5) >= 1.0 => crate::gauge::lots(cx, &i, e, own),
                ("stop_runs", 0, Some(e)) => stop_runs(cx, &i, e, own, out),
                ("stops_icebergs", 1, Some(e)) => stops_icebergs(cx, &i, e, own, out),
                ("liquidity_marks", 1, Some(e)) => moves(cx, &i, e, own, out),
                ("liquidity_levels", 0, _) => resting(cx, &i, own),
                ("flow_map", 0 | 1, Some(e)) => flow_map(cx, &i, e, own, out, pass),
                ("zones", 0, Some(e)) => zone_areas(cx, &i, e, own, out),
                ("profile", 0, _) => profile(cx, &i, own, id),
                ("vwap", 0, Some(e)) => vwap(cx, &i, e, own, id),
                ("ema_zones", 0 | 1, Some(e)) => ema_zones(cx, &i, e, own, out, pass),
                ("trend_channel", 0 | 1, Some(e)) => trend_channel(cx, &i, e, own, out, pass),
                ("bars", 0, _) => bars(cx, &i, own, out),
                (k, 2, _) if k.starts_with("bm_of_") && cx.hub.singles.is_empty() => { cx.panel(0, cx.px(330.0), 0, "Filter 2: no single orders yet (Rithmic sends them)"); }
                ("bm_of_bysize", 2, _) => { if let Some(r) = self.bm.values().find(|r| r.spec.contains("|of|")) { by_size(cx, &i, r); } }
                (k, 1, _) if k.starts_with("bm_") => { if let Some(r) = self.bm.get(&id) { engine_marks(cx, &i, r); } }
                ("prices", 0, _) => prices(cx, &i, own, out),
                ("divergence", 1, Some(e)) => divergence(cx, &i, e, own, out),
                ("signals", 1, Some(e)) => crate::gauge::signals(cx, &i, e, own, out),
                ("signals", 2, Some(_)) if i.yes(82) => crate::gauge::record(cx, &i, own),
                ("exchanges", 0, _) => exchanges(cx, &i, own),
                ("bm_multi", 2, _) => arb_monitor(cx, &i),
                ("bm_overlay", 1, _) => overlay(cx, &i),
                ("bm_dom", 2, _) => { if let Some(r) = self.bm.get(&id) { ladder(cx, &i, r); } }
                ("arbitrage", 2, _) => crate::gauge::arbitrage(cx, &i),
                ("liquidations", 1, _) => liquidations(cx, &i, own, out),
                ("liquidations", 2, _) if i.yes(92) => crate::gauge::liquidated(cx, &i),
                ("pulse", 2, Some(e)) => crate::gauge::pulse(cx, &i, e),
                ("pl", 2, _) => crate::gauge::profit(cx, &i),
                ("trade", 2, _) => crate::gauge::execution(cx, &i, id),
                ("correlation", 0, _) if i.yes(87) => crate::gauge::partner(cx, &i, own),
                _ => {}
            }
        }
    }
}

fn line_end(mode: usize, own: &mut Own, s: &Sums, t: Nanos, px: i32, below: bool) -> Option<Option<Nanos>> {
    match mode { 0 => None, 1 => Some(through(&mut own.broken, s, t, px, below)), _ => Some(None) }
}
fn from<T>(v: &VecDeque<T>, left: Nanos, lines: bool, t: impl Fn(&T) -> Nanos) -> impl Iterator<Item = &T> {
    let k = v.partition_point(|x| t(x) < left);
    v.range(if lines { k.saturating_sub(20_000) } else { k }..)
}

fn absorption(cx: &mut Cx, i: &In, e: &mut Engine, own: &mut Own, out: &mut Vec<(String, String, usize)>) {
    let (v, step, line) = (cx.v, e.sig.set.step, i.pick(24));
    let k = e.sum(v.stretch(2.0));
    let (sig, s) = (&e.sig, &e.sums[k]);
    let fits = |x: &&Stand| match i.pick(22) { 1 => x.bid, 2 => !x.bid, _ => true };
    let min = own.least(0, i.v(20) / cx.unit(), i.v(21), e.hours(), &mut sig.stands.iter().filter(fits).map(|x| x.vol));
    let look = [i.raw(2), i.raw(1)];
    let band = sig.set.band * step;
    let list = from(&sig.stands, v.left, line > 0, |x| x.seen).filter(fits).filter(|x| x.vol as f64 >= min && x.from <= v.right);
    let mut m: Vec<Mark> = list.map(|x| Mark {
        t: x.ts, p: x.px as f64, q: x.vol as f64, look: look[x.bid as usize].clone(), shape: Shape::Ring, text: bigv(x.vol as f64),
        end: line_end(line, own, s, x.seen, if x.bid { x.px - band } else { x.px + band }, x.bid),
    }).collect();
    if i.yes(3) {
        for x in sig.tests().iter().flatten().filter(fits).filter(|x| x.vol as f64 >= min * 0.5 && v.now - x.ts < 60 * SEC) {
            m.push(Mark { t: x.ts, p: x.px as f64, q: x.vol as f64, look: Sub { color: lerp(look[x.bid as usize].color, 0xffffff, 0.6), width: 1.0, ..look[0].clone() }, shape: Shape::Ring, text: format!("{}?", bigv(x.vol as f64)), end: None });
        }
    }
    marks(cx, m, i.v(25), i.yes(23));
    let new = sig.stands.iter().rev().take(50).filter(fits).find(|x| x.vol as f64 >= min).map(|x| (x.seen, format!("{} held {} at {}", if x.bid { "Buyers" } else { "Sellers" }, bigv(x.vol as f64), cx.price(x.px as f64))));
    own.tell(i, v.now, new, out);
}

fn sweeps(cx: &mut Cx, i: &In, e: &mut Engine, own: &mut Own, out: &mut Vec<(String, String, usize)>) {
    let (v, sig) = (cx.v, &e.sig);
    let fits = |h: &&af_chart::heatmap::signals::Hit| h.levels as f64 >= i.v(4) && match i.pick(22) { 1 => h.buy, 2 => !h.buy, _ => true };
    let min = own.least(0, i.v(20) / cx.unit(), i.v(21), e.hours(), &mut sig.hits.iter().filter(fits).map(|h| h.vol));
    let look = [i.raw(2), i.raw(1)];
    let mut list: Vec<_> = from(&sig.hits, v.left, false, |h| h.ts).take_while(|h| h.ts <= v.right).filter(fits).filter(|h| h.vol as f64 >= min).collect();
    list.sort_by_key(|h| std::cmp::Reverse(h.vol));
    for (k, h) in list.iter().take(500).enumerate() {
        let b = &look[h.buy as usize];
        if b.style == 5 { continue; }
        let (x, y0, y1, s) = (v.x(h.ts), v.y(h.first as f64), v.y(h.last as f64), v.s);
        let (w, d) = ((b.width as f32 * s).max(1.0), if h.buy { -1.0 } else { 1.0 });
        cx.gl.line(x, y0, x, y1, w + 2.0 * s, 0x0b1118, 0.7);
        cx.gl.line(x, y0, x, y1, w, b.color, 0.95);
        let a = (w * 1.8).max(4.0 * s);
        cx.gl.poly(&[(x - a, y1), (x + a, y1), (x, y1 + a * 1.5 * d)], b.color, 1.0);
        if i.yes(23) && k < 40 { cx.tag(x as i32, (y1 + d * (a * 1.5 + 10.0 * s)) as i32, &format!("{}  {} lv", bigv(h.vol as f64), h.levels), lerp(b.color, 0xffffff, 0.45), Align::Center); }
    }
    let new = sig.hits.iter().rev().take(200).filter(fits).find(|h| h.vol as f64 >= min).map(|h| (h.ts, format!("{} {} through {} levels to {}", if h.buy { "Bought" } else { "Sold" }, bigv(h.vol as f64), h.levels, cx.price(h.last as f64))));
    own.tell(i, v.now, new, out);
}

pub fn large(cx: &Cx, i: &In, e: &Engine, own: &mut Own) -> f64 {
    let side = i.pick(22);
    own.least(0, i.v(20) / cx.unit(), i.v(21), e.hours(), &mut e.sig.hits.iter().filter(|h| side == 0 || h.buy == (side == 1)).map(|h| h.vol))
}
fn large_lots(cx: &mut Cx, i: &In, e: &mut Engine, own: &mut Own, out: &mut Vec<(String, String, usize)>) {
    let (v, line, side) = (cx.v, i.pick(24), i.pick(22));
    let min = large(cx, i, e, own);
    let k = e.sum(v.stretch(2.0));
    let (sig, s) = (&e.sig, &e.sums[k]);
    let look = [i.raw(2), i.raw(1)];
    let fits = |h: &&af_chart::heatmap::signals::Hit| h.vol as f64 >= min && (side == 0 || h.buy == (side == 1));
    let m = from(&sig.hits, v.left, line > 0, |h| h.ts).take_while(|h| h.ts <= v.right).filter(fits).map(|h| Mark {
        t: h.ts, p: (h.first + h.last) as f64 / 2.0, q: h.vol as f64, look: look[h.buy as usize].clone(), shape: Shape::Diamond, text: bigv(h.vol as f64),
        end: line_end(line, own, s, h.ts, h.last, h.buy),
    }).collect();
    marks(cx, m, i.v(25), i.yes(23));
    let new = sig.hits.iter().rev().take(200).find(fits).map(|h| (h.ts, format!("{} {} at {}", if h.buy { "Bought" } else { "Sold" }, bigv(h.vol as f64), cx.price(h.last as f64))));
    own.tell(i, v.now, new, out);
}

fn stop_runs(cx: &mut Cx, i: &In, e: &mut Engine, own: &mut Own, out: &mut Vec<(String, String, usize)>) {
    let (v, sig, step) = (cx.v, &e.sig, e.sig.set.step);
    let fits = |r: &&af_chart::heatmap::signals::Run| r.hits as f64 >= i.v(6) && (r.last - r.first).abs() as f64 >= i.v(4) * step as f64 && match i.pick(22) { 1 => r.buy, 2 => !r.buy, _ => true };
    let min = own.least(0, i.v(20) / cx.unit(), i.v(21), e.hours(), &mut sig.runs.iter().filter(fits).map(|r| r.vol));
    let look = [i.raw(2), i.raw(1)];
    let alpha = 1.0 - i.v(26).clamp(0.0, 95.0) as f32 / 100.0;
    let stops = |r: &af_chart::heatmap::signals::Run| { let d = &cx.hub.tape.dark; let k = d.partition_point(|x| x.ts < r.from); d.range(k..).take_while(|x| x.ts <= r.ts).filter(|x| x.kind == Kind::Stop && x.buy == r.buy).map(|x| x.qty as u64).sum::<u64>() };
    let list: Vec<_> = from(&sig.runs, v.left, false, |r| r.ts).take_while(|r| r.from <= v.right).filter(fits).filter(|r| r.vol as f64 >= min).map(|r| (*r, stops(r))).collect();
    for (r, q) in &list {
        let (b, s) = (&look[r.buy as usize], v.s);
        if b.style == 5 { continue; }
        let (x0, x1, y0, y1) = (v.x(r.from), v.x(r.ts).max(v.x(r.from) + 3.0 * s), v.y(r.first as f64), v.y(r.last as f64));
        let w = (7.0 * s).max((x1 - x0) * 0.12);
        cx.gl.poly(&[(x0, y0), (x1 - w, y1), (x1 + w, y1), (x0 + 1.0, y0)], b.color, alpha);
        cx.gl.line(x0, y0, x1, y1, (b.width as f32 * s).max(1.0), b.color, 0.95);
        if i.yes(23) {
            let t = format!("{}  {} lv{}", bigv(r.vol as f64), (r.last - r.first).abs() / step, if *q > 0 { format!("  stops {}", bigv(*q as f64)) } else { String::new() });
            cx.tag(x1 as i32, (y1 + if r.buy { -11.0 } else { 11.0 } * s) as i32, &t, lerp(b.color, 0xffffff, 0.4), Align::Center);
        }
    }
    let new = sig.runs.iter().rev().take(50).filter(fits).find(|r| r.vol as f64 >= min).map(|r| (r.ts, format!("{} orders in a row {} from {} to {}", r.hits, if r.buy { "up" } else { "down" }, cx.price(r.first as f64), cx.price(r.last as f64))));
    own.tell(i, v.now, new, out);
}

fn stops_icebergs(cx: &mut Cx, i: &In, e: &mut Engine, own: &mut Own, out: &mut Vec<(String, String, usize)>) {
    let (v, line, gap, hours) = (cx.v, i.pick(24), (i.v(9).max(0.0) * 1e6) as Nanos, e.hours());
    let k = e.sum(v.stretch(2.0));
    let (sig, s, tape) = (&e.sig, &e.sums[k], &cx.hub.tape);
    let unit = cx.unit();
    let all = |k: usize| join(hidden(tape, sig, k, i.pick(8), 0, i64::MAX).iter(), gap);
    let min = [(0, 1, 20), (1, 2, 10)].map(|(slot, what, no)| own.least(slot, i.v(no) / unit, i.v(21), hours, &mut { if i.v(no) > 0.0 || own.least[slot].is_some_and(|l| l.0.elapsed().as_millis() < 2000) { vec![] } else { all(what) } }.into_iter().map(|d| d.0.qty)));
    let t0 = if line > 0 { v.left - 3 * 3600 * SEC } else { v.left };
    let list = join(hidden(tape, sig, i.pick(7), i.pick(8), t0, v.right).iter(), gap);
    let fits = |d: &Dark| d.qty as f64 >= min[(d.kind == Kind::Iceberg) as usize];
    let m: Vec<Mark> = list.iter().filter(|d| fits(&d.0)).map(|(d, p)| {
        let ice = d.kind == Kind::Iceberg;
        Mark {
            t: d.ts, p: *p, q: d.qty as f64, look: i.raw(match (ice, d.buy) { (false, true) => 1, (false, false) => 2, (true, true) => 3, _ => 4 }),
            shape: if ice { Shape::Block } else if d.buy { Shape::Up } else { Shape::Down }, text: bigv(d.qty as f64),
            end: line_end(line, own, s, d.ts, d.px, d.buy),
        }
    }).collect();
    let new = list.iter().rev().take(100).find(|d| fits(&d.0)).map(|(d, p)| (d.ts, format!("{} {} at {}", match (d.kind, d.buy) { (Kind::Iceberg, true) => "Iceberg of a buyer", (Kind::Iceberg, _) => "Iceberg of a seller", (_, true) => "Stop orders bought", _ => "Stop orders sold" }, bigv(d.qty as f64), cx.price(*p))));
    marks(cx, m, i.v(25), i.yes(23));
    own.tell(i, v.now, new, out);
}

fn moves(cx: &mut Cx, i: &In, e: &mut Engine, own: &mut Own, out: &mut Vec<(String, String, usize)>) {
    let (v, sig, what) = (cx.v, &e.sig, i.pick(34));
    let fits = |m: &&af_chart::heatmap::signals::Move| what == 0 || m.added == (what == 1);
    let min = own.least(0, i.v(20) / cx.unit(), i.v(21), e.hours(), &mut sig.moves.iter().filter(fits).map(|m| m.qty));
    let look = [i.raw(3), i.raw(4), i.raw(1), i.raw(2)];
    let m = from(&sig.moves, v.left, false, |m| m.ts).take_while(|m| m.ts <= v.right).filter(fits).filter(|m| m.qty as f64 >= min).map(|m| Mark {
        t: m.ts, p: m.px as f64, q: m.qty as f64, look: look[m.added as usize * 2 + m.ask as usize].clone(), shape: if m.added { Shape::Plus } else { Shape::Cross }, text: format!("{}{}", if m.added { "+" } else { "-" }, bigv(m.qty as f64)), end: None,
    }).collect();
    marks(cx, m, i.v(25), i.yes(23));
    let new = sig.moves.iter().rev().take(200).filter(fits).find(|m| m.qty as f64 >= min).map(|m| (m.ts, format!("{} {} the {} at {}", bigv(m.qty as f64), if m.added { "added to" } else { "pulled from" }, if m.ask { "asks" } else { "bids" }, cx.price(m.px as f64))));
    own.tell(i, v.now, new, out);
}

pub fn age(t: Nanos) -> String {
    let s = t as f64 / 1e9;
    if s < 60.0 { format!("{s:.0} s") } else if s < 3600.0 { format!("{:.0} m", s / 60.0) } else { format!("{:.1} h", s / 3600.0) }
}
fn resting(cx: &mut Cx, i: &In, own: &mut Own) {
    let v = cx.v;
    if own.due(300) {
        let mid = cx.hub.bid().zip(cx.hub.ask()).map_or(v.mid, |(b, a)| (b.0 + a.0) as f64 / 2.0);
        let (far, min) = (mid.abs() * i.v(36).max(0.0) / 100.0, i.v(20) / cx.unit());
        own.levels.clear();
        for (ask, book) in [(false, &cx.hub.bids), (true, &cx.hub.asks)] {
            let mut q: Vec<(u32, i32)> = book.iter().filter(|(p, q)| (**p as f64 - mid).abs() <= far && **q as f64 >= min).map(|(p, q)| (*q, *p as i32)).collect();
            q.sort_unstable_by(|a, b| b.cmp(a));
            own.levels.extend(q.iter().take(i.v(35).clamp(0.0, 50.0) as usize).map(|(q, p)| (*p, *q, ask, since(cx.grid, *p, *q))));
        }
        own.levels.sort_by_key(|l| std::cmp::Reverse(l.0));
    }
    let (lo, hi) = (v.mid - v.r.h as f64 / 2.0 / v.ppt, v.mid + v.r.h as f64 / 2.0 / v.ppt);
    let under = own.levels.iter().filter(|l| (l.0 as f64) < lo).count() as i32;
    let (mut above, mut below, row) = (0, 0, cx.px(18.0));
    let wide = if i.yes(38) && own.levels.iter().any(|l| !(lo..=hi).contains(&(l.0 as f64))) { cx.px(168.0) } else { cx.px(6.0) };
    for (p, q, ask, t) in &own.levels {
        let (b, p) = (i.raw(1 + *ask as u32), *p as f64);
        if b.style == 5 { continue; }
        let mut s = format!("{}  {}", cx.price(p), bigv(*q as f64));
        if let (true, Some(t)) = (i.yes(37), t) { s += &format!("  {}", age(v.now - t)); }
        if (lo..=hi).contains(&p) {
            cx.level(t.map_or(v.r.x as f32, |t| v.x(t)), v.r.r() as f32, p, &b, 0.8);
            cx.tag(cx.free(v.y(p)).max(v.r.x + wide), v.y(p) as i32, &s, b.color, Align::Left);
        } else if i.yes(38) {
            let y = if p > hi { above += 1; v.r.y + cx.corner[0] + above * row } else { below += 1; v.r.b() - cx.px(24.0) - (under - below) * row };
            cx.tag(v.r.x + cx.px(6.0), y, &format!("{} {s}", if p > hi { "\u{25B2}" } else { "\u{25BC}" }), b.color, Align::Left);
        }
    }
    cx.corner[0] += above * row;
}

fn flow_map(cx: &mut Cx, i: &In, e: &Engine, own: &mut Own, out: &mut Vec<(String, String, usize)>, pass: usize) {
    let (v, set) = (cx.v, i.v(20) / cx.unit());
    let Some(fm) = e.sig.firm.as_ref() else { return };
    let min = own.least(0, set, i.v(21), e.hours(), &mut fm.v.iter().map(|x| x.qty));
    if own.due(250) {
        let (span, k) = (v.right - v.left, fm.v.partition_point(|x| x.seen <= v.right + (v.right - v.left)));
        own.flow = fm.v.iter().take(k).filter(|x| x.to >= v.left - span && x.qty as f64 >= min).cloned().collect();
    }
    let flow = std::mem::take(&mut own.flow);
    let large = |x: &&Firm| x.qty as f64 >= min;
    if pass == 0 {
        let veil = match i.pick(27) { 1 => 0.6, 2 => 1.0, _ => 0.0 };
        if veil > 0.0 { cx.gl.area(v.r.x as f32, v.r.y as f32, v.r.w as f32, v.r.h as f32, cx.back, veil); }
        if i.yes(97) { stay(cx, i, &flow, min); }
        own.flow = flow;
        return;
    }
    let least = own.least(1, set, i.v(21), e.hours(), &mut fm.v.iter().flat_map(|x| &x.adds).map(|a| a.1));
    let look = [3, 4, 5, 6].map(|n| i.raw(n));
    let stay = (i.v(31).clamp(0.5, 3600.0) * 1e9) as Nanos;
    let seen = |t: Nanos| t >= v.left && t <= v.right;
    let mut m: Vec<Mark> = vec![];
    for x in &flow {
        for (t, q) in x.adds.iter().copied().filter(|a| i.yes(98) && a.1 as f64 >= least && seen(a.0)) {
            m.push(Mark { t, p: x.px as f64, q: q as f64, look: look[x.ask as usize].clone(), shape: Shape::Plus, text: format!("+{}", bigv(q as f64)), end: None });
        }
        for (t, q) in x.hits.iter().copied().filter(|h| i.yes(99) && large(&x) && seen(h.0)) {
            m.push(Mark { t, p: x.px as f64, q: q as f64, look: look[2 + x.ask as usize].clone(), shape: Shape::Ring, text: bigv(q as f64), end: None });
        }
    }
    if i.pick(27) == 3 {
        let rest = own.least(2, set, i.v(21), e.hours(), &mut fm.rest.iter().map(|r| r.3));
        let a = fm.rest.partition_point(|r| r.0 < v.left);
        let b = i.raw(7);
        m.extend(fm.rest.range(a..).take_while(|r| r.0 <= v.right).filter(|r| r.3 as f64 >= rest).map(|r| Mark { t: r.0, p: r.1 as f64, q: r.3 as f64, look: b.clone(), shape: Shape::Cross, text: bigv(r.3 as f64), end: None }));
    }
    marks(cx, m, i.v(25), i.yes(23));
    let mut new: Option<(Nanos, usize, u32, &Firm)> = None;
    let mut tell = |t: Nanos, what: usize, q: u32, x| if new.is_none_or(|n| n.0 < t) { new = Some((t, what, q, x)); };
    for x in fm.v.iter().rev().take(300) {
        if i.yes(97) && large(&x) { tell(x.seen, 0, x.qty, x); }
        for (t, q) in x.adds.iter().copied().filter(|a| i.yes(98) && a.1 as f64 >= least) { tell(t + stay, 1, q, x); }
        for (t, q) in x.hits.iter().copied().filter(|_| i.yes(99) && large(&x)) { tell(t, 2, q, x); }
    }
    let new = new.map(|(t, what, q, x)| (t, format!("{} {} {} at {}", bigv(q as f64), ["stay on the", "added to the", "traded against the"][what], if x.ask { "asks" } else { "bids" }, cx.price(x.px as f64))));
    own.tell(i, v.now, new, out);
    own.flow = flow;
}
fn stay(cx: &mut Cx, i: &In, flow: &[Firm], min: f64) {
    let v = cx.v;
    let (look, h) = ([i.raw(1), i.raw(2)], ((v.step as f64 * v.ppt) as f32).max(3.0 * v.s));
    let mut list: Vec<&Firm> = flow.iter().filter(|x| x.qty as f64 >= min && x.from <= v.right && x.to >= v.left).collect();
    list.sort_by_key(|x| std::cmp::Reverse(x.qty));
    let most = list.first().map_or(1, |x| x.qty).max(1) as f32;
    for (n, x) in list.iter().take(400).enumerate() {
        let (c, y, stands) = (look[x.ask as usize].color, v.y(x.px as f64), x.to == i64::MAX);
        if y < v.r.y as f32 - h || y > v.r.b() as f32 + h { continue; }
        let (l, r) = (v.r.x as f32, v.r.r() as f32);
        let (x0, x1, x2) = (v.x(x.from).clamp(l, r), v.x(x.seen).clamp(l, r), if stands { r } else { v.x(x.to).clamp(l, r) });
        let a = (1.0 - i.v(26).clamp(0.0, 97.0) as f32 / 100.0) * (0.4 + 0.6 * (x.qty as f32 / most).sqrt());
        cx.gl.area(x0, y - h / 2.0, (x1.min(x2) - x0).max(0.0), h, c, a * 0.3);
        cx.gl.area(x1, y - h / 2.0, (x2 - x1).max(0.0), h, c, a);
        if i.yes(23) && stands && n < 40 {
            let sum = |q: &[(Nanos, u32)]| q.iter().map(|q| q.1 as f64).sum::<f64>();
            let (add, hit) = (sum(&x.adds), sum(&x.hits));
            let t = format!("{}{}{}", bigv(x.qty as f64), if add > 0.0 { format!("  +{}", bigv(add)) } else { String::new() }, if hit > 0.0 { format!("  traded {}", bigv(hit)) } else { String::new() });
            cx.tag(v.x(v.now).min(r) as i32 - cx.px(4.0), y as i32, &t, lerp(c, 0xffffff, 0.4), Align::Right);
        }
    }
}

fn zone_areas(cx: &mut Cx, i: &In, e: &mut Engine, own: &mut Own, out: &mut Vec<(String, String, usize)>) {
    let (v, step, what) = (cx.v, e.sig.set.step, i.pick(39));
    let sig = &e.sig;
    let (tape, ts) = (&cx.hub.tape, |t: Option<Nanos>| t.unwrap_or(0) as u64);
    let stamp = [what as u64, i.v(41).to_bits(), i.v(42).to_bits(), i.v(21).to_bits(), (e.hours() * 20.0) as u64, ts(sig.stands.back().map(|x| x.seen)), ts(sig.hits.back().map(|h| h.ts)), ts(tape.dark.back().map(|d| d.ts)), ts(sig.ices.back().map(|d| d.ts)), tape.made as u64];
    if own.due(1000) && own.zstamp.replace(stamp) != Some(stamp) {
        let mut ev: Vec<(Nanos, i32, u64, bool)> = vec![];
        if what == 0 || what == 3 { ev.extend(join(hidden(&cx.hub.tape, sig, 0, 0, 0, i64::MAX).iter(), 250_000_000).iter().map(|(d, _)| (d.ts, d.px, d.qty as u64, d.buy))); }
        let part = |mut q: Vec<u32>, k: usize| if q.is_empty() { 0 } else { let k = (q.len() * k / 100).min(q.len() - 1); *q.select_nth_unstable(k).1 };
        if what == 1 || what == 3 { let m = part(sig.stands.iter().map(|x| x.vol).collect(), 70); ev.extend(sig.stands.iter().filter(|x| x.vol >= m).map(|x| (x.seen, x.px, x.vol as u64, x.bid))); }
        if what >= 2 { ev.extend(sig.hits.iter().filter(|h| h.vol >= sig.set.large).map(|h| (h.ts, h.last, h.vol as u64, h.buy))); }
        ev.sort_by_key(|x| x.0);
        let mut z = zones(&ev, (i.v(41).max(1.0) * step as f64) as i32);
        z.retain(|z| z.n as f64 >= i.v(42));
        z.sort_by_key(|z| std::cmp::Reverse(z.vol));
        own.zones.clear();
        for q in z {
            if own.zones.len() as f64 > i.v(21).max(0.0) * e.hours() { break; }
            if !own.zones.iter().any(|o| o.buy == q.buy && o.hi.min(q.hi) - o.lo.max(q.lo) >= (q.hi - q.lo) / 2 && (o.from - q.last).max(q.from - o.last) < 1800 * SEC) { own.zones.push(q); }
        }
    }
    let k = e.sum(v.stretch(2.0));
    let s = &e.sums[k];
    let alpha = 1.0 - i.v(26).clamp(0.0, 97.0) as f32 / 100.0;
    let far = (i.v(43).max(0.0) * step as f64) as i32;
    let last = cx.hub.last.as_ref().map_or(0, |l| l.px as i32);
    let mut back = None;
    for z in own.zones.clone() {
        let b = i.raw(if z.buy { 1 } else { 2 });
        if b.style == 5 { continue; }
        let end = through(&mut own.broken, s, z.last, if z.buy { z.lo - far } else { z.hi + far }, z.buy);
        if end.is_some() && !i.yes(44) { continue; }
        if end.is_none() && (z.lo..=z.hi).contains(&last) && v.now - z.last > 30 * SEC { back = Some((v.now, format!("The price is back in the zone {} to {}", cx.price(z.lo as f64), cx.price(z.hi as f64)))); }
        let (x0, x1) = (v.x(z.from).max(v.r.x as f32), end.map_or(v.r.r() as f32, |t| v.x(t)).min(v.r.r() as f32));
        let (y0, y1) = (v.y(z.hi as f64 + step as f64 / 2.0), v.y(z.lo as f64 - step as f64 / 2.0));
        if x1 <= x0 || y1 < v.r.y as f32 || y0 > v.r.b() as f32 { continue; }
        let a = if end.is_some() { alpha * 0.45 } else { alpha };
        cx.gl.area(x0, y0, x1 - x0, y1 - y0, b.color, a);
        for y in [y0, y1] { cx.gl.area(x0, y, x1 - x0, 1.0, b.color, if end.is_some() { 0.4 } else { 0.9 }); }
        if i.yes(23) && end.is_none() { cx.tag(v.x(v.now).min(x1) as i32 - cx.px(4.0), (y0 + y1) as i32 / 2, &format!("{} in {} {}", bigv(z.vol as f64), z.n, if z.buy { "buys" } else { "sells" }), lerp(b.color, 0xffffff, 0.4), Align::Right); }
    }
    if own.said.is_none_or(|t| v.now - t > 60 * SEC) || back.is_none() { own.tell(i, v.now, back, out); }
}

fn early(cx: &Cx, own: &mut Own, from: Nanos, group: i32) {
    let to = cx.hub.tape.deals.front().map_or(i64::MAX, |d| d.ts);
    if (own.early.0, own.early.1, own.early.2) == (from, to, group) { return; }
    let (s, mut m) = (&cx.ch.s, BTreeMap::<i32, [u64; 2]>::new());
    let (a, b) = (s.bars.partition_point(|b| b.ts < from), s.bars.partition_point(|b| b.ts < to));
    for l in s.levels(a.min(b)..b).iter().flatten() { let r = m.entry(l.px.div_euclid(group)).or_default(); (r[0], r[1]) = (r[0] + l.bid as u64, r[1] + l.ask as u64); }
    own.early = (from, to, group, m);
}
fn profile(cx: &mut Cx, i: &In, own: &mut Own, id: u32) {
    let v = cx.v;
    let from = match i.pick(32) { 0 => v.left, 1 => session(cx.ch).unwrap_or(v.left), 2 => anchor(cx.ch, i).unwrap_or(v.left), _ => v.now - (i.v(56).max(0.1) * 60e9) as i64 };
    let to = if i.pick(32) == 0 { v.right } else { v.now + SEC };
    if own.prof.as_ref().is_none_or(|p| p.group != v.group) { own.prof = Some(Profile::new(v.group)); }
    own.prof.as_mut().unwrap().run(&cx.hub.tape, from, to);
    early(cx, own, from.div_euclid(60 * SEC) * 60 * SEC, v.group);
    if i.pick(32) == 2 { handle(cx, id, from, i.raw(3).color); }
    let (rows, old) = (&own.prof.as_ref().unwrap().rows, &own.early.3);
    let ends = |m: &BTreeMap<i32, [u64; 2]>| m.first_key_value().zip(m.last_key_value()).map(|(a, b)| (*a.0, *b.0));
    let Some((lo, hi)) = [ends(rows), ends(old)].into_iter().flatten().reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).filter(|r| r.1 - r.0 < 200_000) else { return };
    let at = |g: i32| { let (a, b) = (rows.get(&g).copied().unwrap_or_default(), old.get(&g).copied().unwrap_or_default()); [a[0] + b[0], a[1] + b[1]] };
    let w: Vec<f64> = (lo..=hi).map(|g| at(g)).map(|q| (q[0] + q[1]) as f64).collect();
    let mode = i.pick(60);
    let top = if mode == 2 { (lo..=hi).map(|g| at(g)).map(|q| q[0].abs_diff(q[1]) as f64).fold(1.0, f64::max) } else { w.iter().copied().fold(1.0, f64::max) };
    let Some((poc, al, ah)) = value_area(&w, i.v(61).clamp(1.0, 100.0) / 100.0, false) else { return };
    let (width, alpha) = (v.r.w as f64 * i.v(59).clamp(1.0, 100.0) / 100.0, 1.0 - i.v(26).clamp(0.0, 95.0) as f32 / 100.0);
    let (left, sell, buy) = (i.pick(58) == 1, i.raw(1).color, i.raw(2).color);
    let h = (v.group as f64 * v.ppt) as f32;
    let (seen0, seen1) = (((v.mid - v.r.h as f64 / 2.0 / v.ppt) / v.group as f64).floor() as i32, ((v.mid + v.r.h as f64 / 2.0 / v.ppt) / v.group as f64).ceil() as i32);
    for g in lo.max(seen0)..=hi.min(seen1) {
        let q = at(g);
        let y = v.y(g as f64 * v.group as f64 + v.group as f64 - 0.5);
        let k = (g - lo) as usize;
        let a = if (al..=ah).contains(&k) { alpha } else { alpha * 0.6 };
        let mut bar = |from: f64, len: f64, c: Rgb| { let (a0, l) = ((from / top * width) as f32, (len / top * width) as f32); cx.gl.area(if left { v.r.x as f32 + a0 } else { v.r.r() as f32 - a0 - l }, y, l, (h - 1.0).max(1.0), c, a); };
        match mode {
            1 => { bar(0.0, q[0] as f64, sell); bar(q[0] as f64, q[1] as f64, buy); }
            2 => { let d = q[1] as f64 - q[0] as f64; bar(0.0, d.abs(), if d >= 0.0 { buy } else { sell }); }
            _ => bar(0.0, w[k], if k == poc { i.raw(3).color } else { sell }),
        }
    }
    for (k, no, name) in [(poc, 3, "POC"), (ah, 4, "VAH"), (al, 5, "VAL")] {
        let b = i.raw(no);
        if b.style != 0 { continue; }
        let p = (lo + k as i32) as f64 * v.group as f64 + (v.group - 1) as f64 / 2.0;
        let (x0, x1) = if i.yes(62) { (v.r.x as f32, v.r.r() as f32) } else if left { (v.r.x as f32, v.r.x as f32 + width as f32) } else { (v.r.r() as f32 - width as f32, v.r.r() as f32) };
        cx.level(x0, x1, p, &b, 0.95);
        if i.yes(63) && v.y(p) > v.r.y as f32 && v.y(p) < v.r.b() as f32 {
            let t = if no == 3 { format!("{name} {}  {}", cx.price(p), bigv(w[k])) } else { format!("{name} {}", cx.price(p)) };
            let f = cx.num();
            cx.say(if left { v.r.x + width as i32 + cx.px(6.0) } else { v.r.r() - width as i32 - cx.px(110.0) }, v.y(p) as i32 - cx.px(15.0), &t, f, b.color);
        }
    }
}

fn sums(ch: &Chart, t0: Nanos, t1: Nanos) -> impl Iterator<Item = (Nanos, [f64; 3])> + '_ {
    let b = &ch.s.bars;
    let k = b.partition_point(|b| b.ts < t0);
    b[k..].iter().take_while(move |b| b.ts < t1).map(|b| { let (p, q) = ((b.h + b.l + b.c) as f64 / 3.0, b.vol as f64); (b.ts, [q, p * q, p * p * q]) })
}
fn vwap(cx: &mut Cx, i: &In, e: &mut Engine, own: &mut Own, id: u32) {
    let v = cx.v;
    let k = e.sum(v.stretch(2.0));
    let (s, dt) = (&e.sums[k], e.sums[k].dt());
    let first = cx.hub.tape.deals.front().map_or(v.now, |d| d.ts);
    let day = session(cx.ch).unwrap_or(first);
    let from = match i.pick(32) {
        0 => v.left,
        1 => day,
        2 => anchor(cx.ch, i).unwrap_or(first),
        what => {
            let score = |h: i64, l: i64, q: f64, len: f64| match what { 3 => h as f64, 4 => -l as f64, _ => q / len.max(0.25) };
            let bars = cx.ch.s.bars.windows(2).filter(|b| b[0].ts >= day && b[1].ts < first).map(|b| (b[0].ts, score(b[0].h, b[0].l, b[0].vol as f64, (b[1].ts - b[0].ts) as f64 / 1e9)));
            let tape = s.v.iter().filter(|q| q.open != 0 && q.n * dt >= day).map(|q| (q.n * dt, score(q.high as i64, q.low as i64, q.total() as f64, dt as f64 / 1e9)));
            bars.chain(tape).fold((first, f64::MIN), |m, x| if x.1 > m.1 { x } else { m }).0
        }
    };
    if i.pick(32) == 2 { handle(cx, id, from, i.raw(1).color); }
    let key = (from, first, cx.ch.s.bars.len());
    if own.vw.as_ref().is_none_or(|w| w.0 != key) {
        let mut a = [0.0f64; 3];
        own.vw = Some((key, sums(cx.ch, from, first).map(|(t, q)| { for k in 0..3 { a[k] += q[k]; } (t, a) }).collect()));
    }
    let bars = &own.vw.as_ref().unwrap().1;
    let mut pts: Vec<(f32, f64, f64)> = vec![];
    let mut add = |t: Nanos, acc: [f64; 3]| {
        if acc[0] > 0.0 && t >= v.left - 2 * dt && t <= v.right { let m = acc[1] / acc[0]; pts.push((v.x(t), m, (acc[2] / acc[0] - m * m).max(0.0).sqrt())); }
    };
    for (t, a) in bars { add(*t, *a); }
    let done = bars.last().map_or([0.0; 3], |b| b.1);
    let a = s.v.partition_point(|q| (q.n + 1) * dt <= from.max(first));
    let (lo, hi) = (s.v.partition_point(|q| (q.n + 1) * dt < v.left - 2 * dt).max(a), s.v.partition_point(|q| (q.n + 1) * dt <= v.right));
    let base = s.before(a).p;
    for k in lo..hi.max(lo) {
        if s.v[k].open == 0 { continue; }
        let t = s.upto(k).p;
        add((s.v[k].n + 1) * dt, std::array::from_fn(|j| done[j] + t[j] - base[j]));
    }
    let Some(end) = pts.last().copied() else { return };
    for (no, k) in [(4, i.v(49)), (3, i.v(48)), (2, i.v(47)), (1, 0.0)] {
        let b = i.raw(no);
        if b.style != 0 || no > 1 && k <= 0.0 { continue; }
        for d in if no == 1 { vec![0.0] } else { vec![k, -k] } {
            let line: Vec<(f32, f32)> = pts.iter().map(|p| (p.0, v.y(p.1 + p.2 * d))).chain([(v.x(v.now).max(end.0), v.y(end.1 + end.2 * d))]).collect();
            cx.path(&line, &b, 0.95);
            if i.yes(63) { let p = end.1 + end.2 * d; let t = if no == 1 { format!("VWAP {}", cx.price(p)) } else { format!("{d:+.1} SD") }; let f = cx.num(); let w = cx.gl.text_w(&t, f); cx.say((v.x(v.now) as i32).min(v.r.r()) - w - cx.px(6.0), v.y(p) as i32 - cx.px(15.0), &t, f, b.color); }
        }
    }
}

#[derive(Default)]
struct Emas {
    secs: [f64; 3],
    keep: [f64; 3],
    v: VecDeque<(i64, f64, [f64; 3])>,
    up: [Option<bool>; 2],
    turns: Vec<(Nanos, f64, bool, usize)>,
}
impl Emas {
    fn run(&mut self, secs: [f64; 3], slots: &VecDeque<Slot>) {
        if self.secs != secs { *self = Emas { secs, keep: secs.map(|s| (1.0 - 2.0 / (s.max(1.0) + 1.0)).powf(0.25)), ..Default::default() }; }
        let end = slots.len().saturating_sub(1);
        let from = self.v.back().map_or(0, |b| slots.partition_point(|q| q.n <= b.0)).min(end);
        for q in slots.range(from..end).filter(|q| q.open != 0) {
            let c = q.close as f64;
            let e: [f64; 3] = self.at(q.n - 1).map_or([c; 3], |e| std::array::from_fn(|k| c + (e[k] - c) * self.keep[k]));
            for k in (0..2).filter(|k| secs[*k] > 0.0 && secs[k + 1] > 0.0) {
                let d = (e[k] - e[k + 1]) * if secs[k] > secs[k + 1] { -1.0 } else { 1.0 };
                if d.abs() >= 0.25 && self.up[k].replace(d > 0.0) == Some(d < 0.0) { self.turns.push(((q.n + 1) * SLOT, (e[k] + e[k + 1]) / 2.0, d > 0.0, k)); }
            }
            self.v.push_back((q.n, c, e));
            if self.v.len() > 200_000 { self.v.pop_front(); }
        }
    }
    fn at(&self, n: i64) -> Option<[f64; 3]> {
        let (m, c, e) = self.v.get(self.v.partition_point(|q| q.0 <= n).checked_sub(1)?)?;
        let gap = (n - m).min(1 << 30) as i32;
        Some(std::array::from_fn(|k| c + (e[k] - c) * self.keep[k].powi(gap)))
    }
}
fn ema_zones(cx: &mut Cx, i: &In, e: &Engine, own: &mut Own, out: &mut Vec<(String, String, usize)>, pass: usize) {
    let (v, secs) = (cx.v, [100, 101, 102].map(|n| i.v(n).clamp(0.0, 86_400.0)));
    let look = [i.raw(5), i.raw(4)];
    if pass == 1 {
        let t = &own.emas.turns;
        if i.yes(103) {
            let m = t.iter().filter(|t| t.0 >= v.left && t.0 <= v.right).map(|t| Mark { t: t.0, p: t.1, q: 1.0, look: look[t.2 as usize].clone(), shape: if t.2 { Shape::Up } else { Shape::Down }, text: format!("{} / {}", secs[t.3], secs[t.3 + 1]), end: None }).collect();
            marks(cx, m, 14.0, i.yes(23));
        }
        let new = t.last().map(|t| (t.0, format!("The average over {} s went {} the one over {} s at {}", secs[t.3].min(secs[t.3 + 1]), if t.2 { "above" } else { "below" }, secs[t.3].max(secs[t.3 + 1]), cx.price(t.1))));
        return own.tell(i, v.now, new, out);
    }
    own.emas.run(secs, &e.sig.slots);
    let (w, t1) = (v.stretch(3.0), v.now.min(v.right));
    let pts: Vec<(f32, [f64; 3])> = (v.left.div_euclid(w * SLOT) - 1..=t1.div_euclid(w * SLOT)).filter_map(|m| { let t = ((m + 1) * w * SLOT).min(t1); Some((v.x(t), own.emas.at(t.div_euclid(SLOT) - 1)?.map(|p| v.y(p) as f64))) }).collect();
    let alpha = 1.0 - i.v(26).clamp(0.0, 97.0) as f32 / 100.0;
    for k in (0..2).filter(|k| secs[*k] > 0.0 && secs[k + 1] > 0.0) {
        for p in pts.windows(2) {
            let (a, b) = ((p[0].1[k] + p[1].1[k]) as f32 / 2.0, (p[0].1[k + 1] + p[1].1[k + 1]) as f32 / 2.0);
            let up = (a < b) == (secs[k] <= secs[k + 1]);
            cx.gl.area(p[0].0, a.min(b), p[1].0 - p[0].0, (a - b).abs(), look[up as usize].color, alpha);
        }
    }
    let mut names = vec![];
    for k in (0..3).filter(|k| secs[*k] > 0.0) {
        let b = i.raw(k as u32 + 1);
        if b.style != 0 { continue; }
        cx.path(&pts.iter().map(|p| (p.0, p.1[k] as f32)).collect::<Vec<_>>(), &b, 0.95);
        if let Some(q) = own.emas.at(t1.div_euclid(SLOT) - 1) { names.push((v.y(q[k]), format!("EMA {} {}", secs[k], cx.price(q[k])), b.color)); }
    }
    if !i.yes(63) { return; }
    names.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut low, f) = (f32::MIN, cx.num());
    for (y, t, c) in names { low = (y - 15.0 * v.s).max(low + 14.0 * v.s); cx.say(v.x(t1) as i32 + cx.px(4.0), low as i32, &t, f, c); }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Trend {
    from: Nanos,
    mid: Nanos,
    p: f64,
    k: f64,
    up: f64,
    down: f64,
}
impl Trend {
    fn at(&self, t: Nanos) -> f64 {
        self.p + self.k * (t - self.mid) as f64 / 1e9
    }
}
fn trend(s: &Sums, r: std::ops::Range<usize>, dev: f64) -> Option<Trend> {
    let all = || s.v.range(r.clone()).filter(|q| q.open != 0);
    let (n0, p0) = all().next().map(|q| (q.n, q.close as f64))?;
    let (mut m, mut n) = ([0.0f64; 6], 0);
    for q in all() {
        let (w, t) = (q.total() as f64, (q.n - n0) as f64);
        let (p, pp) = (q.pv[0] - p0 * w, q.pv[1] - 2.0 * p0 * q.pv[0] + p0 * p0 * w);
        for (m, x) in m.iter_mut().zip([w, w * t, p, w * t * t, t * p, pp]) { *m += x; }
        n += 1;
    }
    let (t, p) = (m[1] / m[0], m[2] / m[0]);
    let (tt, tp, pp) = (m[3] / m[0] - t * t, m[4] / m[0] - t * p, m[5] / m[0] - p * p);
    if n < 10 || !(tt > 0.0) { return None; }
    let k = tp / tt;
    let (up, down) = if dev > 0.0 { let d = dev * (pp - k * tp).max(0.0).sqrt(); (d, d) } else {
        all().fold((0.0f64, 0.0f64), |a, q| { let y = p0 + p + k * ((q.n - n0) as f64 - t); (a.0.max(q.high as f64 - y), a.1.max(y - q.low as f64)) })
    };
    let dt = s.dt();
    Some(Trend { from: n0 * dt, mid: n0 * dt + ((t + 0.5) * dt as f64) as Nanos, p: p0 + p, k: k * 1e9 / dt as f64, up: up.max(0.5), down: down.max(0.5) })
}
#[derive(Default)]
struct Channel {
    key: (i64, i64, f64),
    at: Option<i64>,
    now: Option<Trend>,
    side: i32,
    exits: Vec<(Nanos, i32, bool)>,
}
impl Channel {
    fn run(&mut self, s: &Sums, slots: &VecDeque<Slot>, n: i64, dev: f64) {
        if self.key != (s.size, n, dev) { *self = Channel { key: (s.size, n, dev), ..Default::default() }; }
        for k in self.at.map_or(0, |a| s.v.partition_point(|q| q.n <= a))..s.v.len() {
            let (q, over) = (&s.v[k], k + 1 < s.v.len());
            if over { self.at = Some(q.n); }
            if over && q.open == 0 { continue; }
            self.now = trend(s, s.v.partition_point(|x| x.n < q.n - n)..k, dev);
            let Some(c) = self.now else { continue };
            let y = c.at(q.n * s.dt() + s.dt() / 2);
            let side = |q: &Slot| if q.open == 0 { 0 } else if q.high as f64 > y + c.up + 0.5 { 1 } else if (q.low as f64) < y - c.down - 0.5 { -1 } else { 0 };
            let out = side(q);
            if out != 0 && out != self.side {
                if let Some(x) = slots.range(slots.partition_point(|x| x.n < q.n * s.size)..).find(|x| side(x) == out) { self.exits.push((x.n * SLOT, if out > 0 { x.high } else { x.low }, out > 0)); }
            }
            if out != 0 || over { self.side = out; }
        }
    }
}
fn trend_channel(cx: &mut Cx, i: &In, e: &mut Engine, own: &mut Own, out: &mut Vec<(String, String, usize)>, pass: usize) {
    let (v, look) = (cx.v, [i.raw(2), i.raw(1)]);
    if pass == 1 {
        let t = &own.channel.exits;
        if i.yes(106) {
            let m = t.iter().filter(|t| t.0 >= v.left && t.0 <= v.right).map(|t| Mark { t: t.0, p: t.1 as f64, q: 1.0, look: look[t.2 as usize].clone(), shape: if t.2 { Shape::Up } else { Shape::Down }, text: cx.price(t.1 as f64), end: None }).collect();
            marks(cx, m, 14.0, i.yes(23));
        }
        let new = t.last().map(|t| (t.0, format!("The price left the trend channel {} at {}", if t.2 { "upwards" } else { "downwards" }, cx.price(t.1 as f64))));
        return own.tell(i, v.now, new, out);
    }
    let n = (i.v(56).clamp(0.5, 1440.0) * 240.0) as i64;
    let k = e.sum((n / 240).max(1));
    own.channel.run(&e.sums[k], &e.sig.slots, n / e.sums[k].size, if i.pick(104) == 1 { 0.0 } else { i.v(105).clamp(0.1, 20.0) });
    let Some(c) = own.channel.now else { return };
    let b = &look[(c.k >= 0.0) as usize];
    if b.style != 0 { return; }
    let alpha = 1.0 - i.v(26).clamp(0.0, 100.0) as f32 / 100.0;
    let (t0, now) = (c.from.max(v.left), v.now.min(v.right));
    let at = |t: Nanos, d: f64| (v.x(t), v.y(c.at(t) + d));
    for (a, z, o) in [(t0, now, 1.0), (now.max(t0), v.right, 0.5)] {
        if z <= a { continue; }
        cx.gl.poly(&[at(a, c.up), at(z, c.up), at(z, -c.down), at(a, -c.down)], b.color, alpha * o);
        for d in [c.up, -c.down] { cx.path(&[at(a, d), at(z, d)], b, 0.95 * o); }
        cx.path(&[at(a, 0.0), at(z, 0.0)], &Sub { width: 1.0, line: 1, ..b.clone() }, 0.8 * o);
    }
    if i.yes(23) { let (p, f) = (at(now, 0.0), cx.num()); cx.say(p.0 as i32 + cx.px(4.0), p.1 as i32 - cx.px(15.0), &format!("Trend {}{} a minute", if c.k > 0.0 { "+" } else { "" }, cx.price(c.k * 60.0)), f, b.color); }
}

fn bars(cx: &mut Cx, i: &In, own: &mut Own, out: &mut Vec<(String, String, usize)>) {
    let (v, n, unit) = (cx.v, i.v(65).max(0.001), cx.unit());
    let cut = match i.pick(64) { 1 => Cut::Volume((n / unit).max(1.0) as u64), 2 => Cut::Range(n.max(1.0) as i32), 3 => Cut::Renko(n.max(1.0) as i32), 4 => Cut::Delta((n / unit).max(1.0) as u64), _ => Cut::Time((n.max(0.25) * 1e9) as i64) };
    let tape = &cx.hub.tape;
    if own.bars.as_ref().is_none_or(|b| b.cut != cut || b.stale(tape)) { own.bars = Some(Candles::new(cut, 0, tape)); }
    let c = own.bars.as_mut().unwrap();
    c.run(tape);
    let (a, z) = (c.v.partition_point(|b| b.t1 < v.left), c.v.partition_point(|b| b.t0 <= v.right));
    let (up, down, alpha, draw) = (i.raw(1).color, i.raw(2).color, 1.0 - i.v(26).clamp(0.0, 95.0) as f32 / 100.0, i.pick(66));
    let (least, more) = (i.v(122).max(0.0) as usize, i.v(67).max(100.0) / 100.0);
    let mut told = None;
    if least > 0 {
        let done = c.v.len().saturating_sub(1);
        let hit = |b: &Candle| { let up = b.vol[1] >= b.vol[0]; diagonals(&b.lv, up, least, more).then_some(up) };
        for b in c.v.range(a.min(done)..z.min(done)) {
            let Some(up) = hit(b) else { continue };
            let (x, y) = (v.x(b.t1.min(v.now)), v.y(if up { b.h } else { b.l } as f64) + if up { -9.0 } else { 9.0 } * v.s);
            cx.gl.disc(x, y, 6.0 * v.s, 0.0, if up { i.raw(1).color } else { i.raw(2).color }, 1.0);
        }
        let new = c.v.range(..done).rev().take(3).find_map(|b| hit(b).map(|up| (b.t1, format!("Stacked imbalances {} in a bar at {}", if up { "up" } else { "down" }, cx.price(b.c as f64)))));
        told = new;
    }
    let mut ha: Option<(f64, f64)> = None;
    let s = v.s;
    let cell = v.step * crate::flow::group(v.ppt * v.step as f64, 13.0 * s as f64);
    for b in c.v.range(a.saturating_sub(40)..z.max(a.saturating_sub(40))) {
        let mut q = (b.o as f64, b.h as f64, b.l as f64, b.c as f64);
        if draw == 1 {
            let close = (q.0 + q.1 + q.2 + q.3) / 4.0;
            let open = ha.map_or((q.0 + q.3) / 2.0, |h| (h.0 + h.1) / 2.0);
            ha = Some((open, close));
            q = (open, q.1.max(open), q.2.min(open), close);
        }
        if b.t1 < v.left { continue; }
        let (x0, x1) = (v.x(b.t0), v.x(b.t1.min(v.now)).max(v.x(b.t0) + 3.0 * s));
        let (w, col) = (x1 - x0 - 1.0, if q.3 >= q.0 { up } else { down });
        let (yo, yc, mid) = (v.y(q.0), v.y(q.3), (x0 + x1) / 2.0);
        if draw < 2 {
            cx.gl.area(mid - 0.6 * s, v.y(q.1), 1.2 * s, v.y(q.2) - v.y(q.1), col, 0.95);
            cx.gl.area(x0, yo.min(yc), w, (yo - yc).abs().max(1.0), col, alpha);
            for y in [yo, yc] { cx.gl.area(x0, y - 0.5, w, 1.0, col, 0.9); }
            for x in [x0, x0 + w - 1.0] { cx.gl.area(x, yo.min(yc), 1.0, (yo - yc).abs(), col, 0.9); }
        } else {
            let mut m = BTreeMap::<i32, [u32; 2]>::new();
            for (p, q) in &b.lv { let r = m.entry(p.div_euclid(cell)).or_default(); (r[0], r[1]) = (r[0] + q[0], r[1] + q[1]); }
            let top = m.values().map(|q| q[0] + q[1]).max().unwrap_or(1).max(1);
            let f = Font { face: "Bahnschrift", px: (((cell as f64 * v.ppt) as f32 * 0.72) as i32).clamp(cx.px(8.0), cx.px(12.0)), weight: 400 };
            let h = (cell as f64 * v.ppt) as f32;
            let more = i.v(67).max(100.0) / 100.0;
            for (p, q) in &m {
                let y = v.y(*p as f64 * cell as f64 + cell as f64 - 0.5);
                let (d, t) = (q[1] as f64 - q[0] as f64, q[0] + q[1]);
                let c = if d >= 0.0 { up } else { down };
                cx.gl.area(x0, y, w, h - 1.0, 0x0b1118, 0.62);
                cx.gl.area(x0, y, w * if draw == 3 { t as f32 / top as f32 } else { 1.0 }, h - 1.0, c, 0.10 + 0.55 * t as f32 / top as f32);
                let words = match draw { 2 => format!("{} x {}", bigv(q[0] as f64), bigv(q[1] as f64)), 3 => bigv(t as f64), _ => format!("{}{}", if d > 0.0 { "+" } else { "" }, bigv(d)) };
                if h >= 9.0 * s && (cx.gl.text_w(&words, f) as f32) < w {
                    let strong = q[1] as f64 >= more * m.get(&(p - 1)).map_or(1.0, |b| b[0].max(1) as f64) && q[1] > 1 || q[0] as f64 >= more * m.get(&(p + 1)).map_or(1.0, |b| b[1].max(1) as f64) && q[0] > 1;
                    cx.gl.text_in(rect(x0 as i32, y as i32, w as i32, h as i32), &words, f, if strong && draw == 2 { 0xffffff } else { 0xb9c6da }, Align::Center);
                }
                if i.yes(69) && t == top { cx.gl.frame(rect(x0 as i32, y as i32, w as i32, h as i32), i.raw(3).color, 1.0); }
            }
            cx.gl.area(x0 - 2.0 * s, yo.min(yc), 2.0 * s, (yo - yc).abs().max(1.0), col, 1.0);
        }
        if i.yes(68) && w > 26.0 * s {
            let d = b.vol[1] as f64 - b.vol[0] as f64;
            let f = cx.num();
            cx.gl.text_in(rect(x0 as i32, v.y(q.2) as i32 + cx.px(3.0), w as i32, cx.px(14.0)), &format!("{}{}", if d > 0.0 { "+" } else { "" }, bigv(d)), f, if d >= 0.0 { up } else { down }, Align::Center);
        }
    }
    if least > 0 { own.tell(i, v.now, told, out); }
}

fn prices(cx: &mut Cx, i: &In, own: &mut Own, out: &mut Vec<(String, String, usize)>) {
    let (v, tick) = (cx.v, cx.ch.set.tick.max(1e-12));
    if own.due(1000) {
        let (s, l) = (&cx.ch.s, &mut own.lines);
        l.clear();
        l.extend(own_prices(i.text(70)).into_iter().map(|(p, n)| (p, n, None, None)).chain(read_prices(i.text(107), &cx.ch.set.symbol)).map(|(p, n, c, l)| (p / tick, 1, n, c, l)));
        if let Some(d) = s.day.last().copied() {
            let ends = |f: &dyn Fn(i32) -> bool| { let mut r: Option<(i64, i64, i64, i64)> = None; for (b, _) in s.bars.iter().zip(&s.day).filter(|x| f(*x.1)) { let e = r.get_or_insert((b.o, b.h, b.l, b.c)); (e.1, e.2, e.3) = (e.1.max(b.h), e.2.min(b.l), b.c); } r };
            let before = s.day.iter().rev().copied().find(|x| *x < d);
            let mut put = |v: &[(i64, &str)], sg: u32| l.extend(v.iter().map(|(p, n)| (*p as f64, sg, n.to_string(), None, None)));
            if let (true, Some(q)) = (i.yes(71), before.and_then(|b| ends(&|x| x == b))) { put(&[(q.1, "High of the day before"), (q.2, "Low of the day before"), (q.3, "Close of the day before")], 2); }
            if let (true, Some(q)) = (i.yes(72), ends(&|x| x == d)) { put(&[(q.0, "Open"), (q.1, "High"), (q.2, "Low")], 3); }
            let week = |x: i32| af_chart::time::week(x as i64).0;
            if let (true, Some(q)) = (i.yes(73), ends(&|x| week(x) == week(d))) { put(&[(q.1, "High of the week"), (q.2, "Low of the week")], 4); }
            if let (true, Some(t)) = (i.yes(74), session(cx.ch)) {
                let q = s.bars.iter().filter(|b| b.ts >= t && b.ts < t + 3600 * SEC).fold((i64::MIN, i64::MAX), |m, b| (m.0.max(b.h), m.1.min(b.l)));
                if q.0 > q.1 { put(&[(q.0, "High of the first hour"), (q.1, "Low of the first hour")], 5); }
            }
        }
    }
    let mut taken: Vec<(f32, i32)> = vec![];
    for (p, sg, n, color, line) in own.lines.clone() {
        let mut b = i.raw(sg);
        if let Some(c) = color { b.color = c; }
        if let Some(l) = line { b.line = l; }
        if b.style == 5 { continue; }
        cx.level(v.r.x as f32, v.r.r() as f32, p, &b, 0.9);
        let y = v.y(p);
        if y > v.r.y as f32 && y < v.r.b() as f32 {
            let f = cx.small();
            let x = taken.iter().filter(|t| (t.0 - y).abs() < 14.0 * v.s).map(|t| t.1 + cx.px(12.0)).fold(cx.free(y - 9.0 * v.s), i32::max);
            let end = cx.say(x, y as i32 - cx.px(17.0), &format!("{n} {}", cx.price(p)), f, b.color);
            taken.push((y, end));
        }
    }
    let last = cx.hub.last.as_ref().map(|l| l.px as f64);
    if let (Some(a), Some(b)) = (own.near, last) {
        let hit = own.lines.iter().find(|l| l.1 == 1 && (a < l.0 && b >= l.0 || a > l.0 && b <= l.0)).map(|l| (v.now, format!("The price reached {} {}", cx.price(l.0), l.2)));
        own.tell(i, v.now, hit, out);
    }
    own.near = last;
}

fn divergence(cx: &mut Cx, i: &In, e: &mut Engine, own: &mut Own, out: &mut Vec<(String, String, usize)>) {
    let (v, secs) = (cx.v, i.v(75).clamp(0.5, 7200.0));
    let size = (secs * 4.0 / 6.0).ceil() as i64;
    if own.due(1000) { let k = e.sum(size); own.turns = turns(&e.sums[k], ((secs * 4.0 / size as f64).ceil() as usize).max(1), i.v(76).max(1.0) as usize, i.v(77) as i32); }
    for t in own.turns.iter().filter(|t| t.to.0 >= v.left && t.from.0 <= v.right) {
        let b = i.raw(if t.top { 2 } else { 1 });
        if b.style == 5 { continue; }
        let p = [(v.x(t.from.0), v.y(t.from.1 as f64)), (v.x(t.to.0), v.y(t.to.1 as f64))];
        cx.path(&p, &b, 0.95);
        for q in p { cx.gl.disc(q.0, q.1, 3.5 * v.s, 0.0, b.color, 1.0); }
        if i.yes(23) { cx.tag(p[1].0 as i32, (p[1].1 + if t.top { -13.0 } else { 13.0 } * v.s) as i32, &format!("CVD {}{}", if t.delta > 0 { "+" } else { "" }, bigv(t.delta as f64)), lerp(b.color, 0xffffff, 0.4), Align::Center); }
    }
    let new = own.turns.last().map(|t| (t.seen, format!("{} at {} with {} CVD", if t.top { "Higher price" } else { "Lower price" }, cx.price(t.to.1 as f64), if t.top { "lower" } else { "higher" })));
    own.tell(i, v.now, new, out);
}

fn diagonals(lv: &BTreeMap<i32, [u32; 2]>, up: bool, least: usize, times: f64) -> bool {
    lv.iter().filter(|(p, q)| {
        let (large, small) = if up { (q[1], lv.get(&(*p - 1)).map(|b| b[0])) } else { (q[0], lv.get(&(*p + 1)).map(|b| b[1])) };
        small.is_some_and(|s| large > 0 && large as f64 >= times * s as f64)
    }).count() >= least
}

fn engine_settings(s: &crate::chart::Study, sym: &str, key: &str) -> String {
    let named = s.def.inputs.iter().find(|i| i.no == 200).and_then(|i| i.name.split_once('(')).and_then(|x| x.1.strip_suffix(')'));
    let mut own = named.unwrap_or("").to_string();
    let gold = bm::gold(sym, key);
    if !gold.is_empty() { own = bm::merged(&own, gold); }
    bm::merged(&own, s.ins().text(200))
}

pub fn engine_color(i: &In, k: usize) -> Rgb {
    match k % 6 { k @ 0..3 => i.raw(k as u32 + 1).color, 3 => 0x22d3ee, 4 => 0xc084fc, _ => 0xf97316 }
}

fn by_size(cx: &mut Cx, i: &In, r: &bm::Run) {
    let mut sizes: BTreeMap<i64, [u32; 2]> = BTreeMap::new();
    for (side, depth) in r.depth.iter().enumerate() {
        for (size, n) in depth { sizes.entry(size.abs()).or_default()[side] += n; }
    }
    let mut rows: Vec<_> = sizes.into_iter().collect();
    rows.sort_by_key(|x| std::cmp::Reverse(x.1[0] + x.1[1]));
    rows.truncate(12);
    rows.sort_by_key(|x| x.0);
    let row = cx.px(15.0);
    let p = cx.panel(0, cx.px(200.0), rows.len() as i32 * row + cx.px(8.0), "Orders by size: bids | asks");
    let f = cx.small();
    for (k, (size, n)) in rows.iter().enumerate() {
        let y = p.y + cx.px(4.0) + k as i32 * row;
        cx.gl.text_in(rect(p.x + cx.px(8.0), y, cx.px(50.0), row), &size.to_string(), f, 0x9aa8c0, Align::Left);
        for side in 0..2 { cx.gl.text_in(rect(p.x + cx.px(70.0 + side as f32 * 60.0), y, cx.px(55.0), row), &bigv(n[side] as f64), f, i.raw(side as u32 + 1).color, Align::Left); }
    }
}

pub fn of_two(key: &str) -> bool {
    matches!(key, "multi" | "multibook" | "overlay")
}

fn arb_monitor(cx: &mut Cx, i: &In) {
    let own = cx.hub.sym.clone();
    let mut list: Vec<(String, &Hub)> = vec![(own.clone(), cx.hub)];
    list.extend(partners("bm_multi", i, &own).into_iter().filter_map(|s| { let h = cx.hubs.get(&s)?; Some((s, h)) }));
    let mut m = indicators::heat::multi::ArbMonitor::new(list.len(), 0);
    for (k, (_, h)) in list.iter().enumerate() {
        for (bid, side) in [(true, &h.bids), (false, &h.asks)] { for (p, q) in side { m.depth(k, bid, *p as i32, (*q).min(i32::MAX as u32) as i32); } }
        if let Some(t) = &h.last { m.trade(k, t.px as f64); }
    }
    let rows = m.interval();
    let row = cx.px(16.0);
    let p = cx.panel(0, cx.px(400.0), list.len() as i32 * row + cx.px(8.0), "Arb Monitor: bid | ask | edge in ticks");
    let f = cx.small();
    for (k, ((sym, h), r)) in list.iter().zip(rows).enumerate() {
        let y = p.y + cx.px(4.0) + k as i32 * row;
        let price = |t: i32| show(t as f64 * h.tick, cx.ch.set.format);
        for (x, w, text, c) in [(8.0, 130.0, sym.clone(), 0x9aa8c0), (150.0, 80.0, price(r.bid), i.raw(1).color), (240.0, 80.0, price(r.ask), i.raw(2).color), (330.0, 60.0, r.spread.map_or("-".into(), |s| s.to_string()), i.raw(3).color)] {
            cx.gl.text_in(rect(p.x + cx.px(x), y, cx.px(w), row), &text, f, c, Align::Left);
        }
    }
}

fn overlay(cx: &mut Cx, i: &In) {
    let v = cx.v;
    let Some(sym) = partners("bm_overlay", i, &cx.hub.sym).into_iter().next() else { return };
    let Some(h) = cx.hubs.get(&sym) else { return };
    let d = &h.tape.deals;
    let from = d.partition_point(|x| x.ts < v.left);
    let Some(first) = d.get(from).or(d.back()) else { return };
    let Some(chart) = cx.hub.tape.price_at(first.ts.max(v.left)).or_else(|| cx.hub.last.as_ref().map(|l| l.px as _)) else { return };
    let mut line = indicators::heat::multi::Overlay::new(None, 0);
    line.set_reference(chart as f64 * cx.hub.tick, first.px as f64 * h.tick);
    let tick = cx.ch.set.tick.max(1e-12);
    let mut pts: Vec<(f32, f32)> = vec![];
    for x in d.range(from..).take_while(|x| x.ts <= v.right) {
        let Some(price) = line.source(x.px as f64 * h.tick) else { continue };
        let (xx, y) = (v.x(x.ts), v.y(price / tick));
        match pts.last_mut() { Some(l) if (xx - l.0).abs() < 1.0 => l.1 = y, _ => pts.push((xx, y)) }
    }
    if let Some(l) = pts.last().copied() { pts.push((v.x(v.now), l.1)); }
    let b = i.raw(3).clone();
    cx.path(&pts, &b, 0.9);
    if let Some(l) = pts.last() { cx.tag(l.0 as i32, l.1 as i32, &sym, b.color, Align::Right); }
}

fn ladder(cx: &mut Cx, i: &In, r: &bm::Run) {
    let Some(last) = cx.hub.last.as_ref().map(|l| l.px as i32) else { return };
    const ROWS: i32 = 15;
    let row = cx.px(15.0);
    let p = cx.panel(0, cx.px(330.0), (ROWS + 1) * row + cx.px(8.0), "DOM: sold | price | bought | delta | session");
    let f = cx.small();
    for k in 0..ROWS {
        let price = last + ROWS / 2 - k;
        let y = p.y + cx.px(4.0) + k * row;
        let x = r.rows.get(&price).copied().unwrap_or_default();
        let n = |q: i64| if q == 0 { String::new() } else { bigv(q as f64) };
        let cells = [(8.0, n(x[1]), i.raw(2).color), (70.0, cx.price(price as f64), if price == last { 0xffffff } else { 0x9aa8c0 }), (150.0, n(x[2]), i.raw(1).color), (210.0, n(x[3]), if x[3] < 0 { i.raw(2).color } else { i.raw(1).color }), (270.0, n(x[0]), 0x9aa8c0)];
        for (at, text, c) in cells { cx.gl.text_in(rect(p.x + cx.px(at), y, cx.px(70.0), row), &text, f, c, Align::Left); }
    }
}

fn engine_marks(cx: &mut Cx, i: &In, r: &bm::Run) {
    let v = cx.v;
    let color = |name: &str| {
        let has = |w: &[&str]| w.iter().any(|w| name.to_ascii_lowercase().contains(w));
        i.raw(if has(&["sell", "ask"]) { 2 } else if has(&["buy", "bid"]) { 1 } else { 3 }).color
    };
    let from = r.marks.partition_point(|m| m.ts < v.left);
    for m in r.marks.range(from..).take_while(|m| m.ts <= v.right) {
        let (x, y) = (v.x(m.ts), v.y(m.px));
        let c = color(&m.name);
        cx.gl.disc(x, y, 4.0 * v.s, 0.0, c, 0.9);
        if i.yes(23) { if let Some(q) = m.value.filter(|q| *q != 0.0) { cx.tag(x as i32, (y - 11.0 * v.s) as i32, &bigv(q), lerp(c, 0xffffff, 0.4), Align::Center); } }
    }
    if r.on_price_scale() {
        for (k, (name, s)) in r.series.iter().enumerate() {
            let mut b = i.raw(1).clone();
            b.color = engine_color(i, k);
            if name.to_ascii_lowercase().contains("ask") || name.to_ascii_lowercase().contains("bid") { b.color = color(name); }
            if let Some(last) = s.back().filter(|_| name.starts_with("line")) {
                let y = v.y(last.1);
                cx.path(&[(v.x(v.left), y), (v.x(v.right), y)], &b, 0.8);
                continue;
            }
            let from = s.partition_point(|p| p.0 < v.left).saturating_sub(1);
            let mut pts: Vec<(f32, f32)> = s.range(from..).take_while(|p| p.0 <= v.right).map(|p| (v.x(p.0), v.y(p.1))).collect();
            if let Some(last) = s.back().filter(|p| p.0 < r.now) { pts.push((v.x(r.now.min(v.right)), v.y(last.1))); }
            cx.path(&pts, &b, 0.95);
        }
    }
}

pub enum Made {
    Changes(Vec<(Nanos, bool, i64, u32)>),
    Book([BTreeMap<i64, u32>; 2]),
}

pub fn partners(name: &str, i: &In, sym: &str) -> Vec<String> {
    let no = match name { "correlation" => 84, "exchanges" | "arbitrage" | "liquidations" | "bm_multi" | "bm_multibook" | "bm_overlay" => 88, _ => return vec![] };
    let own: Vec<String> = i.text(no).split([';', ',', ' ']).filter(|s| !s.is_empty()).map(|s| s.trim().to_string()).collect();
    if !own.is_empty() { return own; }
    let sym = &crate::multi::home(sym);
    let (coin, _) = crate::gex::base(sym);
    let is_coin = af_free::is_coin(sym) || matches!(coin.as_str(), "BTC" | "ETH");
    let v = match name {
        "liquidations" if is_coin => vec![format!("{coin}USDT-BINANCEF"), format!("{coin}USDT-BYBIT"), format!("{coin}-USDT-SWAP-OKX")],
        "exchanges" | "arbitrage" if is_coin => vec![format!("{coin}USDT-BINANCE"), format!("{coin}USDT-BINANCEF"), format!("{coin}USDT-BYBIT"), format!("{coin}-USDT-OKX"), format!("{coin}-USD-COINBASE"), format!("{coin}/USD-KRAKEN")],
        "correlation" if is_coin => vec![format!("{}USDT-BINANCE", if coin == "BTC" { "ETH" } else { "BTC" })],
        "exchanges" | "arbitrage" | "bm_multi" | "bm_multibook" => swap(sym, &[("ES", "MES"), ("NQ", "MNQ"), ("RTY", "M2K"), ("YM", "MYM"), ("GC", "MGC"), ("CL", "MCL"), ("6E", "M6E")]),
        "bm_overlay" if sym.starts_with("GC") || sym.starts_with("MGC") => swap(&silver_month(sym), &[("GC", "SI"), ("MGC", "SI")]),
        "correlation" | "bm_overlay" => swap(sym, &[("ES", "NQ"), ("MES", "MNQ"), ("YM", "ES"), ("RTY", "ES"), ("GC", "SI"), ("MGC", "GC")]),
        _ => vec![],
    };
    v.into_iter().filter(|s| name == "liquidations" || s != sym).collect()
}
fn silver_month(sym: &str) -> String {
    let Some((c, ex)) = sym.split_once('-').filter(|c| c.0.len() > 2 && c.0.is_ascii()) else { return sym.into() };
    let (root, month) = c.split_at(c.len() - 2);
    let (m, year) = month.split_at(1);
    let next = match m { "G" => "H", "J" => "K", "M" => "N", "Q" => "U", "V" => "Z", m => m };
    format!("{root}{next}{year}-{ex}")
}
pub fn wanted(ch: &Chart) -> Vec<String> {
    ch.studies.iter().filter(|s| !s.set.hide && ch.set.flow).filter_map(|s| Some(partners(is(&s.def.id)?, &s.ins(), &ch.set.symbol))).flatten().collect()
}
pub fn orders(ch: &Chart) -> bool {
    ch.set.flow
}
fn swap(sym: &str, v: &[(&str, &str)]) -> Vec<String> {
    let Some((c, ex)) = sym.split_once('-').filter(|c| c.0.len() > 2 && c.0.is_ascii()) else { return vec![] };
    let at = c.len() - 2;
    let (root, month) = c.split_at(at);
    let other = v.iter().find_map(|(a, b)| if root == *a { Some(*b) } else if root == *b { Some(*a) } else { None });
    let ex = match other { Some("SI") | Some("GC") | Some("MGC") => "COMEX", _ => ex };
    other.map(|o| format!("{o}{month}-{ex}")).into_iter().collect()
}

fn exchanges(cx: &mut Cx, i: &In, own: &mut Own) {
    let (v, tick) = (cx.v, cx.ch.set.tick.max(1e-12));
    let dt = v.stretch(2.0) * 250_000_000;
    let list = partners("exchanges", i, &cx.ch.set.symbol);
    let mid = |b: &(i64, i32, i32)| (b.1 + b.2) as f64 / 2.0;
    let mut y0 = v.r.y + cx.corner[0];
    for (k, sym) in list.iter().take(6).enumerate() {
        let b = i.raw(k as u32 + 1);
        let Some(h) = cx.hubs.get(sym).filter(|_| b.style == 0) else { continue };
        let at = own.quotes.iter().position(|q| q.0 == *sym).unwrap_or_else(|| { own.quotes.push((sym.clone(), Quotes::new(dt, 0, &h.tape))); own.quotes.len() - 1 });
        if own.quotes[at].1.dt != dt || own.quotes[at].1.stale(&h.tape) { own.quotes[at].1 = Quotes::new(dt, 0, &h.tape); }
        let q = &mut own.quotes[at].1;
        q.run(&h.tape);
        let k = h.tick / tick;
        let a = q.v.partition_point(|x| x.0 * dt < v.left).saturating_sub(1);
        let seen: Vec<(i64, i32, i32)> = q.v.range(a..).take_while(|x| x.0 * dt <= v.right).filter(|x| x.1 > 0 && x.2 > 0).copied().collect();
        let away = if i.yes(90) {
            let own: Vec<f64> = seen.iter().step_by((seen.len() / 200).max(1)).filter_map(|x| Some(mid(x) * k - cx.hub.tape.price_at(x.0 * dt + dt)? as f64)).collect();
            own.iter().sum::<f64>() / own.len().max(1) as f64
        } else { 0.0 };
        for side in 0..if i.pick(89) == 0 { 2 } else { 1 } {
            let p = |x: &(i64, i32, i32)| v.y(if i.pick(89) == 1 { mid(x) } else if side == 0 { x.1 as f64 } else { x.2 as f64 } * k - away);
            let mut pts: Vec<(f32, f32)> = vec![];
            for x in &seen { let xx = v.x(x.0 * dt); if let Some(l) = pts.last().copied() { pts.push((xx, l.1)); } pts.push((xx, p(x))); }
            if let Some(l) = pts.last().copied() { pts.push((v.x(v.now), l.1)); }
            cx.path(&pts, &b, 0.9);
        }
        if let Some(x) = seen.last() { cx.tag(v.r.x + cx.px(6.0), y0 + cx.px(9.0), &format!("{sym}  {}  {:+.2}", cx.price(mid(x) * k), (mid(x) * k - cx.hub.last.as_ref().map_or(mid(x) * k, |l| l.px as f64)) * tick), b.color, Align::Left); y0 += cx.px(18.0); }
    }
    cx.corner[0] = y0 - v.r.y;
}

pub fn closed(cx: &Cx, i: &In, t0: Nanos, t1: Nanos) -> Vec<(Dark, f64, f64)> {
    let tick = cx.ch.set.tick.max(1e-12);
    let mut v: Vec<(Dark, f64, f64)> = partners("liquidations", i, &cx.ch.set.symbol).iter().filter_map(|s| cx.hubs.get(s)).flat_map(|h| {
        let d = &h.tape.dark;
        d.range(d.partition_point(|x| x.ts < t0)..).take_while(|x| x.ts <= t1).filter(|x| x.kind == Kind::Liquidation).map(|x| { let p = x.px as f64 * h.tick; (*x, p / tick, p * x.qty as f64 * h.unit * h.point) }).collect::<Vec<_>>()
    }).collect();
    v.sort_by_key(|x| x.0.ts);
    v
}
fn liquidations(cx: &mut Cx, i: &In, own: &mut Own, out: &mut Vec<(String, String, usize)>) {
    let v = cx.v;
    let all = closed(cx, i, 0, i64::MAX);
    let hours = all.first().zip(all.last()).map_or(0.1, |(a, b)| (b.0.ts - a.0.ts) as f64 / 3.6e12).max(0.1);
    let min = own.least(0, i.v(20), i.v(21), hours, &mut all.iter().map(|x| x.2.min(4e9) as u32));
    let money = |x: f64| format!("${}", crate::model::big(x));
    let m = all.iter().filter(|x| x.2 >= min && x.0.ts >= v.left && x.0.ts <= v.right).map(|(d, p, q)| Mark { t: d.ts, p: *p, q: *q, look: i.raw(if d.buy { 1 } else { 2 }), shape: Shape::Ring, text: money(*q), end: None }).collect();
    marks(cx, m, i.v(25), i.yes(23));
    let new = all.iter().rev().find(|x| x.2 >= min).map(|(d, p, q)| (d.ts, format!("{} of {} closed at {}", if d.buy { "Short position" } else { "Long position" }, money(*q), cx.price(*p))));
    own.tell(i, v.now, new, out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_chart::heatmap::tape::Deal;

    #[test]
    fn prices_of_a_file() {
        let simple = file_prices("\u{feff}price,name\n7400,Call wall\n\n 7350.25 ; Low \n7300\n", "ESH7-CME");
        assert_eq!(simple, [(7400.0, "Call wall".into(), None, None), (7350.25, "Low".into(), None, None), (7300.0, String::new(), None, None)]);
        let t = "Symbol,Price Level,Line Style,Background Color,Draw\nES,7475,Dash,#ff0000,\nNQ,100,b,#00ff00,\nES,7400,c,#00ff00,no\n,7300,d,red,yes\n";
        assert_eq!(file_prices(t, "ESH7-CME"), [(7475.0, String::new(), Some(0xff0000), Some(1)), (7300.0, String::new(), None, None)]);
    }
    #[test]
    fn diagonal_imbalances_of_a_bar() {
        let lv: BTreeMap<i32, [u32; 2]> = [(10, [5, 1]), (11, [2, 20]), (12, [1, 9])].into();
        assert!(diagonals(&lv, true, 2, 3.0) && !diagonals(&lv, true, 3, 3.0) && !diagonals(&lv, false, 1, 3.0));
    }
    fn tape(v: &[(i64, i32, u32, bool)]) -> Tape {
        let mut t = Tape::default();
        for (ms, px, qty, buy) in v { t.deal(Deal { ts: ms * 1_000_000, px: *px, qty: *qty, buy: *buy }); }
        t
    }
    fn engine(t: &Tape) -> Engine {
        let mut e = Engine { sig: Signals::new(Setup::default(), 0, t), sums: vec![] };
        assert!(e.sig.run(t, 1_000_000 * SEC, Duration::from_secs(5)));
        e
    }

    #[test]
    fn every_indicator_has_its_settings() {
        let v: Vec<&str> = ids().collect();
        assert_eq!(v.len(), 95);
        for id in v {
            let d = crate::prof::def(id);
            assert!(d.name.starts_with("Heatmap: ") && !d.inputs.is_empty() && !d.subs.is_empty(), "{id}");
            let mut n: Vec<u32> = d.inputs.iter().map(|i| i.no).collect();
            n.sort();
            assert!(n.windows(2).all(|w| w[0] < w[1]), "{id}: two settings with one number");
            assert!(d.inputs.iter().all(|i| i.kind != crate::chart::Kind::List || i.choices.len() > i.def as usize), "{id}");
        }
    }

    #[test]
    fn indicators_share_signals_where_they_can() {
        let (mut v, n) = (vec![], Need::default());
        let a = share(&mut v, Need { near: Some(20), ..n });
        assert_eq!((share(&mut v, n), share(&mut v, Need { hold: Some((3, 1)), ..n }), share(&mut v, Need { near: Some(5), ..n }), share(&mut v, Need { near: Some(20), hold: Some((3, 1)), ..n })), (a, a, 1, a));
        assert_eq!(v, [Need { near: Some(20), hold: Some((3, 1)), ..n }, Need { near: Some(5), ..n }]);
    }

    #[test]
    fn a_line_ends_where_the_price_goes_through() {
        let t = tape(&[(0, 100, 1, true), (2000, 99, 1, false), (4000, 98, 1, false), (6000, 97, 1, false)]);
        let mut e = engine(&t);
        let k = e.sum(4);
        let mut m = HashMap::new();
        assert_eq!(through(&mut m, &e.sums[k], 0, 98, true), Some(6 * SEC));
        assert_eq!(through(&mut m, &e.sums[k], 0, 97, true), None);
        assert_eq!(through(&mut m, &e.sums[k], 0, 99, false), None);
    }

    #[test]
    fn a_higher_price_with_less_delta_is_a_divergence() {
        let mut v = vec![];
        let mut t = 0;
        let mut leg = |a: i32, b: i32, qty: u32, buy: bool, v: &mut Vec<(i64, i32, u32, bool)>| { let d = (b - a).signum(); let mut p = a; while p != b { p += d; v.push((t, p, qty, buy)); t += 1000; } };
        leg(100, 110, 50, true, &mut v);
        leg(110, 104, 40, false, &mut v);
        leg(104, 112, 5, true, &mut v);
        leg(112, 100, 5, false, &mut v);
        let mut e = engine(&tape(&v));
        let k = e.sum(4);
        let r = turns(&e.sums[k], 3, 3, 1);
        assert_eq!(r.iter().map(|t| (t.from.1, t.to.1, t.top, t.delta)).collect::<Vec<_>>(), [(110, 112, true, -200)]);
        assert!(turns(&e.sums[k], 3, 3, 5).is_empty(), "closer than wanted");
    }

    #[test]
    fn averages_over_seconds_and_where_they_change_places() {
        let mut v: Vec<(i64, i32, u32, bool)> = (0..240).map(|k| (k * 250, 100, 1, true)).chain((240..360).map(|k| (k * 250, 110, 1, true))).collect();
        v.extend((400..640).map(|k| (k * 250, 90, 1, false)));
        let e = engine(&tape(&v));
        let (secs, mut m) = ([10.0, 40.0, 0.0], Emas::default());
        m.run(secs, &e.sig.slots);
        let keep = |s: f64| 1.0 - 2.0 / (s + 1.0);
        assert_eq!(m.at(239).unwrap()[..2], [100.0, 100.0]);
        for (k, s) in [(0, 10.0), (1, 40.0)] {
            for (n, secs) in [(279, 10), (359, 30), (399, 40)] { assert!((m.at(n).unwrap()[k] - (110.0 - 10.0 * keep(s).powi(secs))).abs() < 1e-6, "{n}"); }
        }
        assert_eq!(m.turns.iter().map(|t| (t.2, t.3)).collect::<Vec<_>>(), [(false, 0)]);
        assert!(m.turns[0].0 > 100 * SEC && m.turns[0].0 < 110 * SEC);
        let mut p = Emas::default();
        for n in [0, 1, 100, 300, 50, e.sig.slots.len()] { p.run(secs, &e.sig.slots.iter().take(n).copied().collect()); }
        assert_eq!((p.v, p.turns), (m.v, m.turns));
    }

    #[test]
    fn a_channel_follows_the_trades_and_the_price_leaves_it() {
        let zig = |k: i64| 100 + k as i32 + if k % 2 == 0 { 2 } else { -2 };
        let mut v: Vec<(i64, i32, u32, bool)> = (0..80).map(|k| (k * 1000, zig(k), 5, true)).collect();
        v[60].1 = 180;
        let mut e = engine(&tape(&v));
        let k = e.sum(4);
        let c = trend(&e.sums[k], 0..60, 0.0).unwrap();
        assert!((c.k - 1.0).abs() < 0.01 && (c.up - 2.0).abs() < 0.1 && (c.down - 2.0).abs() < 0.1, "{c:?}");
        assert!((c.at(100 * SEC + SEC / 2) - 200.0).abs() < 0.3 && c.from == 0);
        let c = trend(&e.sums[k], 0..60, 2.0).unwrap();
        assert!((c.up - 4.0).abs() < 0.05 && c.up == c.down, "all trades are two ticks away: that is the deviation");
        assert!(trend(&e.sums[k], 0..9, 2.0).is_none());
        let heavy = |q: u32| { let v: Vec<_> = (0..20).map(|k| (k * 1000, if k == 19 { 110 } else { 100 }, if k == 19 { q } else { 1 }, true)).collect(); let mut e = engine(&tape(&v)); let k = e.sum(4); trend(&e.sums[k], 0..20, 2.0).unwrap().at(19 * SEC + SEC / 2) };
        assert!(heavy(1) < 103.0 && heavy(500) > 109.0);
        let mut m = Channel::default();
        m.run(&e.sums[k], &e.sig.slots, 30, 0.0);
        assert_eq!(m.exits, [(60 * SEC, 180, true)]);
        let mut p = Channel::default();
        for n in 1..=v.len() { let mut e = engine(&tape(&v[..n])); let k = e.sum(4); for _ in 0..2 { p.run(&e.sums[k], &e.sig.slots, 30, 0.0); } }
        assert_eq!((p.exits, p.now), (m.exits, m.now));
    }

    #[test]
    fn events_near_each_other_make_a_zone() {
        let ev = [(0, 100, 5, true), (SEC, 102, 5, true), (2 * SEC, 101, 7, false), (3 * SEC, 101, 1, true), (4 * SEC, 110, 9, true), (900 * SEC, 101, 1, true)];
        let z = zones(&ev, 3);
        assert_eq!(z.iter().map(|z| (z.lo, z.hi, z.n, z.vol, z.buy)).collect::<Vec<_>>(), [(100, 102, 3, 11, true), (101, 101, 1, 7, false), (110, 110, 1, 9, true), (101, 101, 1, 1, true)]);
    }

    #[test]
    fn executions_in_quick_succession_are_one() {
        let d = |ms: i64, px: i32, qty: u32, kind: Kind| Dark { ts: ms * 1_000_000, px, qty, buy: true, kind };
        let v = [d(0, 100, 1, Kind::Stop), d(100, 101, 3, Kind::Stop), d(150, 100, 2, Kind::Iceberg), d(200, 101, 2, Kind::Iceberg), d(900, 101, 1, Kind::Stop)];
        assert_eq!(join(v.iter(), 250_000_000).iter().map(|x| (x.0.qty, x.1)).collect::<Vec<_>>(), [(4, 100.75), (2, 100.0), (2, 101.0), (1, 101.0)]);
    }

    #[test]
    fn partners_of_a_symbol() {
        let d = crate::prof::def("arcticfox.hm_correlation");
        let mut lib = crate::chart::Library::default();
        lib.defs = vec![std::rc::Rc::new(d)];
        let mut s = lib.fresh("arcticfox.hm_correlation", 1).unwrap();
        assert_eq!(partners("correlation", &s.ins(), "ESH7-CME"), ["NQH7-CME"]);
        assert_eq!(partners("bm_overlay", &s.ins(), "GCG7-COMEX"), ["SIH7-COMEX"]);
        assert_eq!(partners("correlation", &s.ins(), "BTCUSDT-BINANCE"), ["ETHUSDT-BINANCE"]);
        s.set.texts.insert(0, "CLG7-NYMEX".into());
        assert_eq!(partners("correlation", &s.ins(), "ESH7-CME"), ["CLG7-NYMEX"]);
        assert_eq!(own_prices("7400 Resistance; 7350,25;x"), [(7400.0, "Resistance".to_string()), (7350.25, String::new())]);
    }

    #[test]
    fn the_age_of_a_level_ends_where_it_was_less_than_half_or_the_table_begins() {
        let mut g = Grid::new(1000, 0, 8, 0, 1, 3);
        g.col = 5;
        for (c, q) in [(4, 10.0), (3, 6.0), (2, 1.0)] { g.cells[c * 3 + 1] = q; }
        assert_eq!(since(&g, 1, 10), Some(3000));
        for c in 0..5 { g.cells[c * 3 + 1] = 10.0; }
        assert_eq!(since(&g, 1, 10), None);
    }
}
