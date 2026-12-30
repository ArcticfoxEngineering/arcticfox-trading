use crate::chart::{Chart, Study, VISIBLE};
use crate::data::Hub;
use crate::draw::{font, Geo};
use crate::formula::{self, Env, Expr, Val};
use crate::model::{show, vol, Gfx, Sub};
use crate::prof::{In, Out};
use crate::trade::Trade;
use af_chart::bars::{Period, Series};
use af_chart::heatmap::signals::{Setup, Signals, SLOT};
use af_core::store::civil;
use af_core::{Bar, Nanos};
use af_ui::gfx::lerp;
use af_ui::{rect, Canvas, Font, Rgb, THEME};
use af_sdk_sys::{AfOrder, AF_ORDER_CANCEL};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

const TEXT: &str = include_str!("built.txt");
pub const VALUES: &str = "arcticfox.numbers_bars_values";
pub const VALUES2: &str = "arcticfox.numbers_bars_values_2";
pub const LARGE: &str = "arcticfox.large_volume_trade";
pub const DEPTH: &str = "arcticfox.depth_bars";
pub const DEPTH_OLD: &str = "arcticfox.depth_bars_old";
pub const OVERLAY: &str = "arcticfox.study_overlay";
pub const SYMBOL: &str = "arcticfox.add_symbol";
pub const CURVE: &str = "arcticfox.forward_curve";
pub const FORMULA: &str = "arcticfox.spreadsheet_formula";
pub const FORMULA_BAR: &str = "arcticfox.spreadsheet_formula_bar";
pub const KAGI: &str = "arcticfox.kagi_chart";
pub const BREAK: &str = "arcticfox.three_line_break";
pub const SHEET: &str = "arcticfox.spreadsheet_study";
pub const SHEET_ALERT: &str = "arcticfox.spreadsheet_system_alert";
pub const SHEET_TRADE: &str = "arcticfox.spreadsheet_system";
const SEC: Nanos = 1_000_000_000;

pub fn text(id: &str) -> Option<(&'static str, &'static str, &'static str)> {
    crate::opt::part(TEXT, id)
}
pub fn ids() -> impl Iterator<Item = &'static str> {
    TEXT.split("==|").skip(1).filter_map(|p| p.split('|').next())
}

pub fn main(c: &Chart) -> Option<usize> {
    if c.set.hide_studies { return None; }
    c.studies.iter().position(|s| !s.set.hide && matches!(s.def.id.as_str(), KAGI | BREAK))
}
pub fn convert(c: &mut Chart) {
    let (Some(k), Some(b)) = (main(c), &c.base) else { return };
    let i = c.studies[k].ins();
    let parts = if c.studies[k].def.id == KAGI {
        b.kagi(i.yes(1), if i.yes(1) { i.v(2) } else { i.v(3) / c.set.tick.max(1e-12) })
    } else {
        let what = i.pick(3);
        b.line_break(i.v(1).max(1.0) as usize, i.yes(2), &move |b: &Bar| match what { 0 => b.o, 1 => b.h, 2 => b.l, _ => b.c })
    };
    c.s = b.joined(&parts);
}

type Mark = (u32, u32, Option<(u32, u32)>, u32);
pub fn follow(charts: &mut HashMap<u32, Chart>) -> Vec<u32> {
    let mark = |c: &Chart| (c.key, c.num, c.ghost, c.book);
    let mut hot: Vec<Mark> = charts.values().filter(|c| c.dirty && c.loaded).map(mark).collect();
    let mut from = 0;
    while from < hot.len() {
        let new = hot[from..].to_vec();
        from = hot.len();
        for c in charts.values_mut() {
            if hot.iter().all(|h| h.0 != c.key) && reads(c, &new) { c.echo = true; hot.push(mark(c)); }
        }
    }
    hot.iter().map(|h| h.0).collect()
}
pub fn shows(c: &Chart, of: &Chart) -> bool {
    reads(c, &[(of.key, of.num, of.ghost, of.book)])
}
fn reads(c: &Chart, hot: &[Mark]) -> bool {
    c.studies.iter().filter(|s| !s.set.hide).any(|s| hot.iter().filter(|h| h.0 != c.key).any(|h| match h.2 {
        Some(owner) => owner == (c.key, s.set.id),
        None => s.def.inputs.iter().zip(&s.set.inputs).any(|(d, v)| d.kind == crate::chart::Kind::Chart && *v as u32 == h.1 && c.book == h.3),
    }))
}
pub fn calc(c: &mut Chart, charts: &HashMap<u32, Chart>, hub: Option<&Hub>, trade: Option<&Trade>) {
    for k in 0..c.studies.len() {
        let id = c.studies[k].def.id.clone();
        if text(&id).is_none() || c.studies[k].set.hide { continue; }
        let mut out = std::mem::take(&mut c.studies[k].out);
        let i = c.studies[k].ins();
        let mut looks = None;
        match id.as_str() {
            VALUES | VALUES2 if i.yes(10) && i.v(11) as u32 != c.num => match charts.values().find(|q| q.book == c.book && q.num == i.v(11) as u32 && q.ghost.is_none()) {
                Some(s) => values_of(c, s, &i, &mut out, id == VALUES2),
                None => out.arr.clear(),
            },
            VALUES | VALUES2 => values(c, &i, &mut out, id == VALUES2, hub),
            LARGE => large(c, &i, &mut out),
            DEPTH | DEPTH_OLD => depth(c, &i, &mut out, id == DEPTH, hub),
            FORMULA | FORMULA_BAR => formulas(c, k, &mut out, id == FORMULA_BAR, hub),
            SHEET => sheet(c, k, &mut out, hub, false),
            SHEET_ALERT | SHEET_TRADE => {
                sheet(c, k, &mut out, hub, true);
                let new = system(c, k, &mut out, trade, id == SHEET_TRADE);
                if c.auto { c.orders.extend(new); }
            }
            OVERLAY | SYMBOL => {
                let (me, num) = (Some((c.key, c.studies[k].set.id)), i.v(20) as u32);
                let src = if id == SYMBOL { charts.values().find(|q| q.ghost == me) } else if num == 0 || num == c.num { Some(&*c) } else { charts.values().find(|q| q.num == num && q.book == c.book && q.ghost.is_none()) };
                match src { Some(s) => looks = Some(overlay(c, k, s, &mut out)), None => { out.arr.clear(); out.lines.clear(); } }
            }
            _ => {}
        }
        for (a, b) in c.studies[k].set.subs.iter_mut().zip(looks.unwrap_or_default()) { *a = b; }
        c.studies[k].out = out;
    }
}


