use crate::big::{bubbles, Bubble, Style};
use crate::chart::Chart;
use crate::draw::{font, nice, Geo};
use crate::gex::Map;
use crate::model::{big, show, Sub};
use crate::prof::In;
use af_chart::bars::{Period, Series};
use af_chart::options::{delta_at, exposure, gamma_at, greeks, held, max_pain, years, Field, Level};
use af_core::store::{civil, DAY};
use af_core::{Nanos, Opt, OptTrade};
use af_ui::gfx::lerp;
use af_ui::{rect, Align, Canvas, Font, THEME};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

pub const MAP: &str = "arcticfox.gamma_heatmap";
pub const ORDERS: &str = "arcticfox.big_orders_option";
pub const HEDGE: &str = "arcticfox.hedging_profile";
pub const PUT_CALL: &str = "arcticfox.put_call_levels";
pub const LEVELS: &str = "arcticfox.gamma_levels";
pub const VOLUME: &str = "arcticfox.options_volume";
pub const SUMMARY: &str = "arcticfox.total_gex_summary";
pub const SURFACE: &str = "arcticfox.options_surface";
const TEXT: &str = include_str!("opt.txt");

pub fn part(all: &'static str, id: &str) -> Option<(&'static str, &'static str, &'static str)> {
    all.split("==|").skip(1).find_map(|p| {
        let (h, t) = p.split_once('\n')?;
        let w: Vec<&str> = h.trim_end().split('|').collect();
        (w[0] == id).then(|| (t, w[1], w[2]))
    })
}
pub fn text(id: &str) -> Option<(&'static str, &'static str, bool)> {
    part(TEXT, id).map(|p| (p.0, p.1, p.2 == "under"))
}
pub fn ids() -> impl Iterator<Item = &'static str> {
    TEXT.split("==|").skip(1).filter_map(|p| p.split('|').next())
}

struct Line {
    price: f64,
    sg: u32,
    weight: f32,
    name: String,
}
#[derive(Default)]
pub struct Show {
    pub text: Vec<String>,
    pub arr: HashMap<u32, Vec<f64>>,
    pub field: Option<Rc<Field>>,
    lines: Vec<Line>,
    rows: Vec<(f64, [f64; 2])>,
    step: f64,
    table: Vec<Vec<(String, i8)>>,
    orders: Vec<Bubble>,
    bars: Vec<[f64; 2]>,
    pub grid: Vec<(i64, Vec<f64>)>,
    ends: (f64, f64, f64),
}
pub struct Data<'a> {
    pub v: &'a [Opt],
    pub trades: &'a [Order],
    pub spot: f64,
    pub now: Nanos,
    pub usual: f64,
    pub year: f64,
    pub map: Map,
    pub s: &'a Series,
    pub tick: f64,
    pub fmt: usize,
    pub zone: usize,
}

fn money(x: f64) -> String {
    format!("{}${}", if x < 0.0 { "-" } else { "" }, big(x.abs()))
}
fn date(t: Nanos) -> String {
    let (_, m, d) = civil(t.div_euclid(DAY));
    format!("{m:02}-{d:02}")
}
fn strike(k: f64) -> String {
    show(k, 13).trim_end_matches(".00").into()
}
fn first_day(v: &[Opt]) -> Vec<Opt> {
    let day = v.iter().map(|o| o.expiry.div_euclid(DAY)).min();
    v.iter().filter(|o| Some(o.expiry.div_euclid(DAY)) == day).cloned().collect()
}
fn at_the_money(v: &[Opt], spot: f64, usual: f64) -> f64 {
    held(&first_day(v), usual).iter().min_by(|a, b| (a.strike - spot).abs().total_cmp(&(b.strike - spot).abs())).map_or(usual, |h| h.iv)
}
fn expected(x: &Data) -> Option<(f64, f64)> {
    let d = *x.s.day.last()?;
    let k = x.s.day.partition_point(|q| *q < d);
    let base = x.s.bars.get(k.checked_sub(1)?)?.c as f64 * x.tick;
    Some((base, base * at_the_money(x.v, x.spot, x.usual) / x.year.sqrt()))
}

pub use af_options::{join, Order};
fn bar_of(s: &Series, ts: Nanos) -> Option<usize> {
    let k = s.bars.partition_point(|b| b.ts <= ts).checked_sub(1)?;
    if let (Period::Secs(x), true) = (s.period, k + 1 == s.bars.len()) { if ts - s.bars[k].ts > x * 1_000_000_000 { return None; } }
    Some(k)
}
fn gap(v: &[f64]) -> f64 {
    let mut d: Vec<f64> = v.windows(2).map(|w| (w[1] - w[0]).abs()).filter(|d| *d > 0.0).collect();
    if d.is_empty() { return 1.0; }
    let k = d.len() / 4;
    *d.select_nth_unstable_by(k, f64::total_cmp).1
}

pub fn work(id: &str, i: &In, x: &Data) -> Show {
    let mut o = Show::default();
    match id {
        MAP => gamma_map(&mut o, i, x),
        ORDERS => big_orders(&mut o, i, x),
        HEDGE => hedging(&mut o, i, x),
        PUT_CALL => put_call(&mut o, i, x),
        LEVELS => levels(&mut o, i, x),
        VOLUME => volume(&mut o, i, x),
        SUMMARY => summary(&mut o, i, x),
        SURFACE => surface(&mut o, i, x),
        _ => {}
    }
    o
}

fn gamma_map(o: &mut Show, i: &In, x: &Data) {
    let g = gamma_at(&held(x.v, x.usual), x.spot, x.now);
    o.text.push(format!("Total gamma {} per 1%: hedgers trade {} the move", money(g), if g >= 0.0 { "against" } else { "with" }));
    if i.pick(20) != 1 { return; }
    let e = exposure(x.v, x.spot, x.now, x.usual);
    o.step = gap(&e.levels.iter().map(|l| x.map.to(l.strike)).collect::<Vec<_>>());
    o.rows = e.levels.iter().map(|l| { let q = l.gex[0] + l.gex[1]; (x.map.to(l.strike), [q.max(0.0), (-q).max(0.0)]) }).collect();
}

