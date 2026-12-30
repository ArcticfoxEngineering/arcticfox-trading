
use std::collections::VecDeque;

use crate::heat::host::{point, Module, Out, JAVA_MIN_VALUE};
use crate::heat::ma::{Average, Ema, Sma};

fn average(exponential: bool, n: i64) -> Box<dyn Average + Send> {
    if exponential {
        Box::new(Ema::new(n))
    } else {
        Box::new(Sma::new(n))
    }
}

pub struct Bollinger {
    ma: Box<dyn Average + Send>,
    window: VecDeque<f64>,
    last_price: f64,
    period: i64,
    multiplier: f64,
    interval_ns: i64,
}

impl Bollinger {
    pub fn new(exponential: bool, period: i64, multiplier: f64, interval_ns: i64) -> Self {
        Self {
            ma: average(exponential, period),
            window: VecDeque::new(),
            last_price: f64::NAN,
            period,
            multiplier,
            interval_ns,
        }
    }
}

impl Module for Bollinger {
    fn interval_ns(&self) -> Option<i64> {
        Some(self.interval_ns)
    }
    fn on_price_scale(&self) -> bool {
        true
    }
    fn on_trade(&mut self, price: f64, _size: i32, _out: &mut Out) {
        if !price.is_nan() {
            self.last_price = price;
        }
    }
    fn on_interval(&mut self, out: &mut Out) {
        if self.last_price.is_nan() {
            return;
        }
        let mid = self.ma.update(self.last_price);
        self.window.push_back(self.last_price);
        if self.window.len() as i64 > self.period {
            self.window.pop_front();
        }
        let dev = self.window.iter().fold(0.0, |a, e| a + (e - mid).powi(2)).sqrt();
        point(out, "Bollinger Channel", mid);
        if self.multiplier != 0.0 {
            point(out, "Bollinger Top Band 1", mid + self.multiplier * dev);
            point(out, "Bollinger Bottom Band 1", mid - self.multiplier * dev);
        }
    }
}

pub struct Keltner {
    mid: Box<dyn Average + Send>,
    atr: Box<dyn Average + Send>,
    last_price: f64,
    prev_close: f64,
    high: f64,
    low: f64,
    multipliers: [f64; 3],
    hide_mid: bool,
    interval_ns: i64,
}

impl Keltner {
    pub fn new(exponential: bool, ma_period: i64, atr_period: i64, multipliers: [f64; 3], hide_mid: bool, interval_ns: i64) -> Self {
        Self {
            mid: average(exponential, ma_period),
            atr: average(exponential, atr_period),
            last_price: f64::NAN,
            prev_close: f64::NAN,
            high: JAVA_MIN_VALUE,
            low: f64::MAX,
            multipliers,
            hide_mid,
            interval_ns,
        }
    }
}

impl Module for Keltner {
    fn interval_ns(&self) -> Option<i64> {
        Some(self.interval_ns)
    }
    fn on_price_scale(&self) -> bool {
        true
    }
    fn on_trade(&mut self, price: f64, _size: i32, _out: &mut Out) {
        if !price.is_nan() {
            self.last_price = price;
            self.high = if self.high < price { price } else { self.high };
            self.low = if self.low > price { price } else { self.low };
        }
    }
    fn on_interval(&mut self, out: &mut Out) {
        if self.last_price.is_nan() {
            return;
        }
        let mid = self.mid.update(self.last_price);
        if self.prev_close.is_nan() {
            self.prev_close = self.last_price;
        }
        let range = (self.high - self.low).max((self.high - self.prev_close).max(self.low - self.prev_close));
        let atr = self.atr.update(range);
        if !self.hide_mid {
            point(out, "Keltner Channel", mid);
        }
        for (i, m) in self.multipliers.iter().enumerate() {
            if *m != 0.0 {
                point(out, &format!("Keltner Top Band {}", i + 1), mid + m * atr);
                point(out, &format!("Keltner Bottom Band {}", i + 1), mid - m * atr);
            }
        }
        self.high = self.last_price;
        self.low = self.last_price;
        self.prev_close = self.last_price;
    }
}

pub struct DTrend {
    last_price: f64,
    high: f64,
    low: f64,
    highest: f64,
    lowest: f64,
    mean: f64,
    offset: f64,
    interval_ns: i64,
}

impl DTrend {
    pub fn new(offset: f64, interval_ns: i64) -> Self {
        Self {
            last_price: f64::NAN,
            high: JAVA_MIN_VALUE,
            low: f64::MAX,
            highest: JAVA_MIN_VALUE,
            lowest: f64::MAX,
            mean: f64::NAN,
            offset,
            interval_ns,
        }
    }
}

impl Module for DTrend {
    fn interval_ns(&self) -> Option<i64> {
        Some(self.interval_ns)
    }
    fn on_price_scale(&self) -> bool {
        true
    }
    fn on_trade(&mut self, price: f64, _size: i32, _out: &mut Out) {
        if !price.is_nan() {
            self.last_price = price;
            self.high = if self.high < price { price } else { self.high };
            self.low = if self.low > price { price } else { self.low };
        }
    }
    fn on_interval(&mut self, out: &mut Out) {
        if !self.last_price.is_nan() && !self.high.is_nan() && !self.low.is_nan() {
            self.highest = self.highest.max(self.high);
            self.lowest = self.lowest.min(self.low);
            let down = if self.mean.is_nan() {
                2.0 * self.last_price < self.highest + self.lowest
            } else {
                self.last_price < self.mean
            };
            if down {
                self.highest = self.lowest + 2.0 * self.offset;
                self.mean = self.lowest + self.offset;
            } else {
                self.lowest = self.highest - 2.0 * self.offset;
                self.mean = self.highest - self.offset;
            }
            let (hh, ll, mean) = (self.highest, self.lowest, self.mean);
            point(out, "D-Trend Channel", mean);
            point(out, "D-Trend Top Channel 1", hh);
            point(out, "D-Trend Bottom Channel 1", ll);
            point(out, "D-Trend Top Channel 2", (ll + mean) / 2.0);
            point(out, "D-Trend Bottom Channel 2", (hh + mean) / 2.0);
            point(out, "D-Trend Top Channel 3", (ll + (ll + mean) / 2.0) / 2.0);
            point(out, "D-Trend Bottom Channel 3", (hh + (hh + mean) / 2.0) / 2.0);
        }
        self.high = self.last_price;
        self.low = self.last_price;
    }
}