#[derive(Clone, Copy, PartialEq)]
enum Form { Vol, Num, Pct, Time, Price }
fn form(no: u32, second: bool) -> Form {
    if second { return match no { 3 => Form::Pct, 12 | 13 => Form::Time, _ => Form::Vol }; }
    match no { 11 | 17 | 18 | 23 | 35 | 45 | 46 => Form::Pct, 12 | 24..=27 => Form::Num, 30 => Form::Time, 31 | 33 | 41 | 42 => Form::Price, _ => Form::Vol }
}
fn write(v: f64, f: Form, c: &Chart) -> String {
    match f {
        Form::Vol => vol(v),
        Form::Num => format!("{v:.0}"),
        Form::Pct => format!("{v:.0}%"),
        Form::Time => { let s = v.max(0.0) as i64; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }
        Form::Price => show(v, c.set.format),
    }
}
fn part(a: f64, b: f64) -> f64 {
    if b != 0.0 { a / b } else { 0.0 }
}
fn seconds(c: &Chart, k: usize, now: Nanos) -> f64 {
    let b = &c.s.bars;
    let most = match c.s.period { Period::Secs(x) if c.base.is_none() => b[k].ts + x * SEC, _ => Nanos::MAX };
    (b.get(k + 1).map_or(now, |n| n.ts).min(most) - b[k].ts).max(0) as f64 / 1e9
}
fn values(c: &Chart, i: &In, out: &mut Out, second: bool, hub: Option<&Hub>) {
    let (s, n) = (&c.s, c.s.len());
    let key = (s.bars.first().map_or(0, |b| b.ts), s.vap_step, i.s.inputs.iter().fold(0u64, |a, v| a.wrapping_mul(31).wrapping_add(v.to_bits())));
    let old = out.arr.get(&1).map_or(0, |a| a.len());
    let from = if out.key == key && old <= n { old.saturating_sub(2) } else { out.arr.clear(); 0 };
    out.key = key;
    let now = hub.map_or_else(crate::data::now, |h| h.clock());
    if let (true, Some(h)) = (second, hub) { signals(out, h, 20, now); }
    work(s, i, c.set.tick, second, from, &|k| seconds(c, k, now), &mut out.arr);
    if second {
        let mut sums = vec![[0.0f64; 2]; n];
        for q in out.depth.iter().flat_map(|g| &g.slots) { let t = q.n * SLOT; if let Some(k) = s.bars.partition_point(|b| b.ts <= t).checked_sub(1) { for j in 0..2 { sums[k][j] += q.add[j] as f64 - q.pull[j] as f64; } } }
        for (k, q) in sums.iter().enumerate() { for (no, x) in [(7, q[0]), (8, q[1]), (9, q[1] - q[0])] { out.arr.get_mut(&no).unwrap()[k] = x; } }
    }
    pulled(s, i, c.set.tick, second, &mut out.arr);
}
const PULLED: u32 = 3000;
fn pulled(s: &Series, i: &In, tick: f64, second: bool, a: &mut HashMap<u32, Vec<f64>>) {
    a.retain(|no, _| *no < PULLED);
    let (Some(b), Some(lo), Some(hi)) = (s.bars.last(), s.pull.first(), s.pull.last()) else { return };
    if !i.yes(4) { return; }
    let sum = |f: fn(&af_chart::Lvl) -> u32| s.pull.iter().map(|l| f(l) as u64).sum::<u64>();
    let mut p = s.like();
    p.bars.push(Bar { h: hi.px as i64, l: lo.px as i64, vol: sum(|l| l.vol()), bid_vol: sum(|l| l.bid), ask_vol: sum(|l| l.ask), trades: sum(|l| l.n) as u32, ..b.clone() });
    p.vap.push(s.pull.clone());
    p.inner.push(Default::default());
    p.day.push(0);
    p.time.push(0);
    let mut v = HashMap::new();
    work(&p, i, tick, second, 0, &|_| 0.0, &mut v);
    let known: &[u32] = if second { &[1, 2, 3, 4, 5, 6, 10, 11] } else { &[1, 2, 4, 5, 6, 7, 11, 12, 13, 15, 16, 17, 18, 20, 41, 42, 43, 44, 45, 46] };
    a.extend(known.iter().map(|no| (PULLED + no, v.remove(no).unwrap_or_default())));
}
fn values_of(c: &Chart, s: &Chart, i: &In, out: &mut Out, second: bool) {
    let (a, b, daily) = (&c.s, &s.s, c.s.period.is_daily());
    let mut parts: Vec<(usize, (usize, usize, [i64; 4]))> = vec![];
    for (j, q) in b.bars.iter().enumerate() {
        let Some(k) = if daily { a.day.partition_point(|d| *d <= b.day[j]) } else { a.bars.partition_point(|x| x.ts <= q.ts) }.checked_sub(1) else { continue };
        match parts.last_mut() {
            Some((o, (_, z, p))) if *o == k => (*z, p[1], p[2], p[3]) = (j, p[1].max(q.h), p[2].min(q.l), q.c),
            _ => parts.push((k, (j, j, [q.o, q.h, q.l, q.c]))),
        }
    }
    let m = b.joined(&parts.iter().map(|p| p.1).collect::<Vec<_>>());
    let mut v = HashMap::new();
    let secs = |k: usize| { let (x, z) = (parts[k].1 .0, parts[k].1 .1); (b.bars[z].ts - b.bars[x].ts) as f64 / 1e9 + match b.period { Period::Secs(x) => x as f64, _ => 0.0 } };
    work(&m, i, s.set.tick, second, 0, &secs, &mut v);
    out.arr = v.into_iter().map(|(no, v)| { let mut r = vec![f64::NAN; a.len()]; for (p, x) in parts.iter().zip(v) { r[p.0] = x; } (no, r) }).collect();
    pulled(b, i, s.set.tick, second, &mut out.arr);
}
fn work(s: &Series, i: &In, tick: f64, second: bool, from: usize, secs: &dyn Fn(usize) -> f64, a: &mut HashMap<u32, Vec<f64>>) {
    let (n, both, edges) = (s.len(), i.yes(14), i.yes(15));
    for no in (1..=if second { 13 } else { 54 }).chain([1001, 1002, 1003, 1004]) { a.entry(no).or_default().resize(n, 0.0); }
    for k in from..n {
        let (b, q, v) = (&s.bars[k], &s.inner.get(k).copied().unwrap_or_default(), s.vap.get(k).map_or(&[][..], |v| v));
        let (bid, ask, all) = (b.bid_vol as f64, b.ask_vol as f64, b.vol as f64);
        let (delta, two, secs) = (ask - bid, ask + bid, secs(k));
        let most = v.iter().map(|l| l.vol()).max().unwrap_or(0);
        let poc = v.iter().filter(|l| l.vol() == most).map(|l| l.px as i64).min_by_key(|p| (2 * p - b.h - b.l).abs()).unwrap_or(b.c);
        let row: Vec<(u32, f64)> = if second {
            let mid = |mut x: Vec<u32>| { x.retain(|v| *v > 0); if x.is_empty() { return 0.0; } x.sort_unstable(); ((x[(x.len() - 1) / 2] as f64 + x[x.len() / 2] as f64) / 2.0).round() };
            let avg = |f: &dyn Fn(&af_chart::Lvl) -> u32| { let x: Vec<f64> = v.iter().map(f).filter(|x| *x > 0).map(|x| x as f64).collect(); part(x.iter().sum(), x.len() as f64) };
            let end = b.ts + (secs * 1e9) as i64;
            let beyond = |up: bool| v.iter().filter(|l| if up { l.px as i64 > poc } else { (l.px as i64) < poc }).map(|l| l.vol() as f64).sum::<f64>();
            vec![
                (1, mid(v.iter().map(|l| l.ask).collect())), (2, mid(v.iter().map(|l| l.bid).collect())), (3, 100.0 * part(ask.max(bid), two) * if bid > ask { -1.0 } else { 1.0 }), (4, avg(&|l| l.ask)), (5, avg(&|l| l.bid)),
                (6, delta / ((b.h - b.l) + 1) as f64), (10, beyond(true)), (11, beyond(false)), (12, (end - q.touch.0).max(0) as f64 / 1e9), (13, (end - q.touch.1).max(0) as f64 / 1e9),
            ]
        } else {
            let day = k == 0 || s.day[k] != s.day[k - 1] || both && s.opts.sess.is_evening(s.local(k)) != s.opts.sess.is_evening(s.local(k - 1));
            let week = k == 0 || af_chart::time::week(s.day[k] as i64).0 != af_chart::time::week(s.day[k - 1] as i64).0;
            let was = |no: u32, new: bool| if new || k == 0 { 0.0 } else { a[&no][k - 1] };
            let (cum, cum_n, sum, volume, ticks) = (was(10, day), was(25, day), was(19, false), was(40, day), was(47, day));
            let (dh, dl) = if day { (b.h, b.l) } else { (b.h.max(was(1001, false) as i64), b.l.min(was(1002, false) as i64)) };
            let (wh, wl) = if week { (b.h, b.l) } else { (b.h.max(was(1003, false) as i64), b.l.min(was(1004, false) as i64)) };
            let (up, down) = v.iter().map(|l| l.ask as f64 - l.bid as f64).fold((0.0f64, 0.0f64), |m, d| (m.0 + d.max(0.0), m.1 + d.min(0.0)));
            let at = |p: i32| v.binary_search_by_key(&p, |l| l.px).ok().map(|j| &v[j]);
            let (lo, hi, step) = (v.first().map_or(0, |l| l.px), v.last().map_or(-1, |l| l.px), s.vap_step.max(1) as i32);
            let mut dia = (0.0f64, 0.0f64);
            for p in (lo..=hi.saturating_add(step)).step_by(step as usize).filter(|_| hi >= lo) {
                let d = at(p).map_or(0.0, |l| l.ask as f64) - at(p - step).map_or(0.0, |l| l.bid as f64);
                if edges || p > lo && p <= hi { dia = (dia.0 + d.max(0.0), dia.1 + d.min(0.0)); }
            }
            let (top, low) = (q.delta.0 as f64, q.delta.1 as f64);
            let finish = if top - delta <= delta - low { delta - low } else { delta - top };
            let (n_ab, before) = ((q.ask_n - q.bid_n) as f64, (was(1, false), was(13, false)));
            vec![
                (1, delta), (2, two), (3, delta - before.0), (4, up), (5, down), (6, ask), (7, bid), (8, top), (9, low), (10, cum + delta), (11, 100.0 * part(delta, two)), (12, b.trades as f64), (13, all), (14, all - before.1),
                (15, part(all, b.trades as f64)), (16, all / ((b.h - b.l) / s.vap_step.max(1) + 1) as f64), (17, 100.0 * part(ask, two)), (18, 100.0 * part(bid, two)), (19, sum + delta), (20, most as f64), (21, cum + top), (22, cum + low),
                (23, if delta >= 0.0 { 100.0 * part(delta, top) } else { -100.0 * part(delta, low) }), (24, n_ab), (25, cum_n + n_ab), (26, cum_n + q.count.0 as f64), (27, cum_n + q.count.1 as f64), (28, delta - top), (29, delta - low), (30, secs),
                (31, (dh - dl) as f64 * tick), (33, (wh - wl) as f64 * tick), (34, finish), (35, 100.0 * part(finish, top - low)), (36, part(all, secs)), (37, q.back.0 as f64), (38, q.back.1 as f64), (39, cum), (40, volume + all),
                (41, (b.h - b.l) as f64 * tick), (42, poc as f64 * tick), (43, dia.0), (44, dia.1), (45, 100.0 * part(at(lo).map_or(0.0, |l| l.bid as f64), bid)), (46, 100.0 * part(at(hi).map_or(0.0, |l| l.ask as f64), ask)),
                (47, ticks + (q.up - q.down) as f64), (48, q.up as f64), (49, q.down as f64), (50, (q.up - q.down) as f64),
                (51, part(bid, q.bid_n as f64)), (52, part(ask, q.ask_n as f64)), (53, part(bid, secs)), (54, part(ask, secs)), (1001, dh as f64), (1002, dl as f64), (1003, wh as f64), (1004, wl as f64),
            ]
        };
        for (no, x) in row { a.get_mut(&no).unwrap()[k] = x; }
    }
}

