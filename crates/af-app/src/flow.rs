use crate::chart::Chart;
use crate::data::Hub;
use crate::draw::{nice, Geo};
use crate::gauge;
use crate::heat::{self, Cx, Extras, Made, View};
use crate::model::*;
use crate::trade::{self, Trade};
use af_chart::heatmap::tape::{Balls, Clumps, Grid, Profile, Tape};
use af_core::{DepthUpdate, MdEvent, Nanos, Side};
use af_ui::gfx::lerp;
use af_ui::gl::Gl;
use af_ui::{rect, Align, Btn, Ev, Font, Hwnd, Rect, Rgb, THEME};
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

const SEC: Nanos = 1_000_000_000;
const SPANS: [(&str, f64); 6] = [("30s", 30.0), ("1m", 60.0), ("5m", 300.0), ("15m", 900.0), ("1h", 3600.0), ("4h", 14_400.0)];
const LEVELS: [(&str, f64); 5] = [("100", 100.0), ("300", 300.0), ("1K", 1000.0), ("3K", 3000.0), ("All", 0.0)];
const PARTS: [&str; 8] = ["Balls", "Price", "Walls", "Bid/Ask", "Volume", "CVD", "Profile", "Book"];
pub fn group(tick_px: f64, least: f64) -> i32 {
    [1, 2, 4, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2500, 5000].into_iter().find(|g| *g as f64 * tick_px >= least).unwrap_or(10_000)
}
const LINE: f64 = 8.5;
fn join(old: (i32, f64), tick_px: f64, step: i32, least: f64) -> i32 {
    if step as f64 * tick_px >= least { return step; }
    let mut m = 1;
    while m as f64 * tick_px * 10_000.0 < least && m < 10_000 { m *= 10; }
    let list = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10_000];
    let new = list.into_iter().map(|g| g * m).find(|g| g % step == 0 && *g as f64 * tick_px >= least).unwrap_or_else(|| step * group(tick_px * step as f64, least));
    let good = old.0 > 0 && old.0 % step == 0 && old.0 as f64 * tick_px >= least * 0.88;
    if good && (old.0 < new || old.1 == tick_px) { old.0 } else { new }
}
fn book_rows(book: [&BTreeMap<i64, u32>; 2], rows: (i32, i32), group: i32) -> BTreeMap<i32, [u64; 2]> {
    let (mut o, g) = (BTreeMap::<i32, [u64; 2]>::new(), group as i64);
    for (side, b) in book.into_iter().enumerate() { for (p, q) in b.range(rows.0 as i64 * g..(rows.1 as i64 + 1) * g) { o.entry(p.div_euclid(g) as i32).or_default()[side] += *q as u64; } }
    o
}
pub const SCHEMES: [&str; 3] = ["Blue to Red", "Ice", "Grey"];

pub fn palette(back: Rgb, scheme: usize) -> [Rgb; 256] {
    let stops: &[(f32, Rgb)] = match scheme {
        1 => &[(0.10, 0x0d2038), (0.35, 0x14507f), (0.60, 0x1fa3b8), (0.80, 0x8be8d8), (1.0, 0xffffff)],
        2 => &[(0.10, 0x1a1c20), (0.50, 0x6d727a), (1.0, 0xffffff)],
        _ => &[(0.05, 0x07142c), (0.20, 0x0c3a86), (0.38, 0x1f86d8), (0.50, 0x7cc9e6), (0.60, 0xf4e27a), (0.76, 0xffa019), (0.90, 0xf0461c), (1.0, 0xd01010)],
    };
    std::array::from_fn(|i| {
        let v = i as f32 / 255.0;
        let k = stops.iter().position(|s| s.0 >= v).unwrap_or(stops.len() - 1);
        let (a, b) = (if k == 0 { (0.0, back) } else { stops[k - 1] }, stops[k]);
        lerp(a.1, b.1, (v - a.0) / (b.0 - a.0).max(1e-6))
    })
}
pub fn percents(v: &FlowSet) -> (f32, f32) {
    let p = |x: f64| ((1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(2)) * 100.0) as f32;
    (p(v.low), p(v.high))
}
pub fn settle(old: &mut (f32, f32), new: (f32, f32), k: f32) {
    *old = if old.1 == 0.0 { new } else { (old.0 + (new.0 - old.0) * k, old.1 + (new.1 - old.1) * k) };
}

#[derive(Clone, Debug, PartialEq)]
enum Grab {
    None,
    Pan { x: i32, y: i32, right: Nanos, mid: f64, moved: bool },
    Time { x: i32, npp: f64 },
    Price { y: i32, ppt: f64 },
    Low,
    High,
    Dots,
    Order { tag: String, px: i64 },
    Anchor(u32),
    Border(usize),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    Live,
    Auto,
    Span(f64),
    Levels(f64),
    Goto(f64),
    Symbol(String),
    Part(usize),
    Scale,
    Dots,
    Order(String),
    Cancel(String),
    Press(u32, u32),
    Anchor(u32),
    Border(usize),
    Name(usize, usize),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    None,
    Used,
    Menu,
    Cancel(String),
    Move(String, i64),
    Order(i64, bool),
    Symbol(String),
    Press(u32, u32),
    Anchor(u32, Nanos),
    Heights(usize, usize, f32),
    Study(usize, usize),
}

struct Sifted {
    set: (String, String),
    tape: Tape,
    levels: [BTreeMap<i64, u32>; 2],
    since: Option<Nanos>,
    older: Option<u32>,
}
impl Sifted {
    fn run(&mut self, new: Made, whole: &Tape, now: Nanos) {
        match new {
            Made::Changes(all) => for (ts, bid, px, qty) in all {
                let side = &mut self.levels[!bid as usize];
                if qty > 0 { side.insert(px, qty); } else { side.remove(&px); }
                self.change(ts, if bid { Side::Buy } else { Side::Sell }, px, qty);
            },
            Made::Book(new) => {
                for (k, side) in [Side::Buy, Side::Sell].into_iter().enumerate() {
                    let gone = self.levels[k].keys().filter(|p| !new[k].contains_key(p)).map(|p| (*p, 0));
                    let other = new[k].iter().filter(|(p, q)| self.levels[k].get(p) != Some(q)).map(|(p, q)| (*p, *q));
                    for (px, qty) in gone.chain(other).collect::<Vec<_>>() { self.change(now, side, px, qty); }
                }
                self.levels = new;
            }
        }
        if !self.tape.is_empty() && self.older != Some(whole.made) {
            self.older = Some(whole.made);
            self.tape.prepend(whole.clone());
        }
    }
    fn change(&mut self, ts: Nanos, side: Side, px: i64, qty: u32) {
        self.since.get_or_insert(ts);
        self.tape.on_event(&MdEvent::Depth(DepthUpdate { sym: String::new().into(), ts, side, px, qty }));
    }
}

pub struct Flow {
    gl: Gl,
    grid: Option<Grid>,
    size: (usize, usize),
    clumps: Option<Clumps>,
    sifted: Option<Sifted>,
    balls: Option<Balls>,
    big: f32,
    walls: (Instant, Vec<(f64, u32, bool)>),
    npp: f64,
    npp_to: f64,
    ppt: f64,
    ppt_to: f64,
    s: f64,
    step: f64,
    whole: f64,
    suit: bool,
    right: Option<Nanos>,
    mid: f64,
    tick: f64,
    glide: bool,
    hold: (Option<(f32, Nanos)>, Option<(f32, f64)>),
    ends: (f32, f32),
    avg: f32,
    most: f32,
    looked: Instant,
    prof: Option<Profile>,
    pub extras: Extras,
    panes: Vec<(usize, Rect)>,
    at: Option<(i32, i32)>,
    grab: Grab,
    spots: Vec<(Rect, Spot)>,
    last: Instant,
    drawn: Instant,
    clock: Nanos,
    seen: (usize, usize, u32),
    fresh: bool,
    heat: Rect,
    scale: Rect,
    time: Rect,
    book: Rect,
    joined: (i32, f64),
    strip: Rect,
    scheme: (usize, Rgb),
    pub area: Rect,
    pub want: bool,
    pub shot: Option<af_ui::Canvas>,
    pub frame_ms: f32,
    pub tool: String,
}

pub fn lent_in(days: &[i64], left: Nanos, right: Nanos) -> bool {
    days.iter().any(|d| d * 86_400 * SEC <= right && (d + 1) * 86_400 * SEC > left)
}
pub fn lent_text() -> String {
    format!("Source: {}", af_core::store::LENT)
}

impl Flow {
    pub fn spot_at(&self, x: i32, y: i32) -> bool {
        self.spots.iter().any(|s| s.0.has(x, y))
    }
    pub fn geo(&self, r: Rect, right: Nanos, tick: f64, s: f32, back: Rgb) -> Geo {
        let half = r.h as f64 / 2.0 / self.ppt * tick;
        let m = self.mid * tick;
        Geo { r, lo: m - half, hi: m + half, log: false, inv: false, first: 0, end: 0, x0: 0.0, sp: 0.0, s, back, clock: Some((right, self.npp)) }
    }
    pub fn new(win: Hwnd, v: &FlowSet) -> Option<Flow> {
        let (t, s) = (Instant::now(), af_ui::sys::scale(win) as f64);
        let (npp, ppt) = (v.ms * 1e6 / s, if v.tick_px > 0.0 { v.tick_px * s } else { 10.0 * s });
        Some(Flow {
            gl: Gl::new(win)?, grid: None, size: (0, 0), clumps: None, sifted: None, balls: None, big: 0.0, walls: (t, vec![]), npp, npp_to: npp, ppt, ppt_to: ppt, s, step: 1.0, whole: 1000.0, suit: v.tick_px <= 0.0, right: None, mid: f64::NAN, tick: 0.0, glide: false, hold: (None, None), ends: (0.0, 0.0), avg: 0.0, most: 0.0,
            looked: t, prof: None, extras: Extras::default(), panes: vec![], at: None, grab: Grab::None, spots: vec![], last: t, drawn: t, seen: (0, 0, 0), fresh: true, clock: 0, heat: Rect::default(), scale: Rect::default(), time: Rect::default(), book: Rect::default(), joined: (0, 0.0), strip: Rect::default(),
            scheme: (usize::MAX, 0), area: Rect::default(), want: false, shot: None, frame_ms: 0.0, tool: String::new(),
        })
    }
    pub fn back(&self) -> Option<Nanos> {
        self.right.map(|r| r - (self.heat.w as f64 * self.npp) as i64)
    }
    pub fn touch(&mut self) {
        self.fresh = true;
    }
    fn live(&self) -> bool {
        self.right.is_none()
    }
    pub fn price(&self, y: f32) -> f64 {
        self.mid + ((self.heat.y + self.heat.h / 2) as f32 - y) as f64 / self.ppt
    }

