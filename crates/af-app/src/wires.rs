use crate::chart::{Def, Kind, Study};
use crate::dlg::Dlg;
use crate::focus::short;
use crate::funcs::{self, columns};
use crate::matrix::PAGE;
use crate::model::show;
use crate::{sys, App};
use af_ui::gfx::{lerp, Rgb};
use af_ui::sys::Mods;
use af_ui::{rect, Align, Canvas, Font, Rect, Ui};

const HEAD: i32 = 38;
const FOOT: i32 = 34;
const LIVE: i32 = 230;
const RULES: i32 = 166;
const COLS: [(i32, i32); 3] = [(14, 134), (176, 146), (350, 176)];
const BOXES: i32 = 556;
const LANE: i32 = 4;
const BARS: Rgb = 0x5aa9e6;
const STUDY: Rgb = 0xe2b030;
const RULE: Rgb = 0xf0825a;
const TRADE: Rgb = 0x3fc08c;
const OWN: u32 = (1 << 30) + (1 << 29) + (1 << 28) + (1 << 27);
const OPEN: u32 = OWN + 1000;
const BRING: u32 = OWN + 2000;
const ADD: u32 = OWN + 10_000;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Src { Bars(u32), Study(u32) }
enum Goal { Study(u32), Bars(u32), Rule, Nothing }

#[derive(Default)]
pub struct Wires {
    hold: Option<(Src, i32, i32, bool)>,
    fits: Option<Option<Src>>,
    find: String,
    fresh: bool,
}

fn tree(v: &[(u32, u32)]) -> Vec<(usize, i32)> {
    fn go(v: &[(u32, u32)], of: u32, depth: i32, out: &mut Vec<(usize, i32)>) {
        for (i, (id, base)) in v.iter().enumerate() {
            if out.iter().any(|o| o.0 == i) { continue; }
            if *base == of || of == 0 && !v.iter().any(|x| x.0 == *base) { out.push((i, depth)); go(v, *id, depth + 1, out); }
        }
    }
    let mut out = vec![];
    go(v, 0, 0, &mut out);
    for i in 0..v.len() { if !out.iter().any(|o| o.0 == i) { out.push((i, 0)); } }
    out
}
fn joins(v: &[(u32, u32)], from: u32, to: u32) -> bool {
    let mut at = from;
    for _ in 0..=v.len() {
        if at == to { return false; }
        at = v.iter().find(|x| x.0 == at).map_or(0, |x| x.1);
        if at == 0 { return true; }
    }
    false
}
fn reads(d: &Def) -> bool { !d.native }
fn wire(c: &mut Canvas, v: &[(i32, i32)], w: f32, col: Rgb) {
    for p in v.windows(2) { c.line(p[0].0 as f32, p[0].1 as f32, p[1].0 as f32, p[1].1 as f32, w, col, 1.0); }
}
fn plug(u: &mut Ui, x: i32, y: i32, col: Rgb) { let a = u.px(4); u.fill(rect(x - a, y - a, 2 * a, 2 * a), col); }
fn node(u: &mut Ui, r: Rect, name: &str, col: Rgb) -> Rect {
    let (t, f) = (u.t, Font { px: u.px(12), ..u.bold() });
    u.fill(r, t.panel);
    let h = rect(r.x, r.y, r.w, u.px(22).min(r.h));
    u.fill(h, col);
    let q = rect(h.x + u.px(8), h.y, h.w - u.px(12), h.h);
    u.c.text_in(q, name, f, crate::lead::over(col), Align::Left);
    rect(r.x + u.px(8), h.b(), r.w - u.px(16), r.h - h.h)
}

