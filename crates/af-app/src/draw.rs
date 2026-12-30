use crate::chart::{Chart, Study, VISIBLE};
use crate::data::Hub;
use crate::model::*;
use crate::prof::{self, Cols};
use af_chart::bars::Period;
use af_chart::heatmap::tape::Grid;
use af_core::store::{civil, DAY};
use af_core::{Nanos, Side};
use af_sdk_sys::*;
use af_ui::gfx::lerp;
use af_ui::{rect, Align, Canvas, Font, Rect, Rgb, NONE, THEME};

#[derive(Clone, Copy, Debug)]
pub struct Geo {
    pub r: Rect,
    pub lo: f64,
    pub hi: f64,
    pub log: bool,
    pub inv: bool,
    pub first: usize,
    pub end: usize,
    pub x0: f32,
    pub sp: f32,
    pub s: f32,
    pub back: Rgb,
    pub clock: Option<(Nanos, f64)>,
}
impl Geo {
    pub fn tx(&self, t: Nanos) -> f32 {
        let (right, npp) = self.clock.unwrap_or((0, 1.0));
        self.r.r() as f32 - ((right - t) as f64 / npp) as f32
    }
    pub fn time(&self, x: f32) -> Nanos {
        let (right, npp) = self.clock.unwrap_or((0, 1.0));
        right - ((self.r.r() as f32 - x) as f64 * npp) as i64
    }
    pub fn x(&self, i: f32) -> f32 {
        self.x0 + (i - self.first as f32) * self.sp
    }
    pub fn bar(&self, x: f32) -> f64 {
        self.first as f64 + ((x - self.x0) / self.sp) as f64
    }
    pub fn y(&self, v: f64) -> f32 {
        let t = if self.log { (v.max(1e-9).ln() - self.lo.max(1e-9).ln()) / (self.hi.max(1e-9).ln() - self.lo.max(1e-9).ln()) } else { (v - self.lo) / (self.hi - self.lo) };
        let t = if self.inv { 1.0 - t } else { t };
        (self.r.b() as f64 - t * self.r.h as f64).clamp(-30_000.0, 30_000.0) as f32
    }
    pub fn span(&self, d: f64) -> f32 {
        if self.log { let m = self.val((self.r.y + self.r.h / 2) as f32); (self.y(m) - self.y(m + d)).abs() } else { (d / (self.hi - self.lo) * self.r.h as f64).abs() as f32 }
    }
    pub fn val(&self, y: f32) -> f64 {
        let t = (self.r.b() as f64 - y as f64) / self.r.h.max(1) as f64;
        let t = if self.inv { 1.0 - t } else { t };
        if self.log { (self.lo.max(1e-9).ln() + t * (self.hi.max(1e-9).ln() - self.lo.max(1e-9).ln())).exp() } else { self.lo + t * (self.hi - self.lo) }
    }
}

#[derive(Default)]
pub struct Layout {
    pub all: Rect,
    pub rows: i32,
    pub plot: Rect,
    pub scale: Rect,
    pub time: Rect,
    pub scroll: Rect,
    pub geos: Vec<(usize, Geo)>,
    pub first: usize,
    pub end: usize,
    pub cols: Option<Cols>,
    pub dom: Rect,
    pub btns: Rect,
    pub burger: Rect,
    pub side: Rect,
    pub auto: Rect,
    pub log: Rect,
    pub latest: Rect,
    pub tags: Vec<(String, Rect)>,
    pub names: Vec<(usize, Rect)>,
}
impl Layout {
    pub fn name(&self, x: i32, y: i32) -> Option<(usize, Rect, Option<usize>)> {
        let (k, r) = self.names.iter().find(|n| n.1.has(x, y))?;
        let b = (r.r() - 1 - x) / r.h;
        Some((*k, *r, (b < 3).then(|| 2 - b as usize)))
    }
    pub fn downward(&self) -> Vec<(usize, Geo)> {
        let mut v = self.geos.clone();
        v.sort_by_key(|g| g.1.r.y);
        v
    }
    pub fn region(&self, y: i32) -> Option<&(usize, Geo)> {
        self.geos.iter().find(|g| y >= g.1.r.y && y < g.1.r.b())
    }
}

#[derive(Default)]
pub struct Pointer {
    pub at: Option<(i32, i32)>,
    pub cross: bool,
    pub pts: Vec<(Nanos, f64)>,
    pub press: (i32, i32),
    pub region: usize,
    pub sel: Option<u32>,
    pub drag: Drag,
    pub lent: Option<(u32, u32, u32)>,
    pub unzoom: Option<Look>,
    pub far: Option<(Nanos, f64)>,
}
#[derive(Default, Clone, Debug, PartialEq)]
pub enum Drag {
    #[default]
    None,
    Pan { x: i32, y: i32, pos: f32, top: f64, bottom: f64 },
    Scale { y: i32, top: f64, bottom: f64, moving: bool },
    Time { x: i32, sp: f32 },
    Split { k: usize },
    Zoom { x: i32, y: i32 },
    Draw { id: u32, point: Option<usize>, from: (Nanos, f64), pts: Vec<(Nanos, f64)>, copy: bool },
    Order { tag: String, px: i64 },
    Anchor { k: usize },
    Bar { x: i32, off: i32 },
}

pub struct Ctx<'a> {
    pub set: &'a Settings,
    pub hub: Option<&'a Hub>,
    pub quote: Option<&'a Hub>,
    pub ratio: f64,
    pub trade: &'a crate::trade::Trade,
    pub active: bool,
    pub framed: bool,
    pub tool: &'a str,
    pub others: Vec<Drawing>,
    pub head: Option<crate::lead::Head>,
    pub mist: Option<((i32, i32), (i32, i32))>,
    pub levels: bool,
    pub edited: Option<u32>,
    pub mark: Option<(Nanos, i64, String)>,
    pub bare: bool,
    pub track: Option<(i32, bool)>,
    pub plan: Vec<(f64, String)>,
}

pub fn font(g: &Geo, px: i32) -> Font {
    Font { face: "Segoe UI", px: (px as f32 * g.s) as i32, weight: 400 }
}
fn num(px: f32, s: f32) -> Font {
    Font { face: "Bahnschrift", px: (px * s) as i32, weight: 400 }
}

#[allow(clippy::too_many_arguments)]
fn rule(c: &mut Canvas, g: &Gfx, key: &str, q: Rgb, (x, y): (i32, i32), len: i32, up: bool, (on, off): (i32, i32), a: f32, s: f32) {
    const USUAL: u32 = 9;
    let (w, l) = g.stroke(key, 1.0, USUAL);
    let th = if w <= 1.0 { 1 } else { ((w * s).round() as i32).max(1) };
    let (x0, y0) = if up { (x - th / 2, y) } else { (x, y - th / 2) };
    if l == USUAL && off > 0 { return c.dashes(x0, y0, len, up, th, on, off, q, a); }
    if l == USUAL || l == 0 { return c.fill_a(if up { rect(x0, y0, th, len) } else { rect(x0, y0, len, th) }, q, a); }
    let (x, y) = (x0 as f32 + if up { th as f32 / 2.0 } else { 0.0 }, y0 as f32 + if up { 0.0 } else { th as f32 / 2.0 });
    let (x1, y1) = if up { (x, y + len as f32) } else { (x + len as f32, y) };
    c.styled(x, y, x1, y1, th as f32, l, q, a);
}
pub fn order_key(t: &crate::trade::Trade, o: &af_core::OrderState) -> (&'static str, &'static str) {
    let k = match (o.req.side == Side::Buy, matches!(o.req.kind, af_core::OrderKind::Stop(_) | af_core::OrderKind::StopLimit { .. })) { (true, false) => "buy_limit", (false, false) => "sell_limit", (true, true) => "buy_stop", (false, true) => "sell_stop" };
    (if !t.child(&o.client_tag) { k } else { match k { "buy_limit" => "buy_target", "sell_limit" => "sell_target", "buy_stop" => "buy_exit", _ => "sell_exit" } }, k)
}

pub fn date_time(l: i64) -> String {
    let (y, m, d) = civil(l.div_euclid(86_400));
    let t = l.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02}  {:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
}
const MON: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const WD: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];