    fn table(&mut self, hub: &Hub, tape: &Tape, left: Nanos, right: Nanos, now: Nanos, lo: f64, hi: f64) {
        let dt = ((self.npp_to / 1000.0).ceil().max(1.0) as u64).next_power_of_two() as i64 * 1000;
        let step = hub.step();
        let group = step * group(self.ppt_to * step as f64, 1.5);
        let until = now.min(right + (right - left) / 4);
        let want = left.max(tape.first().unwrap_or(now)).min(until) / dt - 1;
        let good = self.grid.as_ref().is_some_and(|g| g.dt == dt && g.group == group && !g.stale(tape) && g.p0 as f64 <= lo && (g.p0 + g.rows as i32 * g.group) as f64 >= hi && g.from <= want && want > g.col.max(until / dt) - g.cols as i64);
        if !good {
            let from = left - (right - left) / 4;
            let cols = (((until - from) / dt + self.heat.w as i64).clamp(512, 8192) as usize).next_power_of_two();
            let span = hi - lo;
            let p0 = ((lo - span * 0.5) / group as f64).floor() as i32 * group;
            self.grid = Some(Grid::new(dt, from, cols, p0, group, ((span * 2.0) / group as f64) as usize + 4));
        }
        let g = self.grid.as_mut().unwrap();
        let (n, rows) = (g.cols as i64, g.rows);
        let new = g.run(tape, until);
        if !good {
            if self.size != (rows, g.cols) { self.size = (rows, g.cols); self.gl.map_size(rows, g.cols); }
            self.gl.map_cols(0, &g.cells);
        } else if let Some((a, b)) = new {
            let mut c = a;
            while c <= b {
                let i = c.rem_euclid(n);
                let len = (n - i).min(b - c + 1);
                self.gl.map_cols(i as usize, &g.cells[i as usize * rows..(i + len) as usize * rows]);
                c += len;
            }
        }
        if let Some((_, b)) = new { self.gl.map_cols((b + 1).rem_euclid(n) as usize, g.column(b)); }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ch: &mut Chart, hubs: &HashMap<String, Hub>, tr: &Trade, set: &Settings, others: &[Drawing], area: Rect, s: f32, active: bool) {
        let t0 = Instant::now();
        let own = ch.replay.as_ref().map(|r| r.hub.clone());
        let Some(hub) = own.as_deref().or_else(|| hubs.get(&ch.set.symbol)) else { return };
        set_unit(ch.set.vol_unit);
        if self.tick != ch.set.tick {
            if self.tick > 0.0 {
                let k = self.tick / ch.set.tick;
                (self.mid, self.ppt, self.ppt_to, self.hold, self.fresh) = (self.mid * k, self.ppt / k, self.ppt_to / k, (None, None), true);
                self.walls.1.clear();
            }
            self.tick = ch.set.tick;
        }
        let seen = (hub.tape.len(), hub.tape.deals.len(), hub.tape.made);
        let moving = (self.npp / self.npp_to - 1.0).abs() > 1e-3 || (self.ppt / self.ppt_to - 1.0).abs() > 1e-3 || self.glide;
        let wait = if self.fresh || moving || area != self.area { 0.0 } else if self.live() && (hub.live || seen != self.seen) { (self.npp * 0.5 / 1e9).clamp(0.0, 0.04) } else if seen != self.seen { 0.04 } else { return };
        if (t0 - self.drawn).as_secs_f64() < wait - 0.005 { return; }
        (self.seen, self.fresh, self.area, self.drawn) = (seen, false, area, t0);
        let gone = (t0 - self.last).as_secs_f64();
        let ease = 1.0 - (-gone.min(0.1) * 16.0).exp();
        self.last = t0;
        let (to, on) = (hub.clock(), self.clock + (gone * 1e9) as i64);
        self.clock = if !hub.live || (to - on).abs() > SEC / 2 { to } else { on + ((to - on) as f64 * (gone * 2.0).min(1.0)) as i64 };
        let v = ch.set.view.clone();
        let gfx = if ch.set.own_gfx { ch.set.gfx.shown() } else { set.gfx.shown() };
        let (up, down) = (gfx.up, gfx.down);
        let px = |v: f32| (v * s).round() as i32;
        let (num, small, bold) = (Font { face: "Bahnschrift", px: px(12.0), weight: 400 }, Font { face: "Segoe UI", px: px(12.0), weight: 400 }, Font { face: "Segoe UI Semibold", px: px(12.0), weight: 600 });
        let (small, axis) = (gfx.fonts.names.on(small, s), gfx.fonts.scale.on(num, s));
        let back = if af_ui::luma(gfx.background) > 0.5 { 0x0a0f1c } else { lerp(gfx.background, 0, 0.45) };

        let mut a = rect(0, 0, area.w, area.h);
        let bar = a.top(px(30.0));
        let foot = a.bottom(px(20.0));
        let tick = ch.set.tick;
        let format = ch.set.format;
        let price = |p: f64| show(p * tick, format);
        let last = hub.last.as_ref().map(|l| l.px as f64).or(ch.s.bars.last().map(|b| b.c as f64)).or(hub.tape.deals.back().map(|d| d.px as f64));
        self.gl.begin(area, back);
        let wide = self.gl.text_w(&price(last.unwrap_or(1000.0)), num) + px(18.0);
        if ch.heights.len() < 12 { ch.heights = (0..12).map(|k| if k == 0 { 3.0 } else { 1.0 }).collect(); }
        let regions = gauge::regions(ch);
        let share = |r: usize| ch.heights[(r - 1).min(11)].max(0.05);
        let (sum, whole) = (share(1) + regions.iter().map(|r| share(*r)).sum::<f32>(), a.h);
        let mut below: Vec<(usize, Rect)> = regions.iter().rev().map(|r| (*r, a.bottom((whole as f32 * share(*r) / sum) as i32))).collect();
        below.reverse();
        let scale = a.right(wide.max(px(64.0)));
        let book = a.right(if v.book { px(104.0) } else { 0 });
        let prof = a.right(if v.profile { px(88.0) } else { 0 });
        let dom = a.right((px(gauge::wide(ch))).min(a.w * 2 / 3));
        let heat = a;
        for p in &mut below { p.1.w = heat.w; }
        self.panes = below;
        let time = rect(heat.x, foot.y, heat.w, foot.h);
        (self.heat, self.scale, self.time, self.book) = (heat, scale, time, book);
        self.spots.clear();
        if self.scheme != (v.scheme, back) { self.scheme = (v.scheme, back); self.gl.palette(&palette(back, v.scheme)); }
        self.gl.dot_colors(up, down);

        let now = self.clock;
        if self.suit && ch.loaded && !ch.s.is_empty() {
            let q = &ch.s.bars[ch.s.len().saturating_sub(15)..];
            let (top, low) = q.iter().fold((i64::MIN, i64::MAX), |m, b| (m.0.max(b.h), m.1.min(b.l)));
            self.ppt_to = (heat.h as f64 / ((top - low) as f64 * 2.5).max(300.0 * hub.step() as f64)).clamp(0.0005, 10.0 * s as f64);
            (self.ppt, self.suit) = (self.ppt_to, false);
        }
        for (x, to) in [(&mut self.npp, self.npp_to), (&mut self.ppt, self.ppt_to)] { *x *= (to / *x).powf(ease); if (*x / to - 1.0).abs() < 1e-3 { *x = to; } }
        let (w, h, cy) = (heat.w.max(1) as f64, heat.h.max(1) as f64, heat.y as f64 + heat.h as f64 / 2.0);
        if let (Some(r), Some((x, t))) = (&mut self.right, self.hold.0) { *r = t + ((heat.r() as f32 - x) as f64 * self.npp) as i64; }
        if let Some((y, p)) = self.hold.1 { self.mid = p - (cy - y as f64) / self.ppt; }
        if self.npp == self.npp_to { self.hold.0 = None; }
        if self.ppt == self.ppt_to { self.hold.1 = None; }
        let best = hub.bid().zip(hub.ask()).map(|(b, a)| (b.0, a.0));
        self.step = hub.step() as f64;
        if let Some(p) = best.map(|b| (b.0 + b.1) as f64 / 2.0).or(last) {
            let half = h / 2.0 / self.ppt;
            if self.mid.is_nan() || v.auto && (p - self.mid).abs() > half * 4.0 { self.mid = p; }
            if v.auto && self.grab == Grab::None {
                if (p - self.mid).abs() > half * 0.5 { self.glide = true; }
                if self.glide { self.mid += (p - self.mid) * ease * 0.5; self.glide = (p - self.mid).abs() > half * 0.03; }
            } else { self.glide = false; }
        }
        if self.mid.is_nan() { self.mid = 0.0; }
        let (npp, ppt, mid) = (self.npp, self.ppt, self.mid);
        let right = self.right.unwrap_or(now + (w * 0.10 * npp) as i64);
        let left = right - (w * npp) as i64;
        let xt = move |t: Nanos| heat.r() as f32 - ((right - t) as f64 / npp) as f32;
        let yp = move |p: f64| (cy - (p - mid) * ppt) as f32;
        let (lo, hi) = (mid - h / 2.0 / ppt, mid + h / 2.0 / ppt);

        let (wide, ext) = (w * npp.max(self.npp_to), h / ppt.min(self.ppt_to));
        let made = self.extras.run_engines(ch, hub, hubs);
        let want = made.as_ref().map(|m| (ch.set.symbol.clone(), m.0.clone()));
        if self.sifted.as_ref().map(|s| &s.set) != want.as_ref() {
            self.sifted = want.map(|set| Sifted { set, tape: Tape::default(), levels: Default::default(), since: None, older: None });
            self.grid = None;
        }
        let mut sifted = self.sifted.take();
        if let (Some(s), Some(m)) = (&mut sifted, made) { s.run(m.1, &hub.tape, now); }
        if self.extras.catching { self.grid = None; self.fresh = true; }
        self.table(hub, sifted.as_ref().map_or(&hub.tape, |s| &s.tape), right - wide as i64, right, now, mid - ext / 2.0, mid + ext / 2.0);
        self.sifted = sifted;
        let g = self.grid.as_ref().unwrap();
        let (dt, rows) = (g.dt, |p: f64| ((p + 0.5 - g.p0 as f64) / g.group as f64) as f32);
        let view = View { r: heat, left, right, now, npp, ppt, mid, s, step: hub.step(), group: g.group };
        let (c0, c1) = ((left / dt).max(g.from), (now.min(right) / dt).min(g.col));
        if self.ends.1 == 0.0 || (t0 - self.looked).as_millis() > 100 {
            self.looked = t0;
            let (a, b) = percents(&v);
            if let Some(q) = g.spread(c0, c1, rows(lo).max(0.0) as usize, rows(hi).max(0.0) as usize + 1, a, b) { settle(&mut self.ends, q, 0.25); }
        }
        let cut = (self.ends.0, self.ends.1.max(self.ends.0 + 1.0));
        self.gl.cut(cut.0, cut.1, 0.85);
        self.gl.clip(heat);
        let base = c0.max(0).div_euclid(g.cols as i64) * g.cols as i64;
        let col = |t: Nanos| ((t - base * dt) as f64 / dt as f64) as f32;
        let (ta, tb) = (left.max(g.from * dt), now.min(right));
        let (y0, hh) = (heat.y as f32, heat.h as f32);
        if tb > ta { self.gl.map(xt(ta), y0, xt(tb) - xt(ta), hh, col(ta), col(tb), rows(lo), rows(hi), 1.0); }
        if let Some(t) = self.sifted.as_ref().and_then(|s| s.since).filter(|t| *t > left && *t < right) {
            self.gl.area(xt(t), y0, s.max(1.0), hh, 0xffe066, 0.55);
            self.gl.text((xt(t) + 4.0 * s) as i32, (y0 + 14.0 * s) as i32, "filtered from here", small, 0xffe066);
        }
        if right > now && now >= left {
            let c = col(g.col * dt) + 0.5;
            self.gl.map(xt(now), y0, heat.r() as f32 - xt(now), hh, c, c, rows(lo), rows(hi), 1.0);
            self.gl.area(xt(now), y0, heat.r() as f32 - xt(now), hh, 0, 0.35);
            self.gl.area(xt(now), y0, s.max(1.0), hh, 0xffffff, 0.28);
        }

        const STEPS: [i64; 26] = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10_000, 15_000, 30_000, 60_000, 120_000, 300_000, 600_000, 900_000, 1_800_000, 3_600_000, 7_200_000, 14_400_000, 28_800_000, 86_400_000];
        let step = STEPS.into_iter().find(|m| *m as f64 * 1e6 / npp >= 104.0 * s as f64).unwrap_or(86_400_000) * 1_000_000;
        let zone = ch.set.zone(set.zone);
        let clock = |t: Nanos, fine: bool| {
            let l = t.div_euclid(SEC) + af_chart::time::offset(zone, t);
            let d = l.rem_euclid(86_400);
            let hm = format!("{:02}:{:02}", d / 3600, d / 60 % 60);
            if fine || step < SEC { format!("{hm}:{:02}.{:03}", d % 60, t.rem_euclid(SEC) / 1_000_000) } else if step < 60 * SEC { format!("{hm}:{:02}", d % 60) } else { hm }
        };
        let mut t = left.div_euclid(step) * step + step;
        while t < right {
            let x = xt(t);
            let mut y = heat.y;
            while y < heat.b() && gfx.grid != af_ui::NONE { self.gl.area(x, y as f32, 1.0, px(2.0) as f32, 0xffffff, 0.16 * gfx.left("grid")); y += px(8.0); }
            t += step;
        }

