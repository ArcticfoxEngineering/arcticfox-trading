
use crate::heat::host::{point, Module, Out, JAVA_MIN_VALUE};
use crate::heat::ma::{Average, Ema};

const SECOND: i64 = 1_000_000_000;

pub struct HeikinAshi {
    candle: [f64; 4],
    candles: usize,
    last_price: f64,
    high: f64,
    low: f64,
    ticks: i64,
    interval_s: i64,
}

impl HeikinAshi {
    pub fn new(interval_s: i64) -> Self {
        Self {
            candle: [0.0; 4],
            candles: 0,
            last_price: f64::NAN,
            high: JAVA_MIN_VALUE,
            low: f64::MAX,
            ticks: 0,
            interval_s,
        }
    }

    fn emit(&self, closed: Option<[f64; 4]>, out: &mut Out) {
        for (i, name) in ["ssp.open", "ssp.high", "ssp.low", "ssp.close"].iter().enumerate() {
            if let Some(c) = closed {
                point(out, name, c[i]);
            }
            point(out, name, self.candle[i]);
        }
    }
}

impl Module for HeikinAshi {
    fn interval_ns(&self) -> Option<i64> {
        Some(SECOND)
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
        self.ticks += 1;
        let p = self.last_price;
        let mut closed = None;
        if !p.is_nan() {
            if self.candles < 2 {
                self.candle = [p; 4];
                self.candles += 1;
            } else {
                let open = self.candle[0];
                let close = (self.high + self.low + open + p) / 4.0;
                self.candle = [open, self.high.max(close.max(open)), self.low.min(close.min(open)), close];
                if self.interval_s <= self.ticks {
                    let next = (close + open) / 2.0;
                    closed = Some(self.candle);
                    self.candle = [next; 4];
                    self.candles += 1;
                    self.high = p;
                    self.low = p;
                    self.ticks = 0;
                }
            }
        }
        if self.candles > 0 {
            self.emit(closed, out);
        }
    }
}

pub struct Renko {
    low: f64,
    high: f64,
    last_box: Option<(f64, f64)>,
    last_price: f64,
    box_size: f64,
}

impl Renko {
    pub fn new(box_size: i64) -> Self {
        Self { low: 0.0, high: 0.0, last_box: None, last_price: f64::NAN, box_size: box_size as f64 }
    }
}

impl Module for Renko {
    fn interval_ns(&self) -> Option<i64> {
        Some(SECOND)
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
        let p = self.last_price;
        if !p.is_nan() {
            if self.low == 0.0 {
                self.low = p;
                self.high = p;
                self.last_box = Some((self.low, self.high));
            } else if p >= self.high + self.box_size {
                self.low = self.high;
                self.high += self.box_size;
                self.last_box = Some((self.low, self.high));
            } else if p <= self.low - self.box_size {
                self.high = self.low;
                self.low -= self.box_size;
                self.last_box = Some((self.high, self.low));
            }
        }
        if let Some((a, b)) = self.last_box {
            point(out, "ssp.slh.1", a);
            point(out, "ssp.slh.2", b);
        }
    }
}

pub struct MaZones {
    pairs: Vec<(Ema, Ema)>,
    last_price: f64,
    counter: i64,
    interval_s: i64,
}

impl MaZones {
    pub fn new(periods: [(i64, i64); 5], interval_s: i64) -> Self {
        Self {
            pairs: periods.iter().map(|&(s, l)| (Ema::new(s), Ema::new(l))).collect(),
            last_price: f64::NAN,
            counter: 1,
            interval_s,
        }
    }
}

impl Module for MaZones {
    fn interval_ns(&self) -> Option<i64> {
        Some(SECOND)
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
        let p = self.last_price;
        if p.is_nan() {
            return;
        }
        let close = self.counter >= self.interval_s;
        for (i, (short, long)) in self.pairs.iter_mut().enumerate() {
            let (s, l) = if close {
                (short.update(p), long.update(p))
            } else {
                (short.preview(p), long.preview(p))
            };
            point(out, &format!("ssp.slh.{i}.1"), s);
            point(out, &format!("ssp.slh.{i}.2"), l);
        }
        if close {
            self.counter = 1;
        }
        self.counter += 1;
    }
}
