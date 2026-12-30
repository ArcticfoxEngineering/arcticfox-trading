use crate::chart::{Chart, GROUPS};
use crate::dlg::{Dlg, StudyUi};
use crate::focus::short;
use crate::funcs::{self, columns};
use crate::futures::MARKETS;
use crate::matrix::PAGE;
use crate::model::show;
use crate::{sys, App, THEME};
use af_ui::gfx::{lerp, Rgb};
use af_ui::sys::{Btn, Cursor, Ev, Hwnd, Mods, Show};
use af_ui::ui::Mem;
use af_ui::{rect, Align, Canvas, Font, Rect, Ui};

const TILE: (f32, f32) = (600.0, 400.0);
const GAP: f32 = 26.0;
const NAME: f32 = 24.0;
const REGION: f32 = 60.0;
const FOOT: i32 = 34;
const RAIL: i32 = 56;
const LIVE: i32 = 232;
const HEAD: i32 = 38;
const LEAST: f32 = 230.0;
const MOST: usize = 24;
const STOPS: [&str; 4] = ["Desk", "Area", "Chart", "Detail"];
const OWN: u32 = 1 << 31;
const STOP: u32 = OWN + 1;
const STUDY: u32 = OWN + 100;
const PAD: [usize; 9] = [4, 1, 3, 2, 99, 0, 5, 6, 98];

pub type Place = [f32; 4];

#[derive(Clone, Copy, Debug)]
enum Drag {
    Ground(i32, i32),
    Chart(u32, f32, f32),
    Pad(i32, i32),
}
#[derive(Default)]
pub struct Atlas {
    at: (f32, f32),
    zoom: f32,
    drag: Option<Drag>,
    find: String,
}

pub fn market(sym: &str) -> usize {
    let s = short(sym);
    if s.contains("USDT") || s.contains("BTC") || s.contains("ETH") { return MARKETS.iter().position(|m| m.0 == "Crypto").unwrap_or(MARKETS.len()); }
    MARKETS.iter().position(|m| m.1.iter().any(|p| p.0 == s)).unwrap_or(MARKETS.len())
}
fn spread(v: &[(u32, usize)]) -> (Vec<(u32, Place)>, Vec<(usize, Place)>) {
    let mut order: Vec<usize> = vec![];
    for x in v { if !order.contains(&x.1) { order.push(x.1); } }
    let (w, h) = (TILE.0 + GAP, TILE.1 + GAP + NAME);
    let wide = ((v.len() as f32 * w * h * 1.9).sqrt()).max(2.0 * w);
    let (mut out, mut regions) = (vec![], vec![]);
    let (mut x, mut y, mut deep) = (0.0f32, 0.0f32, 0.0f32);
    for g in order {
        let of: Vec<u32> = v.iter().filter(|x| x.1 == g).map(|x| x.0).collect();
        let cols = ((of.len() as f32 * 1.4).sqrt().ceil() as usize).clamp(1, of.len());
        let rows = of.len().div_ceil(cols);
        let (rw, rh) = (cols as f32 * w, rows as f32 * h + REGION);
        if x > 0.0 && x + rw > wide * 1.1 { (x, y, deep) = (0.0, y + deep + GAP, 0.0); }
        regions.push((g, [x, y, rw, rh]));
        out.extend(of.iter().enumerate().map(|(i, k)| (*k, [x + (i % cols) as f32 * w, y + REGION + NAME + (i / cols) as f32 * h, TILE.0, TILE.1])));
        x += rw + GAP * 2.0;
        deep = deep.max(rh);
    }
    (out, regions)
}
fn around(v: impl Iterator<Item = Place>) -> Place {
    let b = v.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0] + p[2]), b[3].max(p[1] + p[3])]);
    if b[0] > b[2] { [0.0, 0.0, TILE.0, TILE.1] } else { [b[0], b[1], b[2] - b[0], b[3] - b[1]] }
}
fn fit(p: Place, w: f32, h: f32) -> ((f32, f32), f32) { ((p[0] + p[2] / 2.0, p[1] + p[3] / 2.0), (w / p[2].max(1.0)).min(h / p[3].max(1.0))) }
fn field(dx: i32, dy: i32, least: i32) -> usize {
    if dx.abs().max(dy.abs()) < least { return 4; }
    let part = |a: i32, b: i32| if a.abs() * 5 < b.abs() * 2 { 1 } else if a < 0 { 0 } else { 2 };
    part(dy, dx) * 3 + part(dx, dy)
}
fn change(c: &Chart) -> Option<f64> {
    let (n, day) = (c.s.bars.len(), c.s.day.last()?);
    let i = c.s.day.iter().rposition(|d| d != day)?;
    let (old, new) = (c.s.bars.get(i)?.c, c.s.bars.get(n - 1)?.c);
    (old != 0).then(|| (new - old) as f64 / old as f64 * 100.0)
}

