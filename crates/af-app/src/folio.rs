use crate::data::now;
use crate::desk::{ask, closes, correlation, price, text, waits, NO_ADVICE};
use crate::model::{show, Settings};
use crate::term::{big, day_text, facts, last, signed, Graph, Line, Req, View};
use crate::{futures, web, App};
use std::collections::BTreeMap;

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Held { pub sym: String, pub qty: f64, pub paid: Option<f64>, pub hand: Option<f64> }
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Folio { pub name: String, pub held: Vec<Held> }

const ACCOUNT: &str = "ACCOUNT";
const NONE: &str = "Nothing is held yet. PORTFOLIO ADD ES 2 6900 puts two contracts at 6900 in, PORTFOLIO ACCOUNT shows the simulated account.";
fn title(a: &App, t: &str) -> String { format!("{t}: {}", if a.set.folio.is_empty() { "MAIN" } else { &a.set.folio }) }
fn num(t: &str) -> Option<f64> {
    let t = if !t.contains('.') && t.matches(',').count() == 1 && t.rsplit(',').next().is_some_and(|x| x.len() != 3) { t.replace(',', ".") } else { t.replace(',', "") };
    t.parse().ok().filter(|x: &f64| x.is_finite())
}
fn mine(s: &mut Settings) -> Option<&mut Folio> {
    if s.folio == ACCOUNT { return None; }
    if s.folio.is_empty() { s.folio = text("MAIN"); }
    let k = match s.folios.iter().position(|f| f.name == s.folio) { Some(k) => k, None => { s.folios.push(Folio { name: s.folio.clone(), held: vec![] }); s.folios.len() - 1 } };
    Some(&mut s.folios[k])
}
fn named(a: &App, w: &str) -> Option<String> { if a.is_symbol(w) { Some(a.symbol_named(w)) } else { crate::firms::known(w).then(|| w.to_string()) } }
fn put(f: &mut Folio, h: Held) { match f.held.iter_mut().find(|x| x.sym == h.sym) { Some(x) => { let hand = h.hand.or(x.hand); *x = Held { hand, ..h }; } None => f.held.push(h) } }
fn held(a: &mut App) -> Vec<Held> {
    if a.set.folio == ACCOUNT { let v: Vec<_> = a.accts().0.pos.values().filter(|p| p.net_qty != 0).map(|p| (p.sym.clone(), p.net_qty, p.avg_px)).collect(); return v.into_iter().map(|(s, q, p)| { let tick = facts(a, &s).0; Held { sym: s, qty: q as f64, paid: Some(p * tick), hand: None } }).collect(); }
    a.set.folios.iter().find(|f| f.name == a.set.folio || a.set.folio.is_empty() && f.name == "MAIN").map_or(vec![], |f| f.held.clone())
}
pub fn plain(a: &mut App) -> Vec<(String, f64, Option<f64>, f64)> { held(a).into_iter().map(|h| { let p = point(a, &h.sym); (h.sym, h.qty, h.paid, p) }).collect() }
struct Own { h: Held, px: Option<f64>, point: f64, day: Option<(f64, f64)>, past: Vec<(i64, f64)> }
impl Own { fn worth(&self) -> Option<f64> { Some(self.px? * self.h.qty * self.point) } }
fn point(a: &App, s: &str) -> f64 { a.set.symbol(s).filter(|x| x.tick > 0.0 && x.tick_value > 0.0).map_or(1.0, |x| x.tick_value / x.tick) }
fn past(a: &mut App, s: &str, first: bool) -> Vec<(i64, f64)> {
    let f = futures::front(s).filter(|f| a.data.svc(f).is_some() || !closes(a, f).is_empty());
    if first { ask(a, s, 800); if let Some(f) = &f { ask(a, f, 800); } }
    let (x, y) = (f.map_or(vec![], |f| closes(a, &f)), closes(a, s));
    if x.len() > y.len() { x } else { y }
}
fn own(a: &mut App, first: bool, history: bool) -> Vec<Own> {
    held(a).into_iter().map(|h| {
        let past = if history { past(a, &h.sym, first) } else { if first { ask(a, &h.sym, 10); } vec![] };
        Own { px: h.hand.or_else(|| price(a, &h.sym)), point: point(a, &h.sym), day: last(a, &h.sym).and_then(|l| l.1), past, h }
    }).collect()
}
fn live(a: &App, v: &mut View, o: &[Own]) { (v.live, v.syms) = (true, o.iter().map(|x| x.h.sym.clone()).filter(|s| a.is_symbol(s)).collect()); }
fn go(a: &App, s: &str) -> String { if a.is_symbol(s) { format!("{s} QUOTE") } else { format!("COMPANY {s}") } }

