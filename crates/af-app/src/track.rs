use crate::chart::Chart;
use crate::draw::Geo;
use crate::focus::short;
use crate::funcs::{self, columns};
use crate::matrix::{self, spread, TINTS};
use crate::model::show;
use crate::{sys, App, THEME};
use af_chart::Period;
use af_core::{Nanos, Side};
use af_ui::gfx::lerp;
use af_ui::sys::Mods;
use af_ui::{rect, Align, Canvas, Font, Rect, Rgb, Ui};
use std::collections::HashMap;

const HEAD: i32 = 50;
const FOOT: i32 = 34;
const NAMES: i32 = 186;
const NOW: i32 = 206;
const ADD: i32 = 290;
const LOW: [i32; 3] = [36, 60, 62];
const LEAST: i32 = 84;
const SEC: i64 = 1_000_000_000;
const OWN: u32 = (1 << 30) + (1 << 29);
const TRACK: u32 = OWN + 100_000;
const HIDE: u32 = OWN + 200_000;

#[derive(Default)]
pub struct Tracks {
    lead: Option<u32>,
    hide: Vec<u32>,
    laid: HashMap<u32, (f32, f32)>,
    pub at: Option<Nanos>,
    seen: (i32, f32, f32, usize),
}

fn part(c: &Chart, t: Nanos) -> f64 {
    let i = c.index_of(t);
    match (c.s.period, c.s.bars.get(i as usize)) {
        (Period::Secs(p), Some(b)) if i >= 0.0 && i.fract() == 0.0 => i + ((t - b.ts) as f64 / (p * SEC) as f64).clamp(0.0, 1.0),
        _ => i,
    }
}
fn left_of(right: f64, n: usize, pos: f64, sp: f64, f: f64) -> f64 { right - (n as f64 - f - pos) * sp }
fn place_for(right: f64, n: usize, sp: f64, f: f64, x: f64) -> f64 { n as f64 - f - (right - x) / sp }

fn marks(local: &[i64], sp: f32, least: f32) -> Vec<(usize, String)> {
    let n = local.len();
    if n < 2 { return vec![]; }
    let mut gaps: Vec<i64> = local.windows(2).map(|w| (w[1] - w[0]).max(1)).collect();
    gaps.sort_unstable();
    let one = gaps[gaps.len() / 2];
    let step = [1, 2, 5, 10, 15, 30, 60, 120, 240, 480].into_iter().find(|s| *s as f32 / one as f32 * sp >= least).unwrap_or(1440);
    let mut v: Vec<(usize, String)> = vec![];
    for i in 1..n {
        let (a, b) = (local[i - 1], local[i]);
        if a.div_euclid(step) == b.div_euclid(step) { continue; }
        let day = a.div_euclid(1440) != b.div_euclid(1440);
        let l = b.div_euclid(step) * step;
        if v.last().is_some_and(|l| ((i - l.0) as f32) * sp < least * 0.7) { if day { v.pop(); } else { continue; } }
        v.push((i, if day { crate::draw::date_time(b * 60).chars().take(10).collect() } else { format!("{:02}:{:02}", l.rem_euclid(1440) / 60, l.rem_euclid(60)) }));
    }
    v
}

