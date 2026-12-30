use crate::dlg::Dlg;
use crate::grid::Target;
use crate::model::show;
use crate::{cmd, term, App, Mode};
use af_ui::gfx::lerp;
use af_ui::sys::{self, Btn, Cursor, Ev, Kind, Mods, Show};
use af_ui::{rect, Align, Canvas, Font, Hwnd, Mem, Rect, Ui, THEME};
use std::path::Path;

pub const LOOKS: [&str; 10] = ["Command Line And Tiles", "Menus And Control Bars", "One Chart, Functions At The Edges", "Events Of All Charts", "One Price Axis For All Lanes", "Table: Symbols And Views", "Tracks On One Time Axis", "Journal: A Page For Every Day", "Boxes And Wires", "Map: Every Chart Has A Place"];
pub const BAR: i32 = 40;
pub const KEYS: i32 = 26;
const GAP: i32 = 4;
const LEAST: (i32, i32) = (330, 200);

pub type Tile = [f32; 4];
#[derive(Clone, Debug, PartialEq)]
struct Column {
    w: f32,
    rows: Vec<(u32, f32)>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Column(usize),
    Row(usize, usize),
}

fn columns(v: &[(u32, Tile)]) -> Vec<Column> {
    let mut set: Vec<&(u32, Tile)> = v.iter().filter(|t| t.1[2] > 0.0 && t.1[3] > 0.0).collect();
    set.sort_by(|a, b| (a.1[0], a.1[1]).partial_cmp(&(b.1[0], b.1[1])).unwrap_or(std::cmp::Ordering::Equal));
    let (mut c, mut last): (Vec<Column>, f32) = (vec![], f32::NAN);
    for (k, t) in set {
        if t[0] != last { c.push(Column { w: t[2], rows: vec![] }); last = t[0]; }
        c.last_mut().unwrap().rows.push((*k, t[3]));
    }
    let mean = |s: f32, n: usize| if n == 0 { 1.0 } else { s / n as f32 };
    for (k, _) in v.iter().filter(|t| !(t.1[2] > 0.0 && t.1[3] > 0.0)) {
        let n: usize = c.iter().map(|c| c.rows.len()).sum();
        if c.len() < ((n + 1) as f32).sqrt().ceil() as usize {
            let w = mean(c.iter().map(|c| c.w).sum(), c.len());
            c.push(Column { w, rows: vec![(*k, 1.0)] });
        } else {
            let q = c.iter_mut().rev().min_by_key(|c| c.rows.len()).unwrap();
            let h = mean(q.rows.iter().map(|r| r.1).sum(), q.rows.len());
            q.rows.push((*k, h));
        }
    }
    c
}
fn places(c: &[Column]) -> Vec<(u32, Tile)> {
    c.iter().enumerate().flat_map(|(i, c)| c.rows.iter().enumerate().map(move |(j, r)| (r.0, [i as f32, j as f32, c.w, r.1]))).collect()
}
fn spans(shares: &[f32], len: i32, gap: i32) -> Vec<(i32, i32)> {
    let sum: f32 = shares.iter().sum::<f32>().max(1e-6);
    let mut at = 0.0;
    shares.iter().enumerate().map(|(i, s)| {
        let x0 = (at / sum * (len + gap) as f32).round() as i32;
        at += s;
        let x1 = if i + 1 == shares.len() { len + gap } else { (at / sum * (len + gap) as f32).round() as i32 };
        (x0, (x1 - x0 - gap).max(1))
    }).collect()
}
fn rects(c: &[Column], w: i32, h: i32, gap: i32) -> Vec<(u32, Rect)> {
    let xs = spans(&c.iter().map(|c| c.w).collect::<Vec<_>>(), w, gap);
    c.iter().zip(xs).flat_map(|(c, (x, w))| {
        let ys = spans(&c.rows.iter().map(|r| r.1).collect::<Vec<_>>(), h, gap);
        c.rows.iter().zip(ys).map(|(r, (y, h))| (r.0, rect(x, y, w, h))).collect::<Vec<_>>()
    }).collect()
}
fn fits(c: &[Column], w: i32, h: i32, least: (i32, i32)) -> bool {
    c.len() as i32 * least.0 <= w && c.iter().all(|c| c.rows.len() as i32 * least.1 <= h)
}
fn lay(v: &[(u32, Tile)], active: u32, w: i32, h: i32, gap: i32, least: (i32, i32)) -> Vec<(u32, Rect)> {
    let c = columns(v);
    if fits(&c, w, h, least) { return rects(&c, w, h, gap); }
    let (across, down) = ((w / least.0).max(1) as usize, (h / least.1).max(1) as usize);
    let most = across * down;
    let at = v.iter().position(|t| t.0 == active).unwrap_or(0) / most * most;
    let at = at.min(v.len().saturating_sub(most));
    let v = &v[at..(at + most).min(v.len())];
    let n = ((v.len() as f32).sqrt().ceil() as usize).min(across).max(v.len().div_ceil(down)).max(1);
    let mut c = vec![Column { w: 1.0, rows: vec![] }; n];
    for (i, t) in v.iter().enumerate() { c[i % n].rows.push((t.0, 1.0)); }
    rects(&c, w, h, gap)
}
fn edge_at(c: &[Column], w: i32, h: i32, gap: i32, x: i32, y: i32) -> Option<Edge> {
    let xs = spans(&c.iter().map(|c| c.w).collect::<Vec<_>>(), w, gap);
    if let Some(i) = xs.windows(2).position(|p| x >= p[0].0 + p[0].1 && x < p[1].0) { return Some(Edge::Column(i)); }
    let i = xs.iter().position(|p| x >= p.0 && x < p.0 + p.1)?;
    let ys = spans(&c[i].rows.iter().map(|r| r.1).collect::<Vec<_>>(), h, gap);
    ys.windows(2).position(|p| y >= p[0].0 + p[0].1 && y < p[1].0).map(|j| Edge::Row(i, j))
}
fn pull(c: &mut [Column], e: Edge, part: f32) {
    let shift = |a: f32, b: f32, sum: f32| { let t = a + b; let x = (a + part * sum).clamp(t * 0.1, t * 0.9); (x, t - x) };
    match e {
        Edge::Column(i) if i + 1 < c.len() => { let sum = c.iter().map(|c| c.w).sum(); (c[i].w, c[i + 1].w) = shift(c[i].w, c[i + 1].w, sum); }
        Edge::Row(i, j) if c.get(i).is_some_and(|c| j + 1 < c.rows.len()) => { let r = &mut c[i].rows; let sum = r.iter().map(|r| r.1).sum(); (r[j].1, r[j + 1].1) = shift(r[j].1, r[j + 1].1, sum); }
        _ => {}
    }
}
fn edge_of(c: &[Column], k: u32, vk: u16) -> Option<(Edge, f32)> {
    let (i, j) = c.iter().enumerate().find_map(|(i, c)| c.rows.iter().position(|r| r.0 == k).map(|j| (i, j)))?;
    let to = if matches!(vk, 0x27 | 0x28) { 1.0 } else { -1.0 };
    if matches!(vk, 0x25 | 0x27) {
        if c.len() < 2 { None } else if i + 1 < c.len() { Some((Edge::Column(i), to)) } else { Some((Edge::Column(i - 1), to)) }
    } else if c[i].rows.len() < 2 { None } else if j + 1 < c[i].rows.len() { Some((Edge::Row(i, j), to)) } else { Some((Edge::Row(i, j - 1), to)) }
}