pub fn portfolio(a: &mut App, r: &Req) -> View {
    let (word, w) = (r.args.first().map_or("", String::as_str), r.args.get(1..).unwrap_or(&[]));
    let mut told = String::new();
    if r.first && !word.is_empty() {
        let own = a.set.folio != ACCOUNT;
        let what = w.first().and_then(|x| named(a, x));
        let some = "The simulated account changes with its orders only: PORTFOLIO USE MAIN goes to a portfolio of your own.";
        match word {
            "ADD" | "REMOVE" | "PRICE" | "PASTE" if !own => told = text(some),
            "ADD" => match (what, w.get(1).and_then(|x| num(x)).filter(|q| *q != 0.0)) {
                (Some(sym), Some(qty)) => { let paid = w.get(2).and_then(|x| num(x)); if let Some(f) = mine(&mut a.set) { put(f, Held { sym, qty, paid, hand: None }); } }
                (None, _) => told = text("No instrument and no company of the list has this name."),
                _ => told = text("Write symbol, number and price: PORTFOLIO ADD ES 2 6900. Less than nought is sold: -2."),
            },
            "REMOVE" => if let (Some(s), Some(f)) = (what, mine(&mut a.set)) { f.held.retain(|h| h.sym != s && w.first() != Some(&h.sym)); },
            "PRICE" => if let (Some(s), Some(f)) = (what, mine(&mut a.set)) { let p = w.get(1).and_then(|x| num(x)).filter(|p| *p > 0.0); if let Some(h) = f.held.iter_mut().find(|h| h.sym == s) { h.hand = p; } },
            "PASTE" => { let (v, bad) = lines(&af_ui::sys::clip_get(a.main), &|s| named(a, s)); told = format!("{} lines were taken over, {bad} were not understood. A line is symbol, number and price.", v.len()); if let Some(f) = mine(&mut a.set) { for h in v { put(f, h); } } }
            "DELETE" => { a.set.folios.retain(|f| w.first() != Some(&f.name)); if w.first() == Some(&a.set.folio) { a.set.folio.clear(); } }
            "USE" | "NEW" => { a.set.folio = w.first().cloned().unwrap_or_default(); mine(&mut a.set); }
            ACCOUNT => a.set.folio = text(ACCOUNT),
            _ => told = text("Known words: ADD, REMOVE, PRICE, PASTE, USE, DELETE, ACCOUNT."),
        }
        a.save_settings();
    }
    let o = own(a, r.first, false);
    let mut v = View::say(&title(a, "Portfolio"), if told.is_empty() { text("PORTFOLIO ADD ES 2 6900 puts in or changes, REMOVE ES takes out, PRICE AAPL 250 sets the price of a stock by hand, PASTE takes lines from the clipboard, USE NAME opens another one, ACCOUNT the simulated account. Amounts are in the currency of each contract.") } else { told }).cols(&[("Symbol", 130), ("Description", 230), (">Number", 75), (">Paid", 90), (">Last", 105), (">Change %", 80), (">Today", 95), (">Profit", 105), (">Worth", 125)]);
    live(a, &mut v, &o);
    let (mut all, mut day, mut whole) = (0.0, 0.0, 0.0);
    for x in &o {
        let (_, f, desc) = facts(a, &x.h.sym);
        let desc = if desc.is_empty() { crate::firms::name(&x.h.sym) } else { desc };
        let profit = x.px.zip(x.h.paid).map(|(p, q)| (p - q) * x.h.qty * x.point);
        let today = x.day.filter(|_| x.h.hand.is_none()).map(|d| d.0 * x.h.qty * x.point);
        all += profit.unwrap_or(0.0);
        day += today.unwrap_or(0.0);
        whole += x.worth().unwrap_or(0.0).abs();
        let m = |x: Option<f64>| x.map_or(String::new(), |x| signed(x, 0));
        v.rows.push(Line::new(vec![x.h.sym.clone(), desc, big(x.h.qty), x.h.paid.map_or(String::new(), |p| show(p, f)), x.px.map_or(text("-"), |p| show(p, f) + if x.h.hand.is_some() { " typed" } else { "" }), x.day.map_or(String::new(), |d| signed(d.1, 2)), m(today), m(profit), x.worth().map_or(String::new(), |w| format!("{w:.0}"))]).sign(5, x.day.map_or(0.0, |d| d.1)).sign(6, today.unwrap_or(0.0)).sign(7, profit.unwrap_or(0.0)).go(go(a, &x.h.sym)));
    }
    if o.is_empty() { v.rows.push(Line::wide(NONE)); } else { v.big = signed(all, 0); v.sub = format!("profit, {} today; {whole:.0} is moved by it", signed(day, 0)); }
    v.rows.push(Line::head("Pages"));
    for (c, t) in [("PERFORMANCE", "What it would have earned in the past"), ("EXPOSURE", "Where the risk is"), ("SCENARIO", "What happens when markets move"), ("MIX", "Mixes with less swing"), ("HOLDINGNEWS", "News of what is held")] { v.rows.push(Line::new(vec![c.into(), t.into()]).go(c)); }
    v.rows.push(Line::head("Portfolios"));
    let mut names: Vec<String> = a.set.folios.iter().map(|f| f.name.clone()).collect();
    names.push(text(ACCOUNT));
    v.rows.extend(names.into_iter().map(|n| { let c = if n == ACCOUNT { text("PORTFOLIO ACCOUNT") } else { format!("PORTFOLIO USE {n}") }; Line::new(vec![n]).go(c) }));
    v
}
fn lines(t: &str, named: &dyn Fn(&str) -> Option<String>) -> (Vec<Held>, usize) {
    let (mut v, mut bad) = (vec![], 0);
    for l in t.lines().filter(|l| !l.trim().is_empty()).take(500) {
        let c: Vec<&str> = if l.contains('\t') { l.split('\t').collect() } else if l.contains(';') { l.split(';').collect() } else if l.split(',').count() >= 3 { l.split(',').collect() } else { l.split_whitespace().collect() };
        let c: Vec<&str> = c.iter().map(|x| x.trim().trim_matches('"')).collect();
        match c.first().and_then(|s| named(&s.to_uppercase())).zip(c.get(1).and_then(|x| num(x)).filter(|q| *q != 0.0)) { Some((sym, qty)) => v.push(Held { sym, qty, paid: c.get(2).and_then(|x| num(x)), hand: None }), None => bad += 1 }
    }
    (v, bad)
}