fn draw_values(c: &mut Canvas, g: &Geo, ch: &Chart, st: &Study) {
    let (i, second, s) = (st.ins(), st.def.id == VALUES2, g.s);
    let mut rows: Vec<(u32, String, Rgb)> = st.def.subs.iter().zip(&st.set.subs).filter(|(d, b)| b.style == VISIBLE && d.1 != "Grid Lines").map(|(d, b)| (d.0, if b.short.is_empty() { d.1.clone() } else { b.short.clone() }, b.color)).collect();
    if rows.is_empty() { return; }
    let order: Vec<u32> = i.text(13).split(',').filter_map(|x| x.trim().parse().ok()).collect();
    rows.sort_by_key(|q| order.iter().position(|o| *o == q.0).unwrap_or(order.len()));
    let (r, col) = (g.r, g.sp.max(1.0));
    let h = r.h as f32 / rows.len() as f32;
    let size = if i.v(5) > 0.0 { (i.v(5) as f32 * s) as i32 } else { (h * 0.72).min(12.0 * s).min(col * 0.42).max(6.0 * s) as i32 };
    let (f, name) = (Font { face: "Bahnschrift", px: size.max(5), weight: 400 }, font(g, 11));
    let limits: Vec<f64> = i.text(17).split(',').filter_map(|x| x.trim().parse().ok()).collect();
    let ranges = [[22, 23, 24, 25], [21, 20, 19, 18]].map(|q| q.map(|n| i.v(n) as Rgb));
    let signed = |no: u32| !second && matches!(no, 1 | 3 | 8..=11 | 14 | 19 | 21..=29 | 34 | 35 | 37..=39 | 43 | 44 | 47 | 50) || second && matches!(no, 3 | 6 | 7..=9);
    let widest = if i.yes(9) { 0 } else { rows.iter().map(|q| c.text_w(&q.1, name)).max().unwrap_or(0) + (10.0 * s) as i32 };
    let clip = c.clip_rect();
    let place = if i.yes(8) { r } else if i.yes(7) { rect(r.x, r.y, r.w - widest, r.h) } else { rect(r.x + widest, r.y, r.w - widest, r.h) };
    c.set_clip(place.and(clip));
    let say = |v: f64, f: Form| if i.yes(28) { show(v, crate::draw::fmt(ch, st)) } else { write(v, f, ch) };
    for (n, (no, _, look)) in rows.iter().enumerate() {
        let (y, a, kind) = (r.y as f32 + n as f32 * h, st.out.arr.get(no).map_or(&[][..], |v| v), form(*no, second));
        let mut top = (0..0, 0.0f64);
        for x in g.first..g.end.min(a.len()).min(ch.s.len()) {
            let v = a[x];
            if !v.is_finite() { continue; }
            let q = rect((g.x(x as f32) - col / 2.0) as i32, y as i32 + 1, (col.ceil() as i32 - 1).max(1), (h.ceil() as i32 - 1).max(1));
            if i.yes(16) {
                if !top.0.contains(&x) {
                    let w = if i.pick(30) == 1 { let d = ch.s.day[x]; ch.s.day.partition_point(|q| *q < d)..ch.s.day.partition_point(|q| *q <= d).min(a.len()) } else { 0..a.len() };
                    top = (w.clone(), a[w].iter().filter(|q| q.is_finite()).fold(0.0, |m, q| m.max(q.abs())));
                }
                let share = part(v.abs(), top.1);
                c.fill(q, ranges[(v >= 0.0) as usize][limits.iter().filter(|l| share >= **l).count().min(3)]);
            } else if !i.yes(2) { c.fill(q, i.v(3) as Rgb); }
            let t = say(v, kind);
            let w = Canvas::quick_width(&t, f);
            if w < col as i32 { c.quick(q.x + (q.w - w) / 2, q.y + (q.h - f.px * 5 / 4) / 2, &t, f, if i.yes(16) || !signed(*no) || v == 0.0 { *look } else if v < 0.0 { THEME.down } else { THEME.up }); }
        }
        let Some(v) = st.out.arr.get(&(PULLED + no)).and_then(|v| v.first()).filter(|_| g.end >= ch.s.len()) else { continue };
        let q = rect((g.x(ch.s.len() as f32) - col / 2.0) as i32 + 2, y as i32 + 1, (col.ceil() as i32 - 3).max(1), (h.ceil() as i32 - 1).max(1));
        if i.yes(29) && *v != 0.0 { c.fill(q, i.v(if *v > 0.0 { 18 } else { 25 }) as Rgb); } else if !i.yes(2) { c.fill(q, i.v(3) as Rgb); }
        let t = say(*v, kind);
        c.quick(q.x + (q.w - Canvas::quick_width(&t, f)) / 2, q.y + (q.h - f.px * 5 / 4) / 2, &t, f, if i.yes(26) { i.v(27) as Rgb } else { *look });
    }
    c.set_clip(clip);
    let line = st.def.subs.iter().zip(&st.set.subs).find(|(d, b)| d.1 == "Grid Lines" && b.style == VISIBLE).map_or(lerp(g.back, THEME.line, 0.7), |q| q.1.color);
    for n in 1..rows.len() { c.hline(r.x, r.r(), (r.y as f32 + n as f32 * h) as i32, line); }
    if !i.yes(9) {
        let (x, ink) = (if i.yes(7) { r.r() - widest } else { r.x } + (5.0 * s) as i32, if i.yes(26) { i.v(27) as Rgb } else { THEME.dim });
        for (n, q) in rows.iter().enumerate() { c.text(x, (r.y as f32 + (n as f32 + 0.5) * h) as i32 - name.px * 3 / 5, &q.1, name, ink); }
    }
}