pub fn nice(raw: f64, tick: f64) -> f64 {
    if crate::model::format_for(tick) < 11 { return tick * 2f64.powf((raw / tick).max(1.0).log2().ceil()); }
    let p = 10f64.powf(raw.max(1e-12).log10().floor());
    let v = [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().map(|m| m * p).find(|v| *v >= raw).unwrap_or(10.0 * p);
    if tick > 0.0 { (v / tick).ceil().max(1.0) * tick } else { v }
}

fn chip(c: &mut Canvas, x: i32, y: i32, s: &str, f: Font, fg: Rgb, bg: Rgb) -> i32 {
    let (w, h) = (c.text_w(s, f), c.text_h(f));
    c.round(rect(x, y, w + 8, h + 2), 3, Some(bg), None);
    let (a, b) = (af_ui::luma(fg), af_ui::luma(bg));
    let fg = if (a - b).abs() >= 0.45 { fg } else if b > 0.42 { 0x101010 } else { 0xffffff };
    if bg != NONE { c.text(x + 4, y + 1, s, f, fg); }
    w + 12
}

fn title_bar(c: &mut Canvas, ch: &Chart, lay: &mut Layout, active: bool, s: f32, head: Option<&crate::lead::Head>) -> Rect {
    let px = |v: i32| (v as f32 * s).round() as i32;
    let (all, small) = (c.bounds(), Font { face: "Segoe UI", px: px(12), weight: 400 });
    let mut a = all;
    let t = a.top(px(24));
    let back = head.filter(|_| active).map(|h| h.color);
    let (text, dim) = match back { Some(b) => { let f = crate::lead::over(b); (f, lerp(b, f, 0.75)) } None => (if active { THEME.text } else { THEME.dim }, THEME.dim) };
    c.fill(t, back.unwrap_or(if active { THEME.raised } else { THEME.panel }));
    if active && head.is_none() { c.fill(rect(t.x, t.y, t.w, px(2)), THEME.accent); }
    let mut q = t.inset(px(3));
    lay.btns = q.right(px(66));
    lay.burger = q.left(px(22));
    for k in 0..3 { c.fill(rect(lay.burger.x + px(5), lay.burger.y + px(5 + 4 * k), px(11), px(1).max(1)), dim); }
    q.left(px(3));
    match head {
        Some(h) => {
            let bold = Font { weight: 600, ..small };
            let n = q.left(px(22));
            c.round(rect(n.x, n.y + px(1), px(18), n.h - px(2)), px(3), Some(if active { lerp(h.color, crate::lead::over(h.color), 0.18) } else { lerp(THEME.panel, h.color, 0.35) }), None);
            c.text_in(rect(n.x, n.y, px(18), n.h), &h.n.to_string(), bold, if active { text } else { THEME.text }, Align::Center);
            let w = c.text_w(&h.last, bold) + px(12);
            if w < q.w / 2 { let p = q.right(w); c.text_in(p, &h.last, bold, if active { text } else { THEME.text }, Align::Center); }
            let name = ch.title();
            let w = (c.text_w(&name, bold) + px(12)).min(q.w);
            c.text_in(q.left(w), &name, bold, if active { text } else { THEME.text }, Align::Left);
            let on: Vec<String> = ch.studies.iter().filter(|s| !s.set.hide).map(|s| s.name()).collect();
            c.text_in(q, &on.join(", "), small, dim, Align::Left);
        }
        None => c.text_in(q, &format!("{} | {}", ch.title(), ch.set.desc), small, text, Align::Left),
    }
    for k in 0..3 {
        let (cx, cy, r) = ((lay.btns.x + px(11 + 22 * k)) as f32, (t.y + t.h / 2) as f32, 4.0 * s);
        let col = dim;
        match k { 0 => c.line(cx - r, cy + r, cx + r, cy + r, 1.2 * s, col, 1.0), 1 => c.frame(rect((cx - r) as i32, (cy - r) as i32, (2.0 * r) as i32, (2.0 * r) as i32), col), _ => { c.line(cx - r, cy - r, cx + r, cy + r, 1.2 * s, col, 1.0); c.line(cx - r, cy + r, cx + r, cy - r, 1.2 * s, col, 1.0) } }
    }
    c.frame(all, if let Some(b) = back { b } else if active { lerp(THEME.line, THEME.accent, 0.35) } else { THEME.line });
    rect(a.x + 1, a.y, a.w - 2, a.h - 1)
}
fn side(c: &mut Canvas, a: &mut Rect, room: i32, edge: i32) -> Rect {
    if room == 0 { return Rect::default(); }
    let mut q = a.right(room);
    c.fill(q, THEME.panel);
    c.fill(q.left(1), THEME.line);
    q.right(edge);
    q.bottom(edge);
    q
}
pub fn around(c: &mut Canvas, ch: &mut Chart, active: bool, framed: bool, s: f32, head: Option<crate::lead::Head>) {
    let mut lay = Layout { all: c.bounds(), ..Default::default() };
    c.set_clip(lay.all);
    c.fill(lay.all, THEME.bg);
    let own = framed && ch.set.title_bar && !ch.tucked.0;
    lay.plot = if own { title_bar(c, ch, &mut lay, active, s, head.as_ref()) } else { lay.all };
    lay.side = side(c, &mut lay.plot, ch.room, if own { (5.0 * s) as i32 } else { 0 });
    ch.lay = lay;
}

pub fn strip(c: &mut Canvas, ch: &mut Chart, active: bool, s: f32) {
    let mut lay = Layout { all: c.bounds(), ..Default::default() };
    c.set_clip(lay.all);
    title_bar(c, ch, &mut lay, active, s, None);
    ch.lay = lay;
}

pub fn paint(c: &mut Canvas, ch: &mut Chart, x: &Ctx, s: f32) {
    let t0 = std::time::Instant::now();
    let g = x.set.gfx_of(&ch.set);
    let px = |v: i32| (v as f32 * s).round() as i32;
    set_ground(g.background);
    let fs = g.font_size as f32;
    let (small, axis) = (g.fonts.names.on(Font { face: "Segoe UI", px: px(fs as i32), weight: 400 }, s), g.fonts.scale.on(num(fs, s), s));
    let all = c.bounds();
    c.set_clip(all);
    match x.mist { Some((at, size)) => af_ui::glass::mist(c, all, at, size, g.background, [g.background, lerp(THEME.dim, THEME.sel, 0.5), THEME.sel]), None => c.fill(all, g.background) }
    let mut a = all;
    let mut lay = Layout { all, ..Default::default() };
    let own = x.framed && ch.set.title_bar && !ch.tucked.0;
    if own { a = title_bar(c, ch, &mut lay, x.active, s, x.head.as_ref()); }
    lay.side = side(c, &mut a, ch.room, if own { px(5) } else { 0 });
    if ch.set.scroll_bar && !ch.tucked.1 { lay.scroll = a.bottom(px(8)); }
    if !ch.set.hide_time && x.track.is_none_or(|t| t.1) { let h = c.text_h(axis); lay.time = a.bottom(px(20).max(h + px(4))); }
    if !ch.set.hide_scale && !x.bare {
        let w = (c.text_w(&show(ch.s.bars.last().map_or(1000.0, |b| { let p = b.h as f64 * ch.set.tick; if ch.set.format < 11 { p.trunc() + 1.0 - ch.set.tick } else { p } }), ch.set.format), axis) + px(16)).max(px(56)).max(x.track.map_or(0, |t| t.0));
        lay.scale = if ch.set.left_scale { a.left(w) } else { a.right(w) };
    }
    if ch.set.trade_dom || ch.set.dom_graph {
        let w = if ch.set.dom_bars > 0.0 { (ch.set.dom_bars as f32 * ch.look.spacing * s) as i32 } else { px(ch.set.dom_width.clamp(40.0, 400.0) as i32) };
        lay.dom = a.right((w + if ch.set.trade_dom { px(90) } else { 0 }).clamp(px(20), (a.w - px(60)).max(px(20))));
    }
    let beside = if x.levels && !ch.is_tpo() && !ch.set.trade_dom && !ch.set.dom_graph && ch.set.kind != 0 && a.w > px(420) { a.right((a.w / 5).clamp(px(120), px(264))) } else { rect(0, 0, 0, 0) };
    lay.plot = a;
    let n = ch.s.len();
    let sp = (ch.look.spacing * s).max(0.05);
    let fill = if ch.look.off <= 0 || ch.set.lock_fill { ch.look.fill.max(0) } else { 0 };
    let shown = ((a.w as f32 / sp).ceil() as usize).max(1);
    let tpo = ch.is_tpo();
    ch.look.off = ch.look.off.clamp(0, if tpo { ch.studies.iter().map(|s| s.out.tpo.len()).max().unwrap_or(1) as i32 - 1 } else { n as i32 - 1 }.max(0));
    let last = n.saturating_sub(if tpo { 0 } else { ch.look.off as usize });
    let (first, end) = if tpo { (0, n) } else { (last.saturating_sub(shown.saturating_sub(fill as usize) + 2), last) };
    let x0 = a.r() as f32 - (fill as f32 + 0.5 - ch.look.frac) * sp - (end.saturating_sub(1).saturating_sub(first)) as f32 * sp;
    let moved = (lay.first, lay.end) != (first, end) && (ch.lay.first, ch.lay.end) != (first, end);
    (lay.first, lay.end) = (first, end);
    if let (true, Some(g)) = (ch.look.ratio > 0.0 && ch.look.range == 2 && ch.look.top > ch.look.bottom && !tpo, ch.lay.geos.first()) {
        let (mid, half) = ((ch.look.top + ch.look.bottom) / 2.0, fixed_range(ch.look.ratio, g.1.r.h as f64, sp as f64) / 2.0);
        (ch.look.top, ch.look.bottom) = (mid + half, mid - half);
    }
    if ch.look.range == 2 && ch.look.top == ch.look.bottom && ch.set.trade_dom && lay.plot.h > 0 {
        if let Some(b) = ch.s.bars.last() { let (p, half) = (b.c as f64 * ch.set.tick, lay.plot.h as f64 / (16.0 * s as f64) * ch.set.tick * ch.set.dom_join.max(1.0) / 2.0); (ch.look.top, ch.look.bottom, ch.look.follow) = (p + half, p - half, 3); }
    }
    if ch.look.range == 2 && ch.look.top > ch.look.bottom && ch.look.off <= 0 && ch.view.drag == Drag::None && !tpo { follow(ch); }
    let used: Vec<usize> = {
        let mut v: Vec<usize> = ch.studies.iter().filter(|s| !s.set.hide && !ch.set.hide_studies && !s.def.subs.is_empty()).map(|s| ch.reg(s.set.region)).chain([1]).collect();
        v.sort_unstable_by_key(|r| ch.reg(*r));
        v.dedup();
        if tpo { v = vec![1]; }
        v
    };
    if ch.heights.len() < 12 { ch.heights = (0..12).map(|k| if k == 0 { 3.0 } else { 1.0 }).collect(); }
    let sum: f32 = used.iter().map(|r| ch.heights[r - 1]).sum();
    let mut y = a.y;
    let mut rects = vec![];
    for (k, r) in used.iter().enumerate() {
        let h = if k + 1 == used.len() { a.b() - y } else { (a.h as f32 * ch.heights[r - 1] / sum) as i32 };
        rects.push((*r, rect(a.x, y, a.w, h)));
        y += h;
    }
    let lines: Vec<i32> = rects.iter().skip(1).map(|r| r.1.y).collect();
    rects.sort_by_key(|r| r.0 != 1);
    if moved { ch.lay.first = first; ch.lay.end = end; ch.redo_visible(); }
    let rows = if ch.set.wrap_header { ch.lay.rows.clamp(1, 6) } else { 1 };
    let head_f = g.fonts.header.on(num(fs, s), s);
    let head_line = px(18).max(c.text_h(head_f) + px(2));
    let head_h = head_line * rows;
    let over = |no: usize| ch.set.data_line.get(ch.reg(no) - 1).is_some_and(|d| *d > 0);
    for (no, r) in &rects {
        let top = r.y == a.y;
        let pad = if top { head_h } else { px(2) } + if *no == 1 || over(*no) { 0 } else { px(12) };
        let inner = rect(r.x, r.y + pad.min(r.h / 3), r.w, r.h - pad.min(r.h / 3) - px(4));
        let mut geo = Geo { r: inner, lo: 0.0, hi: 1.0, log: *no == 1 && ch.set.log, inv: ch.set.invert && *no == 1, first, end, x0, sp, s, back: g.background, clock: None };
        let (lo, hi) = range(ch, *no, &geo, x);
        (geo.lo, geo.hi) = (lo, hi);
        lay.geos.push((*no, geo));
    }
    let main = lay.geos[0].1;
    if tpo { if let Some(st) = ch.study(prof::TPO).map(|k| &ch.studies[k]) { let vol = ch.studies.iter().any(|s| s.def.id == prof::VBP && !s.set.hide && s.ins().pick(33) == 4); lay.cols = Some(prof::tpo_cols(&st.ins(), &st.out.tpo, &main, ch.look.off, ch.look.shift * s, vol)); } }

    let axes = |c: &mut Canvas, ch: &Chart| {
        if ch.set.grid_v || !ch.set.hide_time { time_axis(c, ch, &lay, &main, &g, small, axis, s); }
        for (no, geo) in &lay.geos {
            if *no != 1 && ch.studies.iter().filter(|s| !s.set.hide && ch.reg(s.set.region) == *no).all(|s| s.def.id == crate::opt::SURFACE || matches!(s.def.id.as_str(), crate::built::VALUES | crate::built::VALUES2)) { continue; }
            let fmt = if *no == 1 { ch.set.format } else { ch.studies.iter().find(|s| ch.reg(s.set.region) == *no).map_or(13, |s| if s.set.format == 20 { s.own_format() } else { s.set.format }) };
            value_axis(c, ch, &lay, geo, *no, &g, axis, fmt, s);
        }
    };
    if !ch.set.grid_above { axes(c, ch); }
    if ch.set.region_lines { for y in lines { rule(c, &g, "region", g.tint("region"), (a.x, y), a.w, false, (1, 0), 1.0, s); } }

    let old = c.clip(a);
    if let (true, Some(h)) = (ch.set.heat && !tpo, x.hub) { heat(c, ch, &main, h, g.background); } else { ch.heat = None; }
    let own = |c: &mut Canvas, ch: &Chart, lay: &Layout, under: bool| {
        if ch.set.hide_drawings { return; }
        for d in ch.drawings.iter().filter(|d| ch.shows(d)).chain(x.others.iter().filter(|d| !d.hidden || ch.set.show_hidden)).filter(|d| under == (d.style.under || if crate::tools::filled(d) { ch.set.under_fill } else { ch.set.under_plain })) {
            if let Some((_, geo)) = lay.geos.iter().find(|q| q.0 == d.region.max(1)) { crate::tools::draw(c, ch, geo, lay.cols.as_ref(), d, ch.view.sel == Some(d.id)); }
        }
    };
    own(c, ch, &lay, true);
    if !ch.set.hide_studies { for st in ch.studies.iter().filter(|s| s.set.under && !s.set.hide) { study(c, ch, st, &lay, &g); } }
    if !ch.set.hide_studies && !tpo { for st in ch.studies.iter().filter(|s| !s.set.hide) { if let Some((_, g)) = lay.geos.iter().find(|q| q.0 == ch.reg(st.set.region)) { let q = c.clip(g.r); draws(c, g, st, true); c.set_clip(q); } } }
    if !tpo && !ch.studies.iter().any(|s| s.set.main_graph && !s.set.hide) { let q = c.clip(main.r); bars(c, ch, &main, &g, None); if ch.set.zoom_foot && crate::foot::study(ch).is_none() { crate::foot::draw(c, &main, &crate::foot::plain(), ch, 11.0); } c.set_clip(q); }
    if tpo {
        let k = ch.study(prof::TPO).unwrap();
        let vol = ch.studies.iter().find(|s| s.def.id == prof::VBP && !s.set.hide && s.ins().pick(33) == 4).map(|s| s.ins());
        if let Some(cols) = &lay.cols { prof::tpo_draw(c, &main, &ch.studies[k].ins(), &ch.studies[k].out.tpo, cols, &ch.s, ch.set.tick, ch.set.format, vol.as_ref()); }
    }
    if !ch.set.hide_studies { for st in ch.studies.iter().filter(|s| !s.set.under && !s.set.hide) { study(c, ch, st, &lay, &g); } }
    if let Some(st) = x.edited.and_then(|id| ch.studies.iter().find(|s| s.set.id == id && !s.set.hide)) {
        crate::focus::gray(c, lay.plot, g.background);
        study(c, ch, st, &lay, &g);
        if let Some((_, geo)) = lay.geos.iter().find(|q| q.0 == ch.reg(st.set.region)).filter(|_| !tpo) { let q = c.clip(geo.r); draws(c, geo, st, false); c.set_clip(q); }
    }
    own(c, ch, &lay, false);
    if ch.set.study_top && !ch.set.hide_studies && !tpo { for st in ch.studies.iter().filter(|s| !s.set.hide) { if let Some((_, g)) = lay.geos.iter().find(|q| q.0 == ch.reg(st.set.region)) { let q = c.clip(g.r); draws(c, g, st, false); c.set_clip(q); } } }
    for (_, x, y) in crate::tools::anchors(ch, &main) {
        c.line(x, y - 9.0 * s, x, y - 4.0 * s, 1.5 * s, THEME.warn, 1.0);
        c.circle(x, y, 5.0 * s, 0.0, THEME.bg, 0.9);
        c.circle(x, y, 5.0 * s, 1.8 * s, THEME.warn, 1.0);
    }
    if ch.set.show_rollover && !tpo { rollovers(c, ch, &lay, &main, small, &g); }
    let plain = num(fs, s);
    let tags = quotes(c, ch, x, &main, &g, g.fonts.orders.on(plain, s), s);
    c.set_clip(old);
    if ch.set.grid_above { axes(c, ch); }
    if let Some((t, px, name)) = x.mark.as_ref().filter(|_| !tpo) {
        let (at, r) = (main.x(ch.index_of(*t - 1) as f32), main.r);
        if at >= r.x as f32 && at <= r.r() as f32 {
            let bold = Font { weight: 600, ..small };
            c.styled(at, r.y as f32, at, r.b() as f32, 1.5 * s, 1, THEME.accent, 0.9);
            if *px != 0 { let y = main.y(*px as f64 * ch.set.tick) as i32; c.fill(c.clip_rect().and(rect(at as i32 - px5(s), y - px5(s), 2 * px5(s), 2 * px5(s))), THEME.accent); }
            let w = c.text_w(name, bold) + (14.0 * s) as i32;
            let z = rect((at as i32 - w / 2).clamp(r.x, (r.r() - w - (44.0 * s) as i32).max(r.x)), r.b() - (24.0 * s) as i32, w, (20.0 * s) as i32);
            c.fill(z, THEME.accent);
            c.text_in(z, name, bold, crate::lead::over(THEME.accent), Align::Center);
        }
    }
    let mut from = main.r.y;
    for (p, name) in &x.plan {
        let y = main.y(*p) as i32;
        if y <= main.r.y || y >= main.r.b() { continue; }
        c.styled(main.r.x as f32, y as f32, main.r.r() as f32, y as f32, 1.2 * s, 1, THEME.accent, 0.9);
        let w = c.text_w(name, small) + px(12);
        if name.is_empty() || (y - from).abs() < px(16) { continue; }
        from = y;
        let z = rect(main.r.x + main.r.w / 4, y - px(9), w, px(18));
        c.fill(z, g.background);
        c.text_in(z, name, small, THEME.accent, Align::Center);
    }
    if beside.w > 0 { crate::focus::levels(c, ch, x, &main, beside, &g, Font { px: px(11), ..small }); }
    if lay.dom.w > 0 { dom(c, ch, x, &main, &lay, &g, g.fonts.dom.on(plain, s), s); }
    last_price(c, ch, x, &main, &lay, &g, axis, s);
    lay.rows = header(c, ch, x, rect(a.x, a.y, all.r() - a.x, head_h), head_line, &g, head_f, s);
    if ch.set.wrap_header && lay.rows != rows { ch.dirty = true; }
    if ch.set.trade_mode { mode_box(c, x, main.r, &g, small, s); }
    lay.names = region_lines(c, ch, &lay, small, g.tint("names"), !x.set.hide_inputs);
    let at = lay.names.iter().filter(|n| main.r.has(n.1.x, n.1.y)).fold(rect(main.r.x, main.r.y + 2, 0, 0), |a, n| { let (x, y) = (a.x.min(n.1.x), a.y.min(n.1.y)); rect(x, y, a.r().max(n.1.r()) - x, a.b().max(n.1.b()) - y) });
    crate::news::draw(c, &main, ch, at, crate::data::now(), &|t| main.x(ch.index_of(t) as f32));
    let periods = ch.study(crate::prof::TPO).filter(|_| tpo).map(|k| &ch.studies[k].out.tpo);
    crate::regime::draw(c, &main, ch, at, &|b| match (periods, &ch.lay.cols) {
        (Some(t), Some(q)) => match t.iter().position(|t| t.p.bars.start >= b) { Some(k) => q.x.get(k).map_or(0.0, |x| x.0), None => q.x.last().map_or(0.0, |x| x.0 + x.1) },
        _ => main.x(b as f32) - main.sp / 2.0,
    });
    if lay.scroll.h > 0 && n > 0 && !tpo {
        let b = lay.scroll;
        c.fill(b, lerp(g.background, g.text, 0.04));
        let w = ((shown as f32 / (n + shown) as f32) * b.w as f32).max(px(30) as f32) as i32;
        let p = ((n as i32 - ch.look.off) as f32 / n as f32 * (b.w - w) as f32) as i32;
        c.round(rect(b.x + p, b.y + px(2), w, b.h - px(3)), px(3), Some(g.tint(if ch.look.off > 0 { "scroll_back" } else { "scroll_end" })), None);
    }
    if lay.scale.w > 0 && lay.time.h > 0 {
        let mut q = rect(lay.scale.x, lay.time.y, lay.scale.w, lay.time.h);
        lay.log = q.right(q.w / 2);
        lay.auto = q;
        for (q, t, on) in [(lay.auto, "A", ch.look.range < 2), (lay.log, "L", ch.set.log)] { c.text_in(q, t, Font { face: "Segoe UI Semibold", px: axis.px, weight: 600 }, if on { THEME.accent } else { THEME.dim }, Align::Center); }
    }
    if ch.look.off > 0 && !tpo {
        let d = px(26);
        lay.latest = rect(a.r() - d - px(10), a.b() - d - px(10), d, d);
        let (cx, cy, r) = ((lay.latest.x + d / 2) as f32, (lay.latest.y + d / 2) as f32, d as f32 / 2.0);
        c.circle(cx, cy, r, 0.0, THEME.raised, 0.92);
        c.circle(cx, cy, r, 1.2 * s, THEME.accent, 0.8);
        for k in [-3.0, 2.0] { let x = cx + k * s; c.line(x - 2.0 * s, cy - 4.0 * s, x + 2.0 * s, cy, 1.4 * s, THEME.text, 1.0); c.line(x - 2.0 * s, cy + 4.0 * s, x + 2.0 * s, cy, 1.4 * s, THEME.text, 1.0); }
    }
    if n == 0 && x.set.chart_messages {
        let old;
        let t = if x.hub.is_some_and(|h| h.live && h.denied) { "Your login has no right to the data of this exchange. Rithmic or your broker can add it." } else if let (true, Some((_, to))) = (ch.loaded, ch.cover) { let (y, m, d) = af_core::store::civil(to.div_euclid(DAY)); old = format!("The data in the file ends on {y}-{m:02}-{d:02}, before the days this chart loads. Raise Days To Load in the Chart Settings (F5)."); &old } else if ch.loaded && x.hub.is_some_and(|h| h.live && h.answered) { "The data service has no data for this symbol. Check its name with File > Find Symbol." } else if ch.loaded && x.hub.is_some_and(|h| h.live) { "Waiting for data..." } else if !ch.loaded { "Loading..." } else { "No data for this symbol. Connect to the data feed (F11) or import a file (Edit > Import and Load Intraday Data)." };
        c.text_in(rect(a.x + px(10), a.y + a.h / 2, a.w - px(20), px(20)), t, Font { face: "Segoe UI", px: px(13), weight: 400 }, THEME.dim, Align::Center);
    }
    if let Some(r) = &ch.replay { chip(c, a.x + px(8), a.b() - px(24), &format!("REPLAY {}  x{}", if r.run { "\u{25B6}" } else { "||" }, r.speed), small, THEME.bg, THEME.warn); }
    lay.tags = tags;
    ch.lay = lay;
    ch.paint_ms = t0.elapsed().as_secs_f32() * 1000.0;
}

fn fixed_range(ratio: f64, h: f64, spacing: f64) -> f64 {
    ratio * h / spacing.max(0.05)
}
fn follow(ch: &mut Chart) {
    let (Some(b), l, t) = (ch.s.bars.last(), &mut ch.look, ch.set.tick) else { return };
    let (h, lo, c) = (b.h as f64 * t, b.l as f64 * t, b.c as f64 * t);
    let (mid, half) = ((l.top + l.bottom) / 2.0, (l.top - l.bottom) / 2.0);
    let air = half * 0.1;
    let new = match l.follow {
        1 if h > l.top - air => mid + h - l.top + air,
        1 if lo < l.bottom + air => mid - (l.bottom + air - lo),
        2 => (h + lo) / 2.0,
        3 => c,
        4 if (h - mid).abs().max((lo - mid).abs()) > ch.set.recenter * t => (h + lo) / 2.0,
        _ => return,
    };
    (l.top, l.bottom) = (new + half, new - half);
}

fn rollovers(c: &mut Canvas, ch: &Chart, lay: &Layout, g: &Geo, f: Font, gfx: &Gfx) {
    let q = gfx.tint("rollover");
    let today = crate::data::now().div_euclid(DAY);
    let Some(d) = crate::futures::rollover_day(&ch.set.symbol, today) else { return };
    for (day, t) in [(d, "Rollover to the next contract"), (d - 91, "Rollover to this contract")] {
        let i = ch.s.day.partition_point(|x| (*x as i64) < day);
        if i < g.first || i >= g.end || i == 0 { continue; }
        let x = g.x(i as f32 - 0.5) as i32;
        rule(c, gfx, "rollover", q, (x, lay.plot.y), lay.plot.h, true, (6, 4), 0.9, g.s);
        c.text(x + 5, lay.plot.b() - f.px * 2, t, f, q);
    }
}

fn range(ch: &Chart, no: usize, g: &Geo, x: &Ctx) -> (f64, f64) {
    let t = ch.set.tick;
    let l = &ch.look;
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    let mut add = |a: f64, b: f64| { if a.is_finite() && b.is_finite() { lo = lo.min(a); hi = hi.max(b); } };
    if no == 1 {
        if l.range >= 2 && l.top > l.bottom { return (l.bottom, l.top); }
        if ch.is_tpo() {
            let k = ch.study(prof::TPO).unwrap();
            let st = &ch.studies[k];
            let cols = prof::tpo_cols(&st.ins(), &st.out.tpo, g, l.off, l.shift * g.s, true);
            for (p, q) in st.out.tpo.iter().zip(&cols.x) { if q.0 + q.1 > g.r.x as f32 && q.0 < g.r.r() as f32 { add(p.p.px(0) as f64 * t, p.p.px(p.p.count.len() - 1) as f64 * t); let r = (p.ib.0 - p.ib.1) as f64 * 0.5; add((p.ib.1 as f64 - r) * p.p.step as f64 * t, (p.ib.0 as f64 + r) * p.p.step as f64 * t); } }
        } else {
            for b in &ch.s.bars[g.first..g.end] { add(b.l as f64 * t, b.h as f64 * t); }
            if matches!(ch.set.draw, 15..=18) { for q in ch.s.brick.get(g.first..g.end).unwrap_or_default() { add(q[0].min(q[1]) as f64 * t, q[0].max(q[1]) as f64 * t); } }
        }
    }
    let (plo, phi) = (lo, hi);
    let mut add = |a: f64, b: f64| { if a.is_finite() && b.is_finite() { lo = lo.min(a); hi = hi.max(b); } };
    for st in ch.studies.iter().filter(|s| ch.reg(s.set.region) == no && !s.set.hide && !ch.set.hide_studies && !ch.is_tpo() && !(no == 1 && l.range == 1)) {
        if st.def.id == "arcticfox.t_panel" { add(st.set.inputs[1], st.set.inputs[0]); continue; }
        for (k, sb) in st.set.subs.iter().take(st.def.subs.len()).enumerate() {
            if matches!(sb.style, 5 | 18 | 21 | 22 | 36 | 75 | VISIBLE) || st.def.id == SESSION { continue; }
            let v = st.arr(k);
            let r = g.first.min(v.len())..g.end.min(v.len());
            let (a, b) = v[r].iter().filter(|x| x.is_finite() && (sb.style != 26 && !signal(sb.style) || **x != 0.0)).fold((f64::MAX, f64::MIN), |m, x| (m.0.min(*x), m.1.max(*x)));
            if a > b { continue; }
            if no == 1 && phi > plo { let h = phi - plo; add(a.max(plo - h * 0.6), b.min(phi + h * 0.6)); } else { add(a, b); }
            if matches!(sb.style, 1 | 46 | 47 | 55 | 56) && no != 1 { add(0.0, 0.0); }
        }
    }
    if no == 1 { for q in ch.studies.iter().filter(|s| s.def.id == crate::built::CURVE && !s.set.hide).flat_map(|s| &s.out.curve).flat_map(|q| q.1.iter().flatten()) { (lo, hi) = (lo.min(*q), hi.max(*q)); } }
    if lo > hi { return x.hub.and_then(|h| h.last.as_ref()).map_or((0.0, 1.0), |l| (h_px(l.px - 40, t), h_px(l.px + 40, t))); }
    let pad = ((hi - lo) * if no == 1 { 0.06 } else { 0.08 }).max(if no == 1 { t * 2.0 } else { hi.abs() * 1e-4 + 1e-6 });
    (lo - pad, hi + pad)
}
fn h_px(p: i64, t: f64) -> f64 {
    p as f64 * t
}

fn tail(t: String, ch: &Chart) -> String {
    let n = ch.set.right_chars as usize;
    if n == 0 || t.len() <= n || !t.is_ascii() { t } else { t[t.len() - n..].into() }
}

#[allow(clippy::too_many_arguments)]
fn value_axis(c: &mut Canvas, ch: &Chart, lay: &Layout, g: &Geo, no: usize, x: &Gfx, f: Font, fmt: usize, s: f32) {
    let h = c.text_h(f);
    let step = nice((g.hi - g.lo) / (g.r.h as f64 / (h as f64 * 2.6)).max(1.0), if no == 1 { ch.set.tick } else { 0.0 });
    if !(step > 0.0) || (g.hi - g.lo) / step > 500.0 { return; }
    let mut v = (g.lo / step).ceil() * step;
    let (grid, marks, text) = (x.tint("grid_h"), x.tint("scale_lines"), x.tint("scale_text"));
    while v <= g.hi {
        let y = g.y(v) as i32;
        if ch.set.grid_h.get(no - 1).copied().unwrap_or(true) { rule(c, x, "grid_h", grid, (lay.plot.x, y), lay.plot.w, false, (1, 0), 1.0, s); }
        if lay.scale.w > 0 {
            let q = lay.scale;
            c.hline(if ch.set.left_scale { q.r() - 4 } else { q.x }, if ch.set.left_scale { q.r() } else { q.x + 4 }, y, marks);
            let t = if no == 1 { tail(show(v, fmt), ch) } else if g.hi.abs() >= 1e4 && fmt == 13 { big(v) } else { show(v, fmt) };
            if y - h / 2 > g.r.y - (4.0 * s) as i32 { c.text_in(rect(q.x + (6.0 * s) as i32, y - h / 2, q.w - (10.0 * s) as i32, h), &t, f, text, if ch.set.left_scale { Align::Right } else { Align::Left }); }
        }
        v += step;
    }
}

fn ahead(ch: &Chart, count: usize) -> Vec<(i32, i32)> {
    let (s, Some(last)) = (&ch.s, ch.s.bars.last()) else { return vec![] };
    let af_chart::Period::Secs(x) = s.period else { return vec![] };
    let mut v = vec![];
    if x >= 86_400 {
        let off = |d: i64| matches!((d + 4).rem_euclid(7), 0 | 6);
        let open = s.day.iter().rev().take(15).any(|d| off(*d as i64));
        let mut d = *s.day.last().unwrap() as i64;
        while v.len() < count { d += 1; if open || !off(d) || x > 86_400 { v.push((if x > 86_400 { *s.day.last().unwrap() as i64 + (v.len() as i64 + 1) * (x / 86_400) } else { d } as i32, 0)); } }
        return v;
    }
    let sess = &s.opts.sess;
    let mut l = last.ts.div_euclid(1_000_000_000) + af_chart::time::offset(sess.zone, last.ts);
    for _ in 0..count * 20 + 5000 {
        if v.len() >= count { break; }
        l += x;
        if sess.contains(l) { v.push((sess.day(l) as i32, l.rem_euclid(86_400) as i32)); }
    }
    v
}

#[allow(clippy::too_many_arguments)]
fn time_axis(c: &mut Canvas, ch: &Chart, lay: &Layout, g: &Geo, x: &Gfx, f: Font, nf: Font, s: f32) {
    let q = lay.time;
    let day_name = |d: i64| {
        let (y, m, dd) = civil(d);
        let mut t = if ch.set.month_names { format!("{dd} {}", MON[m as usize - 1]) } else { format!("{m:02}-{dd:02}") };
        if dd == 1 && m == 1 { t = format!("{y}"); }
        if ch.set.weekday { t = format!("{} {t}", WD[d.rem_euclid(7) as usize]); }
        t
    };
    if let (true, Some(cols)) = (ch.is_tpo(), &lay.cols) {
        let k = ch.study(prof::TPO).unwrap();
        for (p, (px, w)) in ch.studies[k].out.tpo.iter().zip(&cols.x) {
            if px + w < lay.plot.x as f32 || *px > lay.plot.r() as f32 { continue; }
            rule(c, x, "grid_v", x.tint("grid_v"), ((*px - 10.0 * s) as i32, lay.plot.y), lay.plot.h, true, (1, 0), 1.0, s);
            if q.h > 0 { chip(c, *px as i32, q.y + 2, &day_name(ch.s.day[p.p.bars.start] as i64), f, x.tint("scale_text"), lerp(x.background, x.text, 0.12)); }
        }
        return;
    }
    let long = ch.s.period.is_daily();
    let want = 84.0 * s;
    let bars = (want / g.sp).max(1.0);
    let secs = match ch.s.period { af_chart::Period::Secs(x) if !long => x as f64, _ => 0.0 };
    let step = if secs > 0.0 { [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 10_800, 14_400, 21_600, 43_200, 86_400].into_iter().find(|t| *t as f64 >= bars as f64 * secs).unwrap_or(86_400) } else { 0 };
    let (mut free, mut line) = (i32::MIN / 2, i32::MIN / 2);
    let (mut pd, mut pk) = (i32::MIN, i64::MIN);
    let more = if g.end >= ch.s.len() && ch.set.forward > 0.0 { ahead(ch, (((lay.plot.r() as f32 - g.x(g.end as f32)) / g.sp).ceil().max(0.0) as usize).min(ch.set.forward as usize)) } else { vec![] };
    let when = |i: usize| if i < g.end { (ch.s.day[i], ch.s.time[i]) } else { more[i - g.end] };
    if ch.set.grid_v && ch.set.grid_unit > 0 { grid_lines(c, ch, lay, g, x, g.end + more.len(), &when); }
    let all = g.end + more.len();
    let apart = if all > g.first + 1 { (when(all - 1).0 - when(g.first).0) as f32 / (all - 1 - g.first) as f32 * bars } else { 0.0 };
    let months = if apart < 12.0 { 0 } else { [1i64, 2, 3, 6, 12, 24, 60, 120].into_iter().find(|m| *m as f32 * 30.4 >= apart).unwrap_or(240) };
    for i in g.first..all {
        let (d, t) = when(i);
        let xx = g.x(i as f32) as i32;
        let ((y, m, _), (_, pm, _)) = (civil(d as i64), civil(pd.max(0) as i64));
        let first = pd == i32::MIN;
        let k = if months > 0 { (y * 12 + m as i64 - 1).div_euclid(months) } else if step > 0 { t as i64 / step } else { (i as f32 / bars.ceil()) as i64 };
        let label = if months > 0 {
            (k != pk && !first).then(|| (if months >= 12 || m == 1 { y.to_string() } else { MON[m as usize - 1].to_string() }, months >= 12 || m == 1))
        } else if long || apart >= 0.7 {
            (d != pd && !first && (long && (k != pk || m != pm) || !long)).then(|| (day_name(d as i64), m != pm))
        } else if d != pd && !first { Some((day_name(d as i64), true)) } else if k != pk && pk != i64::MIN {
            let sec = ch.set.seconds || secs > 0.0 && secs < 60.0;
            Some((if sec { format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60) } else { format!("{:02}:{:02}", t / 3600, t / 60 % 60) }, false))
        } else { None };
        (pd, pk) = (d, k);
        let Some((t, strong)) = label else { continue };
        if xx > lay.plot.r() { break; }
        let w = c.text_w(&t, nf) + (10.0 * s) as i32;
        if xx < free && !(strong && xx - line >= (24.0 * s) as i32) { continue; }
        if ch.set.grid_v && ch.set.grid_unit == 0 { let k = if strong { "grid2" } else { "grid_v" }; rule(c, x, k, x.tint(k), (xx, lay.plot.y), lay.plot.h, true, (1, 0), 1.0, s); line = xx; }
        if q.h > 0 && xx >= free {
            if strong && ch.set.highlight_dates { let a = x.tint("dates"); chip(c, xx - w / 2, q.y + 2, &t, nf, a, if a == NONE { a } else { lerp(x.background, a, 0.14) }); } else { c.text(xx - w / 2 + 5, q.y + 3, &t, nf, x.tint("scale_text")); }
            free = xx + w + (8.0 * s) as i32;
        }
    }
}

