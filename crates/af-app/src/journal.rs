use crate::chart::{Chart, Kind, GROUPS};
use crate::dlg::Dlg;
use crate::focus::short;
use crate::funcs::{self, columns};
use crate::matrix::{said, PAGE};
use crate::trade::Fill;
use crate::{sys, App, THEME};
use af_core::{Nanos, Side};
use af_ui::gfx::lerp;
use af_ui::sys::Mods;
use af_ui::{rect, Align, Canvas, Font, Rect, Ui};
use std::collections::BTreeMap;

const HEAD: i32 = 52;
const FOOT: i32 = 34;
const RAIL: i32 = 186;
const LIVE: i32 = 230;
const SEC: i64 = 1_000_000_000;
const OWN: u32 = (1 << 30) + (1 << 29) + (1 << 28);
const DAY: u32 = OWN + 1000;
const HIT: u32 = OWN + 2000;
const STUDY: u32 = OWN + 3000;

#[derive(serde::Serialize, serde::Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
struct Page { plan: Vec<String>, notes: Vec<(Nanos, String)> }

#[derive(Default)]
pub struct Journal {
    day: i64,
    read: Option<i64>,
    page: Page,
    files: Option<Vec<i64>>,
    edit: Option<(bool, usize)>,
    text: String,
    fresh: bool,
    add: String,
    find: String,
    found: Vec<(i64, String)>,
    top: i32,
    study: u32,
    input: Option<usize>,
    value: String,
    long: i32,
}

#[derive(Clone, PartialEq, Debug)]
enum Bit { Word(String), Value(String, u8) }

fn prices(text: &str, last: f64, tick: f64) -> Vec<(f64, String)> {
    let mut out = vec![];
    let mut words: Vec<&str> = vec![];
    for w in text.split_whitespace() {
        let bare = w.trim_matches(|c: char| !c.is_ascii_digit() && c != '-');
        match price(bare, last, tick) {
            Some(p) => {
                while words.last().is_some_and(|w| matches!(*w, "at" | "is" | "the" | "to" | "of" | "near")) { words.pop(); }
                out.push((p, words[words.len().saturating_sub(4)..].join(" ")));
                words.clear();
            }
            None => { words.push(w.trim_end_matches([',', '.', ':', ';'])); if w.ends_with(['.', ',', ';', ':']) { words.push(""); } }
        }
        if words.last() == Some(&"") { words.clear(); }
    }
    out
}
fn price(s: &str, last: f64, tick: f64) -> Option<f64> {
    let v: f64 = s.replace(',', "").parse().ok()?;
    let n = v / tick;
    (last != 0.0 && (v / last - 1.0).abs() < 0.12 && (n - n.round()).abs() < 1e-6).then_some(v)
}
fn bits(text: &str, last: f64, tick: f64) -> Vec<Bit> {
    let mut v = vec![];
    for w in text.split_whitespace() {
        let bare = w.trim_matches(|c: char| !c.is_ascii_digit() && c != '-');
        if price(bare, last, tick).is_none() { v.push(Bit::Word(w.into())); continue; }
        let (a, z) = w.split_once(bare).unwrap_or(("", ""));
        if !a.is_empty() { v.push(Bit::Word(a.into())); }
        v.push(Bit::Value(bare.into(), 1));
        if !z.is_empty() { v.push(Bit::Word(z.into())); }
    }
    v
}
fn results(fills: &[Fill], worth: impl Fn(&str) -> f64, day: impl Fn(Nanos) -> i64) -> BTreeMap<i64, (u32, f64)> {
    let mut pos: BTreeMap<&str, (i64, f64)> = BTreeMap::new();
    let mut out: BTreeMap<i64, (u32, f64)> = BTreeMap::new();
    for f in fills {
        let q = f.qty as i64 * if f.side == Side::Buy { 1 } else { -1 };
        let (n, avg) = pos.entry(&f.sym).or_default();
        let d = out.entry(day(f.ts)).or_default();
        if *n != 0 && n.signum() != q.signum() {
            let c = n.abs().min(q.abs());
            d.0 += 1;
            d.1 += (f.px as f64 - *avg) * (c * n.signum()) as f64 * worth(&f.sym);
        }
        let new = *n + q;
        if new == 0 { *avg = 0.0; } else if *n == 0 || n.signum() != new.signum() { *avg = f.px as f64; } else if new.abs() > n.abs() { *avg = (*avg * n.abs() as f64 + f.px as f64 * q.abs() as f64) / new.abs() as f64; }
        *n = new;
    }
    out
}
fn weekday(d: i64) -> &'static str { ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][(d + 3).rem_euclid(7) as usize] }