const HINTS: [(&str, &str, u32); 11] = [("Space", "All commands", 0), ("1-9", "Go to chart", u32::MAX), ("Enter", "One chart", 1), ("F6", "Indicators", 32804), ("F5", "Chart settings", 32794), ("", "Draw", 2), ("", "Order", 33564), ("", "Alert", 34507), ("", "Replay", 32983), ("", "Copy chart", 33529), ("Shift Arrows", "Size", u32::MAX)];
const LETTERS: [(char, u32); 10] = [('S', 33142), ('T', 33560), ('I', 32804), ('G', 32794), ('D', 2), ('O', 33564), ('A', 34507), ('R', 32983), ('C', 33529), ('X', 32999)];
const LINE: u32 = 3_000_000;

impl App {
    pub fn lead(&self) -> bool { self.set.look != 1 }
    pub fn tiled(&self) -> bool { self.set.look == 0 }
    pub fn menu_on(&self) -> bool { if self.lead() { self.lead_menu } else { self.shown_menu } }
    pub fn use_menu(&mut self) {
        sys::set_menu(self.main, if self.menu_on() { self.menu } else { 0 });
        for c in self.charts.values().filter(|c| c.frame != 0) { sys::set_menu(c.frame, if self.menu_on() || !self.lead() { c.menu } else { 0 }); }
    }
    pub fn tiles(&self) -> Vec<(u32, Tile)> {
        self.books.get(self.cur).map_or(vec![], |b| b.charts.iter().filter_map(|k| self.charts.get(k)).filter(|c| !c.detached && !c.min && !c.hidden).map(|c| (c.key, c.tile)).collect())
    }
    pub fn tile_rects(&self) -> Vec<(u32, Rect)> {
        let ((w, h), s) = (sys::client(self.mdi), sys::scale(self.main));
        let (v, on) = (self.tiles(), self.active().unwrap_or(0));
        if self.on_matrix() { return self.matrix_rects(); }
        if self.on_tracks() { return self.track_rects(); }
        if self.on_journal() { return self.journal_rects(); }
        if self.on_wires() { return self.wire_rects(); }
        if self.on_atlas() { return self.atlas_rects(); }
        if self.placed() && !self.stage.peek { return v.iter().find(|t| t.0 == on).or(v.first()).map(|t| vec![(t.0, rect(0, 0, w, h))]).unwrap_or_default(); }
        if self.solo && self.tiled() { if let Some(t) = v.iter().find(|t| t.0 == on) { return vec![(t.0, rect(0, 0, w, h))]; } }
        lay(&v, on, w, h, (GAP as f32 * s) as i32, ((LEAST.0 as f32 * s) as i32, (LEAST.1 as f32 * s) as i32))
    }
    fn free_columns(&self) -> Option<(Vec<Column>, i32, i32, i32)> {
        let ((w, h), s) = (sys::client(self.mdi), sys::scale(self.main));
        let c = columns(&self.tiles());
        (self.tiled() && !self.solo && fits(&c, w, h, ((LEAST.0 as f32 * s) as i32, (LEAST.1 as f32 * s) as i32))).then_some((c, w, h, (GAP as f32 * s) as i32))
    }
    fn keep_columns(&mut self, c: &[Column]) {
        for (k, t) in places(c) { if let Some(c) = self.charts.get_mut(&k) { c.tile = t; } }
        self.layout();
    }
    pub fn tile_as(&mut self, how: u8) {
        let v: Vec<u32> = self.tiles().iter().map(|t| t.0).collect();
        self.solo = false;
        for (i, k) in v.iter().enumerate() {
            let t = match how { 1 => [1.0, i as f32, 1.0, 1.0], 2 => [i as f32, 0.0, 1.0, 1.0], _ => [0.0; 4] };
            if let Some(c) = self.charts.get_mut(k) { c.tile = t; }
        }
        self.layout();
    }
    pub fn gap_event(&mut self, e: &Ev) {
        if self.on_atlas() { return self.atlas_event(e); }
        if self.on_matrix() { if let Ev::Down(Btn::L, x, y, _) = *e { self.fill_hole(x, y); } return; }
        match *e {
            Ev::Move(x, y, _) => {
                let Some((mut c, w, h, gap)) = self.free_columns() else { return };
                if let Some((e, at)) = self.pulls {
                    let (now, len) = match e { Edge::Column(_) => (x, w), Edge::Row(..) => (y, h) };
                    pull(&mut c, e, (now - at) as f32 / len.max(1) as f32);
                    self.pulls = Some((e, now));
                    return self.keep_columns(&c);
                }
                if let Some(e) = edge_at(&c, w, h, gap, x, y) { sys::set_cursor(if matches!(e, Edge::Column(_)) { Cursor::SizeWe } else { Cursor::SizeNs }); } else { sys::set_cursor(Cursor::Arrow); }
            }
            Ev::Down(Btn::L, x, y, _) => self.pulls = self.free_columns().and_then(|(c, w, h, gap)| edge_at(&c, w, h, gap, x, y)).map(|e| (e, if matches!(e, Edge::Column(_)) { x } else { y })),
            Ev::Up(..) => self.pulls = None,
            _ => {}
        }
    }
    pub fn drop_tile(&mut self, k: u32) {
        let ((mx, my), (x, y)) = (sys::mouse(), sys::to_screen(self.mdi, 0, 0));
        let Some(q) = self.tile_rects().into_iter().find(|t| t.1.has(mx - x, my - y)).map(|t| t.0).filter(|q| *q != k) else { return };
        let Some((mut c, ..)) = self.free_columns() else { return };
        for r in c.iter_mut().flat_map(|c| &mut c.rows) { if r.0 == k { r.0 = q; } else if r.0 == q { r.0 = k; } }
        self.keep_columns(&c);
    }
    pub fn title_event(&mut self, k: u32, e: &Ev) -> Option<bool> {
        let c = self.charts.get(&k)?;
        let (lay, s) = (&c.lay, sys::scale(c.win));
        let on = |x: i32, y: i32| lay.btns.w > 0 && y < (24.0 * s) as i32 && !lay.btns.has(x, y) && !lay.burger.has(x, y);
        match *e {
            Ev::Down(Btn::L, x, y, _) if on(x, y) => { if self.active() != Some(k) { self.activate(k); } self.carried = Some(k); Some(true) }
            Ev::Down(b, x, y, m) if lay.btns.has(x, y) || lay.burger.has(x, y) => Some(self.down(k, b, x, y, m, s)),
            Ev::Dbl(x, y, _) if on(x, y) => { self.activate(k); self.alone(); Some(true) }
            Ev::Dbl(x, y, m) if lay.btns.has(x, y) || lay.burger.has(x, y) => Some(self.down(k, Btn::L, x, y, m, s)),
            Ev::Move(..) if self.carried.is_some() => { sys::set_cursor(Cursor::Hand); Some(true) }
            Ev::Up(Btn::L, ..) if self.carried.is_some() => { self.carried = None; self.drop_tile(k); Some(true) }
            _ => None,
        }
    }
    pub fn alone(&mut self) {
        self.solo = !self.solo;
        self.layout();
        sys::redraw(self.main);
    }
    fn run_lead(&mut self, id: u32) {
        match id { 0 => self.open_line(""), 1 => self.alone(), 2 => self.open_line("tools "), id => sys::post(self.main, Ev::Cmd(id)) }
    }
    pub fn lead_key(&mut self, vk: u16, m: Mods) -> bool {
        if self.keys.contains_key(&(m, vk)) { return false; }
        if self.focus() { if let Some(done) = self.focus_key(vk, m) { return done; } }
        if self.watching() { if let Some(done) = self.watch_key(vk, m) { return done; } }
        if self.on_axis() { if let Some(done) = self.axis_key(vk, m) { return done; } }
        if self.on_matrix() { if let Some(done) = self.matrix_key(vk, m) { return done; } }
        if self.on_tracks() { if let Some(done) = self.track_key(vk, m) { return done; } }
        if self.on_journal() { if let Some(done) = self.journal_key(vk, m) { return done; } }
        if self.on_wires() { if let Some(done) = self.wire_key(vk, m) { return done; } }
        if self.on_atlas() { if let Some(done) = self.atlas_key(vk, m) { return done; } }
        if m == Mods::default() && vk == 0x20 { self.open_line(""); return true; }
        let digit = match vk { 0x31..=0x39 => Some(vk as usize - 0x31), 0x61..=0x69 => Some(vk as usize - 0x61), _ => None };
        if let (Some(n), true) = (digit, m == Mods { ctrl: true, ..Default::default() }) { if n < self.books.len() { self.show_book(n); } return true; }
        if m == (Mods { shift: true, ..Default::default() }) && matches!(vk, 0x25..=0x28) {
            if let (Some((mut c, ..)), Some(k)) = (self.free_columns(), self.active()) { if let Some((e, to)) = edge_of(&c, k, vk) { pull(&mut c, e, 0.03 * to); self.keep_columns(&c); } }
            return true;
        }
        if m != Mods::default() { return false; }
        if let Some(n) = digit { let k = self.books.get(self.cur).and_then(|b| b.charts.get(n)).copied(); if let Some(k) = k { self.bring(k); } return true; }
        if vk == 13 && self.tool.is_empty() { self.alone(); return true; }
        if !self.set.type_symbol && self.tool.is_empty() { if let Some(l) = LETTERS.iter().find(|l| l.0 as u16 == vk) { self.run_lead(l.1); return true; } }
        false
    }
    pub fn bring(&mut self, k: u32) {
        if let Some(c) = self.charts.get_mut(&k) { c.min = false; }
        self.activate(k);
    }
    fn mark(&self, k: Option<u32>) -> af_ui::Rgb {
        let l = k.and_then(|k| self.charts.get(&k)).map_or(0, |c| c.set.link);
        if l == 0 { THEME.accent } else { crate::LINK_COLORS[(l - 1) % crate::LINK_COLORS.len()] }
    }
    pub fn paint_lead(&self, u: &mut Ui, a: &mut Rect, own: Option<u32>) -> u32 {
        let t = u.t;
        let mut r = a.top(u.px(BAR));
        u.fill(r, t.panel);
        u.c.hline(r.x, r.r(), r.b() - 1, t.line);
        let mut run = 0;
        let (f, b, small) = (u.font(), u.bold(), u.small());
        let on = own.or(self.active());
        let mut line = r.left((r.w * 9 / 20).clamp(u.px(200), u.px(760)));
        let hot = u.over(line);
        u.fill(rect(line.x, line.y, line.w, line.h - 1), if hot { lerp(t.field, t.hover, 0.4) } else { t.field });
        if u.clicked(line) { run = LINE; }
        if let Some(c) = on.and_then(|k| self.charts.get(&k)) {
            let (name, back) = (if c.is_tpo() { c.set.symbol.clone() } else { format!("{} {}", c.set.symbol, c.set.period().name()) }, self.mark(on));
            let w = (u.c.text_w(&name, b) + u.px(22)).min(line.w / 2);
            let q = line.left(w);
            u.fill(rect(q.x, q.y, q.w, q.h - 1), back);
            u.c.text_in(q.inset(u.px(4)), &name, b, over(back), Align::Center);
        }
        line.left(u.px(12));
        let key = line.right(u.px(58));
        u.c.text_in(line, "Type a symbol, a command or a setting", f, t.dim, Align::Left);
        u.c.text_in(rect(key.x, key.y, key.w - u.px(10), key.h), "Space", small, t.faint, Align::Right);
        r.left(u.px(8));
        let say = |u: &mut Ui, r: &mut Rect, s: &str, f: Font, c: af_ui::Rgb| { let w = u.c.text_w(s, f) + u.px(14); if w < r.w { let q = r.right(w); u.c.text_in(q, s, f, c, Align::Left); } };
        r.right(u.px(4));
        say(u, &mut r, crate::audit::stamp().split(' ').nth(1).unwrap_or(""), f, t.text);
        say(u, &mut r, if self.set.locked { "LOCKED" } else if self.trade.replay { "SIM REPLAY" } else { "SIM" }, b, if self.set.locked { t.warn } else { t.accent });
        let pl = self.trade.today(&self.set) + 0.0;
        say(u, &mut r, &format!("P/L {pl:+.2}"), b, if pl > 0.0 { t.up } else if pl < 0.0 { t.down } else { t.dim });
        let (col, text) = self.link_state();
        say(u, &mut r, &text, small, t.dim);
        if r.w > u.px(14) { let q = r.right(u.px(12)); u.c.circle((q.x + u.px(4)) as f32, (q.y + q.h / 2) as f32, 4.0 * u.s, 0.0, col, 1.0); }
        if own.is_some() || self.books.is_empty() { return run; }
        let wide: Vec<i32> = self.books.iter().map(|b| u.c.text_w(&b.name, f) + u.px(24)).collect();
        let (from, go) = crate::more_tabs(u, &mut r, &wide, self.cur, [32888, 32887]);
        if go > 0 { run = go; }
        for (i, b) in self.books.iter().enumerate().skip(from) {
            if wide[i] > r.w { break; }
            let q = r.left(wide[i]);
            let (now, hot) = (i == self.cur, u.over(q));
            if now || hot { let z = rect(q.x + u.px(2), q.y + u.px(7), q.w - u.px(4), q.h - u.px(15)); u.c.round(z, u.px(5), Some(if now { t.raised } else { t.hover }), None); }
            u.c.text_in(q, &b.name, f, if now { t.text } else { t.dim }, Align::Center);
            if u.clicked(q) { run = 1_000_000 + i as u32; }
        }
        run
    }
    pub fn link_state(&self) -> (af_ui::Rgb, String) {
        let t = THEME;
        if self.data.conn.is_none() { return if self.data.busy() { (t.warn, "Connecting".into()) } else { (t.down, "F11 connects".into()) }; }
        if let Some(l) = self.data.loading.first() { return (t.warn, format!("Loading {}", l.0)); }
        (t.up, match self.data.fresh().0 { Some(a) if a < 0 => format!("Live, PC clock {} ms slow", -a), Some(a) if a < 5_000 => format!("Live {a} ms"), Some(a) => format!("Last trade {} s ago", a / 1000), None => "Connected".into() })
    }
    fn paint_keys(&self, u: &mut Ui, mut r: Rect) -> u32 {
        let t = u.t;
        let (mut run, f, b) = (0, u.small(), u.bold());
        u.fill(r, t.panel);
        u.c.hline(r.x, r.r(), r.y, t.line);
        if self.credit.0 { let w = crate::dlg::logos(u, r.r(), r.y + u.px(5), u.px(16)); r.right(w + u.px(10)); }
        if let Some(b) = self.books.get(self.cur) {
            for c in b.charts.iter().filter_map(|k| self.charts.get(k)).filter(|c| !c.detached && (c.min || c.hidden)) {
                let name = c.title();
                let w = (u.c.text_w(&name, f) + u.px(20)).min(u.px(200));
                if w > r.w / 2 { break; }
                let q = r.right(w);
                let hot = u.over(q);
                u.c.round(rect(q.x + u.px(3), q.y + u.px(4), q.w - u.px(6), q.h - u.px(7)), u.px(4), Some(if hot { t.hover } else { t.raised }), None);
                u.c.text_in(q.inset(u.px(8)), &name, f, t.text, Align::Center);
                if u.clicked(q) { run = 2_000_000 + c.key; }
            }
            let (all, seen) = (self.tiles().len(), self.tile_rects().len());
            if seen < all { let s = format!("{seen} of {all} charts, F9 next"); let w = u.c.text_w(&s, f) + u.px(16); let q = r.right(w.min(r.w)); u.c.text_in(q, &s, f, t.dim, Align::Left); }
        }
        r.left(u.px(10));
        if !self.tool.is_empty() || self.mode != Mode::Pointer {
            let s = if self.tool.is_empty() { format!("{:?} is on. Esc ends it.", self.mode) } else { format!("{}: click on the chart. Esc ends it.", self.tool) };
            u.c.text_in(r, &s, b, t.accent, Align::Left);
            return run;
        }
        if let Some(s) = self.news() { u.c.text_in(r, s, f, t.text, Align::Left); return run; }
        for (k, l, id) in HINTS {
            let key = if self.set.type_symbol { k.to_string() } else { LETTERS.iter().find(|q| q.1 == id).map_or(k.into(), |q| q.0.to_string()) };
            let (kw, lw) = (if key.is_empty() { 0 } else { u.c.text_w(&key, f) + u.px(12) }, u.c.text_w(l, f));
            if kw + lw + u.px(18) > r.w { break; }
            let q = r.left(kw + lw + u.px(18));
            let hot = id != u32::MAX && u.over(q);
            if kw > 0 { let z = rect(q.x, q.y + u.px(5), kw, q.h - u.px(9)); u.c.round(z, u.px(3), Some(if hot { t.hover } else { t.raised }), None); u.c.text_in(z, &key, f, t.text, Align::Center); }
            u.c.text_in(rect(q.x + kw + u.px(5), q.y, lw + u.px(4), q.h), l, f, if hot { t.text } else { t.dim }, Align::Left);
            if id != u32::MAX && u.clicked(q) { run = LINE + id; }
        }
        run
    }
    pub fn paint_lead_main(&mut self, c: &mut Canvas) {
        self.account(self.active());
        let mut mem = std::mem::take(&mut self.mem);
        let mut u = Ui::new(c, &mut mem, self.main);
        let mut a = u.c.bounds();
        u.fill(a, THEME.bg);
        let up = self.paint_lead(&mut u, &mut a, None);
        let q = a.bottom(u.px(KEYS));
        let bar = a.left(self.bar_w(self.main));
        self.run_bar(&mut u, bar);
        let run = self.paint_keys(&mut u, q).max(up);
        u.finish();
        self.mem = mem;
        self.go_lead(run);
    }
    pub fn go_lead(&mut self, run: u32) {
        match run {
            0 => {}
            crate::funcs::EDGES => { self.focus_key(0x20, af_ui::sys::Mods::default()); self.key_up(0x20); }
            crate::funcs::PEEK => { self.focus_key(9, af_ui::sys::Mods::default()); self.key_up(9); }
            crate::funcs::NO_TERM => { let w = self.stage.term; if w != 0 { sys::later(move || sys::destroy(w)); } }
            crate::funcs::TERM.. => { let n = self.term_pages().get((run - crate::funcs::TERM) as usize).cloned(); if let Some(n) = n { self.ask_term(&n); } }
            LINE.. => self.run_lead(run - LINE), 2_000_000.. => self.bring(run - 2_000_000), 1_000_000.. => self.show_book(run as usize - 1_000_000), id => sys::post(self.main, Ev::Cmd(id)),
        }
    }
    pub fn tile_head(&self, k: u32) -> Option<Head> {
        let c = self.charts.get(&k).filter(|c| (self.tiled() || self.stage.peek) && !c.detached)?;
        let n = self.books.iter().find_map(|b| b.charts.iter().position(|q| *q == k)).unwrap_or(0) + 1;
        let last = c.s.bars.last().map_or(String::new(), |b| show(b.c as f64 * c.set.tick, c.set.format));
        let pos = self.account_of(c).position(&c.trade_symbol()).map_or(0, |p| p.net_qty);
        let last = match pos { 0 => last, p if p > 0 => format!("Long {p}   {last}"), p => format!("Short {}   {last}", -p) };
        Some(Head { n, color: self.mark(Some(k)), last })
    }

