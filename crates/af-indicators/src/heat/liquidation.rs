
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Default)]
pub struct LiquidationFilter {
    pub quote_currency: bool,
    pub threshold: f64,
    pub quote_threshold: f64,
    pub split_buy: Option<bool>,
}

impl LiquidationFilter {
    pub fn value(&self, price: f64, size: f64, is_buy: bool) -> f64 {
        let v = if self.quote_currency { size * price } else { size };
        let floor = if self.quote_currency { self.quote_threshold } else { self.threshold };
        if v < floor {
            return 0.0;
        }
        match self.split_buy {
            None => if is_buy { -v } else { v },
            Some(side) => if is_buy == side { v } else { 0.0 },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetMode {
    Sum,
    Exponential,
    Sliding,
    Standard,
}

pub struct LiquidationSum {
    mode: ResetMode,
    interval_ns: i64,
    sum: f64,
    time: i64,
    window: BTreeMap<i64, f64>,
}

impl LiquidationSum {
    pub fn new(mode: ResetMode, interval_ns: i64) -> Self {
        Self { mode, interval_ns: interval_ns.max(1), sum: 0.0, time: 0, window: BTreeMap::new() }
    }

    pub fn push(&mut self, value: f64, time_ns: i64) -> f64 {
        match self.mode {
            ResetMode::Sum => self.sum += value,
            ResetMode::Exponential => {
                if self.time == 0 {
                    self.sum = value;
                } else {
                    let rate = std::f64::consts::LN_2 / self.interval_ns as f64;
                    self.sum *= (rate * 0i64.min(self.time - time_ns) as f64).exp();
                    self.sum += value;
                }
                self.time = time_ns;
            }
            ResetMode::Sliding => {
                self.window.insert(time_ns, value);
                while let Some(first) = self.window.first_entry().filter(|e| *e.key() <= time_ns - self.interval_ns) {
                    self.sum -= first.remove();
                }
                self.sum += value;
            }
            ResetMode::Standard => {
                let start = time_ns / self.interval_ns * self.interval_ns;
                if self.time == 0 {
                    self.time = start;
                }
                if time_ns > self.time + self.interval_ns {
                    self.sum = 0.0;
                    self.time = start;
                }
                self.sum += value;
            }
        }
        self.sum
    }
}
