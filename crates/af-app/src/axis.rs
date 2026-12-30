use crate::chart::{Chart, GROUPS};
use crate::draw::Geo;
use crate::focus::{draw_cell, short, Cell};
use crate::funcs::{self, columns};
use crate::model::show;
use crate::{sys, App, THEME};
use af_core::Side;
use af_ui::gfx::lerp;
use af_ui::sys::Mods;
use af_ui::{rect, Align, Canvas, Font, Rect, Rgb, Ui};
use std::collections::BTreeMap;

const HEAD: i32 = 26;
const FOOT: i32 = 52;
const STACK: i32 = 172;
const PRICE: i32 = 72;
pub const LANES: [&str; 6] = ["TPO", "Chart", "Footprint", "Depth", "Volume", "Trades"];
const TPO: usize = 0;
const CHART: usize = 1;
const FEET: usize = 2;
const DEPTH: usize = 3;
const VOLUME: usize = 4;
const TRADES: usize = 5;
const WIDTH: [i32; 6] = [170, 0, 250, 176, 92, 118];
const GIVE: [usize; 5] = [TRADES, TPO, VOLUME, FEET, DEPTH];
const OWN: u32 = 1 << 30;
const PAGE: u32 = OWN + 10;
const LANE: u32 = OWN + 100;
const HIDE: u32 = OWN + 200;
const NEXT: u32 = OWN + 300;

#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Lanes {
    pub off: Vec<usize>,
    pub minutes: i64,
    pub feet: usize,
    pub view: bool,
    pub least: u32,
}
impl Default for Lanes { fn default() -> Self { Lanes { off: vec![], minutes: 30, feet: 0, view: false, least: 1 } } }

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Plan { stack: i32, lanes: [(i32, i32); 6], price: (i32, i32) }
fn plan(w: i32, s: f32, page: usize, off: &[usize], settings: bool) -> Plan {
    let px = |v: i32| (v as f32 * s) as i32;
    let stack = px(if page == 2 { 300 } else { STACK }).min(w / 4);
    let mut on = [true; 6];
    for k in off { if *k != CHART && *k < 6 { on[*k] = false; } }
    if page == 2 { on[TPO] = false; }
    if settings { for k in [DEPTH, VOLUME, TRADES] { on[k] = false; } }
    let dock = if settings { px(500).min(w * 2 / 5) } else { 0 };
    let used = |on: &[bool; 6]| (0..6).filter(|k| on[*k]).map(|k| px(WIDTH[k])).sum::<i32>();
    for k in GIVE { if w - stack - px(PRICE) - dock - used(&on) < px(330).min(w / 3) { on[k] = false; } }
    let chart = w - stack - px(PRICE) - dock - used(&on);
    let mut p = Plan { stack, ..Default::default() };
    let mut x = stack;
    for k in 0..6 {
        if k == DEPTH { p.price = (x, x + px(PRICE)); x += px(PRICE); }
        let n = if k == CHART { chart } else if on[k] { px(WIDTH[k]) } else { 0 };
        p.lanes[k] = (x, x + n);
        x += n;
    }
    p
}

struct Rows { g: Geo, tick: f64, join: i64, dy: i32 }
impl Rows {
    fn new(g: Geo, tick: f64, least: i32, dy: i32) -> Rows {
        let one = g.span(tick).max(1e-4);
        let need = (least as f32 / one).ceil().clamp(1.0, 1e6) as i64;
        let mut join = 1;
        for k in [2, 5, 10].into_iter().cycle().scan(1, |ten, k| { let v = *ten * k; if k == 10 { *ten *= 10; } Some(v) }) { if join >= need { break; } join = k; }
        Rows { g, tick, join, dy }
    }
    fn of(&self, px: i64) -> i64 { px.div_euclid(self.join) }
    fn seen(&self) -> std::ops::RangeInclusive<i64> { let (a, b) = (self.g.lo.min(self.g.hi), self.g.lo.max(self.g.hi)); self.of((a / self.tick) as i64)..=self.of((b / self.tick) as i64) }
    fn at(&self, row: i64, x: i32, w: i32) -> Rect {
        let y = |p: i64| self.g.y((p as f64 - 0.5) * self.tick) as i32 + self.dy;
        let (a, b) = (y(row * self.join), y((row + 1) * self.join));
        rect(x, a.min(b), w, (a - b).abs().max(1))
    }
    fn y(&self, px: i64) -> i32 { self.g.y(px as f64 * self.tick) as i32 + self.dy }
    fn body(&self) -> Rect { rect(0, self.g.r.y + self.dy, 0, self.g.r.h) }
}

