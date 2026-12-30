
use std::collections::{BTreeMap, VecDeque};

use crate::heat::host::{point, Module, Out};

pub struct PaceOfTape {
    volume: i64,
    recent: VecDeque<i64>,
    averages: VecDeque<i64>,
    period: usize,
    average_length: usize,
    interval_ns: i64,
}

impl PaceOfTape {
    pub fn new(period: usize, average_length: usize, interval_ns: i64) -> Self {
        Self { volume: 0, recent: VecDeque::new(), averages: VecDeque::new(), period, average_length, interval_ns }
    }
}

fn integer_mean(values: &VecDeque<i64>) -> i64 {
    let sum: i64 = values.iter().sum();
    if sum == 0 { 0 } else { sum / values.len() as i64 }
}

impl Module for PaceOfTape {
    fn interval_ns(&self) -> Option<i64> {
        Some(self.interval_ns)
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_trade(&mut self, _price: f64, size: i32, _out: &mut Out) {
        self.volume += i64::from(size);
    }
    fn on_interval(&mut self, out: &mut Out) {
        self.recent.push_back(std::mem::take(&mut self.volume));
        if self.recent.len() > self.period {
            self.recent.pop_front();
        }
        let pace = integer_mean(&self.recent);
        point(out, "PoT", pace as f64);
        self.averages.push_back(pace);
        if self.averages.len() > self.average_length {
            self.averages.pop_front();
        }
        point(out, "PoTAVG", integer_mean(&self.averages) as f64);
    }
}

pub struct BalanceMeter {
    bids: BTreeMap<i32, i32>,
    asks: BTreeMap<i32, i32>,
    volume_bid_aggressor: i64,
    volume_ask_aggressor: i64,
    positive: i32,
    negative: i32,
    best: (i32, i32),
    depth: usize,
    size_filter: i32,
}

impl BalanceMeter {
    pub fn new(depth: usize, size_filter: i32) -> Self {
        Self {
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
            volume_bid_aggressor: 0,
            volume_ask_aggressor: 0,
            positive: 0,
            negative: 0,
            best: (0, 0),
            depth,
            size_filter,
        }
    }

    pub fn reset_volume(&mut self) {
        self.volume_bid_aggressor = 0;
        self.volume_ask_aggressor = 0;
    }
}

impl Module for BalanceMeter {
    fn interval_ns(&self) -> Option<i64> {
        Some(250_000_000)
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_aggressor_trade(&mut self, price: f64, size: i32, bid_aggressor: bool, _out: &mut Out) {
        if price.is_nan() || size <= self.size_filter {
            return;
        }
        if bid_aggressor {
            self.volume_bid_aggressor += i64::from(size);
        } else {
            self.volume_ask_aggressor += i64::from(size);
        }
    }
    fn on_bbo(&mut self, bid: i32, ask: i32) {
        if (bid, ask) != self.best {
            self.positive = 0;
            self.negative = 0;
        }
        self.best = (bid, ask);
    }
    fn on_depth(&mut self, is_bid: bool, price: i32, size: i32) {
        let book = if is_bid { &mut self.bids } else { &mut self.asks };
        if let Some(&old) = book.get(&price) {
            let added = size.wrapping_sub(old);
            let (grow, shrink) = if is_bid {
                (&mut self.positive, &mut self.negative)
            } else {
                (&mut self.negative, &mut self.positive)
            };
            if added > 0 {
                *grow = grow.wrapping_add(added);
            } else {
                *shrink = shrink.wrapping_sub(added);
            }
        }
        if size == 0 {
            book.remove(&price);
        } else {
            book.insert(price, size);
        }
    }
    fn on_interval(&mut self, out: &mut Out) {
        let ask: i64 = self.asks.values().take(self.depth).map(|&v| i64::from(v)).sum();
        let bid: i64 = self.bids.values().rev().take(self.depth).map(|&v| i64::from(v)).sum();
        point(out, "ssp.cumVolBid", self.volume_bid_aggressor as f64);
        point(out, "ssp.cumVolAsk", self.volume_ask_aggressor as f64);
        point(out, "ssp.posPower", f64::from(self.positive));
        point(out, "ssp.negPower", f64::from(self.negative));
        point(out, "ssp.sumBid", bid as f64);
        point(out, "ssp.sumAsk", ask as f64);
    }
}
