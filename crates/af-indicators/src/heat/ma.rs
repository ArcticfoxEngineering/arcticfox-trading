
use std::collections::VecDeque;

use crate::heat::host::{point, Module, Out};

pub trait Average {
    fn update(&mut self, x: f64) -> f64;
}

#[derive(Debug, Clone)]
pub struct Sma {
    n: i64,
    count: i64,
    value: f64,
}

impl Sma {
    pub fn new(n: i64) -> Self {
        Self { n, count: 0, value: 0.0 }
    }
}

impl Average for Sma {
    fn update(&mut self, x: f64) -> f64 {
        self.count += 1;
        let k = self.n.min(self.count);
        self.value = ((k - 1) as f64 * self.value + x) / k as f64;
        self.value
    }
}

#[derive(Debug, Clone)]
pub struct Ema {
    n: i64,
    count: i64,
    value: f64,
}

impl Ema {
    pub fn new(n: i64) -> Self {
        Self { n, count: 0, value: 0.0 }
    }
}

impl Ema {
    pub fn preview(&self, x: f64) -> f64 {
        let k = self.n.min(self.count + 1);
        self.value + (x - self.value) * (2.0 / (k as f64 + 1.0))
    }
}

impl Average for Ema {
    fn update(&mut self, x: f64) -> f64 {
        self.count += 1;
        let k = self.n.min(self.count);
        self.value += (x - self.value) * (2.0 / (k as f64 + 1.0));
        self.value
    }
}

fn push_window(window: &mut VecDeque<f64>, x: f64, n: i64) {
    window.push_back(x);
    if n < window.len() as i64 {
        window.pop_front();
    }
}

#[derive(Debug, Clone)]
pub struct Lwma {
    n: i64,
    window: VecDeque<f64>,
}

impl Lwma {
    pub fn new(n: i64) -> Self {
        Self { n, window: VecDeque::new() }
    }
}

impl Average for Lwma {
    fn update(&mut self, x: f64) -> f64 {
        push_window(&mut self.window, x, self.n);
        let (mut sum_p, mut sum_i) = (0.0, 0.0);
        for (i, p) in self.window.iter().enumerate() {
            sum_p += p * i as f64;
            sum_i += i as f64;
        }
        sum_p / sum_i
    }
}

#[derive(Debug, Clone)]
pub struct Aema {
    n: i64,
    window: VecDeque<f64>,
    value: f64,
}

impl Aema {
    pub fn new(n: i64) -> Self {
        Self { n, window: VecDeque::new(), value: 0.0 }
    }
}

impl Average for Aema {
    fn update(&mut self, x: f64) -> f64 {
        push_window(&mut self.window, x, self.n);
        let w = &self.window;
        let direction = match (w.front(), w.back()) {
            (Some(first), Some(last)) => (last - first).abs(),
            _ => 0.0,
        };
        let volatility = if w.len() > 2 {
            w.iter().zip(w.iter().skip(1)).fold(0.0, |v, (a, b)| v + (b - a).abs())
        } else {
            1.0
        };
        let smoothing = (direction / volatility * 0.60215 + 0.06425).sqrt();
        self.value += smoothing * (x - self.value);
        self.value
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Sma,
    Ema,
    Lwma,
    Aema,
}

pub struct MaLines {
    lines: Vec<(String, bool, Box<dyn Average + Send>)>,
    last_price: f64,
    interval_ns: i64,
}

impl MaLines {
    pub fn new(kind: Kind, lines: [(i64, bool); 5], interval_ns: i64) -> Self {
        let prefix = match kind {
            Kind::Sma => "SMA",
            Kind::Ema => "EMA",
            Kind::Lwma => "LWMA",
            Kind::Aema => "AEMA",
        };
        let lines = lines
            .iter()
            .enumerate()
            .map(|(i, &(n, visible))| {
                let avg: Box<dyn Average + Send> = match kind {
                    Kind::Sma => Box::new(Sma::new(n)),
                    Kind::Ema => Box::new(Ema::new(n)),
                    Kind::Lwma => Box::new(Lwma::new(n)),
                    Kind::Aema => Box::new(Aema::new(n)),
                };
                (format!("{prefix}#{i}"), visible, avg)
            })
            .collect();
        Self { lines, last_price: f64::NAN, interval_ns }
    }
}

impl Module for MaLines {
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
        for (name, visible, avg) in &mut self.lines {
            let v = if *visible { avg.update(self.last_price) } else { f64::NAN };
            point(out, name, v);
        }
    }
}
