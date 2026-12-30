use crate::chart::{Chart, GROUPS};
use crate::dlg::Dlg;
use crate::events::{Event, KINDS};
use crate::focus::{short, trace};
use crate::funcs::{self, columns};
use crate::model::show;
use crate::{cmd, sys, App, THEME};
use af_core::Side;
use af_ui::gfx::lerp;
use af_ui::sys::Mods;
use af_ui::{rect, Align, Canvas, Font, Rect, Rgb, Ui};

const WALL: i32 = 60;
const HEAD: i32 = 36;
const FOOT: i32 = 46;
const SETTINGS: i32 = 500;
const PAGES: [&str; 4] = ["Events", "Functions", "Indicators", "Terminal"];
pub const OWN: u32 = 5_000_000;
const SELECT: u32 = OWN + 1_000_000;

#[derive(Default)]
pub struct Watch {
    pub page: usize,
    pub group: [usize; 3],
    pub sel: u64,
    pub wide: bool,
    show: bool,
}
struct Plan { a: i32, b: i32, book: i32, foot: i32 }
fn plan(w: i32, h: i32, s: f32, page: usize, wide: bool, settings: bool) -> Plan {
    let px = |v: i32| (v as f32 * s) as i32;
    if wide { return Plan { a: 0, b: 0, book: if w > px(900) { px(300) } else { 0 }, foot: 0 }; }
    let (a, b) = (px(204).min(w * 17 / 100), px(416).min(w * 27 / 100));
    let rest = w - a - b;
    Plan { a, b, book: if settings || page == 3 || rest < px(640) { 0 } else if rest < px(860) { px(180) } else { px(300) }, foot: if settings || page != 0 || h < px(620) { 0 } else { (h - px(WALL + HEAD + FOOT)) * 2 / 5 } }
}

impl App {
    pub fn watching(&self) -> bool { self.set.look == 3 }
    fn plan(&self) -> Plan {
        let (w, h) = self.room();
        plan(w, h, sys::scale(self.main), self.watch.page, self.watch.wide, self.stage.study != 0)
    }
    pub fn watch_margins(&self) -> [i32; 4] {
        let (p, s) = (self.plan(), sys::scale(self.main));
        let px = |v: i32| (v as f32 * s) as i32;
        [p.a + p.b + if self.stage.study != 0 { px(SETTINGS).min((self.room().0 - p.a - p.b) / 2) } else { 0 }, px(WALL + HEAD), p.book, px(FOOT) + p.foot]
    }
    pub fn watch_docks(&self) -> [Rect; 2] {
        let ((w, h), s, p, [l, t, _, b]) = (self.room(), sys::scale(self.main), self.plan(), self.watch_margins());
        let x = p.a + p.b;
        let top = (WALL as f32 * s) as i32;
        [rect(x, t, (l - x).max(10), (h - t - b).max(10)), rect(p.a, top, (w - p.a).max(10), (h - top).max(10))]
    }
    pub fn watch_page(&mut self, page: usize) {
        if page == 3 && self.stage.term == 0 { self.watch.page = 3; self.watch.wide = false; return self.open_term(); }
        if page != 3 && self.stage.term != 0 { let w = self.stage.term; sys::later(move || sys::destroy(w)); }
        if page == 1 && !self.watching() && self.stage.study != 0 { let w = self.stage.study; self.save_dlg(w); sys::later(move || sys::destroy(w)); }
        (self.watch.page, self.watch.wide) = (page, false);
        self.layout();
    }
    fn events_shown(&self) -> Vec<&Event> {
        let g = self.watch.group[0];
        self.events.v.iter().rev().filter(|e| if g == 0 { !self.set.quiet.contains(&e.kind) } else { e.kind == g - 1 }).collect()
    }
    fn event_on(&self) -> Option<&Event> { self.events.v.iter().find(|e| e.id == self.watch.sel) }
    fn go_event(&mut self, id: u64) {
        let Some(e) = self.events.v.iter().find(|e| e.id == id).cloned() else { return };
        self.watch.sel = id;
        self.watch.show = true;
        let Some(c) = self.charts.get(&e.chart) else { return sys::redraw(self.main) };
        if c.min { self.charts.get_mut(&e.chart).unwrap().min = false; }
        self.activate(e.chart);
        if let Some(c) = self.charts.get_mut(&e.chart) {
            let (n, sp) = (c.s.len() as f32, (c.look.spacing * sys::scale(c.win)).max(0.05));
            let (at, room) = (n - 1.0 - c.index_of(e.ts - 1) as f32, c.lay.plot.w as f32 / sp);
            if at < room * 0.7 { c.look.to_end(c.set.lock_fill); } else if !c.is_tpo() { c.look.set_pos(at - room * 0.3); }
        }
        self.redraw(e.chart);
    }
    fn next_event(&mut self, by: i64) {
        let v = self.events_shown();
        if v.is_empty() { return; }
        let k = v.iter().position(|e| e.id == self.watch.sel).map_or(0, |k| (k as i64 + by).clamp(0, v.len() as i64 - 1) as usize);
        let id = v[k].id;
        self.go_event(id);
    }
    pub fn watch_key(&mut self, vk: u16, m: Mods) -> Option<bool> {
        if m.shift && !m.ctrl && !m.alt && (0x25..=0x28).contains(&vk) { return Some(false); }
        if m != Mods::default() || !self.tool.is_empty() { return None; }
        match vk {
            0x4a => self.next_event(1),
            0x4b => self.next_event(-1),
            13 => { self.watch.wide ^= true; self.layout(); }
            0x1b if self.watch.wide || self.watch.page != 0 => self.watch_page(0),
            _ => return None,
        }
        Some(true)
    }
    pub fn event_mark(&self, k: u32) -> Option<(i64, i64, String)> {
        let e = self.event_on().filter(|e| self.watching() && e.chart == k && self.watch.page == 0)?;
        Some((e.ts, e.px, crate::news::clock(e.ts, self.charts.get(&k)?.s.opts.sess.zone, e.ts)))
    }
    pub fn go_watch(&mut self, run: u32) {
        if run >= SELECT { return self.go_event((run - SELECT) as u64); }
        let n = run - OWN;
        match n {
            1..=4 => self.watch_page(n as usize - 1),
            10..=99 => { let p = self.watch.page.min(2); self.watch.group[p] = n as usize - 10; sys::redraw(self.main); }
            100 => { self.watch.wide ^= true; self.layout(); }
            101 => self.next_event(1),
            102 => self.next_event(-1),
            103 => if let Some(k) = self.event_on().map(|e| e.kind) {
                if self.set.quiet.contains(&k) { self.set.quiet.retain(|q| *q != k); } else { self.set.quiet.push(k); }
                self.save_settings();
                self.say(format!("{} {} the list of all events", KINDS[k], if self.set.quiet.contains(&k) { "left" } else { "came back to" }));
            },
            1000..=1999 => if let Some(k) = self.active() { if let Some(c) = self.charts.get(&k) { if (n as usize - 1000) < c.studies.len() { let d = Dlg::study(k, c, n as usize - 1000); self.open_dlg(d); } } },
            2000.. => if let (Some(k), Some(d)) = (self.active(), self.lib.defs.get(n as usize - 2000).map(|d| (d.id.clone(), d.name.clone()))) { if self.column_of(k).into_iter().fold(false, |ok, q| self.add_study(q, &d.0).is_some() || ok) { self.watch.group[2] = 0; self.say(format!("Added {}", d.1)); } },
            _ => {}
        }
    }