fn threshold(c: &Chart, i: &In) -> u64 {
    (i.v(1).max(0.0) / c.set.vol_unit.max(1e-12)).ceil() as u64
}
fn large(c: &Chart, i: &In, out: &mut Out) {
    let (min, n) = (threshold(c, i), c.s.len());
    let mut a = [vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]];
    for (k, v) in c.s.takes.iter().enumerate().take(n) {
        for t in v.iter().filter(|t| t.vol >= min) {
            let q = t.vol as f64 * c.set.vol_unit;
            a[0][k] = f64::max(a[0][k], q);
            a[1][k] += q;
            a[2 + t.buy as usize][k] += q;
        }
    }
    out.arr = (1..).zip(a).collect();
}
fn draw_large(c: &mut Canvas, g: &Geo, ch: &Chart, st: &Study) {
    let (i, s, t) = (st.ins(), &ch.s, ch.set.tick);
    let (min, total, whole) = (threshold(ch, &i), i.pick(2) % 2 == 1, i.pick(2) >= 2);
    let one = |v: &[&af_chart::bars::Take], p: f64| {
        let all: f64 = v.iter().map(|t| t.vol as f64).sum();
        let ask: f64 = v.iter().filter(|t| t.buy).map(|t| t.vol as f64).sum();
        (if total { all } else { v.iter().map(|t| t.vol).max().unwrap_or(0) as f64 }, ask / all.max(1.0), p)
    };
    let marks = |k: usize| -> Vec<(f64, f64, f64)> {
        let v: Vec<_> = s.takes.get(k).map_or(&[][..], |v| v).iter().filter(|t| t.vol >= min).collect();
        if v.is_empty() { return vec![]; }
        if whole { let b = &s.bars[k]; return vec![one(&v, match i.pick(21) { 0 => b.h as f64 + i.v(22), 1 => b.l as f64 - i.v(22), _ => b.c as f64 } * t)]; }
        let mut m = BTreeMap::<i32, Vec<&af_chart::bars::Take>>::new();
        for t in v { m.entry(t.px).or_default().push(t); }
        m.into_iter().map(|(p, v)| one(&v, p as f64 * t)).collect()
    };
    let end = g.end.min(s.len());
    let seen = if i.pick(12) == 0 { s.len().saturating_sub(5000)..s.len() } else { g.first..end };
    let mut all: Vec<f64> = seen.flat_map(marks).map(|m| m.0).collect();
    if all.is_empty() {
        if s.takes.iter().all(Vec::is_empty) { c.text(g.r.x + 6, g.r.b() - 24, "Large trades need single trades: minute records do not have them", font(g, 11), THEME.dim); }
        return;
    }
    let k = all.len() / 2;
    let mid = *all.select_nth_unstable_by(k, f64::total_cmp).1;
    let (lo, hi) = (mid * (1.0 - i.v(14).clamp(0.0, 100.0) / 100.0), mid * (1.0 + i.v(13).max(1.0) / 100.0));
    let (f, a) = (Font { face: "Bahnschrift", px: (i.v(8).clamp(4.0, 100.0) as f32 * g.s * 1.1) as i32, weight: 400 }, if i.yes(11) { 0.55 } else { 1.0 });
    for k in g.first..end {
        for (v, ask, p) in marks(k) {
            let part = ((v - lo) / (hi - lo).max(1e-9)).clamp(0.0, 1.0);
            let size = if i.yes(9) { i.v(17) + (i.v(10) - i.v(17)) * part } else { i.v(7) } as f32 * g.s;
            let (r, y, up) = ((size / 2.0).max(1.5), g.y(p), ask >= 0.5);
            let x = g.x(k as f32) + match i.pick(15) { 0 => -g.sp / 2.0 + r, 2 => g.sp / 2.0 - r, _ => 0.0 };
            let (c0, c1) = if up { (5, 6) } else { (3, 4) };
            let col = lerp(i.v(c0) as Rgb, i.v(c1) as Rgb, part as f32);
            match i.pick(18) {
                0 => c.fill_a(rect((x - r) as i32, (y - r) as i32, (2.0 * r) as i32, (2.0 * r) as i32), col, a),
                1 => c.circle(x, y, r, 0.0, col, a),
                2 => c.poly(&[(x, y - r), (x + r, y), (x, y + r), (x - r, y)], col, a),
                _ => { let d = if up { -1.0 } else { 1.0 }; c.poly(&[(x, y + r * d), (x + r, y - r * d), (x - r, y - r * d)], col, a); }
            }
            if i.pick(19) > 0 {
                let t = vol(v);
                let w = c.text_w(&t, f);
                if i.pick(19) == 1 || (w as f32) < 2.0 * r { c.text(x as i32 - w / 2, y as i32 - f.px * 3 / 5, &t, f, i.v(if up { 23 } else { 16 }) as Rgb); }
            }
        }
    }
}


fn signals(out: &mut Out, h: &Hub, near: i32, now: Nanos) {
    if out.depth.as_ref().is_none_or(|d| d.stale(&h.tape) || d.set.near != near) { out.depth = Some(Box::new(Signals::new(Setup { near, step: h.step(), ..Default::default() }, h.tape.first().unwrap_or(now), &h.tape))); }
    out.again = !out.depth.as_mut().unwrap().run(&h.tape, now, Duration::from_millis(15));
}
fn depth(c: &Chart, i: &In, out: &mut Out, new: bool, hub: Option<&Hub>) {
    let n = c.s.len();
    let Some(h) = hub.filter(|h| !h.tape.is_empty()) else { return out.arr.clear() };
    signals(out, h, if new { 1000 } else { i.v(3).clamp(1.0, 5000.0) as i32 }, h.clock());
    let (mode, u, largest) = (i.pick(1), c.set.vol_unit, !new && i.pick(2) == 1);
    let mut o: Vec<Vec<f64>> = vec![vec![f64::NAN; n]; 4];
    let (mut at, mut sum) = (usize::MAX, 0.0);
    for q in &out.depth.as_ref().unwrap().slots {
        let t = q.n * SLOT;
        let Some(k) = c.s.bars.partition_point(|b| b.ts <= t).checked_sub(1) else { continue };
        let (bid, ask) = (q.rest[0] as f64 * u, q.rest[1] as f64 * u);
        if bid + ask == 0.0 { continue; }
        let v = match mode {
            0 => if bid >= ask { part(bid, ask.max(1e-12)) - 1.0 } else { 1.0 - part(ask, bid.max(1e-12)) },
            1 => ask - bid,
            2 => ask + bid,
            3 => q.msgs as f64,
            4 | 5 => bid,
            6 => ask,
            7 => bid - ask,
            m => { sum += if m == 8 { ask - bid } else { bid - ask }; sum }
        };
        let first = std::mem::replace(&mut at, k) != k;
        if mode == 3 {
            let all = if first { v } else { o[3][k] + v };
            for (a, x) in o.iter_mut().zip([0.0, all, 0.0, all]) { a[k] = x; }
        } else if mode == 4 {
            for (a, x) in o.iter_mut().zip([bid, bid.max(ask), bid.min(ask), ask]) { a[k] = x; }
        } else if first {
            for a in &mut o { a[k] = v; }
        } else { (o[1][k], o[2][k], o[3][k]) = (o[1][k].max(v), o[2][k].min(v), if largest { o[3][k].max(v) } else { v }); }
    }
    out.prices = i.yes(4);
    if new && !i.yes(5) {
        for k in 0..n { let bar = o.iter().any(|a| a[k] != 0.0); for a in &mut o { if a[k] == 0.0 && !(out.prices && bar) { a[k] = f64::NAN; } } }
    }
    out.arr = (1..).zip(o).collect();
}


