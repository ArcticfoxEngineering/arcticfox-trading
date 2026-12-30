use af_core::{Bbo, DepthUpdate, MdEvent, Nanos, Side};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const REACH: f64 = 0.03;

pub struct Book {
    pub sym: String,
    tick: f64,
    unit: f64,
    step: i64,
    lv: [BTreeMap<i64, f64>; 2],
    sum: [HashMap<i64, f64>; 2],
    sent: [HashMap<i64, u32>; 2],
    new: [BTreeSet<i64>; 2],
    best: (i64, u32, i64, u32),
    mid: i64,
}

fn step_for(px: f64, tick: f64) -> i64 {
    let raw = px * 2e-5 / tick;
    if raw <= 1.5 { return 1; }
    let p = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * p).find(|v| *v >= raw * 0.75).unwrap_or(10.0 * p) as i64
}

impl Book {
    pub fn new(sym: &str, tick: f64, unit: f64) -> Book {
        Book { sym: sym.into(), tick, unit, step: 0, lv: Default::default(), sum: Default::default(), sent: Default::default(), new: Default::default(), best: (0, 0, 0, 0), mid: 0 }
    }
    fn qty(&self, q: f64) -> u32 {
        if q <= 0.0 { 0 } else { (q / self.unit).round().clamp(1.0, u32::MAX as f64) as u32 }
    }
    fn slot(&self, ask: bool, px: i64) -> i64 {
        if ask { -(-px).div_euclid(self.step) * self.step } else { px.div_euclid(self.step) * self.step }
    }
    pub fn set(&mut self, ask: bool, px: f64, q: f64) {
        if !(px > 0.0) || !q.is_finite() { return; }
        if self.step == 0 { self.step = step_for(px, self.tick); }
        let (k, px) = (ask as usize, (px / self.tick).round() as i64);
        let old = if q > 0.0 { self.lv[k].insert(px, q) } else { self.lv[k].remove(&px) }.unwrap_or(0.0);
        if old == q { return; }
        let s = self.slot(ask, px);
        *self.sum[k].entry(s).or_default() += q - old;
        self.new[k].insert(s);
    }
    pub fn whole(&mut self, bids: &[(f64, f64)], asks: &[(f64, f64)]) {
        for (k, v) in [bids, asks].into_iter().enumerate() {
            let keep: BTreeSet<i64> = v.iter().map(|l| (l.0 / self.tick).round() as i64).collect();
            let gone: Vec<i64> = self.lv[k].keys().filter(|p| !keep.contains(p)).copied().collect();
            for p in gone { self.set(k == 1, p as f64 * self.tick, 0.0); }
            for (p, q) in v { self.set(k == 1, *p, *q); }
        }
    }
    pub fn best_bid(&self) -> Option<i64> {
        self.lv[0].last_key_value().map(|b| *b.0)
    }
    pub fn clear(&mut self) {
        self.whole(&[], &[]);
    }
    pub fn trim(&mut self, n: usize) {
        for k in 0..2 {
            while self.lv[k].len() > n {
                let p = *if k == 0 { self.lv[k].first_key_value() } else { self.lv[k].last_key_value() }.unwrap().0;
                self.set(k == 1, p as f64 * self.tick, 0.0);
            }
        }
    }
    fn uncross(&mut self, bid_new: bool) {
        while let (Some((b, _)), Some((a, _))) = (self.lv[0].last_key_value(), self.lv[1].first_key_value()) {
            if b < a { break; }
            let (k, p) = if bid_new { (1, *a) } else { (0, *b) };
            self.set(k == 1, p as f64 * self.tick, 0.0);
        }
    }
    pub fn flush(&mut self, ts: Nanos, bid_new: bool, out: &mut Vec<MdEvent>) {
        self.uncross(bid_new);
        let mid = match (self.lv[0].last_key_value(), self.lv[1].first_key_value()) { (Some(b), Some(a)) => (*b.0 + *a.0) / 2, (Some(b), _) => *b.0, (_, Some(a)) => *a.0, _ => 0 };
        let reach = (mid as f64 * REACH) as i64;
        if (mid - self.mid).abs() * 10 > reach.max(1) {
            self.mid = mid;
            for k in 0..2 { for s in self.sum[k].keys() { if (s - mid).abs() <= reach && !self.sent[k].contains_key(s) { self.new[k].insert(*s); } } }
        }
        for k in 0..2 {
            for s in std::mem::take(&mut self.new[k]) {
                let q = self.sum[k].get(&s).copied().unwrap_or(0.0);
                let q = if q < self.unit * 0.25 { self.sum[k].remove(&s); 0 } else { self.qty(q) };
                let near = (s - mid).abs() <= reach;
                let old = self.sent[k].get(&s).copied().unwrap_or(0);
                if old == q || old == 0 && !near { continue; }
                if q == 0 { self.sent[k].remove(&s); } else { self.sent[k].insert(s, q); }
                out.push(MdEvent::Depth(DepthUpdate { sym: self.sym.clone(), ts, side: if k == 0 { Side::Buy } else { Side::Sell }, px: s, qty: q }));
            }
        }
        if let (Some(b), Some(a)) = (self.lv[0].last_key_value(), self.lv[1].first_key_value()) {
            let n = (*b.0, self.qty(*b.1), *a.0, self.qty(*a.1));
            if n != self.best { self.best = n; out.push(MdEvent::Bbo(Bbo { sym: self.sym.clone(), ts, bid: n.0, bid_qty: n.1, ask: n.2, ask_qty: n.3 })); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_follow_the_price() {
        assert_eq!([step_for(45_000.0, 0.01), step_for(45_000.0, 0.1), step_for(2_500.0, 0.01), step_for(1.17, 0.00001), step_for(7400.0, 0.25)], [100, 10, 5, 2, 1]);
    }
    #[test]
    fn levels_join_into_steps_and_only_changes_go_out() {
        let mut b = Book::new("X", 0.01, 0.001);
        b.whole(&[(45_000.10, 1.0), (45_000.90, 0.5), (44_999.99, 2.0)], &[(45_001.10, 0.25), (45_002.0, 3.0)]);
        let mut o = vec![];
        b.flush(5, true, &mut o);
        let d = |o: &[MdEvent]| o.iter().filter_map(|e| if let MdEvent::Depth(d) = e { Some((d.side, d.px, d.qty)) } else { None }).collect::<Vec<_>>();
        assert_eq!(d(&o), [(Side::Buy, 4_499_900, 2000), (Side::Buy, 4_500_000, 1500), (Side::Sell, 4_500_200, 3250)]);
        assert!(matches!(o.last(), Some(MdEvent::Bbo(q)) if (q.bid, q.bid_qty, q.ask, q.ask_qty) == (4_500_090, 500, 4_500_110, 250)));
        o.clear();
        b.set(false, 45_000.90, 0.0);
        b.set(true, 45_002.0, 3.0);
        b.flush(6, false, &mut o);
        assert_eq!((d(&o), o.len()), (vec![(Side::Buy, 4_500_000, 1000)], 2));
        o.clear();
        b.set(false, 45_001.50, 4.0);
        b.flush(7, true, &mut o);
        assert_eq!(d(&o), [(Side::Buy, 4_500_100, 4000), (Side::Sell, 4_500_200, 3000)]);
        o.clear();
        b.clear();
        b.flush(8, true, &mut o);
        assert!(d(&o).iter().all(|x| x.2 == 0) && b.sent.iter().all(|s| s.is_empty()));
    }
    #[test]
    fn far_levels_come_in_when_the_market_gets_near() {
        let mut b = Book::new("X", 1.0, 1.0);
        let mut o = vec![];
        b.whole(&[(999.0, 1.0)], &[(1001.0, 1.0), (1040.0, 7.0)]);
        b.flush(1, true, &mut o);
        let far = |o: &[MdEvent]| o.iter().any(|e| matches!(e, MdEvent::Depth(d) if d.px == 1040 && d.qty == 7));
        assert!(!far(&o));
        b.whole(&[(1019.0, 1.0)], &[(1021.0, 1.0), (1040.0, 7.0)]);
        b.flush(2, true, &mut o);
        assert!(far(&o));
    }
    #[test]
    fn only_the_best_levels_stay() {
        let mut b = Book::new("X", 1.0, 1.0);
        b.whole(&[(10.0, 1.0), (9.0, 1.0), (8.0, 1.0)], &[(11.0, 1.0), (12.0, 1.0), (13.0, 1.0)]);
        b.trim(2);
        assert_eq!((b.lv[0].keys().copied().collect::<Vec<_>>(), b.lv[1].keys().copied().collect::<Vec<_>>()), (vec![9, 10], vec![11, 12]));
    }
}