    pub fn paint_watch(&mut self, c: &mut Canvas) {
        self.account(self.active());
        let mut mem = std::mem::take(&mut self.mem);
        let mut u = Ui::new(c, &mut mem, self.main);
        let (t, p) = (u.t, self.plan());
        let mut a = u.c.bounds();
        u.fill(a, t.bg);
        let q = a.top(u.px(WALL));
        let mut run = self.paint_wall(&mut u, q);
        if p.a > 0 {
            let q = a.left(p.a);
            run = u.scope(1, |u| self.paint_groups(u, q)).max(run);
        }
        if self.stage.term == 0 {
            if p.b > 0 {
                let q = a.left(p.b);
                run = u.scope(2, |u| self.paint_middle(u, q)).max(run);
                u.c.vline(a.x, a.y, a.b(), t.line);
            }
            let q = a.top(u.px(HEAD));
            self.paint_title(&mut u, q);
            let q = a.bottom(u.px(FOOT));
            run = self.paint_actions(&mut u, q).max(run);
            if p.book > 0 { let q = a.right(p.book); self.paint_book(&mut u, q); }
            if p.foot > 0 { let q = a.bottom(p.foot); self.paint_foot(&mut u, q); }
        }
        u.finish();
        self.mem = mem;
        self.watch.show = false;
        if run >= OWN { self.go_watch(run); } else if run > 0 { self.go_lead(run); }
    }
    fn paint_wall(&self, u: &mut Ui, mut r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small, tiny) = (u.bold(), u.small(), Font { px: u.px(10), ..u.small() });
        u.fill(r, t.panel);
        u.c.hline(r.x, r.r(), r.b() - 1, t.line);
        let mut q = r.right(u.px(216));
        q.left(u.px(10));
        q.right(u.px(10));
        let all: Vec<&Chart> = self.books.iter().flat_map(|b| &b.charts).filter_map(|k| self.charts.get(k)).collect();
        let pl = self.trade.today(&self.set) + 0.0;
        let mut z = rect(q.x, q.y + u.px(3), q.w, u.px(18));
        u.c.text_in(z, crate::audit::stamp().split(' ').nth(1).unwrap_or(""), b, t.text, Align::Right);
        u.c.text_in(z, &format!("{} charts watched", all.len()), b, t.text, Align::Left);
        z.y += u.px(18);
        u.c.text_in(z, &format!("{pl:+.2}"), b, if pl > 0.0 { t.up } else if pl < 0.0 { t.down } else { t.dim }, Align::Right);
        u.c.text_in(z, "brighter is newer", small, t.dim, Align::Left);
        z.y += u.px(17);
        let (col, text) = self.link_state();
        u.c.text_in(z, &text, small, col, Align::Left);
        u.c.text_in(z, if self.set.locked { "locked" } else if self.trade.replay { "SIM, replay" } else { "SIM" }, small, t.dim, Align::Right);
        if all.is_empty() { return 0; }
        let rows = if (r.w - u.px(4)) / (all.len().div_ceil(2) as i32) < u.px(20) { 3 } else { 2 };
        let per = (all.len().div_ceil(rows) as i32).max(20);
        let (gap, w) = (u.px(2).max(1), (r.w - u.px(4)) / per);
        let h = (r.h - u.px(4)) / rows as i32;
        let same = |c: &Chart| (c.set.symbol.clone(), c.set.period().name());
        let mut newest = std::collections::HashMap::new();
        for e in &self.events.v { if let Some(c) = self.charts.get(&e.chart) { newest.insert(same(c), e.ts); } }
        let (now, on) = (self.events.now(), self.active());
        for (i, c) in all.iter().enumerate() {
            let z = rect(r.x + u.px(3) + i as i32 % per * w, r.y + u.px(2) + i as i32 / per * h, (w - gap).max(3), h - gap);
            let age = newest.get(&same(c)).map(|t| (now - t).max(0) as f32 / 60e9);
            let v = age.map_or(0.0, |m| (1.0 - (1.0 + m).ln() / 5.0).clamp(0.12, 1.0));
            let back = lerp(t.raised, t.accent, v);
            u.fill(z, if u.over(z) { lerp(back, t.text, 0.2) } else { back });
            let ink = if v > 0.35 { crate::lead::over(back) } else { t.text };
            let name = rect(z.x, z.y + u.px(1), z.w, if rows == 2 { z.h / 2 } else { z.h - u.px(2) });
            let f = if z.w < u.px(18) { Font { px: u.px(8), ..tiny } } else if z.w < u.px(30) { tiny } else { small };
            let s = short(&c.set.symbol);
            let mut f = f;
            while f.px > u.px(7) && u.c.text_w(&s, f) > name.w { f.px -= 1; }
            u.c.text_in(name, &s, f, ink, Align::Center);
            if rows == 2 {
                u.c.text_in(rect(z.x, z.y + z.h / 2, z.w, z.h / 2 - u.px(1)), &kind(c), tiny, lerp(back, ink, 0.75), Align::Center);
            }
            if on == Some(c.key) { u.c.frame(z, t.text); u.c.frame(z.inset(1), t.text); }
            if u.clicked(z) { run = 2_000_000 + c.key; }
        }
        run
    }
    fn paint_groups(&mut self, u: &mut Ui, mut r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        u.fill(r, t.panel);
        u.c.vline(r.r() - 1, r.y, r.b(), t.line);
        let (b, small, f) = (u.bold(), u.small(), u.font());
        let page = if self.stage.term != 0 { 3 } else { self.watch.page.min(2) };
        let mut nav = r.bottom(u.px(4 * 36 + 8));
        for (i, n) in PAGES.iter().enumerate() {
            let mut q = nav.top(u.px(36)).inset(u.px(2));
            q.x += u.px(4);
            q.w -= u.px(8);
            let on = i == page;
            u.fill(q, if on { t.accent } else if u.over(q) { t.hover } else { t.raised });
            u.c.text_in(rect(q.x + u.px(10), q.y, q.w, q.h), n, b, if on { crate::lead::over(t.accent) } else { t.text }, Align::Left);
            if u.clicked(q) { run = OWN + 1 + i as u32; }
        }
        let mut items: Vec<(String, String, u32)> = vec![];
        match page {
            0 => {
                let quiet = |k: usize| self.set.quiet.contains(&k);
                items.push(("All events".into(), self.events.v.iter().filter(|e| !quiet(e.kind)).count().to_string(), 10));
                for (k, n) in KINDS.iter().enumerate() { let c = self.events.v.iter().filter(|e| e.kind == k).count(); items.push((n.to_string(), if quiet(k) { format!("quiet {c}") } else { c.to_string() }, 11 + k as u32)); }
            }
            1 => for (k, g) in funcs::GROUPS.iter().enumerate() { items.push((g.0.into(), g.1.len().to_string(), 10 + k as u32)); },
            2 => {
                let c = self.active().and_then(|k| self.charts.get(&k));
                items.push((c.map_or("No chart".into(), |c| format!("On {} {}", short(&c.set.symbol), kind(c))), c.map_or(0, |c| c.studies.len()).to_string(), 10));
                for (k, g) in GROUPS.iter().enumerate() { items.push((g.to_string(), self.lib.defs.iter().filter(|d| d.in_group(k)).count().to_string(), 11 + k as u32)); }
            }
            _ => for (i, n) in self.term_pages().into_iter().enumerate() { items.push((n, String::new(), funcs::TERM + i as u32)); },
        }
        r.top(u.px(8));
        for (n, c, id) in items {
            let mut q = r.top(u.px(33));
            if q.h < u.px(20) { break; }
            q.x += u.px(4);
            q.w -= u.px(9);
            q.h -= 1;
            let on = page < 3 && id == 10 + self.watch.group[page] as u32;
            if on { u.fill(q, t.text); } else if u.over(q) { u.fill(q, t.hover); }
            let (ink, dim) = if on { (t.panel, t.panel) } else { (t.text, t.dim) };
            let w = u.c.text_w(&c, small) + u.px(10);
            u.c.text_in(rect(q.x + u.px(8), q.y, q.w - w - u.px(8), q.h), &n, if on { b } else { f }, ink, Align::Left);
            u.c.text_in(rect(q.x, q.y, q.w - u.px(8), q.h), &c, small, dim, Align::Right);
            if u.clicked(q) { run = if id >= funcs::TERM { id } else { OWN + id }; }
        }
        if page == 1 {
            let q = r.top(u.px(30));
            if q.h > u.px(20) { u.c.text_in(rect(q.x + u.px(12), q.y, q.w, q.h), "Menus", b, t.dim, Align::Left); }
            let subs = sys::menu_popups(self.menu);
            for (i, m) in cmd::items_top().iter().enumerate() {
                let q = r.top(u.px(27));
                if q.h < u.px(20) { break; }
                if u.over(q) { u.fill(rect(q.x + u.px(4), q.y, q.w - u.px(9), q.h), t.hover); }
                let name = match *m { "CB" => "Chartbooks".into(), "CW" => "Charts".into(), m => m.replace('&', "") };
                u.c.text_in(rect(q.x + u.px(12), q.y, q.w, q.h), &name, f, t.text, Align::Left);
                if u.clicked(q) { if let Some(p) = subs.get(i).copied().filter(|p| *p != 0) { let (x, y) = u.to_screen(q.r(), q.y); let w = self.main; sys::later(move || sys::track_kept(w, p, x, y)); } }
            }
        }
        run
    }
    fn paint_middle(&mut self, u: &mut Ui, mut r: Rect) -> u32 {
        let t = u.t;
        let (b, small, f) = (u.bold(), u.small(), u.font());
        let page = self.watch.page.min(2);
        let mut q = r.top(u.px(HEAD));
        u.c.hline(q.x, q.r(), q.b() - 1, t.line);
        q = rect(q.x + u.px(12), q.y, q.w - u.px(24), q.h);
        let g = self.watch.group[page];
        let (title, note) = match page { 0 => (if g == 0 { "Newest first".to_string() } else { KINDS[g - 1].into() }, "J and K go on"), 1 => (funcs::GROUPS[g.min(6)].0.into(), "Space finds by name"), _ => (if g == 0 { "On this chart".into() } else { GROUPS[g - 1].into() }, "Space finds by name") };
        u.c.text_in(q, &title, b, t.text, Align::Left);
        u.c.text_in(q, note, small, t.dim, Align::Right);
        if page == 1 { let q = rect(r.x + u.px(12), r.y + u.px(4), r.w - u.px(12), r.h); return columns(u, self, q, &[g.min(6)], 380); }
        let mut run = 0;
        if page == 0 {
            let now = self.events.now();
            let v = self.events_shown();
            if v.is_empty() { u.c.text_in(r.top(u.px(60)), "Nothing happened yet", f, t.dim, Align::Center); return 0; }
            let rh = u.px(50);
            let id = u.id("events");
            if self.watch.show { if let Some(k) = v.iter().position(|e| e.id == self.watch.sel) { let (y, at) = (k as i32 * rh, u.m.scroll_at(id)); if y < at { u.m.scroll_to(id, y); } else if y + rh > at + r.h { u.m.scroll_to(id, y + rh - r.h); } } }
            let y0 = u.scroll(id, r, v.len() as i32 * rh);
            let old = u.c.clip(r);
            for (k, e) in v.iter().enumerate().skip((y0 / rh) as usize).take((r.h / rh) as usize + 2) {
                let q = rect(r.x, r.y + k as i32 * rh - y0, r.w - u.px(9), rh);
                let on = e.id == self.watch.sel;
                let ink = if on { crate::lead::over(t.accent) } else { t.text };
                let dim = if on { ink } else { t.dim };
                if on { u.fill(rect(q.x, q.y, q.w, q.h - 1), t.accent); } else { if u.over(q) { u.fill(rect(q.x, q.y, q.w, q.h - 1), t.hover); } u.c.hline(q.x, q.r(), q.b() - 1, lerp(t.bg, t.line, 0.5)); }
                let c = self.charts.get(&e.chart);
                let top = rect(q.x + u.px(12), q.y + u.px(5), q.w - u.px(12), u.px(20));
                u.c.text_in(top, &crate::news::clock(e.ts, self.set.zone, now), small, dim, Align::Left);
                let name = c.map_or(if e.kind == 5 { "News".into() } else { String::new() }, |c| short(&c.set.symbol));
                let x = q.x + u.px(76);
                u.c.text_in(rect(x, top.y, q.w, top.h), &name, b, ink, Align::Left);
                let nw = u.c.text_w(&name, b);
                let line = if q.w > u.px(320) { u.px(84) } else { u.px(8) };
                let price = self.event_price(e);
                let pw = u.c.text_w(&price, small) + u.px(6);
                if let Some(c) = c { let x = x + nw + u.px(7); u.c.text_in(rect(x, top.y, (q.r() - line - pw - x).max(0), top.h), &c.set.period().name(), small, dim, Align::Left); }
                u.c.text_in(rect(q.x, top.y, q.w - line, top.h), &price, small, ink, Align::Right);
                for i in 0..5 { u.fill(rect(q.x + u.px(12 + 8 * i), q.y + u.px(31), u.px(6), u.px(8)), if i < e.weight as i32 { if on { ink } else { t.accent } } else { lerp(if on { t.accent } else { t.bg }, dim, 0.3) }); }
                u.c.text_in(rect(x, q.y + u.px(25), q.r() - line - x, u.px(20)), &e.text, f, ink, Align::Left);
                if let Some(c) = c.filter(|c| line > u.px(8) && c.s.bars.len() >= 10) { let n = c.s.bars.len(); let v: Vec<i64> = c.s.bars[n.saturating_sub(44)..].iter().map(|b| b.c).collect(); let up = v.last() >= v.first(); trace(u.c, rect(q.r() - u.px(76), q.y + u.px(10), u.px(66), rh - u.px(20)), &v, if on { ink } else if up { t.up } else { t.down }, u.s); }
                if u.clicked(q) { run = SELECT + e.id as u32; }
            }
            u.c.set_clip(old);
            return run;
        }
        self.paint_studies(u, r)
    }
    pub fn paint_studies(&self, u: &mut Ui, mut r: Rect) -> u32 {
        let (t, g, mut run) = (u.t, self.watch.group[2], 0);
        let (b, small, f) = (u.bold(), u.small(), u.font());
        let c = self.active().and_then(|k| self.charts.get(&k));
        let rows: Vec<(String, String, Option<Rgb>, u32)> = if g == 0 {
            c.map_or(vec![], |c| c.studies.iter().enumerate().map(|(i, s)| (s.name(), if s.set.hide { "Hidden".into() } else { "Shown".into() }, s.set.subs.first().map(|q| q.color), 1000 + i as u32)).collect())
        } else {
            let mut v: Vec<_> = self.lib.defs.iter().enumerate().filter(|(_, d)| d.in_group(g - 1)).map(|(i, d)| (d.name.clone(), String::new(), None, 2000 + i as u32)).collect();
            v.sort_by(|a, b| a.0.cmp(&b.0));
            v
        };
        if rows.is_empty() { u.c.text_in(r.top(u.px(60)), "Choose a group at the left to add one", f, t.dim, Align::Center); return 0; }
        let rh = u.px(if g == 0 { 40 } else { 28 });
        let id = u.id(&format!("list{g}"));
        let y0 = u.scroll(id, r, rows.len() as i32 * rh);
        let old = u.c.clip(r);
        let open = self.stage_study();
        for (k, (n, note, col, id)) in rows.iter().enumerate().skip((y0 / rh) as usize).take((r.h / rh) as usize + 2) {
            let q = rect(r.x, r.y + k as i32 * rh - y0, r.w - u.px(9), rh);
            let on = g == 0 && open.is_some() && open == c.and_then(|c| c.studies.get(k)).map(|s| s.set.id);
            if on { u.fill(q, t.accent); } else if u.over(q) { u.fill(q, t.hover); }
            let ink = if on { crate::lead::over(t.accent) } else { t.text };
            u.c.hline(q.x, q.r(), q.b() - 1, lerp(t.bg, t.line, 0.5));
            match col { Some(c) => u.fill(rect(q.x + u.px(12), q.y + (rh - u.px(12)) / 2, u.px(12), u.px(12)), *c), None => u.c.text_in(rect(q.x + u.px(14), q.y, u.px(20), rh), "+", b, t.accent, Align::Left) }
            u.c.text_in(rect(q.x + u.px(34), q.y, q.w - u.px(100), rh), n, if g == 0 { b } else { f }, ink, Align::Left);
            u.c.text_in(rect(q.x, q.y, q.w - u.px(8), rh), note, small, if on { ink } else { t.dim }, Align::Right);
            if u.clicked(q) { run = OWN + id; }
        }
        u.c.set_clip(old);
        run
    }
    pub fn stage_study(&self) -> Option<u32> { let k = self.active()?; match &self.dlgs.get(&self.stage.study)?.0 { Dlg::Study(s) => s.of(k), _ => None } }
    fn paint_title(&self, u: &mut Ui, r: Rect) {
        let t = u.t;
        u.c.hline(r.x, r.r(), r.b() - 1, t.line);
        let q = rect(r.x + u.px(12), r.y, r.w - u.px(24), r.h);
        let (b, small) = (u.bold(), u.small());
        let c = self.active().and_then(|k| self.charts.get(&k));
        let (text, note) = match self.event_on().filter(|e| self.watch.page == 0 && (e.chart == 0 || Some(e.chart) == c.map(|c| c.key))) {
            Some(e) => (format!("{}: {}", self.charts.get(&e.chart).map_or(KINDS[e.kind].into(), |c| format!("{} {}", short(&c.set.symbol), c.set.period().name())), e.text), ago(self.events.now() - e.ts)),
            None => (c.map_or("Space opens the command line".into(), |c| c.title()), c.map_or(String::new(), |c| c.set.desc.clone())),
        };
        let w = u.c.text_w(&note, small);
        u.c.text_in(rect(q.x, q.y, q.w - w - u.px(10), q.h), &text, b, t.text, Align::Left);
        u.c.text_in(q, &note, small, t.dim, Align::Right);
    }
    fn paint_actions(&self, u: &mut Ui, mut r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, f, small) = (u.bold(), u.font(), u.small());
        u.fill(r, t.panel);
        u.c.hline(r.x, r.r(), r.y, t.line);
        if self.credit.0 { let w = crate::dlg::logos(u, r.r(), r.y + u.px(15), u.px(16)); r.right(w + u.px(10)); }
        r.left(u.px(8));
        if !self.tool.is_empty() || self.news().is_some() {
            let s = if self.tool.is_empty() { self.news().unwrap_or_default().to_string() } else { format!("{}: click on the chart. Esc ends it.", self.tool) };
            u.c.text_in(r, &s, f, if self.tool.is_empty() { t.text } else { t.accent }, Align::Left);
            return 0;
        }
        let quiet = self.event_on().is_some_and(|e| self.set.quiet.contains(&e.kind));
        for (i, (k, n, id)) in [("Enter", if self.watch.wide { "Back to the list" } else { "Whole chart" }, OWN + 100), ("J", "Next", OWN + 101), ("K", "Before", OWN + 102), ("", if quiet { "Watch this kind again" } else { "Leave out this kind" }, OWN + 103), ("", "Add alert", 34507), ("", "Buy", 60_100), ("", "Sell", 60_101), ("", "Flatten", 60_106), ("Space", "Commands", funcs::LINE)].into_iter().enumerate() {
            let (kw, w) = (if k.is_empty() { 0 } else { u.c.text_w(k, small) + u.px(7) }, u.c.text_w(n, b));
            if kw + w + u.px(24) > r.w { break; }
            let mut q = r.left(kw + w + u.px(24));
            r.left(u.px(5));
            q = rect(q.x, q.y + u.px(7), q.w, q.h - u.px(14));
            let back = if i == 0 { t.accent } else if u.over(q) { t.hover } else { t.raised };
            let ink = if i == 0 { crate::lead::over(back) } else { t.text };
            u.fill(q, back);
            u.c.text_in(rect(q.x + u.px(10), q.y, kw, q.h), k, small, lerp(back, ink, 0.7), Align::Left);
            u.c.text_in(rect(q.x + u.px(12) + kw, q.y, w + u.px(10), q.h), n, b, ink, Align::Left);
            if u.clicked(q) { run = id; }
        }
        run
    }
    pub fn paint_book(&self, u: &mut Ui, mut r: Rect) {
        let t = u.t;
        u.c.vline(r.x, r.y, r.b(), t.line);
        r.left(1);
        let mut tape = r.right(if r.w > u.px(250) { u.px(118) } else { 0 });
        u.c.vline(tape.x, tape.y, tape.b(), t.line);
        let Some(c) = self.active().and_then(|k| self.charts.get(&k)) else { return };
        let sym = c.trade_symbol();
        let (b, f) = (Font { px: u.px(12), ..u.num_font() }, Font { px: u.px(12), weight: 400, ..u.num_font() });
        let replay = c.replay.as_ref().map(|r| r.hub.clone());
        let hub = replay.as_deref().or_else(|| self.data.hubs.get(&sym));
        let Some(h) = hub.filter(|h| h.last.is_some() || !h.bids.is_empty()) else { let small = u.small(); u.c.text_in(r.top(u.px(60)), "No order book now", small, t.dim, Align::Center); return };
        let last = h.last.as_ref().map(|l| l.px).or(h.bids.keys().next_back().copied()).unwrap_or(0);
        let rh = u.px(17);
        let n = (r.h / rh) as i64;
        let most = h.bids.values().chain(h.asks.values()).max().copied().unwrap_or(1).max(1) as f32;
        let w = r.w;
        for i in 0..n {
            let px = last + n / 2 - i;
            let q = rect(r.x, r.y + i as i32 * rh, w, rh);
            let mid = rect(q.x + w * 36 / 100, q.y, w * 28 / 100, rh - 1);
            for (v, buy) in [(h.bids.get(&px), true), (h.asks.get(&px), false)] {
                let Some(v) = v else { continue };
                let col = if buy { t.up } else { t.down };
                let room = w * 24 / 100;
                let len = (*v as f32 / most * room as f32) as i32;
                let z = if buy { rect(mid.x - room, q.y, room, rh - 1) } else { rect(mid.r(), q.y, room, rh - 1) };
                u.fill(if buy { rect(z.r() - len, z.y, len, z.h) } else { rect(z.x, z.y, len, z.h) }, lerp(t.bg, col, 0.4));
                u.c.text_in(z.inset(u.px(2)), &v.to_string(), f, t.text, if buy { Align::Right } else { Align::Left });
            }
            let on = px == last;
            if on { u.fill(mid, if c.s.bars.last().is_none_or(|b| b.c >= b.o) { t.up } else { t.down }); } else { u.fill(mid, t.panel); }
            u.c.text_in(mid, &show(px as f64 * h.tick, c.set.format), if on { b } else { f }, if on { t.bg } else { t.text }, Align::Center);
            for o in self.trade.working(&sym) {
                if order_px(&o.req.kind) != Some(px) { continue; }
                let buy = o.req.side == Side::Buy;
                let z = if buy { rect(q.x + 1, q.y, w * 12 / 100, rh - 1) } else { rect(q.r() - w * 12 / 100, q.y, w * 12 / 100, rh - 1) };
                u.fill(z, if buy { t.up } else { t.down });
                u.c.text_in(z, &format!("{}{}", if buy { "B" } else { "S" }, o.req.qty), b, t.bg, Align::Center);
            }
        }
        tape.left(u.px(6));
        tape.right(u.px(5));
        self::tape(u, tape, h, c, 1);
    }
    fn paint_foot(&self, u: &mut Ui, mut r: Rect) {
        let t = u.t;
        u.c.hline(r.x, r.r(), r.y, t.line);
        let small = u.small();
        let q = r.top(u.px(24));
        let Some(c) = self.active().and_then(|k| self.charts.get(&k)) else { return };
        let ev = self.event_on().filter(|e| e.chart == c.key);
        u.c.text_in(rect(q.x + u.px(12), q.y, q.w, q.h), if ev.is_some() { "Footprint around the event" } else { "Footprint of the last bars" }, small, t.dim, Align::Left);
        let n = c.s.bars.len();
        let wide = u.px(74);
        let axis = r.right(u.px(72));
        let k = ((r.w / wide).max(1) as usize).min(n);
        if k == 0 { return; }
        let at = ev.map_or(n - 1, |e| (c.index_of(e.ts - 1) as usize).min(n - 1));
        let end = (at + 3).min(n).max(k);
        let from = end - k;
        let lv = c.levels(from..end);
        if lv.iter().all(|v| v.is_empty()) { u.c.text_in(r, if c.s.period.is_daily() { "Daily bars have no volume at price" } else { "The volume at price is being loaded" }, small, t.dim, Align::Center); return; }
        let mut low = r.bottom(u.px(38));
        let (lo, hi) = lv.iter().flatten().fold((i32::MAX, i32::MIN), |a, l| (a.0.min(l.px), a.1.max(l.px)));
        let step = c.s.vap_step.max(1);
        let rows = (r.h / u.px(14)).max(1) as i64;
        let join = (((hi - lo) as i64 / step + 1) + rows - 1) / rows * step;
        let (a, z) = ((lo as i64).div_euclid(join), (hi as i64).div_euclid(join));
        let rh = (r.h / (z - a + 1) as i32).clamp(1, u.px(20));
        let f = Font { px: (rh * 4 / 5).clamp(u.px(9), u.px(12)), weight: 400, ..u.num_font() };
        let y = |p: i64| r.y + (z - p) as i32 * rh;
        for p in (a..=z).step_by(2) { u.c.text_in(rect(axis.x, y(p), axis.w - u.px(8), rh), &show((p * join) as f64 * c.set.tick, c.set.format), f, t.dim, Align::Right); }
        for (i, v) in lv.iter().enumerate() {
            let b = &c.s.bars[from + i];
            let q = rect(r.x + i as i32 * wide, r.y, wide - u.px(8), rh);
            if from + i == at && ev.is_some() { u.fill(rect(q.x - u.px(2), r.y, q.w + u.px(6), r.h), lerp(t.bg, t.accent, 0.14)); }
            let mut m = std::collections::BTreeMap::<i64, [u64; 2]>::new();
            for l in v { let e = m.entry((l.px as i64).div_euclid(join)).or_default(); e[0] += l.bid as u64; e[1] += l.ask as u64; }
            let most = m.values().map(|v| v[0] + v[1]).max().unwrap_or(1).max(1);
            let up = b.c >= b.o;
            let (top, end) = (y(b.o.max(b.c).div_euclid(join)), y(b.o.min(b.c).div_euclid(join)) + rh);
            u.fill(rect(q.x, top, u.px(3), end - top), if up { t.up } else { t.down });
            for (p, [bid, ask]) in &m {
                let w = rect(q.x + u.px(5), y(*p), q.w - u.px(5), rh - 1);
                let part = (bid + ask) as f32 / most as f32;
                u.fill(w, lerp(t.bg, if ask >= bid { t.up } else { t.down }, 0.08 + 0.3 * part));
                if bid + ask == most { u.c.frame(w, t.accent); }
                let strong = |x: u64, y: u64| x >= 10 && x >= y.max(1) * 3;
                let (under, over) = (m.get(&(p - 1)).map_or(0, |v| v[0]), m.get(&(p + 1)).map_or(0, |v| v[1]));
                if rh >= u.px(10) {
                    u.c.text_in(rect(w.x, w.y, w.w / 2 - u.px(3), w.h), &bid.to_string(), f, if strong(*bid, over) { t.down } else { t.text }, Align::Right);
                    u.c.text_in(rect(w.x + w.w / 2 + u.px(3), w.y, w.w / 2, w.h), &ask.to_string(), f, if strong(*ask, under) { t.up } else { t.text }, Align::Left);
                }
            }
            let d = b.ask_vol as i64 - b.bid_vol as i64;
            let z = rect(q.x + u.px(5), low.y + u.px(3), q.w - u.px(5), u.px(15));
            u.fill(z, lerp(t.bg, if d >= 0 { t.up } else { t.down }, 0.35));
            u.c.text_in(z, &format!("{d:+}"), f, t.text, Align::Center);
            u.c.text_in(rect(z.x, z.b(), z.w, z.h), &b.vol.to_string(), f, t.dim, Align::Center);
        }
        low.x = axis.x;
        u.c.text_in(rect(low.x + u.px(4), low.y + u.px(3), axis.w, u.px(15)), "Delta", small, t.dim, Align::Left);
        u.c.text_in(rect(low.x + u.px(4), low.y + u.px(18), axis.w, u.px(15)), "Volume", small, t.dim, Align::Left);
    }
}
pub fn tape(u: &mut Ui, mut r: Rect, h: &crate::data::Hub, c: &Chart, least: u32) {
    let (t, rh) = (u.t, u.px(17));
    let (b, f) = (Font { px: u.px(12), ..u.num_font() }, Font { px: u.px(12), weight: 400, ..u.num_font() });
    for x in h.tns.iter().rev().filter(|x| x.qty as u32 >= least) {
        let q = r.top(rh);
        if q.h < rh { break; }
        let l = x.ts.div_euclid(1_000_000_000) + af_chart::time::offset(c.s.opts.sess.zone, x.ts);
        let at = format!("{:02}:{:02}", l.rem_euclid(3600) / 60, l.rem_euclid(60));
        let col = if x.sell { t.down } else { t.up };
        u.c.text_in(q, &at, f, t.faint, Align::Left);
        u.c.text_in(rect(q.x, q.y, q.w - u.px(24), q.h), &show(x.px as f64 * h.tick, c.set.format), f, col, Align::Right);
        u.c.text_in(q, &x.qty.to_string(), b, col, Align::Right);
    }
}
pub fn order_px(k: &af_core::OrderKind) -> Option<i64> {
    use af_core::OrderKind::*;
    match k { Market => None, Limit(p) | Stop(p) | StopLimit { stop: p, .. } => Some(*p) }
}
pub fn kind(c: &Chart) -> String {
    if c.set.flow { return "HM".into(); }
    if c.is_tpo() { return "TPO".into(); }
    let n = c.set.period().name();
    let mut p = n.split(' ');
    match (p.next(), p.next()) { (Some(a), Some(b)) => { let l = b.chars().next().unwrap_or(' ').to_ascii_lowercase(); if l == 'm' && a.len() < 4 { a.into() } else { format!("{a}{l}") } } _ => n.chars().take(3).collect() }
}
fn ago(d: i64) -> String {
    let m = d / 60_000_000_000;
    match m { ..=0 => "just now".into(), 1 => "1 minute ago".into(), 2..=119 => format!("{m} minutes ago"), _ => format!("{} hours ago", m / 60) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_chart_always_has_room() {
        for (w, h) in [(2048, 1100), (1200, 700), (700, 420)] {
            for page in 0..4 { for (wide, set) in [(false, false), (true, false), (false, true)] {
                let p = plan(w, h, 1.0, page, wide, set);
                assert!(w - p.a - p.b - p.book >= 340, "{w} {page} {wide} {set}");
                assert!(h - WALL - HEAD - FOOT - p.foot >= 250);
            } }
        }
        assert!(SELECT > OWN + 3000 && OWN > funcs::TERM + 100);
    }
    #[test]
    fn ages_are_written_in_words() { assert_eq!([0, 60, 600, 10_000].map(|s| ago(s * 1_000_000_000)), ["just now", "1 minute ago", "10 minutes ago", "2 hours ago"]); }
}