impl App {
    pub fn on_tracks(&self) -> bool { self.set.look == 6 }
    fn track_keys(&self) -> Vec<u32> {
        let v: Vec<u32> = self.tiles().iter().map(|t| t.0).filter(|k| !self.track.hide.contains(k)).collect();
        if v.is_empty() { self.active().into_iter().collect() } else { v }
    }
    fn timed(&self, k: u32) -> Option<&Chart> { self.charts.get(&k).filter(|c| !c.is_tpo() && !c.set.flow && !c.set.trade_dom && c.s.len() > 1) }
    fn track_lead(&self) -> Option<&Chart> {
        let v = self.track_keys();
        self.track.lead.filter(|k| v.contains(k)).and_then(|k| self.timed(k)).or_else(|| self.active().filter(|k| v.contains(k)).and_then(|k| self.timed(k))).or_else(|| v.iter().find_map(|k| self.timed(*k)))
    }
    fn track_low(&self) -> [i32; 3] {
        let ((_, h), s) = (self.room(), sys::scale(self.main));
        let px = |v: i32| (v as f32 * s) as i32;
        if self.watch.page == 1 || h < px(480) { return [0; 3]; }
        if h < px(640) { [px(LOW[0]), 0, px(LOW[2])] } else { LOW.map(px) }
    }
    pub fn track_margins(&self) -> [i32; 4] {
        let ((w, h), s) = (self.room(), sys::scale(self.main));
        let px = |v: i32| (v as f32 * s) as i32;
        let right = if self.watch.page == 2 { px(ADD) } else if w > px(900) { px(NOW) } else { 0 };
        [px(NAMES), px(HEAD), right, px(FOOT) + if self.watch.page == 1 { h * 3 / 5 } else { self.track_low().iter().sum() }]
    }
    fn track_gap(&self) -> (i32, i32) {
        let (h, s) = (sys::client(self.mdi).1, sys::scale(self.main));
        if self.stage.study == 0 { return (h, 0); }
        let top = (h * 2 / 5).max((LEAST as f32 * s) as i32);
        (top, (h - top).min((520.0 * s) as i32))
    }
    pub fn track_docks(&self) -> [Rect; 2] {
        let ((w, h), [l, t, r, _], s) = (self.room(), self.track_margins(), sys::scale(self.main));
        let (top, room) = self.track_gap();
        [rect(l, t + top, (w - l - r).max(10), room.max(10)), rect(0, t, w, (h - t - (FOOT as f32 * s) as i32).max(10))]
    }
    pub fn track_rects(&self) -> Vec<(u32, Rect)> {
        let ((w, h), s) = (sys::client(self.mdi), sys::scale(self.main));
        let v = self.track_keys();
        let on = self.active().and_then(|k| v.iter().position(|q| *q == k)).unwrap_or(0);
        let Some(&k) = v.get(on) else { return vec![] };
        if self.solo || self.watch.page == 1 { return vec![(k, rect(0, 0, w, h))]; }
        let least = (LEAST as f32 * s) as i32;
        let (top, room) = self.track_gap();
        if room > 0 {
            let mut out = vec![(k, rect(0, 0, w, top - 1))];
            let rest: Vec<u32> = v.into_iter().filter(|q| *q != k).collect();
            let left = h - top - room;
            if left >= least { out.extend(spread(&vec![1.0; rest.len()], 0, left, least).into_iter().map(|(i, y, h)| (rest[i], rect(0, top + room + y, w, h - 1)))); }
            return out;
        }
        let weight: Vec<f32> = v.iter().enumerate().map(|(i, k)| if i == on { 2.2 } else if self.charts.get(k).is_some_and(|c| c.lay.geos.len() > 1 || c.set.flow || c.is_tpo()) { 1.5 } else { 1.0 }).collect();
        spread(&weight, on, h, least).into_iter().map(|(i, y, h)| (v[i], rect(0, y, w, (h - 1).max(1)))).collect()
    }
    pub fn track_look(&self, k: u32) -> Option<(i32, bool)> {
        if !self.on_tracks() || self.charts.get(&k).is_none_or(|c| c.detached) { return None; }
        let w = self.track_keys().iter().filter(|q| **q != k).filter_map(|q| self.charts.get(q)).map(|c| c.lay.scale.w).max().unwrap_or(0);
        Some((w, self.track_lead().is_none_or(|m| !self.charts.get(&k).is_some_and(|c| together(m, c)))))
    }
    fn track_align(&mut self, k: u32) {
        let Some(m) = self.track_lead().filter(|m| m.key != k) else { return };
        let (Some(g), Some(c)) = (m.lay.geos.first().map(|g| g.1), self.timed(k)) else { return };
        let Some(f) = c.lay.geos.first().map(|g| g.1).filter(|_| m.lay.end > 0) else { return };
        let s = sys::scale(m.win) as f64;
        let sp = m.look.spacing as f64;
        let i = m.lay.end.min(m.s.len()) - 1;
        let x = left_of(g.r.r() as f64, m.s.len(), m.look.pos() as f64, sp * s, i as f64);
        let own = match (m.s.period, c.s.period) { (Period::Secs(a), Period::Secs(b)) if together(m, c) => sp * b as f64 / a as f64, _ => c.look.spacing as f64 };
        let pos = place_for(f.r.r() as f64, c.s.len(), own * s, part(c, m.s.bars[i].ts), x).min(c.s.len() as f64 - 1.0);
        let was = (c.look.spacing as f64, c.look.pos() as f64);
        let far = (was.0 - own).abs() * s > 0.02 || (was.1 - pos).abs() * own * s > 0.6;
        let c = self.charts.get_mut(&k).unwrap();
        if far { c.look.spacing = own as f32; c.look.set_pos(pos as f32); }
        let (now, win) = ((c.look.spacing, c.look.pos()), c.win);
        self.track.laid.insert(k, now);
        if far { sys::redraw(win); }
    }
    pub fn track_moved(&mut self, k: u32) {
        if !self.on_tracks() || !self.track_keys().contains(&k) { return; }
        let Some(c) = self.timed(k) else { return };
        let (now, off) = ((c.look.spacing, c.look.pos()), c.s.len());
        let lead = self.track_lead().map(|m| m.key);
        if lead != Some(k) {
            let moved = self.track.laid.get(&k).is_some_and(|l| (l.0 - now.0).abs() > 0.01 || (l.1 - now.1).abs() * now.0 > 1.0);
            if !moved { return self.track_align(k); }
            self.track.lead = Some(k);
        }
        let Some(g) = self.charts[&k].lay.geos.first().map(|g| g.1.r.r()) else { return };
        let seen = (g, now.0, now.1, off);
        if self.track.seen == seen && lead == Some(k) { return; }
        self.track.seen = seen;
        for q in self.track_keys() { if q != k { self.track_align(q); } }
        sys::redraw(self.main);
    }
    pub fn track_clock(&mut self) {
        if !self.on_tracks() { return; }
        let v = self.track_keys();
        let run = || v.iter().copied();
        let of: Vec<(Nanos, Option<Nanos>)> = run().filter_map(|k| self.charts.get(&k)?.replay.as_ref()).filter(|r| r.run).map(|r| (r.clock, r.recs.get(r.at).map(|x| x.ts))).collect();
        if of.len() < 2 { return; }
        let mut t = of.iter().map(|x| x.0).max().unwrap();
        if let Some(n) = of.iter().filter_map(|x| x.1).min() { if n - t > 60 * SEC { t = n; } }
        for k in run() { if let Some(r) = self.charts.get_mut(&k).and_then(|c| c.replay.as_mut()).filter(|r| r.run) { r.clock = t; } }
    }
    fn track_replay(&mut self, n: u32) {
        let Some(m) = self.track_lead() else { return };
        let bar = match m.s.period { Period::Secs(p) => p * SEC, _ => 60 * SEC };
        let on = m.replay.as_ref().map(|r| (r.clock, r.run, r.speed));
        let (last, shown) = (m.s.bars[m.s.len() - 1].ts, m.s.bars[m.lay.end.clamp(1, m.s.len()) - 1].ts);
        let v: Vec<u32> = self.track_keys().into_iter().filter(|k| self.charts.get(k).is_some_and(|c| !c.s.is_empty())).collect();
        let speed = on.map_or(1.0, |o| o.2);
        match (n, on) {
            (4, _) => for k in v { self.stop_replay(k); },
            (0 | 1, _) | (2, None) => {
                let t = on.map_or(if n == 2 && shown == last { last - 60 * bar } else { shown }, |o| o.0) - match n { 0 => 30 * bar, 1 => bar, _ => 0 };
                for k in v { self.start_replay(k, t, speed, false); if let Some(r) = self.charts.get_mut(&k).and_then(|c| c.replay.as_mut()) { r.run = n == 2; } }
            }
            (2, Some(o)) => for k in v { if let Some(r) = self.charts.get_mut(&k).and_then(|c| c.replay.as_mut()) { (r.run, r.wall) = (!o.1, crate::data::now()); } },
            (3, Some(o)) => for k in v {
                self.jump(k, bar);
                if let Some(r) = self.charts.get_mut(&k).and_then(|c| c.replay.as_mut()) { let n = r.recs[r.at..].partition_point(|x| x.ts <= r.clock) as i64; let t = r.clock; if !o.1 && n > 0 { self.jump_trades(k, n); } if let Some(r) = self.charts.get_mut(&k).and_then(|c| c.replay.as_mut()) { r.clock = t; } }
            },
            (5, Some(_)) => { let next = [1.0, 2.0, 5.0, 10.0, 60.0].into_iter().find(|x| *x > speed).unwrap_or(1.0); for k in v { if let Some(r) = self.charts.get_mut(&k).and_then(|c| c.replay.as_mut()) { r.speed = next; } } }
            _ => self.say("Play or a step back begins the replay"),
        }
        for k in self.track_keys() { self.redraw(k); }
        sys::redraw(self.main);
    }
    pub fn track_key(&mut self, vk: u16, m: Mods) -> Option<bool> {
        if !self.tool.is_empty() { return None; }
        if m == (Mods { shift: true, ..Default::default() }) && (0x25..=0x28).contains(&vk) {
            let v = self.track_keys();
            let i = self.active().and_then(|k| v.iter().position(|q| *q == k)).unwrap_or(0);
            let to = match vk { 0x26 => i.checked_sub(1), 0x28 => Some(i + 1), _ => None };
            if let Some(k) = to.and_then(|i| v.get(i)) { self.bring(*k); self.layout(); }
            return Some(true);
        }
        if m != Mods::default() { return None; }
        match vk {
            0x1b if self.watch.page != 0 => self.watch_page(0),
            13 => { self.solo ^= true; self.layout(); }
            _ => return None,
        }
        Some(true)
    }
    fn go_track(&mut self, run: u32) {
        match run {
            HIDE.. => { let k = run - HIDE; self.track.hide.push(k); if self.active() == Some(k) { if let Some(q) = self.track_keys().first().copied().filter(|q| *q != k) { self.bring(q); } } self.layout(); }
            TRACK.. => { self.bring(run - TRACK); self.layout(); }
            _ => match run - OWN {
                n @ 0..=5 => self.track_replay(n),
                6 => { self.track.hide.clear(); self.layout(); }
                7 => { self.solo ^= true; self.layout(); }
                n => { let p = (n - 10) as usize; self.watch_page(if p == self.watch.page { 0 } else { p }); }
            },
        }
        sys::redraw(self.main);
    }

