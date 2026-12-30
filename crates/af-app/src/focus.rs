use crate::chart::Chart;
use crate::draw::{Ctx, Geo};
use crate::funcs::{self, columns};
use crate::model::{show, Gfx};
use crate::{dlg::Dlg, sys, App, Mode, THEME};
use af_ui::gfx::lerp;
use af_ui::sys::Mods;
use af_ui::{rect, Align, Canvas, Font, Hwnd, Rect, Rgb, Ui};

pub const TOP: i32 = 66;
pub const ROW: i32 = 44;
const SPACE: u16 = 0x20;
const TAB: u16 = 0x09;
const PAGES: [&str; 9] = ["HOME", "CALENDAR", "NEWS", "WORLD", "RATES", "COT", "ENERGY", "METALS", "MOVERS"];
const TAP: i64 = 300_000_000;

#[derive(Default)]
pub struct Stage {
    pub edges: bool,
    pub peek: bool,
    held: Option<(u16, i64)>,
    pub study: Hwnd,
    pub term: Hwnd,
}

fn margins(w: i32, h: i32, s: f32, open: bool, settings: bool) -> [i32; 4] {
    let px = |v: i32| (v as f32 * s) as i32;
    if open { let side = px(250).min(w / 5); return [side, px(222).min(h / 4), side, px(246).min(h * 3 / 11)]; }
    [0, px(TOP), if settings { px(540).min(w / 2) } else { 0 }, px(ROW)]
}