fn grid_lines(c: &mut Canvas, ch: &Chart, lay: &Layout, g: &Geo, x: &Gfx, end: usize, when: &dyn Fn(usize) -> (i32, i32)) {
    let n = ch.set.grid_n.max(1.0) as i64;
    if ch.set.grid_unit == 9 {
        let mut px = lay.plot.r() - n.max(4) as i32;
        while px > lay.plot.x { rule(c, x, "grid_v", x.tint("grid_v"), (px, lay.plot.y), lay.plot.h, true, (1, 0), 1.0, g.s); px -= n.max(4) as i32; }
        return;
    }
    let sess = &ch.s.opts.sess;
    let key = |i: usize| {
        let (d, t) = when(i);
        let (day, l) = (d as i64, sess.at(d as i64, t as i64));
        match ch.set.grid_unit {
            1 => l.div_euclid(n),
            2 => l.div_euclid(n * 60),
            3 => l.div_euclid(n * 3600),
            4 => day.div_euclid(n),
            5 => af_chart::time::week(day).0.div_euclid(n),
            6 => { let (y, m, _) = civil(day); (y * 12 + m as i64 - 1).div_euclid(n) }
            7 => i as i64 / n,
            8 => (day * 2 + i64::from(!sess.is_evening(l))).div_euclid(n),
            _ => day.div_euclid(n),
        }
    };
    let mut last = i32::MIN / 2;
    for i in g.first.max(1)..end {
        if key(i) == key(i - 1) { continue; }
        let px = g.x(i as f32 - if ch.set.grid_unit == 7 { 0.0 } else { 0.5 }) as i32;
        if px - last < 3 { continue; }
        let k = if x.pens.contains_key("grid2") && when(i).0 != when(i - 1).0 { "grid2" } else { "grid_v" };
        rule(c, x, k, x.tint(k), (px, lay.plot.y), lay.plot.h, true, (1, 0), 1.0, g.s);
        last = px;
    }
}

fn poly_line(c: &mut Canvas, pts: &[(f32, f32)], w: f32, col: Rgb, glow: bool) {
    if glow { for p in pts.windows(2) { c.line(p[0].0, p[0].1, p[1].0, p[1].1, w * 4.0, col, 0.10); } }
    for p in pts.windows(2) { c.line(p[0].0, p[0].1, p[1].0, p[1].1, w, col, 1.0); }
}

fn box_size(ch: &Chart, range: f64) -> f64 {
    match ch.s.period { Period::PnF(s, _) => s as f64 * ch.set.tick, _ => range.max(ch.set.tick) }
}
fn xo_boxes(l: f64, h: f64, st: f64) -> Vec<f64> {
    (0..300).map(|k| l + k as f64 * st).take_while(|p| *p <= h + st * 0.01).collect()
}

