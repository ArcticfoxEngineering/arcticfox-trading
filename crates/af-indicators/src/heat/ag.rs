
use std::collections::BTreeMap;

use crate::heat::host::{point, Bar, Module, Out};

const MS_100: i64 = 100_000_000;

pub struct AgMa {
    name: String,
    n: i64,
    counter: i64,
    value: f64,
    last_price: f64,
    on_price: bool,
}

impl AgMa {
    pub fn new(seconds: u32, on_price: bool) -> Self {
        let name = format!("ag_MA_{seconds}s{}", if on_price { 'P' } else { 'B' });
        Self { name, n: i64::from(seconds) * 20, counter: 0, value: 0.0, last_price: f64::NAN, on_price }
    }
}

impl Module for AgMa {
    fn interval_ns(&self) -> Option<i64> {
        Some(MS_100)
    }
    fn on_price_scale(&self) -> bool {
        self.on_price
    }
    fn on_trade(&mut self, price: f64, _size: i32, _out: &mut Out) {
        self.last_price = price;
    }
    fn on_interval(&mut self, out: &mut Out) {
        if self.last_price.is_nan() {
            return;
        }
        self.counter += 1;
        let k = self.n.min(self.counter);
        self.value = ((k - 1) as f64 * self.value + self.last_price) / k as f64;
        point(out, &self.name, self.value);
    }
}

struct BarSum {
    value: f64,
    previous: Option<i64>,
    counter: i64,
    factor: f64,
}

impl BarSum {
    fn new(half_life_bars: i64) -> Self {
        Self { value: 0.0, previous: None, counter: 0, factor: -2.0f64.ln() / half_life_bars as f64 }
    }
    fn raw(&mut self, at: i64) -> f64 {
        let previous = self.previous.map_or(at, |p| p.min(at));
        self.previous = Some(previous);
        self.value * ((at - previous) as f64 * self.factor).exp()
    }
    fn add(&mut self, x: f64) {
        self.value = self.raw(self.counter) + x;
        self.previous = Some(self.counter);
        self.counter += 1;
    }
    fn get(&mut self) -> f64 {
        2.0f64.ln() * self.raw(self.counter)
    }
}

pub struct AgAggressors {
    name: String,
    threshold: f64,
    bar: Bar,
    volume: i64,
    volume_long: BarSum,
    volume_short: BarSum,
    trend_long: BarSum,
    trend_short: BarSum,
}

const LONG_BARS: i64 = 300;
const SHORT_BARS: i64 = 20;

impl AgAggressors {
    pub fn new(threshold: u32) -> Self {
        Self::named("agAggressorsV1a", threshold)
    }
    pub fn named(prefix: &str, threshold: u32) -> Self {
        Self {
            name: format!("{prefix}{threshold}"),
            threshold: f64::from(threshold),
            bar: Bar::default(),
            volume: 0,
            volume_long: BarSum::new(LONG_BARS),
            volume_short: BarSum::new(SHORT_BARS),
            trend_long: BarSum::new(LONG_BARS),
            trend_short: BarSum::new(SHORT_BARS),
        }
    }
}

impl Module for AgAggressors {
    fn interval_ns(&self) -> Option<i64> {
        Some(MS_100)
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_trade(&mut self, price: f64, size: i32, _out: &mut Out) {
        self.bar.add_trade(price);
        self.volume += i64::from(size);
    }
    fn on_interval(&mut self, out: &mut Out) {
        let mut body = self.bar.close - self.bar.open;
        if body.is_nan() {
            body = 0.0;
        }
        let volume = self.volume as f64;
        self.trend_short.add(body);
        self.trend_long.add(body);
        self.volume_short.add(volume);
        self.volume_long.add(volume);
        let factor = LONG_BARS as f64 / SHORT_BARS as f64;
        let trend = factor * self.trend_short.get() - self.trend_long.get();
        let ratio = factor * self.volume_short.get() / self.volume_long.get();
        let mut value = if ratio.is_nan() { 0.0 } else { trend * ratio };
        if value < self.threshold && value > 0.0 {
            value = 0.0;
        }
        if value > -self.threshold && value < 0.0 {
            value = 0.0;
        }
        point(out, &self.name, value);
        self.bar.start_next();
        self.volume = 0;
    }
}

pub struct DeltaQ {
    bids: BTreeMap<i32, i32>,
    asks: BTreeMap<i32, i32>,
    bid_delta: i32,
    ask_delta: i32,
    last: i32,
    snapshot_done: bool,
    max_levels: Option<i32>,
}

impl DeltaQ {
    pub fn new(max_levels: Option<i32>) -> Self {
        Self { bids: BTreeMap::new(), asks: BTreeMap::new(), bid_delta: 0, ask_delta: 0, last: 0, snapshot_done: false, max_levels }
    }
}

impl Module for DeltaQ {
    fn interval_ns(&self) -> Option<i64> {
        Some(MS_100)
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_aggressor_trade(&mut self, _price: f64, size: i32, bid_aggressor: bool, _out: &mut Out) {
        if bid_aggressor {
            self.ask_delta = self.ask_delta.wrapping_add(size);
        } else {
            self.bid_delta = self.bid_delta.wrapping_add(size);
        }
    }
    fn on_depth(&mut self, is_bid: bool, price: i32, size: i32) {
        let book = if is_bid { &mut self.bids } else { &mut self.asks };
        let best = if is_bid { book.keys().next_back() } else { book.keys().next() }.copied().unwrap_or(price);
        let level = if is_bid { best.wrapping_sub(price) } else { price.wrapping_sub(best) };
        let previous = if size == 0 { book.remove(&price) } else { book.insert(price, size) }.unwrap_or(0);
        if self.max_levels.is_none_or(|max| level < max) && self.snapshot_done {
            let delta = size.wrapping_sub(previous);
            let side = if is_bid { &mut self.bid_delta } else { &mut self.ask_delta };
            *side = side.wrapping_add(delta);
        }
    }
    fn on_snapshot_end(&mut self) {
        self.snapshot_done = true;
    }
    fn on_interval(&mut self, out: &mut Out) {
        let delta = self.bid_delta.wrapping_sub(self.ask_delta);
        if delta != self.last {
            point(out, "DeltaQv2", f64::from(delta));
            self.last = delta;
        }
    }
}