    pub fn line_win(&self) -> Option<Hwnd> { self.dlgs.iter().find(|d| matches!(d.1 .0, Dlg::Line(_))).map(|d| *d.0) }
    pub fn close_line(&mut self) {
        if let Some(w) = self.line_win() { self.dlgs.remove(&w); sys::later(move || sys::destroy(w)); self.back_to_chart(); }
    }
    pub fn back_to_chart(&self) { sys::focus(self.active().and_then(|k| self.charts.get(&k)).filter(|c| sys::visible(c.win)).map_or(self.main, |c| c.win)); }
    pub fn open_line(&mut self, text: &str) {
        if self.line_win().is_some() { return self.close_line(); }
        let home = self.home();
        let ((w, h), s) = (sys::client(home), sys::scale(home));
        let x = if self.placed() || home != self.main { self.bar_w(home) } else { 0 };
        let q = rect(x, 0, ((900.0 * s) as i32).min(w - x), ((660.0 * s) as i32).min(h));
        let win = sys::create(Kind::Child, "", q, home);
        let ui = LineUi { text: text.into(), was: None, sel: 0, top: 0, all: entries(self), hits: vec![], fresh: true };
        af_ui::glass::stale();
        self.dlgs.insert(win, (Dlg::Line(Box::new(ui)), Mem::default()));
        sys::show(win, Show::NoActivate);
        sys::raise(win);
        sys::redraw(win);
    }
    pub fn ask_term(&mut self, line: &str) {
        if let Some(t) = term::act(self, line) { return self.say(t); }
        self.open_term();
        let Some(w) = self.dlgs.iter().find(|d| matches!(d.1 .0, Dlg::Term(_))).map(|d| *d.0) else { return };
        let Some((mut d, m)) = self.dlgs.remove(&w) else { return };
        if let Dlg::Term(t) = &mut d { t.enter(self, w, line); }
        self.dlgs.insert(w, (d, m));
        sys::redraw(w);
    }
}
pub struct Head {
    pub n: usize,
    pub color: af_ui::Rgb,
    pub last: String,
}
pub fn over(back: af_ui::Rgb) -> af_ui::Rgb { if af_ui::luma(back) > 0.42 { 0x101010 } else { 0xffffff } }