        if !ch.set.hide_studies {
            let geo = self.geo(heat, right, tick, s, back);
            let n = ch.s.len();
            let seen = |x: i32| ch.index_of(geo.time(x as f32)).max(0.0) as usize;
            let (first, end) = (seen(heat.x).min(n), (seen(heat.r()) + 1).min(n));
            if (ch.lay.first, ch.lay.end) != (first, end) { (ch.lay.first, ch.lay.end) = (first, end); ch.redo_visible(); }
            let old = self.gl.clip(heat);
            let edge = |i: f32| geo.tx(ch.time_at(i as f64));
            for st in ch.studies.iter().filter(|s| !s.set.hide && s.set.region.max(1) == 1) {
                if st.def.id == crate::gex::GEX { crate::gex::strikes(&mut self.gl, &geo, st); }
                if crate::opt::text(&st.def.id).is_some() { crate::opt::under_heat(&mut self.gl, &geo, ch, &st.def.id, &st.ins(), &st.out.gex.show, &edge); }
                if crate::prof::is_vbp(&st.def.id) { crate::prof::vbp(&mut self.gl, &geo, ch, st, &edge); }
                if st.def.id == crate::prof::TPO {
                    let vol = ch.studies.iter().find(|s| s.def.id == crate::prof::VBP && !s.set.hide && s.ins().pick(33) == 4).map(|s| s.ins());
                    let cols = crate::prof::tpo_cols_time(&st.ins(), &st.out.tpo, &geo, vol.is_some(), &edge);
                    crate::prof::tpo_draw(&mut self.gl, &geo, &st.ins(), &st.out.tpo, &cols, &ch.s, tick, ch.set.format, vol.as_ref());
                }
            }
            self.gl.clip(old);
        }

        let named: Vec<(usize, Vec<(String, Rgb)>, i32)> = ch.studies.iter().enumerate().filter(|(_, q)| !ch.set.hide_studies && q.set.show_name && q.set.region.max(1 + (heat::text(&q.def.id).is_some_and(|t| t.2) as usize)) == 1).map(|(k, st)| {
            let t = st.name();
            let mut words = vec![(t.strip_prefix("Heatmap: ").map_or(t.clone(), String::from), if st.set.hide { THEME.faint } else { THEME.dim })];
            if !st.set.hide && st.set.show_values && !st.def.native {
                for (j, b) in st.set.subs.iter().take(st.def.subs.len()).enumerate().filter(|(_, b)| b.in_line && !matches!(b.style, 5 | crate::chart::VISIBLE)) { if let Some(q) = st.arr(j).get(..ch.s.len().min(st.arr(j).len())).and_then(|q| q.last()).filter(|q| q.is_finite()) { words.push((show(*q, crate::draw::fmt(ch, st)), b.color)); } }
            }
            let w: i32 = words.iter().map(|(t, _)| self.gl.text_w(t, small) + px(7.0)).sum();
            (k, words, w)
        }).collect();
        let block = rect(heat.x + px(4.0), heat.y + px(32.0), named.iter().map(|n| n.2 + px(4.0)).max().unwrap_or(0), named.len() as i32 * px(17.0));
        let mut corner = [px(34.0) + named.len() as i32 * px(17.0), px(8.0), px(8.0), px(8.0)];
        let inset = if v.walls && self.live() { px(160.0) } else { 0 };
        let mut extras = std::mem::take(&mut self.extras);
        if !ch.set.hide_studies {
            extras.prepare(ch, hub, now);
            let mut cx = Cx { gl: &mut self.gl, v: view, ch: &*ch, hub, hubs, tr, grid: self.grid.as_ref().unwrap(), back, at: self.at, spots: &mut self.spots, corner, inset, names: block, panels: vec![] };
            extras.draw(&mut cx, 0);
            gauge::overlay(&mut cx);
            corner = cx.corner;
        }