fn formulas(c: &Chart, k: usize, out: &mut Out, bar: bool, hub: Option<&Hub>) {
    let (i, n) = (c.studies[k].ins(), c.s.len());
    let from = n.saturating_sub(i.v(if bar { 5 } else { 2 }).max(1.0) as usize);
    out.note.clear();
    for no in 1..=if bar { 4 } else { 1 } {
        let mut a = vec![f64::NAN; n];
        match formula::parse(i.text(no)) {
            Ok(e) => {
                if let Some(w) = formula::unknown(&e, &Grid) { out.note = w; }
                for (j, a) in a.iter_mut().enumerate().skip(from) { let v = c.value_at(&e, Some(k), j, hub); *a = if v == 0.0 && !bar && !i.yes(3) { f64::NAN } else { v }; }
            }
            Err(e) => out.note = e,
        }
        out.arr.insert(no, a);
    }
}


struct Cells<'a> {
    c: &'a Chart,
    n: usize,
    more: bool,
    subs: Vec<Option<(usize, usize)>>,
    forms: Vec<Option<Expr>>,
    done: RefCell<Vec<Vec<Option<f64>>>>,
}
struct Row<'a> { s: &'a Cells<'a>, down: usize }
impl Env for Row<'_> {
    fn cell(&self, _sheet: Option<&str>, col: usize, row: usize) -> Val {
        if row < 2 { return Val::N(0.0); }
        Val::N(self.s.at(col, row - 2))
    }
    fn size(&self, sheet: Option<&str>) -> Option<(usize, usize)> { if sheet.is_some() { None } else { Some((702, 1_048_576)) } }
    fn here(&self) -> (usize, usize, usize) { (0, 0, self.down) }
}
struct Grid;
impl Env for Grid {
    fn size(&self, sheet: Option<&str>) -> Option<(usize, usize)> { if sheet.is_some() { None } else { Some((702, 1_048_576)) } }
}
impl Cells<'_> {
    fn at(&self, col: usize, back: usize) -> f64 {
        let (Some(k), s, u) = (self.n.checked_sub(back + 1), &self.c.s, self.c.set.vol_unit) else { return 0.0 };
        let (b, t) = (&s.bars[k], self.c.set.tick);
        match col {
            0 => s.local(k) as f64 / 86_400.0 + 25_569.0,
            1..=4 => [b.o, b.h, b.l, b.c][col - 1] as f64 * t,
            5 => b.vol as f64 * u,
            6 => b.trades as f64,
            7 => (b.o + b.h + b.l + b.c) as f64 / 4.0 * t,
            8 | 9 => if self.more { [b.bid_vol, b.ask_vol][col - 8] as f64 * u } else { 0.0 },
            10..=25 => self.formula(col - 10, k),
            _ => self.subs.get(col - 26).copied().flatten().and_then(|(q, j)| self.c.studies[q].arr(j).get(k).copied()).filter(|v| v.is_finite()).unwrap_or(0.0),
        }
    }
    fn formula(&self, j: usize, k: usize) -> f64 {
        if let Some(v) = self.done.borrow()[j][k] { return v; }
        self.done.borrow_mut()[j][k] = Some(0.0);
        let v = self.forms[j].as_ref().map_or(0.0, |e| formula::eval(e, &Row { s: self, down: self.n - 1 - k }, 0).num());
        self.done.borrow_mut()[j][k] = Some(v);
        v
    }
}
pub fn has_sheet(id: &str) -> bool { matches!(id, SHEET | SHEET_ALERT | SHEET_TRADE) }
fn sheet_subs(c: &Chart, k: usize) -> Vec<Option<(usize, usize)>> {
    let i = c.studies[k].ins();
    let mut subs = vec![None; i.v(54).clamp(0.0, 100.0) as usize];
    for (q, s) in c.studies.iter().enumerate().filter(|s| s.0 != k && !s.1.set.hide) {
        subs.extend((0..s.def.subs.len()).filter(|j| !i.yes(11) || s.set.subs[*j].style != 5).map(|j| Some((q, j))));
        subs.extend(std::iter::repeat_n(None, i.v(62).clamp(0.0, 100.0) as usize));
    }
    subs
}
pub fn sheet_rows(c: &Chart, k: usize) -> (Vec<String>, Vec<Vec<f64>>) {
    let (st, n) = (&c.studies[k], c.s.len());
    let i = st.ins();
    let subs = sheet_subs(c, k);
    let mut heads: Vec<String> = ["Date And Time", "Open", "High", "Low", "Last", "Volume", "# Of Trades", "OHLC Avg", "Bid Volume", "Ask Volume"].iter().map(|s| s.to_string()).collect();
    heads.extend((0..16).map(|j| st.def.subs.get(j).map_or(String::new(), |s| s.1.clone())));
    heads.extend(subs.iter().map(|s| s.map_or(String::new(), |(q, j)| format!("ID{}.SG{} {}", c.studies[q].set.id, c.studies[q].def.subs[j].0, c.studies[q].def.subs[j].1))));
    let wide = heads.len();
    let done = RefCell::new((0..16u32).map(|j| { let a = st.out.arr.get(&(2001 + j)); (0..n).map(|b| Some(a.and_then(|a| a.get(b)).copied().filter(|v| v.is_finite()).unwrap_or(0.0))).collect() }).collect());
    let s = Cells { c, n, more: i.yes(13), subs, forms: (0..16).map(|_| None).collect(), done };
    let rows = n.min(i.v(4).clamp(1.0, 500.0) as usize);
    (heads, (0..rows).map(|r| (0..wide).map(|col| s.at(col, r)).collect()).collect())
}
fn sheet(c: &Chart, k: usize, out: &mut Out, hub: Option<&Hub>, system: bool) {
    let _ = hub;
    let (i, n) = (c.studies[k].ins(), c.s.len());
    out.note.clear();
    let texts: Vec<&str> = (0..16).map(|j| i.text(101 + j).trim()).collect();
    let forms: Vec<Option<Expr>> = texts.iter().enumerate().map(|(j, t)| if t.is_empty() { None } else { match formula::parse(t) { Ok(e) => Some(e), Err(e) => { out.note = format!("column {}: {e}", (b'K' + j as u8) as char); None } } }).collect();
    let subs = sheet_subs(c, k);
    let key = (c.s.bars.first().map_or(0, |b| b.ts), c.studies.len() as i64, texts.iter().flat_map(|t| t.bytes().chain([0])).fold(5381u64, |a, b| a.wrapping_mul(33) ^ b as u64));
    let old = out.arr.get(&2001).map_or(0, |a| a.len());
    let from = if out.key == key && old <= n && old > 2 { old - 2 } else { out.arr.clear(); n.saturating_sub(i.v(4).clamp(1.0, 100_000.0) as usize) };
    out.key = key;
    let done = (0..16u32).map(|j| { let a = out.arr.get(&(2001 + j)); (0..n).map(|b| (b < from).then(|| a.and_then(|a| a.get(b)).copied().filter(|v| v.is_finite()).unwrap_or(0.0))).collect() }).collect();
    let s = Cells { c, n, more: i.yes(13), subs, forms, done: RefCell::new(done) };
    for b in from..n { for j in 0..16 { if s.forms[j].is_some() { s.formula(j, b); } } }
    let done = s.done.into_inner();
    let t = c.set.tick;
    for (j, v) in done.into_iter().enumerate() {
        let raw: Vec<f64> = v.into_iter().map(|v| v.unwrap_or(0.0)).collect();
        let show = raw.iter().enumerate().map(|(b, v)| match j {
            0..=3 if system => { let q = &c.s.bars[b]; if *v == 0.0 || !v.is_finite() { f64::NAN } else { match j { 0 => q.l as f64 * t, 2 => q.h as f64 * t, _ => q.c as f64 * t } } }
            _ => if texts[j].is_empty() || *v == 0.0 && !i.yes(49) { f64::NAN } else { *v },
        }).collect();
        out.arr.insert(j as u32 + 1, show);
        out.arr.insert(2001 + j as u32, raw);
    }
}
fn system(c: &Chart, k: usize, out: &mut Out, trade: Option<&Trade>, orders: bool) -> Vec<AfOrder> {
    let (i, n, first) = (c.studies[k].ins(), c.s.len(), trade.is_none());
    let mut v = vec![];
    if n < 2 { return v; }
    for j in 0..16usize {
        let closed = i.yes(if j == 0 || j == 2 { 18 } else { 17 });
        let bar = n - 1 - closed as usize;
        let on = out.arr.get(&(2001 + j as u32)).is_some_and(|a| a[bar].is_finite() && a[bar] != 0.0);
        let was = out.state[j] && !(i.yes(10) && out.bar[j] != bar);
        out.state[j] = on;
        let again = i.yes(14) && out.bar[j] == bar;
        if !on || was || again { continue; }
        out.bar[j] = bar;
        if first || orders && (n as f64) < i.v(58) { continue; }
        let name = c.studies[k].def.subs.get(j).map_or(String::new(), |s| s.1.clone());
        let sound = i.pick(if j < 11 { 30 + j as u32 } else { 41 });
        if sound > 0 { out.fired.push((format!("{name} is true, last {}", show(c.s.bars[n - 1].c as f64 * c.set.tick, c.set.format)), sound - 1)); }
        if !orders || j > 3 { continue; }
        let sym = c.trade_symbol();
        let have = trade.and_then(|t| t.position(&sym)).map_or(0, |p| p.net_qty) as f64;
        let busy = trade.is_some_and(|t| t.working(&sym).next().is_some());
        let (dir, q) = (if j < 2 { 1.0 } else { -1.0 }, c.ticket.qty.max(1.0));
        let cancel = AfOrder { action: AF_ORDER_CANCEL, ..Default::default() };
        if j % 2 == 1 {
            if have * dir > 0.0 { if i.yes(24) { v.push(cancel); } v.push(AfOrder { qty: -have, ..Default::default() }); }
            continue;
        }
        let turn = have * dir < 0.0;
        if turn && !i.yes(22) || have * dir > 0.0 && !i.yes(12) || busy && !i.yes(16) && !i.yes(15) { continue; }
        let q = if turn { q + have.abs() } else { q };
        if (have + q * dir).abs() > i.v(20) { continue; }
        if i.yes(15) { v.push(cancel); }
        v.push(AfOrder { qty: q * dir, ..Default::default() });
    }
    v
}