fn big_orders(o: &mut Show, i: &In, x: &Data) {
    let n = x.s.len();
    let (d0, d1, reach, m) = (i.v(4) as i64, i.v(5) as i64, i.v(6).clamp(0.5, 300.0) / 100.0, i.pick(20).min(2));
    let fits = |q: &Order| {
        let d = q.t.expiry.div_euclid(DAY) - q.t.ts.div_euclid(DAY);
        let s = if q.t.spot > 0.0 { q.t.spot } else { x.spot };
        d >= d0 && d <= d1 && (q.t.strike / s - 1.0).abs() <= reach && (i.pick(23) == 0 || q.t.call == (i.pick(23) == 1)) && q.size[m] > 0.0
    };
    let mut v: Vec<(usize, &Order)> = x.trades.iter().filter(|q| fits(q)).filter_map(|q| Some((bar_of(x.s, q.t.ts)?, q))).collect();
    let all = v.len();
    let mut min = i.v(21);
    if min <= 0.0 {
        let days: BTreeSet<i32> = v.iter().map(|q| x.s.day[q.0]).collect();
        let k = i.v(22).max(1.0) as usize * days.len().max(1);
        let mut q: Vec<f64> = v.iter().map(|q| q.1.size[m]).collect();
        min = if k < q.len() { *q.select_nth_unstable_by(k, |a, b| b.total_cmp(a)).1 } else { 0.0 };
    }
    v.retain(|q| q.1.size[m] >= min);
    let mut a = [vec![0.0; n], vec![0.0; n], vec![0.0; n]];
    for (k, q) in &v {
        let s = q.size[m];
        a[!q.bull as usize][*k] += s;
        a[2][*k] += if q.bull { s } else { -s };
    }
    let sum = |k: usize| a[k].iter().sum::<f64>();
    let unit = |s: f64| if m == 1 { big(s) } else { money(s) };
    o.text.push(if all == 0 { "No option trades yet: those of futures are followed while the program runs".into() } else { format!("{} of {all} orders from {}: bullish {}, bearish {}", v.len(), unit(min), unit(sum(0)), unit(sum(1))) });
    o.arr = (3..).zip(a).collect();
    o.orders = v.into_iter().map(|(k, q)| {
        let first = match i.pick(24) { 1 => q.t.call, 2 => q.t.buy, _ => q.bull };
        let price = if i.pick(25) == 1 { x.map.to(q.t.strike) } else if q.t.spot > 0.0 { x.map.to(q.t.spot) } else { x.s.bars[k].c as f64 * x.tick };
        let kind = if q.t.call { "Call" } else { "Put" };
        let l = q.t.ts.div_euclid(1_000_000_000) + af_chart::time::offset(x.zone, q.t.ts);
        let iv = if q.t.iv > 0.0 { format!("   Volatility {:.1}%", q.t.iv * 100.0) } else { String::new() };
        Bubble {
            bar: k, ts: q.t.ts, price, span: None, size: q.size[m], look: i.sg(if first { 1 } else { 2 }),
            text: match i.pick(26) { 0 => String::new(), 1 => unit(q.size[m]), _ => format!("{} {} {}", strike(q.t.strike), &kind[..1], unit(q.size[m])) },
            hint: vec![
                format!("{} {} x {} {kind} {}  at  {}", if q.t.buy { "Bought" } else { "Sold" }, big(q.t.qty), strike(q.t.strike), date(q.t.expiry), show(q.t.price, 13)),
                format!("Premium {}   Delta {}{iv}", money(q.size[0]), money(q.size[2])),
                crate::draw::date_time(l),
            ],
        }
    }).collect();
}

fn hedging(o: &mut Show, i: &In, x: &Data) {
    let h = held(x.v, x.usual);
    let (reach, mode) = (i.v(31).clamp(0.1, 50.0) / 100.0, i.pick(20));
    let step = if i.v(10) > 0.0 { i.v(10) } else { nice(x.spot * reach * 2.0 / 70.0, 0.0) };
    let own = delta_at(&h, x.spot, x.now, 0.0);
    let night = (x.now.div_euclid(DAY) + 1) * DAY;
    let trade = |q: f64| match mode {
        1 => {
            let d = delta_at(&h, q + step / 2.0, x.now, 0.0) - delta_at(&h, q - step / 2.0, x.now, 0.0);
            if q >= x.spot { -d } else { d }
        }
        2 => delta_at(&h, q, x.now, 0.0) - delta_at(&h, q, x.now, -0.01),
        3 => delta_at(&h, q, x.now, 0.0) - delta_at(&h, q, night, 0.0),
        _ => own - delta_at(&h, q, x.now, 0.0),
    };
    let (a, b) = ((x.spot * (1.0 - reach) / step).ceil() as i64, (x.spot * (1.0 + reach) / step).floor() as i64);
    o.rows = (a..=b.min(a + 600)).map(|k| { let q = k as f64 * step; let t = trade(q) * q; (x.map.to(q), [t.max(0.0), (-t).max(0.0)]) }).collect();
    o.step = gap(&o.rows.iter().map(|r| r.0).collect::<Vec<_>>());
    let say = |q: f64| { let t = (own - delta_at(&h, q, x.now, 0.0)) * q; format!("{} {}", if t >= 0.0 { "buy" } else { "sell" }, money(t.abs())) };
    o.text.push(format!("Hedgers {} when the price rises by 1%, {} when it falls by 1%", say(x.spot * 1.01), say(x.spot * 0.99)));
}

fn put_call(o: &mut Show, i: &In, x: &Data) {
    let mut m = BTreeMap::<i64, [f64; 2]>::new();
    let e = (i.pick(20) == 1).then(|| exposure(x.v, x.spot, x.now, x.usual));
    match &e {
        Some(e) => for l in &e.levels { m.insert((l.strike * 1e8).round() as i64, [l.gex[0].abs(), l.gex[1].abs()]); },
        None => for q in x.v { m.entry((q.strike * 1e8).round() as i64).or_default()[!q.call as usize] += if i.pick(20) == 2 { q.vol } else { q.oi }; },
    }
    for (side, name) in [(0, "Call"), (1, "Put")] {
        let mut v: Vec<(f64, f64)> = m.iter().filter(|q| q.1[side] > 0.0).map(|(k, q)| (*k as f64 / 1e8, q[side])).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.truncate(i.v(21 + side as u32).clamp(0.0, 60.0) as usize);
        let top = v.first().map_or(1.0, |q| q.1);
        for (k, (s, q)) in v.iter().enumerate() {
            if k < 3 { o.arr.insert(3 + side as u32 * 3 + k as u32, vec![x.map.to(*s); x.s.len()]); }
            let size = if i.yes(9) { format!("  {}", if e.is_some() { money(*q) } else { big(*q) }) } else { String::new() };
            o.lines.push(Line { price: x.map.to(*s), sg: side as u32 + 1, weight: if i.yes(23) { (q / top) as f32 } else { 0.0 }, name: format!("{name} {}{size}", show(x.map.to(*s), x.fmt)) });
        }
    }
    let sum = |k: usize| m.values().map(|q| q[k]).sum::<f64>();
    o.text.push(format!("Calls {}   Puts {}   Puts for each call {:.2}", big(sum(0)), big(sum(1)), sum(1) / sum(0).max(1e-9)));
}

fn levels(o: &mut Show, i: &In, x: &Data) {
    let n = x.s.len();
    let e = exposure(x.v, x.spot, x.now, x.usual);
    let day = first_day(x.v);
    let f = exposure(&day, x.spot, x.now, x.usual);
    let of = |n: &str| format!("{n} of {}", day.first().map_or(String::new(), |q| date(q.expiry)));
    let first = i.yes(32) && day.len() < x.v.len();
    let pain = if i.yes(34) { max_pain(&held(&day, x.usual)) } else { None };
    let own = [
        (1, e.flip, "Zero Gamma".to_string()), (2, e.walls.0, "Call Wall".into()), (3, e.walls.1, "Put Wall".into()),
        (4, f.flip.filter(|_| first), of("Zero Gamma")), (5, f.walls.0.filter(|_| first), of("Call Wall")), (6, f.walls.1.filter(|_| first), of("Put Wall")), (9, pain, "Max Pain".into()),
    ];
    for (sg, q, name) in own {
        let p = q.map(|q| x.map.to(q));
        o.arr.insert(sg, vec![p.unwrap_or(f64::NAN); n]);
        let Some(p) = p else { continue };
        match o.lines.iter_mut().find(|l| (l.price - p).abs() < x.tick / 2.0) {
            Some(l) => l.name = format!("{name}, {}", l.name),
            None => o.lines.push(Line { price: p, sg, weight: 0.0, name: format!("{name} {}", show(p, x.fmt)) }),
        }
    }
    let mut v: Vec<(f64, f64)> = e.levels.iter().map(|l| (x.map.to(l.strike), (l.gex[0] + l.gex[1]).abs())).collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (k, (p, q)) in v.iter().take(i.v(24).clamp(0.0, 40.0) as usize).enumerate() {
        match o.lines.iter_mut().find(|l| (l.price - p).abs() < x.tick / 2.0) {
            Some(l) => l.name += &format!(", GEX {}", k + 1),
            None => o.lines.push(Line { price: *p, sg: 10, weight: 0.0, name: format!("GEX {} {}  {}", k + 1, show(*p, x.fmt), money(*q)) }),
        }
    }
    if let (true, Some((base, m))) = (i.yes(33), expected(x)) {
        for (sg, q, name) in [(7, base + m, "Expected High"), (8, base - m, "Expected Low")] {
            o.arr.insert(sg, vec![q; n]);
            o.lines.push(Line { price: q, sg, weight: 0.0, name: format!("{name} {}", show(q, x.fmt)) });
        }
    }
    o.text.push(format!("Total gamma {} per 1%", money(e.gex)));
}