fn flow(u: &mut Ui, r: Rect, y0: i32, v: &[Bit], f: Font, lh: i32) -> (i32, Vec<Rect>) {
    let t = u.t;
    let b = Font { weight: 600, ..f };
    let gap = u.c.text_w("n", f) / 2 + 1;
    let (mut x, mut y, mut hits) = (r.x, y0, vec![]);
    let mut glue = false;
    for q in v {
        let (s, chip) = match q { Bit::Word(s) => (s, None), Bit::Value(s, c) => (s, Some(*c)) };
        let w = u.c.text_w(s, if chip.is_some() { b } else { f }) + if chip.is_some() { u.px(14) } else { 0 };
        let close = chip.is_none() && glue && s.starts_with([',', '.', ';', ':']);
        if close { x -= gap - 1; }
        if x + w > r.r() && x > r.x && !close { x = r.x; y += lh; }
        let z = rect(x, y, w, lh);
        if let Some(c) = chip {
            let q = rect(x, y + u.px(2), w, lh - u.px(5));
            if q.y >= r.y - lh && q.b() <= r.b() + lh {
                u.fill(q, if c == 2 { t.accent } else if u.over(q) { t.hover } else { t.raised });
                if c == 1 { u.fill(rect(q.x, q.b() - u.px(2), q.w, u.px(2)), t.accent); }
                u.c.text_in(q, s, b, if c == 2 { crate::lead::over(t.accent) } else if c == 1 { t.accent } else { t.text }, Align::Center);
            }
            hits.push(q);
        } else { u.c.text_in(z, s, f, t.text, Align::Left); }
        x += w + gap;
        glue = chip.is_some();
    }
    (y + lh - y0, hits)
}