impl App {
    pub fn focus(&self) -> bool { self.set.look == 2 }
    pub fn placed(&self) -> bool { self.focus() || self.watching() || self.on_axis() || self.on_matrix() || self.on_tracks() || self.on_journal() || self.on_wires() || self.on_atlas() }
    pub fn stage_margins(&self) -> [i32; 4] {
        if self.watching() { return self.watch_margins(); }
        if self.on_axis() { return self.axis_margins(); }
        if self.on_matrix() { return self.matrix_margins(); }
        if self.on_tracks() { return self.track_margins(); }
        if self.on_journal() { return self.journal_margins(); }
        if self.on_wires() { return self.wire_margins(); }
        if self.on_atlas() { return self.atlas_margins(); }
        let (w, h) = self.room();
        margins(w, h, sys::scale(self.main), self.stage.edges, self.stage.study != 0)
    }
    pub fn lay_docked(&mut self) {
        let x = self.bar_w(self.main);
        let beside = |r: Rect| rect(r.x + x, r.y, r.w, r.h);
        if !self.focus() && self.placed() {
            let [study, term] = if self.watching() { self.watch_docks() } else if self.on_axis() { self.axis_docks() } else if self.on_matrix() { self.matrix_docks() } else if self.on_tracks() { self.track_docks() } else if self.on_journal() { self.journal_docks() } else if self.on_wires() { self.wire_docks() } else { self.atlas_docks() };
            if self.stage.study != 0 { sys::set_rect(self.stage.study, beside(study)); if self.on_tracks() { sys::raise(self.stage.study); } }
            if self.stage.term != 0 { sys::set_rect(self.stage.term, beside(term)); sys::raise(self.stage.term); }
            return;
        }
        if !self.focus() || self.stage.edges { return; }
        let ((w, h), [_, top, right, low]) = (self.room(), self.stage_margins());
        if self.stage.study != 0 { sys::set_rect(self.stage.study, beside(rect(w - right, top, right, (h - top - low).max(10)))); }
        if self.stage.term != 0 { sys::set_rect(self.stage.term, beside(rect(0, 0, w, (h - low).max(10)))); sys::raise(self.stage.term); }
    }
    pub fn stands_inside(&self, d: &Dlg) -> bool {
        self.placed() && match d { Dlg::Study(_) => d.chart().and_then(|k| self.charts.get(&k)).is_some_and(|c| !c.detached), Dlg::Term(_) => true, _ => false }
    }
    pub fn dock_dlg(&mut self, d: Dlg) {
        let term = matches!(d, Dlg::Term(_));
        let old = if term { self.stage.term } else { self.stage.study };
        if old != 0 { self.save_dlg(old); sys::destroy(old); }
        let win = sys::create(sys::Kind::Child, "", rect(0, 0, 100, 100), self.main);
        self.dlgs.insert(win, (d, Default::default()));
        self.close_edges();
        if term { self.stage.term = win; } else { self.stage.study = win; }
        self.layout();
        sys::show(win, sys::Show::NoActivate);
        sys::raise(win);
        sys::focus(win);
        sys::redraw(win);
    }
    pub fn undock(&mut self, w: Hwnd) {
        let g = &mut self.stage;
        if g.study != w && g.term != w { return; }
        if g.study == w { g.study = 0; }
        if g.term == w { g.term = 0; if self.watch.page == 3 { self.watch.page = 0; } }
        self.layout();
        if let Some(c) = self.active().and_then(|k| self.charts.get(&k)) { sys::focus(c.win); }
    }
    pub fn leave_stage(&mut self) {
        let g = std::mem::take(&mut self.stage);
        if g.study != 0 { self.save_dlg(g.study); }
        for w in [g.study, g.term] { if w != 0 { sys::destroy(w); } }
    }
    pub fn close_edges(&mut self) {
        if !self.stage.edges && !self.stage.peek { return; }
        (self.stage.edges, self.stage.peek) = (false, false);
        self.show_docked(true);
        self.layout();
    }
    fn show_docked(&self, on: bool) {
        for w in [self.stage.study, self.stage.term] { if w != 0 { sys::show(w, if on { sys::Show::NoActivate } else { sys::Show::Hide }); } }
    }
    fn open_edges(&mut self, peek: bool) {
        (self.stage.edges, self.stage.peek) = (!peek, peek);
        self.show_docked(false);
        self.layout();
    }
    pub fn focus_key(&mut self, vk: u16, m: Mods) -> Option<bool> {
        if m != Mods::default() { return if m.shift && !m.ctrl && !m.alt && (0x25..=0x28).contains(&vk) { Some(false) } else { None }; }
        let open = self.stage.edges || self.stage.peek;
        match vk {
            SPACE | TAB => {
                if self.stage.held.is_some_and(|h| h.0 == vk) { return Some(true); }
                let same = if vk == TAB { self.stage.peek } else { self.stage.edges };
                self.stage.held = Some((vk, crate::data::now()));
                if same { self.close_edges(); self.stage.held = Some((vk, 0)); } else { self.open_edges(vk == TAB); }
                Some(true)
            }
            0x1b if open => { self.close_edges(); Some(true) }
            13 if self.tool.is_empty() => { if self.stage.peek { self.close_edges(); } else { self.open_edges(true); } Some(true) }
            0x41..=0x5a if self.stage.edges => Some(true),
            0x31..=0x39 | 0x61..=0x69 => { self.close_edges(); None }
            _ => None,
        }
    }
    pub fn key_up(&mut self, vk: u16) {
        let Some((_, since)) = self.stage.held.filter(|h| h.0 == vk) else { return };
        self.stage.held = None;
        if since > 0 && crate::data::now() - since > TAP { self.close_edges(); }
    }
    pub fn drop_keys(&mut self) { if self.stage.held.take().is_some() { self.close_edges(); } }

    pub fn term_pages(&self) -> Vec<String> {
        let mut v: Vec<String> = vec![];
        for n in self.set.term_fav.iter().map(String::as_str).chain(PAGES) { if !v.iter().any(|x| x == n) { v.push(n.into()); } }
        v.truncate(9);
        v
    }