fn bars(c: &mut Canvas, ch: &Chart, g: &Geo, x: &Gfx, own: Option<&Study>) {
    let mut x = x.bars();
    let t = ch.set.tick;
    let ty = if own.is_some() && !matches!(ch.set.draw, 0..=3 | 6 | 7) { 1 } else { ch.set.draw };
    let ohlc = matches!(ty, 0 | 6 | 7);
    if ohlc { (x.up, x.down) = (x.tint_or("ohlc_up", x.up), x.tint_or("ohlc_down", x.down)); }
    let x = &x;
    let get = |i: usize| -> Option<(f64, f64, f64, f64)> {
        match own {
            Some(st) => { let v = |k: usize| st.arr(k).get(i).copied().unwrap_or(f64::NAN); let r = (v(0), v(1), v(2), v(3)); (r.3.is_finite() && r.3 != 0.0).then_some(r) }
            None => {
                let b = &ch.s.bars[i];
                let (mut o, mut h, mut l, mut cl) = (b.o, b.h, b.l, b.c);
                if let (15..=18, Some(q)) = (ty, ch.s.brick.get(i)) {
                    if ty < 18 { (h, l) = (q[0], q[0]); }
                    (o, cl) = (q[0], q[1]);
                    (h, l) = (h.max(o).max(cl), l.min(o).min(cl));
                }
                Some((o as f64 * t, h as f64 * t, l as f64 * t, cl as f64 * t))
            }
        }
    };
    if own.is_none() { if let Some(k) = crate::built::main(ch) { return crate::built::draw_main(c, g, ch, &ch.studies[k]); } }
    let foot = if own.is_none() { crate::foot::wanted(ch) } else { None };
    let w = (g.sp * x.shape.width(ty, ch.look.width)).max(1.0);
    let bw = (w.round() as i32 | 1).max(1);
    let thin = g.sp < 3.0 * g.s;
    let end = own.filter(|_| g.end + 1 >= ch.s.len()).map_or(g.end, |o| g.end.max(o.arr(0).len()));
    let paint: Vec<(&Study, usize)> = ch.studies.iter().filter(|s| !s.set.hide && !ch.set.hide_studies && own.map_or(true, |o| s.set.based_on == o.set.id)).flat_map(|s| s.set.subs.iter().take(s.def.subs.len()).enumerate().filter(|(_, b)| matches!(b.style, 18 | 21 | 22)).map(move |(k, _)| (s, k))).collect();
    if matches!(ty, 4 | 5 | 8 | 9 | 10) && own.is_none() {
        let mut p: Vec<(f32, f32)> = vec![];
        for i in g.first..end {
            let (o, h, l, cl) = get(i).unwrap();
            let v = match ty { 8 => o, 9 => (h + l) / 2.0, _ => cl };
            let (xx, y) = (g.x(i as f32), g.y(v));
            if ty == 10 { if let Some(q) = p.last().copied() { p.push((xx - g.sp / 2.0, q.1)); p.push((xx - g.sp / 2.0, y)); } }
            p.push((xx, y));
        }
        if ty == 5 {
            for q in p.windows(2) { for k in q[0].0 as i32..q[1].0 as i32 { let f = (k as f32 - q[0].0) / (q[1].0 - q[0].0).max(0.01); let y = (q[0].1 + (q[1].1 - q[0].1) * f) as i32; c.gradient(rect(k, y, 1, g.r.b() - y), x.line, 0.32, x.line, 0.02); } }
        }
        return poly_line(c, &p, x.line_width as f32 * g.s, x.line, x.glow);
    }
    if ty == 19 { return; }
    for i in g.first..end {
        let Some((o, h, l, cl)) = get(i) else { continue };
        if ch.set.empty_hide && own.is_none() && ch.s.bars[i].trades == 0 && ch.s.bars[i].vol == 0 { continue; }
        if foot.as_ref().is_some_and(|f| crate::foot::covers(f, ch, i)) { continue; }
        let up = cl >= if ohlc && x.shape.ohlc_prev { i.checked_sub(1).and_then(&get).map_or(o, |p| p.3) } else { o };
        let mut col = if up { x.up } else { x.down };
        let mut body = if up { x.up_fill } else { x.down_fill };
        if let Some(st) = own {
            let (s, d) = (&st.set.subs[0], &st.def.subs[0].3);
            let q = st.paint(0, i).or_else(|| ((s.color, s.color2) != (d.color, d.color2)).then_some(if up || s.color2 == 0 { s.color } else { s.color2 }));
            if let Some(q) = q { (col, body) = (q, q); }
        }
        for (s, k) in &paint {
            let v = s.arr(*k).get(i).copied().unwrap_or(f64::NAN);
            if v.is_finite() && v != 0.0 { let q = s.paint(*k, i).unwrap_or(s.set.subs[*k].color); (col, body) = (q, q); }
        }
        let xx = g.x(i as f32);
        let (yo, yh, yl, yc) = (g.y(o), g.y(h), g.y(l), g.y(cl));
        let xi = xx.round() as i32;
        let lw = (g.s.round() as i32).max(1);
        let stick = |c: &mut Canvas, a: f32, b: f32, col: Rgb| c.fill(rect(xi - lw / 2, a.min(b).round() as i32, lw, ((a - b).abs().round() as i32).max(1)), col);
        let cell = |a: f32, b: f32| rect(xi - bw / 2, a.min(b).round() as i32, bw, ((a - b).abs().round() as i32).max(1));
        match ty {
            _ if thin && !matches!(ty, 11 | 12 | 15 | 17) => stick(c, yh, yl, if col == NONE && matches!(ty, 1 | 2 | 18) { body } else { col }),
            1 | 18 if body == NONE => { stick(c, yh, yo.min(yc), col); stick(c, yo.max(yc), yl, col); c.frame(cell(yo, yc), col); }
            1 | 13 | 18 => { stick(c, yh, yl, if x.shape.wick_fill && body != NONE { body } else { col }); if ty != 13 { c.fill(cell(yo, yc), body); } }
            17 => c.fill(cell(yo, yc), body),
            15 => c.fill(cell(g.y(h + box_size(ch, h - l)), yl), body),
            16 => {
                let st = box_size(ch, h - l);
                let r = (bw as f32 / 2.0).min(((g.y(l) - g.y(l + st)) / 2.0).abs()) * 0.8;
                for p in xo_boxes(l, h, st) {
                    let cy = (g.y(p) + g.y(p + st)) / 2.0;
                    if up { c.line(xx - r, cy - r, xx + r, cy + r, lw as f32, col, 1.0); c.line(xx - r, cy + r, xx + r, cy - r, lw as f32, col, 1.0); } else { c.circle(xx, cy, r, lw as f32, col, 1.0); }
                }
            }
            2 => c.fill(cell(yo, yc), body),
            3 | 14 => { stick(c, yh, yo.min(yc), col); stick(c, yo.max(yc), yl, col); if ty == 3 { let q = cell(yo, yc); if up { if col != NONE { c.fill(q, x.background); c.frame(q, col); } } else if body == NONE { c.frame(q, col); } else { c.fill(q, body); } } }
            0 | 6 | 7 => {
                stick(c, yh, yl, col);
                if ty == 0 { c.fill(rect(xi - bw / 2, yo as i32, bw / 2, lw), x.tint_or("bar_open", col)); }
                if ty != 7 { c.fill(rect(xi, yc as i32, bw / 2 + 1, lw), x.tint_or("bar_close", col)); }
            }
            _ => {}
        }
        if matches!(ty, 11..=14) && own.is_none() && g.sp >= 6.0 {
            let part = if x.shape.volume > 0.0 { x.shape.volume as f32 / 100.0 } else { 0.84 };
            let v = ch.levels(i..i + 1).first().map_or(&[][..], |v| v);
            let m = v.iter().map(|l| l.vol()).max().unwrap_or(1).max(1) as f32;
            let vs = ch.s.vap_step;
            let hh = g.span(t * vs as f64).max(1.0);
            let f = num((hh / g.s * 0.8).min(11.0), g.s);
            for l in v {
                let y = g.y((l.px as f64 + (vs - 1) as f64 / 2.0) * t) - hh / 2.0;
                let (r, k) = (rect((xx - g.sp * part / 2.0) as i32, y.round() as i32, (g.sp * part) as i32, (hh.round() as i32 - (hh > 4.0) as i32).max(1)), l.vol() as f32 / m);
                if ty == 11 {
                    let half = r.w / 2;
                    c.fill_a(rect(r.x, r.y, half, r.h), x.tint("vol_bid"), 0.12 + 0.6 * l.bid as f32 / m);
                    c.fill_a(rect(r.x + half, r.y, r.w - half, r.h), x.tint("vol_ask"), 0.12 + 0.6 * l.ask as f32 / m);
                    if hh >= 9.0 * g.s && g.sp >= 44.0 * g.s { c.text_in(rect(r.x, r.y, half - 2, r.h), &vol(l.bid as f64), f, x.text, Align::Right); c.text_in(rect(r.x + half + 2, r.y, half, r.h), &vol(l.ask as f64), f, x.text, Align::Left); }
                } else {
                    c.fill_a(rect(r.x, r.y, (r.w as f32 * k) as i32, r.h), if l.ask >= l.bid { x.up } else { x.down }, 0.55);
                }
            }
        }
    }
}

fn sub_color(ch: &Chart, st: &Study, k: usize, i: usize, x: &Gfx) -> Rgb {
    ink(raw_color(ch, st, k, i, x))
}
fn raw_color(ch: &Chart, st: &Study, k: usize, i: usize, x: &Gfx) -> Rgb {
    let sb = &st.set.subs[k];
    if let Some(q) = st.paint(k, i) { return q; }
    let v = st.arr(k);
    let two = if sb.color2 != 0 { sb.color2 } else { x.down };
    let b = &ch.s.bars[i.min(ch.s.len() - 1)];
    match sb.auto {
        1 if i > 0 => if v[i] >= v[i - 1] { sb.color } else { two },
        2 => if v[i] >= 0.0 { sb.color } else { two },
        3 => if b.c >= b.o { x.up } else { x.down },
        4 if i > 0 => { let a = v[i.saturating_sub(20)..=i].windows(2).map(|w| (w[1] - w[0]).abs()).fold(1e-12, f64::max); lerp(two, sb.color, ((v[i] - v[i - 1]) / a * 0.5 + 0.5) as f32) }
        5 if i > 0 => if b.c >= ch.s.bars[i - 1].c { x.up } else { x.down },
        _ => sb.color,
    }
}

