
use std::collections::BTreeMap;

use crate::heat::host::{point, Module, Out};

const INTERVAL_NS: i64 = 300_000_000;

#[derive(Debug, Clone, Copy)]
pub struct Line {
    pub from: i32,
    pub to: i32,
    pub threshold: i32,
    pub above: bool,
    pub zero_cross: bool,
}

pub const LINES: [Line; 2] = [
    Line { from: 1, to: 40, threshold: 20, above: true, zero_cross: false },
    Line { from: 40, to: 80, threshold: 20, above: true, zero_cross: false },
];

#[derive(Debug, Clone, Copy, PartialEq)]
struct Signal {
    bid: bool,
    ratio: f32,
    peak: f64,
    price: i32,
}

struct AboveTrigger {
    threshold: f64,
    peak: f64,
    level: i32,
    last: f64,
    armed: bool,
    fresh: bool,
}

impl AboveTrigger {
    fn new(threshold: f64) -> Self {
        Self { threshold, peak: threshold, level: 0, last: f64::NAN, armed: false, fresh: true }
    }

    fn signal(&self, bid: bool) -> Signal {
        Signal { bid, ratio: (self.peak / self.threshold) as f32, peak: self.peak, price: self.level }
    }

    fn push(&mut self, value: f64, level: i32) -> Option<Signal> {
        if self.last.is_nan() {
            self.last = value;
        }
        let mut found = None;
        let size = value.abs();
        if size > self.peak {
            self.peak = size;
            self.level = level;
            if self.fresh {
                (self.fresh, self.armed) = (false, true);
            }
        }
        if size < self.peak * 0.9 && self.armed {
            self.armed = false;
            found = Some(self.signal(value < 0.0));
        }
        if (value > 0.0 && self.last <= 0.0) || (value < 0.0 && self.last >= 0.0) {
            if self.armed {
                found = Some(self.signal(self.last < 0.0));
            }
            self.peak = (size * 1.3).max(self.threshold);
            self.level = level;
            (self.fresh, self.armed) = (true, false);
        }
        self.last = value;
        found
    }
}

struct State {
    line: Line,
    value: f64,
    cross: f64,
    above: AboveTrigger,
}

pub struct Imbalance {
    bids: BTreeMap<i32, i32>,
    asks: BTreeMap<i32, i32>,
    lines: [State; 2],
}

impl Default for Imbalance {
    fn default() -> Self {
        Self::new(LINES)
    }
}

fn level_count(from: i32, to: i32) -> usize {
    let d = to.saturating_sub(from).max(0);
    (match d {
        0..=5 => d,
        6..=19 => (f64::from(d) * 0.4) as i32,
        20..=49 => (f64::from(d) * 0.3) as i32,
        _ => (f64::from(d) * 0.2) as i32,
    }) as usize
}

fn top_sum<'a>(sizes: impl Iterator<Item = &'a i32>, n: usize) -> i64 {
    let mut sizes: Vec<i32> = sizes.copied().collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    sizes.iter().take(n).map(|&s| i64::from(s)).sum()
}

impl Imbalance {
    pub fn new(lines: [Line; 2]) -> Self {
        let state = |line: Line| State {
            line,
            value: 0.0,
            cross: f64::NAN,
            above: AboveTrigger::new(f64::from(line.threshold)),
        };
        Self { bids: BTreeMap::new(), asks: BTreeMap::new(), lines: lines.map(state) }
    }

    pub fn depth(&mut self, is_bid: bool, price: i32, size: i32) {
        let side = if is_bid { &mut self.bids } else { &mut self.asks };
        if size <= 0 {
            side.remove(&price);
        } else {
            side.insert(price, size);
        }
    }

    fn ratio(&self, line: Line, bid: i32, ask: i32) -> f64 {
        let n = level_count(line.from, line.to);
        if n == 0 || line.to < line.from {
            return 0.0;
        }
        let asks = top_sum(self.asks.range(ask.saturating_add(line.from)..=ask.saturating_add(line.to)).map(|e| e.1), n);
        let bids = top_sum(self.bids.range(bid.saturating_sub(line.to)..=bid.saturating_sub(line.from)).map(|e| e.1), n);
        let smaller = asks.min(bids) as f64;
        if smaller == 0.0 {
            return 0.0;
        }
        let v = 100.0 / smaller * (asks - bids).abs() as f64;
        if asks < bids { -v } else { v }
    }

    pub fn timer(&mut self, out: &mut Out) {
        let (Some((&bid, _)), Some((&ask, _))) = (self.bids.last_key_value(), self.asks.first_key_value()) else {
            return;
        };
        for i in 0..2 {
            let line = self.lines[i].line;
            let raw = self.ratio(line, bid, ask);
            let state = &mut self.lines[i];
            let value = (state.value * 9.0 + raw) / 10.0;
            let n = i + 1;
            point(out, &format!("imbalance{n}"), value);
            let side = |bid: bool| if bid { "bid" } else { "ask" };
            if line.above {
                if let Some(s) = state.above.push(value, if value >= 0.0 { ask } else { bid }) {
                    let name = format!("imbalance{n}.above.{}", side(s.bid));
                    point(out, &format!("{name}.price"), f64::from(s.price));
                    point(out, &format!("{name}.ratio"), f64::from(s.ratio));
                    point(out, &format!("{name}.peak"), s.peak.round());
                }
            }
            if line.zero_cross {
                let crossed = if state.cross.is_nan() {
                    value.abs() > 5.0
                } else {
                    (state.cross < 0.0 && value < state.cross) || (state.cross > 0.0 && value > state.cross)
                };
                if crossed {
                    let is_bid = value <= 0.0;
                    state.cross = if is_bid { 5.0 } else { -5.0 };
                    let name = format!("imbalance{n}.zero.{}", side(is_bid));
                    point(out, &format!("{name}.price"), f64::from(if is_bid { bid } else { ask }));
                    point(out, &format!("{name}.ratio"), f64::from((value.abs() / 10.0) as f32));
                }
            }
            state.value = value;
        }
    }
}

impl Module for Imbalance {
    fn interval_ns(&self) -> Option<i64> {
        Some(INTERVAL_NS)
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_depth(&mut self, is_bid: bool, price: i32, size: i32) {
        self.depth(is_bid, price, size);
    }
    fn on_interval(&mut self, out: &mut Out) {
        self.timer(out);
    }
}