impl App {
    pub fn on_wires(&self) -> bool { self.set.look == 8 }
    fn wire_keys(&self) -> Vec<u32> { self.tiles().iter().map(|t| t.0).collect() }
    fn wire_sides(&self) -> (i32, i32, i32) {
        let (w, s) = (self.room().0, sys::scale(self.main));
        let px = |v: i32| (v as f32 * s) as i32;
        (if w > px(1500) { 0 } else { COLS[1].0 - COLS[0].0 }, if w > px(1200) { px(RULES) } else { 0 }, if w > px(1050) { px(LIVE) } else { 0 })
    }
    pub fn wire_margins(&self) -> [i32; 4] {
        let ((w, _), s) = (self.room(), sys::scale(self.main));
        let px = |v: i32| (v as f32 * s) as i32;
        let (cut, rules, live) = self.wire_sides();
        match self.watch.page {
            1 => [w * 3 / 5, px(HEAD), 0, px(FOOT)],
            2 => [(w * 11 / 20).max(px(480)), px(HEAD), 0, px(FOOT)],
            _ => [px(BOXES - cut), px(HEAD), rules + live, px(FOOT)],
        }
    }
    pub fn wire_docks(&self) -> [Rect; 2] {
        let ((w, h), [l, t, _, f], s) = (self.room(), self.wire_margins(), sys::scale(self.main));
        let x = ((COLS[1].1 + 2 * COLS[0].0 + 16) as f32 * s) as i32;
        [rect(x, t, (l - x - (22.0 * s) as i32).max(10), (h - t - f).max(10)), rect(0, t, w, (h - t - f).max(10))]
    }
    pub fn wire_rects(&self) -> Vec<(u32, Rect)> {
        let ((w, h), s) = (sys::client(self.mdi), sys::scale(self.main));
        let v = self.wire_keys();
        let Some(k) = self.active().filter(|k| v.contains(k)).or(v.first().copied()) else { return vec![] };
        let rest: Vec<u32> = v.iter().copied().filter(|q| *q != k).take(4).collect();
        let gap = (8.0 * s) as i32;
        if rest.is_empty() || self.watch.page != 0 || self.solo || h < (330.0 * s) as i32 { return vec![(k, rect(0, gap, w - gap, h - 2 * gap))]; }
        let (room, n) = (((rest.len() as i32 + 2) as f32 * LANE as f32 * s) as i32 + gap, rest.len() as i32);
        let (low, one) = (h * 7 / 20, w / n);
        std::iter::once((k, rect(0, gap, w - gap, h - low - room - gap))).chain(rest.iter().enumerate().map(|(i, q)| (*q, rect(i as i32 * one, h - low, one - gap, low - gap)))).collect()
    }
    fn lane(&self, i: usize, r: &[(u32, Rect)]) -> i32 {
        r[0].1.b() + ((r.len() - i) as f32 * LANE as f32 * sys::scale(self.main)) as i32 + (2.0 * sys::scale(self.main)) as i32
    }
    pub fn paint_wire_lanes(&self, c: &mut Canvas) {
        let (r, s) = (self.wire_rects(), sys::scale(self.main));
        for (i, (_, q)) in r.iter().enumerate().skip(1) {
            let (y, x) = (self.lane(i, &r), q.x + q.w / 2);
            wire(c, &[(0, y), (x, y), (x, q.y)], 2.0 * s, BARS);
            c.fill(rect(x - (4.0 * s) as i32, q.y - (6.0 * s) as i32, (8.0 * s) as i32, (6.0 * s) as i32), BARS);
        }
    }
    pub fn wire_key(&mut self, vk: u16, m: Mods) -> Option<bool> {
        if !self.tool.is_empty() { return None; }
        if m == (Mods { shift: true, ..Default::default() }) && (0x25..=0x28).contains(&vk) {
            let v = self.wire_keys();
            let i = self.active().and_then(|k| v.iter().position(|q| *q == k)).unwrap_or(0) as i32 + if vk < 0x27 { -1 } else { 1 };
            if let Some(k) = v.get(i.rem_euclid(v.len().max(1) as i32) as usize) { self.bring(*k); self.layout(); }
            return Some(true);
        }
        if m != Mods::default() { return None; }
        match vk {
            0x1b if self.wires.fits.is_some() => { self.wires.fits = None; sys::redraw(self.main); }
            0x1b if self.watch.page != 0 => self.watch_page(0),
            13 => { self.solo ^= true; self.layout(); }
            _ => return None,
        }
        Some(true)
    }
    fn wire_to(&mut self, k: u32, from: u32, to: u32) {
        let Some(c) = self.charts.get(&k) else { return };
        let at = |id: u32| c.studies.iter().find(|s| s.set.id == id);
        let Some(s) = at(to).filter(|s| reads(&s.def)) else { return };
        let (def, was, name) = (s.def.clone(), s.set.based_on, s.name());
        let src = at(from).map(|s| (s.set.region, s.name()));
        let home = self.lib.fresh(&def.id, to).map_or(1, |s| s.set.region);
        if was == from { return; }
        let Some(s) = self.charts.get_mut(&k).and_then(|c| c.studies.iter_mut().find(|s| s.set.id == to)) else { return };
        s.set.based_on = from;
        if home == 1 { s.set.region = src.as_ref().map_or(1, |x| x.0); }
        for (i, d) in def.inputs.iter().enumerate() {
            if d.kind == Kind::List && d.choices.len() == 11 && d.choices[0] == "Open" { if let Some(v) = s.set.inputs.get_mut(i) { *v = if from > 0 { 0.0 } else { d.def }; } }
        }
        self.after_studies(k);
        self.say(match src { Some((_, n)) => format!("{name} reads {n}"), None => format!("{name} reads the price") });
    }
    fn drop_wire(&mut self, src: Src, goal: Goal) {
        let Some(k) = self.active() else { return };
        match (src, goal) {
            (Src::Study(a), Goal::Study(b)) => { let v = self.wire_pairs(k); if joins(&v, a, b) { self.wire_to(k, a, b); } else { self.say("This would be a circle".to_string()); } }
            (Src::Bars(q), Goal::Study(b)) => if q == k { self.wire_to(k, 0, b); } else { self.copy_box(k, b, q); },
            (Src::Study(a), Goal::Bars(q)) => if q == k { self.wire_to(k, 0, a); } else { self.copy_box(k, a, q); },
            (Src::Study(a), Goal::Rule) => self.open_box(a),
            (src, Goal::Nothing) => { self.wires.fits = Some(Some(src)); self.wires.fresh = true; self.wires.find.clear(); }
            _ => {}
        }
    }
    fn wire_pairs(&self, k: u32) -> Vec<(u32, u32)> { self.charts.get(&k).map_or(vec![], |c| c.studies.iter().map(|s| (s.set.id, s.set.based_on)).collect()) }
    fn copy_box(&mut self, k: u32, id: u32, to: u32) {
        let Some(mut s) = self.charts.get(&k).and_then(|c| c.studies.iter().find(|s| s.set.id == id)).map(|s| s.set.clone()) else { return };
        let Some(c) = self.charts.get(&to) else { return };
        (s.id, s.based_on) = (c.next_id(), 0);
        s.marks.clear();
        let Some(s) = self.lib.open(s) else { return };
        let (name, c) = (s.name(), self.charts.get_mut(&to).unwrap());
        let text = format!("Added {name} to chart #{}", c.num);
        c.studies.push(s);
        self.after_studies(to);
        self.say(text);
    }
    fn open_box(&mut self, id: u32) {
        let Some(k) = self.active() else { return };
        let d = self.charts.get(&k).and_then(|c| Some(Dlg::study(k, c, c.studies.iter().position(|s| s.set.id == id)?)));
        if let Some(d) = d { if self.watch.page != 2 { self.watch_page(2); } self.open_dlg(d); }
    }
    fn go_wires(&mut self, run: u32) {
        match run {
            ADD.. => {
                let src = self.wires.fits.take().flatten();
                let k = match src { Some(Src::Bars(k)) => Some(k), _ => self.active() };
                let Some((k, d)) = k.zip(self.lib.defs.get((run - ADD) as usize).map(|d| d.id.clone())) else { return };
                if let (Some(id), Some(Src::Study(from))) = (self.add_study(k, &d), src) { self.wire_to(k, from, id); }
            }
            BRING.. => if let Some(k) = self.wire_keys().get((run - BRING) as usize) { let k = *k; self.bring(k); self.layout(); },
            OPEN.. => self.open_box(run - OPEN),
            OWN => { self.wires.fits = if self.wires.fits.is_some() { None } else { self.wires.fresh = true; Some(None) }; self.wires.find.clear(); if self.watch.page != 0 { self.watch_page(0); } }
            _ => {}
        }
        sys::redraw(self.main);
    }