    pub fn paint_focus(&mut self, c: &mut Canvas) {
        self.account(self.active());
        let mut mem = std::mem::take(&mut self.mem);
        let mut u = Ui::new(c, &mut mem, self.main);
        let mut a = u.c.bounds();
        u.fill(a, THEME.bg);
        let run = if self.stage.edges { self.paint_edges(&mut u) } else {
            let m = self.stage_margins();
            let top = a.top(m[1]);
            let up = self.paint_readout(&mut u, top);
            let low = a.bottom(m[3]);
            up.max(self.paint_row(&mut u, low))
        };
        u.finish();
        self.mem = mem;
        if run > 0 { if self.stage.edges || run >= 2_000_000 { self.close_edges(); } self.go_lead(run); }
    }
    fn paint_readout(&self, u: &mut Ui, mut r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (f, b, small) = (u.font(), u.bold(), u.small());
        let big = Font { face: "Bahnschrift", px: u.px(42), weight: 700 };
        u.c.hline(r.x, r.r(), r.b() - 1, t.line);
        r.right(u.px(12));
        let mut q = r.right(u.px(76));
        let (col, text) = self.link_state();
        u.c.text_in(q.top(u.px(32)), crate::audit::stamp().split(' ').nth(1).unwrap_or(""), b, t.text, Align::Right);
        u.c.text_in(q, if self.data.conn.is_some() { "Live" } else { "Offline" }, small, col, Align::Right);
        r.right(u.px(16));
        let pl = self.trade.today(&self.set) + 0.0;
        let result = format!("{pl:+.2}");
        let large = Font { px: u.px(27), ..big };
        let kind = if self.set.locked { "locked" } else if self.trade.replay { "SIM, replay" } else { "SIM" };
        let mut q = r.right(u.c.text_w(&result, large).max(u.px(120)));
        u.c.text_in(q.top(u.px(38)), &result, large, if pl > 0.0 { t.up } else if pl < 0.0 { t.down } else { t.dim }, Align::Right);
        u.c.text_in(rect(q.x, q.y - u.px(3), q.w, u.px(20)), &format!("today, {kind}"), small, t.dim, Align::Right);
        r.right(u.px(20));
        r.left(u.px(16));
        let Some(c) = self.active().and_then(|k| self.charts.get(&k)) else { u.c.text_in(r, "Press Space for every function", f, t.dim, Align::Left); return run; };
        let hub = self.data.hubs.get(&c.set.symbol).filter(|_| c.replay.is_none());
        let bar = c.s.bars.last();
        let (name, last) = (short(&c.set.symbol), bar.map_or(String::new(), |b| show(b.c as f64 * c.set.tick, c.set.format)));
        let up = bar.is_none_or(|b| b.c >= b.o);
        let q = r.left(u.c.text_w(&name, big) + u.px(12));
        u.c.text_in(q, &name, big, t.text, Align::Left);
        if u.clicked(q) { run = 33142; }
        let q = r.left(u.c.text_w(&last, big) + u.px(16));
        u.c.text_in(q, &last, big, if up { t.up } else { t.down }, Align::Left);
        let mut q = r.left(u.px(200).min(r.w));
        q.top(u.px(10));
        let z = q.top(u.px(23));
        let period = c.set.period().name();
        u.c.text_in(z, &period, b, if u.over(z) { t.accent } else { t.text }, Align::Left);
        if u.clicked(z) { run = 33560; }
        let day = hub.and_then(|h| { let (p, l) = (h.prev?, h.last.as_ref()?.px); (p != 0).then(|| (l - p) as f64 * 100.0 / p as f64) });
        let day = day.map_or(c.set.desc.clone(), |v| format!("{v:+.2}%  since the last close"));
        u.c.text_in(q.top(u.px(20)), &day, small, t.dim, Align::Left);
        let mut line = rect(r.x, r.y + u.px(37), r.w, u.px(22));
        if let Some(h) = hub {
            for (k, x) in h.tns.iter().rev().enumerate() {
                let s = format!("{} x {}", show(x.px as f64 * h.tick, c.set.format), x.qty);
                let f = if k == 0 { b } else { f };
                let w = u.c.text_w(&s, f) + u.px(16);
                if w > line.w || k > 11 { break; }
                let z = line.right(w);
                u.c.text_in(z, &s, f, if x.sell { t.down } else { t.up }, Align::Right);
            }
        }
        let mut line = rect(r.x, r.y + u.px(6), r.w, u.px(28));
        if self.books.len() < 2 { u.c.text_in(line, "Hold Space for every function", small, t.dim, Align::Right); if u.clicked(line) { run = funcs::EDGES; } return run; }
        for (i, b) in self.books.iter().enumerate().rev() {
            let w = u.c.text_w(&b.name, f) + u.px(22);
            if w > line.w { break; }
            let z = line.right(w);
            if i == self.cur || u.over(z) { u.c.round(z.inset(u.px(2)), u.px(5), Some(if i == self.cur { t.raised } else { t.hover }), None); }
            u.c.text_in(z, &b.name, f, if i == self.cur { t.text } else { t.dim }, Align::Center);
            if u.clicked(z) { run = 1_000_000 + i as u32; }
        }
        let _ = text;
        run
    }
    fn paint_row(&self, u: &mut Ui, mut r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (f, b, small) = (u.font(), u.bold(), u.small());
        u.fill(r, t.panel);
        u.c.hline(r.x, r.r(), r.y, t.line);
        if self.credit.0 && self.stage.term == 0 { let w = crate::dlg::logos(u, r.r(), r.y + u.px(14), u.px(16)); r.right(w + u.px(10)); }
        r.left(u.px(12));
        let term = self.stage.term != 0;
        let news = self.news();
        let (text, col) = if term { ("Back to the chart".to_string(), t.accent) } else if !self.tool.is_empty() { (format!("{}: click on the chart. Esc ends it.", self.tool), t.accent) } else if self.mode != Mode::Pointer { (format!("{:?} is on. Esc ends it.", self.mode), t.accent) } else if let Some(s) = news { (s.to_string(), t.text) } else if self.data.conn.is_none() { (self.link_state().1, t.dim) } else { ("Tab shows all, 1 to 9 goes".into(), t.dim) };
        let q = r.left((u.c.text_w(&text, f) + u.px(16)).clamp(u.px(184).min(r.w / 3), r.w / 2));
        u.c.text_in(q, &text, f, col, Align::Left);
        if u.clicked(q) { run = if term { funcs::NO_TERM } else if self.data.conn.is_none() { 32785 } else { funcs::PEEK }; }
        let cells: Vec<Cell> = if term {
            self.term_pages().into_iter().enumerate().map(|(i, name)| Cell { name, run: funcs::TERM + i as u32, ..Default::default() }).collect()
        } else {
            self.books.get(self.cur).map_or(vec![], |b| b.charts.iter().filter_map(|k| self.charts.get(k)).enumerate().filter(|(_, c)| !c.detached).map(|(i, c)| self.cell(i, c)).collect())
        };
        if cells.is_empty() { return run; }
        let on = self.active().map_or(0, |k| 2_000_000 + k);
        let w = (r.w / cells.len() as i32).clamp(u.px(104), u.px(210));
        let most = (r.w / w).max(1) as usize;
        let from = cells.iter().position(|c| c.run == on).unwrap_or(0) / most * most;
        for c in cells.iter().skip(from).take(most) {
            let q = r.left(w);
            if c.run == on { u.fill(rect(q.x, q.y + 1, q.w, q.h - 1), t.raised); u.fill(rect(q.x, q.y, q.w, u.px(2)), t.accent); } else if u.over(q) { u.fill(rect(q.x, q.y + 1, q.w, q.h - 1), t.hover); }
            u.c.vline(q.x, q.y + 1, q.b(), t.line);
            draw_cell(u, q, c, [b, small]);
            if u.clicked(q) { run = c.run; }
        }
        run
    }
    pub fn cell(&self, i: usize, c: &Chart) -> Cell {
        let n = c.s.bars.len();
        let line: Vec<i64> = c.s.bars[if n < 10 { n } else { n.saturating_sub(60) }..].iter().map(|b| b.c).collect();
        let hub = self.data.hubs.get(&c.set.symbol).filter(|_| c.replay.is_none());
        let part = hub.and_then(|h| { let (p, l) = (h.prev?, h.last.as_ref()?.px); (p != 0).then(|| (l - p) as f64 * 100.0 / p as f64) });
        let part = part.or_else(|| { let (a, b) = (*line.first()?, *line.last()?); (a != 0).then(|| (b - a) as f64 * 100.0 / a as f64) });
        Cell { n: i + 1, name: short(&c.set.symbol), note: c.set.period().name(), part, line, run: 2_000_000 + c.key }
    }
    fn paint_edges(&mut self, u: &mut Ui) -> u32 {
        let (t, (w, h)) = (u.t, (u.c.bounds().w, u.c.bounds().h));
        let [l, top, r, low] = self.stage_margins();
        u.fill(u.c.bounds(), t.panel);
        u.c.frame(rect(l - u.px(3), top - u.px(3), w - l - r + u.px(6), h - top - low + u.px(6)), t.accent);
        u.c.frame(rect(l - u.px(2), top - u.px(2), w - l - r + u.px(4), h - top - low + u.px(4)), t.accent);
        let pad = u.px(12);
        let mut right = rect(w - r + pad, pad / 2, r - 2 * pad, h - pad);
        let mut foot = right.bottom(u.px(64));
        let q = foot.top(u.px(30));
        u.fill(q, t.field);
        u.c.text_in(q.inset(u.px(6)), "Or type a name", u.font(), t.dim, Align::Left);
        let mut run = if u.clicked(q) { funcs::LINE } else { 0 };
        let b = u.bold();
        u.c.text_in(foot, "Esc or Space goes back", b, t.accent, Align::Left);
        for (k, (r, groups, wide)) in [(rect(pad, pad / 2, l - 2 * pad, h - pad), &[0usize][..], 200), (right, &[6][..], 200), (rect(l + pad, pad / 2, w - l - r - 2 * pad, top - pad), &[1, 2][..], 185), (rect(l + pad, h - low + pad / 2, w - l - r - 2 * pad, low - pad), &[3, 4, 5][..], 185)].into_iter().enumerate() {
            run = u.scope(40 + k as u64, |u| columns(u, self, r, groups, wide)).max(run);
        }
        run
    }
}