impl App {
    pub fn on_atlas(&self) -> bool { self.set.look == 9 }
    fn places(&self) -> (Vec<(u32, Place)>, Vec<(usize, Place)>) {
        let v: Vec<(u32, usize)> = self.tiles().iter().filter_map(|t| Some((t.0, market(&self.charts.get(&t.0)?.set.symbol)))).collect();
        let (mut p, r) = spread(&v);
        for (k, p) in &mut p { if let Some(c) = self.charts.get(k).filter(|c| c.spot[2] > 0.0) { *p = c.spot; } }
        (p, r)
    }
    fn atlas_size(&self) -> (f32, f32) { let ((w, h), s) = (sys::client(self.mdi), sys::scale(self.main)); (w as f32 / s, h as f32 / s) }
    fn stop_view(&self, n: usize) -> ((f32, f32), f32) {
        let (p, r) = self.places();
        let (w, h) = self.atlas_size();
        let on = p.iter().find(|x| Some(x.0) == self.active()).or(p.first()).map_or([0.0, 0.0, TILE.0, TILE.1], |x| x.1);
        match n {
            0 => fit(around(p.iter().map(|x| x.1).chain(r.iter().map(|x| x.1))), w * 0.97, h * 0.97),
            1 => {
                let home = r.iter().find(|r| on[0] >= r.1[0] && on[1] >= r.1[1] && on[0] < r.1[0] + r.1[2] && on[1] < r.1[1] + r.1[3]).map_or(on, |r| r.1);
                let (at, z) = fit(home, w * 0.98, h * 0.98);
                let least = LEAST / TILE.0 * 1.15;
                if z >= least { (at, z.min(1.6)) } else {
                    let (vw, vh) = (w / least, h / least);
                    let mid = |v: f32, a: f32, len: f32, view: f32| if len <= view { a + len / 2.0 } else { v.clamp(a + view / 2.0, a + len - view / 2.0) };
                    ((mid(on[0] + on[2] / 2.0, home[0], home[2], vw), mid(on[1] + on[3] / 2.0, home[1], home[3], vh)), least)
                }
            }
            _ => { let (at, z) = fit([on[0], on[1] - NAME, on[2], on[3] + NAME], w * 0.97, h * 0.97); (at, z) }
        }
    }
    fn view(&self) -> ((f32, f32), f32) { if self.atlas.zoom > 0.0 { (self.atlas.at, self.atlas.zoom) } else { self.stop_view(1) } }
    fn on_screen(&self, p: Place) -> Rect {
        let ((at, z), (w, h), s) = (self.view(), sys::client(self.mdi), sys::scale(self.main));
        let f = |v: f32, m: f32, len: i32| ((v - m) * z * s) as i32 + len / 2;
        let (x, y) = (f(p[0], at.0, w), f(p[1], at.1, h));
        rect(x, y, f(p[0] + p[2], at.0, w) - x, f(p[1] + p[3], at.1, h) - y)
    }
    fn on_plane(&self, x: i32, y: i32) -> (f32, f32) {
        let ((at, z), (w, h), s) = (self.view(), sys::client(self.mdi), sys::scale(self.main));
        (at.0 + (x - w / 2) as f32 / z / s, at.1 + (y - h / 2) as f32 / z / s)
    }
    pub fn atlas_rects(&self) -> Vec<(u32, Rect)> {
        let ((w, h), s) = (sys::client(self.mdi), sys::scale(self.main));
        let v = self.places().0;
        let Some(k) = self.active().filter(|k| v.iter().any(|x| x.0 == *k)).or(v.first().map(|x| x.0)) else { return vec![] };
        if self.watch.page != 0 || self.solo { return vec![(k, rect(0, 0, w, h))]; }
        let all = rect(0, 0, w, h);
        let mut r: Vec<(u32, Rect)> = v.iter().map(|(k, p)| (*k, self.on_screen(*p))).filter(|x| x.1.w as f32 >= LEAST * s && x.1.and(all).w > 0 && x.1.and(all).h > 0).collect();
        r.sort_by_key(|x| (x.1.x + x.1.w / 2 - w / 2).abs() + (x.1.y + x.1.h / 2 - h / 2).abs());
        r.truncate(MOST);
        r
    }
    pub fn atlas_margins(&self) -> [i32; 4] {
        let ((w, _), s) = (self.room(), sys::scale(self.main));
        let px = |v: i32| (v as f32 * s) as i32;
        let live = if w > px(1000) { px(LIVE) } else { 0 };
        match self.watch.page {
            1 => [w * 2 / 3, 0, 0, px(FOOT)],
            2 => [px(RAIL), 0, (w * 11 / 20).max(px(520)), px(FOOT)],
            3 => [px(RAIL), px(HEAD), 0, px(FOOT)],
            _ => [px(RAIL), 0, live, px(FOOT)],
        }
    }
    pub fn atlas_docks(&self) -> [Rect; 2] {
        let ((w, h), [l, t, r, f], s) = (self.room(), self.atlas_margins(), sys::scale(self.main));
        let px = |v: i32| (v as f32 * s) as i32;
        let n = self.active().and_then(|k| self.charts.get(&k)).map_or(0, |c| c.studies.len().saturating_sub(1)).min(5) as i32;
        let top = px(8) + n * px(34);
        let own = if self.watch.page != 2 { rect((w - px(478)).max(0), px(8), px(470).min(w), (h - f - px(16)).max(10)) } else { rect(w - r + px(26), top, (r - px(26) - r * 2 / 5).max(10), (h - top - f - px(8)).max(10)) };
        [own, rect(l, t, (w - l).max(10), (h - t - f).max(10))]
    }
    fn look_at(&mut self, at: (f32, f32), zoom: f32) {
        (self.atlas.at, self.atlas.zoom) = (at, zoom.clamp(0.02, 4.0));
        self.solo = false;
        self.layout();
    }
    fn go_stop(&mut self, n: usize) {
        if n == 3 { return self.watch_page(2); }
        if self.watch.page != 0 { self.watch_page(0); }
        let (at, z) = self.stop_view(n);
        self.look_at(at, z);
    }
    pub fn atlas_wheel(&mut self, d: i32, x: i32, y: i32) {
        let (px, py) = self.on_plane(x, y);
        let (at, z) = self.view();
        let new = (z * 1.18f32.powf(d as f32 / 120.0)).clamp(0.02, 4.0);
        self.look_at((px + (at.0 - px) * z / new, py + (at.1 - py) * z / new), new);
    }
    fn chart_at(&self, x: i32, y: i32) -> Option<u32> {
        let n = (NAME * self.view().1 * sys::scale(self.main)).max(18.0 * sys::scale(self.main)) as i32;
        self.places().0.iter().find(|p| { let r = self.on_screen(p.1); rect(r.x, r.y - n, r.w, r.h + n).has(x, y) }).map(|p| p.0)
    }
    pub fn atlas_event(&mut self, e: &Ev) {
        if self.watch.page != 0 { return; }
        match *e {
            Ev::Wheel(d, x, y, _) => self.atlas_wheel(d, x, y),
            Ev::Down(Btn::L, x, y, _) => {
                let p = self.on_plane(x, y);
                self.atlas.drag = Some(match self.chart_at(x, y) { Some(k) => { if self.active() != Some(k) { self.activate(k); } Drag::Chart(k, p.0, p.1) } None => Drag::Ground(x, y) });
                sys::redraw(self.mdi);
            }
            Ev::Down(Btn::R, x, y, _) => { self.atlas.drag = Some(Drag::Pad(x, y)); self.open_pad(x, y); }
            Ev::Dbl(x, y, _) => if let Some(k) = self.chart_at(x, y) { self.activate(k); self.go_stop(2); } else { self.go_stop(0); },
            Ev::Move(x, y, _) => match self.atlas.drag {
                Some(Drag::Ground(a, b)) => {
                    let ((at, z), s) = (self.view(), sys::scale(self.main));
                    self.atlas.drag = Some(Drag::Ground(x, y));
                    if (a, b) != (x, y) { self.look_at((at.0 - (x - a) as f32 / z / s, at.1 - (y - b) as f32 / z / s), z); }
                }
                Some(Drag::Chart(k, a, b)) => {
                    let p = self.on_plane(x, y);
                    let Some(old) = self.places().0.iter().find(|x| x.0 == k).map(|x| x.1) else { return };
                    if self.charts[&k].spot[2] == 0.0 && (p.0 - a).abs().max((p.1 - b).abs()) * self.view().1 < 8.0 { return; }
                    self.atlas.drag = Some(Drag::Chart(k, p.0, p.1));
                    let (at, z) = self.view();
                    if let Some(c) = self.charts.get_mut(&k) { c.spot = [old[0] + p.0 - a, old[1] + p.1 - b, old[2], old[3]]; }
                    self.look_at(at, z);
                }
                Some(Drag::Pad(a, b)) => { let least = (24.0 * sys::scale(self.main)) as i32; self.point_pad(field(x - a, y - b, least)); }
                None => sys::set_cursor(if self.chart_at(x, y).is_some() { Cursor::Hand } else { Cursor::Arrow }),
            },
            Ev::Up(..) => match self.atlas.drag.take() {
                Some(Drag::Chart(k, ..)) => { let (at, z) = self.view(); if let Some(c) = self.charts.get_mut(&k).filter(|c| c.spot[2] > 0.0) { for v in &mut c.spot[..2] { *v = (*v / 25.0).round() * 25.0; } } self.look_at(at, z); }
                Some(Drag::Pad(..)) => if let Some(w) = self.pad_win() { sys::focus(w); },
                _ => {}
            },
            _ => {}
        }
    }
    pub fn atlas_key(&mut self, vk: u16, m: Mods) -> Option<bool> {
        if !self.tool.is_empty() { return None; }
        if m == (Mods { shift: true, ..Default::default() }) && (0x25..=0x28).contains(&vk) {
            let v = self.places().0;
            let mid = |p: &Place| (p[0] + p[2] / 2.0, p[1] + p[3] / 2.0);
            let from = v.iter().find(|x| Some(x.0) == self.active()).map(|x| mid(&x.1))?;
            let far = |p: (f32, f32)| { let (dx, dy) = (p.0 - from.0, p.1 - from.1); let (a, b) = match vk { 0x25 => (-dx, dy), 0x27 => (dx, dy), 0x26 => (-dy, dx), _ => (dy, dx) }; (a > 1.0 && b.abs() <= a * 1.5).then_some(a + b.abs() * 2.0) };
            let next = v.iter().filter_map(|x| Some((x.0, mid(&x.1), far(mid(&x.1))?))).min_by(|a, b| a.2.total_cmp(&b.2));
            if let Some((k, p, _)) = next { let z = self.view().1; self.activate(k); self.look_at(p, z); }
            return Some(true);
        }
        if m != Mods::default() { return None; }
        match vk {
            0x31..=0x34 => self.go_stop(vk as usize - 0x31),
            0x61..=0x64 => self.go_stop(vk as usize - 0x61),
            0x1b if self.watch.page != 0 => self.watch_page(0),
            13 => { self.solo ^= true; self.layout(); }
            _ => return None,
        }
        Some(true)
    }