#[derive(Clone, Debug, PartialEq)]
enum Go {
    Cmd(u32),
    Study(String),
    Setting(Target, String),
    Symbol(String, bool),
    Term(String),
}
#[derive(Clone, Debug)]
struct Entry {
    name: String,
    place: String,
    key: String,
    value: String,
    go: Go,
}
pub struct LineUi {
    text: String,
    was: Option<String>,
    sel: usize,
    top: usize,
    all: Vec<Entry>,
    hits: Vec<Entry>,
    fresh: bool,
}

fn entries(a: &mut App) -> Vec<Entry> {
    let e = |name: &str, place: &str, go: Go| Entry { name: name.into(), place: place.into(), key: String::new(), value: String::new(), go };
    let mut v: Vec<Entry> = vec![];
    if let Some(b) = a.books.get(a.cur) { for (i, c) in b.charts.iter().filter_map(|k| a.charts.get(k)).enumerate() { v.push(e(&c.title(), "Chart", Go::Cmd(22_101 + i as u32))); } }
    for (i, b) in a.books.iter().enumerate() { v.push(e(&b.name, "Chartbook", Go::Cmd(20_201 + i as u32))); }
    for (id, path, key) in cmd::paths() {
        let (place, name) = path.rsplit_once(" > ").unwrap_or(("", &path));
        v.push(Entry { key: a.set.keys.get(&id).cloned().unwrap_or_else(|| key.into()), ..e(name, place, Go::Cmd(id)) });
    }
    for (i, f) in a.set.recent.iter().enumerate() { v.push(e(&Path::new(f).file_name().map_or(f.clone(), |x| x.to_string_lossy().into_owned()), "File > Recent", Go::Cmd(21_210 + i as u32))); }
    if a.active().is_some() {
        for (i, c) in crate::model::collections().iter().enumerate().take(200) { v.push(e(c, "Analysis > Collections", Go::Cmd(24_000 + i as u32))); }
        for d in a.lib.defs.iter().filter(|d| !d.broken) { v.push(e(&d.name, "Indicator", Go::Study(d.id.clone()))); }
    }
    for (name, page, target, value) in crate::grid::all_settings(a) { v.push(Entry { value, ..e(&name, &page, Go::Setting(target, name.clone())) }); }
    for c in term::GROUPS.iter().flat_map(|g| g.1) { let n = c.names.split(' ').next().unwrap_or(""); v.push(e(&format!("{n}: {}", c.text), "Terminal", Go::Term(n.into()))); }
    v
}
fn rank(e: &Entry, words: &[String]) -> Option<(u32, usize)> {
    let (n, p) = (e.name.to_lowercase(), e.place.to_lowercase());
    let all = words.join(" ");
    let begins = |w: &str| n.split(|c: char| !c.is_alphanumeric()).any(|x| x.starts_with(w));
    let r = if n == all { 0 } else if n.starts_with(&all) { 1 } else if words.iter().all(|w| begins(w)) { 2 } else if words.iter().all(|w| n.contains(w.as_str())) { 3 } else if words.len() == 1 && term::short(&e.name).to_lowercase() == all { 1 } else if words.iter().all(|w| n.contains(w.as_str()) || p.contains(w.as_str())) { 4 } else { return None };
    let kind = match e.go { Go::Cmd(_) => 0, Go::Study(_) => 1, Go::Setting(..) => 2, _ => 3 };
    Some((r * 4 + kind, if r == 4 { 0 } else { e.name.len() }))
}
impl LineUi {
    fn search(&mut self, a: &App) {
        let t = self.text.trim().to_string();
        let words: Vec<String> = t.to_lowercase().split_whitespace().map(String::from).collect();
        let big = t.to_uppercase();
        let new = |name: String, place: &str, go: Go| Entry { name, place: place.into(), key: String::new(), value: String::new(), go };
        let mut top = vec![];
        if words.len() == 1 && a.is_symbol(&big) {
            let s = a.symbol_named(&big);
            if a.active().is_some() { top.push(new(format!("{s} in this chart"), "Symbol", Go::Symbol(s.clone(), false))); }
            top.push(new(format!("{s} in a new chart"), "Symbol", Go::Symbol(s, true)));
        }
        let known = term::knows(&big, a);
        if known && words.len() > 1 { top.push(new(big.clone(), "Terminal", Go::Term(big.clone()))); }
        let mut v: Vec<(usize, (u32, usize))> = if words.is_empty() { vec![] } else { self.all.iter().enumerate().filter_map(|(i, e)| Some((i, rank(e, &words)?))).collect() };
        v.sort_by_key(|x| x.1);
        top.extend(v.into_iter().map(|x| self.all[x.0].clone()));
        if !words.is_empty() && !(known && words.len() > 1) { top.push(new(format!("Look for \"{t}\" in the Terminal"), "Terminal", Go::Term(format!("FIND {big}")))); }
        self.hits = top;
        self.was = Some(self.text.clone());
        (self.sel, self.top) = (0, 0);
    }
    fn go(&self, a: &mut App, e: &Entry) {
        a.set.line_recent.retain(|r| *r != e.name);
        a.set.line_recent.insert(0, e.name.clone());
        a.set.line_recent.truncate(12);
        a.back_to_chart();
        match &e.go {
            Go::Cmd(id) => sys::post(a.main, Ev::Cmd(*id)),
            Go::Study(d) => if let Some(k) = a.active() { if a.add_study(k, d).is_some() { a.say(format!("Added {}", e.name)); } },
            Go::Setting(t, n) => a.open_setting(t.clone(), n),
            Go::Term(l) => a.ask_term(l),
            Go::Symbol(s, new) => {
                let (tick, _, desc) = term::facts(a, s);
                let tick = if a.set.symbol(s).is_some() { tick } else { 0.0 };
                match a.active() { Some(k) if !new => a.set_symbol(k, s, &desc, tick), _ => { a.open_chart(s, &desc, tick, 1); } }
            }
        }
    }
    pub fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let t = u.t;
        let all = u.c.bounds();
        u.c.frame(all, t.accent);
        let mut r = all.inset(u.px(1).max(1));
        let bar = r.top(u.px(BAR));
        let id = u.id("line");
        if std::mem::take(&mut self.fresh) { u.focus_end(id); }
        let per = ((r.h - u.px(26)) / u.px(28)).max(1) as usize;
        for (vk, d) in [(0x26u16, -1i64), (0x28, 1), (0x21, -(per as i64)), (0x22, per as i64)] { if u.eat(vk) { self.sel = (self.sel as i64 + d).clamp(0, self.hits.len().max(1) as i64 - 1) as usize; } }
        if u.eat(0x1b) { a.back_to_chart(); return false; }
        let enter = u.eat(13);
        u.edit(id, bar.inset(u.px(5)), &mut self.text);
        if u.m.focus != id { u.focus_end(id); }
        if self.text.is_empty() { u.dim(rect(bar.x + u.px(14), bar.y, bar.w, bar.h), "Type a symbol, a command or a setting"); }
        if self.was.as_ref() != Some(&self.text) { self.search(a); }
        let mut foot = r.bottom(u.px(24));
        foot.left(u.px(14));
        u.dim(foot, "Enter runs it     Up and Down choose     Esc closes");
        if self.text.trim().is_empty() { return self.browse(u, a, r); }
        let mut side = r.right((r.w * 2 / 5).min(u.px(360)));
        u.fill(side.left(1), t.line);
        let (f, b, small, rh) = (u.font(), u.bold(), u.small(), u.px(28));
        let wheel = u.inp().wheel;
        if wheel != 0 { self.top = (self.top as i64 - (wheel / 40) as i64).clamp(0, self.hits.len().saturating_sub(per) as i64) as usize; } else if self.sel < self.top { self.top = self.sel; } else if self.sel >= self.top + per { self.top = self.sel + 1 - per; }
        let mut hit = enter.then_some(self.sel);
        for (i, e) in self.hits.iter().enumerate().skip(self.top).take(per) {
            let q = rect(r.x, r.y + (i - self.top) as i32 * rh, r.w, rh);
            let (on, able) = (i == self.sel, able(a, e));
            if on { u.fill(q, t.sel); } else if u.over(q) { u.fill(q, t.hover); }
            let pw = (u.c.text_w(&e.place, small) + u.px(20)).min(q.w * 2 / 5);
            u.c.text_in(rect(q.x + u.px(14), q.y, q.w - pw - u.px(20), q.h), &e.name, f, if able.0 { t.text } else { t.faint }, Align::Left);
            u.c.text_in(rect(q.r() - pw, q.y, pw - u.px(10), q.h), &e.place, small, if on { t.text } else { t.dim }, Align::Right);
            if u.clicked(q) { hit = Some(i); }
        }
        if let Some(e) = self.hits.get(self.sel) {
            side = side.inset(u.px(14));
            let (h, n) = (u.c.wrapped(side, &e.name, b, t.text), able(a, e));
            side.top(h + u.px(10));
            let what = match &e.go { Go::Cmd(_) => "Command", Go::Study(_) => "Indicator", Go::Setting(..) => "Setting", Go::Symbol(..) => "Symbol", Go::Term(_) => "Terminal" };
            let mut v = vec![("Kind", what.to_string())];
            if e.place != what { v.push(("Place", e.place.clone())); }
            if !e.key.is_empty() { v.push(("Key", e.key.clone())); }
            if !e.value.is_empty() { v.push(("Now", e.value.clone())); }
            if n.1 { v.push(("Now", "On".into())); }
            if !n.0 { v.push(("", "Not possible at the moment".into())); }
            for (l, s) in v {
                let mut q = side.top(u.px(26));
                u.dim(q.left(u.px(60)), l);
                u.c.text_in(q, &s, small, t.text, Align::Left);
            }
            side.top(u.px(10));
            let go = match &e.go { Go::Study(_) => "Add to the chart", Go::Setting(..) => "Open the setting", Go::Symbol(..) => "Show it", _ => "Run" };
            if u.button_main(side.top(u.px(30)), go) { hit = Some(self.sel); }
        }
        if let Some(e) = hit.and_then(|i| self.hits.get(i)) {
            if able(a, e).0 { self.go(a, e); return false; }
            a.say(format!("{} is not possible at the moment", e.name));
        }
        true
    }
    fn browse(&mut self, u: &mut Ui, a: &mut App, mut r: Rect) -> bool {
        let t = u.t;
        let mut side = r.right(r.w * 2 / 5);
        u.fill(side.left(1), t.line);
        let (f, b, small, rh) = (u.font(), u.bold(), u.small(), u.px(30));
        let q = r.top(u.px(26));
        u.c.text_in(rect(q.x + u.px(14), q.y, q.w, q.h), "All commands by menu", small, t.dim, Align::Left);
        let subs = sys::menu_popups(a.menu);
        for (i, m) in cmd::items_top().iter().enumerate() {
            let q = r.top(rh);
            if q.h < rh { break; }
            let name = m.replace('&', "");
            if u.over(q) { u.fill(q, t.hover); }
            u.c.text_in(rect(q.x + u.px(14), q.y, u.px(130), q.h), &name, b, t.text, Align::Left);
            let some: Vec<String> = cmd::items().skip_while(|x| x.label != *m).skip(1).take_while(|x| x.depth > 0).filter(|x| x.depth == 1 && x.label != "---").take(4).map(|x| x.label.replace('&', "")).collect();
            let some = match *m { "CB" => "Open chartbooks".into(), "CW" => "Charts of this chartbook".into(), _ => some.join(", ") };
            u.c.text_in(rect(q.x + u.px(150), q.y, q.w - u.px(160), q.h), &some, small, t.dim, Align::Left);
            if u.clicked(q) { if let Some(p) = subs.get(i).copied().filter(|p| *p != 0) { let (x, y) = sys::to_screen(u.w, q.x + u.px(130), q.y); sys::track_kept(a.main, p, x, y); return false; } }
        }
        side = side.inset(u.px(14));
        let q = side.top(u.px(24));
        u.c.text_in(q, "Used last", b, t.text, Align::Left);
        let mut hit = None;
        for n in &a.set.line_recent {
            let q = side.top(rh);
            if q.h < rh { break; }
            if u.over(q) { u.fill(q, t.hover); }
            u.c.text_in(rect(q.x + u.px(6), q.y, q.w, q.h), n, f, t.dim, Align::Left);
            if u.clicked(q) { hit = self.all.iter().find(|e| e.name == *n); }
        }
        if let Some(e) = hit { if able(a, e).0 { self.go(a, e); return false; } }
        true
    }
}
fn able(a: &App, e: &Entry) -> (bool, bool) { match e.go { Go::Cmd(id) => a.state(id), _ => (true, false) } }