#[derive(Default)]
pub struct Cell {
    pub n: usize,
    pub name: String,
    pub note: String,
    pub part: Option<f64>,
    pub line: Vec<i64>,
    pub run: u32,
}
pub fn short(s: &str) -> String {
    let s = s.split(['.', '-', ':']).next().unwrap_or(s);
    let b = s.as_bytes();
    let n = b.iter().rev().take_while(|c| c.is_ascii_digit()).count();
    if (1..=2).contains(&n) && b.len() > n + 1 && b"FGHJKMNQUVXZ".contains(&b[b.len() - n - 1]) { s[..s.len() - n - 1].into() } else { s.into() }
}
pub fn draw_cell(u: &mut Ui, r: Rect, c: &Cell, [b, small]: [Font; 2]) {
    let t = u.t;
    let mut q = r;
    q.left(u.px(7));
    if c.n > 0 { let z = q.left(u.px(14)); u.c.text_in(z, &c.n.to_string(), small, t.faint, Align::Left); }
    if c.line.is_empty() && c.part.is_none() { u.c.text_in(q, &c.name, b, t.text, Align::Left); return; }
    let col = match c.part { Some(p) if p > 0.0 => t.up, Some(p) if p < 0.0 => t.down, _ => t.dim };
    let part = c.part.map_or(c.note.clone(), |p| format!("{p:+.2}%"));
    let w = u.c.text_w(&c.name, b).max(u.c.text_w(&part, small)) + u.px(8);
    let z = q.left(w.min(q.w));
    u.c.text_in(rect(z.x, z.y + u.px(4), z.w, z.h / 2 - u.px(2)), &c.name, b, t.text, Align::Left);
    u.c.text_in(rect(z.x, z.y + z.h / 2, z.w, z.h / 2 - u.px(3)), &part, small, col, Align::Left);
    q.right(u.px(8));
    trace(u.c, rect(q.x, q.y + u.px(9), q.w, q.h - u.px(18)), &c.line, col, u.s);
}
pub fn trace(c: &mut Canvas, r: Rect, v: &[i64], col: Rgb, s: f32) {
    let (Some(lo), Some(hi)) = (v.iter().min(), v.iter().max()) else { return };
    if r.w < 12 || v.len() < 2 { return; }
    let (d, at) = ((hi - lo).max(1) as f32, |i: usize| (r.x as f32 + i as f32 * r.w as f32 / (v.len() - 1) as f32));
    let y = |p: i64| r.b() as f32 - (p - lo) as f32 / d * r.h as f32;
    for i in 1..v.len() { c.line(at(i - 1), y(v[i - 1]), at(i), y(v[i]), 1.3 * s, col, 1.0); }
}