    pub fn paint_wires(&mut self, c: &mut Canvas) {
        self.account(self.active());
        let mut me = std::mem::take(&mut self.wires);
        let mut mem = std::mem::take(&mut self.mem);
        let mut u = Ui::new(c, &mut mem, self.main);
        let (t, all, m) = (u.t, u.c.bounds(), self.wire_margins());
        u.fill(all, t.bg);
        let (head, foot) = (rect(0, 0, all.w, m[1]), rect(0, all.h - m[3], all.w, m[3]));
        let body = rect(0, head.b(), all.w, foot.y - head.b());
        let mut run = u.scope(1, |u| self.paint_wire_head(u, head, me.fits.is_some()));
        let (mut done, mut ticket, mut hide) = (None, None, None);
        if self.stage.term == 0 {
            let left = rect(0, body.y, m[0], body.h);
            match self.watch.page {
                1 => { let q = left.inset(u.px(14)); run = u.scope(2, |u| columns(u, self, q, &(0..funcs::GROUPS.len()).collect::<Vec<_>>(), 180)).max(run); }
                2 => run = u.scope(3, |u| self.paint_opened(u, left)).max(run),
                _ => {
                    if me.fits.is_some() { run = u.scope(4, |u| self.paint_fits(u, left, &mut me)).max(run); }
                    else { let r; (r, done, hide) = u.scope(5, |u| self.paint_boxes(u, left, &mut me)); run = r.max(run); }
                    let (_, rules, live) = self.wire_sides();
                    if rules > 0 { let r; (r, ticket) = u.scope(6, |u| self.paint_rules(u, rect(all.w - live - rules, body.y, rules, body.h))); run = r.max(run); }
                    if live > 0 { run = u.scope(7, |u| self.paint_now(u, rect(all.w - live, body.y, live, body.h))).max(run); }
                }
            }
        }
        run = u.scope(8, |u| self.paint_foot_line(u, foot, &[("/", "Any function", funcs::LINE), ("Enter", if self.solo { "All charts" } else { "This chart only" }, 0), ("Shift+Arrows", "Next chart", 0), ("", "New symbol", 32929)])).max(run);
        u.finish();
        self.mem = mem;
        self.wires = me;
        if let (Some(k), Some(v)) = (self.active(), ticket) { if let Some(c) = self.charts.get_mut(&k) { c.ticket.qty = v[0].max(1.0); (c.ticket.legs[0][1], c.ticket.legs[0][2]) = (v[1], v[2]); } self.redraw(k); }
        if let (Some(k), Some(id)) = (self.active(), hide) { if let Some(s) = self.charts.get_mut(&k).and_then(|c| c.studies.iter_mut().find(|s| s.set.id == id)) { s.set.hide ^= true; } self.after_studies(k); }
        if let Some((src, goal)) = done { self.drop_wire(src, goal); sys::redraw(self.main); }
        if run >= OWN { self.go_wires(run); } else if (PAGE..PAGE + 10).contains(&run) { let p = (run - PAGE) as usize; self.watch_page(if p == self.watch.page { 0 } else { p }); } else if run >= crate::watch::OWN { self.go_watch(run); } else if run > 0 { self.go_lead(run); }
    }
    fn paint_wire_head(&self, u: &mut Ui, r: Rect, adds: bool) -> u32 {
        let (t, mut run, b) = (u.t, 0, u.bold());
        u.fill(r, t.panel);
        if self.stage.term != 0 { return self.paint_term_pages(u, r); }
        let mut q = rect(r.x + u.px(14), r.y, r.w - u.px(28), r.h);
        let name = self.books.get(self.cur).map_or(String::new(), |b| b.name.clone());
        let w = u.c.text_w(&name, b) + u.px(24);
        u.c.text_in(q.left(w), &name, b, t.text, Align::Left);
        let mut btn = |u: &mut Ui, s: &str, on: bool, id: u32| {
            let z = q.left(u.c.text_w(s, b) + u.px(28)).inset(u.px(3));
            u.fill(z, if on { t.accent } else if u.over(z) { t.hover } else { t.raised });
            u.c.text_in(z, s, b, if on { crate::lead::over(t.accent) } else { t.text }, Align::Center);
            if u.clicked(z) { run = id; }
        };
        btn(u, "Add a box", adds, OWN);
        if self.watch.page != 0 { btn(u, "Back to the wiring", false, PAGE + self.watch.page as u32); }
        let c = self.active().and_then(|k| self.charts.get(&k));
        u.c.text_in(q, &c.map_or(String::new(), |c| format!("{}  {}", c.set.desc, c.set.period().name())), u.small(), t.dim, Align::Right);
        run
    }
    fn paint_boxes(&self, u: &mut Ui, r: Rect, me: &mut Wires) -> (u32, Option<(Src, Goal)>, Option<u32>) {
        let (t, mut run, mut hide) = (u.t, 0, None);
        let (small, b, num) = (u.small(), u.bold(), Font { px: u.px(12), ..u.num_font() });
        let cut = self.wire_sides().0;
        let every = self.wire_keys();
        let (Some(k), rects) = (self.active(), self.wire_rects()) else { return (0, None, None) };
        let room = ((r.h - u.px(40)) / u.px(34)).max(1) as usize;
        let mut v = every.clone();
        if v.len() > room { v.sort_by_key(|k| rects.iter().position(|r| r.0 == *k).unwrap_or(99)); v.truncate(room); }
        let place = |k: u32| BRING + every.iter().position(|q| *q == k).unwrap_or(0) as u32;
        let Some(c) = self.charts.get(&k) else { return (0, None, None) };
        let col = |u: &Ui, i: usize| (r.x + u.px(COLS[i].0 - cut), u.px(COLS[i].1));
        let (thick, gap) = (u.px(2) as f32, u.px(10));
        let mdi = self.wire_margins()[1];
        let (mx, my) = (u.inp().mx, u.inp().my);
        let mut syms: Vec<&str> = vec![];
        for q in v.iter().filter_map(|k| self.charts.get(k)) { if !syms.contains(&q.set.symbol.as_str()) { syms.push(&q.set.symbol); } }
        let high = |u: &Ui, n: usize| ((r.h - 2 * gap) / n.max(1) as i32 - gap).clamp(u.px(24), u.px(54));
        let (hb, hs) = (high(u, v.len()), high(u, syms.len()));
        let (x1, w1) = col(u, 1);
        let bars: Vec<(u32, Rect)> = v.iter().enumerate().map(|(i, k)| (*k, rect(x1, r.y + gap + i as i32 * (hb + gap), w1, hb))).collect();
        let (x0, w0) = col(u, 0);
        let data: Vec<Rect> = (0..syms.len()).map(|i| rect(x0, r.y + gap + i as i32 * (hs + gap), w0, hs)).collect();
        let order = tree(&self.wire_pairs(k));
        let (x2, w2) = col(u, 2);
        let each = ((r.h - gap) / order.len().max(1) as i32 - gap).clamp(u.px(44), u.px(76));
        let id = u.id("boxes");
        let area = rect(x2, r.y, r.r() - x2, r.h);
        let y0 = u.scroll(id, rect(x2, r.y, w2 + u.px(12), r.h), gap + order.len() as i32 * (each + gap));
        let studies: Vec<(&Study, Rect, i32)> = order.iter().enumerate().map(|(i, (s, d))| { let q = u.px(16) * (*d).min(5); (&c.studies[*s], rect(x2 + q, r.y + gap + i as i32 * (each + gap) - y0, w2 - q, each), *d) }).collect();
        if cut == 0 {
            for (i, (q, z)) in bars.iter().enumerate() {
                let Some(d) = self.charts.get(q).and_then(|c| syms.iter().position(|s| *s == c.set.symbol)).map(|i| data[i]) else { continue };
                let (a, e, x) = ((d.r(), d.y + d.h / 2), (z.x, z.y + z.h / 2), d.r() + (z.x - d.r()) / 2);
                wire(u.c, &[a, (x, a.1), (x, e.1), e], thick, t.dim);
                if i < 40 { plug(u, a.0, a.1, t.dim); plug(u, e.0, e.1, t.dim); }
            }
        }
        for (i, (q, tile)) in rects.iter().enumerate() {
            let Some(z) = bars.iter().find(|b| b.0 == *q).map(|b| b.1) else { continue };
            let y = if i == 0 { mdi + tile.b() - u.px(16) } else { mdi + self.lane(i, &rects) };
            let (a, x) = ((z.r(), z.y + z.h / 2), z.r() + u.px(5) + i as i32 * u.px(LANE));
            wire(u.c, &[a, (x, a.1), (x, y), (r.r(), y)], thick, BARS);
        }
        let from = bars.iter().find(|b| b.0 == k).map(|b| b.1);
        let (bus, tile) = (x2 + w2 + u.px(14), rects.first().map_or(r, |t| rect(0, mdi + t.1.y, 1, t.1.h)));
        let old = u.c.clip(rect(x1, r.y, r.r() - x1, r.h));
        for (i, (s, z, d)) in studies.iter().enumerate() {
            let y = z.y + z.h / 2;
            if *d == 0 {
                if let Some(f) = from { let x = f.r() + u.px(5); wire(u.c, &[(x, f.y + f.h / 2), (x, y), (z.x, y)], thick, BARS); }
            } else if let Some(p) = studies[..i].iter().rev().find(|p| p.0.set.id == s.set.based_on) {
                let x = p.1.x + u.px(7);
                wire(u.c, &[(x, p.1.b()), (x, y), (z.x, y)], thick, STUDY);
            }
            if s.set.hide { continue; }
            let e = y.clamp(tile.y + u.px(12), tile.b() - u.px(30));
            wire(u.c, &[(z.r(), y), (bus, y), (bus, e), (r.r(), e)], thick, STUDY);
        }
        u.c.set_clip(old);
        let held = me.hold.filter(|h| h.3).map(|h| h.0);
        let pairs = self.wire_pairs(k);
        let fits = |to: Option<&Study>, q: u32| match (held, to) {
            (Some(Src::Study(a)), Some(s)) => reads(&s.def) && joins(&pairs, a, s.set.id),
            (Some(Src::Bars(b)), Some(s)) => b != k || reads(&s.def) && s.set.based_on > 0,
            (Some(Src::Study(a)), None) => q != k || pairs.iter().any(|p| p.0 == a && p.1 > 0),
            _ => false,
        };
        let (mut goal, mut take) = (Goal::Nothing, None);
        if cut == 0 {
            for (s, z) in syms.iter().zip(&data) {
                let q = node(u, *z, &format!("{} trades", short(s)), t.text);
                let live = self.data.hubs.contains_key(*s);
                if q.h >= u.px(16) { u.c.text_in(q, if live { "from the feed" } else { "from the file" }, small, t.dim, Align::Left); }
                if u.clicked(*z) { if let Some(q) = v.iter().find(|k| self.charts.get(k).is_some_and(|c| c.set.symbol == **s)) { run = place(*q); } }
            }
        }
        for (q, z) in &bars {
            let Some(c) = self.charts.get(q) else { continue };
            let n = node(u, *z, &format!("{} {}", short(&c.set.symbol), if c.is_tpo() { "TPO".into() } else { c.set.period().name() }), if *q == k { BARS } else { lerp(t.panel, BARS, 0.55) });
            if n.h >= u.px(16) { u.c.text_in(n, &format!("{} bars", c.s.len()), small, t.dim, Align::Left); }
            plug(u, z.r(), z.y + z.h / 2, BARS);
            if fits(None, *q) { u.c.frame(*z, t.accent); u.c.frame(z.inset(1), t.accent); }
            let hot = rect(z.x, z.y, z.w + u.px(6), z.h);
            if hot.has(mx, my) { goal = Goal::Bars(*q); }
            if u.clicked(hot) { take = Some(Src::Bars(*q)); }
        }
        let old = u.c.clip(area);
        for (s, z, _) in &studies {
            if z.b() < r.y || z.y > r.b() { continue; }
            let y = z.y + z.h / 2;
            let mut q = node(u, *z, &s.name(), if s.set.hide { t.raised } else { STUDY });
            let line = s.set.subs.iter().take(s.def.subs.len()).enumerate().find(|(i, x)| x.in_values && x.style != 5 && !s.arr(*i).is_empty()).map(|(i, x)| (i, x.color));
            let what = q.top(u.px(20).min(q.h));
            let first = s.def.inputs.iter().zip(&s.set.inputs).enumerate().find(|(_, (d, _))| matches!(d.kind, Kind::Int | Kind::Num) && d.name.to_lowercase().contains("length")).map(|(i, (_, v))| format!("length {}", crate::matrix::said(&s.def, i, *v)));
            let value = line.and_then(|(i, _)| s.arr(i).iter().rev().copied().find(|v| *v != 0.0 && v.is_finite()));
            let value = value.map_or(String::new(), |v| show(v, crate::draw::fmt(c, s)));
            let w = u.c.text_w(&value, num) + u.px(6);
            u.c.text_in(rect(what.x, what.y, what.w - w, what.h), &if s.failed().is_some() { "stopped".into() } else if s.set.hide { "hidden".into() } else { first.unwrap_or_default() }, small, if s.failed().is_some() { t.down } else { t.dim }, Align::Left);
            u.c.text_in(what, &value, num, t.text, Align::Right);
            if let (Some((i, color)), true) = (line, q.h >= u.px(14)) {
                let a = s.arr(i);
                let v: Vec<f64> = a[a.len().saturating_sub(60)..].iter().copied().filter(|v| *v != 0.0 && v.is_finite()).collect();
                let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |m, v| (m.0.min(*v), m.1.max(*v)));
                if v.len() > 1 && hi > lo {
                    let (h, top) = ((q.h - u.px(6)) as f64, q.y as f64);
                    let p: Vec<(f32, f32)> = v.iter().enumerate().map(|(i, x)| (q.x as f32 + i as f32 * q.w as f32 / (v.len() - 1) as f32, (top + (hi - x) / (hi - lo) * h) as f32)).collect();
                    for l in p.windows(2) { u.c.line(l[0].0, l[0].1, l[1].0, l[1].1, 1.4, color, 1.0); }
                }
            }
            let out = rect(z.r() - u.px(3), y - u.px(9), u.px(18), u.px(18));
            plug(u, z.r(), y, if s.set.hide { t.dim } else { STUDY });
            plug(u, z.x, y, if s.set.based_on > 0 { STUDY } else { BARS });
            if fits(Some(s), k) { u.c.frame(*z, t.accent); u.c.frame(z.inset(1), t.accent); }
            if z.has(mx, my) { goal = Goal::Study(s.set.id); }
            if held.is_none() && out.has(mx, my) { u.c.frame(out, t.accent); }
            if held.is_none() && u.clicked(out) { hide = Some(s.set.id); } else if u.clicked(*z) { take = Some(Src::Study(s.set.id)); }
        }
        u.c.set_clip(old);
        if studies.is_empty() {
            u.c.text_in(rect(x2, r.y + gap, w2, u.px(24)), "No indicators yet", b, t.dim, Align::Left);
            u.c.text_in(rect(x2, r.y + gap + u.px(24), w2, u.px(20)), "Pull a wire out of the bars", small, t.dim, Align::Left);
        }
        if v.len() < every.len() { u.c.text_in(rect(x1, r.b() - u.px(24), w1, u.px(18)), &format!("and {} more", every.len() - v.len()), small, t.dim, Align::Left); }
        let hint = rect(r.x + u.px(14), r.b() - u.px(26), r.w - u.px(28), u.px(20));
        if bars.iter().map(|q| q.1).chain(studies.iter().map(|q| q.1)).all(|q| q.b() < hint.y) { u.c.text_in(hint, "Pull a wire from a box to another one, or to an empty place", small, t.faint, Align::Left); }
        if let Some(s) = take { me.hold = Some((s, mx, my, false)); }
        let mut done = None;
        if let Some((s, x, y, pulled)) = me.hold {
            let pulled = pulled || (mx - x).abs().max((my - y).abs()) > u.px(6);
            me.hold = Some((s, x, y, pulled));
            if pulled {
                let start = match s { Src::Bars(q) => bars.iter().find(|b| b.0 == q).map(|b| b.1), Src::Study(i) => studies.iter().find(|b| b.0.set.id == i).map(|b| b.1) };
                if let Some(z) = start { wire(u.c, &[(z.r(), z.y + z.h / 2), (mx, my)], 2.0 * thick, if matches!(s, Src::Bars(_)) { BARS } else { STUDY }); }
            }
            if u.inp().release || !u.inp().down {
                me.hold = None;
                let rules = self.wire_margins();
                let all = u.c.bounds();
                if rect(all.w - rules[2], r.y, self.wire_sides().1, r.h).has(mx, my) { goal = Goal::Rule; }
                let same = match (&goal, s) { (Goal::Study(a), Src::Study(b)) => *a == b, (Goal::Bars(a), Src::Bars(b)) => *a == b, _ => false };
                if !pulled { run = match s { Src::Study(i) => OPEN + i, Src::Bars(q) => place(q) }; }
                else if !same && (!matches!(goal, Goal::Nothing) || r.has(mx, my)) { done = Some((s, goal)); }
                u.again();
            }
        }
        (run, done, hide)
    }
    fn paint_fits(&self, u: &mut Ui, r: Rect, me: &mut Wires) -> u32 {
        let (t, mut run) = (u.t, 0);
        let mut r = r.inset(u.px(14));
        let src = me.fits.flatten();
        let of = |id: u32| self.active().and_then(|k| self.charts.get(&k)).and_then(|c| c.studies.iter().find(|s| s.set.id == id)).map_or(String::new(), |s| s.name());
        let mut v: Vec<(usize, &str)> = self.lib.defs.iter().enumerate().filter(|(_, d)| !matches!(src, Some(Src::Study(_))) || reads(d)).map(|(i, d)| (i, d.name.as_str())).collect();
        let big = Font { px: u.px(20), ..u.bold() };
        u.c.text_in(r.top(u.px(30)), if src.is_some() { "What fits this wire" } else { "Add a box" }, big, t.text, Align::Left);
        let text = match src {
            Some(Src::Study(i)) => format!("You hold {}. {} of {} indicators can read it.", of(i), v.len(), self.lib.defs.len()),
            Some(Src::Bars(k)) => format!("You hold the bars of {}. All {} indicators can read them.", self.charts.get(&k).map_or(String::new(), |c| short(&c.set.symbol)), v.len()),
            None => format!("{} indicators. A box is wired to the bars of the chart in use.", v.len()),
        };
        u.c.text_in(r.top(u.px(24)), &text, u.font(), t.dim, Align::Left);
        let mut q = r.top(u.px(32));
        let z = q.right(u.px(120));
        u.fill(z.inset(u.px(1)), if u.over(z) { t.hover } else { t.raised });
        u.c.text_in(z, if src.is_some() { "Drop the wire" } else { "Close" }, u.bold(), t.text, Align::Center);
        if u.clicked(z) { run = OWN; }
        q.right(u.px(8));
        let id = u.id("find");
        if std::mem::take(&mut me.fresh) { u.focus_end(id); }
        let enter = u.m_focus() == id && u.eat(13);
        if u.m_focus() == id && u.eat(0x1b) { run = OWN; }
        u.edit(id, q, &mut me.find);
        if me.find.is_empty() { u.c.text_in(rect(q.x + u.px(10), q.y, q.w, q.h), "Type a name", u.font(), t.faint, Align::Left); }
        r.top(u.px(8));
        let f = me.find.to_lowercase();
        v.retain(|x| f.split_whitespace().all(|w| x.1.to_lowercase().contains(w)));
        v.sort_by_key(|x| (!x.1.to_lowercase().starts_with(&f), x.1.to_lowercase()));
        if let (true, Some(x)) = (enter, v.first()) { run = ADD + x.0 as u32; }
        let h = u.px(26);
        let id = u.id("list");
        let y0 = u.scroll(id, r, (v.len() as i32 + 1) / 2 * h);
        r.right(u.px(12));
        let old = u.c.clip(r);
        for (i, (d, name)) in v.iter().enumerate() {
            let z = rect(r.x + i as i32 % 2 * r.w / 2, r.y + i as i32 / 2 * h - y0, r.w / 2 - u.px(6), h);
            if z.b() < r.y || z.y > r.b() { continue; }
            if u.over(z) { u.fill(z, t.hover); }
            plug(u, z.x + u.px(8), z.y + h / 2, STUDY);
            u.c.text_in(rect(z.x + u.px(20), z.y, z.w - u.px(20), h), name, u.font(), t.text, Align::Left);
            if u.clicked(z) { run = ADD + *d as u32; }
        }
        u.c.set_clip(old);
        run
    }
    fn paint_opened(&self, u: &mut Ui, r: Rect) -> u32 {
        let t = u.t;
        let Some(c) = self.active().and_then(|k| self.charts.get(&k)) else { return 0 };
        let on = self.dlgs.get(&self.stage.study).and_then(|d| match &d.0 { Dlg::Study(s) => s.of(c.key), _ => None });
        if self.stage.study == 0 { return self.paint_studies(u, r); }
        let mut run = 0;
        let s = c.studies.iter().find(|s| Some(s.set.id) == on);
        let (x, w, gap) = (r.x + u.px(COLS[0].0), u.px(COLS[1].1), u.px(12));
        let dock = self.wire_docks()[0];
        let mut boxes = vec![(BARS, format!("{} {}", short(&c.set.symbol), c.set.period().name()), format!("{} bars", c.s.len()), 0)];
        if let Some(b) = s.and_then(|s| c.studies.iter().find(|b| b.set.id == s.set.based_on)) { boxes.push((STUDY, b.name(), "is read instead of the price".into(), b.set.id)); }
        if let Some(s) = s { for (d, v) in s.def.inputs.iter().zip(&s.set.inputs).filter(|(d, v)| d.kind == Kind::Study && **v > 0.0) { if let Some(b) = c.studies.iter().find(|b| b.set.id == *v as u32) { boxes.push((STUDY, b.name(), d.name.clone(), b.set.id)); } } }
        for (i, (col, name, text, id)) in boxes.iter().enumerate() {
            let z = rect(x, r.y + gap + i as i32 * (u.px(54) + gap), w, u.px(54));
            wire(u.c, &[(z.r(), z.y + z.h / 2), (dock.x, z.y + z.h / 2)], u.px(2) as f32, *col);
            let q = node(u, z, name, *col);
            u.c.text_in(q, text, u.small(), t.dim, Align::Left);
            if *id > 0 && u.clicked(z) { run = OPEN + id; }
        }
        let y = r.y + r.h / 3;
        if s.is_some_and(|s| !s.set.hide) { wire(u.c, &[(dock.r(), y), (r.r(), y)], u.px(2) as f32, STUDY); plug(u, r.r() - u.px(4), y, STUDY); }
        let mut y = r.y + gap + boxes.len() as i32 * (u.px(54) + gap) + u.px(10);
        u.c.text_in(rect(x, y, w, u.px(22)), "Other boxes", u.bold(), t.accent, Align::Left);
        y += u.px(24);
        for b in c.studies.iter().filter(|b| Some(b.set.id) != on) {
            let z = rect(x, y, w, u.px(24));
            if z.b() > r.b() { break; }
            if u.over(z) { u.fill(z, t.hover); }
            plug(u, z.x + u.px(5), z.y + z.h / 2, STUDY);
            u.c.text_in(rect(z.x + u.px(16), z.y, z.w - u.px(16), z.h), &b.name(), u.font(), t.text, Align::Left);
            if u.clicked(z) { run = OPEN + b.set.id; }
            y += z.h;
        }
        run
    }
    fn paint_rules(&self, u: &mut Ui, r: Rect) -> (u32, Option<[f64; 3]>) {
        let (t, mut run, mut set) = (u.t, 0, None);
        let (small, b) = (u.small(), u.bold());
        let Some(c) = self.active().and_then(|k| self.charts.get(&k)) else { return (0, None) };
        let (x, w, gap, thick) = (r.x + u.px(10), r.w - u.px(26), u.px(18), u.px(2) as f32);
        let mid = x + w / 2;
        let mut y = r.y + u.px(10);
        let mut v: Vec<(String, &crate::model::Alert, u32)> = c.studies.iter().filter(|s| s.set.alert.active()).map(|s| (s.name(), &s.set.alert, OPEN + s.set.id)).collect();
        if c.set.alert.active() { v.insert(0, ("Chart".into(), &c.set.alert, 0)); }
        let more = v.len().saturating_sub(3);
        for (name, a, id) in v.iter().take(3) {
            let z = rect(x, y, w, u.px(84));
            wire(u.c, &[(r.x - u.px(8), y + u.px(40)), (x, y + u.px(40))], thick, STUDY);
            let mut q = node(u, z, &format!("Rule: {name}"), RULE);
            q.top(u.px(4));
            u.c.text_in(q.top(u.px(20)), &a.formula, b, t.text, Align::Left);
            u.c.text_in(q.top(u.px(18)), &if a.sound > 0 { format!("Sound {}, message", a.sound) } else { "Message".into() }, small, t.dim, Align::Left);
            u.c.text_in(q.top(u.px(16)), "On", small, t.up, Align::Left);
            if *id > 0 && u.clicked(z) { run = *id; }
            y = z.b() + u.px(8);
        }
        if v.is_empty() {
            let z = rect(x, y, w, u.px(64));
            let mut q = node(u, z, "Rule", lerp(t.panel, RULE, 0.5));
            q.top(u.px(3));
            u.c.text_in(q.top(u.px(18)), "None yet", b, t.text, Align::Left);
            u.c.text_in(q.top(u.px(16)), "Pull an indicator here", small, t.dim, Align::Left);
            y = z.b() + u.px(8);
        }
        if more > 0 { u.c.text_in(rect(x, y, w, u.px(18)), &format!("and {more} more"), small, t.dim, Align::Left); y += u.px(20); }
        if c.set.auto_trade && !v.is_empty() { wire(u.c, &[(mid, y - u.px(8)), (mid, y + gap)], thick, RULE); }
        y += gap - u.px(8);
        let z = rect(x, y, w, u.px(132));
        let mut q = node(u, z, "Order", TRADE);
        q.top(u.px(4));
        let mut e = [c.ticket.qty, c.ticket.legs[0][1], c.ticket.legs[0][2]];
        for (i, name) in ["Quantity", "Target", "Stop"].iter().enumerate() {
            let mut l = q.top(u.px(26));
            let f = l.right(u.px(64)).inset(u.px(1));
            u.c.text_in(l, name, small, if i > 0 && !c.ticket.attach { t.faint } else { t.dim }, Align::Left);
            let id = u.id(name);
            if u.num(id, f, &mut e[i], 1.0, (i == 0) as u8 as f64, 100_000.0) { set = Some(e); }
        }
        let l = q.top(u.px(22));
        if u.over(l) { u.fill(l, t.hover); }
        u.c.text_in(l, if c.ticket.attach { "Target and stop on" } else { "Target and stop off" }, small, if c.ticket.attach { t.up } else { t.dim }, Align::Left);
        if u.clicked(l) { run = crate::orders::KEYS + 47; }
        wire(u.c, &[(z.r(), z.y + z.h / 2), (r.r(), z.y + z.h / 2)], thick, TRADE);
        plug(u, z.r(), z.y + z.h / 2, TRADE);
        y = z.b() + gap;
        wire(u.c, &[(mid, z.b()), (mid, y)], thick, TRADE);
        let z = rect(x, y, w, u.px(92));
        let mut q = node(u, z, "Position", TRADE);
        q.top(u.px(4));
        let sym = c.trade_symbol();
        let p = self.trade.position(&sym).filter(|p| p.net_qty != 0);
        u.c.text_in(q.top(u.px(22)), &p.map_or("None".into(), |p| format!("{} {}", if p.net_qty > 0 { "Long" } else { "Short" }, p.net_qty.abs())), b, t.text, Align::Left);
        if let Some(p) = p {
            u.c.text_in(q.top(u.px(18)), &format!("at {}", show(p.avg_px * c.set.tick, c.set.format)), small, t.dim, Align::Left);
            u.c.text_in(q.top(u.px(24)), &format!("{:+.2}", p.open_pnl), Font { px: u.px(16), ..u.num_font() }, if p.open_pnl < 0.0 { t.down } else { t.up }, Align::Left);
        }
        (run, set)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_indicator_stands_below_the_one_it_reads() {
        let v = [(1, 0), (2, 0), (3, 1), (4, 3), (5, 9), (6, 7), (7, 6)];
        assert_eq!(tree(&v), [(0, 0), (2, 1), (3, 2), (1, 0), (4, 0), (5, 0), (6, 0)]);
    }
    #[test]
    fn a_wire_never_makes_a_circle() {
        let v = [(1, 0), (2, 1), (3, 2), (4, 0)];
        assert!(joins(&v, 4, 1) && joins(&v, 3, 4) && joins(&v, 1, 3));
        assert!(!joins(&v, 3, 1) && !joins(&v, 2, 1) && !joins(&v, 1, 1));
    }
}
