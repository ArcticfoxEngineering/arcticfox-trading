use super::signals::{Slot, SLOT};
use super::tape::{Deal, Tape};
use af_core::Nanos;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    Once,
    Again,
    Peak,
    Waves,
    Above,
    Side,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trigger {
    rule: Rule,
    limit: f64,
    back: f64,
    up: Option<bool>,
    armed: bool,
    peak: f64,
    floor: f64,
}
impl Trigger {
    pub fn new(rule: Rule, limit: f64, back: f64) -> Trigger {
        let limit = limit.max(0.0);
        Trigger { rule, limit, back: ((100.0 - back) / 100.0).clamp(0.1, 1.0), up: None, armed: true, peak: 0.0, floor: limit }
    }
    pub fn step(&mut self, v: f64) -> Option<bool> {
        let (a, up) = (v.abs(), v > 0.0);
        if self.rule == Rule::Side { return (a > self.limit && self.up.replace(up) == Some(!up)).then_some(up); }
        if v == 0.0 || self.up != Some(up) { (self.up, self.armed, self.peak, self.floor) = ((v != 0.0).then_some(up), true, 0.0, self.limit); }
        let fire = match self.rule {
            Rule::Once | Rule::Again => {
                if self.rule == Rule::Again && a < self.limit * self.back { self.armed = true; }
                self.armed && a > self.limit
            }
            _ => {
                if a > self.peak.max(self.floor) { self.peak = a; }
                let (part, again) = match self.rule {
                    Rule::Waves => (0.9, (0.8 * self.limit).max(0.7 * self.peak)),
                    Rule::Above => (0.9, -1.0),
                    _ => (self.back, self.peak * (self.back - 0.1).max(0.05)),
                };
                if !self.armed && a < again { (self.armed, self.peak, self.floor) = (true, 0.0, if self.rule == Rule::Waves { (1.3 * a).max(self.limit) } else { self.limit }); }
                self.armed && self.peak > 0.0 && a < self.peak * part
            }
        };
        if fire { self.armed = false; }
        fire.then_some(up)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sign {
    pub ts: Nanos,
    pub px: i32,
    pub up: bool,
    pub v: f64,
    pub k: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Make {
    pub half: f64,
    pub mean: bool,
    pub on: Vec<(Trigger, Option<usize>)>,
}
pub struct Line {
    make: Make,
    on: Vec<(Trigger, Option<usize>)>,
    v: VecDeque<(i64, [f64; 2])>,
    px: i32,
    pub signs: VecDeque<Sign>,
}
impl Line {
    pub fn new(make: Make) -> Line {
        Line { on: make.on.clone(), make, v: VecDeque::new(), px: 0, signs: VecDeque::new() }
    }
    pub fn is(&self, make: &Make) -> bool {
        self.make == *make
    }
    fn keep(&self, slots: i64) -> f64 {
        0.5f64.powf(slots as f64 * 0.25 / self.make.half.max(0.01))
    }
    pub fn run(&mut self, slots: &VecDeque<Slot>, pick: impl Fn(&Slot) -> Option<[f64; 2]>) {
        let end = slots.len().saturating_sub(1);
        let from = self.v.back().map_or(0, |b| slots.partition_point(|q| q.n <= b.0)).min(end);
        for q in slots.range(from..end) {
            if q.open != 0 { self.px = q.close; }
            let (old, new) = (self.v.back().copied(), pick(q));
            let k = old.map_or(0.0, |o| self.keep(q.n - o.0));
            let v = match (old, new) {
                (None, None) => continue,
                (None, Some(x)) => x,
                (Some(o), None) => if self.make.mean { o.1 } else { o.1.map(|o| o * k) },
                (Some(o), Some(x)) => std::array::from_fn(|j| o.1[j] * k + x[j] * if self.make.mean { 1.0 - k } else { 1.0 }),
            };
            self.v.push_back((q.n, v));
            if self.v.len() > 200_000 { self.v.pop_front(); }
            for (n, (t, of)) in self.on.iter_mut().enumerate() {
                let x = of.map_or(v[1] - v[0], |j| v[j]);
                if let (Some(up), true) = (t.step(x), self.px != 0) { self.signs.push_back(Sign { ts: (q.n + 1) * SLOT, px: self.px, up, v: x, k: n }); }
            }
            if self.signs.len() > 20_000 { self.signs.pop_front(); }
        }
    }
    pub fn at(&self, n: i64) -> Option<[f64; 2]> {
        let (m, v) = self.v.get(self.v.partition_point(|q| q.0 <= n).checked_sub(1)?)?;
        Some(if self.make.mean { *v } else { v.map(|v| v * self.keep(n - m)) })
    }
}

pub fn lean(bids: &mut Vec<u32>, asks: &mut Vec<u32>, wide: i32) -> Option<f32> {
    let n = match wide { ..=5 => wide.max(1) as f64, 6..=19 => wide as f64 * 0.4, 20..=49 => wide as f64 * 0.3, _ => wide as f64 * 0.2 } as usize;
    let sum = |v: &mut Vec<u32>| { v.sort_unstable_by(|a, b| b.cmp(a)); v.iter().take(n).map(|q| *q as f64).sum::<f64>() };
    let (b, a) = (sum(bids), sum(asks));
    (a.min(b) > 0.0).then(|| (100.0 * (b - a) / a.min(b)) as f32)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spike {
    pub from: Nanos,
    pub ts: Nanos,
    pub first: i32,
    pub last: i32,
    pub vol: u64,
    pub other: u64,
    pub buy: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    pub time: Nanos,
    pub vol: u64,
    pub ticks: i32,
    pub back: i32,
    pub times: f64,
}
pub struct Spikes {
    pub set: Burst,
    pub v: VecDeque<Spike>,
    win: VecDeque<Deal>,
    sum: [u64; 2],
    run: [Option<Spike>; 2],
    spent: [bool; 2],
    at: u64,
    made: u32,
}
impl Spikes {
    pub fn new(set: Burst, t: &Tape) -> Spikes {
        Spikes { set, v: VecDeque::new(), win: VecDeque::new(), sum: [0; 2], run: [None; 2], spent: [false; 2], at: t.gone.1, made: t.made }
    }
    pub fn stale(&self, t: &Tape) -> bool {
        self.made != t.made
    }
    pub fn run(&mut self, t: &Tape) {
        self.at = self.at.max(t.gone.1);
        for d in t.deals.range((self.at - t.gone.1) as usize..) { self.deal(d); }
        self.at = t.gone.1 + t.deals.len() as u64;
    }
    fn deal(&mut self, d: &Deal) {
        while let Some(o) = self.win.front().copied().filter(|o| d.ts - o.ts >= self.set.time) { self.sum[o.buy as usize] -= o.qty as u64; self.win.pop_front(); }
        self.win.push_back(*d);
        self.sum[d.buy as usize] += d.qty as u64;
        for k in 0..2 {
            let (vol, other, dir) = (self.sum[k], self.sum[1 - k], if k == 1 { 1 } else { -1 });
            if let Some(s) = &mut self.run[k] {
                if vol > s.vol { (s.vol, s.other) = (vol, other); }
                if (d.px - s.last) * dir > 0 { (s.last, s.ts) = (d.px, d.ts); }
                if (vol as f64) < 0.85 * s.vol as f64 || (s.last - d.px) * dir > self.set.back {
                    let s = self.run[k].take().unwrap();
                    self.spent[k] = true;
                    if s.vol as f64 >= self.set.times * s.other as f64 { self.v.push_back(s); }
                    if self.v.len() > 20_000 { self.v.pop_front(); }
                }
                continue;
            }
            if vol < self.set.vol { self.spent[k] = false; continue; }
            if self.spent[k] { continue; }
            let Some(a) = self.win.iter().min_by_key(|x| x.px * dir) else { continue };
            if (d.px - a.px) * dir >= self.set.ticks { self.run[k] = Some(Spike { from: a.ts, ts: d.ts, first: a.px, last: d.px, vol, other, buy: k == 1 }); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fires(rule: Rule, limit: f64, back: f64, v: &[f64]) -> Vec<(usize, bool)> {
        let mut t = Trigger::new(rule, limit, back);
        v.iter().enumerate().filter_map(|(k, v)| t.step(*v).map(|u| (k, u))).collect()
    }
    #[test]
    fn a_line_gives_signals_by_its_rule() {
        let v = [50.0, 120.0, 80.0, 130.0, -10.0, -101.0, 5.0, 140.0];
        assert_eq!(fires(Rule::Once, 100.0, 10.0, &v), [(1, true), (5, false), (7, true)]);
        assert_eq!(fires(Rule::Again, 100.0, 10.0, &v), [(1, true), (3, true), (5, false), (7, true)]);
        assert_eq!(fires(Rule::Peak, 100.0, 10.0, &[150.0, 200.0, 185.0, 179.0, 170.0, 150.0, 190.0, 170.0]), [(3, true), (7, true)]);
        assert_eq!(fires(Rule::Waves, 100.0, 0.0, &[200.0, 179.0, 130.0, 160.0, 140.0, 180.0, 160.0]), [(1, true), (6, true)]);
        assert_eq!(fires(Rule::Above, 20.0, 0.0, &[30.0, 26.0, 10.0, 40.0, 10.0, -1.0, -30.0, -20.0]), [(1, true), (7, false)]);
        assert_eq!(fires(Rule::Side, 5.0, 0.0, &[6.0, -4.0, 6.0, -6.0, -9.0, 4.0, 5.5]), [(3, false), (6, true)]);
    }
    #[test]
    fn volume_fades_by_half_and_a_mean_follows() {
        let slot = |n: i64, sold, bought| Slot { n, open: 10, close: 10 + n as i32, vol: [sold, bought], ..Default::default() };
        let q: VecDeque<Slot> = [slot(0, 0, 800), slot(8, 0, 100), slot(9, 0, 0)].into();
        let pick = |q: &Slot| Some([q.vol[0] as f64, q.vol[1] as f64]);
        let make = Make { half: 2.0, mean: false, on: vec![(Trigger::new(Rule::Once, 450.0, 0.0), None)] };
        let mut l = Line::new(make.clone());
        l.run(&q, pick);
        assert_eq!((l.at(-1), l.at(0), l.at(8), l.at(16)), (None, Some([0.0, 800.0]), Some([0.0, 500.0]), Some([0.0, 250.0])));
        assert_eq!(l.signs, [Sign { ts: SLOT, px: 10, up: true, v: 800.0, k: 0 }]);
        l.run(&q, pick);
        assert_eq!(l.signs.len(), 1);
        let mut l = Line::new(Make { mean: true, ..make });
        l.run(&q, pick);
        assert_eq!(l.at(8), Some([0.0, 450.0]));
    }
    #[test]
    fn only_the_largest_sizes_of_a_part_count() {
        assert_eq!(lean(&mut vec![1, 30, 1, 30], &mut vec![20, 9, 20, 9], 6), Some(50.0));
        assert_eq!(lean(&mut vec![10], &mut vec![20], 1), Some(-100.0));
        assert_eq!(lean(&mut vec![], &mut vec![20], 1), None);
    }
    #[test]
    fn a_burst_that_moves_the_price_is_a_spike() {
        let run = |v: &[(i64, i32, u32, bool)]| {
            let mut t = Tape::default();
            for (ms, px, qty, buy) in v { t.deal(Deal { ts: ms * 1_000_000, px: *px, qty: *qty, buy: *buy }); }
            let mut s = Spikes::new(Burst { time: 1_000_000_000, vol: 800, ticks: 8, back: 1, times: 10.0 }, &t);
            s.run(&t);
            s.v
        };
        let v = [(0, 100, 400, true), (100, 104, 300, true), (200, 108, 200, true), (300, 110, 100, true), (400, 108, 1, false)];
        assert_eq!(run(&v), [Spike { from: 0, ts: 300_000_000, first: 100, last: 110, vol: 1000, other: 0, buy: true }]);
        assert!(run(&[&[(0, 100, 101, false)], &v[..]].concat()).is_empty());
        assert!(run(&v.map(|x| (x.0, 100 + (x.1 - 100) / 2, x.2, x.3))).is_empty());
        assert!(run(&v[..4]).is_empty());
    }
}
