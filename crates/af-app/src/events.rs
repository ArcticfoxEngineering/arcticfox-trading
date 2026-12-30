use crate::chart::Chart;
use crate::model::show;
use crate::{multi, App};
use af_core::*;
use std::collections::{HashMap, VecDeque};

pub const KINDS: [&str; 8] = ["Value Area And POC", "Imbalance And Delta", "Large Trades And Orders", "VWAP And Averages", "New Highs And Lows", "News Releases", "My Orders", "My Alerts"];
const MOST: usize = 600;
const EACH: usize = 60;
const SEC: i64 = 1_000_000_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub id: u64,
    pub ts: Nanos,
    pub chart: u32,
    pub kind: usize,
    pub text: String,
    pub px: i64,
    pub weight: u8,
}

#[derive(Default)]
struct Walk {
    next: usize,
    at: Nanos,
    day: i32,
    from: i64,
    vol: Vec<f64>,
    pv: f64,
    v: f64,
    hi: i64,
    lo: i64,
    cvd: i64,
    cvd_hi: i64,
    cvd_lo: i64,
    bars: usize,
    hi_at: usize,
    lo_at: usize,
    ema: f64,
    mean_vol: f64,
    mean_delta: f64,
    said: [usize; 8],
}
fn area(from: i64, v: &[f64]) -> Option<(i64, i64, i64)> {
    let all: f64 = v.iter().sum();
    let (p, _) = v.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).filter(|x| *x.1 > 0.0)?;
    let (mut lo, mut hi, mut sum) = (p, p, v[p]);
    while sum < all * 0.7 {
        let (a, b) = (if lo > 0 { v[lo - 1] } else { -1.0 }, v.get(hi + 1).copied().unwrap_or(-1.0));
        if a < 0.0 && b < 0.0 { break; }
        if b >= a { hi += 1; sum += b; } else { lo -= 1; sum += a; }
    }
    Some((from + p as i64, from + lo as i64, from + hi as i64))
}
impl Walk {
    fn add(&mut self, b: &Bar, lv: Option<&Vec<af_chart::Lvl>>) {
        let (n, wide) = (self.vol.len() as i64, (b.h - b.l) as usize + 1);
        if wide > 100_000 { return; }
        if n == 0 { self.from = b.l; }
        if b.l < self.from { let k = (self.from - b.l) as usize; self.vol.splice(0..0, std::iter::repeat_n(0.0, k)); self.from = b.l; }
        let need = (b.h - self.from) as usize + 1;
        if need > self.vol.len() { self.vol.resize(need, 0.0); }
        match lv.filter(|v| !v.is_empty()) {
            Some(v) => for l in v { let k = l.px as i64 - self.from; if let Some(x) = usize::try_from(k).ok().and_then(|k| self.vol.get_mut(k)) { *x += l.vol() as f64; } }
            None => for p in b.l..=b.h { self.vol[(p - self.from) as usize] += b.vol as f64 / wide as f64; }
        }
    }
    fn step(&mut self, c: &Chart, i: usize, tell: &mut dyn FnMut(usize, String, i64, u8)) {
        let (b, daily) = (&c.s.bars[i], c.s.period.is_daily());
        let day = if daily { 0 } else { c.s.day.get(i).copied().unwrap_or(0) };
        if day != self.day || self.bars == 0 { *self = Walk { next: self.next, day, hi: i64::MIN, lo: i64::MAX, ema: self.ema, mean_vol: self.mean_vol, mean_delta: self.mean_delta, ..Default::default() }; }
        let before = i.checked_sub(1).map(|k| &c.s.bars[k]).filter(|_| self.bars > 0);
        let mut say = |w: &mut Walk, k: usize, rest: usize, t: String, px: i64, n: u8| if w.said[k] == 0 || w.bars >= w.said[k] + rest { w.said[k] = w.bars.max(1); tell(k, t, px, n); };
        let delta = b.ask_vol as i64 - b.bid_vol as i64;
        self.cvd += delta;
        if let Some(p) = before.filter(|_| self.bars >= 10) {
            if !daily {
                if let Some((poc, val, vah)) = area(self.from, &self.vol) {
                    if p.c > vah && b.c <= vah { say(self, 0, 3, "Fell back below value area high".into(), vah, 5) } else if p.c <= vah && b.c > vah { say(self, 0, 3, "Rose above value area high".into(), vah, 4) }
                    else if p.c < val && b.c >= val { say(self, 0, 3, "Came back above value area low".into(), val, 5) } else if p.c >= val && b.c < val { say(self, 0, 3, "Fell below value area low".into(), val, 4) }
                    else if (b.l..=b.h).contains(&poc) && !(p.l..=p.h).contains(&poc) { say(self, 0, 12, "Back at the point of control".into(), poc, 3) }
                }
                let vwap = self.pv / self.v.max(1.0);
                if (p.c as f64) <= vwap && b.c as f64 > vwap { say(self, 3, 5, "Crossed VWAP upward".into(), vwap.round() as i64, 3) } else if p.c as f64 >= vwap && (b.c as f64) < vwap { say(self, 3, 5, "Crossed VWAP downward".into(), vwap.round() as i64, 3) }
            }
            let e = self.ema;
            if p.c as f64 <= e && b.c as f64 > e && b.o as f64 <= e { say(self, 3, 8, "Closed above the average of 21 bars".into(), e.round() as i64, 2) } else if p.c as f64 >= e && (b.c as f64) < e && b.o as f64 >= e { say(self, 3, 8, "Closed below the average of 21 bars".into(), e.round() as i64, 2) }
            let what = if daily { "chart" } else { "session" };
            if b.h > self.hi {
                if self.bars >= self.hi_at + 5 && self.cvd < self.cvd_hi && !daily { say(self, 1, 5, "Delta divergence at the high".into(), b.h, 4) }
                if self.bars >= 20 { say(self, 4, 12, format!("New {what} high"), b.h, 5) }
            } else if b.l < self.lo {
                if self.bars >= self.lo_at + 5 && self.cvd > self.cvd_lo && !daily { say(self, 1, 5, "Delta divergence at the low".into(), b.l, 4) }
                if self.bars >= 20 { say(self, 4, 12, format!("New {what} low"), b.l, 5) }
            }
            if self.mean_vol > 0.0 { let x = b.vol as f64 / self.mean_vol; if x >= 2.5 { say(self, 2, 3, format!("Bar with volume {x:.1} times average"), b.c, if x >= 4.0 { 4 } else { 3 }) } }
            if self.mean_delta > 0.0 { let x = delta.abs() as f64 / self.mean_delta; if x >= 3.0 && delta.unsigned_abs() * 4 >= b.vol { say(self, 1, 3, format!("Strong {}, delta {delta:+}", if delta > 0 { "buying" } else { "selling" }), b.c, 3) } }
            if let Some(v) = c.s.vap.get(i) { if let Some((buy, n, px)) = stack(v, c.s.vap_step.max(1)) { say(self, 1, 2, format!("{} imbalance, {n} levels in a row", if buy { "Buy" } else { "Sell" }), px, 3) } }
        }
        if b.h > self.hi { (self.hi, self.hi_at, self.cvd_hi) = (b.h, self.bars, self.cvd); }
        if b.l < self.lo { (self.lo, self.lo_at, self.cvd_lo) = (b.l, self.bars, self.cvd); }
        if !daily { self.add(b, c.s.vap.get(i)); }
        self.pv += (b.h + b.l + b.c) as f64 / 3.0 * b.vol as f64;
        self.v += b.vol as f64;
        self.ema = if self.ema == 0.0 { b.c as f64 } else { self.ema + (b.c as f64 - self.ema) * 2.0 / 22.0 };
        let near = |m: f64, x: f64| if m == 0.0 { x } else { m + (x - m) / 20.0 };
        (self.mean_vol, self.mean_delta) = (near(self.mean_vol, b.vol as f64), near(self.mean_delta, delta.abs() as f64));
        self.bars += 1;
    }
}
fn stack(v: &[af_chart::Lvl], step: i64) -> Option<(bool, usize, i64)> {
    let mut best: Option<(bool, usize, i64)> = None;
    for buy in [true, false] {
        let mut run = 0;
        for w in v.windows(2) {
            let (a, b, px) = if buy { (w[1].ask, w[0].bid, w[1].px) } else { (w[0].bid, w[1].ask, w[0].px) };
            run = if (w[1].px - w[0].px) as i64 <= step && a >= 10 && a >= b.max(1) * 3 { run + 1 } else { 0 };
            if run >= 3 && best.is_none_or(|b| run > b.1) { best = Some((buy, run, px as i64)); }
        }
    }
    best
}