    fn pad_win(&self) -> Option<Hwnd> { self.dlgs.iter().find(|d| matches!(d.1 .0, Dlg::Pad(_))).map(|d| *d.0) }
    pub fn close_pad(&mut self) { if let Some(w) = self.pad_win() { self.dlgs.remove(&w); sys::later(move || sys::destroy(w)); } }
    pub fn pad_open(&self, but: Hwnd) -> bool { self.pad_win().is_some_and(|w| w != but) }
    fn open_pad(&mut self, x: i32, y: i32) {
        self.close_pad();
        let ((w, h), s) = (sys::client(self.main), sys::scale(self.main));
        let (a, b) = (sys::to_screen(self.mdi, 0, 0), sys::to_screen(self.main, 0, 0));
        let size = ((980.0 * s) as i32, (252.0 * s) as i32);
        let q = rect((x + a.0 - b.0 - (225.0 * s) as i32).clamp(0, (w - size.0).max(0)), (y + a.1 - b.1 - (126.0 * s) as i32).clamp(0, (h - size.1).max(0)), size.0.min(w), size.1.min(h));
        let win = sys::create(af_ui::sys::Kind::Child, "", q, self.main);
        self.dlgs.insert(win, (Dlg::Pad(Pad { on: 4 }), Mem::default()));
        sys::show(win, Show::NoActivate);
        sys::raise(win);
        sys::redraw(win);
    }
    fn point_pad(&mut self, n: usize) {
        let Some(w) = self.pad_win() else { return };
        if let Some((Dlg::Pad(p), _)) = self.dlgs.get_mut(&w) { if p.on != n { p.on = n; sys::redraw(w); } }
    }