fn study(c: &mut Canvas, ch: &Chart, st: &Study, lay: &Layout, x: &Gfx) {
    let Some(g) = lay.geos.iter().find(|q| q.0 == ch.reg(st.set.region)).map(|q| q.1) else { return };
    if st.def.id == crate::gex::GEX { let q = c.clip(g.r); crate::gex::draw(c, &g, ch, st, ch.set.format); c.set_clip(q); return; }
    if crate::built::text(&st.def.id).is_some() {
        if ch.is_tpo() || ch.s.is_empty() { return; }
        let q = c.clip(g.r);
        let done = crate::built::draw(c, &g, ch, st, x);
        c.set_clip(q);
        if done { return; }
    }
    if crate::opt::text(&st.def.id).is_some() {
        if !ch.is_tpo() { let q = c.clip(g.r); crate::opt::draw(c, &g, ch, &st.def.id, &st.ins(), &st.out.gex.show, &st.out.gex.text, ch.view.at); c.set_clip(q); }
        return;
    }
    if st.def.id == crate::foot::NB {
        if !ch.is_tpo() { let q = c.clip(g.r); crate::foot::draw(c, &g, &st.ins(), ch, 11.0); c.set_clip(q); }
        return;
    }
    if prof::is_vbp(&st.def.id) {
        if !ch.is_tpo() { let q = c.clip(g.r); prof::vbp(c, &g, ch, st, &|i| g.x(i) - g.sp / 2.0); c.set_clip(q); }
        return;
    }
    if st.def.id == crate::big::BIG {
        if !ch.is_tpo() { let q = c.clip(g.r); crate::big::draw(c, &g, &st.ins(), &st.out.big, &ch.s, ch.set.tick, ch.set.format, ch.s.opts.sess.zone, ch.view.at); c.set_clip(q); }
        return;
    }
    if st.def.native || ch.is_tpo() || ch.s.is_empty() { return; }
    let full = rect(g.r.x, lay.plot.y.max(g.r.y - 40), g.r.w, g.r.h + 44);
    let old = c.clip(full);
    let as_bars = st.def.flags & AF_DECL_BARS != 0 && (st.out.prices || !matches!(st.def.id.as_str(), crate::built::OVERLAY | crate::built::SYMBOL | crate::built::DEPTH | crate::built::DEPTH_OLD));
    if as_bars { bars(c, ch, &g, x, Some(st)); }
    let alpha = 1.0 - st.set.transparency as f32 / 100.0;
    let f = font(&g, 11);
    for k in 0..st.set.subs.len() {
        if as_bars && k < 4 { continue; }
        let sb = &st.set.subs[k];
        let v = st.arr(k);
        let sh = sb.shift as i32 + st.inst.as_ref().map_or(0, |z| z.shift(st.def.subs[k].0 as usize - 1));
        let w = (sb.width.max(1.0) as f32 * g.s).max(1.0);
        let at = |i: usize| -> Option<(f32, f32, f64)> { let v = *v.get((i as i32 - sh).try_into().ok().filter(|j: &usize| *j < v.len())?)?; v.is_finite().then(|| (g.x(i as f32), g.y(v), v)) };
        let col = |i: usize| sub_color(ch, st, k, (i as i32 - sh).clamp(0, v.len() as i32 - 1) as usize, x);
        let end = (if g.end + 1 >= ch.s.len() { g.end.max(v.len()) } else { g.end } as i32 + sh.max(0)).max(0) as usize;
        let bw = ((g.sp * ch.look.width) as i32).max(1);
        let zero = g.y(0.0f64.clamp(g.lo, g.hi));
        let r = (sb.width as f32 * 1.3 + 1.0) * g.s;
        match sb.style {
            4 | 5 | 53 | VISIBLE => {}
            0 | 26 | 74 | 54 | 79 | 88 | 92 => {
                if matches!(sb.style, 54 | 79 | 88 | 92) {
                    if let Some((xx, y, _)) = (g.first..end).rev().find_map(at) { let q = col(end - 1); let (a, b) = match sb.style { 54 => (xx, g.r.r() as f32), 79 => (g.r.x as f32, xx), _ => (g.r.x as f32, g.r.r() as f32) }; c.styled(a, y, b, y, w, sb.line as u32, q, 1.0); }
                    continue;
                }
                let mut prev: Option<(f32, f32)> = None;
                for i in g.first.saturating_sub(1)..end {
                    let p = at(i).filter(|p| sb.style != 26 || p.2 != 0.0);
                    if let (Some(a), Some(b)) = (prev, p) {
                        let q = col(i);
                        if x.glow && sb.line == 0 { c.line(a.0, a.1, b.0, b.1, w * 3.5, q, 0.09); }
                        c.styled(a.0, a.1, b.0, b.1, w, sb.line as u32, q, 1.0);
                    }
                    if p.is_some() || sb.style != 26 { prev = p.map(|p| (p.0, p.1)); }
                }
                if let (74, Some(p)) = (sb.style, prev) { c.styled(p.0, p.1, g.r.r() as f32, p.1, w, sb.line as u32, col(end - 1), 1.0); }
            }
            14..=17 | 27 | 28 | 34 | 35 => {
                if !matches!(sb.style, 14 | 16 | 27 | 34) { continue; }
                let Some(j) = (k + 1..st.set.subs.len()).find(|j| matches!(st.set.subs[*j].style, 15 | 17 | 28 | 35)) else { continue };
                let (o, so) = (st.arr(j), st.set.subs[j].shift as i32 + st.inst.as_ref().map_or(0, |z| z.shift(st.def.subs[j].0 as usize - 1)));
                let other = |i: usize| usize::try_from(i as i32 - so).ok().and_then(|i| o.get(i)).filter(|q| q.is_finite());
                let al = if sb.style >= 27 { alpha } else { 1.0 };
                let blocks = matches!(sb.style, 16 | 34);
                for i in g.first..end {
                    let (Some(p), Some(q)) = (at(i), other(i)) else { continue };
                    let (y1, y2) = (p.1, g.y(*q));
                    let color = if p.2 >= *q { col(i) } else { st.set.subs[j].color };
                    if blocks || i + 1 >= end { c.fill_a(rect((p.0 - g.sp / 2.0) as i32, y1.min(y2) as i32, g.sp.ceil() as i32, ((y1 - y2).abs() as i32).max(1)), color, al); continue; }
                    if let (Some(p2), Some(q2)) = (at(i + 1), other(i + 1)) {
                        let y4 = g.y(*q2);
                        for xx in p.0 as i32..p2.0 as i32 { let t = (xx as f32 - p.0) / (p2.0 - p.0).max(0.01); let (a, b) = (y1 + (p2.1 - y1) * t, y2 + (y4 - y2) * t); c.fill_a(rect(xx, a.min(b) as i32, 1, ((a - b).abs() as i32).max(1)), color, al); }
                    }
                }
            }
            45 => {}
            44 => {
                let Some(j) = (k + 1..st.set.subs.len()).find(|j| st.set.subs[*j].style == 45) else { continue };
                let o = st.arr(j);
                for i in g.first..end.min(o.len()) {
                    let Some(p) = at(i).filter(|_| o[i].is_finite()) else { continue };
                    let y = g.y(o[i]);
                    c.fill_a(rect((p.0 - bw as f32 / 2.0) as i32, p.1.min(y) as i32, bw, ((p.1 - y).abs().round() as i32).max(1)), col(i), alpha);
                }
            }
            20 | 62 | 64 | 84 | 87 | 90 => {}
            19 | 61 | 63 | 83 | 86 | 89 => {
                let Some(j) = (k + 1..st.set.subs.len()).find(|j| matches!(st.set.subs[*j].style, 20 | 62 | 64 | 84 | 87 | 90)) else { continue };
                let o = st.arr(j);
                let half = (g.sp * ch.look.width / 2.0).max(2.0);
                for i in g.first..end.min(o.len()) {
                    let (Some(p), q) = (at(i).filter(|p| p.2 != 0.0), o[i]) else { continue };
                    if !q.is_finite() || q == 0.0 { continue; }
                    let (a, b) = match sb.style { 61 | 83 => (p.0 - half, p.0), 63 | 86 => (p.0, p.0 + half), 89 => (p.0 - half / 2.0, p.0 + half / 2.0), _ => (p.0 - half, p.0 + half) };
                    let edge = g.span(ch.set.tick) / 2.0;
                    let (t, u) = (p.1.min(g.y(q)) - edge, p.1.max(g.y(q)) + edge);
                    for e in 0..(w / 3.0).ceil() as i32 { c.frame(rect(a as i32 - e, t as i32 - e, (b - a) as i32 + 2 * e, ((u - t) as i32).max(2) + 2 * e), col(i)); }
                }
            }
            18 | 21 | 22 => {}
            29 | 58 | 80 | 81 | 82 | 23 => { if let Some((_, y, v)) = (g.first..end).rev().find_map(at) { c.text(g.r.x + 6, y as i32 - f.px - 2, &format!("{} {}", st.def.subs[k].1, show(v, fmt(ch, st))), f, col(end - 1)); } }
            _ => {
                let mut prev = None;
                for i in g.first..end {
                    let Some((xx, y, v)) = at(i) else { prev = None; continue };
                    let q = col(i);
                    let xi = xx.round() as i32;
                    let half = g.sp / 2.0;
                    match sb.style {
                        1 | 55 => { let (a, b) = (y.min(zero), y.max(zero)); c.fill(rect(xi - bw / 2, a as i32, bw, ((b - a) as i32).max(1)), q); }
                        46 | 47 | 56 => { let (a, b) = (y.min(zero), y.max(zero)); c.fill_a(rect((xx - half) as i32, a as i32, g.sp.ceil() as i32, ((b - a) as i32).max(1)), q, if sb.style == 46 { 1.0 } else { alpha }); }
                        36 | 75 => if v != 0.0 { c.fill_a(rect((xx - half) as i32, full.y, g.sp.ceil() as i32, full.h), q, if sb.style == 36 { 0.35 } else { alpha * 0.5 }) },
                        3 if st.def.id == SESSION => c.fill(rect((xx - half) as i32, (g.r.b() as f32 - w) as i32, g.sp.ceil() as i32, w.ceil() as i32), q),
                        3 => c.fill(rect((xx - half) as i32, (y - w / 2.0) as i32, g.sp as i32, w as i32), q),
                        6 | 102 => { if let Some(p) = prev { let p: (f32, f32) = p; c.line(p.0 + half, p.1, p.0 + half, y, w, q, 1.0); } c.line(xx - half, y, xx + half, y, w, q, 1.0); }
                        _ if v == 0.0 && (g.lo > 0.0 || signal(sb.style)) => {}
                        2 | 73 | 91 | 30 | 31 | 69 | 71 | 97 => { let y = match sb.style { 30 => g.y(ch.s.bars[i.min(ch.s.len() - 1)].l as f64 * ch.set.tick) + r * 2.0, 31 => g.y(ch.s.bars[i.min(ch.s.len() - 1)].h as f64 * ch.set.tick) - r * 2.0, _ => y }; c.circle(xx, y, r, 0.0, q, if matches!(sb.style, 69 | 71 | 97) { alpha } else { 1.0 }); }
                        70 | 72 => c.circle(xx, y, r, 1.3 * g.s, q, 1.0),
                        7 => c.fill(rect((xx - r) as i32, (y - r) as i32, (2.0 * r) as i32, (2.0 * r) as i32), q),
                        48 | 49 | 67 | 68 => { let n = (w as i32).max(2); c.fill(rect(if sb.style < 60 { xi - n } else { xi + 1 }, y as i32 - n / 2, n, n), q) }
                        8 | 9 | 57 => { c.line(xx - r, y, xx + r, y, w, q, (sb.style != 57) as i32 as f32); c.line(xx, y - r, xx, y + r, w, q, (sb.style != 57) as i32 as f32); if sb.style != 9 { let d = r * 0.7; c.line(xx - d, y - d, xx + d, y + d, w, q, 1.0); c.line(xx - d, y + d, xx + d, y - d, w, q, 1.0); } }
                        10 | 32 => { let y = y + r * 0.8; c.poly(&[(xx, y), (xx + r * 1.3, y + r * 2.0), (xx - r * 1.3, y + r * 2.0)], q, 1.0); }
                        11 | 33 => { let y = y - r * 0.8; c.poly(&[(xx, y), (xx + r * 1.3, y - r * 2.0), (xx - r * 1.3, y - r * 2.0)], q, 1.0); }
                        12 | 40 => c.poly(&[(xx, y), (xx + r * 2.0, y - r * 1.3), (xx + r * 2.0, y + r * 1.3)], q, 1.0),
                        13 | 41..=43 => c.poly(&[(xx, y), (xx - r * 2.0, y - r * 1.3), (xx - r * 2.0, y + r * 1.3)], q, 1.0),
                        37 => c.poly(&[(xx, y - r * 1.4), (xx + r * 1.4, y), (xx, y + r * 1.4), (xx - r * 1.4, y)], q, 1.0),
                        38 => c.fill(rect((xx - half) as i32, (y - w / 2.0) as i32, half as i32, w.ceil() as i32), q),
                        39 => c.fill(rect(xi, (y - w / 2.0) as i32, half as i32, w.ceil() as i32), q),
                        77 | 78 | 95 | 96 | 98 | 99 => { let h = g.span(ch.set.tick).max(1.0); let z = rect(if matches!(sb.style, 77 | 95 | 98) { (xx - half) as i32 } else { xi }, (y - h / 2.0) as i32, half.max(1.0) as i32, h.ceil() as i32); if sb.style >= 98 { c.frame(z, q) } else { c.fill_a(z, q, if sb.style >= 95 { alpha } else { 1.0 }) } }
                        24 | 25 | 59 | 60 => { let base = if matches!(sb.style, 24 | 59) { full.y as f32 } else { full.b() as f32 }; c.fill_a(rect(xi - bw / 2, y.min(base) as i32, bw, (y - base).abs() as i32), q, if sb.style >= 59 { alpha } else { 1.0 }); }
                        50 | 51 | 52 | 76 | 100 | 101 | 103 | 104 => {
                            let t = show(v, fmt(ch, st));
                            let b = &ch.s.bars[i.min(ch.s.len() - 1)];
                            let ty = match sb.style { 50 => g.y(b.h as f64 * ch.set.tick) - f.px as f32 - 4.0, 51 => g.y(b.l as f64 * ch.set.tick) + 3.0, _ => y - f.px as f32 / 2.0 };
                            let tw = c.text_w(&t, f);
                            if tw as f32 <= g.sp * 1.8 { c.text(xi - tw / 2, ty as i32, &t, f, q); }
                        }
                        _ => c.circle(xx, y, r, 0.0, q, 1.0),
                    }
                    prev = Some((xx, y));
                }
            }
        }
    }
    if !ch.set.study_top { draws(c, &g, st, false); }
    c.set_clip(old);
    for (k, sb) in st.set.subs.iter().take(st.def.subs.len()).enumerate().filter(|(_, b)| b.value_label || b.name_label) {
        if let Some(v) = st.arr(k).get(..g.end.min(st.arr(k).len())).and_then(|a| a.iter().rev().find(|v| v.is_finite())) {
            let y = g.y(*v) as i32;
            if y < g.r.y || y > g.r.b() { continue; }
            if sb.value_label && lay.scale.w > 0 { chip(c, lay.scale.x + 2, y - f.px / 2 - 2, &show(*v, fmt(ch, st)), num(11.0, g.s), x.background, sb.color); }
            if sb.name_label { let n = if sb.short.is_empty() { &st.def.subs[k].1 } else { &sb.short }; let w = c.text_w(n, f); c.text(g.r.r() - w - 8, y - f.px - 4, n, f, sb.color); }
        }
    }
}

fn draws(c: &mut Canvas, g: &Geo, st: &Study, behind: bool) {
    draws_with(c, g, st, behind, &|i| g.x(i));
}
fn signal(style: usize) -> bool {
    matches!(style, 10..=13 | 32 | 33 | 40..=43)
}
const SESSION: &str = "arcticfox.t_session";
pub fn draws_with(c: &mut impl crate::tools::Paint, g: &Geo, st: &Study, behind: bool, bx: &dyn Fn(f32) -> f32) {
    let solid = |d: &af_chart::study_host::StudyDraw| 1.0 - d.background.map_or(st.set.transparency as f32, |b| b.min(100) as f32) / 100.0;
    let mut taken: Vec<Rect> = vec![];
    if let Some(z) = &st.inst {
        for d in z.draws().iter().filter(|d| (!matches!(d.kind, AF_LINE | AF_RAY) && d.align & 32 != 0) == behind) {
            let (a, b) = if matches!(d.kind, AF_TEXT | AF_TEXT_BAR) { (d.bar.0, d.bar.0) } else { (d.bar.0.min(d.bar.1), if d.kind == AF_RAY { i32::MAX } else if d.kind == AF_TRIANGLE { d.bar.0.max(d.bar.1).max(d.bar.2) } else { d.bar.0.max(d.bar.1) }) };
            if !(d.y.0 + d.y.1).is_finite() || d.kind != AF_TEXT_FIXED && g.clock.is_none() && (a > g.end as i32 + 60 || b < g.first as i32 - 60) { continue; }
            let low = g.r.b() as f32 - g.r.h as f32 * d.y.0 as f32 / 100.0;
            let (x1, y1) = match d.kind { AF_TEXT_FIXED => (g.r.x as f32 + g.r.w as f32 * d.bar.0 as f32 / 100.0, low), AF_TEXT_BAR => (bx(d.bar.0 as f32), low), _ => (bx(d.bar.0 as f32), g.y(d.y.0)) };
            let (x2, y2) = (bx(d.bar.1 as f32), g.y(d.y.1));
            if g.clock.is_some() && d.kind != AF_TEXT_FIXED && d.kind != AF_RAY && x1.max(x2) < g.r.x as f32 - 300.0 || x1.min(x2) > g.r.r() as f32 + 300.0 && g.clock.is_some() { continue; }
            match d.kind {
                AF_LINE | AF_RAY => { let (mut ex, mut ey) = (x2, y2); if d.kind == AF_RAY && x2 != x1 { ex = g.r.r() as f32; ey = y1 + (y2 - y1) / (x2 - x1) * (ex - x1); } c.styled(x1, y1, ex, ey, (d.width.max(1) as f32) * g.s, d.align & 7, ink(d.color), 1.0); }
                AF_RECT => c.fill_a(rect(x1.min(x2) as i32, y1.min(y2) as i32, (x2 - x1).abs() as i32, (y2 - y1).abs() as i32), d.color, solid(d)),
                AF_TRIANGLE => c.poly(&[(x1, y1), (x2, y2), (bx(d.bar.2 as f32), g.y(d.y.2))], d.color, solid(d)),
                _ => {
                    let f = font(g, d.width.clamp(6, 72) as i32 * 5 / 4);
                    let f = if d.align & 16 != 0 { Font { face: "Segoe UI Semibold", weight: 700, ..f } } else { f };
                    let lines: Vec<&str> = d.text.lines().collect();
                    let (h, far) = (f.px + 3, (d.align >> 8) as i32);
                    let mut spot = 0;
                    if d.align & 64 != 0 {
                        let w = lines.iter().map(|t| c.text_w(t, f)).max().unwrap_or(0);
                        let away = if d.align & 8 != 0 { -h } else { h };
                        let q = rect((x1 as i32 - w / 2).min(g.r.r() - w - 3).max(g.r.x), y1 as i32 + if away < 0 { -f.px - 6 } else { 4 }, w, h);
                        let at = q.y;
                        let seen = (y1 as i32) >= g.r.y && (y1 as i32) < g.r.b();
                        let q = if seen { Rect { y: at.min(g.r.b() - h).max(g.r.y), ..q } } else { q };
                        let Some(k) = (0..6).find(|k| { let q = Rect { y: q.y + k * away, ..q }; (!seen || q.y >= g.r.y && q.b() <= g.r.b()) && !taken.iter().any(|p: &Rect| p.and(q).w > 0 && p.and(q).h > 0) }) else { continue };
                        taken.push(Rect { y: q.y + k * away, ..q });
                        spot = q.y - at + k * away;
                    }
                    let top = spot + y1 as i32 + if d.align & 4 != 0 { 4 + far * h } else if d.align & 8 != 0 { -f.px - 6 - (lines.len() as i32 - 1 + far) * h } else { -f.px / 2 };
                    for (k, t) in lines.iter().enumerate() {
                        let (tw, ty) = (c.text_w(t, f), top + k as i32 * h);
                        let tx = match d.align & 3 { 1 if d.align & 64 != 0 => (x1 as i32 - tw / 2).min(g.r.r() - tw - 3).max(g.r.x), 1 => x1 as i32 - tw / 2, 2 => x1 as i32 - tw, _ => if (x1 as i32) < g.r.r() { (x1 as i32).min((g.r.r() - tw - 3).max(g.r.x)) } else { x1 as i32 } };
                        if let Some(b) = d.background { c.fill_a(rect(tx - 2, ty, tw + 4, f.px + 5), b, 1.0); }
                        c.text(tx, ty, t, f, if d.background.is_some() { d.color } else { crate::model::letters(d.color) });
                    }
                }
            }
        }
    }
}

pub fn fmt(ch: &Chart, st: &Study) -> usize {
    if st.set.format == 20 { if ch.reg(st.set.region) == 1 { ch.set.format } else { st.own_format() } } else { st.set.format }
}

pub struct Heat {
    grid: Grid,
    ends: (f32, f32),
    cols: Vec<Option<i64>>,
}