#[derive(Default)]
pub struct Events {
    walks: HashMap<u32, Walk>,
    pub v: VecDeque<Event>,
    id: u64,
    trades: HashMap<String, Nanos>,
    book: HashMap<(String, i64), Nanos>,
    fills: Option<usize>,
    releases: Vec<(Nanos, String, bool)>,
    pub alerts: Vec<(String, String)>,
}
impl Events {
    fn put(&mut self, e: Event) {
        self.id += 1;
        let at = self.v.partition_point(|x| x.ts <= e.ts);
        let chart = e.chart;
        self.v.insert(at, Event { id: self.id, ..e });
        if self.v.iter().filter(|x| x.chart == chart).count() > EACH { if let Some(k) = self.v.iter().position(|x| x.chart == chart) { self.v.remove(k); } }
        while self.v.len() > MOST { self.v.pop_front(); }
    }
    pub fn now(&self) -> Nanos { let n = crate::data::now(); self.v.back().map_or(n, |e| if n - e.ts > 12 * 3600 * SEC { e.ts } else { n }) }
}

impl App {
    pub fn watch_events(&mut self) {
        let began = std::time::Instant::now();
        let mut ev = std::mem::take(&mut self.events);
        ev.walks.retain(|k, _| self.charts.contains_key(k));
        if ev.v.iter().any(|e| e.chart != 0 && !self.charts.contains_key(&e.chart)) { ev.v.retain(|e| e.chart == 0 || self.charts.contains_key(&e.chart)); }
        let mut order: Vec<&Chart> = self.charts.values().filter(|c| c.ghost.is_none()).collect();
        order.sort_by_key(|c| c.key);
        let mut seen = std::collections::HashSet::new();
        order.retain(|c| seen.insert((c.set.symbol.clone(), c.set.period().name())));
        let left = |k: u32| order.iter().any(|c| c.key == k);
        if ev.walks.keys().any(|k| !left(*k)) { ev.walks.retain(|k, _| left(*k)); ev.v.retain(|e| e.kind > 4 || left(e.chart)); }
        order.retain(|c| c.loaded);
        let asleep = order.iter().find(|c| c.put_away().is_some() && !ev.walks.contains_key(&c.key)).map(|c| c.key);
        for c in &order {
            if Some(c.key) == asleep { continue; }
            if began.elapsed().as_millis() >= 6 { break; }
            let n = c.s.bars.len();
            let mut w = ev.walks.remove(&c.key).unwrap_or_default();
            if w.next > 0 && c.s.bars.get(w.next - 1).is_none_or(|b| b.ts != w.at) {
                let k = c.s.bars.partition_point(|b| b.ts < w.at);
                if c.s.bars.get(k).is_some_and(|b| b.ts == w.at) { w.next = k + 1; } else if c.put_away().is_some() && n > 0 { (w.next, w.at) = (1, c.s.bars[0].ts); }
            }
            if w.next > n || w.next > 0 && c.s.bars[w.next - 1].ts != w.at {
                w = Walk::default();
                ev.v.retain(|e| e.chart != c.key || e.kind > 4);
            }
            if w.next == 0 && n > 0 { let d = c.s.day.last().copied().unwrap_or(0); w.next = if c.s.period.is_daily() { n.saturating_sub(300) } else { c.s.day.partition_point(|x| *x < d - 1).max(n.saturating_sub(4000)) }; }
            let mut found = vec![];
            while w.next + 1 < n && began.elapsed().as_millis() < 6 {
                let i = w.next;
                let end = c.s.bars[i + 1].ts;
                w.step(c, i, &mut |kind, text, px, weight| found.push(Event { id: 0, ts: end, chart: c.key, kind, text, px, weight }));
                w.next = i + 1;
                w.at = c.s.bars[i].ts;
            }
            ev.walks.insert(c.key, w);
            for e in found { ev.put(e); }
        }
        let first = |sym: &str| order.iter().find(|c| c.set.symbol == sym || multi::home(&c.set.symbol) == sym).map_or(0, |c| c.key);
        for (sym, h) in &self.data.hubs {
            let Some(c) = order.iter().find(|c| c.set.symbol == *sym) else { continue };
            let k = h.tick / c.set.tick;
            if let Some(l) = h.tns.back() {
                let from = ev.trades.insert(sym.clone(), l.ts).unwrap_or(l.ts);
                let mean = h.tns.iter().rev().take(500).map(|t| t.qty as f64).sum::<f64>() / h.tns.len().clamp(1, 500) as f64;
                let big = h.tns.iter().rev().take_while(|t| t.ts > from).max_by_key(|t| t.qty).filter(|t| h.tns.len() >= 100 && t.qty as f64 >= (mean * 25.0).max(10.0)).cloned();
                if let Some(t) = big { ev.put(Event { id: 0, ts: t.ts, chart: c.key, kind: 2, text: format!("Large trade, {} at the {}", t.qty, if t.sell { "bid" } else { "ask" }), px: (t.px as f64 * k).round() as i64, weight: 4 }); }
            }
            let near = || h.bids.iter().rev().take(30).map(|q| (true, q)).chain(h.asks.iter().take(30).map(|q| (false, q)));
            let mean = near().map(|q| *q.1 .1 as f64).sum::<f64>() / near().count().max(1) as f64;
            let t = crate::data::now();
            if near().count() >= 20 { if let Some((buy, (p, q))) = near().max_by_key(|q| q.1 .1).filter(|q| *q.1 .1 as f64 >= (mean * 5.0).max(10.0)) {
                let key = (sym.clone(), *p);
                if ev.book.get(&key).is_none_or(|s| t - s > 600 * SEC) { ev.put(Event { id: 0, ts: t, chart: c.key, kind: 2, text: format!("Large waiting {} order, {q}", if buy { "buy" } else { "sell" }), px: (*p as f64 * k).round() as i64, weight: 4 }); }
                ev.book.insert(key, t);
            } }
        }
        ev.book.retain(|_, s| crate::data::now() - *s < 3600 * SEC);
        let fills = &self.trade.fills;
        let from = ev.fills.replace(fills.len()).unwrap_or(fills.len().saturating_sub(20));
        for f in fills.iter().skip(from) { let chart = first(&f.sym); ev.put(Event { id: 0, ts: f.ts, chart, kind: 6, text: format!("Your {} of {}{} was filled", if f.side == Side::Buy { "buy" } else { "sell" }, f.qty, if chart == 0 { format!(" {}", crate::focus::short(&f.sym)) } else { String::new() }), px: f.px, weight: 4 }); }
        let t = crate::data::now();
        for n in crate::news::week().0.iter().filter(|n| n.impact <= 2 && n.ts < t + 7200 * SEC && n.ts > t - 86_400 * SEC) {
            let out = n.ts <= t;
            if ev.releases.iter().any(|r| r.0 == n.ts && r.1 == n.title && r.2 == out) { continue; }
            ev.releases.push((n.ts, n.title.clone(), out));
            let more = [("forecast", &n.forecast), ("prior", &n.previous)].iter().filter(|x| !x.1.is_empty()).map(|x| format!(", {} {}", x.0, x.1)).collect::<String>();
            ev.put(Event { id: 0, ts: if out { n.ts } else { t }, chart: 0, kind: 5, text: if out { format!("{} {}{more}", n.cur, n.title) } else { format!("{} {} in {} minutes{more}", n.cur, n.title, (n.ts - t) / SEC / 60) }, px: 0, weight: if n.impact == 1 { 5 } else { 3 } });
        }
        for (source, text) in std::mem::take(&mut ev.alerts) {
            let chart = order.iter().find(|c| source.contains(&c.title())).or(order.iter().find(|c| source.contains(&c.set.symbol))).map_or(0, |c| c.key);
            ev.put(Event { id: 0, ts: t, chart, kind: 7, text, px: 0, weight: 5 });
        }
        self.events = ev;
        if let Some(c) = asleep.and_then(|k| self.charts.get_mut(&k)) { c.bars_back(); }
    }
    pub fn event_price(&self, e: &Event) -> String {
        self.charts.get(&e.chart).filter(|_| e.px != 0).map_or(String::new(), |c| show(e.px as f64 * c.set.tick, c.set.format))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_value_area_holds_70_percent_around_the_most_traded_price() {
        assert_eq!(area(100, &[1.0, 2.0, 10.0, 6.0, 1.0]), Some((102, 102, 103)));
        assert_eq!(area(5, &[0.0, 0.0]), None);
        assert_eq!(area(5, &[3.0]), Some((5, 5, 5)));
    }
    #[test]
    fn volume_of_a_bar_without_levels_is_spread_over_its_prices() {
        let mut w = Walk::default();
        let b = |l, h, vol| Bar { l, h, vol, ts: 0, o: l, c: h, bid_vol: 0, ask_vol: 0, trades: 1, near: [0; 2] };
        w.add(&b(10, 11, 4), None);
        w.add(&b(8, 10, 3), None);
        assert_eq!((w.from, w.vol.clone()), (8, vec![1.0, 1.0, 3.0, 2.0]));
        w.add(&b(12, 12, 5), Some(&vec![af_chart::Lvl { px: 12, bid: 2, ask: 3, n: 2 }]));
        assert_eq!(w.vol[4], 5.0);
    }
    #[test]
    fn three_levels_in_a_row_are_an_imbalance() {
        let l = |px, bid, ask| af_chart::Lvl { px, bid, ask, n: 1 };
        assert_eq!(stack(&[l(1, 5, 0), l(2, 5, 20), l(3, 5, 20), l(4, 5, 20)], 1), Some((true, 3, 4)));
        assert_eq!(stack(&[l(1, 5, 0), l(2, 5, 20), l(3, 9, 20), l(4, 5, 20)], 1), None);
    }
    #[test]
    fn events_stand_by_time_and_each_chart_keeps_its_newest() {
        let mut e = Events::default();
        let ev = |ts, chart| Event { id: 0, ts, chart, kind: 0, text: String::new(), px: 0, weight: 1 };
        for t in 0..100 { e.put(ev(t, 1)); }
        e.put(ev(50, 2));
        assert_eq!((e.v.len(), e.v.iter().filter(|x| x.chart == 1).map(|x| x.ts).min()), (EACH + 1, Some(40)));
        assert!(e.v.iter().zip(e.v.iter().skip(1)).all(|(a, b)| a.ts <= b.ts));
    }
}