    pub fn paint_atlas(&mut self, c: &mut Canvas) {
        self.account(self.active());
        let mut mem = std::mem::take(&mut self.mem);
        let mut u = Ui::new(c, &mut mem, self.main);
        let (t, all, m) = (u.t, u.c.bounds(), self.atlas_margins());
        u.fill(all, t.bg);
        let foot = rect(0, all.h - m[3], all.w, m[3]);
        let mut jump = None;
        let mut find = std::mem::take(&mut self.atlas.find);
        let mut run = 0;
        if self.watch.page == 1 {
            let q = rect(0, 0, m[0], foot.y).inset(u.px(14));
            run = u.scope(1, |u| columns(u, self, q, &(0..funcs::GROUPS.len()).collect::<Vec<_>>(), 180));
        } else {
            run = u.scope(2, |u| self.paint_ladder(u, rect(0, 0, m[0], foot.y))).max(run);
            let side = rect(all.w - m[2], 0, m[2], foot.y);
            if self.stage.term != 0 { run = u.scope(3, |u| self.paint_term_pages(u, rect(m[0], 0, all.w - m[0], m[1]))).max(run); }
            else if self.watch.page == 2 { run = u.scope(4, |u| self.paint_detail(&mut find, u, side)).max(run); }
            else if side.w > 0 {
                let mut r = side;
                let map = r.bottom(u.px(190).min(r.h / 3));
                run = u.scope(5, |u| self.paint_now(u, r)).max(run);
                jump = u.scope(6, |u| self.paint_small(u, map));
            }
        }
        run = u.scope(7, |u| self.paint_foot_line(u, foot, &[("/", "Any function", funcs::LINE), ("1 to 4", "Zoom", 0), ("Shift+Arrows", "Next chart", 0), ("Right click", "Pad", 0)])).max(run);
        u.finish();
        self.mem = mem;
        self.atlas.find = find;
        if let Some(at) = jump { let z = self.view().1; self.look_at(at, z); }
        if run >= OWN { self.go_atlas(run); } else if (PAGE..PAGE + 10).contains(&run) { let p = (run - PAGE) as usize; self.watch_page(if p == self.watch.page { 0 } else { p }); } else if run >= crate::watch::OWN { self.go_watch(run); } else if run > 0 { self.go_lead(run); }
    }
    fn go_atlas(&mut self, run: u32) {
        if run < STUDY { return self.go_stop((run - STOP) as usize); }
        let Some(k) = self.active() else { return };
        let d = self.charts.get(&k).and_then(|c| Some(Dlg::study(k, c, c.studies.iter().position(|s| s.set.id == run - STUDY)?)));
        if let Some(d) = d { self.open_dlg(d); }
    }
    fn paint_ladder(&self, u: &mut Ui, mut r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small) = (Font { px: u.px(12), ..u.bold() }, Font { px: u.px(11), ..u.small() });
        u.fill(r, t.panel);
        u.c.text_in(r.top(u.px(28)), "Zoom", small, t.dim, Align::Center);
        let low = r.bottom(u.px(3 * 46 + 8));
        let step = (r.h / 4).min(u.px(92));
        let z = self.view().1;
        let on = if self.watch.page == 2 { 3 } else { (0..3).min_by(|a, b| { let f = |n: &usize| (self.stop_view(*n).1 / z).ln().abs(); f(a).total_cmp(&f(b)) }).unwrap_or(1) };
        for (i, n) in STOPS.iter().enumerate() {
            let y = r.y + i as i32 * step;
            if i < 3 { u.fill(rect(r.x + r.w / 2, y + u.px(28), u.px(2), step - u.px(30)), t.line); }
            let q = rect(r.x + u.px(3), y, r.w - u.px(6), u.px(26));
            if i == on { u.fill(q, t.accent); } else if u.over(q) { u.fill(q, t.hover); }
            u.c.text_in(q, n, b, if i == on { crate::lead::over(t.accent) } else { t.text }, Align::Center);
            if u.clicked(q) { run = STOP + i as u32; }
        }
        let mut low = low;
        for (n, id) in [("Find", funcs::LINE), ("Alerts", 33571), ("Replay", 32983)] {
            let q = low.top(u.px(46)).inset(u.px(3));
            u.fill(q, if u.over(q) { t.hover } else { t.raised });
            u.c.text_in(q, n, b, t.text, Align::Center);
            if u.clicked(q) { run = id; }
        }
        run
    }
    fn paint_small(&self, u: &mut Ui, r: Rect) -> Option<(f32, f32)> {
        let t = u.t;
        u.fill(r, t.panel);
        u.c.hline(r.x, r.r(), r.y, t.line);
        let (p, regions) = self.places();
        let whole = around(p.iter().map(|x| x.1).chain(regions.iter().map(|x| x.1)));
        let q = r.inset(u.px(8));
        let (at, z) = fit(whole, q.w as f32, q.h as f32);
        let on = |p: Place| { let x = ((p[0] - at.0) * z) as i32 + q.x + q.w / 2; let y = ((p[1] - at.1) * z) as i32 + q.y + q.h / 2; rect(x, y, ((p[2] * z) as i32).max(2), ((p[3] * z) as i32).max(2)) };
        for (k, p) in &p {
            let Some(c) = self.charts.get(k) else { continue };
            let z = on(*p);
            u.fill(z, tint(change(c), t.raised));
            if Some(*k) == self.active() { u.c.frame(z, t.text); }
        }
        let tiny = Font { px: u.px(10), ..u.small() };
        for (g, p) in &regions { let z = on(*p); if z.w > u.px(24) { u.c.text_in(rect(z.x, z.y, z.w, u.px(12)), MARKETS.get(*g).map_or("Other", |m| m.0), tiny, t.dim, Align::Left); } }
        let ((a, zoom), (w, h)) = (self.view(), self.atlas_size());
        let v = on([a.0 - w / zoom / 2.0, a.1 - h / zoom / 2.0, w / zoom, h / zoom]).and(r.inset(u.px(2)));
        u.c.frame(v, t.accent);
        u.c.frame(v.inset(1), t.accent);
        let i = u.inp();
        (i.down && r.has(i.mx, i.my) && u.m_focus() == 0).then(|| (at.0 + (i.mx - q.x - q.w / 2) as f32 / z, at.1 + (i.my - q.y - q.h / 2) as f32 / z)).filter(|p| (p.0 - a.0).abs() + (p.1 - a.1).abs() > 1.0 / z)
    }
    fn paint_detail(&self, find: &mut String, u: &mut Ui, r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        u.fill(r, t.bg);
        let mut r = r;
        let list = r.right(r.w * 2 / 5);
        u.fill(rect(list.x, list.y, u.px(1), list.h), t.line);
        run = u.scope(1, |u| self.paint_adds(u, rect(list.x + u.px(12), list.y + u.px(8), list.w - u.px(16), list.h - u.px(8)), find)).max(run);
        let Some(c) = self.active().and_then(|k| self.charts.get(&k)) else { return run };
        let open = self.dlgs.get(&self.stage.study).and_then(|d| match &d.0 { Dlg::Study(s) => StudyUi::of(s, c.key), _ => None });
        let dock = self.atlas_docks()[0];
        let (x, w) = (r.x + u.px(26), dock.w);
        let mut y = r.y + u.px(8);
        let wire = |u: &mut Ui, y: i32, col: Rgb| { u.fill(rect(r.x, y - u.px(1), u.px(26), u.px(2)), col); u.fill(rect(r.x, y - u.px(4), u.px(8), u.px(8)), col); };
        for s in c.studies.iter().filter(|s| Some(s.set.id) != open).take(if open.is_some() { 5 } else { 99 }) {
            let z = rect(x, y, w, u.px(28));
            if z.b() > r.b() { break; }
            let col = s.set.subs.first().map_or(t.accent, |q| q.color);
            wire(u, z.y + z.h / 2, if s.set.hide { t.line } else { col });
            u.fill(z, if u.over(z) { t.hover } else { t.panel });
            u.fill(rect(z.x + u.px(8), z.y + u.px(9), u.px(10), u.px(10)), col);
            u.c.text_in(rect(z.x + u.px(26), z.y, z.w - u.px(90), z.h), &s.name(), u.bold(), t.text, Align::Left);
            u.c.text_in(rect(z.x, z.y, z.w - u.px(8), z.h), &if s.set.hide { "Hidden".to_string() } else { format!("{} inputs", s.def.inputs.len()) }, u.small(), t.dim, Align::Right);
            if u.clicked(z) { run = STUDY + s.set.id; }
            y += u.px(34);
        }
        if open.is_some() { wire(u, dock.y + u.px(20), t.accent); u.c.frame(dock.inset(-u.px(2)), t.accent); }
        else if c.studies.is_empty() { u.c.text_in(rect(x, y, w, u.px(28)), "No indicators yet: choose one at the right", u.font(), t.dim, Align::Left); }
        run
    }
    fn paint_adds(&self, u: &mut Ui, mut r: Rect, find: &mut String) -> u32 {
        let (t, mut run) = (u.t, 0);
        u.c.text_in(r.top(u.px(28)), "Add to the chart", u.bold(), t.text, Align::Left);
        let q = r.top(u.px(28));
        let id = u.id("find");
        u.edit(id, q, find);
        if find.is_empty() { u.c.text_in(rect(q.x + u.px(8), q.y, q.w, q.h), "Find an indicator", u.small(), t.faint, Align::Left); }
        let g = self.watch.group[2].clamp(1, GROUPS.len()) - 1;
        let names: Vec<String> = GROUPS.iter().map(|x| x.to_string()).collect();
        if let Some(i) = u.menu(r.top(u.px(30)), &format!("{}  \u{25be}", if find.is_empty() { &names[g] } else { "All groups" }), &names) { find.clear(); run = crate::watch::OWN + 11 + i as u32; }
        let f = find.to_lowercase();
        let mut v: Vec<(usize, &str)> = self.lib.defs.iter().enumerate().filter(|(_, d)| if f.is_empty() { d.in_group(g) } else { f.split_whitespace().all(|w| d.name.to_lowercase().contains(w)) }).map(|(i, d)| (i, d.name.as_str())).collect();
        v.sort_by_key(|x| (!x.1.to_lowercase().starts_with(&f), x.1.to_lowercase()));
        let h = u.px(25);
        let id = u.id("list");
        let y0 = u.scroll(id, r, v.len() as i32 * h);
        r.right(u.px(12));
        let old = u.c.clip(r);
        for (i, (d, name)) in v.iter().enumerate() {
            let z = rect(r.x, r.y + i as i32 * h - y0, r.w, h);
            if z.b() < r.y || z.y > r.b() { continue; }
            if u.over(z) { u.fill(z, t.hover); }
            u.fill(rect(z.x + u.px(2), z.y + u.px(9), u.px(7), u.px(7)), t.line);
            u.c.text_in(rect(z.x + u.px(16), z.y, z.w - u.px(16), h), name, u.font(), t.text, Align::Left);
            if u.clicked(z) { run = crate::watch::OWN + 2000 + *d as u32; }
        }
        u.c.set_clip(old);
        run
    }
    pub fn paint_ground(&self, c: &mut Canvas) {
        if self.watch.page != 0 || self.solo { return; }
        let (t, s, all) = (THEME, sys::scale(self.main), c.bounds());
        let (_, z) = self.view();
        let px = |v: f32| (v * s) as i32;
        let f = |v: f32, w: i32| Font { face: "Segoe UI", px: (v * s) as i32, weight: w };
        let step = [125.0f32, 250.0, 500.0, 1000.0, 2000.0, 4000.0].into_iter().find(|v| v * z > 70.0).unwrap_or(8000.0);
        let (a, b) = (self.on_plane(0, 0), self.on_plane(all.w, all.h));
        let line = lerp(t.bg, t.line, 0.5);
        let mut x = (a.0 / step).floor() * step;
        while x < b.0 { let q = self.on_screen([x, 0.0, 1.0, 1.0]).x; c.fill(rect(q, 0, 1, all.h), line); x += step; }
        let mut y = (a.1 / step).floor() * step;
        while y < b.1 { let q = self.on_screen([0.0, y, 1.0, 1.0]).y; c.fill(rect(0, q, all.w, 1), line); y += step; }
        let (mut p, regions) = self.places();
        p.sort_by_key(|x| Some(x.0) == self.active());
        for (g, r) in &regions {
            let q = self.on_screen(*r);
            let cards = TILE.0 * z < LEAST;
            let (h, size) = if cards { (px(((REGION + NAME) * z).clamp(14.0, 60.0)), (52.0 * z).clamp(10.0, 24.0)) } else { (px(REGION * z), (30.0 * z).clamp(13.0, 30.0)) };
            let low = q.y + px((REGION + if cards { NAME } else { 0.0 }) * z);
            c.text_in(rect(q.x + px(4.0), low - h, q.w, h), MARKETS.get(*g).map_or("Other", |m| m.0), f(size, 700), lerp(t.bg, t.text, 0.6), Align::Left);
        }
        let drawn: Vec<u32> = self.atlas_rects().iter().map(|r| r.0).collect();
        for (k, p) in &p {
            let (Some(ch), q) = (self.charts.get(k), self.on_screen(*p)) else { continue };
            if q.and(rect(0, -px(30.0), all.w, all.h + px(60.0))).w <= 0 || q.b() < 0 || q.y > all.h + px(30.0) { continue; }
            let on = self.active() == Some(*k);
            let name = format!("{} {}", short(&ch.set.symbol), if ch.is_tpo() { "TPO".into() } else { ch.set.period().name() });
            let last = ch.s.bars.last().map_or(String::new(), |b| show(b.c as f64 * ch.set.tick, ch.set.format));
            let pc = change(ch);
            if on { for i in 1..=px(2.0).max(1) { c.frame(q.inset(-i), t.accent); } }
            if drawn.contains(k) {
                let h = px((NAME * z).clamp(18.0, 24.0));
                let l = rect(q.x, q.y - h, q.w, h - px(2.0));
                c.fill(rect(l.x, l.y + l.h / 2 - px(4.0), px(8.0), px(8.0)), if on { t.accent } else { t.dim });
                c.text_in(rect(l.x + px(14.0), l.y, l.w, l.h), &name, f(13.0, 700), t.text, Align::Left);
                if let Some(v) = pc { c.text_in(l, &format!("{last}   {v:+.2} %"), f(12.0, 400), if v < 0.0 { t.down } else { t.up }, Align::Right); }
                continue;
            }
            let back = tint(pc, t.panel);
            c.fill(q, back);
            if q.h > px(56.0) {
                let v = &ch.s.bars[ch.s.bars.len().saturating_sub(120)..];
                let (lo, hi) = v.iter().fold((i64::MAX, i64::MIN), |m, b| (m.0.min(b.c), m.1.max(b.c)));
                if v.len() > 1 && hi > lo {
                    let (top, h) = ((q.y + px(38.0)) as f32, (q.h - px(44.0)) as f32);
                    let pts: Vec<(f32, f32)> = v.iter().enumerate().map(|(i, b)| (q.x as f32 + 4.0 * s + i as f32 * (q.w as f32 - 8.0 * s) / (v.len() - 1) as f32, top + (hi - b.c) as f32 / (hi - lo) as f32 * h)).collect();
                    for l in pts.windows(2) { c.line(l[0].0, l[0].1, l[1].0, l[1].1, 1.2 * s, lerp(back, t.text, 0.55), 1.0); }
                }
            }
            if q.w < px(34.0) { continue; }
            let big = (q.w as f32 / s / 9.0).clamp(9.0, 13.0);
            let l = rect(q.x + px(5.0), q.y + px(2.0), q.w - px(10.0), px(18.0).min(q.h));
            let ink = crate::lead::over(back);
            let full = c.text_w(&name, f(big, 700)) <= l.w;
            c.text_in(l, &if full { name } else { short(&ch.set.symbol) }, f(big, 700), ink, Align::Left);
            if q.h >= px(36.0) { c.text_in(rect(l.x, l.b(), l.w, px(16.0)), &if l.w > px(110.0) { format!("{last}   {}", pc.map_or(String::new(), |v| format!("{v:+.2} %"))) } else { last }, f(big - 1.0, 400), lerp(back, ink, 0.8), Align::Left); }
        }
    }
}
fn tint(v: Option<f64>, back: Rgb) -> Rgb { v.map_or(back, |v| lerp(back, if v < 0.0 { THEME.down } else { THEME.up }, 0.12 + 0.5 * v.abs().min(1.0) as f32)) }