        let wide = (7.0 * s as f64 * self.npp_to / dt as f64).max(1.0) as u64;
        let ddt = dt * wide.next_power_of_two() as i64;
        let first = left - (right - left) / 4;
        if !self.clumps.as_ref().is_some_and(|c| c.dt == ddt && !c.stale(&hub.tape) && c.from <= left.max(hub.tape.first().unwrap_or(left)).div_euclid(ddt) * ddt) { self.clumps = Some(Clumps::new(ddt, first, &hub.tape)); self.avg = 0.0; self.most = 0.0; }
        self.clumps.as_mut().unwrap().run(&hub.tape);
        let clumps = self.clumps.as_ref().unwrap();
        let (n0, n1) = (left.div_euclid(ddt), right.div_euclid(ddt));
        let k = clumps.v.partition_point(|c| c.n < n0);
        let seen = || clumps.v.iter().skip(k).take_while(|c| c.n <= n1);
        let (mut sum, mut cnt, mut most) = (0u64, 0u32, 0u64);
        for c in seen() { let q = c.vol[0] + c.vol[1]; (sum, cnt, most) = (sum + q, cnt + 1, most.max(q)); }
        let calm = |old: f32, new: f32| if old == 0.0 { new } else { old + (new - old) * (ease as f32 * 0.4) };
        (self.avg, self.most) = (calm(self.avg, sum as f32 / cnt.max(1) as f32), calm(self.most, most as f32));
        let vol = rect(heat.x, heat.b() - (heat.h as f32 * 0.14) as i32, heat.w, (heat.h as f32 * 0.14) as i32);
        if v.volume && most > 0 {
            let bw = (ddt as f64 / npp) as f32;
            for c in seen() {
                let (x, k) = (xt(c.n * ddt), (vol.h - px(12.0)) as f32 / self.most.max(1.0));
                let (sell, buy) = (c.vol[0] as f32 * k, c.vol[1] as f32 * k);
                self.gl.area(x, vol.b() as f32 - sell, (bw - 1.0).max(1.0), sell, down, 0.62);
                self.gl.area(x, vol.b() as f32 - sell - buy, (bw - 1.0).max(1.0), buy, up, 0.62);
            }
            let x = self.gl.old.iter().filter(|p| p.x < vol.x + px(20.0) && p.b() > vol.y && p.y < vol.y + px(15.0)).map(|p| p.r()).fold(vol.x, i32::max) + px(6.0);
            self.gl.text(x, vol.y, &format!("Volume, highest {}", bigv(most as f64)), small, THEME.dim);
        }
        if v.cvd && cnt > 1 {
            let (mut d, mut pts) = (0i64, vec![]);
            for c in seen() { d += c.vol[1] as i64 - c.vol[0] as i64; pts.push((xt(c.n * ddt + ddt / 2), d as f32)); }
            let (a, b) = pts.iter().fold((0f32, 0f32), |m, p| (m.0.min(p.1), m.1.max(p.1)));
            let y = |q: f32| vol.b() as f32 - px(4.0) as f32 - (q - a) / (b - a).max(1.0) * (vol.h - px(20.0)) as f32;
            for p in pts.windows(2) { self.gl.line(p[0].0, y(p[0].1), p[1].0, y(p[1].1), 1.6 * s, 0xf5e663, 0.95); }
            if let Some(p) = pts.last() { self.gl.text((p.0 as i32 + px(6.0)).min(heat.r() - px(60.0)), y(p.1) as i32 - px(8.0), &format!("{:+}", d), num, 0xf5e663); }
        }

        if v.quotes {
            let th = (1.6 * s).max(1.0);
            let two = ppt * hub.step() as f64 >= 1.2;
            let mut old: Option<(f32, f32)> = None;
            let mut start: Option<(i64, (i32, i32))> = None;
            for c in c0..=c1 + 1 {
                let b = if c <= c1 { g.best_at(c) } else { (i32::MIN, 0) };
                if start.is_some_and(|q| q.1 == b) { continue; }
                if let Some((from, (bid, ask))) = start.filter(|q| q.1 != (0, 0)) {
                    let (x0, x1) = (xt((from * dt).max(left)), xt((c * dt).min(tb)));
                    let y = if two { (yp(bid as f64), yp(ask as f64)) } else { let m = yp((bid + ask) as f64 / 2.0); (m, m) };
                    for (y, q, col) in [(y.0, old.map(|o| o.0), up), (y.1, old.map(|o| o.1), down)].into_iter().take(1 + two as usize) {
                        let col = if two { col } else { 0xffffff };
                        self.gl.area(x0, y - th / 2.0, (x1 - x0).max(th), th, col, 0.95);
                        if let Some(q) = q.filter(|q| (q - y).abs() > th) { self.gl.area(x0 - th / 2.0, q.min(y), th, (q - y).abs(), col, 0.95); }
                    }
                    old = Some(y);
                } else { old = None; }
                start = Some((c, b));
            }
        }

        let bdt = dt * ((2.5 * s as f64 * self.npp_to / dt as f64).max(1.0) as u64).next_power_of_two() as i64;
        let near = 3.0 * s as f64 / self.ppt_to;
        let reach = if near < hub.step() as f64 { 0 } else { (near as u64).next_power_of_two() as i64 };
        if !self.balls.as_ref().is_some_and(|b| b.dt == bdt && b.reach == reach && !b.stale(&hub.tape) && b.from <= left.max(hub.tape.first().unwrap_or(left)).div_euclid(bdt) * bdt) { self.balls = Some(Balls::new(bdt, reach, first, &hub.tape)); }
        self.balls.as_mut().unwrap().run(&hub.tape);
        let balls = self.balls.as_ref().unwrap();
        if v.price {
            let th = (1.4 * s).max(1.0);
            let k = balls.line.partition_point(|l| l.0 < left).saturating_sub(1);
            let mut old: Option<(f32, f32)> = None;
            let seen: Vec<_> = balls.line.iter().skip(k).take_while(|l| l.0 <= right).copied().collect();
            for (t, p) in seen.iter().copied().chain(seen.last().map(|l| (now.min(right), l.1))) {
                let (x, y) = (xt(t.max(left)), yp(p as f64));
                if let Some((x0, y0)) = old {
                    self.gl.area(x0, y0 - th / 2.0, (x - x0).max(th), th, 0xffffff, 0.72);
                    if (y - y0).abs() > th { self.gl.area(x - th / 2.0, y.min(y0), th, (y - y0).abs(), 0xffffff, 0.72); }
                }
                old = Some((x, y));
            }
        }
        if v.dots {
            let k = balls.v.partition_point(|b| b.ts < left);
            let seen = || balls.v.iter().skip(k).take_while(|b| b.ts <= right);
            let big = seen().map(|b| b.vol).max().unwrap_or(0) as f32;
            self.big = if self.big == 0.0 || big == 0.0 { big } else { self.big + (big - self.big) * ease as f32 * if big > self.big { 0.8 } else { 0.15 } };
            let full = (17.0 * s * v.dot_size as f32).min(heat.h as f32 / 5.0);
            for b in seen().filter(|b| b.vol as f64 >= v.dot_min) {
                let r = (full * (b.vol as f32 / self.big.max(1.0)).min(1.2).sqrt()).max(1.5 * s);
                self.gl.dot(xt(b.ts), yp(b.px), r, if b.buy { 1.0 } else { 0.0 }, 0.94);
            }
        }

        if !ch.set.hide_studies {
            let mut cx = Cx { gl: &mut self.gl, v: view, ch: &*ch, hub, hubs, tr, grid: self.grid.as_ref().unwrap(), back, at: self.at, spots: &mut self.spots, corner, inset, names: block, panels: vec![] };
            extras.draw(&mut cx, 1);
            corner = cx.corner;
        }

        let geo = self.geo(heat, right, tick, s, back);
        ch.lay.geos = vec![(1, Geo { r: rect(heat.x + area.x, heat.y + area.y, heat.w, heat.h), ..geo })];
        if !ch.set.hide_studies {
            let old = self.gl.clip(heat);
            let bar_x = |i: f32| geo.tx(ch.time_at(i as f64));
            for behind in [true, false] { for st in ch.studies.iter().filter(|s| !s.set.hide && s.set.region.max(1) == 1) { crate::draw::draws_with(&mut self.gl, &geo, st, behind, &bar_x); } }
            for st in ch.studies.iter().filter(|s| s.def.id == crate::big::BIG && !s.set.hide && s.set.region.max(1) == 1) { crate::big::draw(&mut self.gl, &geo, &st.ins(), &st.out.big, &ch.s, tick, ch.set.format, ch.s.opts.sess.zone, self.at); }
            self.gl.clip(old);
        }
        if !ch.set.hide_drawings {
            let old = self.gl.clip(heat);
            for d in ch.drawings.iter().filter(|d| ch.shows(d) && d.region.max(1) == 1).chain(others.iter().filter(|d| !d.hidden || ch.set.show_hidden)) { crate::tools::draw(&mut self.gl, ch, &geo, None, d, ch.view.sel == Some(d.id)); }
            if !self.tool.is_empty() && !ch.view.pts.is_empty() {
                if let Some(p) = crate::tools::point(ch, ch.view.at, set.snap_new) {
                    let mut d = Drawing { tool: self.tool.clone(), region: 1, pts: ch.view.pts.clone(), style: crate::tools::style(set, &self.tool), ..Default::default() };
                    d.pts.push(p);
                    crate::tools::draw(&mut self.gl, ch, &geo, None, &d, true);
                }
            }
            self.gl.clip(old);
        }

