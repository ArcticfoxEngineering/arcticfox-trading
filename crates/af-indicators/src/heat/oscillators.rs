
use std::collections::VecDeque;

use crate::heat::host::{point, Bar, Module, Out, JAVA_MIN_VALUE};
use crate::heat::ma::{Average, Sma};
use crate::heat::stochastic::{Params, Stochastic};

pub struct Cci {
    ma: Sma,
    window: VecDeque<f64>,
    last_price: f64,
    value: f64,
    length: i64,
    multiplier: f64,
    interval_ns: i64,
}

impl Cci {
    pub fn new(length: i64, multiplier: f64, interval_ns: i64) -> Self {
        Self {
            ma: Sma::new(length),
            window: VecDeque::new(),
            last_price: f64::NAN,
            value: 0.0,
            length,
            multiplier,
            interval_ns,
        }
    }
}

impl Module for Cci {
    fn interval_ns(&self) -> Option<i64> {
        Some(self.interval_ns)
    }
    fn on_price_scale(&self) -> bool {
        false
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
        let mean = self.ma.update(self.last_price);
        self.window.push_back(self.last_price);
        if self.length > self.window.len() as i64 {
            self.value = 0.0;
        } else {
            let mad = self.window.iter().fold(0.0, |a, x| a + (mean - x).abs());
            self.value = (self.last_price - mean) / self.multiplier / (mad / self.length as f64);
            self.window.pop_front();
        }
        point(out, "CCI", self.value);
    }
}

pub struct StochPower {
    highs: VecDeque<f64>,
    lows: VecDeque<f64>,
    last_price: f64,
    high: f64,
    low: f64,
    period: usize,
    interval_ns: i64,
}

impl StochPower {
    pub fn new(period: usize, interval_ns: i64) -> Self {
        Self {
            highs: VecDeque::new(),
            lows: VecDeque::new(),
            last_price: f64::NAN,
            high: JAVA_MIN_VALUE,
            low: f64::MAX,
            period,
            interval_ns,
        }
    }
}

impl Module for StochPower {
    fn interval_ns(&self) -> Option<i64> {
        Some(self.interval_ns)
    }
    fn on_price_scale(&self) -> bool {
        false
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
            self.highs.push_back(self.high);
            self.lows.push_back(self.low);
            if self.period * 10 < self.highs.len() {
                self.highs.pop_front();
                self.lows.pop_front();
            }
            for i in 1..=10 {
                let take = i * self.period;
                let highest = self.highs.iter().rev().take(take).fold(JAVA_MIN_VALUE, |a, &x| if x > a { x } else { a });
                let lowest = self.lows.iter().rev().take(take).fold(f64::MAX, |a, &x| if x < a { x } else { a });
                point(out, &format!("StochPower#{i}"), (self.last_price - lowest) / (highest - lowest));
            }
        }
        self.high = self.last_price;
        self.low = self.last_price;
    }
}

pub struct StochasticBars {
    state: Stochastic,
    bar: Bar,
    period_ns: i64,
}

impl StochasticBars {
    pub fn new(params: Params) -> Self {
        Self { state: Stochastic::new(params), bar: Bar::default(), period_ns: 1_000_000_000 }
    }
    pub fn every(mut self, period_ns: i64) -> Self {
        self.period_ns = period_ns;
        self
    }
}

impl Module for StochasticBars {
    fn interval_ns(&self) -> Option<i64> {
        Some(self.period_ns)
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_trade(&mut self, price: f64, _size: i32, _out: &mut Out) {
        self.bar.add_trade(price);
    }
    fn on_interval(&mut self, out: &mut Out) {
        if let Some(p) = self.state.push_bar(self.bar.high, self.bar.low, self.bar.close) {
            point(out, "Stochastic Main", p.main);
            point(out, "Stochastic Signal", p.signal);
        }
        self.bar.start_next();
    }
}