pub struct Pad { on: usize }
impl Pad {
    pub fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let (t, all) = (u.t, u.c.bounds());
        u.fill(all, t.panel);
        u.c.frame(all, t.accent);
        if u.eat(0x1b) { return false; }
        for (vk, n) in [(0x25u16, 3usize), (0x26, 1), (0x27, 5), (0x28, 7)] { if u.eat(vk) { self.on = n; } }
        let mut r = all.inset(u.px(4));
        let left = r.left(u.px(442).min(r.w / 2));
        r.left(u.px(12));
        let (w, h) = (left.w / 3, left.h / 3);
        let mut run = 0;
        let field = |u: &Ui, i: usize| rect(left.x + i as i32 % 3 * w, left.y + i as i32 / 3 * h, w - u.px(2), h - u.px(2));
        if let Some(i) = (0..9).find(|i| *i != 4 && u.over(field(u, *i))) { self.on = i; }
        for (i, g) in PAD.iter().enumerate() {
            let q = field(u, i);
            let on = self.on == i;
            u.fill(q, if i == 4 { t.bg } else if on { t.accent } else { t.raised });
            let ink = if on && i != 4 { crate::lead::over(t.accent) } else { t.text };
            let name = match g { 99 => a.active().and_then(|k| a.charts.get(&k)).map_or("No chart".into(), |c| short(&c.set.symbol)), 98 => "Find by name".into(), g => funcs::GROUPS[*g].0.to_string() };
            u.c.text_in(q, &name, u.bold(), ink, Align::Center);
            if i != 4 { let arrow = ["\u{2196}", "\u{2191}", "\u{2197}", "\u{2190}", "", "\u{2192}", "\u{2199}", "\u{2193}", "\u{2198}"][i]; u.c.text_in(rect(q.x + u.px(6), q.y + u.px(2), u.px(18), u.px(18)), arrow, u.small(), lerp(t.raised, ink, 0.6), Align::Left); }
            if *g == 98 && u.clicked(q) { run = funcs::LINE; }
        }
        match PAD[self.on.min(8)] {
            99 => { u.c.text_in(rect(r.x, r.y, r.w, u.px(26)), "Go in a direction", u.bold(), t.text, Align::Left); u.c.text_in(rect(r.x, r.y + u.px(28), r.w, u.px(22)), "Each one is a group of functions. A click on a function runs it, Esc closes.", u.font(), t.dim, Align::Left); }
            98 => u.c.text_in(rect(r.x, r.y, r.w, u.px(26)), "A click opens the line that finds everything by its name", u.font(), t.dim, Align::Left),
            g => run = u.scope(g as u64, |u| columns(u, a, r, &[g], 165)).max(run),
        }
        if run == 0 { return true; }
        a.back_to_chart();
        a.go_lead(run);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charts_of_a_market_stand_together_and_none_on_another() {
        let v: Vec<(u32, usize)> = (0..101).map(|i| (i, (i % 7) as usize)).collect();
        let (p, r) = spread(&v);
        assert_eq!((p.len(), r.len()), (101, 7));
        for (i, a) in p.iter().enumerate() {
            for b in &p[i + 1..] { assert!(a.1[0] + a.1[2] <= b.1[0] || b.1[0] + b.1[2] <= a.1[0] || a.1[1] + a.1[3] <= b.1[1] || b.1[1] + b.1[3] <= a.1[1], "{a:?} {b:?}"); }
            let g = r.iter().find(|r| r.0 == v.iter().find(|x| x.0 == a.0).unwrap().1).unwrap().1;
            assert!(a.1[0] >= g[0] && a.1[1] >= g[1] && a.1[0] + a.1[2] <= g[0] + g[2] && a.1[1] + a.1[3] <= g[1] + g[3]);
        }
        assert!(spread(&[]).0.is_empty());
    }
    #[test]
    fn a_direction_is_one_of_eight() {
        assert_eq!([(0, 0), (-50, 3), (50, -3), (4, -60), (2, 60), (-50, -50), (50, -45), (-40, 50), (50, 50)].map(|d| field(d.0, d.1, 24)), [4, 3, 5, 1, 7, 0, 2, 6, 8]);
    }
    #[test]
    fn symbols_find_their_market() {
        assert_eq!([market("ESH7-CME"), market("GCG7-COMEX"), market("BTCUSDT")].map(|m| MARKETS[m].0), ["Stock Indexes", "Metals", "Crypto"]);
        assert_eq!(market("XYZ"), MARKETS.len());
    }
}