fn heat(c: &mut Canvas, ch: &mut Chart, g: &Geo, h: &Hub, back: Rgb) {
    let (Some(first), r, n) = (h.tape.first(), g.r, ch.s.len()) else { return };
    let lent = ch.replay.as_ref().map_or(&h.lent, |r| &r.past.lent).clone();
    if n == 0 || r.w < 4 || r.h < 4 || ch.s.period.is_daily() { return; }
    let (t, now, bars) = (ch.set.tick, h.clock(), &ch.s.bars);
    let len = match ch.s.period { af_chart::Period::Secs(x) => x as i64 * 1_000_000_000, _ => i64::MAX };
    let time = |p: f64| -> Nanos {
        let (i, p) = (p.max(0.0) as usize, p.max(0.0));
        let Some(b) = bars.get(i) else { return now };
        let end = bars.get(i + 1).map_or(if len == i64::MAX { now } else { i64::MAX }, |q| q.ts).min(b.ts.saturating_add(len)).max(b.ts);
        (b.ts + ((end - b.ts) as f64 * p.fract()) as i64).min(now)
    };
    let xs: Vec<Nanos> = (0..=r.w).map(|x| time(g.bar((r.x + x) as f32) + 0.5)).collect();
    let (left, right) = (xs[0].max(first), xs[r.w as usize]);
    if right <= left { return; }
    let until = now.min(right + (right - left) / 4);
    let npp = if len < i64::MAX { len as f64 / g.sp as f64 } else { (right - xs[0]) as f64 / r.w as f64 };
    let mut dt = ((npp / 1e6).ceil().max(1.0) as u64).next_power_of_two() as i64 * 1_000_000;
    while (until - left) / dt > 8000 { dt *= 2; }
    let step = h.step();
    let group = step * crate::flow::group(g.span(t) as f64 * step as f64, 1.0);
    let (a, b) = (g.val(r.b() as f32) / t, g.val(r.y as f32) / t);
    let (lo, hi) = (a.min(b), a.max(b));
    let want = left / dt - 1;
    let good = ch.heat.as_ref().is_some_and(|x| { let q = &x.grid; q.dt == dt && q.group == group && !q.stale(&h.tape) && q.p0 as f64 <= lo && (q.p0 + q.rows as i32 * group) as f64 >= hi && q.from <= want && want > q.col.max(until / dt) - q.cols as i64 });
    if !good {
        let (from, span) = (left - (right - left) / 4 - dt, hi - lo);
        let cols = (((until - from) / dt + 1024).clamp(512, 8192) as usize).next_power_of_two();
        let p0 = ((lo - span * 0.25) / group as f64).floor() as i32 * group;
        let ends = ch.heat.take().map_or((0.0, 0.0), |x| x.ends);
        ch.heat = Some(Heat { grid: Grid::new(dt, from, cols, p0, group, (span * 1.5 / group as f64) as usize + 4), ends, cols: vec![] });
    }
    let Heat { grid: q, ends, cols } = ch.heat.as_mut().unwrap();
    q.run(&h.tape, until);
    *cols = xs[..r.w as usize].iter().map(|x| Some(*x / dt).filter(|c| q.has(*c))).collect();
    let row = |p: f64| ((p - q.p0 as f64) / group as f64) as usize;
    let (a, b) = crate::flow::percents(&ch.set.view);
    if let Some(s) = q.spread(left / dt, right / dt, row(lo), row(hi) + 1, a, b) { crate::flow::settle(ends, s, 0.3); }
    let (low, high) = (ends.0, ends.1.max(ends.0 + 1.0));
    let pal = crate::flow::palette(back, ch.set.view.scheme);
    let pal: [Rgb; 256] = std::array::from_fn(|i| pal[((i as f32 / 255.0).max(0.03).powf(0.85) * 255.0) as usize]);
    let end = xs.partition_point(|x| *x < now);
    let clip = c.clip_rect().and(r);
    let (w, px) = (c.w as usize, c.pixels());
    const NONE: u32 = u32::MAX;
    let (mut line, mut at) = (vec![NONE; r.w as usize], usize::MAX);
    for y in clip.y..clip.b() {
        let k = row((g.val(y as f32 + 0.5) / t + 0.5).floor());
        if k >= q.rows { continue; }
        if k != at {
            at = k;
            for (x, (o, c)) in line.iter_mut().zip(cols.iter()).enumerate() {
                let v = c.map_or(0.0, |c| q.column(c)[k]);
                *o = if v <= 0.0 { NONE } else { let z = pal[(((v - low) / (high - low)).clamp(0.0, 1.0) * 255.0) as usize]; if x < end { z } else { lerp(back, z, 0.6) } };
            }
        }
        let s = y as usize * w + r.x as usize;
        for (d, o) in px[s..s + r.w as usize].iter_mut().zip(&line) { if *o != NONE { *d = *o; } }
    }
    if crate::flow::lent_in(&lent, left, right) { c.text_in(rect(r.x + (6.0 * g.s) as i32, r.b() - (20.0 * g.s) as i32, r.w, (18.0 * g.s) as i32), &crate::flow::lent_text(), Font { face: "Segoe UI", px: (12.0 * g.s) as i32, weight: 400 }, lerp(back, crate::gauge::pale(back), 0.7), Align::Left); }
}
impl Heat {
    fn size(&self, x: i32, p: f64) -> Option<f32> {
        let (c, k) = ((*self.cols.get(x as usize)?)?, (p - self.grid.p0 as f64) / self.grid.group as f64);
        self.grid.has(c).then(|| self.grid.column(c).get(k as usize).copied()).flatten()
    }
}

fn quotes(c: &mut Canvas, ch: &Chart, x: &Ctx, g: &Geo, gfx: &Gfx, f: Font, s: f32) -> Vec<(String, Rect)> {
    let mut tags = vec![];
    let t = ch.set.tick;
    if let (true, Some(h)) = (ch.set.bid_ask, x.quote) {
        let t = t * x.ratio;
        let x0 = if gfx.shape.quotes_end && !ch.is_tpo() && !ch.s.is_empty() { g.x(ch.s.len() as f32 - 1.0).clamp(g.r.x as f32, g.r.r() as f32) } else { g.r.x as f32 };
        if let (Some(b), Some(a)) = (h.bid(), h.ask()) {
            if ch.set.ba_avg { let y = g.y((a.0 + b.0) as f64 / 2.0 * t); let (w, l) = gfx.stroke("average", 1.0, 1); c.styled(x0, y, g.r.r() as f32, y, w * s, l, gfx.tint("average"), 0.8); } else {
                for (p, k) in [(b.0, "bid_line"), (a.0, "ask_line")] { let (y, (w, l)) = (g.y(p as f64 * t), gfx.stroke(k, 1.0, 1)); c.styled(x0, y, g.r.r() as f32, y, w * s, l, gfx.tint(k), 0.8); }
            }
        }
    }
    if let Some((_, y)) = ch.view.at.filter(|p| ch.set.trade_mode && x.tool.is_empty() && g.r.has(p.0, p.1) && af_ui::sys::mods().ctrl) {
        let v = (g.val(y as f32) / t).round() * t;
        let (y, q, (w, l)) = (g.y(v), gfx.tint("order_new"), gfx.stroke("order_new", 1.0, 1));
        c.styled(g.r.x as f32, y, g.r.r() as f32, y, w * s, l, q, 0.9);
        order_tag(c, ch, g.r.x + (6.0 * s) as i32, y as i32, &format!("{} @ {}", ch.ticket.qty, show(v, ch.set.format)), f, gfx, q);
    }
    let sym = ch.trade_symbol();
    if ch.set.show_fills && !ch.is_tpo() {
        let from = if ch.set.fills_day > 0.0 { let l = (ch.set.fills_day * 86_400.0 + ch.set.fills_time) as i64; (l - af_chart::time::offset(ch.s.opts.sess.zone, l * 1_000_000_000)) * 1_000_000_000 } else { i64::MIN };
        let day = |ts: i64| (ts + af_chart::time::offset(ch.s.opts.sess.zone, ts) * 1_000_000_000).div_euclid(DAY);
        let today = day(crate::data::now());
        let all: Vec<&crate::trade::Fill> = x.trade.fills.iter().filter(|z| z.sym == sym).collect();
        let on = |z: &crate::trade::Fill| z.ts >= from && (!ch.set.today_fills || day(z.ts) == today);
        let newest = ch.s.len().saturating_sub(1) as f64;
        let at = |z: &crate::trade::Fill| (g.x(ch.index_of(z.ts).min(newest) as f32), g.y(z.px as f64 * t));
        let (exit, links) = crate::trade::matched(&all, ch.set.average == 0);
        for (a, b) in links.into_iter().filter(|l| on(all[l.0]) && on(all[l.1])) {
            let k = if all[a].side == Side::Buy { "fill_line" } else { "fill_line2" };
            let ((x0, y0), (x1, y1), (w, l)) = (at(all[a]), at(all[b]), gfx.stroke(k, 1.0, 1));
            c.styled(x0, y0, x1, y1, w * s, l, gfx.tint(k), 0.9);
        }
        for (z, exit) in all.iter().zip(exit).filter(|z| on(z.0)) {
            let ((xx, y), r) = (at(z), 5.0 * s);
            let (k, d) = match (z.side, exit) { (Side::Buy, false) => ("fill_buy", 1.0), (Side::Buy, true) => ("fill_buy_exit", 1.0), (_, false) => ("fill_sell", -1.0), _ => ("fill_sell_exit", -1.0) };
            c.poly(&[(xx, y), (xx - r, y + d * r * 1.7), (xx + r, y + d * r * 1.7)], gfx.tint(k), 1.0);
            let text = z.qty.to_string();
            let (tx, ty) = (xx as i32 - c.text_w(&text, f) / 2, (y + d * r * 1.9) as i32 - if d < 0.0 { f.px } else { 0 });
            c.text(tx, ty, &text, f, gfx.tint("fill_text"));
        }
    }
    if ch.set.show_orders && !ch.is_tpo() {
        for o in x.trade.working(&sym).filter(|o| x.trade.shows(&o.client_tag, ch.key, ch.set.own_orders)) {
            let Some(p) = crate::trade::price(o) else { continue };
            let p = match &ch.view.drag { Drag::Order { tag, px } if *tag == o.client_tag => *px, _ => p };
            let y = g.y(p as f64 * t);
            let (k, base) = order_key(x.trade, o);
            let (w, l) = gfx.stroke(base, 1.3, 1);
            let (q, (w, l)) = (gfx.tint(k), gfx.stroke(k, w, l));
            if q == NONE { continue; }
            c.styled(g.r.x as f32, y, g.r.r() as f32, y, w * s, l, q, 0.95);
            let text = format!("{} {} {}", if o.req.side == Side::Buy { "Buy" } else { "Sell" }, x.trade.kind(o), o.req.qty - o.filled);
            let (mut tx, mut cross) = tag_at(c, ch, g, &text, f, s);
            let by = aside(&tags, g, tx, y as i32, cross - tx + c.text_w("\u{2715}", f) + 12, f.px + 6);
            (tx, cross) = (tx - by, cross - by);
            order_tag(c, ch, tx, y as i32, &text, f, gfx, q);
            chip(c, cross, y as i32 - f.px / 2 - 2, "\u{2715}", f, gfx.tint("order_text"), q);
            let ty = y as i32 - f.px / 2 - 2;
            tags.push((o.client_tag.clone(), rect(tx, ty, cross + c.text_w("\u{2715}", f) + 8 - tx, f.px + 6)));
        }
        let mut groups = std::collections::BTreeMap::<u32, Vec<Rect>>::new();
        for (tag, r) in &tags { let n = x.trade.group_of(tag); if n > 0 { groups.entry(n).or_default().push(*r); } }
        for v in groups.values().filter(|v| v.len() > 1) {
            let mid = |r: &Rect| r.y as f32 + r.h as f32 / 2.0;
            let (a, b) = v.iter().map(mid).fold((f32::MAX, f32::MIN), |m, y| (m.0.min(y), m.1.max(y)));
            let (xx, (w, l)) = (v.iter().map(|r| r.x).min().unwrap() as f32 - 3.0 * s, gfx.stroke("order_link", 1.0, 0));
            c.styled(xx, a, xx, b, w * s, l, gfx.tint("order_link"), 1.0);
        }
        if let Some(p) = x.trade.position(&sym).filter(|p| p.net_qty != 0) {
            let p = &x.trade.valued(p, ch.set.average);
            let y = g.y(p.avg_px * t);
            let k = if p.open_pnl >= 0.0 { "pos_up" } else { "pos_down" };
            let (q, (w, l)) = (gfx.tint(k), gfx.stroke(k, 1.2, 2));
            c.styled(g.r.x as f32, y, g.r.r() as f32, y, w * s, l, q, 1.0);
            let text = format!("{}@{}  P/L {}", p.net_qty, show(p.avg_px * t, ch.set.format), x.trade.pl_text(p, ch.set.pl_format, t, ch.set.tick_value));
            let (tx, wide) = (tag_at(c, ch, g, &text, f, s).0, c.text_w(&text, f) + 12);
            order_tag(c, ch, tx - aside(&tags, g, tx, y as i32, wide, f.px + 6), y as i32, &text, f, gfx, q);
        }
    }
    tags
}
fn mode_box(c: &mut Canvas, x: &Ctx, r: Rect, gfx: &Gfx, f: Font, s: f32) {
    let text = if x.set.locked { "Trade Mode: Locked" } else if x.trade.replay { "Trade Mode: Sim (Replay)" } else { "Trade Mode: Sim" };
    let (w, y) = (c.text_w(text, f) + 12, r.y + (4.0 * s) as i32);
    chip(c, r.r() - w - 2, y, text, f, gfx.tint("order_text"), gfx.tint("mode_box_sim"));
    if x.set.trade_account { let t = x.trade.name(); let (tx, ty) = (r.r() - c.text_w(&t, f) - 10, y + c.text_h(f) + 4); c.text(tx, ty, &t, f, gfx.tint("text")); }
}
fn aside(tags: &[(String, Rect)], g: &Geo, x: i32, y: i32, wide: i32, h: i32) -> i32 {
    let mut by = 0;
    while tags.iter().any(|(_, r)| (r.y - (y - h / 2)).abs() < h && r.x < x - by + wide && x - by < r.r()) && x - by - wide > g.r.x { by += wide; }
    by
}
fn tag_at(c: &mut Canvas, ch: &Chart, g: &Geo, text: &str, f: Font, s: f32) -> (i32, i32) {
    let (w, x) = (c.text_w(text, f) + 8, c.text_w("\u{2715}", f) + 8);
    let free = (g.r.w - w - x - (12.0 * s) as i32).max(0);
    let left = if ch.set.order_right { 100.0 } else { ch.set.order_left.clamp(0.0, 100.0) };
    let at = g.r.x + (free as f64 * left / 100.0) as i32 + (6.0 * s) as i32;
    (at, if ch.set.order_cross { g.r.r() - x - 2 } else { at + w + 2 })
}
fn order_tag(c: &mut Canvas, ch: &Chart, x: i32, y: i32, text: &str, f: Font, gfx: &Gfx, q: Rgb) {
    let ty = y - f.px / 2 - 2;
    if ch.set.order_clear { c.text(x + 4, ty - f.px / 2 - 2, text, f, q); } else { chip(c, x, ty, text, f, gfx.tint("order_text"), q); }
}
impl Chart {
    pub fn pan(&self) -> f32 {
        if self.is_tpo() { self.look.shift } else { self.look.pos() }
    }
    pub fn trade_symbol(&self) -> String {
        if self.set.trade_symbol.is_empty() { self.set.symbol.clone() } else { self.set.trade_symbol.clone() }
    }
}

#[allow(clippy::too_many_arguments)]
fn last_price(c: &mut Canvas, ch: &Chart, x: &Ctx, g: &Geo, lay: &Layout, gfx: &Gfx, f: Font, s: f32) {
    let last = if ch.replay.is_some() { None } else { x.hub.and_then(|h| h.last.as_ref()).map(|l| l.px as f64 * ch.set.price_mult) }.or(ch.s.bars.last().map(|b| b.c as f64));
    let Some(p) = last else { return };
    let y = g.y(p * ch.set.tick) as i32;
    if y < g.r.y || y > g.r.b() || lay.scale.w == 0 { return; }
    let up = ch.s.bars.last().is_none_or(|b| b.c >= b.o);
    let q = gfx.tint(if up { "last_up" } else { "last_down" });
    rule(c, gfx, "last_line", gfx.tint_or("last_line", q), (lay.plot.x, y), lay.plot.w, false, ((3.0 * s) as i32, (4.0 * s) as i32), 0.5, s);
    let h = c.text_h(f) + (4.0 * s) as i32;
    let z = rect(lay.scale.x, y - h / 2, lay.scale.w - 1, h);
    c.round(z, (3.0 * s) as i32, Some(q), Some(gfx.tint("last_edge")));
    c.text_in(rect(z.x + (6.0 * s) as i32, z.y, z.w - 8, z.h), &tail(show(p * ch.set.tick, ch.set.format), ch), f, gfx.tint("last_text"), Align::Left);
}

fn dom_slots(cols: &[(u8, f64)], columns: bool, trade: bool, w: i32) -> Vec<(u8, i32, i32)> {
    if !trade { return vec![(1, 0, w), (2, 0, w)]; }
    let v: Vec<(u8, f64)> = if columns { cols.to_vec() } else { vec![(1, 100.0), (2, 100.0), (4, 100.0)] };
    let all = v.iter().map(|c| c.1.max(1.0)).sum::<f64>().max(1.0);
    let mut x = 0.0;
    v.iter().enumerate().map(|(i, c)| { let a = x as i32; x += c.1.max(1.0) / all * w as f64; (c.0, a, if i + 1 == v.len() { w - a } else { x as i32 - a }) }).collect()
}

fn recent(v: &std::collections::VecDeque<crate::data::Tns>, from: i64, join: i64) -> (std::collections::BTreeMap<i64, [i64; 2]>, Option<(usize, i64, bool)>) {
    let (mut out, mut here, mut last) = (std::collections::BTreeMap::<i64, [i64; 2]>::new(), [None; 2], None::<(usize, i64, bool)>);
    for z in v.range(v.iter().rposition(|z| z.ts < from).map_or(0, |k| k + 1)..) {
        let (k, p) = (!z.sell as usize, z.px.div_euclid(join) * join);
        let q = &mut out.entry(p).or_default()[k];
        if here[k] != Some(p) { *q = 0; }
        *q += z.qty as i64;
        (here[k], last) = (Some(p), Some((k, p, last.is_some_and(|l| (l.0, l.1) == (k, p)))));
    }
    (out, last)
}