fn matched(c: &Chart, s: &Chart, earliest: bool, nearest: bool, fill: bool) -> Vec<Option<usize>> {
    let (a, b) = (&c.s.bars, &s.s.bars);
    (0..a.len()).map(|k| {
        let (t, end) = (a[k].ts, a.get(k + 1).map_or(i64::MAX, |n| n.ts));
        if nearest {
            let j = b.partition_point(|q| q.ts <= t);
            return [j.checked_sub(1), (j < b.len()).then_some(j)].into_iter().flatten().min_by_key(|j| (b[*j].ts - t).abs());
        }
        let last = b.partition_point(|q| q.ts < end).checked_sub(1)?;
        let first = b.partition_point(|q| q.ts < t);
        if first <= last { Some(if earliest { first } else { last }) } else if fill { Some(last) } else { None }
    }).collect()
}
fn overlay(c: &Chart, k: usize, s: &Chart, out: &mut Out) -> Vec<Sub> {
    let (i, symbol) = (c.studies[k].ins(), c.studies[k].def.id == SYMBOL);
    let mut looks = c.studies[k].set.subs.clone();
    out.lines.clear();
    out.arr.clear();
    out.rects.clear();
    let study = if symbol || i.v(10) < 1.0 { None } else { match s.studies.iter().find(|q| q.set.id == i.v(10) as u32) { None => return looks, q => q } };
    out.prices = study.is_none();
    let mut at: Vec<Option<usize>> = if std::ptr::eq(c, s) { (0..c.s.len()).map(Some).collect() } else if symbol { matched(c, s, false, false, i.yes(4)) } else if i.yes(5) { matched(c, s, i.pick(12) == 1, i.pick(13) == 0, i.yes(7)) } else {
        (0..c.s.len()).map(|k| (k + s.s.len()).checked_sub(c.s.len())).collect()
    };
    if !symbol && i.yes(15) { latest(&mut at, i.yes(7)); }
    let (mult, zero) = if symbol { (i.v(2), true) } else { (i.v(6), i.yes(8)) };
    let mult = if mult == 0.0 { 1.0 } else { mult };
    let put = |v: &dyn Fn(usize) -> f64, m: f64| at.iter().map(|j| j.map_or(f64::NAN, |j| { let x = v(j) * m; if x == 0.0 && !zero { f64::NAN } else { x } })).collect::<Vec<f64>>();
    if let Some(q) = study {
        for n in 0..q.def.subs.len().min(24) { let a = q.arr(n); out.arr.insert(n as u32 + 1, put(&|j| a.get(j).copied().unwrap_or(f64::NAN), mult)); }
        for (n, (a, b)) in looks.iter_mut().zip(&q.set.subs).enumerate() {
            if i.yes(11) { (a.color, a.color2, a.auto) = (b.color, b.color2, b.auto); }
            if i.yes(16) { (a.style, a.width, a.line) = (b.style, b.width, b.line); }
            if i.yes(14) { (a.name_label, a.value_label, a.in_values, a.in_line) = (b.name_label, b.value_label, b.in_values, b.in_line); }
            if i.yes(17) || i.yes(14) && a.short.is_empty() { a.short = if b.short.is_empty() { q.def.subs[n].1.clone() } else { b.short.clone() }; }
        }
        if let (true, Some(z)) = (i.yes(19), &q.inst) {
            use af_sdk_sys::{AF_LINE, AF_RAY};
            let x = |j: i32| c.index_of(s.time_at(j as f64)) as f32;
            out.lines = z.draws().iter().filter(|d| matches!(d.kind, AF_LINE | AF_RAY)).map(|d| ((x(d.bar.0), d.y.0 * mult), if d.kind == AF_RAY { None } else { Some((x(d.bar.1), d.y.1 * mult)) }, d.color, d.width, d.align & 7)).collect();
        }
        return looks;
    }
    let (t, b, u) = (s.set.tick, &s.s.bars, s.set.vol_unit * if symbol && i.v(3) != 0.0 { i.v(3) } else { 1.0 });
    let p = |f: &dyn Fn(&Bar) -> f64| put(&|j| f(&b[j]) * t, mult);
    let v = [
        p(&|b| b.o as f64), p(&|b| b.h as f64), p(&|b| b.l as f64), p(&|b| b.c as f64), put(&|j| b[j].vol as f64 * u, 1.0), put(&|j| b[j].trades as f64, 1.0), p(&|b| (b.o + b.h + b.l + b.c) as f64 / 4.0),
        p(&|b| (b.h + b.l + b.c) as f64 / 3.0), p(&|b| (b.h + b.l) as f64 / 2.0), put(&|j| b[j].bid_vol as f64 * u, 1.0), put(&|j| b[j].ask_vol as f64 * u, 1.0),
    ];
    out.arr = (1..).zip(v).collect();
    let mut k = 0;
    while !symbol && i.pick(18) > 0 && k < at.len() {
        let z = k + at[k..].iter().take_while(|j| **j == at[k]).count();
        if let Some(j) = at[k] { let b = &b[j]; out.rects.push((k, z - 1, [b.o, b.h, b.l, b.c].map(|x| x as f64 * t * mult))); }
        k = z;
    }
    if !symbol && i.yes(11) && s.set.own_gfx { if let Some(a) = looks.first_mut() { (a.color, a.color2) = (s.set.gfx.up, s.set.gfx.down); } }
    looks
}
fn latest(at: &mut [Option<usize>], fill: bool) {
    let mut old = None;
    for k in 0..at.len() {
        if at[k].is_some() && at.get(k + 1) != Some(&at[k]) { old = at[k]; } else { at[k] = old.filter(|_| fill); }
    }
}


