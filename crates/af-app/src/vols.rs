use crate::data::now;
use crate::desk::{ask, closes, price as last_price, text, NO_ADVICE};
use crate::gex::Listed;
use crate::model::{show, vol};
use crate::term::{day_text, facts, signed, today, Graph, Line, Req, View};
use crate::App;
use af_chart::options::{greeks, implied, price, years};
use af_core::store::DAY;
use af_core::Opt;
use std::collections::BTreeMap;

const HOW: &str = "Volatilities in percent a year.";

fn chain(a: &mut App, r: &Req, title: &str) -> Result<(Listed, BTreeMap<i64, Vec<Opt>>), View> {
    match a.listed(&r.sym, 400) {
        Ok(l) => {
            let t = now();
            let mut m = BTreeMap::<i64, Vec<Opt>>::new();
            for o in l.opts.iter().filter(|o| o.expiry > t) { m.entry(o.expiry.div_euclid(DAY)).or_default().push(o.clone()); }
            for v in m.values_mut() { v.sort_by(|a, b| a.strike.total_cmp(&b.strike)); }
            Ok((l, m))
        }
        Err((why, syms)) => { let mut v = View::say(&format!("{title}: {}", r.sym), why).again(true); v.every = 2; v.syms = syms; Err(v) }
    }
}
fn begin(l: &Listed, r: &Req, title: &str, note: &str) -> View {
    let mut v = View::say(&format!("{title}: {}", r.sym), format!("{}. {HOW} {note}", l.note)).again(true);
    (v.every, v.syms) = (5, l.syms.clone());
    v
}
fn smile(v: &[Opt], spot: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = v.iter().filter(|o| o.iv > 0.005 && o.iv < 5.0 && o.call == (o.strike >= spot)).map(|o| (o.strike, o.iv)).collect();
    out.dedup_by_key(|x| x.0);
    out
}
fn line_at(v: &[(f64, f64)], x: f64) -> Option<f64> {
    let k = v.partition_point(|p| p.0 < x);
    if v.is_empty() { return None; }
    if k == 0 { return Some(v[0].1); }
    if k == v.len() { return Some(v[k - 1].1); }
    let (a, b) = (v[k - 1], v[k]);
    Some(a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0))
}
fn wings(s: &[(f64, f64)], spot: f64, t: f64) -> Option<(f64, f64)> {
    let near = |call: bool| s.iter().filter(|p| (p.0 >= spot) == call).map(|p| ((greeks(spot, p.0, t, p.1, call).0.abs() - 0.25).abs(), p.1)).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|x| x.0 < 0.1).map(|x| x.1);
    Some((near(false)?, near(true)?))
}
fn above(f: f64, k: f64, t: f64, v: f64) -> f64 { ((f * greeks(f, k, t, v, true).0 - price(f, k, t, v, true)) / k).clamp(0.0, 1.0) }
fn realized(c: &[(i64, f64)], n: usize) -> Vec<(f64, f64)> {
    let m: Vec<(i64, f64)> = c.windows(2).filter(|w| w[0].1 > 0.0 && w[1].1 > 0.0).map(|w| (w[1].0, (w[1].1 / w[0].1).ln())).collect();
    m.windows(n).map(|w| { let mean = w.iter().map(|x| x.1).sum::<f64>() / n as f64; (w[n - 1].0 as f64, (w.iter().map(|x| (x.1 - mean).powi(2)).sum::<f64>() / (n - 1) as f64 * 252.0).sqrt() * 100.0) }).collect()
}
fn rank(v: &[(f64, f64)]) -> Option<f64> { let x = v.last()?.1; (v.len() > 20).then(|| v.iter().filter(|p| p.1 < x).count() as f64 * 100.0 / (v.len() - 1) as f64) }
fn pc(x: Option<f64>) -> String { x.map_or(String::new(), |x| format!("{:.1}", x * 100.0)) }
fn chosen(r: &Req, m: &BTreeMap<i64, Vec<Opt>>) -> Option<i64> {
    let day = r.args.iter().find_map(|w| crate::bonds::iso(w).or_else(|| Some(today() + w.parse::<i64>().ok()?)));
    m.keys().min_by_key(|d| day.map_or(**d, |x| (**d - x).abs())).copied()
}
fn round_marks(lo: f64, hi: f64, f: usize) -> Vec<(f64, String)> { (0..5).map(|k| { let x = lo + (hi - lo) * k as f64 / 4.0; (x, show(x, f)) }).collect() }