#[cfg(test)]
mod tests {
    use super::*;
    const NEW: Tile = [0.0; 4];
    fn full(v: &[(u32, Rect)], w: i32, h: i32, gap: i32) {
        for (i, a) in v.iter().enumerate() {
            assert!(a.1.x >= 0 && a.1.y >= 0 && a.1.r() <= w && a.1.b() <= h, "{v:?}");
            for b in &v[i + 1..] { let q = a.1.and(b.1); assert!(q.w <= 0 || q.h <= 0, "{v:?}"); }
        }
        let room: i64 = v.iter().map(|t| (t.1.w + gap) as i64 * (t.1.h + gap) as i64).sum();
        assert_eq!(room, (w + gap) as i64 * (h + gap) as i64);
    }
    #[test]
    fn tiles_fill_the_window_and_never_overlap() {
        for n in 1..=16u32 { let v: Vec<_> = (1..=n).map(|k| (k, NEW)).collect(); let r = lay(&v, 1, 1923, 1011, 4, (100, 100)); assert_eq!(r.len(), n as usize); full(&r, 1923, 1011, 4); }
        let v: Vec<_> = (1..=100).map(|k| (k, NEW)).collect();
        for on in [1, 57, 100] { let r = lay(&v, on, 1900, 1000, 4, (400, 300)); assert!(r.len() <= 12 && r.iter().any(|t| t.0 == on)); full(&r, 1900, 1000, 4); }
        assert_eq!(lay(&v, 9, 100, 80, 4, (400, 300)), [(9, rect(0, 0, 100, 80))]);
        assert_eq!(lay(&[], 0, 100, 80, 4, (400, 300)), []);
    }
    #[test]
    fn a_new_chart_leaves_the_places_of_the_others() {
        let c = columns(&[(1, [0.0, 0.0, 3.0, 1.0]), (2, [1.0, 0.0, 1.0, 1.0]), (3, NEW)]);
        assert_eq!(c, [Column { w: 3.0, rows: vec![(1, 1.0)] }, Column { w: 1.0, rows: vec![(2, 1.0), (3, 1.0)] }]);
        assert_eq!(columns(&places(&c)), c);
        assert_eq!(columns(&[(2, [1.0, 0.0, 1.0, 1.0])]).len(), 1);
    }
    #[test]
    fn edges_move_between_two_tiles_only() {
        let mut c = columns(&[(1, NEW), (2, NEW), (3, NEW)]);
        assert_eq!((edge_at(&c, 1000, 600, 4, 500, 20), edge_at(&c, 1000, 600, 4, 700, 300), edge_at(&c, 1000, 600, 4, 100, 300)), (Some(Edge::Column(0)), Some(Edge::Row(1, 0)), None));
        pull(&mut c, Edge::Column(0), 0.1);
        assert!((c[0].w - 1.2).abs() < 1e-6 && (c[1].w - 0.8).abs() < 1e-6);
        pull(&mut c, Edge::Column(0), 9.0);
        assert!(c[1].w > 0.19);
        pull(&mut c, Edge::Row(1, 1), 0.1);
        assert_eq!((edge_of(&c, 1, 0x27), edge_of(&c, 3, 0x25), edge_of(&c, 3, 0x26), edge_of(&c, 1, 0x28)), (Some((Edge::Column(0), 1.0)), Some((Edge::Column(0), -1.0)), Some((Edge::Row(1, 0), -1.0)), None));
    }
    #[test]
    fn what_is_typed_finds_the_nearest_name_first() {
        let e = |n: &str, p: &str, go: Go| Entry { name: n.into(), place: p.into(), key: String::new(), value: String::new(), go };
        let all = [e("Relative Strength Index", "Indicator", Go::Study("r".into())), e("Rename", "Chart", Go::Cmd(1)), e("Chart Settings", "Chart", Go::Cmd(2)), e("Use Chart Settings", "GUI", Go::Setting(Target::General, String::new()))];
        let best = |t: &str| { let w: Vec<String> = t.split(' ').map(String::from).collect(); let mut v: Vec<_> = all.iter().filter_map(|e| Some((rank(e, &w)?, e.name.as_str()))).collect(); v.sort(); v.iter().map(|x| x.1).collect::<Vec<_>>() };
        assert_eq!(best("rsi"), ["Relative Strength Index"]);
        assert_eq!(best("chart settings"), ["Chart Settings", "Use Chart Settings"]);
        assert_eq!(best("chart ren"), ["Rename"]);
        assert!(best("zzz").is_empty());
    }
    #[test]
    fn every_key_of_the_lower_edge_has_a_command() {
        let known: Vec<u32> = cmd::items().map(|i| i.id).collect();
        for id in HINTS.iter().map(|h| h.2).chain(LETTERS.iter().map(|l| l.1)).filter(|i| *i > 2 && *i != u32::MAX) { assert!(known.contains(&id), "{id}"); }
    }
}