        if v.walls && self.live() {
            if self.walls.0.elapsed().as_millis() > 300 || self.walls.1.is_empty() {
                let mid = best.map_or(last.unwrap_or(0.0), |b| (b.0 + b.1) as f64 / 2.0);
                let mut w = vec![];
                let [bids, asks] = self.sifted.as_ref().map_or([&hub.bids, &hub.asks], |s| [&s.levels[0], &s.levels[1]]);
                for (ask, book) in [(false, bids), (true, asks)] {
                    let mut q: Vec<(u32, i64)> = book.iter().filter(|(p, _)| (**p as f64 - mid).abs() < mid.abs() * 0.2).map(|(p, q)| (*q, *p)).collect();
                    q.sort_unstable_by(|a, b| b.cmp(a));
                    w.extend(q.iter().take(3).map(|(q, p)| (*p as f64, *q, ask)));
                }
                self.walls = (t0, w);
                let mut far: Vec<i64> = hub.bids.keys().chain(hub.asks.keys()).map(|p| (*p as f64 - mid).abs() as i64).collect();
                if far.len() > 20 { let k = far.len() * 49 / 50; self.whole = *far.select_nth_unstable(k).1 as f64 * 2.1; }
            }
            let (mut above, mut below) = (0, 0);
            let mut w = self.walls.1.clone();
            w.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut taken = self.gl.old.clone();
            let under = w.iter().filter(|x| x.0 < lo).count() as i32;
            for (p, q, ask) in w {
                let col = if ask { down } else { up };
                let (y, out) = (yp(p), !(lo..=hi).contains(&p));
                let t = format!("{}{}   {}", if p > hi { "\u{25B2} " } else if p < lo { "\u{25BC} " } else { "" }, price(p), bigv(q as f64));
                let tw = self.gl.text_w(&t, num) + px(12.0);
                let row = px(18.0);
                let y = if p > hi { above += 1; heat.y + px(4.0) + (above - 1) * (row + px(2.0)) } else if p < lo { below += 1; vol.y - (under + 1 - below) * (row + px(2.0)) } else { (y as i32 - row / 2).min(heat.b() - row).max(heat.y) };
                let mut r = rect(heat.r() - tw - px(6.0), y, tw, row);
                while let Some(q) = taken.iter().find(|q| q.and(r).w > 0 && q.and(r).h > 0) { r.x = q.x - tw - px(4.0); }
                taken.push(r);
                self.gl.fixed.push(r);
                self.gl.fill(r, 0x0b1118, 0.80);
                self.gl.area(r.x as f32, r.y as f32, 2.0 * s, r.h as f32, col, 1.0);
                self.gl.text_in(r, &t, num, col, Align::Center);
                if out { self.spots.push((r, Spot::Goto(p))); }
            }
        }

        self.gl.texts();

        let dashed = |gl: &mut Gl, y: f32, q: Rgb, a: f32| { let mut x = heat.x; while x < heat.r() { gl.area(x as f32, y - s * 0.6, px(5.0) as f32, 1.2 * s, q, a); x += px(9.0); } };
        let ruled = |gl: &mut Gl, y: f32, q: Rgb, (w, l): (f32, u32), a: f32| match l {
            _ if q == af_ui::NONE => {}
            9 if w == 1.2 => dashed(gl, y, q, a),
            l => {
                let w = (w * s).max(1.0);
                let l = if l == 9 { 1 } else { l };
                let mut x = heat.x as f32;
                for k in (0usize..).take(20_000) {
                    if x >= heat.r() as f32 { break; }
                    let part: &[f32] = match l { 1 => &[6.0, 4.0], 2 => &[1.5, 3.0], 3 => &[6.0, 3.0, 1.5, 3.0], 4 => &[6.0, 3.0, 1.5, 3.0, 1.5, 3.0], _ => &[f32::MAX] };
                    let n = (part[k % part.len()] * w).min(heat.r() as f32 - x);
                    if k % 2 == 0 { gl.area(x, y - w / 2.0, n, w, q, a); }
                    x += n;
                }
            }
        };
        if let Some(p) = last { ruled(&mut self.gl, yp(p), gfx.tint_or("last_line", 0xffffff), gfx.stroke("last_line", 1.2, 9), if gfx.own("last_line").is_some() { 0.9 } else { 0.35 }); }
        let mut taken: Vec<af_ui::Rect> = vec![];
        for st in ch.studies.iter().filter(|s| !s.set.hide && !ch.set.hide_studies) {
            let own = if st.def.id == crate::gex::GEX { crate::gex::lines(st, ch.set.format) } else { crate::opt::lines(&st.def.id, &st.ins(), &st.out.gex.show) };
            for (p, sb, t) in own {
                let y = yp(p / tick);
                dashed(&mut self.gl, y, sb.color, 0.9);
                let ty = y as i32 - px(17.0);
                let x = if block.w > 0 && ty + px(16.0) > block.y && ty < block.b() { block.r() + px(6.0) } else { heat.x + px(8.0) };
                let mut z = rect(x, ty, self.gl.text_w(&t, small) + px(10.0), px(15.0));
                while let Some(q) = taken.iter().find(|q| q.and(z).w > 0 && q.and(z).h > 0) { z.x = q.r(); }
                if z.r() > heat.r() { continue; }
                self.gl.text(z.x, ty, &t, small, sb.color);
                taken.push(z);
            }
        }
        let sym = ch.trade_symbol();
        if ch.set.show_orders {
            for o in tr.working(&sym).filter(|o| tr.shows(&o.client_tag, ch.key, ch.set.own_orders)) {
                let Some(p) = trade::price(o) else { continue };
                let p = match &self.grab { Grab::Order { tag, px } if *tag == o.client_tag => *px, _ => p };
                let (key, base) = crate::draw::order_key(tr, o);
                let (y, q) = (yp(p as f64), gfx.tint(key));
                let (w, l) = gfx.stroke(base, 1.2, 9);
                if q == af_ui::NONE { continue; }
                ruled(&mut self.gl, y, q, gfx.stroke(key, w, l), 0.95);
                let t = format!("{} {} {}   \u{2715}", if o.req.side == Side::Buy { "Buy" } else { "Sell" }, tr.kind(o), o.req.qty - o.filled);
                let tw = self.gl.text_w(&t, num) + px(12.0);
                let mut r = rect(heat.r() - tw - px(8.0), y as i32 - px(9.0), tw, px(18.0));
                while let Some(o) = self.spots.iter().find(|s| matches!(s.1, Spot::Order(_)) && s.0.and(r).w > 0 && s.0.and(r).h > 0).filter(|_| r.x > heat.x + tw) { r.x = o.0.x - tw - px(4.0); }
                self.gl.fill(r, q, 1.0);
                self.gl.text_in(r, &t, num, 0x0b1118, Align::Center);
                self.gl.fixed.push(r);
                self.spots.push((r, Spot::Order(o.client_tag.clone())));
                self.spots.push((rect(r.r() - px(20.0), r.y, px(20.0), r.h), Spot::Cancel(o.client_tag.clone())));
            }
            if let Some(p) = tr.position(&sym).filter(|p| p.net_qty != 0) {
                let key = if p.open_pnl >= 0.0 { "pos_up" } else { "pos_down" };
                let (y, q) = (yp(p.avg_px), gfx.tint(key));
                ruled(&mut self.gl, y, q, gfx.stroke(key, 1.2, 0), 0.9);
                let t = format!("{}@{}  P/L {}", p.net_qty, price(p.avg_px), tr.pl_text(p, ch.set.pl_format, tick, ch.set.tick_value));
                let mut r = rect(heat.x + px(8.0), y as i32 - px(9.0), self.gl.text_w(&t, num) + px(12.0), px(18.0));
                while let Some(p) = self.gl.old.iter().find(|p| p.and(r).w > 0 && p.and(r).h > 0) { r.x = p.r() + px(6.0); }
                self.gl.fixed.push(r);
                self.gl.fill(r, q, 1.0);
                self.gl.text_in(r, &t, num, 0x0b1118, Align::Center);
            }
        }

        if !ch.set.hide_studies {
            let mut cx = Cx { gl: &mut self.gl, v: view, ch: &*ch, hub, hubs, tr, grid: self.grid.as_ref().unwrap(), back, at: self.at, spots: &mut self.spots, corner, inset, names: block, panels: vec![] };
            extras.draw(&mut cx, 2);
            cx.gl.texts();
            crate::news::draw(&mut *cx.gl, &geo, cx.ch, block, now, &|t| geo.tx(t));
            let bars = &cx.ch.s.bars;
            crate::regime::draw(&mut *cx.gl, &geo, cx.ch, block, &|b| geo.tx(bars.get(b).map_or(now, |b| b.ts)));
            let mdl = Font { face: "Segoe MDL2 Assets", px: px(10.0), weight: 400 };
            for (n, (k, words, w)) in named.iter().enumerate() {
                let (st, y, w) = (&ch.studies[*k], block.y + n as i32 * px(17.0), *w);
                let r = rect(heat.x + px(4.0), y, w + px(6.0) + 3 * px(17.0), px(17.0));
                let over = cx.at.is_some_and(|p| r.has(p.0, p.1));
                cx.gl.fill(rect(r.x, r.y, if over { r.w } else { w + px(4.0) }, r.h), if over { THEME.raised } else { 0x0b1118 }, if over { 1.0 } else { 0.42 });
                let mut x = r.x + px(5.0);
                for (t, c) in words { x += cx.gl.text(x, y + px(0.5), t, small, if over { *c } else { gauge::pale(*c) }) + px(7.0); }
                cx.spots.push((r, Spot::Name(*k, 3)));
                let mut q = r;
                if over { for (b, icon) in [(2, "\u{E711}"), (1, "\u{E713}"), (0, if st.set.hide { "\u{ED1A}" } else { "\u{E890}" })] { let z = q.right(px(17.0)); if cx.at.is_some_and(|p| z.has(p.0, p.1)) { cx.gl.fill(z, if b == 2 { THEME.down } else { THEME.hover }, 1.0); } cx.gl.text_in(z, icon, mdl, THEME.text, Align::Center); cx.spots.push((z, Spot::Name(*k, b))); } }
            }
        }
        if let Some(q) = extras.behind { let t = format!("Indicators read what is on file: {:.0}%", q * 100.0); self.gl.text(heat.x + px(8.0), heat.b() - px(20.0), &t, small, THEME.warn); }

