
use std::collections::{HashMap, VecDeque};

use crate::heat::host::{point, Module, Out};

pub struct BookWma {
    bids: HashMap<i32, i32>,
    asks: HashMap<i32, i32>,
    bid_change: i32,
    ask_change: i32,
    best_bid: i32,
    best_ask: i32,
    history: VecDeque<(i32, i32)>,
    weights: [f64; 5],
    levels: i32,
    size_multiplier: f64,
    interval_ns: i64,
}

impl BookWma {
    pub fn new(weights: [f64; 5], levels: i32, size_multiplier: f64, interval_ns: i64) -> Self {
        Self {
            bids: HashMap::new(),
            asks: HashMap::new(),
            bid_change: 0,
            ask_change: 0,
            best_bid: 0,
            best_ask: 0,
            history: VecDeque::new(),
            weights,
            levels,
            size_multiplier,
            interval_ns,
        }
    }
}

impl Module for BookWma {
    fn interval_ns(&self) -> Option<i64> {
        Some(self.interval_ns)
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_bbo(&mut self, bid: i32, ask: i32) {
        self.best_bid = bid;
        self.best_ask = ask;
    }
    fn on_depth(&mut self, is_bid: bool, price: i32, size: i32) {
        let book = if is_bid { &mut self.bids } else { &mut self.asks };
        let previous = if size == 0 { book.remove(&price) } else { book.insert(price, size) };
        let Some(previous) = previous else { return };
        let distance = if is_bid { self.best_bid.wrapping_sub(price) } else { price.wrapping_sub(self.best_ask) };
        if distance < self.levels {
            let change = if is_bid { &mut self.bid_change } else { &mut self.ask_change };
            *change = change.wrapping_add(size.wrapping_sub(previous));
        }
    }
    fn on_interval(&mut self, out: &mut Out) {
        self.history.push_back((self.bid_change, self.ask_change));
        if self.history.len() > 5 {
            self.history.pop_front();
        }
        if self.history.len() == 5 {
            let (mut bid, mut ask) = (0.0, 0.0);
            for (w, &(b, a)) in self.weights.iter().zip(self.history.iter().rev()) {
                bid += f64::from(b) * w;
                ask += f64::from(a) * w;
            }
            point(out, "Bids WMA", bid / self.size_multiplier);
            point(out, "Asks WMA", ask / self.size_multiplier);
        }
        self.bid_change = 0;
        self.ask_change = 0;
    }
}