pub fn levels(c: &mut Canvas, ch: &Chart, x: &Ctx, g: &Geo, r: Rect, gfx: &Gfx, small: Font) {
    let old = c.clip(rect(r.x, g.r.y, r.w, g.r.h));
    let (back, s) = (gfx.background, g.s);
    let px = |v: i32| (v as f32 * s) as i32;
    let (wv, wo) = (r.w * 57 / 100, r.w * 38 / 100);
    let last = ch.s.day.last().copied().unwrap_or(0);
    let from = ch.s.day.partition_point(|d| *d < last);
    let p = af_chart::profile::VolProfile::build(ch.levels(from..ch.s.bars.len()).iter(), ch.s.vap_step.max(1), 0.7, af_chart::profile::Method::Total, false);
    let tick = ch.set.tick;
    if let Some(p) = &p {
        let most = p.rows.iter().map(|r| r.vol()).max().unwrap_or(1).max(1) as f32;
        let hh = g.span(p.step as f64 * tick).max(1.0);
        let mid = |i: usize| ((p.lo + i as i64) * p.step) as f64 * tick + (p.step - 1) as f64 * tick / 2.0;
        for (i, q) in p.rows.iter().enumerate().filter(|q| q.1.vol() > 0) {
            let y = g.y(mid(i));
            if y < g.r.y as f32 - hh || y > g.r.b() as f32 + hh { continue; }
            let part = if i >= p.val && i <= p.vah { 0.42 } else { 0.2 };
            c.fill(rect(r.x, (y - hh / 2.0) as i32, ((q.vol() as f32 / most * wv as f32) as i32).max(1), (hh as i32 - (hh > 3.0) as i32).max(1)), lerp(back, THEME.accent, part));
        }
        let ink = crate::lead::over(THEME.accent);
        for (i, n) in [(p.vah, "VAH"), (p.val, "VAL"), (p.poc, "POC")] {
            let z = rect(r.x + px(3), g.y(mid(i)) as i32 - px(8), c.text_w(n, small) + px(8), px(16));
            c.fill(z, THEME.accent);
            c.text_in(z, n, small, ink, Align::Center);
        }
    }
    if let Some(h) = x.quote {
        let own = tick * x.ratio;
        let (lo, hi) = (g.lo.min(g.hi), g.lo.max(g.hi));
        let seen = |v: &std::collections::BTreeMap<i64, u32>| -> Vec<(i64, u32)> { v.range((lo / own) as i64 - 1..=(hi / own) as i64 + 1).map(|(p, q)| (*p, *q)).collect() };
        let v = [seen(&h.bids), seen(&h.asks)];
        let mut all: Vec<u32> = v.iter().flatten().map(|q| q.1).collect();
        all.sort_unstable();
        let (most, large) = (all.last().copied().unwrap_or(1).max(1) as f32, all.get(all.len() * 4 / 5).copied().unwrap_or(0));
        let hh = g.span(own).max(1.0);
        for (v, col) in v.iter().zip([THEME.up, THEME.down]) {
            for (p, q) in v {
                let (y, w) = (g.y(*p as f64 * own), (*q as f32 / most * wo as f32) as i32);
                c.fill(rect(r.r() - px(4) - w, (y - hh / 2.0) as i32, w.max(1), (hh as i32 - (hh > 3.0) as i32).max(1)), lerp(back, col, 0.45));
                if *q >= large && hh >= 3.0 { let s = q.to_string(); let tw = c.text_w(&s, small); c.text_in(rect(r.r() - px(9) - w - tw, y as i32 - px(8), tw + px(2), px(16)), &s, small, gfx.text, Align::Right); }
            }
        }
    }
    c.set_clip(old);
    let z = rect(r.x + px(2), g.r.b() - px(18), r.w - px(6), px(16));
    if p.is_some() { let w = c.text_w("Volume today", small) + px(4); c.fill(rect(z.x, z.y, w, z.h), back); c.text_in(z, "Volume today", small, THEME.faint, Align::Left); }
    if x.quote.is_some_and(|h| !h.bids.is_empty() || !h.asks.is_empty()) { c.text_in(z, "Waiting orders", small, THEME.faint, Align::Right); }
}
pub fn gray(c: &mut Canvas, r: Rect, back: Rgb) {
    let (w, b) = (c.bounds().w, r.and(c.bounds()));
    let ch = |v: u32, k: u32| v >> k & 255;
    let base = [16, 8, 0].map(|k| ch(back, k));
    let p = c.pixels();
    for y in b.y..b.b() {
        for v in &mut p[(y * w + b.x) as usize..(y * w + b.r()) as usize] {
            let l = (ch(*v, 16) * 77 + ch(*v, 8) * 150 + ch(*v, 0) * 29) >> 8;
            let m = |i: usize| (base[i] * 45 + l * 55) / 100;
            *v = *v & 0xff00_0000 | m(0) << 16 | m(1) << 8 | m(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_chart_keeps_room_between_the_edges() {
        for (w, h) in [(1920, 1000), (1000, 600), (500, 320)] {
            for (open, set) in [(false, false), (false, true), (true, false)] {
                let m = margins(w, h, 1.0, open, set);
                assert!(w - m[0] - m[2] >= w / 2 - 1 && h - m[1] - m[3] >= h * 2 / 5, "{w} {h} {m:?}");
            }
        }
    }
    #[test]
    fn symbols_lose_month_and_exchange() {
        assert_eq!(["ESH7.CME", "6JH27-CME", "BTCUSDT-BINANCE", "AAPL", "M6EH7", "NQ", "SP500"].map(short), ["ES", "6J", "BTCUSDT", "AAPL", "M6E", "NQ", "SP500"]);
    }
    #[test]
    fn pages_of_the_lower_row_are_commands() {
        for p in PAGES { assert!(crate::term::GROUPS.iter().flat_map(|g| g.1).any(|c| c.names.split(' ').any(|n| n == p)), "{p}"); }
    }
    #[test]
    fn gray_keeps_the_brightness_order() {
        let mut c = Canvas::new(3, 1);
        c.pixels().copy_from_slice(&[0xff0000, 0xffffff, 0x000000]);
        gray(&mut c, rect(0, 0, 3, 1), 0);
        let p: Vec<u32> = c.pixels().iter().map(|v| v & 0xffffff).collect();
        assert!(p.iter().all(|v| v >> 16 == v & 255) && p[1] > p[0] && p[0] > p[2]);
    }
}