        let inside = self.at.filter(|p| heat.has(p.0, p.1));
        if let Some((mx, my)) = inside {
            self.gl.area(mx as f32, heat.y as f32, 1.0, heat.h as f32, 0xffffff, 0.35);
            self.gl.area(heat.x as f32, my as f32, heat.w as f32, 1.0, 0xffffff, 0.35);
            let t = right - ((heat.r() - mx) as f64 * npp) as i64;
            let p = (mid + (cy - my as f64) / ppt).round();
            let c = t.min(now) / dt;
            let r = rows(p);
            let size = if g.has(c) && r >= 0.0 && (r as usize) < g.rows { g.column(c)[r as usize] } else { 0.0 };
            let mut info = format!("{}    {}    Resting {}", price(p), clock(t, true), bigv(size as f64));
            if let Some(q) = seen().find(|q| q.n == t.div_euclid(ddt)) { info += &format!("    Traded {}  ({} x {})", bigv((q.vol[0] + q.vol[1]) as f64), bigv(q.vol[0] as f64), bigv(q.vol[1] as f64)); }
            let r = rect(heat.x + px(6.0), heat.y + px(6.0), self.gl.text_w(&info, num) + px(16.0), px(22.0));
            self.gl.fill(r, 0x0b1118, 0.86);
            self.gl.frame(r, THEME.line, 1.0);
            self.gl.text_in(r, &info, num, gauge::pale(THEME.text), Align::Center);
        }
        let levels = hub.bids.len() + hub.asks.len();
        if self.live() && hub.live && levels > 0 && levels < 16 {
            let t = format!("The book of this symbol has only {} bid and {} ask levels", hub.bids.len(), hub.asks.len());
            let r = rect(heat.x + px(10.0), heat.y + px(34.0), self.gl.text_w(&t, small) + px(20.0), px(24.0));
            self.gl.fill(r, 0x0b1118, 0.86);
            self.gl.text_in(r, &t, small, THEME.warn, Align::Center);
            if let Some(n) = crate::futures::better(&ch.set.symbol, now.div_euclid(86_400 * SEC)) {
                let t = format!("Open {n}, the contract most trading is in");
                let r = rect(r.x, r.b() + px(4.0), self.gl.text_w(&t, small) + px(24.0), px(26.0));
                self.gl.fill(r, THEME.accent, 1.0);
                self.gl.text_in(r, &t, small, THEME.bg, Align::Center);
                self.spots.push((r, Spot::Symbol(n)));
            }
        }
        let lent = ch.replay.as_ref().map_or(&hub.lent, |r| &r.past.lent);
        if lent_in(lent, left, right.min(now)) {
            let t = lent_text();
            let r = rect(heat.x + px(6.0), heat.b() - px(26.0), self.gl.text_w(&t, small) + px(16.0), px(20.0));
            self.gl.fill(r, 0x0b1118, 0.86);
            self.gl.text_in(r, &t, small, gauge::pale(THEME.dim), Align::Center);
        }
        if hub.tape.is_empty() { self.gl.text_in(heat, if ch.replay.is_some() { "No market depth was recorded at this time." } else if hub.live { "Waiting for market depth..." } else { "Connect to a data feed (F11): market depth is only sent live, and recorded from then on." }, small, gauge::pale(THEME.dim), Align::Center); }
        self.gl.clip(rect(0, 0, area.w, area.h));

        let panes = self.panes.clone();
        for (n, (region, r)) in panes.iter().enumerate() {
            let side = rect(scale.x, r.y, scale.w, r.h);
            self.gl.fill(rect(r.r(), r.y, scale.x - r.r(), r.h), back, 1.0);
            let mut cx = Cx { gl: &mut self.gl, v: view, ch: &*ch, hub, hubs, tr, grid: self.grid.as_ref().unwrap(), back, at: self.at, spots: &mut self.spots, corner, inset, names: block, panels: vec![] };
            let names = gauge::below(&mut extras, &mut cx, *region, *r, side);
            for (k, q) in names { self.spots.push((q, Spot::Name(k, 3))); }
            self.gl.area(r.x as f32, r.y as f32, (scale.r() - r.x) as f32, 1.0, gfx.border, 1.0);
            self.spots.push((rect(r.x, r.y - px(3.0), r.w, px(6.0)), Spot::Border(n)));
        }

        if dom.w > 0 {
            let group = g.group;
            let row = (group as f64 * ppt) as f32;
            let ends = ((lo / group as f64).floor() as i32, (hi / group as f64).ceil() as i32);
            let mut cx = Cx { gl: &mut self.gl, v: view, ch: &*ch, hub, hubs, tr, grid: self.grid.as_ref().unwrap(), back, at: self.at, spots: &mut self.spots, corner, inset, names: block, panels: vec![] };
            gauge::dom(&mut extras, &mut cx, dom, ends, &|p: i32| (yp(p as f64 * group as f64 + group as f64 - 0.5), row));
        }
        self.extras = extras;
        let g = self.grid.as_ref().unwrap();
        let group = g.group;
        let row = (group as f64 * ppt) as f32;
        let cell = |p: i32| (yp(p as f64 * group as f64 + group as f64 - 0.5), row);
        let (g0, g1) = ((lo / group as f64).floor() as i32, (hi / group as f64).ceil() as i32);
        let digits = Font { face: "Bahnschrift", px: ((row * 0.82) as i32).clamp(px(8.0), px(12.0)), weight: 400 };
        let numbers = row >= LINE as f32 * s;
        let title = |gl: &mut Gl, r: Rect, t: &str| { gl.fill(rect(r.x, r.y, r.w, px(17.0)), THEME.panel, 1.0); gl.text_in(rect(r.x + px(5.0), r.y, r.w - px(8.0), px(17.0)), t, small, THEME.dim, Align::Left); };
        if v.profile {
            if self.prof.as_ref().is_none_or(|p| p.group != group) { self.prof = Some(Profile::new(group)); }
            self.prof.as_mut().unwrap().run(&hub.tape, left, right);
            let sums = &self.prof.as_ref().unwrap().rows;
            self.gl.fill(prof, back, 1.0);
            self.gl.clip(prof);
            let top = sums.values().map(|q| q[0] + q[1]).max().unwrap_or(1).max(1);
            for (p, q) in sums.range(g0..=g1) {
                let ((y, h), k) = (cell(*p), (prof.w - px(4.0)) as f32 / top as f32);
                let (sell, buy) = (q[0] as f32 * k, q[1] as f32 * k);
                let a = if q[0] + q[1] == top { 0.95 } else { 0.55 };
                self.gl.area(prof.x as f32 + 2.0, y, sell, (h - 1.0).max(1.0), down, a);
                self.gl.area(prof.x as f32 + 2.0 + sell, y, buy, (h - 1.0).max(1.0), up, a);
                if numbers { self.gl.text_in(rect(prof.x + px(4.0), y as i32, prof.w - px(8.0), h as i32), &bigv((q[0] + q[1]) as f64), digits, THEME.text, Align::Left); }
            }
            title(&mut self.gl, prof, &format!("Traded  {}", bigv(top as f64)));
        }
        if v.book {
            self.gl.fill(book, back, 1.0);
            self.gl.clip(book);
            let (base, step, auto) = (group, hub.step(), v.book_ticks < 1.0);
            self.joined = if auto { (join(self.joined, self.ppt_to, step, LINE * s as f64), self.ppt_to) } else { (0, 0.0) };
            let group = if auto { self.joined.0 } else { ((v.book_ticks.min(1e8) as i32).max(base) + step - 1) / step * step };
            let row = (group as f64 * ppt) as f32;
            let cell = |p: i32| (yp(p as f64 * group as f64 + group as f64 - 0.5), row);
            let digits = Font { px: ((row * 0.82) as i32).clamp(px(8.0), px(12.0)), ..digits };
            let numbers = row >= if auto { 6.0 } else { LINE as f32 } * s;
            let rows = book_rows(self.sifted.as_ref().map_or([&hub.bids, &hub.asks], |s| [&s.levels[0], &s.levels[1]]), ((lo / group as f64).floor() as i32, (hi / group as f64).ceil() as i32), group);
            let top = rows.values().map(|q| q[0].max(q[1])).max().unwrap_or(1).max(1);
            for (p, q) in &rows {
                let (y, h) = cell(*p);
                let both = group != base && q[0] > 0 && q[1] > 0;
                for (side, q) in q.iter().enumerate().filter(|q| *q.1 > 0) {
                    let c = if side == 0 { up } else { down };
                    self.gl.area(book.x as f32, y, book.w as f32, (h - 1.0).max(1.0), c, 0.05);
                    let (y1, h1) = if both { (y + if side == 0 { h / 2.0 } else { 0.0 }, h / 2.0) } else { (y, h) };
                    self.gl.area(book.x as f32 + 1.0, y1, *q as f32 / top as f32 * (book.w - px(3.0)) as f32, (h1 - 1.0).max(1.0), c, 0.50);
                    if numbers { self.gl.text_in(rect(book.x + px(4.0), y as i32, book.w - px(9.0), h as i32), &bigv(*q as f64), digits, if both { lerp(c, 0xffffff, 0.7) } else { THEME.text }, if both && side == 0 { Align::Left } else { Align::Right }); }
                }
            }
            if let Some((_, my)) = self.at.filter(|p| book.has(p.0, p.1)) { let (y, h) = cell(((mid + (cy - my as f64) / ppt).round() / group as f64).floor() as i32); self.gl.area(book.x as f32, y, book.w as f32, h, 0xffffff, 0.14); }
            title(&mut self.gl, book, &if group != base { bigv(top as f64) } else { format!("Book  {}", bigv(top as f64)) });
            if group != base { self.gl.text_in(rect(book.x, book.y, book.w - px(5.0), px(17.0)), &format!("x{group}"), small, THEME.accent, Align::Right); }
        }
        self.gl.clip(rect(0, 0, area.w, area.h));