fn grid(v: &[&[(i64, f64)]], most: usize) -> (Vec<i64>, Vec<Vec<f64>>) {
    let maps: Vec<BTreeMap<i64, f64>> = v.iter().map(|s| s.iter().filter(|p| p.1 > 0.0).copied().collect()).collect();
    let Some(one) = maps.first() else { return (vec![], vec![]) };
    let days: Vec<i64> = one.keys().filter(|d| maps.iter().all(|m| m.contains_key(d))).copied().collect();
    let days = days[days.len().saturating_sub(most + 1)..].to_vec();
    let v = maps.iter().map(|m| days.windows(2).map(|w| m[&w[1]] / m[&w[0]] - 1.0).collect()).collect();
    (days.get(1..).unwrap_or(&[]).to_vec(), v)
}
fn mean(v: &[f64]) -> f64 { v.iter().sum::<f64>() / v.len().max(1) as f64 }
fn cov(a: &[f64], b: &[f64]) -> f64 { let (x, y) = (mean(a), mean(b)); a.iter().zip(b).map(|(p, q)| (p - x) * (q - y)).sum::<f64>() / (a.len().max(2) - 1) as f64 }
fn beta(a: &[f64], b: &[f64]) -> Option<f64> { let v = cov(b, b); (a.len() >= 20 && v > 0.0).then(|| cov(a, b) / v) }
fn at_risk(v: &[f64], p: f64) -> f64 { let mut v = v.to_vec(); v.sort_by(f64::total_cmp); v.get(((v.len() as f64 * (1.0 - p)) as usize).min(v.len().saturating_sub(1))).map_or(0.0, |x| -x.min(0.0)) }
fn deepest(v: &[f64]) -> f64 { let (mut s, mut top, mut d) = (0.0f64, 0.0f64, 0.0f64); for x in v { s += x; top = top.max(s); d = d.max(top - s); } d }
struct Past { o: Vec<Own>, days: Vec<i64>, r: Vec<Vec<f64>>, sum: Vec<f64>, left: Vec<String> }
fn history(a: &mut App, r: &Req, most: usize) -> Past {
    let (o, out): (Vec<Own>, Vec<Own>) = own(a, r.first, true).into_iter().partition(|x| x.past.len() >= 60 && x.px.is_some());
    let (days, g) = grid(&o.iter().map(|x| x.past.as_slice()).collect::<Vec<_>>(), most);
    let sum = (0..days.len()).map(|k| o.iter().zip(&g).map(|(x, r)| x.worth().unwrap_or(0.0) * r[k]).sum()).collect();
    Past { o, days, r: g, sum, left: out.into_iter().map(|x| x.h.sym).collect() }
}
impl Past {
    fn note(&self) -> String { let l = if self.left.is_empty() { String::new() } else { format!("With less than 60 days of a past, so not in it: {}. ", self.left.join(", ")) }; format!("{l}Daily changes of the front contracts, on days all of them have, with what is held now. Where contracts change their difference is in it. {NO_ADVICE}") }
    fn empty(&self, a: &App, t: &str) -> Option<View> {
        if self.days.len() >= 20 { return None; }
        let busy = self.o.iter().any(|x| a.data.fetches(|s| s == x.h.sym)) || self.left.iter().any(|x| a.data.fetches(|s| s == x));
        Some(View::say(&title(a, t), if self.o.is_empty() && self.left.is_empty() { text(NONE) } else if busy { text("Reading the past...") } else { format!("There are not enough daily prices: connect with F11. {}", self.note()) }).again(true))
    }
}
pub fn performance(a: &mut App, r: &Req) -> View {
    let most = r.args.iter().find_map(|x| x.parse::<usize>().ok()).unwrap_or(250).clamp(20, 2000);
    let p = history(a, r, most);
    if let Some(v) = p.empty(a, "Performance") { return v; }
    let mut v = View::say(&title(a, "Performance"), format!("PERFORMANCE 500 looks back 500 days. {}", p.note())).cols(&[("", 230), (">Result", 110), (">Of Worth", 90)]);
    let whole: f64 = p.o.iter().filter_map(Own::worth).map(f64::abs).sum();
    let n = p.sum.len();
    let line = |t: &str, x: f64| Line::new(vec![t.into(), signed(x, 0), if whole > 0.0 { format!("{}%", signed(x / whole * 100.0, 2)) } else { String::new() }]).sign(1, x);
    for (k, t) in [(1, "Last day"), (5, "5 days"), (20, "20 days"), (60, "60 days"), (120, "120 days"), (250, "250 days")] { if n >= k { v.rows.push(line(t, p.sum[n - k..].iter().sum())); } }
    v.rows.push(Line::head(&format!("All {n} days since {}", day_text(p.days[0]))));
    let (all, sd) = (p.sum.iter().sum::<f64>(), cov(&p.sum, &p.sum).sqrt());
    v.rows.push(line("Together", all));
    v.rows.push(line("Usual swing of a day", sd));
    v.rows.push(line("Deepest fall", -deepest(&p.sum)));
    for (t, k) in [("Best day", p.sum.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))), ("Worst day", p.sum.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)))] { if let Some((k, x)) = k { v.rows.push(line(&format!("{t}, {}", day_text(p.days[k])), *x)); } }
    v.rows.push(Line::new(vec![text("Days with a gain"), format!("{:.0}%", p.sum.iter().filter(|x| **x > 0.0).count() as f64 * 100.0 / n as f64)]));
    if sd > 0.0 { v.rows.push(Line::new(vec![text("Result by swing, a year"), format!("{:.2}", mean(&p.sum) / sd * 252f64.sqrt())])); }
    v.rows.push(Line::head("By holding"));
    for (x, r) in p.o.iter().zip(&p.r) { v.rows.push(line(&x.h.sym, x.worth().unwrap_or(0.0) * r.iter().sum::<f64>()).go(go(a, &x.h.sym))); }
    let mut s = 0.0;
    v.graph = Some(Graph { names: vec![text("Result with what is held now")], lines: vec![p.days.iter().zip(&p.sum).map(|(d, x)| { s += x; (*d as f64, s) }).collect()], ..Default::default() });
    v.big = signed(all, 0);
    v.sub = format!("in {n} days");
    live(a, &mut v, &p.o);
    v
}
pub fn exposure(a: &mut App, r: &Req) -> View {
    let p = history(a, r, 250);
    if let Some(v) = p.empty(a, "Exposure") { return v; }
    let es = a.symbol_named("ES");
    let market = past(a, &es, r.first);
    let mut v = View::say(&title(a, "Exposure"), format!("Of the risk: how much of the swing of all together comes from it; less than nought means it makes the whole quieter. Beta: how far it moves in percent when the S&P 500 moves by 1. {}", p.note())).cols(&[("Symbol", 230), (">Worth", 130), (">Of All", 80), (">Swing a Day", 110), (">Of the Risk", 95), (">Beta", 70), (">With the Rest", 110)]);
    let whole: f64 = p.o.iter().filter_map(Own::worth).map(f64::abs).sum();
    let var = cov(&p.sum, &p.sum);
    let mut groups: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for (x, r) in p.o.iter().zip(&p.r) {
        let w = x.worth().unwrap_or(0.0);
        let own: Vec<f64> = r.iter().map(|r| r * w).collect();
        let rest: Vec<(f64, f64)> = own.iter().zip(&p.sum).map(|(x, s)| (*x, s - x)).collect();
        let part = if var > 0.0 { cov(&own, &p.sum) / var * 100.0 } else { 0.0 };
        let b = { let (_, g) = grid(&[&x.past, &market], 250); beta(&g[0], &g[1]) };
        let g = groups.entry(futures::MARKETS.get(crate::atlas::market(&x.h.sym)).map_or("Other", |m| m.0)).or_default();
        *g = (g.0 + w, g.1 + part);
        let c = if p.o.len() > 1 { correlation(&rest) } else { None };
        v.rows.push(Line::new(vec![x.h.sym.clone(), format!("{w:.0}"), format!("{:.1}%", w.abs() / whole * 100.0), format!("{:.0}", cov(&own, &own).sqrt()), format!("{part:.1}%"), b.map_or(String::new(), |b| format!("{b:.2}")), c.map_or(String::new(), |c| format!("{c:.2}"))]).go(go(a, &x.h.sym)));
    }
    v.rows.push(Line::head("By market"));
    v.rows.extend(groups.iter().map(|(n, g)| Line::new(vec![(*n).into(), format!("{:.0}", g.0), String::new(), String::new(), format!("{:.1}%", g.1)])));
    v.rows.push(Line::head("Loss of a day"));
    let row = |t: &str, x: f64| Line::new(vec![t.into(), format!("{x:.0}"), format!("{:.2}%", x / whole * 100.0)]);
    for (t, x) in [("19 of 20 days less than", at_risk(&p.sum, 0.95)), ("99 of 100 days less than", at_risk(&p.sum, 0.99))] { v.rows.push(row(t, x)); }
    let tail = at_risk(&p.sum, 0.95);
    let bad: Vec<f64> = p.sum.iter().filter(|x| **x <= -tail).map(|x| -x).collect();
    v.rows.push(row("On the days beyond, on average", mean(&bad)));
    v.big = format!("{tail:.0}");
    v.sub = text("a loss of a day that was exceeded on 1 of 20 days");
    live(a, &mut v, &p.o);
    v.every = 5;
    v
}
fn best(n: usize, f: &dyn Fn(&[f64]) -> f64) -> Vec<f64> {
    let mut w = vec![1.0 / n as f64; n];
    let (mut top, mut step) = (f(&w), 0.25);
    while step > 0.0005 {
        let mut moved = false;
        for i in 0..n { for j in 0..n { if i != j && w[i] >= step { w[i] -= step; w[j] += step; let x = f(&w); if x > top + 1e-15 { top = x; moved = true; } else { w[i] += step; w[j] -= step; } } } }
        if !moved { step /= 2.0; }
    }
    w
}
pub fn mix(a: &mut App, r: &Req) -> View {
    let p = history(a, r, 250);
    if let Some(v) = p.empty(a, "Mix") { return v; }
    if p.o.len() < 2 || p.o.len() > 40 { return View::say(&title(a, "Mix"), "A mix needs from two to forty holdings with a past."); }
    let worth: Vec<f64> = p.o.iter().map(|x| x.worth().unwrap_or(0.0)).collect();
    let whole: f64 = worth.iter().map(|w| w.abs()).sum();
    let g: Vec<Vec<f64>> = p.r.iter().zip(&worth).map(|(r, w)| r.iter().map(|x| x * w.signum()).collect()).collect();
    let n = g.len();
    let c: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| cov(&g[i], &g[j])).collect()).collect();
    let m: Vec<f64> = g.iter().map(|r| mean(r)).collect();
    let var = |w: &[f64]| (0..n).map(|i| (0..n).map(|j| w[i] * w[j] * c[i][j]).sum::<f64>()).sum::<f64>().max(1e-18);
    let earn = |w: &[f64]| w.iter().zip(&m).map(|(w, m)| w * m).sum::<f64>();
    let quiet = best(n, &|w| -var(w).sqrt());
    let even = { let all = |w: &[f64]| { let v = var(w); -(0..n).map(|i| { let part = w[i] * (0..n).map(|j| w[j] * c[i][j]).sum::<f64>() / v; (part - 1.0 / n as f64).powi(2) }).sum::<f64>() }; best(n, &all) };
    let past = best(n, &|w| earn(w) / var(w).sqrt());
    let now_: Vec<f64> = worth.iter().map(|w| w.abs() / whole).collect();
    let mut v = View::say(&title(a, "Mix"), format!("The same amount shared out in another way: with the least swing, with the same risk in every part, and as it would have been best in the past. The best of the past is seldom that of the future. {}", p.note())).cols(&[("Symbol", 130), (">Now", 80), (">Least Swing", 100), (">Same Risk", 100), (">Best Past", 100), (">Number Now", 105), (">Least Swing", 100), (">Same Risk", 100)]);
    let count = |k: usize, w: f64| { let x = &p.o[k]; format!("{:.2}", w * whole / (x.px.unwrap_or(1.0) * x.point) * worth[k].signum()) };
    for k in 0..n { let s = |w: &[f64]| format!("{:.1}%", w[k] * 100.0); v.rows.push(Line::new(vec![p.o[k].h.sym.clone(), s(&now_), s(&quiet), s(&even), s(&past), big(p.o[k].h.qty), count(k, quiet[k]), count(k, even[k])]).go(go(a, &p.o[k].h.sym))); }
    v.rows.push(Line::head("A year, out of the past"));
    let all = [&now_, &quiet, &even, &past];
    v.rows.push(Line::new(std::iter::once(text("Swing")).chain(all.iter().map(|w| format!("{:.1}%", (var(w) * 252.0).sqrt() * 100.0))).collect()));
    v.rows.push(Line::new(std::iter::once(text("Result")).chain(all.iter().map(|w| format!("{:.1}%", earn(w) * 25200.0))).collect()));
    live(a, &mut v, &p.o);
    v.every = 30;
    v
}
fn scenario_move(beta: f64, sp: f64, own: Option<f64>) -> f64 { own.unwrap_or(beta * sp).max(-100.0) }
fn shocks(w: &[String]) -> Vec<(String, f64)> { w.chunks(2).filter_map(|c| Some((c[0].clone(), num(c.get(1)?.trim_end_matches('%'))?.clamp(-100.0, 1000.0)))).collect() }
pub fn scenario(a: &mut App, r: &Req) -> View {
    let all = own(a, r.first, true);
    let t = title(a, "Scenario");
    if all.is_empty() { return View::say(&t, NONE); }
    let named: Vec<(String, f64)> = shocks(&r.args).into_iter().filter_map(|(s, x)| Some((self::named(a, &s)?, x))).collect();
    let lead = named.first().map_or_else(|| a.symbol_named("ES"), |n| n.0.clone());
    let line = past(a, &lead, r.first);
    let es = futures::parse(&lead).is_some_and(|c| matches!(c.root, "ES" | "MES"));
    let kin = |a: &App, s: &str| es && (!a.is_symbol(s) || crate::atlas::market(s) == 0);
    let guess: Vec<f64> = all.iter().map(|x| kin(a, &x.h.sym) as u8 as f64).collect();
    let move_of = |(x, guess): (&Own, &f64)| -> (f64, bool) { if x.h.sym == lead { return (1.0, true); } let (_, g) = grid(&[&x.past, &line], 250); beta(&g[0], &g[1]).map_or((*guess, false), |b| (b, true)) };
    let b: Vec<(f64, bool)> = all.iter().zip(&guess).map(move_of).collect();
    let sure = |k: usize| if b[k].1 { "" } else { ", assumed: no past" };
    let mut v = View::say(&t, "");
    live(a, &mut v, &all);
    v.every = 5;
    if !named.is_empty() {
        v = v.cols(&[("Symbol", 130), (">Worth", 130), (">Moves by", 90), (">Result", 120), ("Why", 300)]);
        v.note = format!("What is named moves as typed, everything else by its beta to the first one: SCENARIO CL 20 ES -5. {NO_ADVICE}");
        let mut sum = 0.0;
        for (k, x) in all.iter().enumerate() {
            let own = named.iter().find(|n| n.0 == x.h.sym);
            let m = own.map_or(b[k].0 * named[0].1, |n| n.1).max(-100.0);
            let w = x.worth().unwrap_or(0.0);
            sum += w * m / 100.0;
            v.rows.push(Line::new(vec![x.h.sym.clone(), format!("{w:.0}"), format!("{}%", signed(m, 1)), signed(w * m / 100.0, 0), if own.is_some() { text("as typed") } else { format!("beta {:.2} to {lead}{}", b[k].0, sure(k)) }]).sign(3, w * m).go(go(a, &x.h.sym)));
        }
        v.big = signed(sum, 0);
        v.sub = named.iter().map(|n| format!("{} {}%", n.0, signed(n.1, 1))).collect::<Vec<_>>().join(", ");
        return v;
    }
    v = v.cols(&[("When", 260), (">Result", 130), (">Of Worth", 100)]);
    v.note = format!("SCENARIO CL 20 ES -5 works out moves of your own. Everything moves by its beta to the S&P 500; {} The days are what happened, with what is held now. {NO_ADVICE}", if b.iter().any(|x| !x.1) { "without a past stocks are taken to move like it, other things not at all." } else { "in a real fall more things move together than that." });
    let whole: f64 = all.iter().filter_map(Own::worth).map(f64::abs).sum();
    let row = |t: String, x: f64| Line::new(vec![t, signed(x, 0), if whole > 0.0 { format!("{}%", signed(x / whole * 100.0, 2)) } else { String::new() }]).sign(1, x);
    let of = |m: f64| all.iter().zip(&b).map(|(x, b)| x.worth().unwrap_or(0.0) * (b.0 * m / 100.0).max(-1.0)).sum::<f64>();
    let regimes: [(&str, &[(&str, f64)]); 3] = [
        ("Risk-off", &[("ES", -5.0), ("NQ", -6.0), ("CL", -8.0), ("GC", 3.0), ("ZN", 1.5), ("6E", -2.0)]),
        ("Base case", &[("ES", 1.0), ("CL", 1.0), ("GC", 0.5)]),
        ("Risk-on", &[("ES", 5.0), ("NQ", 6.0), ("CL", 6.0), ("GC", -2.0), ("ZN", -1.0)]),
    ];
    let regime = |sh: &[(&str, f64)]| -> f64 {
        let sp = sh.iter().find(|x| x.0 == "ES").map_or(0.0, |x| x.1);
        all.iter().zip(&b).map(|(x, bt)| { let own = sh.iter().find_map(|(w, m)| (self::named(a, w).as_deref() == Some(x.h.sym.as_str())).then_some(*m)); x.worth().unwrap_or(0.0) * scenario_move(bt.0, sp, own) / 100.0 }).sum()
    };
    v.rows.push(Line::head("Three scenarios"));
    for (n, sh) in regimes {
        let args = sh.iter().flat_map(|(w, m)| [w.to_string(), format!("{m}")]).collect::<Vec<_>>().join(" ");
        let how = sh.iter().map(|(w, m)| format!("{w} {}%", signed(*m, 0))).collect::<Vec<_>>().join(", ");
        v.rows.push(row(format!("{n}: {how}"), regime(sh)).go(format!("SCENARIO {args}")));
    }
    let steps = [-20.0, -10.0, -5.0, -2.0, 2.0, 5.0, 10.0, 20.0];
    v.rows.push(Line::head("When the S&P 500 moves by"));
    v.rows.extend(steps.map(|m| row(format!("{}%", signed(m, 0)), of(m)).go(format!("SCENARIO ES {m}"))));
    let p = history(a, &Req { sym: String::new(), args: vec![], first: false }, 2000);
    if p.sum.len() >= 20 {
        for (n, t) in [(1, "Worst days"), (5, "Worst five days in a row")] {
            v.rows.push(Line::head(&format!("{t} since {}", day_text(p.days[0]))));
            let mut w: Vec<(f64, usize)> = p.sum.windows(n).enumerate().map(|(k, w)| (w.iter().sum(), k)).collect();
            w.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut kept: Vec<(f64, usize)> = vec![];
            for x in w { if kept.len() < 4 && kept.iter().all(|k| k.1.abs_diff(x.1) >= n) { kept.push(x); } }
            v.rows.extend(kept.into_iter().map(|(x, k)| row(if n == 1 { day_text(p.days[k]) } else { format!("{} to {}", day_text(p.days[k]), day_text(p.days[k + n - 1])) }, x)));
        }
    }
    v.graph = Some(Graph { names: vec![text("Result by the move of the S&P 500 in percent")], lines: vec![steps.iter().map(|m| (*m, of(*m))).collect()], marks: steps.iter().map(|m| (*m, format!("{m}"))).collect(), dots: true, ..Default::default() });
    v
}

