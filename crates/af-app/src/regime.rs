use crate::chart::{Chart, Study};
use crate::draw::Geo;
use crate::model::show;
use crate::prof::{In, TPO};
use crate::tools::Paint;
use af_chart::time::offset;
use af_core::{Bar, Nanos};
use af_ui::{rect, Align, Font, Rect, Rgb, THEME};
use std::ops::Range;

pub const REGIME: &str = "arcticfox.regime";
const SEC: i64 = 1_000_000_000;
const DAY: i64 = 86_400;
const TARGET: i64 = 30;
const STOP: i64 = 30;
const COST: f64 = 0.8;
const AGE: usize = 20;
const META: usize = 120;
const META_MIN: usize = 60;
const COUNTS: u64 = 5000;
const PROFILE: u64 = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct State {
    pub day: i64,
    pub breakout: bool,
    pub trend: bool,
    pub trend10: Option<i64>,
    pub meta: Option<f64>,
    pub er: Option<f64>,
    pub limit: Option<f64>,
}

#[derive(Default)]
struct Day {
    day: i64,
    bars: Range<usize>,
    vol: u64,
    lo: i64,
    hi: i64,
    last: i64,
    path: Vec<(i64, i64, i64)>,
    halves: Vec<(i64, i64, i64)>,
    lines: Option<[i64; 3]>,
    fades: Vec<f64>,
}

fn chicago(ts: Nanos, zone: usize) -> (i64, i64) {
    let t = ts.div_euclid(SEC) + offset(zone, ts);
    ((t + 7 * 3600).div_euclid(DAY), t.rem_euclid(DAY))
}
fn zone() -> usize {
    static Z: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *Z.get_or_init(|| af_chart::time::zone_names().position(|z| z.starts_with("Chicago")).unwrap_or(0))
}
fn weekday(day: i64) -> bool { !matches!((day + 4).rem_euclid(7), 0 | 6) }

fn lines(d: &Day) -> Option<[i64; 3]> {
    let n = (d.hi - d.lo + 1) as usize;
    if d.halves.is_empty() || d.hi < d.lo || n > 200_000 { return None; }
    let mut c = vec![0i64; n + 1];
    for (_, l, h) in &d.halves { c[(l - d.lo) as usize] += 1; c[(h - d.lo + 1) as usize] -= 1; }
    for k in 1..n { c[k] += c[k - 1]; }
    c.truncate(n);
    let (most, all) = (*c.iter().max()?, c.iter().sum::<i64>());
    let mid = (n - 1) as f64 / 2.0;
    let poc = (0..n).filter(|k| c[*k] == most).fold(None, |b: Option<usize>, k| match b { Some(b) if (b as f64 - mid).abs() <= (k as f64 - mid).abs() => Some(b), _ => Some(k) })?;
    let (mut lo, mut hi, mut sum) = (poc, poc, most);
    while (sum as f64) < 0.7 * all as f64 && (lo > 0 || hi < n - 1) {
        let up = if hi < n - 1 { c[hi + 1..(hi + 3).min(n)].iter().sum() } else { -1i64 };
        let down = if lo > 0 { c[lo.saturating_sub(2)..lo].iter().sum() } else { -1i64 };
        if up >= down { sum += up; hi = (hi + 2).min(n - 1); } else { sum += down; lo = lo.saturating_sub(2); }
    }
    Some([d.lo + hi as i64, d.lo + poc as i64, d.lo + lo as i64])
}