fn volume(o: &mut Show, i: &In, x: &Data) {
    let cash = i.pick(36) == 1;
    if i.pick(20) == 0 {
        let mut m = BTreeMap::<i64, [f64; 2]>::new();
        let row = i.v(10).max(0.0);
        let at = |s: f64| if row > 0.0 { (s / row).round() * row } else { s };
        for q in x.v.iter().filter(|q| q.vol > 0.0) { m.entry((at(q.strike) * 1e8).round() as i64).or_default()[!q.call as usize] += q.vol * if cash { q.price.max(0.0) * q.size } else { 1.0 }; }
        o.rows = m.iter().map(|(k, q)| (x.map.to(*k as f64 / 1e8), *q)).collect();
        o.step = if row > 0.0 { (x.map.to(x.spot + row) - x.map.to(x.spot)).abs() } else { gap(&o.rows.iter().map(|r| r.0).collect::<Vec<_>>()) };
        let sum = |k: usize| m.values().map(|q| q[k]).sum::<f64>();
        let t = |v: f64| if cash { money(v) } else { big(v) };
        o.text.push(if m.is_empty() { "The source tells no volume of single strikes".into() } else { format!("Volume of the day: calls {}, puts {}, puts for each call {:.2}", t(sum(0)), t(sum(1)), sum(1) / sum(0).max(1e-9)) });
        return;
    }
    let (d0, d1, kind) = (i.v(4) as i64, i.v(5) as i64, i.pick(20) == 1);
    let mut b = vec![[0.0; 2]; x.s.len()];
    for q in x.trades {
        let d = q.t.expiry.div_euclid(DAY) - q.t.ts.div_euclid(DAY);
        if d < d0 || d > d1 { continue; }
        let first = if kind { q.t.call } else { q.bull };
        if let Some(k) = bar_of(x.s, q.t.ts) { b[k][!first as usize] += q.size[!cash as usize]; }
    }
    for k in 0..2 { o.arr.insert(3 + k as u32, b.iter().map(|q| q[k]).collect()); }
    let none = b.iter().all(|q| q[0] + q[1] == 0.0);
    o.text.push(if none { "No option trades yet: those of futures are followed while the program runs" } else if kind { "Calls and puts traded" } else { "Bullish and bearish option trades" }.into());
    o.bars = b;
}

fn summary(o: &mut Show, i: &In, x: &Data) {
    let e = exposure(x.v, x.spot, x.now, x.usual);
    let sign = |v: f64| if v > 0.0 { 1 } else if v < 0.0 { -1 } else { 0 };
    let cell = |t: String| (t, 0i8);
    let p = |v: Option<f64>| v.map_or("-".into(), |v| show(x.map.to(v), x.fmt));
    let part = |k: usize, f: &dyn Fn(&Level) -> [f64; 2]| e.levels.iter().map(|l| f(l)[k]).sum::<f64>();
    let (oc, op) = (part(0, &|l| l.oi), part(1, &|l| l.oi));
    let vol = |call: bool| x.v.iter().filter(|q| q.call == call).map(|q| q.vol).sum::<f64>();
    let (vc, vp) = (vol(true), vol(false));
    let side = match e.flip { Some(f) if x.spot > f => ("price above".to_string(), 1), Some(_) => ("price below".into(), -1), None => cell(String::new()) };
    let mut t: Vec<Vec<(String, i8)>> = vec![
        vec![cell("Total GEX per 1%".into()), (money(e.gex), sign(e.gex))],
        vec![cell("Calls / Puts".into()), (money(part(0, &|l| l.gex)), 1), (money(part(1, &|l| l.gex)), -1)],
        vec![cell("Total DEX".into()), (money(e.dex), sign(e.dex))],
        vec![cell("Zero Gamma".into()), cell(p(e.flip)), side],
        vec![cell("Call Wall / Put Wall".into()), (p(e.walls.0), 1), (p(e.walls.1), -1)],
        vec![cell("Open Calls / Puts".into()), cell(big(oc)), cell(big(op)), cell(format!("{:.2}", op / oc.max(1e-9)))],
    ];
    if vc + vp > 0.0 { t.push(vec![cell("Volume Calls / Puts".into()), cell(big(vc)), cell(big(vp)), cell(format!("{:.2}", vp / vc.max(1e-9)))]); }
    if let Some((b, m)) = expected(x) { t.push(vec![cell("Expected Move".into()), cell(show(b - m, x.fmt)), cell(show(b + m, x.fmt)), cell(format!("{:.2}%", m / b * 100.0))]); }
    let rows = i.v(38).clamp(0.0, 40.0) as usize;
    if rows > 0 { t.push(["Expires", "GEX per 1%", "Part", "Largest"].map(|h| (h.to_string(), 2)).to_vec()); }
    let mut days = BTreeMap::<i64, Vec<Opt>>::new();
    for q in x.v.iter().filter(|q| q.oi > 0.0) { days.entry(q.expiry.div_euclid(DAY)).or_default().push(q.clone()); }
    let each: Vec<(i64, af_chart::options::Exposure)> = days.iter().map(|(d, v)| (*d, exposure(v, x.spot, x.now, x.usual))).collect();
    let whole: f64 = each.iter().map(|q| q.1.gex.abs()).sum();
    for (d, q) in each.iter().take(rows) {
        let best = q.levels.iter().max_by(|a, b| (a.gex[0] + a.gex[1]).abs().total_cmp(&(b.gex[0] + b.gex[1]).abs())).map(|l| l.strike);
        let left = d - x.now.div_euclid(DAY);
        t.push(vec![cell(format!("{}  {}", date(d * DAY), if left == 0 { "today".into() } else { format!("{left} d") })), (money(q.gex), sign(q.gex)), cell(format!("{:.0}%", q.gex.abs() / whole.max(1e-9) * 100.0)), cell(p(best))]);
    }
    o.table = t;
}