pub fn table(a: &mut App, r: &Req) -> View {
    let (l, m) = match chain(a, r, "Options") { Ok(x) => x, Err(v) => return v };
    let Some(day) = chosen(r, &m) else { return View::say(&format!("Options: {}", r.sym), format!("{}: no options that have not ended.", l.note)) };
    let f = facts(a, &r.sym).1;
    let mut v = begin(&l, r, "Options", &format!("{} OPTIONS 30 shows the day nearest to 30 days from now.", r.sym)).cols(&[(">Open Interest", 100), (">Volume", 75), (">Delta", 65), (">Vol. %", 65), (">Call", 85), (">Strike", 95), (">Put", 85), (">Vol. %", 65), (">Delta", 65), (">Volume", 75), (">Open Interest", 100)]);
    let o = &m[&day];
    let t = years(now(), o[0].expiry);
    let mut strikes: Vec<f64> = o.iter().map(|x| x.strike).collect();
    strikes.dedup();
    let mid = strikes.partition_point(|k| *k < l.spot);
    let cell = |k: f64, call: bool| {
        let Some(x) = o.iter().find(|x| x.strike == k && x.call == call) else { return vec![String::new(); 5] };
        let p = if x.quote > 0.0 { x.quote } else if x.price > 0.0 { x.price } else if x.iv > 0.0 { price(l.spot, k, t, x.iv, call) } else { 0.0 };
        let n = |x: f64| if x > 0.0 { vol(x) } else { String::new() };
        let mut c = vec![n(x.oi), n(x.vol), if x.iv > 0.0 { format!("{:.2}", greeks(l.spot, k, t, x.iv, call).0) } else { String::new() }, if x.iv > 0.0 { format!("{:.1}", x.iv * 100.0) } else { String::new() }, if p > 0.0 { show(p, f) } else { String::new() }];
        if !call { c.reverse(); }
        c
    };
    let from = mid.saturating_sub(30);
    for (i, k) in strikes.iter().enumerate().skip(from).take(60) {
        if i == mid { v.rows.push(Line::head(&format!("Price now: {}", show(l.spot, f)))); }
        let mut c = cell(*k, true);
        c.push(show(*k, f));
        c.extend(cell(*k, false));
        v.rows.push(Line::new(c).go(format!("{} PRICER {} {k} {}", r.sym, if *k >= l.spot { "C" } else { "P" }, day - today())));
    }
    let mut days: Vec<Line> = vec![Line::head(&format!("Ends {}: {} days. Other days:", day_text(day), day - today()))];
    days.extend(m.iter().filter(|x| *x.0 != day).take(12).map(|(d, o)| Line::new(vec![vol(o.iter().map(|x| x.oi).sum()), vol(o.iter().map(|x| x.vol).sum()), String::new(), String::new(), String::new(), day_text(*d), format!("{} days", d - today())]).go(format!("{} OPTIONS {}", r.sym, day_text(*d)))));
    v.rows.extend(days);
    let s = smile(o, l.spot);
    if let Some(x) = line_at(&s, l.spot) { v.big = format!("{:.1}%", x * 100.0); let move_ = l.spot * x * t.sqrt() * 0.8; v.sub = format!("volatility at the price; the options expect a move of about {} until {}", show(move_, f), day_text(day)); }
    v
}
pub fn volatility(a: &mut App, r: &Req) -> View {
    if r.first { ask(a, &r.sym, 800); }
    let c = closes(a, &r.sym);
    let got = chain(a, r, "Volatility").ok();
    let mut v = View::say(&format!("Volatility: {}", r.sym), format!("{HOW} Realized: how much the daily closes moved. Implied: what options at the price stand for. The rank says how many percent of the days of this history were quieter. {}", got.as_ref().map_or("No options are known of this symbol yet.", |g| g.0.note.as_str()))).cols(&[("", 220), (">Now %", 80), (">Lowest %", 85), (">Highest %", 85), (">Rank", 65)]).again(true);
    v.every = 5;
    v.syms = got.as_ref().map_or(vec![], |g| g.0.syms.clone());
    let all: Vec<(usize, Vec<(f64, f64)>)> = [10, 20, 60, 120, 250].iter().map(|n| (*n, realized(&c, *n))).collect();
    for (n, s) in &all { if let Some(x) = s.last() { let (lo, hi) = s.iter().fold((f64::MAX, 0.0f64), |m, p| (m.0.min(p.1), m.1.max(p.1))); v.rows.push(Line::new(vec![format!("Realized, {n} days"), format!("{:.1}", x.1), format!("{lo:.1}"), format!("{hi:.1}"), rank(s).map_or(String::new(), |x| format!("{x:.0}"))])); } }
    let mut month = None;
    if let Some((l, m)) = &got {
        let term: Vec<(f64, f64)> = m.iter().filter_map(|(d, o)| Some(((d - today()) as f64, line_at(&smile(o, l.spot), l.spot)?))).collect();
        if !term.is_empty() { v.rows.push(Line::head("Implied, at the price")); }
        v.rows.extend(term.iter().take(14).map(|p| Line::new(vec![format!("{}  ({:.0} days)", day_text(today() + p.0 as i64), p.0), format!("{:.1}", p.1 * 100.0)]).go(format!("{} SKEW {:.0}", r.sym, p.0))));
        month = line_at(&term, 30.0).map(|x| x * 100.0);
    }
    let from = (today() - 500) as f64;
    let cut = |n: usize| all[n].1.iter().filter(|p| p.0 >= from).copied().collect::<Vec<_>>();
    let mut g = Graph { names: vec![text("Realized, 20 days"), text("60 days")], lines: vec![cut(1), cut(2)], digits: 1, ..Default::default() };
    if let (Some(x), Some(a), Some(b)) = (month, g.lines[0].first().copied(), g.lines[0].last().copied()) { g.names.push(text("Implied now, 30 days")); g.lines.push(vec![(a.0, x), (b.0, x)]); }
    v.graph = Some(g).filter(|g| g.lines[0].len() > 1);
    let now20 = all[1].1.last().map(|x| x.1);
    if let Some(x) = month.or(now20) { v.big = format!("{x:.1}%"); v.sub = match (month, now20) { (Some(i), Some(q)) => format!("implied for 30 days; that is {} than the last 20 days were ({q:.1}%)", if i > q { "more" } else { "less" }), (Some(_), None) => text("implied for 30 days"), _ => text("realized over 20 days") }; }
    if v.rows.is_empty() { v.note = format!("No daily prices yet: connect with F11. {}", v.note); }
    v
}
pub fn skew(a: &mut App, r: &Req) -> View {
    let (l, m) = match chain(a, r, "Volatility by Strike") { Ok(x) => x, Err(v) => return v };
    let f = facts(a, &r.sym).1;
    let mut v = begin(&l, r, "Volatility by Strike", "Put and call: where the delta is a quarter. Skew: put less call; when it is high, falls are feared more than rises. Bend: their middle above the one at the price.").cols(&[("Ends", 100), (">Days", 60), (">At the Price", 95), (">Put", 65), (">Call", 65), (">Skew", 65), (">Bend", 65), (">Expected Move", 115)]);
    let pick = chosen(r, &m);
    for (d, o) in m.iter().take(24) {
        let (s, t) = (smile(o, l.spot), years(now(), o[0].expiry));
        let Some(x) = line_at(&s, l.spot) else { continue };
        let w = wings(&s, l.spot, t);
        let e = w.map_or(0.0, |w| w.0 - w.1);
        v.rows.push(Line::new(vec![day_text(*d), (d - today()).to_string(), pc(Some(x)), pc(w.map(|w| w.0)), pc(w.map(|w| w.1)), w.map_or(String::new(), |_| signed(e * 100.0, 1)), w.map_or(String::new(), |w| signed(((w.0 + w.1) / 2.0 - x) * 100.0, 1)), show(l.spot * x * t.sqrt() * 0.8, f)]).go(format!("{} SKEW {}", r.sym, day_text(*d))));
    }
    let days: Vec<i64> = m.keys().filter(|d| pick.is_none_or(|p| **d >= p)).copied().filter(|d| smile(&m[d], l.spot).len() > 3).collect();
    let near = |d: &i64| -> Vec<(f64, f64)> { let t = years(now(), m[d][0].expiry).sqrt(); smile(&m[d], l.spot).into_iter().filter(|p| (p.0 / l.spot).ln().abs() < (t * p.1 * 2.5).max(0.02)).map(|p| (p.0, p.1 * 100.0)).collect() };
    let some: Vec<i64> = [0, days.len() / 3, days.len() * 2 / 3].iter().filter_map(|i| days.get(*i).copied()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let lines: Vec<Vec<(f64, f64)>> = some.iter().map(near).collect();
    let (lo, hi) = lines.iter().flatten().fold((f64::MAX, 0.0f64), |m, p| (m.0.min(p.0), m.1.max(p.0)));
    if hi > lo { v.graph = Some(Graph { names: some.iter().map(|d| day_text(*d)).collect(), lines, digits: 1, marks: round_marks(lo, hi, f), ..Default::default() }); }
    if v.rows.is_empty() { v.note = format!("The source of these options gives no volatility. {}", v.note); }
    v
}
pub fn chance(a: &mut App, r: &Req) -> View {
    let (l, m) = match chain(a, r, "Chance of a Price") { Ok(x) => x, Err(v) => return v };
    let f = facts(a, &r.sym).1;
    let level: Option<f64> = r.args.iter().find_map(|w| w.replace(',', "").parse().ok()).filter(|x: &f64| *x > 0.0 && x.is_finite());
    let mut v = begin(&l, r, "Chance of a Price", &format!("Out of the volatility of the options, so it is what the market pays for and no forecast. The chance to touch a price on the way is about twice the one to end beyond it. {NO_ADVICE}"));
    if let Some(k) = level {
        v = v.cols(&[("Until", 100), (">Days", 60), (">Ends Above %", 110), (">Ends Below %", 110), (">Touched %", 95)]);
        let mut line = vec![];
        for (d, o) in &m {
            let Some(s) = line_at(&smile(o, l.spot), k) else { continue };
            let p = above(l.spot, k, years(now(), o[0].expiry), s) * 100.0;
            let beyond = if k >= l.spot { p } else { 100.0 - p };
            line.push(((*d) as f64, (beyond * 2.0).min(100.0)));
            v.rows.push(Line::new(vec![day_text(*d), (d - today()).to_string(), format!("{p:.1}"), format!("{:.1}", 100.0 - p), format!("{:.1}", (beyond * 2.0).min(100.0))]));
        }
        if let Some(x) = line.iter().min_by(|a, b| (a.0 - today() as f64 - 30.0).abs().total_cmp(&(b.0 - today() as f64 - 30.0).abs())) { v.big = format!("{:.0}%", x.1); v.sub = format!("chance that {} is touched until {}", show(k, f), day_text(x.0 as i64)); }
        v.graph = Some(Graph { names: vec![text("Chance to touch it, by day")], lines: vec![line], digits: 0, dots: true, ..Default::default() }).filter(|g| g.lines[0].len() > 1);
        return v;
    }
    v = v.cols(&[("Until", 100), (">Days", 60), (">1 of 10 Below", 110), (">1 of 6 Below", 105), (">Middle", 95), (">1 of 6 Above", 105), (">1 of 10 Above", 110)]);
    let mut lines = vec![vec![]; 3];
    for (d, o) in &m {
        let (s, t) = (smile(o, l.spot), years(now(), o[0].expiry));
        if s.len() < 3 { continue; }
        let at = |want: f64| { let (mut lo, mut hi) = (l.spot * 0.05, l.spot * 8.0); for _ in 0..50 { let k = (lo * hi).sqrt(); if above(l.spot, k, t, line_at(&s, k).unwrap()) > want { lo = k } else { hi = k } } lo };
        let q = [0.9, 5.0 / 6.0, 0.5, 1.0 / 6.0, 0.1].map(at);
        for (i, k) in [0, 2, 4].iter().enumerate() { lines[i].push((*d as f64, q[*k])); }
        let mut c = vec![day_text(*d), (d - today()).to_string()];
        c.extend(q.iter().map(|x| show(*x, f)));
        v.rows.push(Line::new(c));
    }
    v.sub = format!("{} CHANCE {} gives the chance of one price", r.sym, show(l.spot * 1.02, f));
    v.graph = Some(Graph { names: vec![text("1 of 10 below"), text("Middle"), text("1 of 10 above")], lines, digits: 2, ..Default::default() }).filter(|g| g.lines[0].len() > 1);
    v
}
pub fn compare(a: &mut App, r: &Req) -> View {
    let names: Vec<String> = if r.args.is_empty() { ["ES", "NQ", "RTY", "ZN", "6E", "6J", "GC", "SI", "CL", "NG", "ZC", "BTC"].map(String::from).into() } else { r.args.iter().filter(|w| a.is_symbol(w)).cloned().collect() };
    let mut v = View::say("Volatility Compared", format!("{HOW} Realized, out of daily closes of the front contracts. The rank says how many percent of the days of the last two years were quieter.")).cols(&[("Symbol", 130), ("Description", 220), (">10 Days %", 85), (">20 Days %", 85), (">60 Days %", 85), (">250 Days %", 90), (">Rank", 60)]).again(true);
    v.every = 5;
    for n in names {
        let s = a.symbol_named(&n);
        if r.first { ask(a, &s, 800); }
        let c = closes(a, &s);
        let all = [10, 20, 60, 250].map(|n| realized(&c, n));
        if all[1].is_empty() { continue; }
        let mut l = vec![s.clone(), facts(a, &s).2];
        l.extend(all.iter().map(|x| x.last().map_or(String::new(), |x| format!("{:.1}", x.1))));
        l.push(rank(&all[1]).map_or(String::new(), |x| format!("{x:.0}")));
        v.rows.push(Line::new(l).go(format!("{s} VOLATILITY")));
    }
    if v.rows.is_empty() { v.note = format!("No daily prices yet: connect with F11. {}", v.note); }
    v
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Leg { n: f64, kind: char, k: f64 }
fn leg(t: &str) -> Option<Leg> {
    let (sign, t) = match t.strip_prefix('-') { Some(x) => (-1.0, x), None => (1.0, t.strip_prefix('+').unwrap_or(t)) };
    let at = t.find(['C', 'P', 'F'])?;
    let n: f64 = if at == 0 { 1.0 } else { t[..at].parse().ok()? };
    let k: f64 = t[at + 1..].parse().ok()?;
    (n > 0.0 && n <= 1e6 && k > 0.0 && k.is_finite()).then(|| Leg { n: n * sign, kind: t.as_bytes()[at] as char, k })
}
impl Leg {
    fn worth(&self, f: f64, t: f64, v: f64) -> f64 {
        self.n * match self.kind { 'F' => f - self.k, c => if t <= 0.0 { if c == 'C' { (f - self.k).max(0.0) } else { (self.k - f).max(0.0) } } else { price(f, self.k, t, v, c == 'C') } }
    }
    fn risk(&self, f: f64, t: f64, v: f64) -> [f64; 4] {
        if self.kind == 'F' { return [self.n, 0.0, 0.0, 0.0]; }
        let (d, g) = greeks(f, self.k, t, v, self.kind == 'C');
        let day = 1.0 / 365.0;
        let p = |t: f64, v: f64| price(f, self.k, t, v, self.kind == 'C');
        [d, g, p(t, v + 0.005) - p(t, (v - 0.005).max(1e-3)), if t > day { p(t - day, v) - p(t, v) } else { p(1e-9, v) - p(t, v) }].map(|x| x * self.n)
    }
}
fn ground(a: &mut App, r: &Req, days: f64) -> (Option<f64>, f64, String, Vec<String>, Option<(Listed, BTreeMap<i64, Vec<Opt>>)>) {
    if r.first { ask(a, &r.sym, 400); }
    let got = chain(a, r, "").ok();
    let c = closes(a, &r.sym);
    if let Some((l, m)) = &got {
        let term: Vec<(f64, f64)> = m.iter().filter_map(|(d, o)| Some(((d - today()) as f64, line_at(&smile(o, l.spot), l.spot)?))).collect();
        if let Some(x) = line_at(&term, days) { let (s, n, y) = (l.spot, l.note.clone(), l.syms.clone()); return (Some(s), x, n, y, got); }
    }
    let real = realized(&c, 20).last().map(|x| x.1 / 100.0);
    (last_price(a, &r.sym), real.unwrap_or(0.2), text(if real.is_some() { "Volatility of the last 20 days" } else { "No prices are known: volatility 20 percent" }), got.as_ref().map_or(vec![r.sym.clone()], |g| g.0.syms.clone()), got)
}
fn words(r: &Req) -> (Vec<Leg>, Vec<f64>, Option<f64>) {
    let legs = r.args.iter().filter_map(|w| leg(w)).collect();
    let n = r.args.iter().filter_map(|w| w.replace(',', "").parse().ok()).filter(|x: &f64| x.is_finite() && *x > 0.0).collect();
    (legs, n, r.args.iter().find_map(|w| w.strip_suffix('%')?.parse().ok()).filter(|x: &f64| *x > 0.1 && *x < 800.0).map(|x| x / 100.0))
}
pub fn pricer(a: &mut App, r: &Req) -> View {
    let (_, n, given) = words(r);
    let call = !r.args.iter().any(|w| w == "P" || w == "PUT");
    let days = n.get(1).copied().unwrap_or(30.0).clamp(0.01, 3650.0);
    let (spot, usual, from, syms, _) = ground(a, r, days);
    let f = facts(a, &r.sym).1;
    let mut v = View::say(&format!("Option Calculator: {}", r.sym), format!("ES PRICER C 7500 30 is a call with the strike 7500 that ends in 30 days; 18% behind it sets the volatility, a price behind the days is turned into one. {from}. {NO_ADVICE}")).cols(&[("", 210), (">", 120), ("", 380)]).again(true);
    (v.every, v.syms) = (2, syms);
    let Some(spot) = spot.or(n.first().copied()) else { return v };
    let k = n.first().copied().unwrap_or(spot);
    let t = days / 365.0;
    let paid = n.get(2).copied();
    let from_price = paid.and_then(|p| implied(p, spot, k, t, call));
    let s = given.or(from_price).unwrap_or(usual);
    let l = Leg { n: 1.0, kind: if call { 'C' } else { 'P' }, k };
    let (p, q) = (l.worth(spot, t, s), l.risk(spot, t, s));
    let mut put = |a: &str, b: String, c: &str| v.rows.push(Line::new(vec![a.into(), b, c.into()]));
    put("Price of the underlying", show(spot, f), "");
    put("Strike", show(k, f), &format!("{}% from the price", signed((k / spot - 1.0) * 100.0, 2)));
    put("Days", crate::term::big(days), &day_text(today() + days.ceil() as i64));
    put("Volatility", format!("{:.2}%", s * 100.0), if paid.is_some() && from_price.is_none() { "no volatility gives the price that was typed" } else if from_price.is_some() && given.is_none() { "worked out from the price that was typed" } else if given.is_some() { "as typed" } else { "usual for these days" });
    put("Worth", show(p, f), &format!("{} of it if it ended now", show(l.worth(spot, 0.0, s), f)));
    put("Delta", format!("{:.4}", q[0]), "moves so much when the underlying moves by 1");
    put("Gamma", format!("{:.6}", q[1]), "delta changes so much then");
    put("Vega", format!("{:.4}", q[2]), "for one percent more volatility");
    put("Theta", format!("{:.4}", q[3]), "for one day less");
    put("Chance to end with a value", format!("{:.1}%", if call { above(spot, k, t, s) } else { 1.0 - above(spot, k, t, s) } * 100.0), "");
    put("Break-even at the end", show(if call { k + p } else { k - p }, f), "underlying where it earns back what it cost");
    v.big = show(p, f);
    v.sub = format!("{} {} for {} days", if call { "call" } else { "put" }, show(k, f), crate::term::big(days));
    v.graph = Some(payoff(&[l], p, spot, t, s, f));
    v
}
fn payoff(legs: &[Leg], cost: f64, spot: f64, t: f64, s: f64, f: usize) -> Graph {
    let w = (s * t.sqrt() * 2.5).clamp(0.01, 2.0);
    let far = legs.iter().map(|l| (l.k / spot).ln().abs() * 1.3).fold(w, f64::max).min(2.0);
    let xs: Vec<f64> = (0..=120).map(|i| spot * (far * (i as f64 / 60.0 - 1.0)).exp()).collect();
    let line = |t: f64| xs.iter().map(|x| (*x, legs.iter().map(|l| l.worth(*x, t, s)).sum::<f64>() - cost)).collect::<Vec<_>>();
    Graph { names: vec![text("Result at the end"), text("Now")], lines: vec![line(0.0), line(t)], digits: 2, marks: round_marks(xs[0], xs[120], f), ..Default::default() }
}
pub fn strategy(a: &mut App, r: &Req) -> View {
    let (legs, n, given) = words(r);
    let days = n.first().copied().unwrap_or(30.0).clamp(0.01, 3650.0);
    let (spot, usual, from, syms, got) = ground(a, r, days);
    let f = facts(a, &r.sym).1;
    let mut v = View::say(&format!("Strategy: {}", r.sym), format!("ES STRATEGY +1C7400 -1C7500 30 buys a call with the strike 7400 and sells one with 7500, both for 30 days. P is a put, F the future itself at a price; 18% sets one volatility for all. Without it each strike has its own out of the options. {from}. {NO_ADVICE}")).cols(&[("Part", 150), (">Price", 95), (">Vol. %", 70), (">Delta", 80), (">Gamma", 90), (">Vega", 80), (">Theta", 80)]).again(true);
    (v.every, v.syms) = (2, syms);
    let Some(spot) = spot.or(legs.first().map(|l| l.k)) else { return v };
    if legs.is_empty() {
        let k = |x: f64| { let step = 10f64.powf((spot * 0.02).log10().floor()); (spot * x / step).round() * step };
        v.cols = vec![];
        v = v.cols(&[("Examples", 200), ("", 420)]);
        for (n, t) in [("Call spread", format!("+1C{} -1C{}", k(1.0), k(1.03))), ("Straddle", format!("+1C{0} +1P{0}", k(1.0))), ("Strangle", format!("+1C{} +1P{}", k(1.03), k(0.97))), ("Iron condor", format!("+1P{} -1P{} -1C{} +1C{}", k(0.94), k(0.97), k(1.03), k(1.06))), ("Butterfly", format!("+1C{} -2C{} +1C{}", k(0.97), k(1.0), k(1.03))), ("Future with a put", format!("+1F{0} +1P{1}", k(1.0), k(0.97)))] { let go = format!("{} STRATEGY {t} 30", r.sym); v.rows.push(Line::new(vec![n.into(), go.clone()]).go(go)); }
        return v;
    }
    let t = days / 365.0;
    let day = got.as_ref().and_then(|(l, m)| { let d = m.keys().min_by_key(|d| (**d - today() - days as i64).abs())?; Some(smile(&m[d], l.spot)) });
    let own = |k: f64| given.or_else(|| line_at(day.as_ref()?, k)).unwrap_or(usual);
    let mut sum = [0.0; 5];
    for l in &legs {
        let s = own(l.k);
        let (p, q) = (l.worth(spot, t, s), l.risk(spot, t, s));
        for (a, b) in sum.iter_mut().zip([p, q[0], q[1], q[2], q[3]]) { *a += b; }
        v.rows.push(Line::new(vec![format!("{} {} {}", signed(l.n, 0), match l.kind { 'C' => "call", 'P' => "put", _ => "future" }, show(l.k, f)), show(p, f), if l.kind == 'F' { String::new() } else { format!("{:.1}", s * 100.0) }, format!("{:.3}", q[0]), format!("{:.5}", q[1]), format!("{:.3}", q[2]), format!("{:.3}", q[3])]));
    }
    v.rows.push(Line::new(vec![text("All together"), show(sum[0], f), String::new(), format!("{:.3}", sum[1]), format!("{:.5}", sum[2]), format!("{:.3}", sum[3]), format!("{:.3}", sum[4])]));
    let cost = sum[0];
    let s = own(spot);
    let mut at: Vec<f64> = legs.iter().map(|l| l.k).collect();
    at.extend([1e-6, spot * 20.0]);
    let end = |x: f64| legs.iter().map(|l| l.worth(x, 0.0, s)).sum::<f64>() - cost;
    let slope = legs.iter().filter(|l| l.kind != 'P').map(|l| l.n).sum::<f64>();
    let (lo, hi) = at.iter().map(|x| end(*x)).fold((f64::MAX, f64::MIN), |m, x| (m.0.min(x), m.1.max(x)));
    let g = payoff(&legs, cost, spot, t, s, f);
    let zero: Vec<String> = g.lines[0].windows(2).filter(|w| (w[0].1 < 0.0) != (w[1].1 < 0.0)).map(|w| show(w[0].0 - w[0].1 * (w[1].0 - w[0].0) / (w[1].1 - w[0].1), f)).collect();
    v.rows.push(Line::head("At the end"));
    for (n, x) in [("Most it can win", if slope > 0.0 { text("no limit") } else { show(hi, f) }), ("Most it can lose", if slope < 0.0 { text("no limit") } else { show(-lo, f) }), ("Break-even at", zero.join(", "))] { v.rows.push(Line::new(vec![n.into(), x])); }
    v.big = show(cost.abs(), f);
    v.sub = text(if cost >= 0.0 { "to pay now, in points of the underlying" } else { "received now, in points of the underlying" });
    v.graph = Some(g);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn opts() -> Vec<Opt> {
        let e = now() + 30 * DAY;
        (0..41).flat_map(|i| [true, false].map(|call| Opt { strike: 80.0 + i as f64, expiry: e, call, iv: 0.2 + (100.0 - 80.0 - i as f64) * 0.002, oi: 1.0, size: 1.0, ..Default::default() })).collect()
    }
    #[test]
    fn volatility_by_strike_and_its_skew() {
        let s = smile(&opts(), 100.0);
        assert_eq!(s.len(), 41);
        assert!((line_at(&s, 100.0).unwrap() - 0.2).abs() < 1e-9 && (line_at(&s, 90.5).unwrap() - 0.219).abs() < 1e-9);
        let w = wings(&s, 100.0, 30.0 / 365.0).unwrap();
        assert!(w.0 > 0.2 && w.1 < 0.2);
    }
    #[test]
    fn chances_add_up() {
        assert!((above(100.0, 100.0, 0.1, 0.2) - 0.4874).abs() < 1e-3);
        assert!(above(100.0, 1.0, 0.1, 0.2) > 0.999 && above(100.0, 900.0, 0.1, 0.2) < 1e-3);
    }
    #[test]
    fn parts_of_a_strategy_are_read_and_valued() {
        assert_eq!(["+1C7400", "-2P70.5", "C5", "F100", "30", "18%", "C"].map(leg), [Some(Leg { n: 1.0, kind: 'C', k: 7400.0 }), Some(Leg { n: -2.0, kind: 'P', k: 70.5 }), Some(Leg { n: 1.0, kind: 'C', k: 5.0 }), Some(Leg { n: 1.0, kind: 'F', k: 100.0 }), None, None, None]);
        let (c, p, f) = (leg("C95").unwrap(), leg("-P95").unwrap(), leg("F95").unwrap());
        assert!((c.worth(100.0, 0.2, 0.3) + p.worth(100.0, 0.2, 0.3) - f.worth(100.0, 0.2, 0.3)).abs() < 1e-5);
        assert_eq!(c.worth(100.0, 0.0, 0.3), 5.0);
    }
    #[test]
    fn realized_volatility_of_a_steady_swing() {
        let c: Vec<(i64, f64)> = (0..60).map(|i| (i, if i % 2 == 0 { 100.0 } else { 101.0 })).collect();
        let v = realized(&c, 20);
        assert_eq!(v.len(), 40);
        assert!((v[0].1 - 0.00995 * (20.0f64 / 19.0).sqrt() * 252f64.sqrt() * 100.0).abs() < 0.05);
    }
}