fn draw_curve(c: &mut Canvas, g: &Geo, ch: &Chart, st: &Study) {
    let (i, v) = (st.ins(), &st.out.curve);
    if v.is_empty() || ch.s.is_empty() { return; }
    let f = font(g, 11);
    let room = g.r.r() as f32 - 14.0 * g.s;
    let left = (g.x(ch.s.len() as f32 - 1.0) + 14.0 * g.s).min(room - 26.0 * g.s * (v.len() - 1) as f32).max(g.r.x as f32 + 20.0);
    let x = |k: usize| left + (room - left) * k as f32 / (v.len() - 1).max(1) as f32;
    for no in 0..5 {
        let b = i.sg(no as u32 + 1);
        if b.style == 5 { continue; }
        let p: Vec<(f32, f32)> = v.iter().enumerate().filter_map(|(k, q)| Some((x(k), g.y((*q.1.get(no)?)?)))).collect();
        for w in p.windows(2) { c.styled(w[0].0, w[0].1, w[1].0, w[1].1, (b.width as f32 * g.s).max(1.0), b.line as u32, b.color, 1.0); }
        for q in &p { c.circle(q.0, q.1, 2.5 * g.s, 0.0, b.color, 1.0); }
    }
    if i.yes(7) { for (k, q) in v.iter().enumerate() { let w = c.text_w(&q.0, f); if k % (1 + (w as f32 / (x(1) - x(0)).max(1.0)) as usize) == 0 { c.text(x(k) as i32 - w / 2, g.r.b() - f.px - 6, &q.0, f, THEME.dim); } } }
}
pub fn month(day: i64) -> String {
    let (y, m, _) = civil(day);
    format!("{} {:02}", ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(m as usize - 1).min(11)], y % 100)
}


pub fn draw_main(c: &mut Canvas, g: &Geo, ch: &Chart, st: &Study) {
    let (i, t, b) = (st.ins(), ch.set.tick, &ch.s.bars);
    let end = g.end.min(b.len());
    if st.def.id == BREAK {
        let w = (g.sp * ch.look.width).max(1.0) as i32 | 1;
        for k in g.first..end {
            let (o, z, up) = (g.y(b[k].o as f64 * t), g.y(b[k].c as f64 * t), b[k].c >= b[k].o);
            let r = rect(g.x(k as f32) as i32 - w / 2, o.min(z) as i32, w, ((o - z).abs() as i32).max(1));
            c.fill(r, i.raw(if up { 2 } else { 4 }).color);
            c.frame(r, i.sg(if up { 1 } else { 3 }).color);
        }
        return;
    }
    let (thick, thin) = (i.sg(2), i.sg(3));
    let (mut strong, mut shoulder, mut waist) = (b.first().is_some_and(|b| b.c >= b.o), f64::INFINITY, f64::NEG_INFINITY);
    for k in 0..end {
        let (o, z) = (b[k].o as f64, b.get(k + 1).map_or(if b[k].h - b[k].o > b[k].o - b[k].l { b[k].h } else { b[k].l }, |n| n.o) as f64);
        let turn = if z > o { (!strong && z > shoulder).then_some(shoulder.max(o)) } else { (strong && z < waist).then_some(waist.min(o)) };
        let now = strong ^ turn.is_some();
        if k >= g.first {
            let x = g.x(k as f32);
            let mut stroke = |x1: f32, a: f64, x2: f32, b: f64, on: bool| { let q = if on { &thick } else { &thin }; c.line(x1, g.y(a * t), x2, g.y(b * t), (q.width as f32 * g.s).max(1.0), q.color, 1.0); };
            match turn { Some(p) => { stroke(x, o, x, p, strong); stroke(x, p, x, z, now); } None => stroke(x, o, x, z, strong) }
            if k + 1 < b.len() { stroke(x, z, x + g.sp, z, now); }
        }
        strong = now;
        (shoulder, waist) = if z > o { (z, o) } else { (o, z) };
    }
}

