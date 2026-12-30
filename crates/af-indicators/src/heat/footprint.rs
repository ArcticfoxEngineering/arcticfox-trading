
use std::collections::BTreeMap;

use crate::heat::host::{point, Module, Out};

pub type Cells = BTreeMap<i32, i32>;

pub fn sum(buy: &Cells, sell: &Cells) -> Cells {
    let mut out = buy.clone();
    for (&price, &size) in sell {
        let cell = out.entry(price).or_insert(0);
        *cell = cell.wrapping_add(size);
    }
    out
}

pub fn delta(buy: &Cells, sell: &Cells) -> Cells {
    let mut out = buy.clone();
    for (&price, &size) in sell {
        let cell = out.entry(price).or_insert(0);
        *cell = cell.wrapping_sub(size);
    }
    out
}

pub fn diagonal_delta(buy: &Cells, sell: &Cells) -> Cells {
    let mut out = buy.clone();
    for (&price, &size) in sell {
        let above = out.get(&price.wrapping_add(1)).copied().unwrap_or(0);
        out.insert(price, above.wrapping_sub(size));
    }
    out.pop_last();
    out
}

pub struct Footprint {
    reversal: Option<f64>,
    interval_ns: i64,
    high: f64,
    low: f64,
    up: bool,
    pub bars: usize,
    pub buy: Cells,
    pub sell: Cells,
}

impl Footprint {
    pub fn new(reversal_ticks: Option<i32>, interval_ns: i64) -> Self {
        Self {
            reversal: reversal_ticks.map(f64::from),
            interval_ns,
            high: f64::from_bits(1),
            low: f64::MAX,
            up: true,
            bars: 0,
            buy: Cells::new(),
            sell: Cells::new(),
        }
    }

    fn new_bar(&mut self) {
        self.bars += 1;
        self.buy.clear();
        self.sell.clear();
    }

    pub fn trade(&mut self, price: f64, size: i32, bid_aggressor: bool) {
        if price.is_nan() {
            return;
        }
        if self.high < price {
            self.high = price;
        }
        if self.low > price {
            self.low = price;
        }
        if let Some(ticks) = self.reversal {
            if self.up && price <= self.high - ticks {
                self.new_bar();
                (self.up, self.high, self.low) = (false, price, price);
            }
            if !self.up && price >= self.low + ticks {
                self.new_bar();
                (self.up, self.high, self.low) = (true, price, price);
            }
        }
        if self.bars == 0 {
            self.new_bar();
        }
        let side = if bid_aggressor { &mut self.buy } else { &mut self.sell };
        let cell = side.entry(price as i32).or_insert(0);
        *cell = cell.wrapping_add(size);
    }
}

impl Module for Footprint {
    fn interval_ns(&self) -> Option<i64> {
        self.reversal.is_none().then_some(self.interval_ns)
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_aggressor_trade(&mut self, price: f64, size: i32, bid_aggressor: bool, out: &mut Out) {
        let bars = self.bars;
        self.trade(price, size, bid_aggressor);
        if self.bars != bars {
            point(out, "footprint.bar", self.bars as f64);
        }
        let at = price as i32;
        point(out, "footprint.price", price);
        point(out, "footprint.buy", f64::from(self.buy.get(&at).copied().unwrap_or(0)));
        point(out, "footprint.sell", f64::from(self.sell.get(&at).copied().unwrap_or(0)));
    }
    fn on_interval(&mut self, out: &mut Out) {
        if self.reversal.is_none() {
            self.new_bar();
            point(out, "footprint.bar", self.bars as f64);
        }
    }
}