fn letters(c: &Chart, minutes: i64, r: &Rows) -> BTreeMap<i64, Vec<u8>> {
    let (day, bars) = (&c.s.day, &c.s.bars);
    let mut m: BTreeMap<i64, Vec<u8>> = BTreeMap::new();
    let Some(last) = day.last() else { return m };
    let from = day.partition_point(|d| d < last);
    let Some(t0) = bars.get(from).map(|b| b.ts) else { return m };
    let mut spans: BTreeMap<i64, (i64, i64)> = BTreeMap::new();
    for b in &bars[from..] { let e = spans.entry((b.ts - t0) / (minutes.max(1) * 60_000_000_000)).or_insert((b.l, b.h)); *e = (e.0.min(b.l), e.1.max(b.h)); }
    for (k, (lo, hi)) in spans {
        let k = k.rem_euclid(52) as u8;
        let l = if k < 26 { b'A' + k } else { b'a' + k - 26 };
        for row in r.of(lo)..=r.of(hi).min(r.of(lo) + 20_000) { m.entry(row).or_default().push(l); }
    }
    m
}

impl App {
    pub fn on_axis(&self) -> bool { self.set.look == 4 }
    fn axis_plan(&self) -> Plan {
        plan(self.room().0, sys::scale(self.main), self.watch.page, &self.set.lanes.off, self.stage.study != 0)
    }
    pub fn axis_margins(&self) -> [i32; 4] {
        let ((w, h), s, p) = (self.room(), sys::scale(self.main), self.axis_plan());
        let px = |v: i32| (v as f32 * s) as i32;
        let low = if self.watch.page == 1 { (h * 3 / 4).max(px(FOOT)) } else { px(FOOT) };
        [p.lanes[CHART].0, px(HEAD), w - p.lanes[CHART].1, low]
    }
    pub fn axis_docks(&self) -> [Rect; 2] {
        let ((w, h), s, p) = (self.room(), sys::scale(self.main), self.axis_plan());
        let foot = (FOOT as f32 * s) as i32;
        [rect(p.price.1, 0, (w - p.price.1).max(10), (h - foot).max(10)), rect(p.stack, 0, (w - p.stack).max(10), (h - foot).max(10))]
    }
    pub fn axis_moved(&mut self, k: u32) {
        if !self.on_axis() || self.active() != Some(k) { return; }
        let Some(g) = self.charts.get(&k).filter(|c| !c.detached).and_then(|c| c.lay.geos.first()).map(|g| (g.1.lo, g.1.hi, g.1.r)) else { return };
        if self.lane.1 != Some(g) { self.lane.1 = Some(g); sys::redraw(self.main); }
    }
    pub fn axis_key(&mut self, vk: u16, m: Mods) -> Option<bool> {
        if m.shift && !m.ctrl && !m.alt && (0x25..=0x28).contains(&vk) { return Some(false); }
        if m != Mods::default() || !self.tool.is_empty() { return None; }
        match vk {
            0x1b if self.watch.page != 0 => self.watch_page(0),
            9 => { let p = self.axis_plan(); if let Some(k) = (1..=6).map(|i| (self.lane.0 + i) % 6).find(|k| p.lanes[*k].1 > p.lanes[*k].0) { self.lane.0 = k; } sys::redraw(self.main); }
            13 => {}
            _ => return None,
        }
        Some(true)
    }
    fn go_axis(&mut self, run: u32) {
        match run {
            NEXT.. => {
                let l = &mut self.set.lanes;
                let after = |v: &[i64], x: i64| v[(v.iter().position(|q| *q == x).unwrap_or(0) + 1) % v.len()];
                match (run - NEXT) as usize {
                    TPO => l.minutes = after(&[30, 60, 15, 5], l.minutes),
                    FEET => l.feet = (l.feet + 1) % 3,
                    VOLUME => l.view ^= true,
                    _ => l.least = after(&[1, 2, 5, 10, 25, 50], l.least as i64) as u32,
                }
                self.save_settings();
            }
            HIDE.. => {
                let (k, v) = ((run - HIDE) as usize, &mut self.set.lanes.off);
                if v.contains(&k) { v.retain(|q| *q != k); } else { v.push(k); if self.lane.0 == k { self.lane.0 = CHART; } }
                self.save_settings();
                self.layout();
            }
            LANE.. => self.lane.0 = (run - LANE) as usize,
            _ => { let n = (run - PAGE) as usize; self.watch_page(if n == self.watch.page { 0 } else { n }); }
        }
        sys::redraw(self.main);
    }