fn surface(o: &mut Show, i: &In, x: &Data) {
    let (n, reach, what) = (i.v(44).clamp(4.0, 120.0) as usize, i.v(6).clamp(0.5, 300.0) / 100.0, i.pick(20));
    let (lo, hi) = (x.spot * (1.0 - reach).max(0.05), x.spot * (1.0 + reach));
    let mut days = BTreeMap::<i64, Vec<Opt>>::new();
    for q in x.v { days.entry(q.expiry.div_euclid(DAY)).or_default().push(q.clone()); }
    let at = |k: usize| lo + (hi - lo) * k as f64 / (n - 1) as f64;
    for (d, v) in days {
        let mut row = vec![f64::NAN; n];
        if what == 0 {
            let mut p: Vec<(f64, f64)> = v.iter().filter(|q| q.iv > 0.0 && (q.strike >= x.spot) == q.call).map(|q| (q.strike, q.iv * 100.0)).collect();
            p.sort_by(|a, b| a.0.total_cmp(&b.0));
            p.dedup_by(|a, b| a.0 == b.0);
            for (k, r) in row.iter_mut().enumerate() {
                let j = p.partition_point(|q| q.0 < at(k));
                if j > 0 && j < p.len() { let (a, b) = (p[j - 1], p[j]); *r = a.1 + (b.1 - a.1) * (at(k) - a.0) / (b.0 - a.0); }
            }
        } else {
            let e = exposure(&v, x.spot, x.now, x.usual);
            let mut put = |s: f64, q: f64| { let k = ((s - lo) / (hi - lo) * (n - 1) as f64).round(); if k >= 0.0 && (k as usize) < n { let r = &mut row[k as usize]; *r = if r.is_nan() { q } else { *r + q }; } };
            if what == 3 { for q in &v { put(q.strike, q.vol); } } else { for l in &e.levels { put(l.strike, if what == 1 { (l.gex[0] + l.gex[1]).abs() } else { l.oi[0] + l.oi[1] }); } }
            for r in &mut row { if r.is_nan() { *r = 0.0; } }
        }
        if row.iter().any(|q| q.is_finite()) { o.grid.push((d - x.now.div_euclid(DAY), row)); }
        if o.grid.len() == 24 { break; }
    }
    o.ends = (x.map.to(lo), x.map.to(hi), x.map.to(x.spot));
    o.text.push(format!("{} by strike and day of expiration", ["Implied volatility", "Gamma", "Open contracts", "Volume of the day"][what.min(3)]));
}
pub struct Mesh {
    pub areas: Vec<([(f32, f32); 4], u32)>,
    pub lines: Vec<((f32, f32), (f32, f32), u32, f32)>,
    pub words: Vec<(f32, f32, String, u8)>,
}
pub fn mesh(i: &In, o: &Show, r: af_ui::Rect, s: f32, fmt: usize) -> Mesh {
    let mut m = Mesh { areas: vec![], lines: vec![], words: vec![] };
    let (rows, cols) = (o.grid.len(), o.grid.first().map_or(0, |g| g.1.len()));
    let all = || o.grid.iter().flat_map(|g| g.1.iter().copied()).filter(|q| q.is_finite());
    let lo = all().fold(f64::MAX, f64::min);
    let mut v: Vec<f64> = all().collect();
    let hi = if v.is_empty() { f64::MIN } else { let k = if i.pick(20) == 0 { v.len() * 96 / 100 } else { v.len() - 1 }; *v.select_nth_unstable_by(k, f64::total_cmp).1 };
    if rows == 0 || cols < 2 || lo > hi { return m; }
    let c = [i.raw(1).color, i.raw(2).color, i.raw(3).color];
    let share = |q: f64| ((q - lo) / (hi - lo).max(1e-12)).clamp(0.0, 1.0) as f32;
    let color = |t: f32| if t < 0.5 { lerp(c[0], c[1], t * 2.0) } else { lerp(c[1], c[2], t * 2.0 - 1.0) };
    let unit = |q: f64| if i.pick(20) == 0 { format!("{q:.1}%") } else { big(q) };
    let strike_at = |t: f64| show(o.ends.0 + (o.ends.1 - o.ends.0) * t, fmt);
    let now = ((o.ends.2 - o.ends.0) / (o.ends.1 - o.ends.0)).clamp(0.0, 1.0) as f32;
    let left = |d: i64| if d == 0 { "today".into() } else { format!("{d} d") };
    if i.pick(41) == 1 || rows == 1 {
        let (x0, y0, w, h) = (r.x as f32 + 52.0 * s, r.y as f32 + 24.0 * s, r.w as f32 - 62.0 * s, r.h as f32 - 44.0 * s);
        let (cw, ch) = (w / cols as f32, h / rows as f32);
        let each = (12.0 * s / ch).ceil().max(1.0) as usize;
        for (n, (d, g)) in o.grid.iter().enumerate() {
            let y = y0 + n as f32 * ch;
            if n % each == 0 { m.words.push((x0 - 6.0 * s, y + ch / 2.0, left(*d), 2)); }
            for (k, q) in g.iter().enumerate().filter(|q| q.1.is_finite()) { let x = x0 + k as f32 * cw; m.areas.push(([(x, y), (x + cw - 1.0, y), (x + cw - 1.0, y + ch - 1.0), (x, y + ch - 1.0)], color(share(*q)))); if cw > 40.0 * s && ch > 13.0 * s { m.words.push((x + cw / 2.0, y + ch / 2.0, unit(*q), 1)); } }
        }
        m.lines.push(((x0 + now * w, y0), (x0 + now * w, y0 + h), i.raw(4).color, 1.5));
        for k in 0..5 { let t = k as f32 / 4.0; m.words.push((x0 + t * w, y0 + h + 9.0 * s, strike_at(t as f64), 1)); }
        return m;
    }
    let (turn, tilt) = (i.v(42).to_radians() as f32, i.v(43).clamp(5.0, 85.0).to_radians() as f32);
    let place = |x: f32, y: f32, z: f32| {
        let (x, y) = ((x - 0.5) * 2.0, (y - 0.5) * 1.3);
        let (a, b) = (x * turn.cos() - y * turn.sin(), x * turn.sin() + y * turn.cos());
        (a, -(b * tilt.sin()) - (z - 0.5) * 0.95 * tilt.cos(), b)
    };
    let (fx, fy) = (|n: usize| n as f32 / (cols - 1) as f32, |n: usize| n as f32 / (rows - 1) as f32);
    let points = o.grid.iter().enumerate().flat_map(|(n, g)| g.1.iter().enumerate().filter(|q| q.1.is_finite()).map(move |(j, q)| (n, j, *q))).map(|(n, j, q)| place(fx(j), fy(n), share(q)));
    let ends = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].iter().map(|c| place(c.0, c.1, 0.0)).chain(points).fold((f32::MAX, f32::MIN, f32::MAX, f32::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0), m.2.min(p.1), m.3.max(p.1)));
    let k = ((r.w as f32 - 130.0 * s) / (ends.1 - ends.0)).min((r.h as f32 - 62.0 * s) / (ends.3 - ends.2)).max(1.0);
    let (mx, my) = (r.x as f32 + r.w as f32 / 2.0 - k * (ends.0 + ends.1) / 2.0, r.y as f32 + 8.0 * s + r.h as f32 / 2.0 - k * (ends.2 + ends.3) / 2.0);
    let at = |x: f32, y: f32, z: f32| { let p = place(x, y, z); (mx + p.0 * k, my + p.1 * k) };
    for (a, b) in [((0.0, 0.0), (1.0, 0.0)), ((1.0, 0.0), (1.0, 1.0)), ((1.0, 1.0), (0.0, 1.0)), ((0.0, 1.0), (0.0, 0.0))] { m.lines.push((at(a.0, a.1, 0.0), at(b.0, b.1, 0.0), 0x5a6b8c, 1.0)); }
    let mut v: Vec<(f32, [(f32, f32); 4], u32)> = vec![];
    for n in 0..rows - 1 {
        for j in 0..cols - 1 {
            let q = [o.grid[n].1[j], o.grid[n].1[j + 1], o.grid[n + 1].1[j + 1], o.grid[n + 1].1[j]];
            if q.iter().any(|q| !q.is_finite()) { continue; }
            let z = q.map(share);
            let p = [at(fx(j), fy(n), z[0]), at(fx(j + 1), fy(n), z[1]), at(fx(j + 1), fy(n + 1), z[2]), at(fx(j), fy(n + 1), z[3])];
            v.push((place(fx(j) + 0.5 / cols as f32, fy(n) + 0.5 / rows as f32, 0.0).2, p, color(z.iter().sum::<f32>() / 4.0)));
        }
    }
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    m.areas = v.into_iter().map(|q| (q.1, q.2)).collect();
    let on = |n: usize| { let g = &o.grid[n].1; let q = now * (cols - 1) as f32; let j = (q as usize).min(cols - 2); let (a, b) = (g[j], g[j + 1]); let z = a + (b - a) * (q - j as f32) as f64; z.is_finite().then(|| at(now, fy(n), share(z))) };
    for n in 0..rows - 1 { if let (Some(a), Some(b)) = (on(n), on(n + 1)) { m.lines.push((a, b, i.raw(4).color, 2.0)); } }
    let front = if turn.cos() >= 0.0 { 0.0 } else { 1.0 };
    let side = if turn.sin() >= 0.0 { 0.0 } else { 1.0 };
    for k in 0..5 { let t = k as f32 / 4.0; let p = at(t, front, 0.0); m.words.push((p.0, p.1 + 11.0 * s, strike_at(t as f64), 1)); }
    let each = (rows as f32 / 7.0).ceil() as usize;
    for n in (0..rows).step_by(each.max(1)) { let p = at(1.0 - side, fy(n), 0.0); m.words.push((p.0 + if side == 0.0 { 8.0 } else { -8.0 } * s, p.1 + 4.0 * s, left(o.grid[n].0), if side == 0.0 { 0 } else { 2 })); }
    for (t, q) in [(0.0, lo), (0.5, (lo + hi) / 2.0), (1.0, hi)] { m.words.push((r.r() as f32 - 8.0 * s, r.b() as f32 - 14.0 * s - t * (r.h as f32 - 40.0 * s), unit(q), 2)); }
    m
}