fn topic(sym: &str) -> Option<&'static str> {
    let root = futures::parse(sym).map_or(sym.split('-').next().unwrap_or(sym), |c| c.root);
    Some(match root {
        "CL" | "MCL" | "QM" | "BZ" | "BB" => "crude oil", "NG" | "MNG" | "QG" | "TTF" => "natural gas", "RB" => "gasoline price", "HO" => "heating oil",
        "GC" | "MGC" | "QO" | "1OZ" => "gold price", "SI" | "SIL" | "QI" => "silver price", "HG" | "MHG" => "copper price", "PL" => "platinum", "PA" => "palladium",
        "ZC" | "MZC" | "XC" => "corn futures", "ZW" | "MZW" | "XW" | "KE" => "wheat futures", "ZS" | "MZS" | "XK" | "ZL" | "ZM" => "soybean futures", "LE" | "GF" => "cattle futures", "HE" => "hog futures",
        "6E" | "M6E" | "E7" => "euro dollar", "6J" | "J7" | "MJY" => "japanese yen", "6B" | "M6B" => "british pound", "6A" | "M6A" => "australian dollar", "6C" | "MCD" => "canadian dollar", "6S" | "MSF" => "swiss franc", "6N" => "new zealand dollar", "6M" => "mexican peso",
        _ => return match futures::MARKETS.get(crate::atlas::market(sym)).map(|m| m.0) { Some("Stock Indexes" | "Sectors") => Some("stock market"), Some("Interest Rates") => Some("treasury yields"), Some("Crypto") => Some(if root.contains("ETH") || root == "MET" { "ethereum" } else { "bitcoin" }), _ => None },
    })
}
pub fn news(a: &mut App, _: &Req) -> View {
    let h = held(a);
    let t = title(a, "News of What Is Held");
    if h.is_empty() { return View::say(&t, NONE); }
    let mut topics: Vec<&str> = h.iter().filter_map(|x| topic(&x.sym)).collect();
    topics.sort();
    topics.dedup();
    let mut v = View::say(&t, "").cols(&[("Time", 135), ("Title", 520), ("From", 150), ("About", 130)]);
    let mut docs: Vec<web::Doc> = vec![];
    let mut rows: Vec<(i64, Line)> = vec![];
    if !topics.is_empty() {
        let q: Vec<String> = topics.iter().take(7).map(|t| format!("%22{}%22", t.replace(' ', "%20"))).collect();
        let q = if q.len() > 1 { format!("({})", q.join("%20OR%20")) } else { q[0].clone() };
        let (d, list) = crate::bonds::papers(&topics.join("-").replace(' ', "_"), &q);
        docs.push(d);
        for (ts, title, link, from, _) in list { let l = title.to_lowercase(); let about = topics.iter().find(|t| l.contains(t.split(' ').next().unwrap_or(t))).copied().unwrap_or(""); rows.push((ts, Line::new(vec![crate::news::clock(ts, a.set.zone, now()), title, from, about.into()]).go(link))); }
    }
    for x in h.iter().filter(|x| !a.is_symbol(&x.sym)).take(12) { let (d, list) = crate::firms::told(&x.sym); docs.push(d); rows.extend(list.into_iter().map(|(ts, about, link)| (ts, Line::new(vec![crate::news::clock(ts, a.set.zone, now()), about, text("SEC"), x.sym.clone()]).go(link)))); }
    rows.sort_by_key(|r| -r.0);
    v.rows = rows.into_iter().map(|r| r.1).collect();
    let docs: Vec<&web::Doc> = docs.iter().collect();
    v.note = web::credit(&docs, "Sources: The GDELT Project, www.gdeltproject.org, for futures; filings at the SEC for stocks. Only the names of what is held are asked for, not how much.");
    waits(&mut v, &docs, 300);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_scenario_prefers_a_named_move_and_caps_the_loss() {
        assert_eq!((scenario_move(2.0, -5.0, None), scenario_move(0.5, -5.0, Some(-80.0)), scenario_move(1.0, -200.0, None)), (-10.0, -80.0, -100.0));
    }
    #[test]
    fn numbers_and_lines_are_read_as_people_write_them() {
        assert_eq!(["6900.25", "6,900.25", "6900,25", "6,900", "x"].map(num), [Some(6900.25), Some(6900.25), Some(6900.25), Some(6900.0), None]);
        let (v, bad) = lines("Symbol\tQty\tPrice\nes\t2\t6900\nAAPL;-10;250,5\ngc 1\n\n", &|s| (s != "SYMBOL").then(|| s.to_string()));
        assert_eq!((v.iter().map(|h| (h.sym.as_str(), h.qty, h.paid)).collect::<Vec<_>>(), bad), (vec![("ES", 2.0, Some(6900.0)), ("AAPL", -10.0, Some(250.5)), ("GC", 1.0, None)], 1));
    }
    #[test]
    fn a_holding_typed_twice_stands_once() {
        let mut f = Folio::default();
        for q in [1.0, 2.0] { put(&mut f, Held { sym: "ES".into(), qty: q, ..Default::default() }); }
        assert_eq!((f.held.len(), f.held[0].qty), (1, 2.0));
    }
    #[test]
    fn days_are_those_all_have() {
        let (d, g) = grid(&[&[(1, 100.0), (2, 110.0), (3, 99.0)], &[(1, 10.0), (3, 11.0)]], 10);
        assert_eq!((d, g[0][0], (g[1][0] * 1e9).round()), (vec![3], 99.0 / 100.0 - 1.0, 1e8));
    }
    #[test]
    fn risk_of_a_row_of_days() {
        let v: Vec<f64> = (1..=100).map(|x| if x <= 5 { -(x as f64) * 10.0 } else { 1.0 }).collect();
        assert_eq!((at_risk(&v, 0.99), at_risk(&v, 0.95), deepest(&[5.0, -3.0, -4.0, 10.0, -2.0])), (40.0, 0.0, 7.0));
        let x: Vec<f64> = (0..30).map(|k| (k as f64).sin()).collect();
        assert!((beta(&x.iter().map(|v| v * 1.5 + 2.0).collect::<Vec<_>>(), &x).unwrap() - 1.5).abs() < 1e-9);
    }
    #[test]
    fn the_quietest_mix_of_two() {
        let w = best(2, &|w| -(w[0] * w[0] + 4.0 * w[1] * w[1]));
        assert!((w[0] - 0.8).abs() < 0.002 && (w[0] + w[1] - 1.0).abs() < 1e-9);
        assert_eq!(shocks(&["ES".into(), "-10%".into(), "CL".into()]), vec![("ES".to_string(), -10.0)]);
    }
}