        self.gl.fill(scale, gfx.background, 1.0);
        self.gl.area(scale.x as f32, scale.y as f32, 1.0, scale.h as f32, gfx.border, 1.0);
        self.gl.clip(scale);
        let nstep = nice((hi - lo) * tick / (h / (34.0 * s as f64)).max(1.0), tick);
        let mut p = (lo * tick / nstep).ceil() * nstep;
        while p <= hi * tick {
            let y = yp(p / tick);
            self.gl.area(scale.x as f32, y, px(4.0) as f32, 1.0, THEME.dim, 0.8);
            self.gl.text_in(rect(scale.x + px(8.0), y as i32 - px(9.0), scale.w - px(10.0), px(18.0)), &show(p, ch.set.format), axis, gfx.tint("scale_text"), Align::Left);
            p += nstep;
        }
        let tag = |gl: &mut Gl, p: f64, bg: Rgb, fg: Rgb| { let r = rect(scale.x + 1, yp(p) as i32 - px(9.0), scale.w - 2, px(18.0)); gl.fill(r, bg, 1.0); gl.text_in(rect(r.x + px(7.0), r.y, r.w, r.h), &price(p), num, fg, Align::Left); };
        if let Some(p) = last { tag(&mut self.gl, p, if hub.last.as_ref().is_none_or(|l| l.aggressor == Side::Buy) { up } else { down }, 0x0b1118); }
        if let Some((_, my)) = self.at.filter(|p| heat.has(p.0, p.1) || book.has(p.0, p.1) || prof.has(p.0, p.1)) { tag(&mut self.gl, (mid + (cy - my as f64) / ppt).round(), THEME.raised, THEME.text); }

        self.gl.clip(rect(0, 0, area.w, area.h));
        self.gl.fill(foot, gfx.background, 1.0);
        self.gl.area(0.0, foot.y as f32, area.w as f32, 1.0, gfx.border, 1.0);
        self.gl.clip(time);
        let mut t = left.div_euclid(step) * step + step;
        while t < right { let l = clock(t, false); let w = self.gl.text_w(&l, axis); self.gl.text(xt(t) as i32 - w / 2, time.y + px(3.0), &l, axis, gfx.tint("scale_text")); t += step; }
        if let Some((mx, _)) = inside {
            let l = clock(right - ((heat.r() - mx) as f64 * npp) as i64, true);
            let w = self.gl.text_w(&l, num) + px(12.0);
            let r = rect((mx - w / 2).clamp(0, (heat.r() - w).max(0)), time.y + 1, w, time.h - 1);
            self.gl.fill(r, THEME.raised, 1.0);
            self.gl.text_in(r, &l, num, THEME.text, Align::Center);
        }
        self.gl.clip(rect(0, 0, area.w, area.h));