pub fn lines(id: &str, i: &In, o: &Show) -> Vec<(f64, Sub, String)> {
    if !matches!(id, PUT_CALL | LEVELS) { return vec![]; }
    o.lines.iter().map(|l| { let mut s = i.sg(l.sg); s.width += l.weight as f64 * 3.0; (l.price, s, l.name.clone()) }).filter(|l| l.1.style != 5).collect()
}

pub fn on_heat(cx: &mut crate::heat::Cx, id: &str, i: &In, o: &Show, pass: usize) {
    let (v, tick) = (cx.v, cx.ch.set.tick.max(1e-12));
    if pass == 0 && !o.rows.is_empty() && (matches!(id, HEDGE | MAP) || id == VOLUME && i.pick(20) == 0) {
        let left = i.pick(8) == 1 && id != MAP;
        let top = o.rows.iter().map(|q| q.1[0].max(q.1[1])).fold(1e-12, f64::max);
        let wide = v.r.w as f64 * if id == MAP { 0.2 } else { i.v(7).clamp(2.0, 100.0) / 100.0 };
        let h = ((o.step / tick * v.ppt) as f32 * 0.8).clamp(1.0, 14.0 * v.s);
        for (p, q) in &o.rows {
            let y = v.y(p / tick);
            if y < v.r.y as f32 || y > v.r.b() as f32 { continue; }
            for n in 0..2 {
                let w = (q[n] / top * wide) as f32;
                if w >= 1.0 { cx.gl.area(if left { v.r.x as f32 } else { v.r.r() as f32 - w }, y - h / 2.0 + n as f32 * h / 2.0, w, (h / 2.0).max(1.0), i.raw(n as u32 + 1).color, 0.6); }
            }
        }
    }
    if pass == 1 && !o.orders.is_empty() {
        let m = o.orders.iter().filter(|b| b.ts >= v.left && b.ts <= v.right).map(|b| crate::heat::Mark { t: b.ts, p: b.price / tick, q: b.size, look: b.look.clone(), shape: crate::heat::Shape::Ring, text: b.text.clone(), end: None }).collect();
        crate::heat::marks(cx, m, i.v(29).clamp(4.0, 400.0), i.pick(26) > 0);
    }
    if pass == 2 && id == ORDERS && !o.text.is_empty() && !o.orders.iter().any(|b| b.ts >= v.left && b.ts <= v.right) {
        let mut rows: Vec<Vec<(String, u32)>> = o.text.iter().map(|t| vec![(t.clone(), 0xdbe6f5)]).collect();
        if !o.orders.is_empty() { rows.push(vec![("None of them is in the time shown".into(), 0x8a9ab4)]); }
        crate::gauge::table(cx, 0, "No Orders To Show", &[460.0], &rows);
    }
    if pass == 2 && !o.table.is_empty() {
        let c = [i.raw(1).color, i.raw(2).color];
        let rows: Vec<Vec<(String, u32)>> = o.table.iter().map(|r| r.iter().map(|(t, k)| (t.clone(), match k { 1 => c[0], -1 => c[1], 2 => 0x8a9ab4, _ => 0xdbe6f5 })).collect()).collect();
        crate::gauge::table(cx, i.pick(39), "Total GEX Summary", &[132.0, 74.0, 74.0, 62.0], &rows);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw(c: &mut Canvas, g: &Geo, ch: &Chart, id: &str, i: &In, o: &Show, note: &[String], mouse: Option<(i32, i32)>) {
    let (r, s) = (g.r, g.s);
    let f = font(g, 11);
    let top = first_line(ch, id, f, s);
    match id {
        MAP => {
            if let Some(q) = o.field.as_ref().filter(|_| i.pick(20) == 0) {
                let (all, w) = (c.clip_rect(), c.w as usize);
                let line = paint_field(g, ch, i, q, all, 2, |z, col, al| {
                    for y in z.y..z.b() { for p in &mut c.pixels()[y as usize * w + z.x as usize..][..z.w as usize] { *p = lerp(*p, col, al); } }
                });
                flip_line(c, g, i, &line);
            }
            let top = o.rows.iter().map(|q| q.1[0].max(q.1[1])).fold(0.0, f64::max);
            let h = g.span(o.step).max(1.0);
            for (p, q) in o.rows.iter().filter(|_| top > 0.0) {
                let (y, k) = (g.y(*p), if q[0] > 0.0 { 0 } else { 1 });
                if y < r.y as f32 - h || y > r.b() as f32 + h { continue; }
                let a = (q[k] / top * i.v(26).max(0.1)).min(1.0).powf(0.6) * (1.0 - i.v(22).clamp(0.0, 95.0) / 100.0);
                c.fill_a(rect(r.x, (y - h / 2.0) as i32, r.w, h.ceil() as i32), i.sg(k as u32 + 1).color, a as f32);
            }
        }
        SURFACE => {
            let m = mesh(i, o, r, s, ch.set.format);
            c.fill(r, g.back);
            for (p, col) in &m.areas { c.poly(p, *col, 0.94); for k in 0..4 { let (a, b) = (p[k], p[(k + 1) % 4]); c.line(a.0, a.1, b.0, b.1, 1.0, 0x0b1118, 0.35); } }
            for (a, b, col, w) in &m.lines { c.line(a.0, a.1, b.0, b.1, w * s, *col, 0.95); }
            for (x, y, t, al) in &m.words { let w = c.text_w(t, f); c.text(*x as i32 - w * *al as i32 / 2, *y as i32 - f.px * 3 / 5, t, f, af_ui::seen(THEME.dim, g.back)); }
        }
        ORDERS => {
            let y = Style { least: i.v(28).clamp(2.0, 400.0) as f32, most: i.v(29).clamp(i.v(28).clamp(2.0, 400.0), 600.0) as f32, alpha: 1.0 - i.v(30).clamp(0.0, 95.0) as f32 / 100.0, sizes: 1, words: if i.pick(26) == 0 { 0 } else { 3 }, moment: true, extend: 0 };
            bubbles(c, g, &ch.s, ch.set.tick, &y, &o.orders, mouse);
        }
        HEDGE => rows(c, g, i, o, true, i.pick(20) != 1, f),
        VOLUME if i.pick(20) == 0 => rows(c, g, i, o, i.pick(36) == 1, false, f),
        VOLUME => volume_bars(c, g, i, o, g.first..g.end, &|k| g.x(k) - g.sp / 2.0),
        PUT_CALL | LEVELS => {
            let ahead = i.pick(if id == PUT_CALL { 24 } else { 35 }) == 1;
            let from = if ahead { g.x(ch.s.len() as f32 - 1.0).clamp(r.x as f32, r.r() as f32 - 40.0 * s) } else { r.x as f32 };
            let bars = ch.studies.iter().filter(|q| !q.set.hide && matches!(q.def.id.as_str(), crate::gex::GEX | HEDGE)).map(|q| q.ins()).filter(|q| q.pick(8) == 0).map(|q| q.v(7).clamp(2.0, 100.0)).fold(0.0, f64::max);
            let right = r.r() - (r.w as f64 * bars.min(60.0) / 100.0) as i32;
            let mut taken: Vec<(i32, i32, i32)> = vec![];
            for (p, sb, t) in lines(id, i, o) {
                let y = g.y(p);
                if y < r.y as f32 || y > r.b() as f32 { continue; }
                c.styled(from, y, r.r() as f32, y, (sb.width as f32 * s).max(1.0), sb.line as u32, sb.color, 0.85);
                let (w, ty) = (c.text_w(&t, f) + 8, y as i32 - f.px - 4);
                let mut x = right - w;
                while let Some(q) = taken.iter().find(|q| (q.0 - ty).abs() < f.px + 2 && x < q.2 && x + w > q.1) { x = q.1 - w - 4; }
                if x > r.x { c.text(x, ty, &t, f, sb.color); taken.push((ty, x, x + w)); }
            }
        }
        _ => {}
    }
    if !o.table.is_empty() { return table(c, g, i, o, note, top); }
    if i.yes(13) || o.text.is_empty() {
        for (n, t) in o.text.iter().chain(note).enumerate() {
            let (w, y) = (c.text_w(t, f), r.y + top + n as i32 * (f.px + 6));
            c.fill_a(rect(r.x + 4, y, w + 10, f.px + 5), g.back, 0.8);
            c.text(r.x + 9, y + 1, t, f, af_ui::seen(if n == 0 { THEME.text } else { THEME.dim }, g.back));
        }
    }
}

fn volume_bars(c: &mut impl crate::tools::Paint, g: &Geo, i: &In, o: &Show, seen: std::ops::Range<usize>, edge: &dyn Fn(f32) -> f32) {
    let r = g.r;
    let h = r.h as f32 * (i.v(37).clamp(2.0, 100.0) / 100.0) as f32;
    let seen = seen.start.min(o.bars.len())..seen.end.min(o.bars.len());
    let top = o.bars[seen.clone()].iter().map(|b| b[0].max(b[1])).fold(0.0, f64::max);
    let mid = r.b() as f32 - h / 2.0;
    for k in seen.filter(|_| top > 0.0) {
        let (a, b) = (edge(k as f32), edge(k as f32 + 1.0));
        let w = (((b - a) * 0.7) as i32).max(1);
        let x = ((a + b) / 2.0) as i32 - w / 2;
        for n in 0..2 {
            let q = (o.bars[k][n] / top) as f32 * h / 2.0;
            if q > 0.5 { c.fill_a(rect(x, (if n == 0 { mid - q } else { mid }) as i32, w, q.ceil() as i32), i.sg(n as u32 + 1).color, 0.8); }
        }
    }
    c.fill_a(rect(r.x, mid as i32, r.w, 1), THEME.dim, 0.5);
}

pub fn under_heat(c: &mut impl crate::tools::Paint, g: &Geo, ch: &Chart, id: &str, i: &In, o: &Show, edge: &dyn Fn(f32) -> f32) {
    if let Some(q) = o.field.as_ref().filter(|_| id == MAP && i.pick(20) == 0) {
        let line = paint_field(g, ch, i, q, g.r, 6, |z, col, al| c.fill_a(z, col, al));
        flip_line(c, g, i, &line);
    }
    if id == VOLUME && i.pick(20) != 0 { volume_bars(c, g, i, o, ch.lay.first..ch.lay.end, edge); }
}

pub fn first_line(ch: &Chart, id: &str, f: Font, s: f32) -> i32 {
    let names = if ch.set.hide_studies || ch.set.data_line.first() == Some(&1) { 0 } else { ch.studies.iter().filter(|q| ch.reg(q.set.region) == 1 && q.set.show_name).count() as i32 };
    let all = ch.studies.iter().any(|q| q.def.id == id && !q.out.gex.show.table.is_empty());
    let before: usize = ch.studies.iter().take_while(|q| all || q.def.id != id).filter(|q| !q.set.hide && (q.def.id == crate::gex::GEX || text(&q.def.id).is_some()) && q.out.gex.show.table.is_empty()).map(|q| { let n = q.out.gex.show.text.len(); if q.ins().yes(13) || n == 0 { n + q.out.gex.text.len() } else { 0 } }).sum();
    names * (f.px + (4.0 * s) as i32) + (6.0 * s) as i32 + before as i32 * (f.px + 6)
}

fn rows(c: &mut Canvas, g: &Geo, i: &In, o: &Show, cash: bool, level: bool, f: Font) {
    if o.rows.is_empty() { return; }
    let (r, s, left, values) = (g.r, g.s, i.pick(8) == 1, i.yes(9));
    let px = g.span(o.step).max(1e-6);
    let least = if values { 12.0 * s } else { 3.0 * s };
    let join = [1.0, 2.0, 4.0, 5.0, 10.0, 20.0, 40.0, 50.0, 100.0, 200.0, 500.0].into_iter().find(|m| m * px >= least).unwrap_or(1000.0) as f64;
    let mut m = BTreeMap::<i64, ([f64; 2], u32)>::new();
    for (p, q) in &o.rows {
        let e = m.entry((p / (o.step * join)).round() as i64).or_default();
        for k in 0..2 { e.0[k] += q[k]; }
        e.1 += 1;
    }
    if level { for e in m.values_mut() { for k in 0..2 { e.0[k] /= e.1 as f64; } } }
    let seen = |k: i64| { let y = g.y(k as f64 * o.step * join); (y > r.y as f32 - 40.0 && y < r.b() as f32 + 40.0).then_some(y) };
    let top = m.iter().filter(|q| seen(*q.0).is_some()).map(|q| q.1 .0[0].max(q.1 .0[1])).fold(0.0, f64::max);
    if top <= 0.0 { return; }
    let full = r.w as f32 * (i.v(7) as f32 / 100.0).clamp(0.02, 1.0);
    let h = (px * join as f32 - 1.0).clamp(1.0, 60.0 * s);
    for (k, (q, _)) in &m {
        let Some(y) = seen(*k) else { continue };
        let both = q[0] > 0.0 && q[1] > 0.0;
        for n in 0..2 {
            if q[n] <= 0.0 { continue; }
            let w = (q[n] / top) as f32 * full * 0.94;
            let (hh, yy) = if both { (h / 2.0, y - h / 2.0 + n as f32 * h / 2.0) } else { (h, y - h / 2.0) };
            let z = rect(if left { r.x } else { (r.r() as f32 - w) as i32 }, yy.round() as i32, (w as i32).max(1), (hh as i32).max(1));
            c.fill_a(z, i.sg(n as u32 + 1).color, if q[n] == top { 0.85 } else { 0.5 });
            if values && hh >= f.px as f32 * 0.85 {
                let t = if cash { money(q[n]) } else { big(q[n]) };
                let tw = c.text_w(&t, f) + 8;
                let x = match (left, z.w > tw) { (true, true) => z.x + 4, (true, false) => z.r() + 4, (false, true) => z.r() - tw + 4, _ => z.x - tw + 4 };
                c.text_in(rect(x, z.y, tw, z.h), &t, f, af_ui::seen(THEME.text, g.back), Align::Left);
            }
        }
    }
}

fn table(c: &mut Canvas, g: &Geo, i: &In, o: &Show, note: &[String], top: i32) {
    let (r, s) = (g.r, g.s);
    let f = Font { face: "Segoe UI", px: (i.v(40).clamp(7.0, 40.0) as f32 * s) as i32, weight: 400 };
    let b = Font { weight: 600, face: "Segoe UI Semibold", ..f };
    let mut w = [0i32; 4];
    for row in &o.table { for (k, (t, _)) in row.iter().enumerate().take(4) { w[k] = w[k].max(c.text_w(t, b) + (14.0 * s) as i32); } }
    let (line, pad) = (f.px + (6.0 * s) as i32, (8.0 * s) as i32);
    let wide = w.iter().sum::<i32>() + pad * 2;
    let mut foot: Vec<String> = vec![];
    for t in note.first().iter().flat_map(|t| t.split_whitespace()) {
        match foot.last_mut() { Some(l) if c.text_w(&format!("{l} {t}"), f) <= wide - pad * 2 => { l.push(' '); l.push_str(t); } _ => foot.push(t.into()) }
    }
    let high = line * (o.table.len() + foot.len()) as i32 + pad * 2;
    let (x, y) = (if i.pick(39) % 2 == 0 { r.x + pad } else { r.r() - wide - pad }, if i.pick(39) == 0 { r.y + top } else if i.pick(39) == 1 { r.y + pad } else { r.b() - high - pad });
    let q = rect(x, y, wide, high);
    c.fill_a(q, THEME.raised, 1.0 - i.v(22).clamp(0.0, 95.0) as f32 / 100.0);
    c.frame(q, THEME.line);
    let mut y = y + pad;
    for row in &o.table {
        if row[0].1 == 2 { c.fill_a(rect(q.x + 1, y, q.w - 2, line), THEME.line, 0.5); }
        let mut x = q.x + pad;
        for (k, (t, col)) in row.iter().enumerate().take(4) {
            let ink = match col { 1 => i.sg(1).color, -1 => i.sg(2).color, 2 => THEME.dim, _ => if k == 0 { THEME.dim } else { THEME.text } };
            c.text_in(rect(x, y, w[k] - (10.0 * s) as i32, line), t, if k == 1 && *col != 2 { b } else { f }, ink, if k == 0 { Align::Left } else { Align::Right });
            x += w[k];
        }
        y += line;
    }
    for (k, t) in foot.iter().enumerate() { c.text_in(rect(q.x + pad, y + k as i32 * line, q.w - pad * 2, line), t, f, THEME.faint, Align::Left); }
}

fn paint_field(g: &Geo, ch: &Chart, i: &In, q: &Field, clip: af_ui::Rect, b: i32, mut put: impl FnMut(af_ui::Rect, u32, f32)) -> Vec<Option<(f32, f32)>> {
    let r = g.r.and(clip);
    if r.w < 4 || r.h < 4 || q.most <= 0.0 || ch.s.is_empty() { return vec![]; }
    let map = ch.studies.iter().find(|s| s.def.id == MAP).map_or(Map::default(), |s| s.out.gex.map);
    let (up, down) = (i.raw(1).color, i.raw(2).color);
    let strong = 1.0 - i.v(22).clamp(0.0, 95.0) as f32 / 100.0;
    let part = |t: Nanos| (t - q.t.0) as f64 / (q.t.1 - q.t.0).max(1) as f64 * (q.cols - 1) as f64;
    let place = |v: f64, n: usize| (v >= 0.0 && v <= (n - 1) as f64).then(|| { let a = (v as usize).min(n - 2); (a, (v - a as f64) as f32) });
    let cols: Vec<Option<(usize, f32)>> = (0..r.w / b).map(|k| (r.x + k * b) as f32).map(|x| place(part(if g.clock.is_some() { g.time(x) } else { ch.time_at(g.bar(x)) }), q.cols)).collect();
    let rows: Vec<Option<(usize, f32)>> = (0..r.h / b).map(|k| place((map.back(g.val((r.y + k * b) as f32)) - q.p.0) / (q.p.1 - q.p.0) * (q.rows - 1) as f64, q.rows)).collect();
    let mut ends = [(f32::MAX, 0f32); 2];
    for (b, _) in rows.iter().step_by(4).flatten() { for (a, _) in cols.iter().step_by(8).flatten() { let v = q.v[a * q.rows + b]; let e = &mut ends[(v < 0.0) as usize]; (e.0, e.1) = (e.0.min(v.abs()), e.1.max(v.abs())); } }
    let whole = ends[0].1.max(ends[1].1).max(1e-6);
    let bend = 1.0 / i.v(26).clamp(0.1, 10.0) as f32;
    let rgb = |c: u32| [(c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32];
    let ramp = |c: u32| -> [[f32; 3]; 33] { std::array::from_fn(|k| { let t = k as f32 / 32.0; rgb(if t < 0.6 { lerp(lerp(c, 0, 0.75), c, t / 0.6) } else { lerp(c, 0xffffff, (t - 0.6) / 0.4 * 0.35) }) }) };
    let (up, down) = (ramp(up), ramp(down));
    for (k, y) in rows.iter().enumerate() {
        let Some((p, fy)) = *y else { continue };
        for (j, x) in cols.iter().enumerate() {
            let Some((a, fx)) = *x else { continue };
            let at = |c: usize, r: usize| q.v[c * q.rows + r];
            let v = (at(a, p) * (1.0 - fy) + at(a, p + 1) * fy) * (1.0 - fx) + (at(a + 1, p) * (1.0 - fy) + at(a + 1, p + 1) * fy) * fx;
            let e = ends[(v < 0.0) as usize];
            let part = ((v.abs() - e.0) / (e.1 - e.0).max(e.1 * 0.05).max(1e-6)).clamp(0.0, 1.0).powf(bend);
            let al = strong * (0.25 + 0.75 * (v.abs() / whole).min(1.0).sqrt());
            let col = (if v >= 0.0 { &up } else { &down })[(part * 32.0) as usize];
            put(rect(r.x + j as i32 * b, r.y + k as i32 * b, b, b), (col[0] as u32) << 16 | (col[1] as u32) << 8 | col[2] as u32, al);
        }
    }
    cols.iter().enumerate().step_by(3).map(|(j, x)| {
        let flip = x.and_then(|(a, f)| Some(q.flip[a]? * (1.0 - f as f64) + q.flip[a + 1]? * f as f64));
        flip.map(|p| (r.x as f32 + (j as i32 * b) as f32, g.y(map.to(p))))
    }).collect()
}
fn flip_line(c: &mut impl crate::tools::Paint, g: &Geo, i: &In, v: &[Option<(f32, f32)>]) {
    let line = i.sg(3);
    if line.style == 5 { return; }
    for w in v.windows(2) {
        if let [Some(a), Some(b)] = w { if (a.1 - b.1).abs() < 60.0 * g.s { c.styled(a.0, a.1, b.0, b.1, (line.width as f32 * g.s).max(1.0), line.line as u32, line.color, 0.95); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prof::def;

    #[test]
    fn every_indicator_has_its_settings() {
        assert_eq!(ids().collect::<Vec<_>>(), [MAP, ORDERS, HEDGE, PUT_CALL, LEVELS, VOLUME, SUMMARY, SURFACE]);
        for id in ids() {
            let d = def(id);
            assert!(d.name != "TPO Profile Chart" && d.inputs.len() > 8 && !d.subs.is_empty(), "{id}");
            for (no, name) in [(1, "Options From"), (15, "Underlying"), (4, "First Day"), (5, "Last Day"), (6, "Strikes"), (14, "Seconds")] { assert!(d.inputs.iter().any(|i| i.no == no && i.name.starts_with(name)), "{id} {no}"); }
        }
    }

    #[test]
    fn trades_of_one_moment_are_one_order_with_a_direction() {
        let t = |ts: i64, call: bool, buy: bool, qty: f64, price: f64| OptTrade { ts: ts * 1_000_000, strike: 100.0, expiry: 10 * DAY, call, price, qty, size: 50.0, buy, iv: 0.2, spot: 100.0 };
        let mut v = vec![];
        join(&mut v, [t(0, true, true, 1.0, 2.0), t(2, false, true, 5.0, 1.0), t(3, true, true, 3.0, 4.0), t(90, true, true, 1.0, 2.0)]);
        join(&mut v, [t(91, false, false, 1.0, 2.0)]);
        assert_eq!(v.iter().map(|o| (o.size[1], o.bull)).collect::<Vec<_>>(), [(4.0, true), (5.0, false), (1.0, true), (1.0, true)]);
        assert_eq!((v[0].t.price, v[0].size[0]), (3.5, 700.0));
        assert!((v[0].size[2] / (4.0 * 50.0 * 100.0) - 0.51).abs() < 0.02);
    }

    #[test]
    fn each_of_them_works_something_out() {
        let mut s = Series::new(Period::Secs(3600), Default::default());
        for k in 0..60i64 { s.push(&af_core::Bar::tick(k * 3_600_000_000_000, 7400 + k % 5, 1, false)); }
        let now = 59 * 3_600_000_000_000 + 1000;
        let oi = |k: i64, call: bool| (1000.0 - (k - if call { 7450 } else { 7350 }).abs() as f64 * 10.0).max(10.0);
        let v: Vec<Opt> = (7200..=7600).step_by(25).flat_map(|k| [(true, 3), (false, 3), (true, 9), (false, 9)].map(|(call, d)| Opt { strike: k as f64, expiry: d * DAY, call, oi: oi(k, call), size: 50.0, iv: 0.15, price: 3.0, quote: 0.0, vol: 10.0 })).collect();
        let mut trades = vec![];
        join(&mut trades, (0..20).rev().map(|k| OptTrade { ts: now - k * 1_800_000_000_000, strike: 7400.0, expiry: 3 * DAY, call: k % 2 == 0, price: 5.0, qty: 1.0 + k as f64, size: 50.0, buy: true, iv: 0.15, spot: 7401.0 }));
        let x = Data { v: &v, trades: &trades, spot: 7401.0, now, usual: 0.2, year: 252.0, map: Map::Shift(2.0), s: &s, tick: 1.0, fmt: 13, zone: af_chart::time::UTC };
        let run = |id: &str, set: &[(u32, f64)]| {
            let d = def(id);
            let mut t = crate::model::StudySet { inputs: d.inputs.iter().map(|i| i.def).collect(), subs: d.subs.iter().map(|s| s.3.clone()).collect(), ..Default::default() };
            for (no, v) in set { t.inputs[d.inputs.iter().position(|i| i.no == *no).unwrap()] = *v; }
            work(id, &In { d: &d, s: &t }, &x)
        };
        let o = run(PUT_CALL, &[(21, 2.0), (22, 3.0)]);
        assert_eq!((o.lines.iter().filter(|l| l.sg == 1).count(), o.lines.iter().filter(|l| l.sg == 2).count(), o.arr[&3][0], o.arr[&6][0]), (2, 3, 7452.0, 7352.0));
        let o = run(LEVELS, &[]);
        let names: Vec<&str> = o.lines.iter().map(|l| l.name.as_str()).collect();
        assert!(o.arr[&2][0] > 7402.0 && o.arr[&3][0] < 7402.0 && names.iter().any(|n| n.contains("Call Wall")) && names.iter().any(|n| n.starts_with("Expected High")), "{names:?}");
        let o = run(HEDGE, &[]);
        let at = |p: f64| o.rows.iter().min_by(|a, b| (a.0 - p).abs().total_cmp(&(b.0 - p).abs())).unwrap().1;
        assert!(o.rows.len() > 30 && at(7600.0) != [0.0; 2] && at(7403.0)[0] + at(7403.0)[1] < at(7600.0)[0] + at(7600.0)[1]);
        for m in 1..4 { assert!(run(HEDGE, &[(20, m as f64)]).rows.iter().any(|r| r.1 != [0.0; 2]), "{m}"); }
        let o = run(ORDERS, &[(22, 4.0)]);
        assert!(o.orders.len() >= 4 && o.orders.len() < 20 && o.orders.iter().all(|b| b.price == 7403.0), "{}", o.orders.len());
        assert_eq!((run(VOLUME, &[]).rows.len(), run(VOLUME, &[(10, 100.0)]).rows.len()), (17, 5));
        assert_eq!(run(VOLUME, &[(20, 1.0)]).bars.iter().map(|b| b[0] + b[1]).sum::<f64>(), (1..=20).sum::<i32>() as f64);
        assert_eq!(run(SUMMARY, &[(38, 5.0)]).table.len(), 8 + 1 + 2);
        assert_eq!(run(MAP, &[(20, 1.0)]).rows.len(), 17);
    }
}