impl App {
    pub fn on_journal(&self) -> bool { self.set.look == 7 }
    fn local_day(&self, ts: Nanos) -> i64 { (ts.div_euclid(SEC) + af_chart::time::offset(self.set.zone, ts)).div_euclid(86_400) }
    fn journal_day(&self) -> i64 { if self.journal.day == 0 { self.local_day(crate::data::now()) } else { self.journal.day } }
    fn journal_file(&self, d: i64) -> std::path::PathBuf { self.root.join("Journal").join(format!("{}.json", crate::grid::ymd(d as f64))) }
    fn journal_read(&self, d: i64) -> Page { std::fs::read(self.journal_file(d)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
    fn journal_keep(&mut self) {
        let Some(d) = self.journal.read else { return };
        let p = self.journal_file(d);
        let _ = std::fs::create_dir_all(p.parent().unwrap());
        let part = p.with_extension("part");
        let done = serde_json::to_vec_pretty(&self.journal.page).map_err(|e| e.to_string()).and_then(|b| std::fs::write(&part, b).and_then(|_| std::fs::rename(&part, &p)).map_err(|e| e.to_string()));
        if let Err(e) = done { self.say(format!("The page could not be saved: {e}")); }
        self.journal.files = None;
        for k in self.journal_keys() { self.redraw(k); }
    }
    fn journal_days(&self) -> Vec<i64> {
        std::fs::read_dir(self.root.join("Journal")).into_iter().flatten().flatten().filter_map(|e| { let n = e.file_name().into_string().ok()?; crate::grid::parse_ymd(n.strip_suffix(".json")?).map(|d| d as i64) }).collect()
    }
    fn journal_load(&mut self) {
        let d = self.journal_day();
        if self.journal.read != Some(d) {
            (self.journal.page, self.journal.read, self.journal.edit) = (self.journal_read(d), Some(d), None);
            for k in self.journal_keys() { self.redraw(k); }
        }
        if self.journal.files.is_none() { self.journal.files = Some(self.journal_days()); }
    }
    pub fn plan_lines(&self, k: u32) -> Vec<(f64, String)> {
        let Some(c) = self.charts.get(&k).filter(|c| self.on_journal() && !c.set.flow) else { return vec![] };
        let last = c.s.bars.last().map_or(0.0, |b| b.c as f64 * c.set.tick);
        self.journal.page.plan.iter().flat_map(|p| prices(p, last, c.set.tick)).collect()
    }
    fn journal_keys(&self) -> Vec<u32> { self.tiles().iter().map(|t| t.0).collect() }
    pub fn journal_margins(&self) -> [i32; 4] {
        let ((w, h), s) = (self.room(), sys::scale(self.main));
        let px = |v: i32| (v as f32 * s) as i32;
        let right = if w > px(1000) { px(LIVE) } else { 0 };
        let (top, low) = match self.watch.page {
            1 => (0, h * 3 / 5),
            2 => if self.stage.study != 0 { (h * 9 / 20, 0) } else { (h * 8 / 25, h * 6 / 25) },
            _ => (self.journal.top.clamp(px(38), h * 3 / 10), (h * 3 / 10).min(px(300))),
        };
        [px(RAIL), px(HEAD) + top, right, px(FOOT) + low]
    }
    pub fn journal_docks(&self) -> [Rect; 2] {
        let ((w, h), [l, t, r, _], s) = (self.room(), self.journal_margins(), sys::scale(self.main));
        let px = |v: i32| (v as f32 * s) as i32;
        [rect(l, px(HEAD), (w - l - r).max(10), (t - px(HEAD)).max(10)), rect(l, px(HEAD), (w - l).max(10), (h - px(HEAD + FOOT)).max(10))]
    }
    pub fn journal_rects(&self) -> Vec<(u32, Rect)> {
        let ((w, h), s) = (sys::client(self.mdi), sys::scale(self.main));
        let v = self.journal_keys();
        let Some(k) = self.active().filter(|k| v.contains(k)).or(v.first().copied()) else { return vec![] };
        let rest: Vec<u32> = v.iter().copied().filter(|q| *q != k).take(4).collect();
        let gap = (8.0 * s) as i32;
        if rest.is_empty() || self.watch.page != 0 || self.solo || h < (330.0 * s) as i32 { return vec![(k, rect(gap, 0, w - 2 * gap, h))]; }
        let low = h * 3 / 10;
        let n = rest.len() as i32;
        let one = (w - gap) / n;
        std::iter::once((k, rect(gap, 0, w - 2 * gap, h - low - gap))).chain(rest.iter().enumerate().map(|(i, q)| (*q, rect(gap + i as i32 * one, h - low, one - gap, low)))).collect()
    }
    pub fn journal_key(&mut self, vk: u16, m: Mods) -> Option<bool> {
        if !self.tool.is_empty() { return None; }
        if m == (Mods { shift: true, ..Default::default() }) && (0x25..=0x28).contains(&vk) {
            let v = self.journal_keys();
            let i = self.active().and_then(|k| v.iter().position(|q| *q == k)).unwrap_or(0) as i32 + if vk < 0x27 { -1 } else { 1 };
            if let Some(k) = v.get(i.rem_euclid(v.len().max(1) as i32) as usize) { self.bring(*k); self.layout(); }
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
    fn journal_go(&mut self, d: i64) {
        let today = self.local_day(crate::data::now());
        self.journal.day = if d == today { 0 } else { d };
        self.journal_load();
        let end = (d + 1) * 86_400;
        let end = (end - af_chart::time::offset(self.set.zone, end * SEC)) * SEC;
        for k in self.journal_keys() {
            let lock = self.charts[&k].set.lock_fill;
            let Some(c) = self.charts.get_mut(&k).filter(|c| !c.is_tpo() && !c.s.is_empty()) else { continue };
            let at = c.s.len() as f64 - 1.0 - c.index_of(end - 1);
            if d == today || at < 1.0 { c.look.to_end(lock); } else { c.look.set_pos(at as f32); }
            self.redraw(k);
        }
        self.watch_page(0);
    }
    fn go_journal(&mut self, run: u32) {
        match run {
            STUDY.. => { self.journal.study = run - STUDY; self.journal.input = None; if self.stage.study != 0 { let w = self.stage.study; self.save_dlg(w); sys::later(move || sys::destroy(w)); } }
            HIT.. => if let Some(d) = self.journal.found.get((run - HIT) as usize).map(|x| x.0) { self.journal.find.clear(); self.journal_go(d); },
            DAY.. => if let Some(d) = self.page_list().get((run - DAY) as usize).map(|x| x.0) { self.journal_go(d); },
            OWN => if let Some(k) = self.active() { let d = self.charts.get(&k).and_then(|c| Some(Dlg::study(k, c, c.studies.iter().position(|s| s.set.id == self.journal.study)?))); if let Some(d) = d { self.open_dlg(d); } },
            _ => {}
        }
        sys::redraw(self.main);
    }
    fn page_list(&self) -> Vec<(i64, u32, f64)> {
        let r = results(&self.trade.fills, |s| self.trade.worth(s), |t| self.local_day(t));
        let mut v: Vec<i64> = r.keys().copied().chain(self.journal.files.iter().flatten().copied()).chain([self.local_day(crate::data::now())]).collect();
        v.sort_unstable();
        v.dedup();
        v.into_iter().rev().map(|d| { let x = r.get(&d).copied().unwrap_or_default(); (d, x.0, x.1) }).collect()
    }
    fn set_input(&mut self, k: u32, id: u32, i: usize, v: f64) {
        let Some(s) = self.charts.get_mut(&k).and_then(|c| c.studies.iter_mut().find(|s| s.set.id == id)) else { return };
        let Some(x) = s.set.inputs.get_mut(i) else { return };
        if *x != v { *x = v; self.after_studies(k); }
    }

    pub fn paint_journal(&mut self, c: &mut Canvas) {
        self.account(self.active());
        self.journal_load();
        let mut j = std::mem::take(&mut self.journal);
        let was = (j.page.clone(), j.top);
        let mut mem = std::mem::take(&mut self.mem);
        let mut u = Ui::new(c, &mut mem, self.main);
        let (t, all, m) = (u.t, u.c.bounds(), self.journal_margins_of(&j));
        u.fill(all, t.bg);
        let foot = rect(0, all.h - u.px(FOOT), all.w, u.px(FOOT));
        let mut set = None;
        let days = { self.journal.files = j.files.clone(); self.page_list() };
        let mut run = u.scope(1, |u| self.paint_rail(u, rect(0, 0, m[0], foot.y), &mut j, &days));
        let side = if self.stage.term != 0 { 0 } else { m[2] };
        let body = rect(m[0], 0, all.w - m[0] - side, foot.y);
        run = u.scope(2, |u| self.paint_title_line(u, rect(body.x, 0, body.w, u.px(HEAD)), &j, &days)).max(run);
        if self.stage.term == 0 {
            if side > 0 { run = u.scope(3, |u| self.paint_now(u, rect(all.w - side, 0, side, foot.y))).max(run); }
            let up = rect(body.x + u.px(20), u.px(HEAD), body.w - u.px(36), m[1] - u.px(HEAD));
            let low = rect(up.x, all.h - m[3], up.w, foot.y - (all.h - m[3]));
            match self.watch.page {
                1 => { let q = rect(low.x, low.y + u.px(12), low.w, low.h - u.px(16)); run = u.scope(4, |u| columns(u, self, q, &(0..funcs::GROUPS.len()).collect::<Vec<_>>(), 180)).max(run); }
                2 => {
                    if self.stage.study == 0 { let (r, s) = u.scope(5, |u| self.paint_sentences(u, up, &mut j)); run = r.max(run); set = s; }
                    if low.h > 0 { run = u.scope(6, |u| self.paint_more(u, low, &j)).max(run); }
                }
                _ => {
                    u.scope(7, |u| self.paint_plan(u, up, &mut j));
                    run = u.scope(8, |u| self.paint_notes(u, low, &mut j)).max(run);
                }
            }
        }
        run = u.scope(9, |u| self.paint_foot_line(u, foot, &[("/", "In the page: any function", 0), ("Enter", if self.solo { "All charts" } else { "This chart only" }, 0), ("Shift+Arrows", "Next chart", 0), ("", "New symbol", 32929)])).max(run);
        u.finish();
        self.mem = mem;
        let line = j.add.strip_prefix('/').map(String::from);
        if line.is_some() { j.add.clear(); self.mem.focus = 0; }
        let (kept, moved) = (was.0 == j.page, was.1 != j.top);
        self.journal = j;
        if !kept { self.journal_keep(); }
        if moved { self.layout(); }
        if let Some((k, id, i, v)) = set { self.set_input(k, id, i, v); }
        if let Some(l) = line { return self.open_line(&l); }
        if run >= OWN { self.go_journal(run); } else if (PAGE..PAGE + 10).contains(&run) { let p = (run - PAGE) as usize; self.watch_page(if p == self.watch.page { 0 } else { p }); } else if run >= crate::watch::OWN { self.go_watch(run); } else if run > 0 { self.go_lead(run); }
    }
    fn journal_margins_of(&mut self, j: &Journal) -> [i32; 4] { self.journal.top = j.top; self.journal_margins() }
    fn paint_rail(&self, u: &mut Ui, mut r: Rect, j: &mut Journal, days: &[(i64, u32, f64)]) -> u32 {
        let (t, mut run) = (u.t, 0);
        let (b, small, num) = (u.bold(), u.small(), u.num_font());
        u.fill(r, t.panel);
        r = rect(r.x + u.px(8), r.y + u.px(10), r.w - u.px(16), r.h - u.px(14));
        u.c.text_in(rect(r.x + u.px(6), r.y, r.w, u.px(24)), &self.books.get(self.cur).map_or(String::new(), |b| b.name.clone()), Font { px: u.px(17), ..b }, t.text, Align::Left);
        r.top(u.px(32));
        let id = u.id("find");
        let q = r.top(u.px(28));
        if u.edit(id, q, &mut j.find) {
            let f = j.find.to_lowercase();
            j.found.clear();
            if f.len() > 1 { for (d, ..) in days { let p = self.journal_read(*d); j.found.extend(p.plan.into_iter().chain(p.notes.into_iter().map(|n| n.1)).filter(|x| x.to_lowercase().contains(&f)).map(|x| (*d, x))); } }
        }
        if j.find.is_empty() { u.c.text_in(rect(q.x + u.px(8), q.y, q.w, q.h), "Find in all pages", small, t.faint, Align::Left); }
        r.top(u.px(8));
        let month = r.bottom(u.px(170));
        if j.find.len() > 1 {
            if j.found.is_empty() { u.c.text_in(r.top(u.px(30)), "Nothing found", small, t.dim, Align::Left); }
            for (i, (d, x)) in j.found.iter().enumerate() {
                let q = r.top(u.px(44));
                if q.h < u.px(44) { break; }
                if u.over(q) { u.fill(q, t.hover); }
                u.c.text_in(rect(q.x + u.px(6), q.y + u.px(3), q.w, u.px(19)), &crate::grid::ymd(*d as f64), b, t.text, Align::Left);
                u.c.text_in(rect(q.x + u.px(6), q.y + u.px(22), q.w - u.px(8), u.px(17)), x, small, t.dim, Align::Left);
                if u.clicked(q) { run = HIT + i as u32; }
            }
        } else {
            let most = days.iter().map(|d| d.2.abs()).fold(1.0, f64::max);
            let (on, today) = (j.read, self.local_day(crate::data::now()));
            for (i, (d, n, pl)) in days.iter().enumerate() {
                let q = r.top(u.px(48));
                if q.h < u.px(48) { break; }
                let q = rect(q.x, q.y, q.w, q.h - u.px(3));
                if on == Some(*d) { u.fill(q, t.raised); } else if u.over(q) { u.fill(q, t.hover); }
                let col = if *pl > 0.0 { t.up } else if *pl < 0.0 { t.down } else { t.dim };
                u.c.text_in(rect(q.x + u.px(8), q.y + u.px(3), q.w, u.px(20)), weekday(*d), b, t.text, Align::Left);
                let note = if *d == today { "Today".into() } else { crate::grid::ymd(*d as f64) };
                u.c.text_in(rect(q.x + u.px(8), q.y + u.px(23), q.w, u.px(17)), &if *n > 0 { format!("{note}, {n} trade{}", if *n == 1 { "" } else { "s" }) } else { note }, small, t.dim, Align::Left);
                if *n > 0 { u.c.text_in(rect(q.x, q.y + u.px(3), q.w - u.px(8), u.px(20)), &format!("{pl:+.0}"), num, col, Align::Right); }
                let w = (pl.abs() / most * q.w as f64) as i32;
                u.fill(rect(q.r() - w, q.b() - u.px(3), w, u.px(3)), col);
                if u.clicked(q) { run = DAY + i as u32; }
            }
        }
        let mut z = month;
        u.c.text_in(z.top(u.px(24)), "Last twenty days", small, t.dim, Align::Left);
        let today = self.local_day(crate::data::now());
        let v: Vec<i64> = (0..).map(|i| today - i).filter(|d| (d + 3).rem_euclid(7) < 5).take(20).collect();
        let most = days.iter().map(|d| d.2.abs()).fold(1.0, f64::max);
        let w = (z.w / 5).min(u.px(33));
        for (i, d) in v.iter().rev().enumerate() {
            let q = rect(z.x + (i as i32 % 5) * w, z.y + (i as i32 / 5) * w, w - u.px(3), w - u.px(3));
            let pl = days.iter().find(|x| x.0 == *d).map_or(0.0, |x| x.2);
            u.fill(q, if pl == 0.0 { t.field } else { lerp(t.panel, if pl > 0.0 { t.up } else { t.down }, 0.25 + 0.6 * (pl.abs() / most) as f32) });
            if u.over(q) { u.c.frame(q, t.accent); }
            if let (true, Some(k)) = (u.clicked(q), days.iter().position(|x| x.0 == *d)) { run = DAY + k as u32; }
        }
        run
    }
    pub fn paint_term_pages(&self, u: &mut Ui, r: Rect) -> u32 {
        let (t, mut run, b) = (u.t, 0, u.bold());
        let v = self.term_pages();
        let w = r.w / v.len().max(1) as i32;
        for (i, name) in v.iter().enumerate() {
            let q = rect(r.x + i as i32 * w, r.y, w - 1, r.h);
            if u.over(q) { u.fill(q, t.hover); }
            u.c.text_in(q, name, b, t.text, Align::Center);
            if u.clicked(q) { run = funcs::TERM + i as u32; }
        }
        run
    }
    fn paint_title_line(&self, u: &mut Ui, r: Rect, j: &Journal, days: &[(i64, u32, f64)]) -> u32 {
        let (t, mut run, b, small) = (u.t, 0, u.bold(), u.small());
        if self.stage.term != 0 {
            return self.paint_term_pages(u, r);
        }
        let q = rect(r.x + u.px(20), u.px(6), r.w - u.px(40), r.h - u.px(8));
        let big = Font { px: u.px(28), weight: 700, ..u.font() };
        let d = j.read.unwrap_or(0);
        let c = self.active().and_then(|k| self.charts.get(&k));
        let (name, note) = match (self.watch.page, c) {
            (2, Some(c)) => (c.studies.iter().find(|s| s.set.id == j.study).map_or("Indicators".into(), |s| s.name()), format!("on {} {}", short(&c.set.symbol), c.set.period().name())),
            (1, _) => ("All functions".into(), String::new()),
            (_, c) => (weekday(d).into(), format!("{}, {}", crate::grid::ymd(d as f64), c.map_or(String::new(), |c| c.set.desc.clone()))),
        };
        let w = u.c.text_w(&name, big);
        u.c.text_in(q, &name, big, t.text, Align::Left);
        u.c.text_in(rect(q.x + w + u.px(14), q.y + u.px(6), q.w - w, q.h - u.px(6)), &note, u.font(), t.dim, Align::Left);
        if self.watch.page == 0 {
            let pl = if j.day == 0 { self.trade.today(&self.set) + 0.0 } else { days.iter().find(|x| x.0 == d).map_or(0.0, |x| x.2) };
            u.c.text_in(q, &format!("{pl:+.2}"), Font { px: u.px(18), weight: 600, ..u.num_font() }, if pl > 0.0 { t.up } else if pl < 0.0 { t.down } else { t.dim }, Align::Right);
        } else {
            let z = rect(q.r() - u.px(110), q.y + u.px(6), u.px(110), u.px(28));
            u.fill(z, if u.over(z) { t.hover } else { t.raised });
            u.c.text_in(z, "Back to the page", small, t.text, Align::Center);
            if u.clicked(z) { run = PAGE + self.watch.page as u32; }
        }
        run
    }
    fn page_market(&self) -> (f64, f64) { self.active().and_then(|k| self.charts.get(&k)).and_then(|c: &Chart| Some((c.s.bars.last()?.c as f64 * c.set.tick, c.set.tick))).unwrap_or((0.0, 1.0)) }
    fn paint_field(&self, u: &mut Ui, q: Rect, j: &mut Journal) -> bool {
        let id = u.id("text");
        if std::mem::take(&mut j.fresh) { u.focus_end(id); } else if u.m_focus() != id { return true; }
        let done = u.eat(13) | u.eat(0x1b);
        u.edit(id, q, &mut j.text);
        done
    }
    fn paint_plan(&self, u: &mut Ui, r: Rect, j: &mut Journal) {
        let t = u.t;
        let f = Font { px: u.px(16), ..u.font() };
        let (last, tick) = self.page_market();
        let lh = u.px(28);
        let mut y = r.y;
        let mut start = None;
        let old = u.c.clip(r);
        for i in 0..j.page.plan.len() {
            if j.edit == Some((true, i)) {
                let done = self.paint_field(u, rect(r.x - u.px(6), y, r.w, lh), j);
                y += lh;
                if done { j.edit = None; let s = std::mem::take(&mut j.text).trim().to_string(); if s.is_empty() { j.page.plan.remove(i); u.again(); break; } j.page.plan[i] = s; u.again(); }
                continue;
            }
            let (h, _) = flow(u, r, y, &bits(&j.page.plan[i], last, tick), f, lh);
            if u.clicked(rect(r.x, y, r.w, h)) { start = Some(i); }
            y += h;
        }
        if j.page.plan.is_empty() || u.over(rect(r.x, y, r.w, lh)) && j.edit.is_none() && y + lh <= r.b() {
            u.c.text_in(rect(r.x, y, r.w, lh), if j.page.plan.is_empty() { "Write your plan. Each price in it is drawn on the chart." } else { "Go on with the plan" }, f, t.faint, Align::Left);
            if u.clicked(rect(r.x, y, r.w, lh)) { j.page.plan.push(String::new()); start = Some(j.page.plan.len() - 1); }
            if j.page.plan.is_empty() { y += lh; }
        }
        u.c.set_clip(old);
        if let Some(i) = start { (j.text, j.edit, j.fresh) = (j.page.plan[i].clone(), Some((true, i)), true); u.again(); }
        j.top = y - r.y + u.px(10);
    }
    fn paint_notes(&self, u: &mut Ui, mut r: Rect, j: &mut Journal) -> u32 {
        let t = u.t;
        let f = Font { px: u.px(15), ..u.font() };
        let lh = u.px(26);
        r.top(u.px(8));
        let (last, tick) = self.page_market();
        let d = j.read.unwrap_or(0);
        let line = r.bottom(u.px(36));
        let mut v: Vec<(Nanos, Option<usize>, Vec<Bit>)> = self.trade.fills.iter().filter(|x| self.local_day(x.ts) == d).map(|x| {
            let px = self.trade.text(&x.sym, x.px);
            let w = |s: &str| Bit::Word(s.into());
            (x.ts, None, vec![w(if x.side == Side::Buy { "Bought" } else { "Sold" }), Bit::Value(x.qty.to_string(), 0), w(&short(&x.sym)), w("at"), Bit::Value(px, 0), w(".")])
        }).collect();
        v.extend(j.page.notes.iter().enumerate().map(|(i, n)| (n.0, Some(i), bits(&n.1, last, tick))));
        v.sort_by_key(|x| x.0);
        let id = u.id("notes");
        let long = j.long;
        let y0 = u.scroll(id, r, long);
        let old = u.c.clip(r);
        let mut y = r.y - y0;
        let (mut start, mut drop) = (None, None);
        for (ts, i, b) in &v {
            let l = ts.div_euclid(SEC) + af_chart::time::offset(self.set.zone, *ts);
            u.c.text_in(rect(r.x, y, u.px(50), lh), &crate::grid::hms(l.rem_euclid(86_400) as f64).chars().take(5).collect::<String>(), u.small(), t.dim, Align::Left);
            let q = rect(r.x + u.px(52), r.y, r.w - u.px(66), r.h);
            if i.is_some() && j.edit == i.map(|i| (false, i)) {
                if self.paint_field(u, rect(q.x - u.px(6), y, q.w, lh), j) { drop = *i; }
                y += lh;
                continue;
            }
            let (h, _) = flow(u, q, y, b, f, lh);
            if i.is_some() && r.has(u.inp().mx, u.inp().my) && u.clicked(rect(q.x, y, q.w, h)) { start = *i; }
            y += h;
        }
        u.c.set_clip(old);
        let all = y + y0 - r.y;
        if all != j.long { j.long = all; if all > r.h { u.to_end(id); } u.again(); }
        if let Some(i) = drop {
            j.edit = None;
            let s = std::mem::take(&mut j.text).trim().to_string();
            if s.is_empty() { j.page.notes.remove(i); } else { j.page.notes[i].1 = s; }
            u.again();
        } else if let Some(i) = start { (j.text, j.edit, j.fresh) = (j.page.notes[i].1.clone(), Some((false, i)), true); u.again(); }
        let id = u.id("add");
        let q = rect(line.x - u.px(6), line.y + u.px(4), line.w, u.px(28));
        if u.m_focus() == id && u.eat(13) {
            let s = std::mem::take(&mut j.add).trim().to_string();
            let ts = if j.day == 0 { crate::data::now() } else { let e = (d + 1) * 86_400 - 1; (e - af_chart::time::offset(self.set.zone, e * SEC)) * SEC };
            if !s.is_empty() { j.page.notes.push((ts, s)); }
            u.again();
        }
        u.edit(id, q, &mut j.add);
        if j.add.is_empty() { u.c.text_in(rect(q.x + u.px(10), q.y, q.w, q.h), "Write, or type / for a chart, an indicator or any function", f, t.faint, Align::Left); }
        0
    }
    fn paint_sentences(&self, u: &mut Ui, mut r: Rect, j: &mut Journal) -> (u32, Option<(u32, u32, usize, f64)>) {
        let (t, mut run, mut set) = (u.t, 0, None);
        let (small, b) = (u.small(), u.bold());
        let Some(c) = self.active().and_then(|k| self.charts.get(&k)) else { return (0, None) };
        let Some(s) = c.studies.iter().find(|s| s.set.id == j.study).or(c.studies.first()) else {
            u.c.text_in(r, "This chart has no indicators. Choose one below to add it.", u.font(), t.dim, Align::Center);
            return (0, None);
        };
        if j.study != s.set.id { j.study = s.set.id; j.input = None; u.again(); }
        let mut foot = r.bottom(u.px(38));
        foot.top(u.px(4));
        foot.bottom(u.px(6));
        let z = foot.right(u.px(120));
        u.fill(z, if u.over(z) { t.hover } else { t.raised });
        u.c.text_in(z, "Show as a list", b, t.text, Align::Center);
        if u.clicked(z) { run = OWN; }
        u.c.text_in(foot, "Click a value to change it. Colors, lines and alerts are in the list.", small, t.dim, Align::Left);
        let v: Vec<(usize, &crate::chart::InDef)> = s.def.inputs.iter().enumerate().filter(|(i, d)| !matches!(d.kind, Kind::Color | Kind::Text) && s.set.inputs.len() > *i).collect();
        let mut line = vec![];
        for (i, d) in &v {
            let x = s.set.inputs[*i];
            let text = match d.kind { Kind::Time => crate::grid::hms(x), Kind::Date => crate::grid::ymd(x), _ => said(&s.def, *i, x) };
            line.extend(d.name.split_whitespace().map(|w| Bit::Word(w.into())));
            let on = if j.input == Some(*i) { 2 } else { (x != d.def) as u8 };
            line.push(Bit::Value(if text.is_empty() { "None".into() } else { text }, on));
            line.push(Bit::Word(".".into()));
        }
        let id = u.id("inputs");
        let y0 = u.scroll(id, r, j.long);
        r.right(u.px(12));
        let old = u.c.clip(r);
        let (h, hits) = flow(u, r, r.y - y0, &line, Font { px: u.px(15), ..u.font() }, u.px(28));
        if h != j.long { j.long = h; u.again(); }
        let inside = r.has(u.inp().mx, u.inp().my);
        for ((i, d), q) in v.iter().zip(&hits) {
            let list = crate::watch::OWN as u64 * 7 + *i as u64;
            if let (Some(n), false) = (u.picked(list), d.choices.is_empty()) { set = Some((c.key, s.set.id, *i, n as f64)); }
            if j.input == Some(*i) {
                let id = u.id("value");
                if std::mem::take(&mut j.fresh) { u.focus_end(id); }
                let done = u.eat(13);
                let gone = u.m_focus() != id;
                u.edit(id, rect(q.x, q.y, q.w.max(u.px(90)), q.h), &mut j.value);
                if done || gone { if let Ok(v) = j.value.trim().parse::<f64>() { set = Some((c.key, s.set.id, *i, v.clamp(d.min, d.max))); } j.input = None; u.again(); }
            } else if inside && u.clicked(*q) {
                let x = s.set.inputs[*i];
                if d.kind == Kind::Bool { set = Some((c.key, s.set.id, *i, (x == 0.0) as u8 as f64)); }
                else if !d.choices.is_empty() { u.pop(list, &d.choices); }
                else if matches!(d.kind, Kind::Num | Kind::Int) { (j.input, j.value, j.fresh) = (Some(*i), crate::term::big(x).replace(',', ""), true); u.again(); }
                else { run = OWN; }
            }
        }
        u.c.set_clip(old);
        (run, set)
    }
    fn paint_more(&self, u: &mut Ui, mut r: Rect, j: &Journal) -> u32 {
        let (t, mut run, b) = (u.t, 0, u.bold());
        r.top(u.px(8));
        let Some(c) = self.active().and_then(|k| self.charts.get(&k)) else { return 0 };
        let chips = |u: &mut Ui, r: &mut Rect, v: &[(String, u32, bool)]| {
            let (mut hit, lh) = (0, u.px(30));
            let mut x = r.x;
            for (n, id, on) in v {
                let w = u.c.text_w(n, b) + u.px(18);
                if x + w > r.r() && x > r.x { x = r.x; r.top(lh); }
                if r.h < lh { break; }
                let q = rect(x, r.y, w, lh - u.px(4));
                u.fill(q, if *on { t.accent } else if u.over(q) { t.hover } else { t.raised });
                u.c.text_in(q, n, b, if *on { crate::lead::over(t.accent) } else { t.text }, Align::Center);
                if u.clicked(q) { hit = *id; }
                x += w + u.px(5);
            }
            r.top(lh);
            hit
        };
        if !c.studies.is_empty() {
            u.c.text_in(r.top(u.px(24)), "On this chart", b, t.accent, Align::Left);
            let v: Vec<_> = c.studies.iter().map(|s| (s.name(), STUDY + s.set.id, s.set.id == j.study)).collect();
            run = chips(u, &mut r, &v).max(run);
        }
        let g = self.watch.group[2].clamp(1, GROUPS.len()) - 1;
        let mut q = r.top(u.px(28));
        u.c.text_in(q.left(u.px(100)), "Add another", b, t.accent, Align::Left);
        let names: Vec<String> = GROUPS.iter().map(|x| x.to_string()).collect();
        let w = u.c.text_w(&names[g], u.font()) + u.px(40);
        if let Some(i) = u.menu(q.left(w), &format!("{}  \u{25be}", names[g]), &names) { run = crate::watch::OWN + 11 + i as u32; }
        let mut v: Vec<_> = self.lib.defs.iter().enumerate().filter(|(_, d)| d.in_group(g)).map(|(i, d)| (d.name.clone(), crate::watch::OWN + 2000 + i as u32, false)).collect();
        v.sort();
        v.insert(0, ("Find by name".into(), funcs::LINE, false));
        chips(u, &mut r, &v).max(run)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_of_the_plan_are_found_with_their_words() {
        let s = "Buy 2 if price holds the point of control at 7441.25, first target the value area high at 7444.75. Wrong below 7,439.50. Not 7441.30.";
        assert_eq!(prices(s, 7440.0, 0.25), [(7441.25, "the point of control".to_string()), (7444.75, "the value area high".into()), (7439.5, "Wrong below".into())]);
        assert!(prices(s, 0.0, 0.25).is_empty() && prices(s, 27_000.0, 0.25).is_empty());
        let b = bits("high at (7444.75), so", 7440.0, 0.25);
        assert_eq!(b, [Bit::Word("high".into()), Bit::Word("at".into()), Bit::Word("(".into()), Bit::Value("7444.75".into(), 1), Bit::Word("),".into()), Bit::Word("so".into())]);
    }
    #[test]
    fn a_result_counts_on_the_day_the_position_was_closed() {
        let f = |ts: i64, buy: bool, px: i64, qty: u32| Fill { ts, sym: "ES".into(), side: if buy { Side::Buy } else { Side::Sell }, px, qty, tag: String::new() };
        let v = [f(0, true, 100, 1), f(1, true, 103, 2), f(2, false, 104, 1), f(10, false, 100, 3), f(20, true, 90, 1)];
        let r = results(&v, |_| 12.5, |t| t / 10);
        assert_eq!(r[&0], (1, 25.0));
        assert_eq!(r[&1], (1, -50.0));
        assert_eq!(r[&2], (1, 125.0));
    }
    #[test]
    fn the_first_day_was_a_thursday() { assert_eq!((weekday(0), weekday(20_449)), ("Thursday", "Saturday")); }
}