fn days(bars: &[Bar], from: usize) -> Vec<Day> {
    let (mut v, z): (Vec<Day>, usize) = (vec![], zone());
    for (k, b) in bars.iter().enumerate().skip(from) {
        let (day, sec) = chicago(b.ts, z);
        if sec / 3600 == 16 || !weekday(day) || b.c <= 0 { continue; }
        if v.last().is_none_or(|d| d.day != day) { v.push(Day { day, bars: k..k, lo: i64::MAX, hi: i64::MIN, ..Default::default() }); }
        let d = v.last_mut().unwrap();
        let (lo, hi) = (if b.l > 0 { b.l.min(b.c) } else { b.c }, if b.h > 0 { b.h.max(b.c) } else { b.c });
        d.vol += b.vol;
        (d.lo, d.hi, d.last, d.bars.end) = (d.lo.min(lo), d.hi.max(hi), b.c, k + 1);
        d.path.push((lo, hi, b.c));
        let half = (b.ts.div_euclid(SEC) + offset(z, b.ts)).div_euclid(1800);
        match d.halves.last_mut() { Some(h) if h.0 == half => (h.1, h.2) = (h.1.min(lo), h.2.max(hi)), _ => d.halves.push((half, lo, hi)) }
    }
    v
}

fn fades(v: &mut [Day]) {
    let mut old: Vec<usize> = vec![];
    for d in 0..v.len() {
        if v[d].vol >= COUNTS && old.len() >= 2 && !v[d].path.is_empty() {
            let first = v[*old.last().unwrap()].last;
            let mut out = vec![];
            for age in 2..=old.len().min(AGE) {
                let p = old[old.len() - age];
                let (lo, hi) = v[p + 1..d].iter().fold((i64::MAX, i64::MIN), |m, x| (m.0.min(x.lo), m.1.max(x.hi)));
                for l in v[p].lines.unwrap_or_default() {
                    if lo <= l && l <= hi { continue; }
                    let mut prev = first;
                    let Some((k, from)) = v[d].path.iter().enumerate().find_map(|(k, b)| {
                        let was = std::mem::replace(&mut prev, b.2);
                        (was.min(b.0) <= l && l <= was.max(b.1) && was != l).then_some((k, was))
                    }) else { continue };
                    let side = if from > l { 1 } else { -1 };
                    let end = v[d].path[k + 1..].iter().find_map(|b| {
                        let (up, down) = (b.1 - l, l - b.0);
                        let (won, lost) = if side > 0 { (up, down) } else { (down, up) };
                        if lost >= STOP { Some(-STOP - 1) } else { (won >= TARGET).then_some(TARGET) }
                    });
                    out.push(end.unwrap_or((v[d].path.last().unwrap().2 - l) * side) as f64 - COST);
                }
            }
            v[d].fades = out;
        }
        if v[d].lines.is_some() { old.push(d); }
    }
}

