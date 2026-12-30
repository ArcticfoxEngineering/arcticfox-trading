
use std::collections::VecDeque;

use crate::heat::host::{point, Module, Out};

fn vwap_points(out: &mut Out, names: [&str; 5], vwap: f64, offset: f64, multiplier: f64) {
    point(out, names[0], vwap);
    point(out, names[1], vwap - multiplier * offset);
    point(out, names[2], vwap + multiplier * offset);
    point(out, names[3], vwap - multiplier * 2.0 * offset);
    point(out, names[4], vwap + multiplier * 2.0 * offset);
}

pub struct Vwap {
    sum_price_volume: f64,
    sum_volume: f64,
    variance: f64,
    vwap: f64,
    offset: f64,
    multiplier: f64,
    reset_seconds: i64,
    reset_stamps: Vec<i64>,
    previous_second: i64,
}

impl Vwap {
    pub fn new(multiplier: f64, reset_seconds: i64, reset_stamps: Vec<i64>) -> Self {
        Self {
            sum_price_volume: 0.0,
            sum_volume: 0.0,
            variance: 0.0,
            vwap: 0.0,
            offset: 0.0,
            multiplier,
            reset_seconds,
            reset_stamps,
            previous_second: 0,
        }
    }

    fn clear(&mut self) {
        self.sum_price_volume = 0.0;
        self.sum_volume = 0.0;
        self.variance = 0.0;
    }

    pub fn on_time_of_day(&mut self, seconds_of_day: i64) {
        let previous = self.previous_second;
        if self.reset_stamps.iter().any(|&s| seconds_of_day >= s && previous < s) {
            self.clear();
        }
        self.previous_second = seconds_of_day;
    }
}

impl Module for Vwap {
    fn interval_ns(&self) -> Option<i64> {
        Some(if self.reset_seconds == 0 { 1_000_000_000 } else { self.reset_seconds.saturating_mul(1_000_000_000) })
    }
    fn on_price_scale(&self) -> bool {
        true
    }
    fn on_trade(&mut self, price: f64, size: i32, out: &mut Out) {
        if price.is_nan() || price == 0.0 {
            return;
        }
        let size = f64::from(size);
        self.sum_volume += size;
        self.sum_price_volume += price * size;
        if self.sum_volume == 0.0 {
            self.vwap = 0.0;
            self.offset = 0.0;
        } else {
            self.vwap = self.sum_price_volume / self.sum_volume;
            self.variance += (price - self.vwap).powi(2) * size;
            self.offset = (self.variance / self.sum_volume).sqrt();
        }
        let names = ["VWAP", "VWAPstdvM1", "VWAPstdvP1", "VWAPstdvM2", "VWAPstdvP2"];
        vwap_points(out, names, self.vwap, self.offset, self.multiplier);
    }
    fn on_interval(&mut self, _out: &mut Out) {
        if self.reset_seconds > 0 {
            self.clear();
        }
    }
}

pub struct MovingVwap {
    trades: VecDeque<(f64, f64)>,
    variance: f64,
    multiplier: f64,
    trade_count: usize,
}

impl MovingVwap {
    pub fn new(multiplier: f64, trade_count: usize) -> Self {
        Self { trades: VecDeque::new(), variance: 0.0, multiplier, trade_count }
    }
}

impl Module for MovingVwap {
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_price_scale(&self) -> bool {
        true
    }
    fn on_trade(&mut self, price: f64, size: i32, out: &mut Out) {
        if price.is_nan() {
            return;
        }
        let size = f64::from(size);
        self.trades.push_back((price, size));
        if self.trades.len() > self.trade_count {
            self.trades.pop_front();
        }
        let (mut volume, mut price_volume) = (0.0, 0.0);
        for &(p, s) in &self.trades {
            volume += s;
            price_volume += s * p;
        }
        let vwap = if volume > 0.0 && price_volume > 0.0 { price_volume / volume } else { price };
        self.variance += (price - vwap).powi(2) * size;
        let offset = (self.variance / volume).sqrt();
        let names = ["MovingVWAP", "MovingVWAPstdvM1", "MovingVWAPstdvP1", "MovingVWAPstdvM2", "MovingVWAPstdvP2"];
        vwap_points(out, names, vwap, offset, self.multiplier);
    }
}

pub struct ValueArea {
    profile: Vec<(f64, i32)>,
    total: f64,
    percent: f64,
}

impl ValueArea {
    pub fn new(percent: f64) -> Self {
        Self { profile: Vec::new(), total: 0.0, percent }
    }
}

impl Module for ValueArea {
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_price_scale(&self) -> bool {
        true
    }
    fn on_trade(&mut self, price: f64, size: i32, out: &mut Out) {
        if price.is_nan() {
            return;
        }
        self.total += f64::from(size);
        match self.profile.binary_search_by(|e| e.0.total_cmp(&price)) {
            Ok(i) => self.profile[i].1 = self.profile[i].1.wrapping_add(size),
            Err(i) => self.profile.insert(i, (price, size)),
        }
        let target = self.total * self.percent / 100.0;
        let mut poc_volume = 0;
        let mut poc = self.profile.binary_search_by(|e| e.0.total_cmp(&price)).unwrap_or(0);
        for (i, &(_, v)) in self.profile.iter().enumerate() {
            if v > poc_volume {
                poc_volume = v;
                poc = i;
            }
        }
        let len = self.profile.len() as i64;
        let (mut high, mut low) = (poc as i64, poc as i64);
        let mut covered = f64::from(poc_volume);
        if len > 1 {
            while covered < target && (high < len - 1 || low > 0) {
                high += 1;
                low -= 1;
                if high < len {
                    covered += f64::from(self.profile[high as usize].1);
                }
                if low > -1 {
                    covered += f64::from(self.profile[low as usize].1);
                }
            }
        }
        point(out, "POC", self.profile[poc].0);
        point(out, "VAH", self.profile[high.min(len - 1) as usize].0);
        point(out, "VAL", self.profile[low.max(0) as usize].0);
    }
}