    pub fn paint_tracks(&mut self, c: &mut Canvas) {
        self.account(self.active());
        let mut mem = std::mem::take(&mut self.mem);
        let mut u = Ui::new(c, &mut mem, self.main);
        let (t, all, m) = (u.t, u.c.bounds(), self.track_margins());
        u.fill(all, t.panel);
        let foot = rect(0, all.h - u.px(FOOT), all.w, u.px(FOOT));
        let mut pull = None;
        let mut run = u.scope(1, |u| self.paint_ruler(u, rect(0, 0, all.w, m[1]), m));
        if self.stage.term == 0 {
            run = u.scope(2, |u| self.paint_track_heads(u, rect(0, m[1], m[0], all.h - m[1] - m[3]))).max(run);
            let side = rect(all.w - m[2], m[1], m[2], if self.watch.page == 1 { all.h - m[1] - m[3] } else { foot.y - m[1] });
            if self.watch.page == 2 { run = u.scope(3, |u| self.paint_list(u, side, "On this track")).max(run); } else if m[2] > 0 { run = u.scope(4, |u| self.paint_now(u, side)).max(run); }
            let low = rect(0, all.h - m[3], all.w - if self.watch.page == 1 { 0 } else { m[2] }, foot.y - (all.h - m[3]));
            if self.watch.page == 1 {
                u.fill(rect(low.x, low.y, low.w, u.px(3)), t.accent);
                let q = rect(low.x + u.px(14), low.y + u.px(12), low.w - u.px(24), low.h - u.px(18));
                run = u.scope(5, |u| columns(u, self, q, &(0..funcs::GROUPS.len()).collect::<Vec<_>>(), 180)).max(run);
            } else { pull = u.scope(6, |u| self.paint_low(u, low, m[0])); }
        }
        run = u.scope(7, |u| self.paint_foot_line(u, foot, &[("Enter", if self.solo { "All tracks" } else { "This track only" }, 0), ("Shift+Arrows", "Next track", 0), ("Space", "Find a function", funcs::LINE), ("", "New symbol", 32929)])).max(run);
        u.finish();
        self.mem = mem;
        if let (Some(mid), Some(k)) = (pull, self.track_lead().map(|c| c.key)) {
            let lock = self.charts[&k].set.lock_fill;
            let c = self.charts.get_mut(&k).unwrap();
            let half = c.lay.plot.w as f64 / (c.look.spacing * sys::scale(c.win)).max(0.05) as f64 / 2.0;
            let off = c.s.len() as f64 - mid - half;
            if off < 1.0 { c.look.to_end(lock); } else { c.look.set_pos(off as f32); }
            self.track.lead = Some(k);
            self.redraw(k);
        }
        if run >= OWN { self.go_track(run); } else if (matrix::PAGE..matrix::PAGE + 10).contains(&run) { self.go_track(OWN + 10 + run - matrix::PAGE); } else if run >= crate::watch::OWN { self.go_watch(run); } else if run > 0 { self.go_lead(run); }
    }
    fn track_axis(&self) -> Option<(&Chart, Geo, f64, f64)> {
        let c = self.track_lead()?;
        let g = c.lay.geos.first()?.1;
        Some((c, g, self.track_margins()[0] as f64 + g.r.r() as f64, (c.look.spacing * sys::scale(c.win)) as f64))
    }
    fn track_x(&self, t: Nanos) -> Option<i32> {
        let (c, _, right, sp) = self.track_axis()?;
        Some(left_of(right, c.s.len(), c.look.pos() as f64, sp, part(c, t)) as i32)
    }
    fn paint_ruler(&self, u: &mut Ui, r: Rect, m: [i32; 4]) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small) = (u.bold(), u.small());
        u.fill(r, t.raised);
        let left = rect(0, 0, m[0], r.h);
        if u.over(left) { u.fill(left, t.hover); }
        let (n, gone) = (self.track_keys().len(), self.track.hide.iter().filter(|k| self.tiles().iter().any(|t| t.0 == **k)).count());
        let name = if self.watch.page != 0 { "Back to the tracks".into() } else { self.books.get(self.cur).map_or(String::new(), |b| b.name.clone()) };
        u.c.text_in(rect(u.px(14), u.px(6), left.w - u.px(16), u.px(20)), &name, b, t.text, Align::Left);
        let note = if gone > 0 { format!("{n} tracks, show {gone} hidden") } else { format!("{n} track{}", if n == 1 { "" } else { "s" }) };
        u.c.text_in(rect(u.px(14), u.px(26), left.w - u.px(16), u.px(17)), &note, small, if gone > 0 { t.accent } else { t.dim }, Align::Left);
        if u.clicked(left) { run = if self.watch.page != 0 { OWN + 10 + self.watch.page as u32 } else if gone > 0 { OWN + 6 } else { 0 }; }
        let mut q = rect(left.w, u.px(2), r.w - left.w, u.px(24));
        if self.stage.term != 0 {
            let v = self.term_pages();
            let w = q.w / v.len().max(1) as i32;
            for (i, name) in v.iter().enumerate() {
                let z = rect(q.x + i as i32 * w, 0, w - 1, r.h);
                if u.over(z) { u.fill(z, t.hover); }
                u.c.text_in(z, name, b, t.text, Align::Center);
                if u.clicked(z) { run = funcs::TERM + i as u32; }
            }
            return run;
        }
        let Some((c, g, right, sp)) = self.track_axis() else { return run };
        let on = c.replay.as_ref().map(|r| (r.run, r.speed));
        let speed = format!("{}x", on.map_or(1.0, |o| o.1));
        for (i, name) in ["Back", "Step -", if on.is_some_and(|o| o.0) { "Pause" } else { "Play" }, "Step +", "Live", &speed].into_iter().enumerate() {
            let z = q.left(u.c.text_w(name, b) + u.px(20)).inset(u.px(1));
            let live = i == 4 && on.is_none();
            u.fill(z, if live { t.accent } else if u.over(z) { t.hover } else { t.field });
            u.c.text_in(z, name, b, if live { crate::lead::over(t.accent) } else { t.text }, Align::Center);
            if u.clicked(z) { run = OWN + i as u32; }
        }
        let zone = c.s.opts.sess.zone;
        let min = |ts: Nanos| (ts.div_euclid(SEC) + af_chart::time::offset(zone, ts)).div_euclid(60);
        if let Some(x) = c.replay.as_ref() { q.left(u.px(10)); u.c.text_in(q, &format!("Replay {}", crate::draw::date_time(min(x.clock) * 60)), small, t.accent, Align::Left); }
        let from = g.first.min(c.s.len());
        let bars = &c.s.bars[from..g.end.clamp(from, c.s.len())];
        let local: Vec<i64> = bars.iter().map(|b| min(b.ts)).collect();
        let x = |i: f64| left_of(right, c.s.len(), c.look.pos() as f64, sp, i) as i32;
        let plot = rect(m[0], u.px(28), g.r.r(), r.h - u.px(28));
        let old = u.c.clip(plot);
        for (i, name) in marks(&local, sp as f32, u.px(86) as f32) {
            let at = x((from + i) as f64);
            u.c.vline(at, plot.y, r.b(), t.faint);
            u.c.text_in(rect(at + u.px(5), plot.y, u.px(90), plot.h), &name, b, t.dim, Align::Left);
        }
        if let Some(ts) = self.track.at {
            let l = min(ts);
            let name = format!("{:02}:{:02}", l.rem_euclid(1440) / 60, l.rem_euclid(60));
            let w = u.c.text_w(&name, b) + u.px(14);
            let mid = (x(part(c, ts)) + (sp / 2.0) as i32).clamp(plot.x + w / 2, (plot.r() - w / 2).max(plot.x + w / 2));
            u.fill(rect(mid - w / 2, plot.y, w, plot.h), t.accent);
            u.c.text_in(rect(mid - w / 2, plot.y, w, plot.h), &name, b, crate::lead::over(t.accent), Align::Center);
        }
        u.c.set_clip(old);
        run
    }
    fn track_tint(&self, sym: &str) -> Rgb {
        let mut v: Vec<&str> = vec![];
        for (k, _) in self.tiles() { if let Some(c) = self.charts.get(&k) { if !v.contains(&c.set.symbol.as_str()) { v.push(&c.set.symbol); } } }
        TINTS[v.iter().position(|s| *s == sym).unwrap_or(0) % TINTS.len()]
    }
    fn paint_track_heads(&self, u: &mut Ui, r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small) = (u.bold(), u.small());
        let on = self.active();
        let old = u.c.clip(r);
        u.fill(r, t.bg);
        for (k, p) in self.track_rects() {
            let Some(c) = self.charts.get(&k) else { continue };
            let q = rect(r.x, r.y + p.y, r.w - 1, p.h);
            u.fill(q, if on == Some(k) { t.raised } else if u.over(q) { t.hover } else { t.panel });
            u.fill(rect(q.x, q.y, u.px(6), q.h), self.track_tint(&c.set.symbol));
            let mut z = rect(q.x + u.px(14), q.y + u.px(5), q.w - u.px(20), q.h - u.px(8));
            let mut hit = u.clicked(q);
            u.c.text_in(z.top(u.px(20)), &format!("{} {}", short(&c.set.symbol), matrix::view(c)), b, t.text, Align::Left);
            let bar = match self.track.at { Some(ts) if self.timed(k).is_some() => { let i = c.index_of(ts); if i >= 0.0 { c.s.bars.get(i as usize) } else { None } } _ => c.s.bars.last() };
            if let Some(x) = bar {
                let l = z.top(u.px(22));
                u.c.text_in(l, &show(x.c as f64 * c.set.tick, c.set.format), Font { px: u.px(16), weight: 600, ..u.num_font() }, t.text, Align::Left);
                let d = x.ask_vol as i64 - x.bid_vol as i64;
                if d != 0 { u.c.text_in(l, &format!("{d:+}"), Font { px: u.px(12), ..u.num_font() }, if d > 0 { t.up } else { t.down }, Align::Right); }
            }
            let acts = z.h > u.px(28) && (on == Some(k) || z.h > u.px(70));
            let mut low = if acts { z.bottom(u.px(24)) } else { rect(0, 0, 0, 0) };
            let names: Vec<String> = c.studies.iter().filter(|s| !s.set.hide).map(|s| s.name()).collect();
            let note = if self.timed(k).is_none() { "Own time axis".into() } else { names.join(", ") };
            if z.h > u.px(15) { u.c.text_in(z.top(u.px(17)), &note, small, t.dim, Align::Left); }
            if let Some(p) = self.trade.position(&c.trade_symbol()).filter(|p| p.net_qty != 0 && z.h > u.px(15)) { u.c.text_in(z.top(u.px(17)), &format!("{} {}, {:+.2}", if p.net_qty > 0 { "Long" } else { "Short" }, p.net_qty.abs(), p.open_pnl), small, if p.open_pnl < 0.0 { t.down } else { t.up }, Align::Left); }
            if acts {
                for (name, id, chosen) in [("Solo", OWN + 7, self.solo), ("Hide", HIDE + k, false), ("Indicators", OWN + 12, self.watch.page == 2 && on == Some(k))] {
                    let y = low.left(u.c.text_w(name, small) + u.px(16));
                    low.left(u.px(4));
                    u.fill(y, if chosen { t.accent } else if u.over(y) { t.hover } else { t.field });
                    u.c.text_in(y, name, small, if chosen { crate::lead::over(t.accent) } else { t.text }, Align::Center);
                    if u.clicked(y) { hit = false; run = if on == Some(k) || id == HIDE + k { id } else { TRACK + k }; }
                }
            }
            if hit { run = TRACK + k; }
        }
        let (top, room) = self.track_gap();
        if let (true, Some(id), Some(c)) = (room > 0, self.stage_study(), on.and_then(|k| self.charts.get(&k))) {
            let q = rect(r.x, r.y + top, r.w - 1, room - 1);
            u.fill(q, t.raised);
            u.fill(rect(q.x, q.y, u.px(6), q.h), t.accent);
            let name = c.studies.iter().find(|s| s.set.id == id).map_or(String::new(), |s| s.name());
            u.c.text_in(rect(q.x + u.px(14), q.y + u.px(10), q.w - u.px(18), u.px(20)), &name, b, t.accent, Align::Left);
            u.c.text_in(rect(q.x + u.px(14), q.y + u.px(30), q.w - u.px(18), u.px(17)), "Settings on this track", small, t.dim, Align::Left);
        }
        u.c.set_clip(old);
        run
    }
    pub fn paint_now(&self, u: &mut Ui, mut r: Rect) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small) = (u.bold(), u.small());
        u.fill(rect(r.x, r.y, u.px(3), r.h), t.accent);
        r.left(u.px(3));
        let Some(c) = self.active().and_then(|k| self.charts.get(&k)) else { return 0 };
        let mut h = r.top(u.px(24));
        u.fill(h, t.raised);
        h.left(u.px(8));
        h.right(u.px(8));
        let pos = self.trade.position(&c.trade_symbol()).map_or(0, |p| p.net_qty);
        u.c.text_in(h, &format!("Now   {}", short(&c.trade_symbol())), b, t.accent, Align::Left);
        u.c.text_in(h, &match pos { 0 => "No position".into(), p if p > 0 => format!("Long {p}"), p => format!("Short {}", -p) }, small, if pos > 0 { t.up } else if pos < 0 { t.down } else { t.dim }, Align::Right);
        let mut tape = r.bottom(if r.h > u.px(420) { r.h * 3 / 10 } else { 0 });
        let mut k = r.bottom(u.px(62)).inset(u.px(3));
        self.paint_book(u, r);
        for line in [[("Buy", t.up, 0), ("Sell", t.down, 1)], [("Flatten", t.raised, 6), ("Cancel", t.raised, 12)]] {
            let mut l = k.top(u.px(27));
            k.top(u.px(3));
            let w = (l.w - u.px(3)) / 2;
            for (name, col, id) in line {
                let z = l.left(w);
                l.left(u.px(3));
                let name = if id < 2 { format!("{name} {}", c.ticket.qty) } else { name.into() };
                u.fill(z, if u.over(z) { lerp(col, t.text, 0.15) } else { col });
                u.c.text_in(z, &name, b, crate::lead::over(col), Align::Center);
                if u.clicked(z) { run = crate::orders::KEYS + id; }
            }
        }
        if tape.h > 0 {
            let h = tape.top(u.px(20));
            u.fill(h, t.raised);
            u.c.text_in(rect(h.x + u.px(8), h.y, h.w, h.h), "Trades", small, t.dim, Align::Left);
            tape.left(u.px(8));
            tape.right(u.px(8));
            let replay = c.replay.as_ref().map(|r| r.hub.clone());
            if let Some(h) = replay.as_deref().or_else(|| self.data.hubs.get(&c.trade_symbol())) { crate::watch::tape(u, tape, h, c, 1); }
        }
        run
    }
    fn paint_low(&self, u: &mut Ui, mut r: Rect, names: i32) -> Option<f64> {
        let t = u.t;
        let (b, small) = (u.bold(), u.small());
        let [news, orders, whole] = self.track_low();
        let (c, g, _, _) = self.track_axis()?;
        let end = names + g.r.r();
        let head = |u: &mut Ui, q: Rect, name: &str, note: &str, col: Rgb| {
            u.c.hline(q.x, q.r(), q.y, t.bg);
            u.fill(rect(q.x, q.y + 1, u.px(6), q.h - 1), col);
            let two = !note.is_empty() && q.h > u.px(38);
            let y = q.y + if two { u.px(6) } else { 0 };
            u.c.text_in(rect(q.x + u.px(14), y, names - u.px(18), if two { u.px(20) } else { q.h }), name, b, t.text, Align::Left);
            if two { u.c.text_in(rect(q.x + u.px(14), y + u.px(20), names - u.px(18), u.px(17)), note, small, t.dim, Align::Left); }
            u.c.vline(names - 1, q.y, q.b(), t.bg);
        };
        if news > 0 {
            let q = r.top(news);
            head(u, q, "News", "", t.warn);
            let old = u.c.clip(rect(names, q.y, end - names, q.h));
            let mut v: Vec<(i32, crate::news::News)> = crate::news::week().0.into_iter().filter(|n| n.impact < 4).filter_map(|n| Some((self.track_x(n.ts)?, n))).filter(|n| n.0 >= names && n.0 < end).collect();
            v.sort_by_key(|n| (n.0, n.1.impact));
            v.dedup_by(|a, b| a.0 - b.0 < u.px(4));
            for (i, (x, n)) in v.iter().enumerate() {
                let room = v.get(i + 1).map_or(end, |z| z.0) - x - u.px(10);
                u.fill(rect(*x, q.y + 1, u.px(2), q.h - 1), match n.impact { 1 => t.down, 2 => t.warn, _ => t.faint });
                let name = format!("{} {}{}", n.cur, n.title, if n.forecast.is_empty() { String::new() } else { format!(", forecast {}", n.forecast) });
                u.c.text_in(rect(x + u.px(7), q.y, room, q.h), &name, small, if n.impact == 1 { t.text } else { t.dim }, Align::Left);
            }
            if v.is_empty() { u.c.text_in(rect(names + u.px(8), q.y, end - names, q.h), "No release in this time", small, t.faint, Align::Left); }
            u.c.set_clip(old);
        }
        if orders > 0 {
            let q = r.top(orders);
            head(u, q, "My orders", "From placed to filled", t.accent);
            let old = u.c.clip(rect(names, q.y + 1, end - names, q.h - 1));
            let rh = (q.h - 1) / 3;
            let price = |sym: &str, px: f64| { let c = self.charts.values().find(|c| c.trade_symbol() == sym); let tick = self.data.hubs.get(sym).map(|h| h.tick).or(c.map(|c| c.set.tick)).unwrap_or(1.0); show(px * tick, c.map_or(2, |c| c.set.format)) };
            let (mut any, first) = (false, names - u.px(120));
            for (i, f) in self.trade.fills.iter().rev().filter_map(|f| Some((self.track_x(f.ts)?, f))).take_while(|f| f.0 >= first).filter(|f| f.0 < end).enumerate() {
                let name = format!("{} {} {} at {}", short(&f.1.sym), if f.1.side == Side::Buy { "bought" } else { "sold" }, f.1.qty, price(&f.1.sym, f.1.px as f64));
                let col = if f.1.side == Side::Buy { t.up } else { t.down };
                let z = rect(f.0, q.y + 1 + (i as i32 % 3) * rh, u.c.text_w(&name, small) + u.px(12), rh - 1);
                u.fill(z, col);
                u.c.text_in(z, &name, small, crate::lead::over(col), Align::Center);
                any = true;
            }
            for (i, o) in self.trade.working("").enumerate().take(3) {
                let x = self.track_x(self.trade.times(&o.client_tag).0).unwrap_or(names).clamp(names, (end - u.px(170)).max(names));
                let col = if o.req.side == Side::Buy { t.up } else { t.down };
                let z = rect(x, q.y + 1 + (2 - i as i32) * rh, end - x, rh - 1);
                u.fill(z, lerp(t.panel, col, 0.35));
                u.fill(rect(z.x, z.y, u.px(3), z.h), col);
                let kind = if self.trade.child(&o.client_tag) { "protects: " } else { "" };
                let px = crate::watch::order_px(&o.req.kind).map_or("the market".into(), |p| price(&o.req.sym.to_string(), p as f64));
                u.c.text_in(rect(z.x + u.px(9), z.y, z.w, z.h), &format!("{} {kind}{} {} at {px}", short(&o.req.sym.to_string()), if o.req.side == Side::Buy { "buy" } else { "sell" }, o.req.qty), small, t.text, Align::Left);
                any = true;
            }
            if !any { u.c.text_in(rect(names + u.px(8), q.y, end - names, q.h), "No orders in this time", small, t.faint, Align::Left); }
            u.c.set_clip(old);
        }
        if whole == 0 { return None; }
        let q = r.top(whole);
        head(u, q, "Overview", "Drag the window", t.dim);
        let z = rect(names, q.y + 2, end - names, q.h - 4);
        let n = c.s.len();
        let view = (g.end - g.first).max(1);
        let len = (view * 6).max(480).min(n);
        let from = (n - len).min(g.first);
        let bars = &c.s.bars[from..from + len];
        u.fill(z, t.field);
        let (lo, hi) = bars.iter().fold((i64::MAX, i64::MIN), |a, b| (a.0.min(b.l as i64), a.1.max(b.h as i64)));
        let most = bars.iter().map(|b| b.vol).max().unwrap_or(1).max(1);
        let x = |i: f64| z.x + (i * z.w as f64 / len as f64) as i32;
        let (a, e) = (x(g.first as f64 - from as f64), x(g.end as f64 - from as f64));
        u.fill(rect(a, z.y, e - a, z.h), lerp(t.field, t.accent, 0.2));
        let mut pts: Vec<(f32, f32)> = vec![];
        let cols = (z.w / u.px(3).max(1)).max(1) as usize;
        for k in 0..cols.min(len) {
            let part = &bars[k * len / cols.min(len)..((k + 1) * len / cols.min(len)).max(k * len / cols.min(len) + 1)];
            let (l, v) = (part.last().unwrap(), part.iter().map(|b| b.vol).max().unwrap_or(0));
            let at = x((k as f64 + 0.5) * len as f64 / cols.min(len) as f64);
            let h = (v as f64 / most as f64 * z.h as f64 * 0.4) as i32;
            u.fill(rect(at - 1, z.b() - h, u.px(2), h), lerp(t.field, if part[0].o <= l.c { t.up } else { t.down }, 0.35));
            pts.push((at as f32, z.y as f32 + 4.0 + (hi - l.c as i64) as f32 / (hi - lo).max(1) as f32 * (z.h as f32 - 8.0)));
        }
        let s = u.px(10) as f32 / 10.0;
        for w in pts.windows(2) { u.c.line(w[0].0, w[0].1, w[1].0, w[1].1, 1.3 * s, t.text, 1.0); }
        let zone = c.s.opts.sess.zone;
        let local: Vec<i64> = bars.iter().map(|b| (b.ts.div_euclid(SEC) + af_chart::time::offset(zone, b.ts)).div_euclid(60)).collect();
        for (i, name) in marks(&local, z.w as f32 / len as f32, u.px(110) as f32) { let at = x(i as f64); u.c.vline(at, z.y, z.b(), t.line); u.c.text_in(rect(at + u.px(4), z.y, u.px(90), u.px(16)), &name, small, t.dim, Align::Left); }
        u.c.frame(rect(a, z.y, (e - a).max(u.px(4)), z.h), t.accent);
        let i = u.inp();
        ((i.down || i.press) && z.has(i.mx, i.my)).then(|| from as f64 + (i.mx - z.x) as f64 / z.w.max(1) as f64 * len as f64)
    }
}
fn together(m: &Chart, c: &Chart) -> bool {
    if m.key == c.key { return true; }
    if c.is_tpo() || c.set.flow || c.set.trade_dom { return false; }
    match (m.s.period, c.s.period) { (Period::Secs(a), Period::Secs(b)) => { let sp = m.look.spacing as f64 * b as f64 / a as f64; (0.3..=600.0).contains(&sp) } _ => false }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_of_two_periods_stand_under_each_other() {
        let x = left_of(1000.0, 500, 20.0, 8.0, 499.0);
        let pos = place_for(1000.0, 100, 40.0, 99.8, x);
        assert!((left_of(1000.0, 100, pos, 40.0, 99.8) - x).abs() < 1e-9);
        assert!((left_of(1000.0, 500, 20.0, 8.0, 495.0) - left_of(1000.0, 100, pos, 40.0, 99.0)).abs() < 1e-9);
    }
    #[test]
    fn marks_keep_their_distance() {
        let v: Vec<i64> = (0..600).map(|i| 20_000 * 1440 + 23 * 60 + i).collect();
        for sp in [0.5, 2.0, 8.0, 40.0] {
            let m = marks(&v, sp, 80.0);
            assert!(!m.is_empty(), "{sp}");
            assert!(m.windows(2).all(|w| (w[1].0 - w[0].0) as f32 * sp >= 56.0), "{sp}: {m:?}");
        }
        assert!(marks(&v, 8.0, 80.0).iter().any(|m| m.0 == 60 && m.1.contains('-')));
        assert!(marks(&[], 8.0, 80.0).is_empty());
    }
}