pub fn states(bars: &[Bar]) -> Vec<State> {
    let mut v = days(bars, 0);
    for d in &mut v { if d.vol >= PROFILE { d.lines = lines(d); } }
    fades(&mut v);
    let good: Vec<usize> = (0..v.len()).filter(|k| v[*k].vol >= COUNTS).collect();
    if good.is_empty() { return vec![]; }
    let moves: Vec<i64> = (0..good.len()).map(|k| if k == 0 { 0 } else { v[good[k]].last - v[good[k - 1]].last }).collect();
    let mut ers: Vec<f64> = vec![];
    let mut breakout = false;
    let mut out = vec![];
    for k in 0..good.len() + (*good.last().unwrap() != v.len() - 1) as usize {
        let mut s = State { day: v[good.get(k).copied().unwrap_or(v.len() - 1)].day, ..Default::default() };
        if k >= META_MIN {
            let q = good[k.saturating_sub(META)..k].iter().flat_map(|d| &v[*d].fades);
            let (n, sum) = q.fold((0, 0.0), |a, x| (a.0 + 1, a.1 + x));
            if n >= 5 { s.meta = Some(sum / n as f64); }
        }
        match s.meta { Some(m) if m < -1.5 => breakout = true, Some(m) if m > 1.5 => breakout = false, _ => {} }
        s.breakout = breakout;
        let last = |n: usize| &moves[k.saturating_sub(n).max(1).min(k)..k];
        if last(60).len() >= 30 {
            let (sum, path) = last(60).iter().fold((0, 0), |a, x| (a.0 + x, a.1 + x.abs()));
            if path > 0 { s.er = Some(sum.abs() as f64 / path as f64); }
        }
        if ers.len() >= 40 { let n = ers.len(); s.limit = Some((ers[(n - 1) / 2] + ers[n / 2]) / 2.0); }
        if last(10).len() >= 5 { s.trend10 = Some(last(10).iter().sum()); }
        s.trend = matches!((s.er, s.limit), (Some(e), Some(l)) if e > l);
        if let Some(e) = s.er { ers.insert(ers.partition_point(|x| *x < e), e); }
        out.push(s);
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub kind: usize,
    pub p: i64,
    area: [i64; 2],
    pub age: String,
    old: i64,
    daily: bool,
    weekly: bool,
    pub after: usize,
    pub hit: Option<usize>,
    pub act: (u8, bool),
}
struct Part { bars: Range<usize>, area: [i64; 3], done: bool }

#[derive(Default)]
pub struct Out {
    pub state: Option<State>,
    pub lines: Vec<Line>,
    pub from: String,
    pub used: (usize, usize),
    day: i64,
    states: Vec<State>,
    key: (usize, usize, bool, Vec<u64>),
}

fn act(l: &Line, s: Option<&State>, now: i64, i: &In) -> (u8, bool) {
    if l.hit.is_some() { return (3, false); }
    let Some(s) = s.filter(|_| i.yes(20)) else { return (0, false) };
    let wide = l.area[0] - l.area[1];
    let (lo, hi) = (i.v(9) as i64, i.v(10).max(i.v(9)) as i64);
    let fade = l.p <= now;
    let mid = (lo..=hi).contains(&wide);
    if l.daily && l.old >= 2 && (mid || wide >= i.v(11) as i64) {
        let with = match s.trend10.unwrap_or(0) { 0 => None, t => Some(t > 0) } == Some(fade);
        return if s.breakout || s.trend && !with { (2, !fade) } else { (1, fade) };
    }
    if l.kind != 1 && (l.daily && l.old == 1 && mid && l.area[1] < now && now < l.area[0] || l.weekly && l.old == 1) { return (1, fade); }
    (0, false)
}

fn take(parts: &[Part], bars: &[Bar], most: usize, out: &mut Out) {
    let z = zone();
    let days = |b: Range<usize>| { let (mut n, mut d) = (0i64, i64::MIN); for q in &bars[b] { let x = chicago(q.ts, z).0; if x != d { n += 1; d = x; } } n };
    let near = &parts[parts.len().saturating_sub(most + 6)..];
    let begin: Vec<Nanos> = near.iter().map(|p| bars[p.bars.start].ts).collect();
    let mut gaps: Vec<f64> = begin.windows(2).map(|w| (w[1] - w[0]) as f64 / (DAY * SEC) as f64).collect();
    gaps.sort_by(f64::total_cmp);
    let gap = gaps.get(gaps.len() / 2).copied().unwrap_or(0.0);
    let mut runs: Vec<(i64, usize)> = vec![];
    for t in &begin { let d = chicago(*t, z).0; match runs.last_mut() { Some(r) if r.0 == d => r.1 += 1, _ => runs.push((d, 1)) } }
    let mut n: Vec<usize> = runs.iter().map(|r| r.1).collect();
    n.sort_unstable();
    let short = near.len() >= 3 && n[n.len() / 2] >= 2;
    let end = bars.last().unwrap().ts;
    for (k, p) in near.iter().rev().filter(|p| p.done && p.bars.end > p.bars.start).take(most).enumerate() {
        let last = bars[p.bars.end - 1].ts;
        let (long, n) = ((last - bars[p.bars.start].ts) as f64 / (DAY * SEC) as f64, days(p.bars.clone()));
        let many = n >= 5 || long >= 4.0 || gap >= 4.5;
        let weekly = many && n <= 7 && long <= 11.0 && gap <= 11.0;
        let daily = !many && !short && long <= 1.6 && (gap == 0.0 || gap >= 0.75);
        let mut old = k as i64 + 1;
        let mut age = format!("{old}{}", if many { "w" } else { "d" });
        if !many && !daily {
            let (a, b) = (chicago(bars[p.bars.start].ts, z).0, chicago(end, z).0);
            old = (a + 1..=b).filter(|d| weekday(*d)).count().max(1) as i64;
            let hours = (end - last) as f64 / (3600 * SEC) as f64;
            age = if hours < 24.0 { format!("{}h", (hours.ceil() as i64).max(1)) } else { format!("{old}d") };
        }
        out.used.0 += 1;
        for kind in 0..3 {
            out.lines.push(Line { kind, p: p.area[kind], area: [p.area[0], p.area[2]], age: age.clone(), old, daily, weekly, after: p.bars.end, hit: None, act: (0, false) });
        }
    }
}

fn parts(c: &Chart, i: &In, rest: bool) -> Vec<(String, Vec<Part>)> {
    let ids = [i.v(4) as u32, i.v(5) as u32, i.v(6) as u32];
    let (auto, n) = (ids == [0; 3], c.s.len());
    let mut v = vec![];
    for s in c.studies.iter().filter(|s| if auto { true } else { ids.contains(&s.set.id) }) {
        if s.def.id == TPO && !s.out.tpo.is_empty() {
            let t = &s.out.tpo;
            v.push((format!("TPO ID {}", s.set.id), t.iter().enumerate().map(|(k, t)| Part { bars: t.p.bars.clone(), area: [t.p.px(t.p.vah), t.p.px(t.p.poc), t.p.px(t.p.val)], done: rest || k + 1 < s.out.tpo.len() || t.p.bars.end < n }).collect()));
        } else if crate::prof::is_vbp(&s.def.id) && !s.out.vbp.is_empty() && s.ins().pick(33) != 0 && s.def.id != crate::prof::ANCHOR {
            v.push((format!("Volume Profile ID {}", s.set.id), s.out.vbp.iter().map(|q| Part { bars: q.bars.clone(), area: [q.p.px(q.p.vah), q.p.px(q.p.poc), q.p.px(q.p.val)], done: rest || q.bars.end < n }).collect()));
        }
    }
    if v.is_empty() && auto {
        let since = c.s.bars.last().map_or(0, |b| b.ts - ((i.v(7) * 1.6 + 10.0) * (DAY * SEC) as f64) as i64);
        let from = c.s.bars.partition_point(|b| b.ts < since);
        let mut d = days(&c.s.bars, from);
        let long = matches!(c.s.period, af_chart::bars::Period::Secs(s) if s > 60);
        let last = d.len().saturating_sub(1);
        v.push(("TPO 30 min of its own".into(), d.iter_mut().enumerate().skip((from > 0) as usize).filter(|(_, d)| d.halves.len() > 1 && (long || d.vol >= PROFILE)).filter_map(|(k, d)| Some(Part { bars: d.bars.clone(), area: lines(d)?, done: rest || k < last })).collect()));
    }
    v
}

pub fn calc(c: &mut Chart, charts: &std::collections::HashMap<u32, Chart>, full: bool, now: Nanos) {
    for k in 0..c.studies.len() {
        if c.studies[k].def.id != REGIME || c.studies[k].set.hide { continue; }
        let mut out = std::mem::take(&mut c.studies[k].out);
        let i = c.studies[k].ins();
        let r = &mut out.regime;
        let n = c.s.len();
        let Some(end) = c.s.bars.last().map(|b| (b.ts, b.c)) else { (out.arr, *r) = Default::default(); c.studies[k].out = out; continue };
        if i.pick(1) == 0 {
            let day = chicago(end.0, zone()).0;
            if full || r.day != day || r.states.is_empty() {
                (r.states, r.day) = (states(&c.s.bars), day);
                out.arr.clear();
            }
            r.state = r.states.last().copied();
            for no in 1..=6u32 {
                let a = out.arr.entry(no).or_default();
                a.truncate(n - (!a.is_empty()) as usize);
                for b in &c.s.bars[a.len()..] {
                    let d = chicago(b.ts, zone()).0;
                    let s = r.states.get(r.states.partition_point(|s| s.day <= d).saturating_sub(1));
                    a.push(s.map_or(0.0, |s| match no { 1 => if s.breakout { -1.0 } else { 1.0 }, 2 => s.trend as u8 as f64, 3 => s.trend10.unwrap_or(0) as f64, 4 => s.meta.unwrap_or(0.0), 5 => s.er.unwrap_or(0.0), _ => s.limit.unwrap_or(0.0) }));
                }
            }
        } else {
            out.arr.clear();
            r.state = charts.values().filter(|q| q.num == i.v(2) as u32 && q.book == c.book && q.ghost.is_none()).flat_map(|q| &q.studies)
                .find(|s| s.def.id == REGIME && s.ins().pick(1) == 0 && !s.set.hide && (i.v(3) == 0.0 || s.set.id == i.v(3) as u32)).and_then(|s| s.out.regime.state);
        }
        let len = match c.s.period { af_chart::bars::Period::Secs(s) => s, _ => 60 };
        let rest = now - end.0 > (len + 70 * 60) * SEC;
        let made = c.studies.iter().map(|s| s.out.tpo.len() + s.out.vbp.len()).sum();
        let key = (n, made, rest, c.studies[k].set.inputs.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
        if full || r.key != key {
            let was: std::collections::HashSet<(usize, i64, usize)> = r.lines.iter().filter(|l| l.hit.is_some()).map(|l| (l.after, l.p, l.kind)).collect();
            let known = !full && !r.lines.is_empty();
            (r.key, r.used) = (key, (0, 0));
            r.lines.clear();
            let all = parts(c, &i, rest);
            r.from = all.iter().map(|p| p.0.clone()).collect::<Vec<_>>().join(", ");
            for (_, p) in &all { r.used.1 += p.len(); if !p.is_empty() { take(p, &c.s.bars, i.v(7).clamp(1.0, 50.0) as usize, r); } }
            for l in &mut r.lines {
                l.hit = c.s.bars[l.after.min(n)..].iter().position(|b| b.l <= l.p && l.p <= b.h).map(|k| k + l.after);
                if known && l.hit == Some(n - 1) && !was.contains(&(l.after, l.p, l.kind)) { tell(&i, l, c, &mut out.fired); }
            }
        } else {
            let b = &c.s.bars[n - 1];
            for l in r.lines.iter_mut().filter(|l| l.hit.is_none() && l.after < n && b.l <= l.p && l.p <= b.h) { l.hit = Some(n - 1); tell(&i, l, c, &mut out.fired); }
        }
        for l in &mut r.lines { l.act = act(l, r.state.as_ref(), end.1, &i); }
        c.studies[k].out = out;
    }
}
const NAMES: [&str; 3] = ["VAH", "POC", "VAL"];
fn tell(i: &In, l: &Line, c: &Chart, fired: &mut Vec<(String, usize)>) {
    if i.yes(17) { fired.push((format!("Untouched line {} {} ({}) was touched", NAMES[l.kind], show(l.p as f64 * c.set.tick, c.set.format), l.age), i.v(18) as usize)); }
}

pub fn draw(c: &mut impl Paint, g: &Geo, ch: &Chart, names: Rect, x: &dyn Fn(usize) -> f32) {
    if ch.set.hide_studies { return; }
    let (r, s) = (g.r, g.s);
    if r.w < 80 || r.h < 60 { return; }
    let px = |v: f32| (v * s) as i32;
    for st in ch.studies.iter().filter(|q| q.def.id == REGIME && !q.set.hide) { one(c, g, ch, st, names, x, r, &px); }
}
#[allow(clippy::too_many_arguments)]
fn one(c: &mut impl Paint, g: &Geo, ch: &Chart, st: &Study, names: Rect, x: &dyn Fn(usize) -> f32, r: Rect, px: &dyn Fn(f32) -> i32) {
    let (i, o) = (st.ins(), &st.out.regime);
    let f = Font { face: "Segoe UI", px: px((i.v(15).clamp(6.0, 40.0) + 3.0) as f32), weight: 400 };
    let bold = Font { face: "Segoe UI Semibold", weight: 600, ..f };
    let old = c.clip(r);
    let now = ch.s.bars.last().map_or(0, |b| b.c);
    let (row, pad, right) = (f.px + px(6.0), px(5.0), r.r() - px(4.0));
    let mut seen: Vec<(i32, i32, String, Rgb, bool)> = vec![];
    let (mut above, mut below): (Vec<(i64, String, Rgb, bool)>, Vec<(i64, String, Rgb, bool)>) = (vec![], vec![]);
    for l in &o.lines {
        if l.act.0 == 3 && i.pick(8) == 0 { continue; }
        let look = i.sg(match l.act.0 { 1 => 7, 2 => 8, 3 => 10, _ => 9 });
        if look.style == 5 { continue; }
        let deed = match l.act { (1, true) => "FD BUY", (1, false) => "FD SELL", (2, true) => "BRK BUY", (2, false) => "BRK SELL", _ => "\u{2014}" };
        let t = format!("{} {} \u{B7} {} \u{B7} {deed}", NAMES[l.kind], show(l.p as f64 * ch.set.tick, ch.set.format), l.age);
        let (at, y, strong) = (x(l.after), g.y(l.p as f64 * ch.set.tick), matches!(l.act.0, 1 | 2));
        if at > r.r() as f32 - 2.0 { continue; }
        if y < (r.y + 6) as f32 || y > (r.b() - 6) as f32 {
            if l.act.0 != 3 && i.yes(19) {
                let up = y < (r.y + 6) as f32;
                let far = (l.p - now).abs();
                if up { &mut above } else { &mut below }.push((far, format!("{} {t} ({far} ticks)", if up { "\u{25B2}" } else { "\u{25BC}" }), look.color, strong));
            }
            continue;
        }
        c.styled(at.clamp(r.x as f32, (r.r() - 60) as f32), y, right as f32, y, (look.width as f32 * g.s).max(1.0), look.line as u32, look.color, 1.0);
        seen.push((y as i32, y as i32, t, look.color, strong));
    }
    let (shown, off) = (seen.len(), above.len() + below.len());
    let (one, col) = match &o.state {
        None => ("REGIME N/A".to_string(), THEME.down),
        Some(q) => {
            let er = match (q.er, q.limit) { (Some(e), Some(l)) => format!("{} ER60 {e:.3}{}{l:.3}", if q.trend { "TREND" } else { "RANGE" }, if q.trend { ">" } else { "<=" }), (Some(e), _) => format!("RANGE ER60 {e:.3}"), _ => "RANGE ER60 N/A".into() };
            (format!("ERA {} | META {} | {er} | T10 {}", if q.breakout { "BREAKOUT" } else { "FADE" }, q.meta.map_or("N/A".into(), |m| format!("{m:.1}")), q.trend10.map_or("N/A".into(), |t| t.to_string())), i.sg(if q.breakout { 8 } else { 7 }).color)
        }
    };
    let two = format!("Lines: {} | profiles {}/{} | levels {} | untouched {} | shown {shown} | out of view {off}{}", if o.from.is_empty() { "no profile" } else { &o.from }, o.used.0, o.used.1, o.lines.len(), o.lines.iter().filter(|l| l.hit.is_none()).count(), if i.yes(20) { "" } else { " | actions off" });
    let small = Font { px: (f.px - px(2.0)).max(8), ..f };
    let (w, h) = (c.text_w(&one, bold).max(c.text_w(&two, small)) + px(16.0), row + small.px + px(12.0));
    let at = i.pick(16);
    let box_ = rect(if at % 2 == 0 { r.x + px(8.0) } else { r.r() - px(10.0) - w }, match at { 0 => names.b().max(r.y) + px(6.0), 1 => r.y + px(6.0), _ => r.b() - px(8.0) - h }, w, h);
    let look = (f, bold, right, row, pad);
    let mut y = r.y + px(6.0) + row / 2;
    if at == 1 { y = box_.b() + px(4.0) + row / 2; }
    above.sort_by_key(|q| q.0);
    for q in above.iter().take(4) { if y + row / 2 > r.b() - px(8.0) { break; } label(c, look, y, &q.1, q.2, q.3); y += row + px(1.0); }
    let top = y;
    let mut y = r.b() - px(6.0) - row / 2;
    if at == 3 { y = box_.y - px(4.0) - row / 2; }
    below.sort_by_key(|q| q.0);
    for q in below.iter().take(4) { if y - row / 2 < top { break; } label(c, look, y, &q.1, q.2, q.3); y -= row + px(1.0); }
    let low = y;
    seen.sort_by_key(|q| q.0);
    let mut next = top;
    for q in &mut seen { q.1 = q.0.max(next); next = q.1 + row; }
    let mut next = low;
    for q in seen.iter_mut().rev() { q.1 = q.1.min(next).max(r.y + row / 2); next = q.1 - row; }
    for (line, y, t, col, strong) in &seen {
        let q = label(c, look, *y, t, *col, *strong);
        if (y - line).abs() > 2 { c.line((q.x - px(12.0)) as f32, *line as f32, q.x as f32, *y as f32, 1.0, *col, 1.0); }
    }
    back(c, box_, col);
    c.text_in(rect(box_.x + px(8.0), box_.y + px(3.0), w, row), &one, bold, col, Align::Left);
    c.text_in(rect(box_.x + px(8.0), box_.y + px(3.0) + row, w, small.px + px(6.0)), &two, small, THEME.dim, Align::Left);
    c.set_clip(old);
}
fn back(c: &mut impl Paint, q: Rect, col: Rgb) {
    c.fill_a(q, THEME.panel, 0.94);
    c.round(q, 0, None, Some(col));
}
fn label(c: &mut impl Paint, (f, bold, right, row, pad): (Font, Font, i32, i32, i32), y: i32, t: &str, col: Rgb, strong: bool) -> Rect {
    let f = if strong { bold } else { f };
    let w = c.text_w(t, f) + pad * 2;
    let q = rect(right - w, y - row / 2, w, row - 2);
    back(c, q, col);
    c.text_in(q, t, f, col, Align::Center);
    q
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::Library;

    fn bar(day: i64, minute: i64, l: i64, h: i64, c: i64, vol: u64) -> Bar {
        let ts = ((af_core::store::days_from_civil(2026, 12, 7) + day) * DAY - 3600 + minute * 60) * SEC;
        Bar { h, l, vol, ..Bar::tick(ts, c, 1, false) }
    }
    #[test]
    fn a_trading_day_begins_at_five_in_chicago() {
        let monday = af_core::store::days_from_civil(2026, 12, 7);
        assert_eq!(chicago(bar(0, 0, 1, 1, 1, 1).ts, zone()), (monday, 17 * 3600));
        assert_eq!(chicago(bar(0, -1, 1, 1, 1, 1).ts, zone()).0, monday - 1);
        assert!(weekday(monday) && weekday(monday + 4) && !weekday(monday + 5) && !weekday(monday + 6));
        let v = days(&[bar(0, 0, 9, 11, 10, 5), bar(0, 23 * 60 + 5, 1, 99, 50, 5), bar(5, 0, 1, 99, 50, 5), bar(7, 0, 9, 11, 10, 5)], 0);
        assert_eq!(v.iter().map(|d| (d.lo, d.hi, d.vol)).collect::<Vec<_>>(), [(9, 11, 5), (9, 11, 5)]);
    }
    #[test]
    fn value_area_of_half_hours() {
        let v = days(&[bar(0, 0, 100, 103, 101, 1), bar(0, 30, 102, 105, 103, 1), bar(0, 60, 102, 103, 103, 1), bar(0, 90, 103, 110, 110, 1)], 0);
        assert_eq!(lines(&v[0]), Some([107, 103, 101]));
    }
    #[test]
    fn a_fade_that_is_run_over_loses_and_the_market_is_a_breakout_one() {
        let (mut v, mut p) = (vec![], 10_000);
        for d in 0..260 {
            if !weekday(af_core::store::days_from_civil(2026, 12, 7) + d) { continue; }
            let up = (d / 7) % 2 == 0;
            for k in 0..40 { p += if up { 5 } else { -5 }; v.push(bar(d, k * 30, p - 3, p + 3, p, 200)); }
        }
        let s = states(&v);
        let l = s.last().unwrap();
        assert!(l.breakout && l.meta.unwrap() < -1.5, "{l:?}");
        assert_eq!(l.day, chicago(v.last().unwrap().ts, zone()).0);
        assert_eq!((s[0].meta, s[0].er, s[0].trend10, s[0].breakout), (None, None, None, false));
        assert!(s[59].meta.is_none() && s[60].meta.is_some() && s[29].er.is_none() && s[31].er.is_some());
        let whole = v.len() - 40;
        let begun = states(&v[..whole + 1]);
        assert_eq!(begun.last(), s.get(begun.len() - 1));
    }
    #[test]
    fn what_a_line_calls_for_is_what_sierra_wrote_down() {
        let (lib, _) = Library::load(std::path::Path::new("none"));
        let st = lib.fresh(REGIME, 1).unwrap();
        let i = st.ins();
        let line = |old: i64, kind: usize, vah: i64, wide: i64, p: i64| Line { kind, p, area: [vah, vah - wide], age: String::new(), old, daily: true, weekly: false, after: 0, hit: None, act: (0, false) };
        let s = State { breakout: true, trend: true, trend10: Some(-174), ..Default::default() };
        for (old, kind, vah, wide, p, want) in [(1, 0, 12956, 50, 12956, 0), (2, 0, 13054, 94, 13054, 2), (2, 1, 13054, 94, 13036, 2), (9, 0, 13095, 58, 13095, 2), (10, 0, 13108, 66, 13108, 0), (11, 1, 13134, 28, 13126, 0), (15, 0, 13146, 92, 13146, 2), (18, 0, 13178, 40, 13178, 2)] {
            assert_eq!(act(&line(old, kind, vah, wide, p), Some(&s), 12_890, &i), (want, want == 2), "{old} {vah}");
        }
        let s = State { breakout: false, ..s };
        assert_eq!(act(&line(2, 0, 13054, 94, 13054), Some(&s), 12_890, &i), (1, false));
        assert_eq!(act(&line(2, 0, 12800, 94, 12800), Some(&s), 12_890, &i), (2, false));
        assert_eq!(act(&line(1, 0, 12956, 50, 12956), Some(&s), 12_930, &i), (1, false));
        assert_eq!(act(&line(1, 2, 12956, 50, 12906), Some(&s), 12_930, &i), (1, true));
        assert_eq!(act(&line(1, 1, 12956, 50, 12920), Some(&s), 12_930, &i), (0, false));
        assert_eq!(act(&Line { hit: Some(3), ..line(2, 0, 13054, 94, 13054) }, Some(&s), 12_890, &i), (3, false));
        assert_eq!(act(&line(2, 0, 13054, 94, 13054), None, 12_890, &i), (0, false));
    }
}