    pub fn paint_axis(&mut self, c: &mut Canvas) {
        self.account(self.active());
        let mut mem = std::mem::take(&mut self.mem);
        let mut u = Ui::new(c, &mut mem, self.main);
        let (t, p, all) = (u.t, self.axis_plan(), u.c.bounds());
        u.fill(all, t.panel);
        let foot = rect(0, all.h - u.px(FOOT), all.w, u.px(FOOT));
        let page = self.watch.page;
        let mut run = u.scope(1, |u| self.paint_stack(u, rect(0, 0, p.stack, foot.y)));
        let mut order = None;
        if self.stage.term == 0 {
            run = u.scope(2, |u| self.paint_lanes(u, &p, if page == 1 { all.h - self.axis_margins()[3] } else { foot.y }, &mut order)).max(run);
            if page == 1 {
                let y = all.h - self.axis_margins()[3];
                let q = rect(0, y, all.w, foot.y - y);
                u.fill(q, t.panel);
                u.fill(rect(0, y, all.w, u.px(3)), t.accent);
                let b = u.bold();
                u.c.text_in(rect(u.px(14), y + u.px(8), all.w, u.px(24)), "All functions, by what they act on. Space finds one by its name.", b, t.text, Align::Left);
                run = u.scope(3, |u| columns(u, self, rect(u.px(14), y + u.px(38), all.w - u.px(24), q.h - u.px(42)), &[1, 3, 0, 6, 2, 4, 5], 210)).max(run);
            }
        }
        run = u.scope(4, |u| self.paint_bar(u, foot)).max(run);
        u.finish();
        self.mem = mem;
        if let (Some((px, stop)), Some(k)) = (order, self.active()) { self.dom_order(k, px, stop); return self.redraw_all(); }
        if run >= OWN { self.go_axis(run); } else if run >= crate::watch::OWN { self.go_watch(run); } else if run > 0 { self.go_lead(run); }
    }
    fn paint_stack(&mut self, u: &mut Ui, mut r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small) = (u.bold(), u.small());
        u.c.vline(r.r() - 1, r.y, r.b(), t.line);
        r.right(1);
        if self.watch.page == 2 {
            let mut q = r.top(u.px(34)).inset(u.px(3));
            let names: Vec<String> = std::iter::once("On this chart").chain(GROUPS).map(String::from).collect();
            let g = self.watch.group[2];
            let w = q.w * 2 / 5;
            u.c.text_in(q.left(w), "Indicators", b, t.text, Align::Left);
            if let Some(i) = u.menu(q, &format!("{}  \u{25be}", names[g.min(names.len() - 1)]), &names) { run = crate::watch::OWN + 10 + i as u32; }
            return self.paint_studies(u, r).max(run);
        }
        let q = r.top(u.px(HEAD));
        u.c.hline(q.x, q.r(), q.b() - 1, t.line);
        let term = self.stage.term != 0;
        let name = self.books.get(self.cur).map_or(String::new(), |b| b.name.clone());
        u.c.text_in(q.inset(u.px(2)), if term { "Terminal" } else { &name }, b, t.text, Align::Left);
        let cells: Vec<Cell> = if term { self.term_pages().into_iter().enumerate().map(|(i, name)| Cell { name, run: funcs::TERM + i as u32, ..Default::default() }).collect() } else { self.books.get(self.cur).map_or(vec![], |b| b.charts.iter().filter_map(|k| self.charts.get(k)).enumerate().filter(|(_, c)| !c.detached).map(|(i, c)| self.cell(i, c)).collect()) };
        if cells.is_empty() { return 0; }
        let rh = (r.h / cells.len() as i32).clamp(u.px(46), u.px(74));
        let id = u.id("stack");
        let y0 = u.scroll(id, r, rh * cells.len() as i32);
        let old = u.c.clip(r);
        let on = self.active().map_or(0, |k| 2_000_000 + k);
        for (i, c) in cells.iter().enumerate().skip((y0 / rh) as usize).take((r.h / rh) as usize + 2) {
            let q = rect(r.x, r.y + i as i32 * rh - y0, r.w, rh - 1);
            if c.run == on && !term { u.fill(q, t.raised); u.fill(rect(q.x, q.y, u.px(4), q.h), t.accent); } else if u.over(q) { u.fill(q, t.hover); }
            u.c.hline(q.x, q.r(), q.b(), t.line);
            let h = q.h.min(u.px(44));
            draw_cell(u, rect(q.x + u.px(3), q.y + (q.h - h) / 2, q.w - u.px(3), h), c, [b, small]);
            if q.and(r).h > 0 && u.clicked(q) { run = c.run; }
        }
        u.c.set_clip(old);
        run
    }
    fn paint_lanes(&mut self, u: &mut Ui, p: &Plan, floor: i32, order: &mut Option<(i64, bool)>) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small) = (u.bold(), u.small());
        let l = self.set.lanes.clone();
        let Some(c) = self.active().and_then(|k| self.charts.get(&k)) else { u.c.text_in(rect(p.stack, 0, u.c.bounds().w - p.stack, u.px(HEAD)), "Space opens the command line", small, t.dim, Align::Center); return 0 };
        for (k, (x, r)) in p.lanes.iter().enumerate().filter(|(_, q)| q.1 > q.0) {
            let q = rect(*x, 0, r - x, u.px(HEAD));
            if self.lane.0 == k { u.fill(q, t.raised); u.fill(rect(q.x, 0, q.w, u.px(2)), t.accent); }
            let note = match k { TPO => format!("{} min", l.minutes), CHART => format!("{}  {}", short(&c.set.symbol), c.set.period().name()), FEET => ["bid x ask", "delta", "total"][l.feet.min(2)].into(), VOLUME => if l.view { "view" } else { "today" }.into(), TRADES if l.least > 1 => format!("{}+", l.least), _ => String::new() };
            let w = u.c.text_w(LANES[k], b);
            u.c.text_in(rect(q.x + u.px(8), q.y, q.w, q.h), LANES[k], b, t.text, Align::Left);
            u.c.text_in(rect(q.x + u.px(14) + w, q.y, q.w - w - u.px(16), q.h), &note, small, t.dim, Align::Left);
            u.c.vline(q.r() - 1, q.y, if k == CHART { q.b() } else { floor }, t.line);
            if u.clicked(q) { run = LANE + k as u32; }
        }
        u.c.hline(p.stack, u.c.bounds().w, u.px(HEAD) - 1, t.line);
        let axis = rect(p.price.0, 0, p.price.1 - p.price.0, floor);
        let g = c.lay.geos.first().map(|g| g.1).filter(|g| g.r.h > 20 && g.hi != g.lo && g.clock.is_none() && !c.s.bars.is_empty());
        u.fill(rect(axis.x, 0, axis.w, u.px(HEAD)), t.accent);
        let ink = crate::lead::over(t.accent);
        u.c.text_in(rect(axis.x, 0, axis.w, u.px(HEAD)), "PRICE", b, ink, Align::Center);
        let Some(g) = g else { return run };
        let rows = Rows::new(g, c.set.tick, u.px(14), u.px(HEAD));
        let body = rows.body();
        let clip = |x: (i32, i32)| rect(x.0, body.y, (x.1 - x.0 - 1).max(0), body.h);
        let f = Font { px: u.px(12), weight: 400, ..u.num_font() };
        let bold = Font { weight: 700, ..f };
        let sym = c.trade_symbol();
        let replay = c.replay.as_ref().map(|r| r.hub.clone());
        let hub = replay.as_deref().or_else(|| self.data.hubs.get(&sym));
        let own = hub.map_or(1.0, |h| h.tick / c.set.tick);
        let to = |px: i64| (px as f64 * own).round() as i64;
        let last = hub.and_then(|h| h.last.as_ref()).map(|x| to(x.px)).or(c.s.bars.last().map(|b| b.c)).unwrap_or(0);
        let up = c.s.bars.last().is_none_or(|b| b.c >= b.o);
        let band = |u: &mut Ui, z: Rect| { let q = rows.at(rows.of(last), z.x, z.w); u.fill(q.and(z), lerp(t.panel, t.accent, 0.16)); };
        let lanes: Vec<Rect> = p.lanes.iter().map(|x| clip(*x)).collect();
        for (k, z) in lanes.iter().enumerate() { if k != CHART && z.w > 0 && k != TRADES { band(u, *z); } }

        let z = lanes[TPO];
        if z.w > 0 {
            let old = u.c.clip(z);
            let m = if c.s.period.is_daily() { BTreeMap::new() } else { letters(c, l.minutes, &rows) };
            if m.is_empty() { u.c.text_in(z.inset(u.px(6)), "Needs intraday bars", small, t.dim, Align::Center); }
            let poc = m.iter().max_by_key(|x| x.1.len()).map(|x| *x.0);
            let most = m.values().map(Vec::len).max().unwrap_or(1) as i32;
            let cw = ((z.w - u.px(10)) / most.max(1)).min(u.px(10));
            for (row, v) in m.range(rows.seen()) {
                let q = rows.at(*row, z.x + u.px(6), 0);
                let col = if poc == Some(*row) { t.accent } else { t.text };
                for (i, l) in v.iter().enumerate() {
                    let w = rect(q.x + i as i32 * cw, q.y, cw, q.h);
                    if cw >= u.px(6) { u.c.text_in(w, &(*l as char).to_string(), f, if i == 0 && *l == b'A' { t.warn } else { col }, Align::Center); } else { u.fill(rect(w.x, w.y, w.w.max(1), (w.h - 1).max(1)), lerp(t.panel, col, 0.6)); }
                }
            }
            u.c.set_clip(old);
        }
        let z = lanes[FEET];
        let end = c.lay.end.min(c.s.bars.len());
        if z.w > 0 && end > 0 {
            let n = ((z.w / u.px(80)).max(1) as usize).min(end);
            let w = z.w / n as i32;
            let lv = c.levels(end - n..end);
            let old = u.c.clip(z);
            if lv.iter().all(|v| v.is_empty()) { u.c.text_in(z, if c.s.period.is_daily() { "Daily bars have no volume at price" } else { "Volume at price is being loaded" }, small, t.dim, Align::Center); }
            for (i, v) in lv.iter().enumerate() {
                let bar = &c.s.bars[end - n + i];
                let x = z.x + i as i32 * w;
                let mut m: BTreeMap<i64, [i64; 2]> = BTreeMap::new();
                for q in v { let e = m.entry(rows.of(q.px as i64)).or_default(); e[0] += q.bid as i64; e[1] += q.ask as i64; }
                let most = m.values().map(|v| v[0] + v[1]).max().unwrap_or(1).max(1);
                let (a, e) = (rows.y(bar.o), rows.y(bar.c));
                u.fill(rect(x + u.px(3), a.min(e), u.px(3), (a - e).abs().max(1)), if bar.c >= bar.o { t.up } else { t.down });
                for (row, [bid, ask]) in m.range(rows.seen()) {
                    let q = rows.at(*row, x + u.px(8), w - u.px(11));
                    let q = rect(q.x, q.y, q.w, (q.h - 1).max(1));
                    u.fill(q, lerp(t.panel, if ask >= bid { t.up } else { t.down }, 0.08 + 0.3 * (bid + ask) as f32 / most as f32));
                    if bid + ask == most { u.c.frame(q, t.accent); }
                    if q.h < u.px(10) { continue; }
                    match l.feet {
                        1 => u.c.text_in(q, &format!("{:+}", ask - bid), f, t.text, Align::Center),
                        2 => u.c.text_in(q, &(bid + ask).to_string(), f, t.text, Align::Center),
                        _ => {
                            let strong = |x: i64, y: i64| x >= 10 && x >= y.max(1) * 3;
                            let (under, over) = (m.get(&(row - 1)).map_or(0, |v| v[0]), m.get(&(row + 1)).map_or(0, |v| v[1]));
                            u.c.text_in(rect(q.x, q.y, q.w / 2 - u.px(3), q.h), &bid.to_string(), f, if strong(*bid, over) { t.down } else { t.text }, Align::Right);
                            u.c.text_in(rect(q.x + q.w / 2 + u.px(3), q.y, q.w / 2, q.h), &ask.to_string(), f, if strong(*ask, under) { t.up } else { t.text }, Align::Left);
                        }
                    }
                }
            }
            u.c.set_clip(old);
            for i in 0..n {
                let bar = &c.s.bars[end - n + i];
                let mut q = rect(z.x + i as i32 * w + u.px(4), body.b() + u.px(4), w - u.px(8), (floor - body.b() - u.px(6)).max(0));
                let d = bar.ask_vol as i64 - bar.bid_vol as i64;
                for (s, f, col) in [(format!("{d:+}"), bold, t.text), (bar.vol.to_string(), f, t.dim), (format!("{} ticks", bar.h - bar.l), f, t.faint)] {
                    let z = q.top(u.px(17));
                    if z.h < u.px(17) { break; }
                    if s.starts_with(['+', '-']) { u.fill(z, lerp(t.panel, if d >= 0 { t.up } else { t.down }, 0.3)); }
                    u.c.text_in(z, &s, f, col, Align::Center);
                }
            }
        }
        let z = lanes[VOLUME];
        if z.w > 0 {
            let from = if l.view { c.lay.first.min(end) } else { c.s.day.last().map_or(0, |d| c.s.day.partition_point(|x| x < d)) };
            let to = if l.view { end } else { c.s.bars.len() };
            let mut m: BTreeMap<i64, u64> = BTreeMap::new();
            for v in c.levels(from.min(to)..to).iter() { for q in v { *m.entry(rows.of(q.px as i64)).or_default() += q.bid as u64 + q.ask as u64; } }
            let most = m.values().max().copied().unwrap_or(1).max(1);
            let old = u.c.clip(z);
            for (row, v) in m.range(rows.seen()) {
                let q = rows.at(*row, z.x, z.w);
                u.fill(rect(q.x, q.y, ((*v as f32 / most as f32 * (q.w - u.px(4)) as f32) as i32).max(1), (q.h - 1).max(1)), if *v == most { t.accent } else { lerp(t.panel, t.accent, 0.4) });
                if q.h >= u.px(12) { u.c.text_in(rect(q.x + u.px(4), q.y, q.w, q.h), &crate::model::big(*v as f64), f, if *v == most { ink } else { t.text }, Align::Left); }
            }
            u.c.set_clip(old);
        }
        let z = lanes[DEPTH];
        let trade = &self.trade;
        if z.w > 0 {
            let old = u.c.clip(z);
            let mut m: BTreeMap<i64, [u64; 2]> = BTreeMap::new();
            if let Some(h) = hub { for (v, k) in [(&h.bids, 0), (&h.asks, 1)] { for (p, q) in v { m.entry(rows.of(to(*p))).or_default()[k] += *q as u64; } } }
            let most = m.values().flatten().max().copied().unwrap_or(1).max(1) as f32;
            let (side, mid) = (u.px(26), z.x + z.w / 2);
            let room = z.w / 2 - side;
            for (row, v) in m.range(rows.seen()) {
                let q = rows.at(*row, 0, 0);
                for (k, n) in v.iter().enumerate().filter(|n| *n.1 > 0) {
                    let len = (*n as f32 / most * room as f32) as i32;
                    let col = if k == 0 { t.up } else { t.down };
                    u.fill(rect(if k == 0 { mid - len } else { mid }, q.y, len, (q.h - 1).max(1)), lerp(t.panel, col, 0.4));
                    let cell = rect(if k == 0 { mid - room } else { mid + u.px(4) }, q.y, room - u.px(4), q.h);
                    if q.h >= u.px(10) { u.c.text_in(cell, &n.to_string(), f, t.text, if k == 0 { Align::Right } else { Align::Left }); }
                }
            }
            u.c.vline(mid, z.y, z.b(), t.line);
            if m.is_empty() { u.c.text_in(rect(z.x, z.y + u.px(4), z.w, u.px(18)), "No order book now", small, t.dim, Align::Center); }
            if let Some((row, q)) = rows.seen().map(|k| (k, rows.at(k, z.x, z.w))).find(|q| u.over(q.1)) {
                u.c.frame(q, t.accent);
                if u.clicked(q) { *order = Some((((row * rows.join) as f64 / own).round() as i64, false)); }
            }
            u.c.set_clip(old);
        }
        for o in trade.working(&sym) {
            let Some(px) = crate::watch::order_px(&o.req.kind) else { continue };
            let y = rows.y(to(px));
            if y < body.y || y >= body.b() { continue; }
            let buy = o.req.side == Side::Buy;
            let col = if buy { t.up } else { t.down };
            for (k, z) in lanes.iter().enumerate().filter(|(k, z)| *k != CHART && *k != TRADES && z.w > 0) {
                let mut x = z.x;
                while x < z.r() { u.fill(rect(x, y, u.px(7).min(z.r() - x), u.px(1).max(1)), col); x += u.px(11); }
                if k == DEPTH { let w = u.px(26); let q = rect(if buy { z.x } else { z.r() - w }, y - u.px(8), w, u.px(16)); u.fill(q, col); u.c.text_in(q, &format!("{}{}", if buy { "B" } else { "S" }, o.req.qty), bold, t.bg, Align::Center); }
            }
        }
        if let Some(q) = trade.position(&sym).filter(|p| p.net_qty != 0) {
            let y = rows.y((q.avg_px * own).round() as i64);
            if y >= body.y && y < body.b() { for z in lanes.iter().enumerate().filter(|(k, z)| *k != CHART && *k != TRADES && z.w > 0).map(|x| x.1) { u.fill(rect(z.x, y, z.w, u.px(2)), t.warn); } }
        }
        let z = rect(axis.x, body.y, axis.w, body.h);
        u.fill(rect(axis.x, u.px(HEAD), axis.w, floor - u.px(HEAD)), t.accent);
        let old = u.c.clip(z);
        for row in rows.seen() {
            let q = rows.at(row, z.x, z.w);
            let main = row.rem_euclid(if rows.join % 5 == 0 { 2 } else { 4 }) == 0;
            u.c.text_in(q, &show((row * rows.join) as f64 * c.set.tick, c.set.format), if main { bold } else { f }, if main { ink } else { lerp(t.accent, ink, 0.72) }, Align::Center);
        }
        let y = rows.y(last);
        let q = rect(z.x, y - u.px(11), z.w, u.px(22));
        u.fill(q, ink);
        u.c.text_in(q, &show(last as f64 * c.set.tick, c.set.format), Font { px: u.px(15), ..bold }, if up { t.up } else { t.down }, Align::Center);
        u.c.set_clip(old);
        let z = lanes[TRADES];
        if z.w > 0 { if let Some(h) = hub { crate::watch::tape(u, rect(z.x + u.px(6), z.y, z.w - u.px(11), z.h), h, c, l.least); } }
        let y = if self.watch.page == 1 { floor } else { body.b().min(floor - u.px(96)) };
        let right = rect(p.price.1, y, (p.lanes[TRADES].1 - p.price.1).max(0), floor - y);
        if right.w > u.px(150) && right.h > u.px(52) {
            u.fill(right, t.panel);
            u.c.hline(right.x, right.r(), right.y, t.line);
            let mut q = right.inset(u.px(6));
            let pl = trade.today(&self.set) + 0.0;
            let line = q.top(u.px(18));
            u.c.text_in(line, &format!("SIM, {} per order", c.ticket.qty.max(1.0) as u32), small, t.dim, Align::Left);
            u.c.text_in(line, &format!("{pl:+.2} today"), b, if pl > 0.0 { t.up } else if pl < 0.0 { t.down } else { t.dim }, Align::Right);
            for v in [[(0, "Buy Market", t.up), (1, "Sell Market", t.down)], [(6, "Flatten", t.raised), (12, "Cancel All", t.raised)]] {
                q.top(u.px(4));
                let mut line = q.top(u.px(28));
                if line.h < u.px(28) { break; }
                let w = line.w / 2;
                for (n, name, col) in v {
                    let z = line.left(w);
                    let z = rect(z.x, z.y, z.w - u.px(3), z.h);
                    u.fill(z, if u.over(z) { lerp(col, t.text, 0.15) } else { col });
                    u.c.text_in(z, name, b, crate::lead::over(col), Align::Center);
                    if u.clicked(z) { run = crate::orders::KEYS + n; }
                }
            }
        }
        for (k, z) in lanes.iter().enumerate() { if k != CHART && k != DEPTH && u.clicked(*z) { run = LANE + k as u32; } }
        run
    }
    fn paint_bar(&self, u: &mut Ui, mut r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small, f) = (u.bold(), u.small(), u.font());
        u.fill(r, t.field);
        u.c.hline(r.x, r.r(), r.y, t.line);
        let page = if self.stage.term != 0 { 3 } else { self.watch.page };
        for (n, name) in [(1, "All functions"), (2, "Indicators"), (3, "Terminal")] {
            let q = r.right(u.c.text_w(name, b) + u.px(26));
            let on = page == n;
            u.fill(q, if on { t.accent } else if u.over(q) { t.hover } else { t.raised });
            u.c.text_in(q, name, b, if on { crate::lead::over(t.accent) } else { t.text }, Align::Center);
            u.c.vline(q.x, q.y, q.b(), t.line);
            if u.clicked(q) { run = PAGE + n as u32; }
        }
        if self.credit.0 { let w = crate::dlg::logos(u, r.r() - u.px(8), r.y + u.px(18), u.px(16)); r.right(w + u.px(16)); }
        let k = self.lane.0;
        let mut q = r.left(u.px(STACK).min(r.w / 4));
        q.left(u.px(12));
        let (col, text) = self.link_state();
        u.c.text_in(q.top(u.px(24)), &text, small, col, Align::Left);
        u.c.text_in(q, LANES[k], b, t.text, Align::Left);
        if !self.tool.is_empty() || self.news().is_some() {
            let s = if self.tool.is_empty() { self.news().unwrap_or_default().to_string() } else { format!("{}: click on the chart. Esc ends it.", self.tool) };
            u.c.text_in(r, &s, f, if self.tool.is_empty() { t.text } else { t.accent }, Align::Left);
            return run;
        }
        let l = &self.set.lanes;
        let c = self.active().and_then(|k| self.charts.get(&k));
        let one = |id: u32, own: &str| (funcs::label(id, own), String::new(), id);
        let mut v: Vec<(String, String, u32)> = match k {
            TPO => vec![("Letters".into(), format!("{} minutes", l.minutes), NEXT)],
            FEET => vec![("Figures".into(), ["Bid x ask", "Delta", "Total"][l.feet.min(2)].into(), NEXT + 2)],
            DEPTH => vec![one(33564, "Trade Window"), one(33574, "DOM On Chart"), one(60_147, "Attached Orders"), one(60_109, "Reverse"), one(60_112, "Cancel All"), one(33810, "Market Depth")],
            VOLUME => vec![("Volume of".into(), if l.view { "Bars in view" } else { "Today" }.into(), NEXT + 4)],
            TRADES => vec![("Smallest trade".into(), l.least.to_string(), NEXT + 5), one(33538, "Time and Sales")],
            _ => vec![("Period".into(), c.map_or(String::new(), |c| c.set.period().name()), 33560), one(33142, "Symbol"), one(32809, "Line"), one(32907, "Ray"), one(32916, "Horizontal Line"), one(33547, "Rectangle"), one(34507, "Alert"), one(32983, "Replay"), one(32794, "Chart Settings")],
        };
        if k != CHART { v.push(("Hide lane".into(), String::new(), HIDE + k as u32)); }
        for i in &l.off { if *i < LANES.len() { v.push((format!("Show {}", LANES[*i]), String::new(), HIDE + *i as u32)); } }
        for (n, note, id) in v {
            let w = u.c.text_w(&n, b).max(u.c.text_w(&note, small)) + u.px(18);
            if w > r.w { break; }
            let q = r.left(w);
            if u.over(q) { u.fill(rect(q.x, q.y + 1, q.w, q.h), t.hover); }
            let z = rect(q.x + u.px(9), q.y, q.w, q.h);
            if note.is_empty() { u.c.text_in(z, &n, b, t.text, Align::Left); } else {
                u.c.text_in(rect(z.x, z.y + u.px(6), z.w, u.px(20)), &n, b, t.text, Align::Left);
                u.c.text_in(rect(z.x, z.y + u.px(26), z.w, u.px(18)), &note, small, t.dim, Align::Left);
            }
            if u.clicked(q) { run = id; }
        }
        run
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn geo(lo: f64, hi: f64) -> Geo { Geo { r: rect(0, 10, 300, 600), lo, hi, log: false, inv: false, first: 0, end: 1, x0: 0.0, sp: 1.0, s: 1.0, back: Rgb::default(), clock: None } }
    #[test]
    fn the_chart_has_room_and_lanes_do_not_overlap() {
        for w in [2560, 1440, 1000, 640] { for page in 0..4 { for set in [false, true] { for off in [&[][..], &[0, 3][..], &[1][..]] {
            let p = plan(w, 1.0, page, off, set);
            assert!(p.lanes[CHART].1 - p.lanes[CHART].0 >= 150, "{w} {page} {set} {p:?}");
            assert!(p.lanes.windows(2).all(|v| v[0].1 <= v[1].0) && p.lanes[5].1 <= w && p.price.1 <= p.lanes[DEPTH].0);
            if off.contains(&0) { assert_eq!(p.lanes[TPO].0, p.lanes[TPO].1); }
        } } } }
    }
    #[test]
    fn rows_are_high_enough_and_meet() {
        for (lo, hi) in [(7000.0, 7010.0), (7000.0, 7100.0), (7000.0, 9000.0)] {
            let r = Rows::new(geo(lo, hi), 0.25, 14, 5);
            assert!([1, 2, 5, 10, 20, 50, 100, 200, 500].contains(&r.join), "{}", r.join);
            let k = r.of((lo / 0.25) as i64) + 2;
            let (a, b) = (r.at(k, 0, 9), r.at(k + 1, 0, 9));
            assert!(a.h >= 13 && (b.b() - a.y).abs() <= 1, "{a:?} {b:?}");
            assert_eq!(r.of(k * r.join + r.join - 1), k);
        }
    }
}
