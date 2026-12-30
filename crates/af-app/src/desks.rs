use crate::data::now;
use crate::model::show;
use crate::news::{self, News};
use crate::term::{facts, part as body, last, signed, wrap, Pane, Pick};
use crate::{web, App};
use af_core::Nanos;
use af_ui::gfx::lerp;
use af_ui::ui::Ui;
use af_ui::{rect, Align, Font, Rect, Rgb};
use std::collections::HashMap;

const SEC: i64 = 1_000_000_000;
const MIN: i64 = 60 * SEC;
type Place = [i32; 4];
#[derive(Clone, Copy, PartialEq, Debug)]
enum What { Say(&'static str), Lead, Markets, Week, Stories, Moved, Words }
pub struct Page { pub name: &'static str, parts: &'static [(&'static str, What, Place)] }
use What::*;
pub const FRONT: &[Page] = &[
    Page { name: "Front", parts: &[("", Lead, [0, 0, 12, 15]), ("Latest", Say("NEWS"), [0, 15, 12, 9]), ("Coming up", Say("CALENDAR NEXT"), [12, 0, 6, 12]), ("Next Fed meetings", Say("RATES"), [12, 12, 6, 12]), ("Markets", Markets, [18, 0, 6, 15]), ("Large traders", Say("COT"), [18, 15, 6, 9])] },
    Page { name: "Economy", parts: &[("This week", Week, [0, 0, 24, 13]), ("Inflation, percent a year", Say("INFLATION"), [0, 13, 9, 11]), ("The release", Say("RELEASE !"), [9, 13, 7, 11]), ("What the Fed may do next", Say("RATES"), [16, 13, 8, 11])] },
    Page { name: "Futures", parts: &[("The contract", Say("$ QUOTE"), [0, 0, 7, 13]), ("Price by month", Say("$ CURVE"), [7, 0, 9, 13]), ("Average month", Say("$ SEASON"), [16, 0, 8, 13]), ("Large traders", Say("COT %"), [0, 13, 9, 11]), ("Moves with", Say("CORR % ES ZN GC CL 6E"), [9, 13, 8, 11]), ("Biggest movers", Say("MOVERS"), [17, 13, 7, 11])] },
    Page { name: "Currencies", parts: &[("Currencies", Say("CURRENCIES"), [0, 0, 10, 24]), ("Forward rates", Say("FORWARD"), [10, 0, 14, 11]), ("European Central Bank", Say("ECB"), [10, 11, 7, 13]), ("Bank of Japan", Say("BOJ"), [17, 11, 7, 13])] },
    Page { name: "Rates", parts: &[("Next Fed meetings", Say("RATES"), [0, 0, 10, 13]), ("Federal Reserve", Say("FED"), [10, 0, 14, 13]), ("Rate by the Taylor rule", Say("TAYLOR"), [0, 13, 10, 11]), ("Yield curve", Say("YIELDS US"), [10, 13, 14, 11])] },
    Page { name: "Energy", parts: &[("Energy", Say("ENERGY"), [0, 0, 11, 24]), ("Crude oil by month", Say("CL CURVE"), [11, 0, 13, 12]), ("Metals and agriculture", Say("METALS"), [11, 12, 13, 12])] },
];
pub const DESK: &[Page] = &[
    Page { name: "Headlines", parts: &[("Headlines, with what ES did in the next five minutes", Stories, [0, 0, 15, 24]), ("Your words", Words, [15, 0, 9, 4]), ("Moving most", Markets, [15, 4, 9, 11]), ("Next Fed meetings", Say("RATES"), [15, 15, 9, 9])] },
    Page { name: "Release", parts: &[("What the markets did, from 15 minutes before to 45 after", Moved, [0, 0, 15, 15]), ("The release", Say("RELEASE !"), [15, 0, 9, 15]), ("Inflation, percent a year", Say("INFLATION"), [0, 15, 12, 9]), ("News", Say("NEWS"), [12, 15, 12, 9])] },
    Page { name: "Instrument", parts: &[("The day and its releases", Lead, [0, 0, 15, 14]), ("Price by month", Say("$ CURVE"), [15, 0, 9, 12]), ("Large traders", Say("COT %"), [15, 12, 9, 12]), ("Average month", Say("$ SEASON"), [0, 14, 15, 10])] },
    Page { name: "Rates", parts: &[("Chance of each Fed step", Say("RATES"), [0, 0, 14, 13]), ("Federal Reserve", Say("FED"), [14, 0, 10, 13]), ("Rate by the Taylor rule", Say("TAYLOR"), [0, 13, 10, 11]), ("Yield curve", Say("YIELDS US"), [10, 13, 14, 11])] },
];
const RAIL: i32 = 236;
const MARKETS: [&str; 10] = ["ES", "NQ", "YM", "RTY", "ZN", "GC", "CL", "6E", "6J", "BTC"];

type Minute = (Nanos, [f64; 4]);
#[derive(Default)]
pub struct Desk {
    pub page: usize,
    made: Option<(usize, usize, String, String)>,
    pub parts: Vec<Pane>,
    pick: Option<(Nanos, String)>,
    minutes: HashMap<String, (Nanos, Vec<Minute>)>,
    closes: HashMap<String, (Nanos, Vec<i64>)>,
    syms: Vec<String>,
}
pub fn pages(look: usize) -> &'static [Page] { if look == 3 { DESK } else { FRONT } }
fn join(v: &mut Vec<Minute>, ts: Nanos, b: [f64; 4]) {
    let m = ts.div_euclid(MIN) * MIN;
    match v.last_mut() { Some(l) if l.0 == m => { l.1[1] = l.1[1].max(b[1]); l.1[2] = l.1[2].min(b[2]); l.1[3] = b[3]; } _ => v.push((m, b)) }
}
fn change(v: &[Minute], at: Nanos, min: i64) -> Option<f64> {
    let k = v.partition_point(|m| m.0 < at.div_euclid(MIN) * MIN);
    let end = v.partition_point(|m| m.0 < at + min * MIN);
    (k > 0 && end > k && at - v[k - 1].0 < 10 * MIN).then(|| v[end - 1].1[3] - v[k - 1].1[3])
}
fn left(t: i64) -> String { let s = (t / SEC).max(0); if s >= 86_400 { format!("{} d {} h", s / 86_400, s % 86_400 / 3600) } else { format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60) } }

impl Desk {
    pub fn symbols(&self) -> Vec<String> { self.syms.iter().cloned().chain(self.parts.iter().flat_map(|p| p.view.syms.clone())).collect() }
    fn day(&self, a: &App) -> Vec<News> {
        let local = |t: i64| (t.div_euclid(SEC) + af_chart::time::offset(a.set.zone, t)).div_euclid(86_400);
        let here = local(now());
        news::week().0.into_iter().filter(|n| n.impact <= 2 && local(n.ts) == here).collect()
    }
    fn release(&self) -> Option<News> {
        let v: Vec<News> = news::week().0.into_iter().filter(|n| n.impact <= 2).collect();
        if let Some(n) = self.pick.as_ref().and_then(|p| v.iter().find(|n| n.ts == p.0 && n.title == p.1)) { return Some(n.clone()); }
        let t = now();
        let last = v.iter().rev().find(|n| n.ts <= t).map(|n| n.ts);
        v.iter().filter(|n| last.is_none_or(|l| n.ts == l)).min_by_key(|n| (n.impact, n.ts)).cloned()
    }
    fn load(&mut self, a: &App, sym: &str, from: Nanos) {
        let t = now();
        let old = self.minutes.get(sym);
        if old.is_some_and(|o| t - o.0 < MIN && o.1.first().is_none_or(|m| m.0 <= from + 60 * MIN)) { return; }
        let tick = facts(a, sym).0;
        let mut v = vec![];
        if let Ok(mut f) = af_core::store::TickFile::open_path(&af_core::store::intraday_path(std::path::Path::new(&a.set.data_dir), sym)) {
            f.view(tick);
            let from = f.last().map_or(from, |l| from.min(l - 8 * 60 * MIN));
            let _ = f.read(from, i64::MAX, &mut |b| join(&mut v, b.ts, [b.o, b.h, b.l, b.c].map(|p| p as f64 * tick)));
        }
        self.minutes.insert(sym.into(), (t, v));
    }
    fn close(&mut self, a: &App, sym: &str) -> Option<(f64, Option<(f64, f64)>)> {
        let tick = facts(a, sym).0;
        let v = self.closes(a, sym);
        let (l, p) = (*v.last()?, v.len().checked_sub(2).map(|k| v[k]).filter(|p| *p != 0));
        Some((l as f64 * tick, p.map(|p| ((l - p) as f64 * tick, (l - p) as f64 * 100.0 / (p as f64).abs()))))
    }
    fn closes(&mut self, a: &App, sym: &str) -> &[i64] {
        let t = now();
        if self.closes.get(sym).is_none_or(|c| t - c.0 > 600 * SEC) {
            let v = af_core::store::daily_load(std::path::Path::new(&a.set.data_dir), sym, facts(a, sym).0);
            self.closes.insert(sym.into(), (t, v[v.len().saturating_sub(40)..].iter().map(|b| b.c).collect()));
        }
        &self.closes[sym].1
    }
    pub fn fill(&mut self, a: &mut App, look: usize, sym: &str) {
        crate::news::keep(now());
        let ps = pages(look);
        self.page = self.page.min(ps.len() - 1);
        let rel = self.release();
        let want = (look, self.page, sym.to_string(), rel.as_ref().map_or(String::new(), |n| n.title.to_uppercase()));
        let page = &ps[self.page];
        if self.syms.is_empty() { self.syms = MARKETS.iter().map(|m| a.symbol_named(m)).collect(); }
        let anew = self.made.as_ref() != Some(&want);
        if anew { self.parts = page.parts.iter().map(|_| Pane::default()).collect(); }
        for (p, (_, what, _)) in self.parts.iter_mut().zip(page.parts) {
            let Say(line) = what else { continue };
            if !anew && !(p.view.live && now() - p.at >= p.view.every.max(1) * SEC) && p.at != 0 { continue; }
            let line = line.replace('$', sym).replace('%', &crate::focus::short(sym)).replace('!', &want.3);
            p.sym = sym.into();
            p.fill(a, line.trim(), false);
        }
        self.made = Some(want);
    }
    pub fn paint(&mut self, u: &mut Ui, a: &mut App, look: usize, sym: &str, r: Rect) -> Option<String> {
        self.fill(a, look, sym);
        let ps = &pages(look)[self.page].parts;
        let gap = u.px(18);
        let mut run = None;
        let narrow = r.w < u.px(820) || r.h < u.px(420);
        let most = if narrow { ((r.h / u.px(190)).max(1) as usize).min(ps.len()) } else { ps.len() };
        for (k, (name, what, at)) in ps.iter().enumerate().take(most) {
            let q = if narrow { let h = r.h / most as i32; rect(r.x, r.y + k as i32 * h, r.w, h - gap / 2) } else {
                let (x, y) = (|v: i32| r.x + (r.w + gap) * v / 24, |v: i32| r.y + (r.h + gap) * v / 24);
                rect(x(at[0]), y(at[1]), x(at[0] + at[2]) - x(at[0]) - gap, y(at[1] + at[3]) - y(at[1]) - gap)
            };
            let hit = u.scope(100 + k as u64, |u| self.part(u, a, k, name, *what, q, look, sym));
            run = hit.or(run);
        }
        run
    }
    fn part(&mut self, u: &mut Ui, a: &mut App, k: usize, name: &str, what: What, mut q: Rect, look: usize, sym: &str) -> Option<String> {
        let t = u.t;
        let mut run = None;
        if !name.is_empty() {
            let h = q.top(u.px(28));
            let col = if look == 3 { t.line } else { section(self.page, t.accent, t.accent2, t.warn, t.up, t.down) };
            u.fill(rect(h.x, h.y, h.w, u.px(2).max(1)), col);
            let on = matches!(what, Say(_)) && u.over(h);
            let f = u.bold();
            u.c.text_in(rect(h.x, h.y + u.px(4), h.w, h.h - u.px(6)), name, f, if on { t.accent } else { t.text }, Align::Left);
            if let Say(_) = what { if u.clicked(h) { run = Some(self.parts[k].line.clone()); } }
        }
        match what {
            Say(_) => {
                let id = u.id("part");
                let p = &mut self.parts[k];
                if let Some(i) = body(u, &p.view, q, &mut p.sel, id).pick(&p.view) { run = Some(i); }
            }
            Lead => self.lead(u, a, q, look, sym),
            Markets => run = self.markets(u, a, q, look).or(run),
            Week => if let Some(n) = self.week(u, a, q) { self.pick = Some(n); u.again(); },
            Stories => run = self.stories(u, a, q).or(run),
            Moved => self.moved(u, a, q),
            Words => {
                let (v, f, small) = (a.set.term_words.clone(), u.bold(), u.small());
                let mut z = q.top(u.px(34));
                for w in v.iter().chain([&"+ word".to_string()]) {
                    let b = z.left(u.c.text_w(w, f) + u.px(24));
                    if b.w < u.px(20) { break; }
                    z.left(u.px(5));
                    let back = if w.starts_with('+') { t.raised } else { t.accent };
                    u.fill(b, back);
                    u.c.text_in(b, w, f, crate::lead::over(back), Align::Center);
                    if u.clicked(b) { run = Some("WATCH".into()); }
                }
                u.c.text_in(q.top(u.px(24)), "Headlines with one of these words are marked and give an alert", small, t.dim, Align::Left);
            }
        }
        run
    }
    fn lead(&mut self, u: &mut Ui, a: &mut App, mut q: Rect, look: usize, sym: &str) {
        let t = u.t;
        let (small, f) = (u.small(), u.font());
        let huge = |px: i32| Font { face: "Segoe UI Semibold", px, weight: 600 };
        let rel = self.release();
        let sym = if look == 3 { sym.to_string() } else { self.syms[0].clone() };
        if look != 3 {
            let Some(n) = &rel else { u.c.text_in(q.top(u.px(40)), "The calendar of this week is on its way", f, t.dim, Align::Left); return };
            let came = n.ts <= now();
            let f = u.bold();
            u.c.text_in(q.top(u.px(22)), &format!("{}  {}", n.cur, news::clock(n.ts, a.set.zone, now())), f, t.accent, Align::Left);
            let got = web::results(std::slice::from_ref(n), now()).remove(0);
            let beat = got.as_ref().and_then(|g| Some(g.1 - web::number(&n.forecast)?));
            let say = match beat { Some(d) if d.abs() < 1e-9 => format!("{} as forecast", n.title), Some(d) => format!("{} {} than forecast", n.title, if d > 0.0 { "higher" } else { "lower" }), None if came => n.title.clone(), None => format!("Next: {}", n.title) };
            let head = huge(u.px(if q.w > u.px(520) { 34 } else { 24 }));
            for l in wrap(u, &say, head, q.w, 2) { u.c.text_in(q.top(head.px * 5 / 4), &l, head, t.text, Align::Left); }
            let mut z = q.top(u.px(66));
            let num = huge(u.px(46));
            let v = match &got { Some(g) => g.0.clone(), None if came => "-".into(), None => left(n.ts - now()) };
            let w = u.c.text_w(&v, num) + u.px(16);
            let b = z.left(w);
            u.fill(rect(b.x, b.y + u.px(12), b.w, b.h - u.px(20)), lerp(t.panel, t.warn, if came && now() - n.ts < 60 * MIN { 0.45 } else { 0.15 }));
            u.c.text_in(b, &v, num, t.text, Align::Center);
            z.left(u.px(16));
            let or = |s: &str| if s.is_empty() { "none".to_string() } else { s.into() };
            let mut z1 = z.inset(u.px(6));
            let f = u.bold();
            u.c.text_in(z1.top(u.px(26)), &format!("forecast {}", or(&n.forecast)), f, t.text, Align::Left);
            u.c.text_in(z1.top(u.px(24)), &if came && got.is_none() { format!("before {}. No official source of the result is read", or(&n.previous)) } else { format!("before {}", or(&n.previous)) }, small, t.dim, Align::Left);
        } else {
            let (_, f, desc) = facts(a, &sym);
            let l = last(a, &sym);
            let mut z = q.top(u.px(40));
            let num = huge(u.px(28));
            let v = l.map_or(sym.clone(), |l| show(l.0, f));
            let w = u.c.text_w(&v, num) + u.px(14);
            u.c.text_in(z.left(w), &v, num, t.text, Align::Left);
            let b = u.bold();
            if let Some((_, Some((_, pc)))) = l { u.c.text_in(z.left(u.px(74)), &format!("{}%", signed(pc, 2)), b, if pc >= 0.0 { t.up } else { t.down }, Align::Left); }
            u.c.text_in(z, &format!("{sym}  {desc}"), small, t.dim, Align::Left);
        }
        if q.h < u.px(90) { return; }
        let marks: Vec<News> = if look == 3 { self.day(a).into_iter().filter(|n| n.ts <= now()).collect() } else { rel.into_iter().filter(|n| n.ts <= now()).collect() };
        self.load(a, &sym, now() - 36 * 60 * MIN);
        let all = &self.minutes[&sym].1;
        let end = all.last().map_or(0, |m| m.0);
        let from = if look == 3 { end - 14 * 60 * MIN } else { marks.first().map_or(0, |n| n.ts - 60 * MIN).clamp(end - 36 * 60 * MIN, end.max(0) - 60 * MIN) };
        let v = &all[all.partition_point(|m| m.0 < from)..];
        if v.len() < 5 { u.c.text_in(q.top(u.px(40)), &format!("No minutes of {sym} at this time yet"), small, t.dim, Align::Left); return; }
        candles(u, q, v, &marks.iter().map(|n| (n.ts, n.title.clone())).collect::<Vec<_>>(), facts(a, &sym).1, a.set.zone);
    }
    fn markets(&mut self, u: &mut Ui, a: &mut App, mut q: Rect, look: usize) -> Option<String> {
        let t = u.t;
        let (b, f, small) = (u.bold(), u.num_font(), u.small());
        let mut v: Vec<(String, Option<(f64, Option<(f64, f64)>)>)> = self.syms.clone().into_iter().map(|s| { let l = last(a, &s).or_else(|| self.close(a, &s)); (s, l) }).collect();
        let pc = |l: &Option<(f64, Option<(f64, f64)>)>| l.and_then(|l| l.1).map_or(0.0, |c| c.1);
        if look == 3 { v.sort_by(|a, b| pc(&b.1).abs().total_cmp(&pc(&a.1).abs())); }
        let most = v.iter().map(|x| pc(&x.1).abs()).fold(0.01, f64::max);
        let h = (q.h / v.len() as i32).clamp(u.px(22), u.px(42));
        let mut run = None;
        for (s, l) in v {
            let z = q.top(h);
            if z.h < u.px(18) { break; }
            if u.over(z) { u.fill(z, t.hover); }
            u.c.hline(z.x, z.r(), z.b() - 1, lerp(t.panel, t.line, 0.6));
            let name = crate::focus::short(&s);
            u.c.text_in(rect(z.x + u.px(4), z.y, u.px(54), z.h), &name, b, t.text, Align::Left);
            let ch = l.and_then(|l| l.1);
            let col = ch.map_or(t.dim, |c| if c.1 >= 0.0 { t.up } else { t.down });
            let mid = rect(z.x + u.px(60), z.y + h / 5, (z.w - u.px(60 + 150)).max(0), h * 3 / 5);
            if look == 3 { let c = mid.x + mid.w / 2; let w = (pc(&l).abs() / most * mid.w as f64 / 2.0) as i32; u.fill(if pc(&l) < 0.0 { rect(c - w, mid.y, w, mid.h) } else { rect(c, mid.y, w, mid.h) }, col); } else { let v = self.closes(a, &s).to_vec(); crate::focus::trace(u.c, mid, &v, col, u.s); }
            match l { Some(l) => u.c.text_in(rect(z.r() - u.px(146), z.y, u.px(86), z.h), &show(l.0, facts(a, &s).1), f, t.text, Align::Right), None => u.c.text_in(rect(z.r() - u.px(146), z.y, u.px(142), z.h), "no price yet", small, t.faint, Align::Right) }
            if let Some(c) = ch { u.c.text_in(rect(z.r() - u.px(58), z.y, u.px(54), z.h), &signed(c.1, 2), f, col, Align::Right); }
            if u.clicked(z) { run = Some(format!("{s} QUOTE")); }
        }
        run
    }
    fn week(&mut self, u: &mut Ui, a: &App, q: Rect) -> Option<(Nanos, String)> {
        let t = u.t;
        let local = |x: i64| (x.div_euclid(SEC) + af_chart::time::offset(a.set.zone, x)).div_euclid(86_400);
        let (all, why) = news::week();
        let all: Vec<News> = all.into_iter().filter(|n| n.impact != 3).collect();
        let (b, f, small) = (u.bold(), u.font(), u.small());
        let mut days: Vec<i64> = all.iter().map(|n| local(n.ts)).filter(|d| !matches!(d.rem_euclid(7), 2 | 3)).collect();
        days.dedup();
        if days.is_empty() { u.c.text_in(rect(q.x, q.y, q.w, u.px(40)), if why.is_empty() { "The calendar of this week is on its way" } else { &why }, f, t.dim, Align::Left); return None; }
        let got = web::results(&all, now());
        let gap = u.px(12);
        let w = (q.w + gap) / days.len() as i32;
        let (here, on) = (local(now()), self.release());
        let next = all.iter().find(|n| n.ts > now() && n.impact <= 2).map(|n| n.ts);
        let mut pick = None;
        for (i, d) in days.iter().enumerate() {
            let mut c = rect(q.x + i as i32 * w, q.y, w - gap, q.h);
            let head = c.top(u.px(28));
            if *d == here { u.fill(rect(head.x, head.y, head.w, u.px(4)), t.accent); }
            u.c.text_in(head, &format!("{}{}", ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"][d.rem_euclid(7) as usize], if *d == here { ", today" } else { "" }), b, if *d == here { t.accent } else { t.text }, Align::Left);
            for (n, g) in all.iter().zip(&got).filter(|x| local(x.0.ts) == *d) {
                let z = c.top(u.px(40));
                if z.h < u.px(38) { break; }
                let coming = next == Some(n.ts);
                let back = if coming { t.accent } else if n.ts <= now() && now() - n.ts < 60 * MIN { lerp(t.panel, t.warn, 0.4) } else if u.over(z) { t.hover } else { t.panel };
                u.fill(z, back);
                if on.as_ref() == Some(n) { u.c.frame(z, t.text); }
                let (ink, dim) = if coming { let o = crate::lead::over(back); (o, o) } else { (t.text, t.dim) };
                let z = rect(z.x + u.px(5), z.y + u.px(2), z.w - u.px(10), z.h / 2);
                u.c.text_in(z, &format!("{}  {}", news::clock(n.ts, a.set.zone, n.ts), n.cur), small, dim, Align::Left);
                let better = g.as_ref().and_then(|g| Some(g.1 - web::number(&n.forecast)?));
                let r = g.as_ref().map_or(if coming { format!("in {}", left(n.ts - now())) } else { String::new() }, |g| g.0.clone());
                u.c.text_in(z, &r, b, match better { Some(x) if x > 0.0 && !coming => t.up, Some(x) if x < 0.0 && !coming => t.down, _ => ink }, Align::Right);
                let z = rect(z.x, z.b() - u.px(2), z.w, z.h);
                let e = if n.forecast.is_empty() { String::new() } else { format!("exp {}", n.forecast) };
                let ew = u.c.text_w(&e, small) + u.px(6);
                u.c.text_in(rect(z.x, z.y, z.w - ew, z.h), &n.title, if n.impact == 1 { b } else { f }, ink, Align::Left);
                u.c.text_in(z, &e, small, dim, Align::Right);
                if u.clicked(rect(z.x, z.y - z.h, z.w, z.h * 2)) { pick = Some((n.ts, n.title.clone())); }
            }
        }
        pick
    }
    fn stories(&mut self, u: &mut Ui, a: &App, q: Rect) -> Option<String> {
        let t = u.t;
        let (all, _) = web::heads(0);
        let (b, f, small) = (u.bold(), u.font(), u.small());
        if all.is_empty() { u.c.text_in(rect(q.x, q.y, q.w, u.px(40)), "The announcements are on their way", f, t.dim, Align::Left); return None; }
        let es = self.syms[0].clone();
        self.load(a, &es, now() - 7 * 24 * 60 * MIN);
        let m = &self.minutes[&es].1;
        let tick = facts(a, &es).0;
        let rh = u.px(48);
        let id = u.id("stories");
        let all = &all[..all.len().min(100)];
        let y0 = u.scroll(id, q, all.len() as i32 * rh);
        let old = u.c.clip(q);
        let mut run = None;
        for (k, h) in all.iter().enumerate().skip((y0 / rh) as usize).take((q.h / rh) as usize + 2) {
            let z = rect(q.x, q.y + k as i32 * rh - y0, q.w - u.px(9), rh);
            u.fill(z, if u.over(z) { t.hover } else if k % 2 == 0 { lerp(t.panel, t.raised, 0.45) } else { t.panel });
            let low = h.title.to_lowercase();
            if a.set.term_words.iter().any(|w| low.contains(&w.to_lowercase())) { u.fill(rect(z.x, z.y, u.px(4), z.h), t.warn); }
            u.c.text_in(rect(z.x + u.px(12), z.y, u.px(92), z.h), &news::clock(h.ts, a.set.zone, now()), small, t.dim, Align::Left);
            let x = z.x + u.px(108);
            let room = z.r() - u.px(170) - x;
            u.c.text_in(rect(x, z.y + u.px(4), room, u.px(22)), &h.title, b, t.text, Align::Left);
            u.c.text_in(rect(x, z.y + u.px(25), room, u.px(17)), h.from, small, t.dim, Align::Left);
            if let Some(d) = change(m, h.ts, 5) {
                let n = (d / tick).round();
                let col = if n > 0.0 { t.up } else if n < 0.0 { t.down } else { t.dim };
                let i = m.partition_point(|x| x.0 < h.ts);
                let v: Vec<i64> = m[i.saturating_sub(5)..(i + 16).min(m.len())].iter().map(|x| (x.1[3] / tick).round() as i64).collect();
                crate::focus::trace(u.c, rect(z.r() - u.px(160), z.y + u.px(10), u.px(72), z.h - u.px(20)), &v, col, u.s);
                u.c.text_in(rect(z.r() - u.px(84), z.y, u.px(78), z.h), &format!("{n:+} ticks"), small, col, Align::Right);
            } else { u.c.text_in(rect(z.r() - u.px(160), z.y, u.px(154), z.h), "market closed or no data", small, t.faint, Align::Right); }
            if u.clicked(z) { run = Some(h.link.clone()); }
        }
        u.c.set_clip(old);
        run
    }
    fn moved(&mut self, u: &mut Ui, a: &App, q: Rect) {
        let t = u.t;
        let (b, small, f) = (u.bold(), u.small(), u.font());
        let Some(n) = self.release().filter(|n| n.ts <= now()) else { u.c.text_in(rect(q.x, q.y, q.w, u.px(40)), "This release is still to come. Choose one of the past at the left.", f, t.dim, Align::Left); return };
        for (i, k) in [0usize, 4, 7, 5].into_iter().enumerate() {
            let s = self.syms[k].clone();
            let g = u.px(8);
            let z = rect(q.x + (i as i32 % 2) * (q.w + g) / 2, q.y + (i as i32 / 2) * (q.h + g) / 2, (q.w - g) / 2, (q.h - g) / 2);
            u.fill(z, lerp(t.panel, t.raised, 0.4));
            let mut z = z.inset(u.px(8));
            self.load(a, &s, n.ts - 60 * MIN);
            let m = &self.minutes[&s].1;
            let head = z.top(u.px(34));
            u.c.text_in(head, &crate::focus::short(&s), b, t.text, Align::Left);
            for (j, min) in [1, 5, 30].into_iter().enumerate() {
                let c = rect(head.r() - u.px(64 * (3 - j as i32)), head.y, u.px(60), head.h / 2);
                u.c.text_in(c, &format!("{min} min"), small, t.dim, Align::Right);
                let before = m.partition_point(|x| x.0 < n.ts);
                let d = change(m, n.ts, min).filter(|_| now() >= n.ts + min * MIN && before > 0).map(|d| d / m[before - 1].1[3] * 100.0);
                u.c.text_in(rect(c.x, c.b(), c.w, c.h), &d.map_or("-".into(), |d| signed(d, 2)), b, d.map_or(t.dim, |d| if d > 0.0 { t.up } else if d < 0.0 { t.down } else { t.dim }), Align::Right);
            }
            let v = &m[m.partition_point(|x| x.0 < n.ts - 15 * MIN)..m.partition_point(|x| x.0 <= n.ts + 45 * MIN)];
            if v.len() < 3 { u.c.text_in(z, "No minutes of this time", small, t.dim, Align::Center); continue; }
            let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |m, x| (m.0.min(x.1[3]), m.1.max(x.1[3])));
            let (tick, digits) = (facts(a, &s).0, facts(a, &s).1);
            let side = z.right(u.px(66));
            for (p, y) in [(hi, side.y), (lo, side.b() - u.px(16))] { u.c.text_in(rect(side.x, y, side.w, u.px(16)), &show(p, digits), small, t.dim, Align::Right); }
            u.fill(rect(z.x + z.w / 4, z.y, u.px(2), z.h), t.warn);
            crate::focus::trace(u.c, z, &v.iter().map(|x| (x.1[3] / tick).round() as i64).collect::<Vec<_>>(), t.text, u.s * 1.4);
        }
    }
    pub fn count(&self, u: &mut Ui, a: &App, r: Rect) {
        let t = u.t;
        let (b, small) = (u.bold(), u.small());
        u.fill(r, t.raised);
        let mut q = r.inset(u.px(10));
        let v: Vec<News> = news::week().0.into_iter().filter(|n| n.impact <= 2).collect();
        let next = v.iter().filter(|n| n.ts > now()).min_by_key(|n| (n.ts, n.impact));
        let last = v.iter().filter(|n| n.ts <= now()).max_by_key(|n| (n.ts, -(n.impact as i64)));
        let half = if q.w > u.px(760) { q.w * 3 / 5 } else { q.w };
        let num = Font { face: "Segoe UI Semibold", px: u.px(40), weight: 600 };
        for (n, name, mut z) in [(next, "Next", q.left(half)), (last, "Last", q)] {
            if z.w < u.px(200) { continue; }
            let Some(n) = n else { u.c.text_in(z, if name == "Next" { "Nothing more this week" } else { "" }, b, t.dim, Align::Left); continue };
            let got = web::results(std::slice::from_ref(n), now()).remove(0);
            let big = if name == "Next" { left(n.ts - now()) } else { got.map_or("-".into(), |g| g.0) };
            let w = u.c.text_w(&big, num) + u.px(20);
            let c = z.right(w.min(z.w / 2));
            u.c.text_in(rect(c.x, c.y, c.w - u.px(14), c.h), &big, num, t.accent, Align::Right);
            u.c.text_in(z.top(u.px(16)), &format!("{name}, {}  {}", news::clock(n.ts, a.set.zone, now()), n.cur), small, t.dim, Align::Left);
            let f = Font { px: u.px(20), ..b };
            u.c.text_in(z.top(u.px(28)), &n.title, f, t.text, Align::Left);
            u.c.text_in(z.top(u.px(16)), &format!("forecast {}, before {}", if n.forecast.is_empty() { "none" } else { &n.forecast }, if n.previous.is_empty() { "none" } else { &n.previous }), small, t.dim, Align::Left);
        }
    }
    pub fn rail(&mut self, u: &mut Ui, a: &App, r: Rect) -> bool {
        let t = u.t;
        let (b, small) = (u.bold(), u.small());
        u.fill(r, t.bg);
        let mut q = r.inset(u.px(8));
        let foot = q.bottom(u.px(84));
        for (i, p) in DESK.iter().enumerate() {
            let w = (foot.w - u.px(4)) / 2;
            let z = rect(foot.x + (i as i32 % 2) * (w + u.px(4)), foot.y + (i as i32 / 2) * u.px(42), w, u.px(38));
            let back = if i == self.page { t.accent } else if u.over(z) { t.hover } else { t.raised };
            u.fill(z, back);
            u.c.text_in(z, p.name, b, if i == self.page { crate::lead::over(back) } else { t.text }, Align::Center);
            if u.clicked(z) { self.page = i; u.again(); }
        }
        q.bottom(u.px(8));
        let mut v = self.day(a);
        let week = v.is_empty();
        if week { v = news::week().0.into_iter().filter(|n| n.impact <= 2).collect(); }
        u.c.text_in(q.top(u.px(26)), if week { "No release today. This week:" } else { "Today" }, b, t.text, Align::Left);
        let got = web::results(&v, now());
        let on = self.release();
        let rh = u.px(44).min((q.h - u.px(26)) / v.len().max(1) as i32).max(u.px(30));
        let x = q.x + u.px(48);
        u.fill(rect(x + u.px(4), q.y, u.px(3), q.h), t.line);
        let (mut marked, mut chosen) = (false, false);
        let mut mark = |u: &mut Ui, q: &mut Rect| { let z = q.top(u.px(24)); u.fill(z, t.warn); let ink = crate::lead::over(t.warn); u.c.text_in(rect(z.x + u.px(6), z.y, z.w, z.h), &news::clock(now(), a.set.zone, now()), b, ink, Align::Left); u.c.text_in(rect(z.x, z.y, z.w - u.px(6), z.h), "now", small, ink, Align::Right); };
        for (n, g) in v.iter().zip(got) {
            if n.ts > now() && !marked { marked = true; mark(u, &mut q); }
            let z = q.top(rh);
            if z.h < rh { break; }
            let past = n.ts <= now();
            if on.as_ref() == Some(n) { u.fill(rect(x + u.px(14), z.y + 1, z.r() - x - u.px(14), z.h - 2), t.raised); } else if u.over(z) { u.fill(rect(x + u.px(14), z.y + 1, z.r() - x - u.px(14), z.h - 2), t.hover); }
            u.fill(rect(x, z.y + rh / 2 - u.px(5), u.px(11), u.px(11)), if past { t.accent } else if n.impact == 1 { t.warn } else { t.dim });
            u.c.text_in(rect(z.x, z.y, u.px(44), rh), &if week { news::clock(n.ts, a.set.zone, now()).chars().take(3).collect() } else { news::clock(n.ts, a.set.zone, n.ts) }, b, if past { t.dim } else { t.text }, Align::Right);
            let c = rect(x + u.px(20), z.y + u.px(2), z.r() - x - u.px(24), rh / 2);
            u.c.text_in(c, &n.title, b, if past { t.dim } else { t.text }, Align::Left);
            let better = g.as_ref().and_then(|g| Some(g.1 - web::number(&n.forecast)?)).unwrap_or(0.0);
            let e = if n.forecast.is_empty() { "no forecast".into() } else { format!("exp {}", n.forecast) };
            u.c.text_in(rect(c.x, c.b() - u.px(2), c.w, c.h), &match &g { Some(g) => format!("{}, {e}", g.0), None => format!("{}, {e}", n.cur) }, small, if better > 0.0 { t.up } else if better < 0.0 { t.down } else { t.dim }, Align::Left);
            if u.clicked(z) { self.pick = Some((n.ts, n.title.clone())); self.page = 1; chosen = true; u.again(); }
        }
        if !marked { mark(u, &mut q); }
        chosen
    }
    pub fn rail_width(u: &Ui, r: Rect) -> i32 { u.px(RAIL).min(r.w / 4) }
}
pub fn section(k: usize, a: Rgb, b: Rgb, c: Rgb, d: Rgb, e: Rgb) -> Rgb { [a, b, c, d, e, lerp(a, c, 0.5)][k % 6] }

fn candles(u: &mut Ui, mut q: Rect, v: &[Minute], marks: &[(Nanos, String)], digits: usize, zone: usize) {
    let t = u.t;
    let (small, b) = (u.small(), u.bold());
    let foot = q.bottom(u.px(16));
    let axis = q.right(u.px(64));
    let n = (v.len() as i32 * u.px(6)).div_euclid(q.w.max(1)) + 1;
    let v: Vec<Minute> = v.chunks(n as usize).map(|c| c.iter().skip(1).fold(c[0], |m, x| (m.0, [m.1[0], m.1[1].max(x.1[1]), m.1[2].min(x.1[2]), x.1[3]]))).collect();
    let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |m, x| (m.0.min(x.1[2]), m.1.max(x.1[1])));
    let d = (hi - lo).max(1e-9);
    let edge = u.px(4);
    let y = |p: f64| q.y + edge + ((hi - p) / d * (q.h - 2 * edge) as f64) as i32;
    let w = q.w as f32 / v.len() as f32;
    for k in 0..4 { let p = lo + d * (k as f64 + 0.5) / 4.0; u.c.hline(q.x, q.r(), y(p), lerp(t.panel, t.line, 0.5)); u.c.text_in(rect(axis.x + u.px(6), y(p) - u.px(8), axis.w, u.px(16)), &show(p, digits), small, t.dim, Align::Left); }
    for (i, m) in v.iter().enumerate() {
        let x = q.x + (i as f32 * w) as i32;
        let bw = (w * 0.7) as i32;
        let col = if m.1[3] >= m.1[0] { t.up } else { t.down };
        u.fill(rect(x + bw / 2, y(m.1[1]), 1, (y(m.1[2]) - y(m.1[1])).max(1)), col);
        let (a, z) = (y(m.1[0].max(m.1[3])), y(m.1[0].min(m.1[3])));
        u.fill(rect(x, a, bw.max(1), (z - a).max(1)), col);
    }
    let mut low = 0;
    for (ts, name) in marks {
        let k = v.partition_point(|m| m.0 < *ts);
        if k == v.len() || k == 0 { continue; }
        let x = q.x + (k as f32 * w) as i32;
        u.fill(rect(x, q.y, u.px(2), q.h), t.warn);
        let tw = u.c.text_w(name, b) + u.px(10);
        let z = rect(if x + tw < q.r() { x } else { x - tw }, q.y + low * u.px(22), tw, u.px(20));
        u.fill(z, t.warn);
        u.c.text_in(z, name, b, crate::lead::over(t.warn), Align::Center);
        low = (low + 1) % 5;
    }
    if let Some(m) = v.last() { u.fill(rect(axis.x, y(m.1[3]) - u.px(9), axis.w, u.px(18)), t.accent); u.c.text_in(rect(axis.x + u.px(6), y(m.1[3]) - u.px(9), axis.w, u.px(18)), &show(m.1[3], digits), small, crate::lead::over(t.accent), Align::Left); }
    for (i, al) in [(0, Align::Left), (v.len() - 1, Align::Right)] { u.c.text_in(rect(foot.x, foot.y, q.w, foot.h), &news::clock(v[i].0, zone, now()), small, t.dim, al); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parts_fill_their_page_without_overlap() {
        for p in FRONT.iter().chain(DESK) {
            let mut seen = [[0; 24]; 24];
            for (_, _, [x, y, w, h]) in p.parts { for i in *x..x + w { for j in *y..y + h { seen[i as usize][j as usize] += 1; } } }
            assert!(seen.iter().flatten().all(|n| *n == 1), "{}", p.name);
            for (_, what, _) in p.parts { if let Say(l) = what { assert!(l.split(' ').any(|w| crate::term::command(w).is_some()), "{l}"); } }
        }
    }
    #[test]
    fn moves_after_a_moment_are_counted_from_the_minute_before() {
        let v: Vec<Minute> = (0..20).map(|k| (k * MIN, [k as f64; 4])).collect();
        assert_eq!(change(&v, 10 * MIN, 5), Some(5.0));
        assert_eq!(change(&v, 10 * MIN + 30 * SEC, 1), Some(2.0));
        assert_eq!((change(&v, 0, 5), change(&v, 60 * MIN, 5)), (None, None));
        let mut j = vec![];
        for (t, p) in [(1, 5.0), (30 * SEC, 9.0), (59 * SEC, 7.0), (61 * SEC, 1.0)] { join(&mut j, t, [p; 4]); }
        assert_eq!(j, [(0, [5.0, 9.0, 5.0, 7.0]), (MIN, [1.0; 4])]);
        assert_eq!((left(3_661 * SEC), left(90_000 * SEC)), ("1:01:01".to_string(), "1 d 1 h".to_string()));
    }
}
