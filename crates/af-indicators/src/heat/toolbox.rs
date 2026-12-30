
use std::collections::{BTreeMap, VecDeque};

use crate::heat::host::{point, Module, Out};

pub struct BookBracket {
    bids: BTreeMap<i32, i32>,
    asks: BTreeMap<i32, i32>,
    last_price: f64,
    volume: f64,
    recent: VecDeque<f64>,
    period: usize,
    interval_ns: i64,
}

impl BookBracket {
    pub fn new(period: usize, interval_ns: i64) -> Self {
        Self {
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
            last_price: f64::NAN,
            volume: 0.0,
            recent: VecDeque::new(),
            period,
            interval_ns,
        }
    }
}

fn walk(book: &BTreeMap<i32, i32>, from: i32, step: i32, volume: f64) -> i32 {
    let mut price = from;
    let mut sum = 0i32;
    for _ in 0..book.len() {
        sum = sum.wrapping_add(book.get(&price).copied().unwrap_or(0));
        if f64::from(sum) > volume {
            break;
        }
        price = price.wrapping_add(step);
    }
    price
}

impl Module for BookBracket {
    fn interval_ns(&self) -> Option<i64> {
        Some(self.interval_ns)
    }
    fn on_price_scale(&self) -> bool {
        true
    }
    fn on_trade(&mut self, price: f64, size: i32, _out: &mut Out) {
        if !price.is_nan() {
            self.last_price = price;
            self.volume += f64::from(size);
        }
    }
    fn on_depth(&mut self, is_bid: bool, price: i32, size: i32) {
        let book = if is_bid { &mut self.bids } else { &mut self.asks };
        if size == 0 {
            book.remove(&price);
        } else {
            book.insert(price, size);
        }
    }
    fn on_interval(&mut self, out: &mut Out) {
        if self.last_price.is_nan() {
            return;
        }
        self.recent.push_back(std::mem::take(&mut self.volume));
        if self.recent.len() > self.period {
            self.recent.pop_front();
        }
        let volume: f64 = self.recent.iter().sum();
        let last = self.last_price as i32;
        if !self.bids.is_empty() {
            point(out, "Bookbracket Lower", f64::from(walk(&self.bids, last, -1, volume)));
        }
        if !self.asks.is_empty() {
            point(out, "Bookbracket Upper", f64::from(walk(&self.asks, last, 1, volume)));
        }
    }
}

pub struct LastPrice {
    symbol: String,
    pips: f64,
    last: f64,
    interval_ns: i64,
}

impl LastPrice {
    pub fn new(symbol: &str, pips: f64, interval_ns: i64) -> Self {
        Self { symbol: symbol.to_string(), pips, last: f64::NAN, interval_ns }
    }
}

impl Module for LastPrice {
    fn interval_ns(&self) -> Option<i64> {
        Some(self.interval_ns)
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_trade(&mut self, price: f64, _size: i32, _out: &mut Out) {
        if !price.is_nan() {
            self.last = price;
        }
    }
    fn on_interval(&mut self, out: &mut Out) {
        point(out, &self.symbol, self.last * self.pips);
    }
}

pub struct HorizontalTape {
    skip_zero: bool,
    price: f64,
    bid_aggressor: bool,
    volume: i32,
}

impl HorizontalTape {
    pub fn new(skip_zero: bool) -> Self {
        Self { skip_zero, price: 0.0, bid_aggressor: false, volume: 0 }
    }

    pub fn push(&mut self, price: f64, size: i32, bid_aggressor: bool) -> Option<(f64, i32, bool)> {
        if self.skip_zero && size == 0 {
            return None;
        }
        if price == self.price && bid_aggressor == self.bid_aggressor {
            self.volume = self.volume.wrapping_add(size);
        } else {
            (self.price, self.bid_aggressor, self.volume) = (price, bid_aggressor, size);
        }
        Some((self.price, self.volume, self.bid_aggressor))
    }
}

impl Module for HorizontalTape {
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_aggressor_trade(&mut self, price: f64, size: i32, bid_aggressor: bool, out: &mut Out) {
        if let Some((price, volume, buy)) = self.push(price, size, bid_aggressor) {
            point(out, "tape.price", price);
            point(out, "tape.volume", f64::from(volume));
            point(out, "tape.buy", f64::from(u8::from(buy)));
        }
    }
}