fn px5(s: f32) -> i32 { (5.0 * s) as i32 }
#[allow(clippy::too_many_arguments)]
fn dom(c: &mut Canvas, ch: &Chart, x: &Ctx, g: &Geo, lay: &Layout, gfx: &Gfx, f: Font, s: f32) {
    let r = lay.dom;
    c.fill(r, gfx.tint("dom_back"));
    c.vline(r.x, r.y, r.b(), gfx.border);
    let Some(h) = x.quote else { return };
    let (t, own) = (ch.set.tick * x.ratio, ch.set.tick);
    let join = ch.set.dom_join.max(1.0) as i64;
    let mid = |p: i64| (p.div_euclid(join) * join) as f64 + (join - 1) as f64 / 2.0;
    let row = g.span(t * join as f64);
    let hh = row.max(1.0);
    let txt = row >= f.px as f32 * 0.9;
    let trade = ch.set.trade_dom;
    let amount = |q: u64| if ch.set.dom_large { bigv(q as f64) } else { vol(q as f64) };
    let columns = trade && ch.set.dom_columns;
    let slots = dom_slots(&ch.set.dom_cols, columns, trade, r.w);
    let at = |kind: u8| slots.iter().find(|z| z.0 == kind).map_or((0, 0), |z| (z.1, z.2));
    let cell = |k: u8, y: f32| { let (x0, w) = at(k); rect(r.x + 1 + x0, (y - hh / 2.0) as i32, (w - 2).max(1), (hh as i32 - 1).max(1)) };
    let (bid_at, ask_at) = (1, 2);
    let most = if ch.set.max_levels > 0.0 { ch.set.max_levels as usize } else { usize::MAX };
    let old = c.clip(rect(r.x, g.r.y, r.w, g.r.h));
    for z in slots.iter().skip(1) { rule(c, gfx, "dom_lines", gfx.tint("dom_lines"), (r.x + z.1, r.y), r.h, true, (1, 0), 1.0, s); }
    let sum = |i: &mut dyn Iterator<Item = (&i64, &u32)>| { let mut v: Vec<(i64, u64)> = vec![]; for (p, q) in i { match v.last_mut() { Some(l) if l.0.div_euclid(join) == p.div_euclid(join) => l.1 += *q as u64, _ => v.push((*p, *q as u64)) } } v.truncate(most); v };
    let (bids, asks) = (sum(&mut h.bids.iter().rev()), sum(&mut h.asks.iter()));
    let top = |v: &[(i64, u64)]| v.iter().map(|x| x.1).max().unwrap_or(0);
    let (tb, ta) = (top(&bids), top(&asks));
    let max = tb.max(ta).max(1) as f32;
    let bars = if trade { ["dom_bid", "dom_ask"] } else { ["graph_bid", "graph_ask"] }.map(|k| gfx.tint(k));
    for (v, col, k, best, text) in [(&bids, bars[0], bid_at, tb, gfx.tint("dom_bid_text")), (&asks, bars[1], ask_at, ta, gfx.tint("dom_ask_text"))] {
        if at(k).1 == 0 { continue; }
        for (p, q) in v {
            let y = g.y(mid(*p) * t);
            if y < g.r.y as f32 || y > g.r.b() as f32 { continue; }
            let z = cell(k, y);
            let largest = if ch.set.dom_single { *q as f32 == max } else { *q == best };
            c.fill_a(rect(z.x, z.y, (*q as f32 / max * z.w as f32) as i32, z.h), col, 0.45);
            if txt && (ch.set.dom_numbers || trade) && (largest || !(ch.set.dom_most || ch.set.dom_single)) { c.text_in(rect(z.x + 3, z.y, z.w - 6, z.h + 1), &amount(*q), f, text, if trade { Align::Right } else { Align::Left }); }
        }
    }
    if columns {
        let mut v = std::collections::BTreeMap::<i64, [i64; 2]>::new();
        for z in h.tns.iter().filter(|z| z.ts >= h.counted) { v.entry(z.px.div_euclid(join) * join).or_default()[!z.sell as usize] += z.qty as i64; }
        for (k, p, q) in [(5, bids.first(), "dom_recent_bid_best"), (6, asks.first(), "dom_recent_ask_best")] {
            if let Some(p) = p.filter(|_| at(k).1 > 0) { c.fill(cell(k, g.y(mid(p.0) * t)), gfx.tint(q)); }
        }
        let mut show = |v: &std::collections::BTreeMap<i64, [i64; 2]>, kinds: [u8; 2], look: &dyn Fn(usize, i64, i64) -> [&'static str; 2]| {
            let top = v.values().flatten().map(|q| q.abs()).max().unwrap_or(1).max(1) as f32;
            for (p, q) in v {
                let y = g.y(mid(*p) * t);
                if y < g.r.y as f32 || y > g.r.b() as f32 { continue; }
                for k in 0..2 {
                    if q[k] == 0 || at(kinds[k]).1 == 0 { continue; }
                    let (z, [col, text]) = (cell(kinds[k], y), look(k, *p, q[k]));
                    let part = if col.ends_with("_back") { 1.0 } else { q[k].abs() as f32 / top };
                    c.fill_a(rect(z.x, z.y, (part * z.w as f32) as i32, z.h), gfx.tint(col), 0.4);
                    if txt { c.text_in(rect(z.x + 3, z.y, z.w - 6, z.h + 1), &format!("{}{}", if q[k] < 0 { "-" } else { "" }, amount(q[k].unsigned_abs())), f, gfx.tint(text), Align::Right); }
                }
            }
        };
        let minus = |v: &std::collections::BTreeMap<i64, [i64; 2]>| v.iter().map(|(p, q)| (*p, [q[1] - q[0], 0])).collect::<std::collections::BTreeMap<_, _>>();
        let side = |_: usize, _: i64, q: i64| if q < 0 { ["dom_bid_bar", "dom_bid_vol"] } else { ["dom_ask_bar", "dom_ask_vol"] };
        show(&minus(&v), [9, 255], &side);
        show(&v, [0, 3], &|k, _, _| [["dom_bid_bar", "dom_bid_vol"], ["dom_ask_bar", "dom_ask_vol"]][k]);
        if at(5).1 + at(6).1 + at(10).1 > 0 {
            let from = if ch.set.dom_recent > 0.0 { h.fresh.max(h.clock() - (ch.set.dom_recent * 1e9) as i64) } else { h.fresh };
            let (v, last) = recent(&h.tns, from, join);
            show(&minus(&v), [10, 255], &side);
            show(&v, [5, 6], &|k, p, _| if let Some((_, _, same)) = last.filter(|l| (l.0, l.1) == (k, p)) { [[["dom_recent_bid_back", "dom_recent_bid_last"], ["dom_recent_ask_back", "dom_recent_ask_last"]], [["dom_recent_bid_same_back", "dom_recent_bid_same"], ["dom_recent_ask_same_back", "dom_recent_ask_same"]]][same as usize][k] } else { [["dom_recent_bid_bar", "dom_recent_bid"], ["dom_recent_ask_bar", "dom_recent_ask"]][k] });
        }
        if at(7).1 + at(8).1 > 0 {
            let mut v = std::collections::BTreeMap::<i64, [i64; 2]>::new();
            let ends = [bids.last().map(|b| b.0), asks.last().map(|a| a.0)];
            for (p, q) in h.bids.iter().filter(|x| ends[0].is_some_and(|e| x.0.div_euclid(join) >= e.div_euclid(join))) { v.entry(p.div_euclid(join) * join).or_default()[0] += h.pulled(false, *p, *q); }
            for (p, q) in h.asks.iter().filter(|x| ends[1].is_some_and(|e| x.0.div_euclid(join) <= e.div_euclid(join))) { v.entry(p.div_euclid(join) * join).or_default()[1] += h.pulled(true, *p, *q); }
            show(&v, [7, 8], &|k, _, q| [[["dom_pull_bid_bar", "dom_pull_bid"], ["dom_pull_bid_bar", "dom_pull_bid_neg"]], [["dom_pull_ask_bar", "dom_pull_ask"], ["dom_pull_ask_bar", "dom_pull_ask_neg"]]][k][(q < 0) as usize]);
        }
    }
    if trade {
        let mut across = |v: f64, key: &str| { let y = g.y(v) as i32; if y >= g.r.y && y <= g.r.b() { rule(c, gfx, key, gfx.tint(key), (r.x, y), r.w, false, (1, 0), 1.0, s); } };
        let day = ch.s.day.last().map_or(0, |d| ch.s.day.partition_point(|x| x < d));
        let (hi, lo) = ch.s.bars[day..].iter().fold((f64::MIN, f64::MAX), |m, b| (m.0.max(b.h as f64 * own), m.1.min(b.l as f64 * own)));
        let (hi, lo) = if ch.set.kind != 0 && hi >= lo && !(h.seeded && h.day.4 > 0) { (hi, lo) } else if h.day.4 > 0 { (h.day.2 as f64 * t, h.day.3 as f64 * t) } else { (f64::NAN, f64::NAN) };
        across(hi, "dom_high");
        across(lo, "dom_low");
        if ch.look.range == 2 && ch.look.follow == 4 { let m = (ch.look.top + ch.look.bottom) / 2.0; for d in [-1.0, 1.0] { across(m + d * ch.set.recenter * own, "dom_center"); } }
        let sym = ch.trade_symbol();
        for o in x.trade.working(&sym).filter(|o| at(4).1 > 0 && x.trade.shows(&o.client_tag, ch.key, ch.set.own_orders)) { if let Some(p) = crate::trade::price(o) { let y = g.y(p as f64 * own) as i32; let (q, text) = if o.req.side == Side::Buy { ("dom_buy", "dom_buy_text") } else { ("dom_sell", "dom_sell_text") }; chip(c, r.x + at(4).0 + (3.0 * s) as i32, y - f.px / 2 - 1, &format!("{} {}", if o.req.side == Side::Buy { "B" } else { "S" }, o.req.qty - o.filled), f, gfx.tint(text), gfx.tint(q)); } }
        if let Some((_, my)) = ch.view.at.filter(|p| r.has(p.0, p.1)) { let y = g.y((g.val(my as f32) / own).round() * own) as i32; c.fill_a(rect(r.x, y - hh as i32 / 2, r.w, hh as i32), gfx.tint("order_new"), 0.12); }
    }
    let near = if ch.set.depth_calc > 0.0 { ch.set.depth_calc as usize } else { usize::MAX };
    let (b, a) = (bids.iter().take(near).map(|x| x.1).sum::<u64>(), asks.iter().take(near).map(|x| x.1).sum::<u64>());
    let part = |q: u64| q as f64 * 100.0 / (a + b).max(1) as f64;
    let mut lines: Vec<(String, Rgb)> = vec![];
    if ch.set.dom_totals { lines.extend([(format!("Ask {}  {:.0}%", amount(a), part(a)), gfx.tint("dom_ask_sum")), (format!("Bid {}  {:.0}%", amount(b), part(b)), gfx.tint("dom_bid_sum"))]); }
    if let (Some(q), Some(p)) = (h.bid(), h.ask()) {
        if ch.set.dom_prices { lines.extend([(format!("A {}", show(p.0 as f64 * t, ch.set.format)), gfx.ask), (format!("B {}", show(q.0 as f64 * t, ch.set.format)), gfx.bid)]); }
        if ch.set.dom_spread { lines.push((format!("Spread {}", show((p.0 - q.0) as f64 * t, ch.set.format)), gfx.tint("dom_spread"))); }
    }
    let lh = f.px + 4;
    for (k, (text, col)) in lines.iter().rev().enumerate() {
        let q = rect(r.x + 1, g.r.b() - (k as i32 + 1) * lh, r.w - 2, lh);
        c.fill_a(q, gfx.background, 0.8);
        c.text_in(rect(q.x + 3, q.y, q.w - 6, q.h), text, f, *col, Align::Left);
    }
    c.set_clip(old);
}

fn header(c: &mut Canvas, ch: &Chart, x: &Ctx, r: Rect, line: i32, g: &Gfx, f: Font, s: f32) -> i32 {
    let on = |k: usize| if ch.set.trade_dom { &x.set.header_dom } else { &x.set.header }.get(k).copied().unwrap_or(true);
    let old = c.clip(r);
    let mut y = r.y + (2.0 * s) as i32;
    let mut px = r.x + (6.0 * s) as i32;
    if on(0) { px += c.text(px, y + 1, &ch.title(), Font { face: if g.fonts.header.face > 0 { f.face } else { "Segoe UI Semibold" }, px: f.px, weight: 600 }, g.tint("head_name")) + 10; }
    let n = ch.s.len();
    let i = ch.view.at.filter(|p| ch.view.cross && ch.lay.plot.has(p.0, p.1) && !ch.is_tpo()).and_then(|p| Some(ch.lay.geos.first()?.1.bar(p.0 as f32).round() as i64)).unwrap_or(ch.lay.end as i64 - 1).min(n as i64 - 1).max(0) as usize;
    if n > 0 {
        let (b, t, fm) = (&ch.s.bars[i.min(n - 1)], ch.set.tick, ch.set.format);
        let p = |v: i64| show(v as f64 * t, fm);
        let mut put = |c: &mut Canvas, k: usize, t: String, col: Option<Rgb>| if on(k) {
            if ch.set.wrap_header && px > r.x + line && px + c.text_w(&t, f) + 8 > lay_right(ch, r) { (px, y) = (r.x + (6.0 * s) as i32, y + line); }
            if let (true, None, Some((name, _))) = (g.shape.underline, col, t.split_once(' ').filter(|p| p.0.chars().all(char::is_alphabetic))) { let (w, h) = (c.text_w(name, f), c.text_h(f)); c.hline(px, px + w, y + h, g.tint("head_text")); }
            px += match col { Some(q) => chip(c, px, y, &t, f, g.background, q) - 6, None => c.text(px, y + 1, &t, f, g.tint("head_text")) } + 9;
        };
        put(c, 1, p(b.c), Some(g.tint(if b.c >= b.o { "head_up" } else { "head_down" })));
        put(c, 2, format!("T {}", b.trades), None);
        let chg = if i > 0 { b.c - ch.s.bars[i - 1].c } else { 0 };
        let net = |d: i64| Some(g.tint(if d >= 0 { "net_up" } else { "net_down" }));
        put(c, 3, format!("Chg {}", p(chg)), net(chg));
        let day = ch.s.day[i];
        let k = ch.s.day.partition_point(|d| *d < day);
        if k > 0 { let d = b.c - ch.s.bars[k - 1].c; put(c, 4, format!("DChg {}", p(d)), net(d)); }
        put(c, 5, date_time(ch.s.local(i)), None);
        for (k, l, v) in [(6, "H", b.h), (7, "L", b.l), (8, "O", b.o)] { put(c, k, format!("{l} {}", p(v)), None); }
        put(c, 9, format!("V {}", vol(b.vol as f64)), None);
        if let Some(h) = x.quote {
            let p = |v: i64| show(v as f64 * t * x.ratio, fm);
            if let (Some(bb), Some(a)) = (h.bid(), h.ask()) { put(c, 10, format!("B {}", p(bb.0)), None); put(c, 11, format!("A {}", p(a.0)), None); put(c, 12, format!("{}x{}", vol(bb.1 as f64), vol(a.1 as f64)), None); }
        }
        let l = &ch.s.bars[n - 1];
        let rem = match ch.s.period {
            af_chart::Period::Secs(x) if x < 86_400 => { let r = (l.ts + x * 1_000_000_000 - crate::data::now()) / 1_000_000_000; if r >= 0 { format!("TR {}m {:02}s", r / 60, r % 60) } else { String::new() } }
            af_chart::Period::Volume(x) => format!("VR {}", vol(x.saturating_sub(l.vol) as f64)),
            af_chart::Period::Trades(x) => format!("NR {}", x.saturating_sub(l.trades)),
            af_chart::Period::Range(x, _) => format!("RR {}", x - (l.h - l.l)),
            _ => String::new(),
        };
        if !rem.is_empty() { put(c, 13, rem, None); }
        put(c, 14, format!("BV {} AV {}", vol(b.bid_vol as f64), vol(b.ask_vol as f64)), None);
        let dv: u64 = ch.s.bars[k..].iter().zip(&ch.s.day[k..]).take_while(|z| *z.1 == day).map(|z| z.0.vol).sum();
        put(c, 15, format!("DV {}", bigv(dv as f64)), None);
    }
    c.set_clip(old);
    (y - r.y) / line + 1
}
fn lay_right(ch: &Chart, r: Rect) -> i32 {
    if ch.lay.plot.w > 0 { ch.lay.plot.r().min(r.r()) } else { r.r() }
}