        self.gl.fill(bar, THEME.panel, 1.0);
        self.gl.area(0.0, bar.b() as f32 - 1.0, area.w as f32, 1.0, if active { THEME.accent } else { THEME.line }, if active { 0.6 } else { 1.0 });
        let mut b = bar;
        b.left(px(8.0));
        let put = |gl: &mut Gl, b: &mut Rect, t: &str, f: Font, c: Rgb| { let w = gl.text_w(t, f); let r = b.left(w + px(12.0)); gl.text_in(r, t, f, c, Align::Left); };
        put(&mut self.gl, &mut b, &ch.set.symbol, bold, THEME.accent);
        if let Some(p) = last { put(&mut self.gl, &mut b, &price(p), bold, if hub.last.as_ref().is_none_or(|l| l.aggressor == Side::Buy) { up } else { down }); }
        if let (Some(q), Some(a)) = (hub.bid(), hub.ask()) { put(&mut self.gl, &mut b, &format!("{} x {}", bigv(q.1 as f64), bigv(a.1 as f64)), num, THEME.dim); }
        let chip = |f: &mut Flow, b: &mut Rect, t: &str, on: bool, spot: Spot| {
            let w = f.gl.text_w(t, small) + px(14.0);
            if b.w < w + px(4.0) { return; }
            let r = b.left(w).inset(0);
            b.left(px(3.0));
            let r = rect(r.x, r.y + px(4.0), r.w, r.h - px(9.0));
            let hot = f.at.is_some_and(|p| r.has(p.0, p.1));
            f.gl.fill(r, if on { lerp(THEME.panel, THEME.accent, 0.26) } else if hot { THEME.hover } else { THEME.raised }, 1.0);
            f.gl.text_in(r, t, small, if on { THEME.accent } else { THEME.dim }, Align::Center);
            f.spots.push((r, spot));
        };
        let live = self.live();
        chip(self, &mut b, if live { "\u{25CF} Live" } else { "\u{25B6} Go Live" }, live, Spot::Live);
        chip(self, &mut b, "Centre", v.auto, Spot::Auto);
        b.left(px(8.0));
        for (t, q) in SPANS { let on = (w * self.npp_to / 1e9 / q - 1.0).abs() < 0.02; chip(self, &mut b, t, on, Spot::Span(q)); }
        b.left(px(8.0));
        let step = hub.step() as f64;
        for (t, q) in LEVELS { let on = q > 0.0 && (h / self.ppt_to / step / q - 1.0).abs() < 0.02; chip(self, &mut b, t, on, Spot::Levels(q)); }
        b.left(px(8.0));
        for (k, t) in PARTS.iter().enumerate() { chip(self, &mut b, t, v.parts()[k], Spot::Part(k)); }
        if b.w > px(330.0) {
            let mut q = b.right(px(330.0));
            let end = q.right(px(56.0));
            self.gl.text_in(rect(end.x, end.y, end.w - px(6.0), end.h), &bigv(cut.1 as f64), num, THEME.dim, Align::Right);
            let z = q.right(px(150.0));
            let z = rect(z.x, z.y + px(9.0), z.w, px(11.0));
            self.strip = z;
            let pal = palette(back, v.scheme);
            let (lo, hi) = (v.low as f32, v.high as f32);
            for x in 0..z.w { let t = x as f32 / z.w as f32; let k = ((t - lo) / (hi - lo).max(1e-3)).clamp(0.0, 1.0); self.gl.area((z.x + x) as f32, z.y as f32, 1.0, z.h as f32, pal[(k * 255.0) as usize], 1.0); }
            self.gl.frame(z.inset(-1), THEME.line, 1.0);
            for t in [lo, hi] { let x = z.x as f32 + t * z.w as f32; self.gl.area(x - 2.0 * s, z.y as f32 - 3.0 * s, 4.0 * s, z.h as f32 + 6.0 * s, THEME.text, 1.0); }
            self.spots.push((rect(z.x - px(5.0), bar.y, z.w + px(10.0), bar.h), Spot::Scale));
            let l = q.right(px(40.0));
            self.gl.text_in(rect(l.x, l.y, l.w - px(8.0), l.h), &bigv(cut.0 as f64), num, THEME.dim, Align::Right);
            let d = q.right(px(64.0));
            let d = rect(d.x, d.y + px(13.0), d.w, px(3.0));
            self.gl.fill(d, THEME.line, 1.0);
            let k = dot_pos(v.dot_size);
            self.gl.dot(d.x as f32 + k * d.w as f32, d.y as f32 + d.h as f32 / 2.0, 5.0 * s, 1.0, 1.0);
            self.spots.push((rect(d.x - px(5.0), bar.y, d.w + px(10.0), bar.h), Spot::Dots));
        }
        if self.want { self.want = false; self.shot = Some(self.gl.read()); }
        self.gl.end();
        self.s = s as f64;
        (ch.set.view.ms, ch.set.view.tick_px) = (self.npp_to / 1e6 * self.s, if self.suit { 0.0 } else { self.ppt_to / self.s });
        self.frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
    }

    pub fn event(&mut self, e: &Ev, v: &mut FlowSet, dom: bool, now: Nanos) -> Act {
        self.fresh = true;
        let (heat, w) = (self.heat, self.heat.w.max(1) as f64);
        let right = self.right.unwrap_or(now + (w * 0.10 * self.npp) as i64);
        let zoom_time = |f: &mut Flow, k: f64, x: i32| {
            let x = x.clamp(heat.x, heat.r()) as f32;
            if f.hold.0.is_none() { f.hold.0 = Some((x, right - ((heat.r() as f32 - x) as f64 * f.npp) as i64)); }
            f.npp_to = (f.npp_to * k).clamp(20_000.0, 60.0 * SEC as f64);
        };
        let zoom_price = |f: &mut Flow, k: f64, y: i32| {
            if v.auto { f.hold.1 = None; } else { f.hold.1 = Some((y as f32, f.price(y as f32))); }
            f.ppt_to = (f.ppt_to * k).clamp(0.0005, 120.0);
        };
        match *e {
            Ev::Down(Btn::R, ..) => return Act::Menu,
            Ev::Down(_, x, y, m) => {
                self.at = Some((x, y));
                if let Some((_, s)) = self.spots.iter().rev().find(|s| s.0.has(x, y)).cloned() {
                    match s {
                        Spot::Live => { self.right = if self.live() { Some(right) } else { None }; }
                        Spot::Auto => { v.auto ^= true; self.glide = v.auto; }
                        Spot::Span(q) => { self.npp_to = q * 1e9 / w; self.hold.0 = Some((heat.r() as f32, right)); }
                        Spot::Levels(q) => { self.ppt_to = (heat.h.max(1) as f64 / if q > 0.0 { q * self.step } else { self.whole }).clamp(0.0005, 120.0); if !v.auto { let y = heat.y + heat.h / 2; self.hold.1 = Some((y as f32, self.price(y as f32))); } }
                        Spot::Goto(p) => { v.auto = false; self.mid = p; }
                        Spot::Symbol(s) => return Act::Symbol(s),
                        Spot::Part(k) => v.toggle(k),
                        Spot::Scale => { let t = (x - self.strip.x) as f64 / self.strip.w.max(1) as f64; self.grab = if (t - v.low).abs() < (t - v.high).abs() { Grab::Low } else { Grab::High }; }
                        Spot::Dots => self.grab = Grab::Dots,
                        Spot::Cancel(t) => return Act::Cancel(t),
                        Spot::Press(id, k) => return Act::Press(id, k),
                        Spot::Anchor(id) => self.grab = Grab::Anchor(id),
                        Spot::Border(n) => self.grab = Grab::Border(n),
                        Spot::Name(k, b) => { if b < 3 { return Act::Study(k, b); } return Act::Used; }
                        Spot::Order(t) => { let px = self.price(y as f32).round() as i64; self.grab = Grab::Order { tag: t, px }; }
                    }
                    if self.grab != Grab::None { return self.event(&Ev::Move(x, y, m), v, dom, now); }
                } else if self.scale.has(x, y) { self.grab = Grab::Price { y, ppt: self.ppt }; } else if self.time.has(x, y) { self.grab = Grab::Time { x, npp: self.npp }; } else if self.book.has(x, y) {
                    if dom { return Act::Order(self.price(y as f32).round() as i64, m.shift); }
                } else if heat.has(x, y) || self.panes.iter().any(|p| p.1.has(x, y)) { self.grab = Grab::Pan { x, y, right, mid: self.mid, moved: false }; }
            }
            Ev::Up(..) => if let Grab::Order { tag, px } = std::mem::replace(&mut self.grab, Grab::None) { return Act::Move(tag, px); },
            Ev::Move(x, y, _) => {
                self.at = Some((x, y));
                let along = |r: Rect| ((x - r.x) as f64 / r.w.max(1) as f64).clamp(0.0, 1.0);
                match self.grab.clone() {
                    Grab::Pan { x: x0, y: y0, right, mid, moved } => {
                        let (dx, dy) = (x - x0, y - y0);
                        if !moved && dx.abs().max(dy.abs()) < 4 { return Act::Used; }
                        self.grab = Grab::Pan { x: x0, y: y0, right, mid, moved: true };
                        self.hold = (None, None);
                        if !self.live() || dx.abs() > 12 {
                            let r = right - (dx as f64 * self.npp) as i64;
                            self.right = if r >= now + (w * 0.10 * self.npp) as i64 && dx < 0 { None } else { Some(r.min(now + (w * 0.9 * self.npp) as i64)) };
                        }
                        if !v.auto || dy.abs() > 14 { v.auto = false; self.mid = mid + dy as f64 / self.ppt; }
                    }
                    Grab::Time { x: x0, npp } => { self.hold.0 = Some((heat.r() as f32, right)); self.npp_to = (npp * ((x0 - x) as f64 / w * 3.0).exp()).clamp(20_000.0, 60.0 * SEC as f64); self.npp = self.npp_to; }
                    Grab::Price { y: y0, ppt } => { self.ppt_to = (ppt * ((y0 - y) as f64 / heat.h.max(1) as f64 * 3.0).exp()).clamp(0.0005, 120.0); self.ppt = self.ppt_to; }
                    Grab::Low => v.low = along(self.strip).min(v.high - 0.05).max(0.0),
                    Grab::High => v.high = along(self.strip).max(v.low + 0.05),
                    Grab::Dots => if let Some((r, _)) = self.spots.iter().find(|s| s.1 == Spot::Dots) { v.dot_size = 0.25 * 16f64.powf(along(*r)); },
                    Grab::Order { tag, .. } => { let px = self.price(y as f32).round() as i64; self.grab = Grab::Order { tag, px }; }
                    Grab::Anchor(id) => return Act::Anchor(id, right - ((heat.r() - x.clamp(heat.x, heat.r())) as f64 * self.npp) as i64),
                    Grab::Border(n) => if let Some(b) = self.panes.get(n).copied() {
                        let a = n.checked_sub(1).map_or((1, heat), |k| self.panes[k]);
                        return Act::Heights(a.0, b.0, (y - a.1.y) as f32 / (b.1.b() - a.1.y).max(1) as f32);
                    },
                    Grab::None => {
                        let spot = self.spots.iter().rev().find(|s| s.0.has(x, y));
                        af_ui::sys::set_cursor(if spot.is_some_and(|s| matches!(s.1, Spot::Border(_))) { af_ui::sys::Cursor::SizeNs } else if spot.is_some() { af_ui::sys::Cursor::Hand } else if self.scale.has(x, y) { af_ui::sys::Cursor::SizeNs } else if self.time.has(x, y) { af_ui::sys::Cursor::SizeWe } else if heat.has(x, y) { af_ui::sys::Cursor::Cross } else { af_ui::sys::Cursor::Arrow });
                    }
                }
            }
            Ev::Leave => self.at = None,
            Ev::Dbl(x, y, m) => {
                if let Some((_, Spot::Name(k, 3))) = self.spots.iter().rev().find(|s| s.0.has(x, y)) { return Act::Study(*k, 1); }
                if self.spots.iter().any(|s| s.0.has(x, y)) || self.book.has(x, y) { return self.event(&Ev::Down(Btn::L, x, y, m), v, dom, now); }
                if self.time.has(x, y) { self.npp_to = FlowSet::default().ms * 1e6 / self.s; } else if self.scale.has(x, y) { (self.suit, v.auto) = (true, true); } else { v.auto = true; self.right = None; }
            }
            Ev::Wheel(d, x, y, m) => {
                let k = 1.22f64.powf(d as f64 / 120.0);
                if self.scale.has(x, y) || self.book.has(x, y) || m.shift || m.ctrl { zoom_price(self, k, y); }
                if !(self.scale.has(x, y) || self.book.has(x, y) || m.shift) { zoom_time(self, 1.0 / k, x); }
            }
            Ev::Key(vk, m) if !m.ctrl && !m.alt => {
                let far = if m.shift { 0.5 } else { 0.1 };
                match vk {
                    0x25 => self.right = Some(right - (w * far * self.npp) as i64),
                    0x27 => { let r = right + (w * far * self.npp) as i64; self.right = (r < now + (w * 0.10 * self.npp) as i64).then_some(r); }
                    0x26 | 0x28 => { v.auto = false; self.mid += self.heat.h as f64 * far / self.ppt * if vk == 0x26 { 1.0 } else { -1.0 }; }
                    0x21 => zoom_price(self, 1.35, heat.y + heat.h / 2),
                    0x22 => zoom_price(self, 1.0 / 1.35, heat.y + heat.h / 2),
                    0xBB | 0x6B => zoom_time(self, 1.0 / 1.35, heat.r()),
                    0xBD | 0x6D => zoom_time(self, 1.35, heat.r()),
                    0x23 | 0x24 => { self.right = None; v.auto = true; }
                    0x20 => self.right = if self.live() { Some(right) } else { None },
                    _ => return Act::None,
                }
            }
            _ => return Act::None,
        }
        Act::Used
    }
}
fn dot_pos(size: f64) -> f32 {
    ((size / 0.25).ln() / 16f64.ln()).clamp(0.0, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_of_the_book_are_joined_until_a_number_fits() {
        assert_eq!([12.0, 8.5, 5.0, 1.0, 0.3, 0.0005].map(|p| join((0, 0.0), p, 1, 8.5)), [1, 1, 2, 10, 50, 20_000]);
        assert_eq!((join((0, 0.0), 1.0, 10, 8.5), join((0, 0.0), 0.3, 25, 8.5)), (10, 50));
        assert_eq!((join((10, 0.86), 0.84, 1, 8.5), join((10, 0.86), 0.7, 1, 8.5), join((20, 0.7), 0.86, 1, 8.5)), (10, 20, 10));
        assert_eq!((join((1, 9.0), 8.0, 1, 8.5), join((10, 2.0), 2.0, 1, 8.5)), (1, 10));
        let (bids, asks) = (BTreeMap::from([(-3, 1), (98, u32::MAX), (100, 5), (103, 7)]), BTreeMap::from([(104, 11), (109, 2), (110, 4)]));
        let r = book_rows([&bids, &asks], (-1, 11), 10);
        assert_eq!(r, BTreeMap::from([(-1, [1, 0]), (9, [u32::MAX as u64, 0]), (10, [12, 13]), (11, [0, 4])]));
        assert_eq!(book_rows([&bids, &asks], (10, 10), 10).len(), 1);
    }

    #[test]
    fn colours_run_from_the_background_to_red() {
        let p = palette(0x050810, 0);
        assert_eq!((p[0], p[255]), (0x050810, 0xd01010));
        assert!(p[80] & 255 > p[80] >> 16 & 255 && p[160] >> 16 & 255 > p[160] & 255);
    }
    #[test]
    fn handles_of_the_scale_are_percents_in_order() {
        let mut v = FlowSet::default();
        assert!(percents(&v).0 > 30.0 && percents(&v).1 > 99.0);
        (v.low, v.high) = (0.0, 1.0);
        assert_eq!(percents(&v), (0.0, 100.0));
        let mut e = (0.0, 0.0);
        settle(&mut e, (4.0, 100.0), 0.5);
        settle(&mut e, (4.0, 200.0), 0.5);
        assert_eq!(e, (4.0, 150.0));
        assert!((dot_pos(1.0) - 0.5).abs() < 1e-6);
    }
}