pub fn draw(c: &mut Canvas, g: &Geo, ch: &Chart, st: &Study, x: &Gfx) -> bool {
    let word = |c: &mut Canvas, t: &str, col: Rgb| { c.text(g.r.x + 6, g.r.b() - 22, t, font(g, 11), col); true };
    match st.def.id.as_str() {
        VALUES | VALUES2 => { draw_values(c, g, ch, st); true }
        LARGE => { draw_large(c, g, ch, st); true }
        CURVE => { draw_curve(c, g, ch, st); true }
        KAGI | BREAK => true,
        FORMULA | FORMULA_BAR | SHEET | SHEET_ALERT | SHEET_TRADE if !st.out.note.is_empty() => word(c, &format!("{}: {}", st.name(), st.out.note), THEME.warn),
        DEPTH | DEPTH_OLD if st.out.arr.is_empty() => word(c, "Market depth is only sent live, and recorded from then on", THEME.dim),
        OVERLAY if !st.out.lines.is_empty() => {
            for ((x0, y0), to, col, w, line) in &st.out.lines {
                let (a, y) = (g.x(*x0), g.y(*y0));
                let (b, z) = to.map_or((g.r.r() as f32, y), |q| (g.x(q.0), g.y(q.1)));
                if b >= g.r.x as f32 && a <= g.r.r() as f32 { c.styled(a, y, b, z, ((*w).max(1) as f32) * g.s, *line, crate::model::ink(*col), 1.0); }
            }
            false
        }
        OVERLAY if !st.out.rects.is_empty() => {
            for (a, z, [o, h, l, cl]) in st.out.rects.iter().filter(|q| q.1 >= g.first && q.0 < g.end) {
                let (x0, x1) = (g.x(*a as f32) - g.sp / 2.0, g.x(*z as f32) + g.sp / 2.0);
                let col = if cl >= o { x.up } else { x.down };
                let body = rect(x0 as i32 + 1, g.y(o.max(*cl)) as i32, ((x1 - x0) as i32 - 2).max(1), ((g.y(*o) - g.y(*cl)).abs() as i32).max(1));
                if st.ins().pick(18) == 1 { c.fill_a(body, col, 0.22); }
                c.frame(body, col);
                let mid = (x0 + x1) / 2.0;
                for (p, q) in [(*h, o.max(*cl)), (o.min(*cl), *l)] { c.line(mid, g.y(p), mid, g.y(q), g.s, col, 0.8); }
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::Library;
    use crate::model::{ChartFile, ChartSet};
    use af_chart::bars::Series;

    fn chart(bars: &[(i64, i64, u64, bool)], secs: i64) -> Chart {
        let mut c = Chart::new(1, ChartFile { num: 1, set: ChartSet { symbol: "X".into(), tick: 0.5, ..Default::default() }, ..Default::default() }, &Library::default(), &mut vec![]);
        c.s = Series::new(Period::Secs(secs), Default::default());
        for (t, px, q, sold) in bars { c.s.push(&Bar::tick(t * SEC, *px, *q as u32, *sold)); }
        c.loaded = true;
        c
    }
    fn add(c: &mut Chart, id: &str) {
        let mut l = Library::default();
        l.defs = vec![std::rc::Rc::new(crate::prof::def(id))];
        let n = c.next_id();
        c.studies.push(l.fresh(id, n).unwrap());
    }

    #[test]
    fn all_of_them_have_settings() {
        assert_eq!(ids().count(), 15);
        for id in ids() { let d = crate::prof::def(id); assert!(d.name != "TPO Profile Chart" && !d.inputs.is_empty() && !d.subs.is_empty(), "{id}"); }
    }

    #[test]
    fn values_of_numbers_bars_by_hand() {
        let mut c = chart(&[(0, 100, 3, false), (10, 99, 5, true), (20, 101, 4, false), (60, 100, 2, true)], 60);
        add(&mut c, VALUES);
        calc(&mut c, &HashMap::new(), None, None);
        let v = |no: u32| c.studies[0].out.arr[&no].clone();
        assert_eq!([v(1), v(2), v(4), v(5), v(8), v(9), v(10), v(19)], [[2.0, -2.0], [12.0, 2.0], [7.0, 0.0], [-5.0, -2.0], [3.0, -2.0], [-2.0, -2.0], [2.0, 0.0], [2.0, 0.0]].map(|q| q.to_vec()));
        assert_eq!((v(34)[0], v(41)[0], v(20)[0], v(43)[0], v(44)[0]), (4.0, 1.0, 5.0, 4.0, -2.0));
        c.s.push(&Bar::tick(70 * SEC, 100, 9, false));
        calc(&mut c, &HashMap::new(), None, None);
        assert_eq!(c.studies[0].out.arr[&10], [2.0, 9.0]);
        add(&mut c, VALUES2);
        calc(&mut c, &HashMap::new(), None, None);
        assert_eq!((c.studies[1].out.arr[&1][0], c.studies[1].out.arr[&10][0]), (4.0, 7.0));
    }

    #[test]
    fn formulas_run_over_the_bars() {
        let mut c = chart(&[(0, 100, 1, false), (60, 104, 1, false), (120, 102, 1, false)], 60);
        add(&mut c, FORMULA);
        c.studies[0].set.texts.insert(0, "=C * 2".into());
        calc(&mut c, &HashMap::new(), None, None);
        assert_eq!(c.studies[0].out.arr[&1], [100.0, 104.0, 102.0]);
        c.studies[0].set.texts.insert(0, "=C -".into());
        calc(&mut c, &HashMap::new(), None, None);
        assert!(!c.studies[0].out.note.is_empty());
    }

    #[test]
    fn a_sheet_counts_its_rows_from_the_newest_bar() {
        let mut c = chart(&[(0, 100, 1, false), (60, 104, 2, false), (120, 102, 3, false), (180, 110, 4, false)], 60);
        add(&mut c, SHEET);
        for (at, t) in [(0, "=E3-E4"), (1, "=K3+L4"), (2, "=IF(F3>2,1,0)")] { c.studies[0].set.texts.insert(at, t.into()); }
        calc(&mut c, &HashMap::new(), None, None);
        let v = |c: &Chart, no: u32| c.studies[0].out.arr[&(2000 + no)].clone();
        assert_eq!((v(&c, 1), v(&c, 2), v(&c, 3)), (vec![50.0, 2.0, -1.0, 4.0], vec![50.0, 52.0, 51.0, 55.0], vec![0.0, 0.0, 1.0, 1.0]));
        c.s.push(&Bar::tick(240 * SEC, 112, 1, false));
        calc(&mut c, &HashMap::new(), None, None);
        assert_eq!((v(&c, 2)[4], v(&c, 3)[4]), (56.0, 0.0));
    }

    #[test]
    fn a_system_trades_when_a_column_becomes_true() {
        let mut c = chart(&[(0, 100, 1, false), (60, 104, 1, false)], 60);
        add(&mut c, SHEET_TRADE);
        c.studies[0].set.texts.insert(0, "=E3>54".into());
        let k = c.studies[0].def.inputs.iter().position(|i| i.no == 58).unwrap();
        c.studies[0].set.inputs[k] = 2.0;
        (c.auto, c.ticket.qty) = (true, 2.0);
        let t = Trade::default();
        calc(&mut c, &HashMap::new(), None, None);
        for (px, orders) in [(106, 0), (110, 1), (111, 1), (100, 1), (112, 2)] {
            c.s.push(&Bar::tick(70 * SEC, px, 1, false));
            calc(&mut c, &HashMap::new(), None, Some(&t));
            assert_eq!(c.orders.len(), orders, "at {px}");
        }
        assert_eq!((c.orders[0].qty, c.studies[0].out.fired.len()), (2.0, 2));
    }

    #[test]
    fn bars_of_another_chart_fit_to_these() {
        let c = chart(&[(0, 1, 1, false), (60, 1, 1, false), (120, 1, 1, false), (180, 1, 1, false)], 60);
        let s = chart(&[(0, 5, 1, false), (120, 6, 1, false), (150, 7, 1, false)], 30);
        assert_eq!(matched(&c, &s, false, false, true), [Some(0), Some(0), Some(2), Some(2)]);
        assert_eq!(matched(&c, &s, true, false, false), [Some(0), None, Some(1), None]);
        assert_eq!(matched(&c, &s, false, true, true), [Some(0), Some(0), Some(1), Some(2)]);
    }

    #[test]
    fn a_value_shows_at_its_last_bar_only() {
        let v = [Some(0), Some(0), Some(1), Some(1), None];
        let (mut a, mut b) = (v, v);
        latest(&mut a, false);
        latest(&mut b, true);
        assert_eq!((a, b), ([None, Some(0), None, Some(1), None], [None, Some(0), Some(0), Some(1), Some(1)]));
    }

    #[test]
    fn values_of_the_pullback_and_of_another_chart() {
        let bars = [(0, 100, 3, false), (10, 102, 5, false), (20, 101, 4, true), (30, 100, 2, true), (60, 101, 1, false), (70, 103, 6, false), (80, 102, 2, true)];
        let mut c = chart(&bars, 60);
        add(&mut c, VALUES);
        let set = |c: &mut Chart, no: u32, v: f64| { let k = c.studies[0].def.inputs.iter().position(|i| i.no == no).unwrap(); c.studies[0].set.inputs[k] = v; };
        set(&mut c, 4, 1.0);
        calc(&mut c, &HashMap::new(), None, None);
        assert_eq!([1, 2, 41].map(|no| c.studies[0].out.arr[&(PULLED + no)][0]), [4.0, 8.0, 0.5]);
        let mut d = chart(&[(0, 100, 1, false), (120, 100, 1, false)], 120);
        d.num = 2;
        add(&mut d, VALUES);
        for (no, v) in [(10, 1.0), (11, 1.0)] { set(&mut d, no, v); }
        calc(&mut d, &HashMap::from([(1, c)]), None, None);
        assert_eq!((d.studies[0].out.arr[&2][0], d.studies[0].out.arr[&1][0], d.studies[0].out.arr[&2][1].is_nan()), (23.0, 7.0, true));
    }

    #[test]
    fn a_line_break_chart_has_boxes_for_bars() {
        let v: Vec<(i64, i64, u64, bool)> = [10, 11, 12, 13, 9, 8].iter().enumerate().map(|(k, p)| (k as i64 * 60, *p, 1, false)).collect();
        let mut c = chart(&v, 60);
        add(&mut c, BREAK);
        c.base = Some(std::mem::replace(&mut c.s, Series::new(Period::Secs(60), Default::default())));
        convert(&mut c);
        assert_eq!(c.s.bars.iter().map(|b| (b.o, b.c)).collect::<Vec<_>>(), [(10, 10), (10, 11), (11, 12), (12, 13), (12, 9), (9, 8)]);
        assert_eq!(month(20_878), "Mar 27");
    }
}