fn name_row(c: &mut Canvas, ch: &Chart, st: &Study, end: usize, mut x: i32, y: i32, f: Font, q: Rgb, inputs: bool) -> i32 {
    let mut n = st.name();
    if inputs && st.set.show_inputs &&!st.def.inputs.is_empty() { n += &format!(" ({})", st.def.inputs.iter().enumerate().take(12).map(|(k, _)| crate::grid::in_text(st, k)).collect::<Vec<_>>().join(", ")); }
    if let Some(e) = st.failed() { n += &format!(" stopped: {e}"); }
    x += c.text(x, y, &n, f, if st.set.hide { THEME.faint } else { q }) + 8;
    if st.set.show_values && !st.set.hide {
        for (k, sb) in st.set.subs.iter().take(st.def.subs.len()).enumerate().filter(|(_, b)| b.in_line && !matches!(b.style, 5 | VISIBLE)) {
            let v = st.arr(k);
            let Some(v) = v.get(end.min(v.len()).wrapping_sub(1)).filter(|v| v.is_finite()) else { continue };
            x += c.text(x, y, &show(*v, fmt(ch, st)), f, crate::model::letters(sb.color)) + 8;
        }
    }
    x
}
fn region_lines(c: &mut Canvas, ch: &Chart, lay: &Layout, f: Font, q: Rgb, inputs: bool) -> Vec<(usize, Rect)> {
    let mut v = vec![];
    if ch.set.hide_studies { return v; }
    for (no, g) in &lay.geos {
        let line = ch.set.data_line.get(ch.reg(*no) - 1).copied().unwrap_or(0);
        if line == 1 { continue; }
        let h = f.px + (5.0 * g.s) as i32;
        let mut y = if *no == 1 || line == 2 { g.r.y } else { g.r.y - f.px - 4 };
        for (k, st) in ch.studies.iter().enumerate().filter(|(_, s)| ch.reg(s.set.region) == *no && s.set.show_name) {
            if y + h > g.r.b() { break; }
            let e = name_row(c, ch, st, g.end, g.r.x + 6, y + 1, f, q, inputs);
            v.push((k, rect(g.r.x + 1, y, e - g.r.x + 3 * h, h)));
            y += h;
        }
    }
    v
}

pub fn overlay(c: &mut Canvas, ch: &Chart, x: &Ctx, s: f32) {
    let l = &ch.lay;
    let gfx = x.set.gfx_of(&ch.set);
    let f = gfx.fonts.scale.on(num(11.0, s), s);
    let (box_c, text_c) = (gfx.tint("cross_box"), gfx.tint("cross_text"));
    let t = THEME;
    if let (Some((mx, my)), Some((no, g))) = (ch.view.at, ch.view.at.and_then(|p| l.region(p.1))) {
        if l.plot.has(mx, my) || l.dom.has(mx, my) {
            let v = g.val(my as f32);
            let v = if *no == 1 { (v / ch.set.tick).round() * ch.set.tick } else { v };
            if let Some(q) = ch.heat.as_ref().filter(|_| *no == 1 && l.plot.has(mx, my)).and_then(|h| h.size(mx - g.r.x, (g.val(my as f32) / ch.set.tick + 0.5).floor())).filter(|q| *q > 0.0) { let d = (14.0 * s) as i32; chip(c, mx + d, my + d, &bigv(q as f64), f, t.text, t.raised); }
            if ch.view.cross {
                let q = gfx.tint("cross");
                rule(c, &gfx, "cross", q, (l.plot.x, my), l.plot.w, false, (4, 3), 0.7, s);
                rule(c, &gfx, "cross", q, (mx, l.plot.y), l.plot.h, true, (4, 3), 0.7, s);
            }
            if l.scale.w > 0 { let h = f.px + 6; let q = rect(l.scale.x, my - h / 2, l.scale.w - 1, h); c.round(q, 3, Some(box_c), Some(gfx.tint("cross_edge"))); c.text_in(rect(q.x + (6.0 * s) as i32, q.y, q.w, q.h), &show(v, if *no == 1 { ch.set.format } else { 13 }), f, text_c, Align::Left); }
            if l.time.h > 0 && ch.view.cross && !ch.is_tpo() && !ch.s.is_empty() {
                let i = g.bar(mx as f32).round().clamp(0.0, ch.s.len() as f64 - 1.0) as usize;
                let w = date_time(ch.s.local(i));
                let tw = c.text_w(&w, f);
                chip(c, (mx - tw / 2).clamp(l.plot.x, (l.plot.r() - tw - 8).max(l.plot.x)), l.time.y + 1, &w, f, text_c, box_c);
            }
        }
    }
    if let Some((k, r, on)) = ch.view.at.filter(|_| ch.view.drag == Drag::None).and_then(|p| l.name(p.0, p.1)).filter(|n| n.0 < ch.studies.len()) {
        let st = &ch.studies[k];
        c.round(r, (3.0 * s) as i32, Some(t.raised), Some(t.line));
        name_row(c, ch, st, l.end, r.x + 5, r.y + 1, Font { face: "Segoe UI", px: (10.0 * s) as i32, weight: 400 }, gfx.tint("names"), !x.set.hide_inputs);
        let mut q = r;
        for (b, icon) in [(2, "\u{E711}"), (1, "\u{E713}"), (0, if st.set.hide { "\u{ED1A}" } else { "\u{E890}" })] {
            let z = q.right(r.h);
            if on == Some(b) { c.round(z.inset(1), (3.0 * s) as i32, Some(if b == 2 { t.down } else { t.hover }), None); }
            c.text_in(z, icon, Font { face: "Segoe MDL2 Assets", px: (10.0 * s) as i32, weight: 400 }, if on == Some(b) { 0xffffff } else { t.text }, Align::Center);
        }
    }
    if let (Some((ts, v)), Some((_, g))) = (ch.view.far, l.geos.first()) {
        let xx = g.x(ch.index_of(ts) as f32) as i32;
        let q = gfx.tint("cross_far");
        rule(c, &gfx, "cross_far", q, (xx, l.plot.y), l.plot.h, true, (2, 4), 0.8, s);
        rule(c, &gfx, "cross_far", q, (l.plot.x, g.y(v) as i32), l.plot.w, false, (2, 4), 0.8, s);
    }
    if let Drag::Zoom { x: zx, y: zy } = ch.view.drag { if let Some((mx, my)) = ch.view.at { let q = rect(zx.min(mx), zy.min(my), (mx - zx).abs(), (my - zy).abs()); c.fill_a(q, t.accent, 0.10); c.frame(q, t.accent); } }
    if !ch.view.pts.is_empty() {
        if let (Some(p), Some((_, g))) = (crate::tools::point(ch, ch.view.at, x.set.snap_new), l.geos.iter().find(|g| g.0 == ch.view.region)) {
            let mut d = Drawing { tool: x.tool.into(), region: ch.view.region, pts: ch.view.pts.clone(), style: crate::tools::style(x.set, x.tool), ..Default::default() };
            d.pts.push(p);
            let old = c.clip(g.r);
            crate::tools::draw(c, ch, g, l.cols.as_ref(), &d, true);
            c.set_clip(old);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::Library;

    #[test]
    fn constant_relationship_halves_the_range_when_bars_double() {
        let k = 8.0 * 20.0 / 400.0;
        assert_eq!((fixed_range(k, 400.0, 8.0), fixed_range(k, 400.0, 16.0)), (20.0, 10.0));
    }
    #[test]
    fn columns_of_boxes_have_a_box_for_every_step() {
        assert_eq!(xo_boxes(100.0, 101.0, 0.25), [100.0, 100.25, 100.5, 100.75, 101.0]);
        assert_eq!(xo_boxes(100.0, 100.0, 0.25), [100.0]);
        assert_eq!(xo_boxes(0.0, 1e9, 1.0).len(), 300);
    }
    #[test]
    fn recent_volume_starts_anew_when_the_price_comes_back() {
        let t = |ts: i64, px: i64, qty: u32, sell: bool| crate::data::Tns { ts, px, qty, sell, bid: 0, ask: 0, size: (0, 0), all: (0, 0) };
        let v = [t(1, 10, 9, true), t(2, 10, 1, true), t(3, 11, 2, false), t(4, 10, 3, true), t(5, 9, 4, true)].into();
        let (m, last) = recent(&v, 2, 1);
        assert_eq!((m[&10], m[&11], m[&9], last), ([4, 0], [0, 2], [4, 0], Some((0, 9, false))));
        assert_eq!(recent(&[t(1, 10, 9, true), t(2, 10, 1, true)].into(), 0, 1).1, Some((0, 10, true)));
        let v = [t(1, 10, 9, true), t(2, 9, 1, true), t(3, 10, 5, true)].into();
        assert_eq!(recent(&v, 0, 1).0[&10], [5, 0]);
        assert_eq!(recent(&v, 9, 1), (Default::default(), None));
    }
    #[test]
    fn dom_columns_follow_order_and_width() {
        let v = dom_slots(&[(4, 100.0), (1, 300.0)], true, true, 400);
        assert_eq!(v, vec![(4, 0, 100), (1, 100, 300)]);
        assert_eq!(dom_slots(&[], false, false, 90), vec![(1, 0, 90), (2, 0, 90)]);
    }

    pub fn picture(ch: &mut Chart, w: i32, h: i32, s: f32, mouse: Option<(i32, i32)>) -> Canvas {
        let (mut set, trade) = (Settings::default(), crate::trade::Trade::default());
        if let Ok(n) = std::env::var("AF_LOOK") { set.template = n; set.gfx = crate::look::built_in().iter().find(|t| t.name == set.template).unwrap().gfx.clone(); crate::look::start(&mut set); }
        let x = Ctx { set: &set, hub: None, levels: true, edited: None, mark: Some((0, 0, String::new())), bare: false, track: None, plan: vec![], quote: None, ratio: 1.0, trade: &trade, active: true, framed: false, tool: "", head: None, mist: None, others: vec![] };
        let mut c = Canvas::new(w, h);
        crate::model::set_unit(ch.set.vol_unit);
        paint(&mut c, ch, &x, s);
        ch.view.at = mouse;
        paint(&mut c, ch, &x, s);
        overlay(&mut c, ch, &x, s);
        crate::model::set_unit(1.0);
        c
    }
    fn chart() -> Chart {
        let (lib, mut notes) = Library::load(std::path::Path::new("none"));
        let f = ChartFile { num: 1, set: ChartSet { symbol: "ESH7-CME".into(), tick: 0.25, bar_set: "0-1-0".into(), kind: 1, ..Default::default() }, ..Default::default() };
        let mut c = Chart::new(1, f, &lib, &mut notes);
        c.studies = [crate::big::BIG, prof::ANCHOR].iter().zip(1..).map(|(id, n)| lib.fresh(id, n).unwrap()).collect();
        c.s = af_chart::Series::new(c.period(), c.opts(0));
        for i in 0..3000i64 { c.s.push(&af_core::Bar::tick(i * 10_000_000_000, 28_000 + (i as f64 * 0.01).sin() as i64 * 20 + i % 9, 1 + (i * i % 40) as u32, i % 3 == 0)); }
        c.loaded = true;
        c.calc(true, &Default::default(), None, None);
        c
    }

    #[test]
    fn a_line_takes_the_look_that_is_chosen_for_it() {
        let mut ch = chart();
        let plain = picture(&mut ch, 600, 300, 1.0, None).pixels().to_vec();
        ch.set.own_gfx = true;
        assert!(picture(&mut ch, 600, 300, 1.0, None).pixels() == &plain[..]);
        let q = ch.set.gfx.usual("grid_h");
        ch.set.gfx.pens.insert("grid_h".into(), Pen { color: Some(q), width: 1.0, line: 1 });
        assert!(picture(&mut ch, 600, 300, 1.0, None).pixels() == &plain[..]);
        ch.set.gfx.pens.insert("grid_h".into(), Pen { color: Some(0x123456), width: 3.0, line: 2 });
        assert!(picture(&mut ch, 600, 300, 1.0, None).pixels().iter().filter(|p| **p & 0xffffff == 0x123456).count() > 500);
    }
    #[test]
    fn bars_take_the_width_and_the_colours_that_are_chosen() {
        let mut ch = chart();
        (ch.look.spacing, ch.set.own_gfx) = (20.0, true);
        let count = |ch: &mut Chart, q: Rgb| picture(ch, 600, 300, 1.0, None).pixels().iter().filter(|p| **p & 0xffffff == q).count();
        let up = ch.set.gfx.up_fill;
        let usual = count(&mut ch, up);
        ch.set.gfx.shape.candle = 25.0;
        assert!(count(&mut ch, up) < usual);
        (ch.set.gfx.shape.candle, ch.set.gfx.down_fill) = (0.0, 0x123456);
        let body = count(&mut ch, 0x123456);
        ch.set.gfx.shape.wick_fill = true;
        assert!(count(&mut ch, 0x123456) > body);
        let s = crate::model::Shape { ohlc: 50.0, ..Default::default() };
        assert!((s.width(0, 0.72) - 0.5).abs() < 1e-6 && s.width(0, 0.36) < 0.26 && s.width(1, 0.4) == 0.4);
    }
    #[test]
    fn the_buttons_of_an_indicator_show_under_the_mouse() {
        let mut ch = chart();
        let mut plain = picture(&mut ch, 900, 400, 1.0, None);
        assert_eq!(ch.lay.names.iter().map(|n| n.0).collect::<Vec<_>>(), [0, 1]);
        let r = ch.lay.names[1].1;
        assert_eq!((ch.lay.name(r.x + 3, r.y + 3).map(|n| (n.0, n.2)), ch.lay.name(r.r(), r.y)), (Some((1, None)), None));
        for b in 0..3 { assert_eq!(ch.lay.name(r.r() - r.h * (3 - b) + 2, r.y + 2).unwrap().2, Some(b as usize)); }
        let mut on = picture(&mut ch, 900, 400, 1.0, Some((r.x + 5, r.y + 5)));
        let count = |a: &mut Canvas, b: &mut Canvas, r: Rect| { let (a, b) = (a.pixels().to_vec(), b.pixels()); (r.y..r.b()).flat_map(|y| (r.x..r.r()).map(move |x| (y * 900 + x) as usize)).filter(|i| a[*i] != b[*i]).count() };
        assert!(count(&mut plain, &mut on, r) > (r.w * r.h / 2) as usize);
        assert_eq!(count(&mut plain, &mut on, ch.lay.names[0].1), 0);
        ch.studies[1].set.hide = true;
        picture(&mut ch, 900, 400, 1.0, None);
        assert_eq!(ch.lay.names.len(), 2);
    }

    #[test]
    #[ignore = "only for looking at charts"]
    fn pictures_of_a_chartbook() {
        let v = |k: &str| std::env::var(k).unwrap();
        let dir = std::path::PathBuf::from(v("AF_DIR"));
        let (lib, mut notes) = Library::load(&dir);
        let at = std::env::var("AF_AT").ok().and_then(|t| { let (x, y) = t.split_once(',')?; Some((x.parse().ok()?, y.parse().ok()?)) });
        for f in crate::model::BookFile::load(std::path::Path::new(&v("AF_BOOK"))).unwrap().charts {
            let mut c = Chart::new(f.num, f, &lib, &mut notes);
            c.s = af_chart::Series::new(c.period(), c.opts(0));
            let t = af_core::store::TickFile::open_path(&af_core::store::intraday_path(&dir.join("Data"), &c.set.symbol)).unwrap();
            let end = t.last().unwrap_or(0);
            t.read(end - c.set.days as i64 * 86_400_000_000_000, i64::MAX, &mut |r| { c.s.push(r); }).unwrap();
            c.loaded = true;
            c.calc(true, &Default::default(), None, None);
            let [_, _, w, h] = c.rect;
            let mut p = picture(&mut c, w.max(300), h.max(200), 1.5, at);
            std::fs::write(std::path::Path::new(&v("AF_OUT")).join(format!("{}.png", c.num)), p.png()).unwrap();
            println!("{} {} bars, calculated in {:.1} ms, painted in {:.1} ms", c.title(), c.s.len(), c.calc_ms, c.paint_ms);
        }
        println!("{notes:?}");
    }
    #[test]
    fn rows_keep_their_height_far_away_from_zero() {
        let g = Geo { r: rect(0, 0, 1000, 1000), lo: 6500.0, hi: 6600.0, log: false, inv: false, first: 0, end: 10, x0: 0.0, sp: 10.0, s: 1.0, back: 0, clock: None };
        assert!((g.span(0.25) - 2.5).abs() < 1e-4);
        let l = Geo { log: true, ..g };
        assert!((l.span(0.25) - 2.5).abs() < 0.05);
        assert!((g.val(g.y(6543.25)) - 6543.25).abs() < 0.01 && (l.val(l.y(6543.25)) - 6543.25).abs() < 0.01);
    }
}
