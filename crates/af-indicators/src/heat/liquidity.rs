
use std::collections::BTreeMap;

use crate::heat::host::{point, Module, Out};

const INTERVAL_NS: i64 = 500_000_000;

#[derive(Debug, Clone, Copy)]
pub struct LiquiditySettings {
    pub change_from: i32,
    pub change_to: i32,
    pub change_size: i32,
    pub absolute_from: i32,
    pub absolute_to: i32,
    pub absolute_size: i32,
    pub average_from: i32,
    pub average_to: i32,
    pub volume_window_s: i32,
}

impl Default for LiquiditySettings {
    fn default() -> Self {
        Self {
            change_from: 20,
            change_to: 80,
            change_size: 300,
            absolute_from: 1,
            absolute_to: 10,
            absolute_size: 500,
            average_from: 1,
            average_to: 10,
            volume_window_s: 10,
        }
    }
}

#[derive(Default)]
struct Levels {
    sizes: BTreeMap<i32, i32>,
    bounds: Option<(i32, i32)>,
}

impl Levels {
    fn set(&mut self, price: i32, size: i32) -> i32 {
        let (mut lo, mut hi) = self.bounds.unwrap_or((price, price));
        if price > hi {
            hi = price.saturating_add(1000i32.min(i32::MAX.saturating_sub(price).saturating_sub(1)));
        }
        if price < lo {
            lo = price.saturating_sub(1000).max(0);
        }
        self.bounds = Some((lo, hi));
        if size <= 0 {
            self.sizes.remove(&price).unwrap_or(0)
        } else {
            self.sizes.insert(price, size).unwrap_or(0)
        }
    }

    fn average(&self, from: i32, to: i32) -> f64 {
        let Some((lo, hi)) = self.bounds else { return 0.0 };
        if from > hi || to < lo {
            return 0.0;
        }
        let (from, to) = (from.clamp(lo, hi), to.clamp(lo, hi));
        if from > to {
            return 0.0;
        }
        let sum: i64 = self.sizes.range(from..=to).map(|e| i64::from(*e.1)).sum();
        sum as f64 / (i64::from(to) - i64::from(from) + 1) as f64
    }
}

#[derive(Default)]
pub struct Liquidity {
    settings: LiquiditySettings,
    bids: Levels,
    asks: Levels,
    marked: Vec<i32>,
    bought: i32,
    sold: i32,
    volume: BTreeMap<i64, (f64, f64)>,
    now: i64,
    pending: Out,
}

impl Liquidity {
    pub fn new(settings: LiquiditySettings) -> Self {
        Self { settings, ..Self::default() }
    }

    pub fn depth(&mut self, is_bid: bool, price: i32, size: i32) {
        let side = if is_bid { &mut self.bids } else { &mut self.asks };
        let before = side.set(price, size);
        let (Some((&bid, _)), Some((&ask, _))) =
            (self.bids.sizes.last_key_value(), self.asks.sizes.first_key_value())
        else {
            return;
        };
        let s = self.settings;
        if f64::from(size) < f64::from(s.absolute_size) * 0.9 {
            self.marked.retain(|&p| p != price);
        }
        let within = |from: i32, to: i32| {
            (price >= ask.saturating_add(from) && price <= ask.saturating_add(to))
                || (price <= bid.saturating_sub(from) && price >= bid.saturating_sub(to))
        };
        let side = if price >= ask { "ask" } else { "bid" };
        let change = size.wrapping_sub(before).wrapping_abs();
        if within(s.change_from, s.change_to) && change >= s.change_size {
            let kind = if before < size { "add" } else { "remove" };
            let name = format!("liquidity.{kind}.{side}");
            point(&mut self.pending, &format!("{name}.price"), f64::from(price));
            point(&mut self.pending, &format!("{name}.ratio"), f64::from(change as f32 / s.change_size as f32));
            let signed = if before < size { f64::from(change) } else { -f64::from(change) };
            point(&mut self.pending, &format!("{name}.size"), signed);
        }
        if within(s.absolute_from, s.absolute_to) && !self.marked.contains(&price) && size >= s.absolute_size {
            self.marked.push(price);
            if before < s.absolute_size {
                let name = format!("liquidity.level.{side}");
                point(&mut self.pending, &format!("{name}.price"), f64::from(price));
                point(&mut self.pending, &format!("{name}.ratio"), f64::from(size as f32 / s.absolute_size as f32));
                point(&mut self.pending, &format!("{name}.size"), f64::from(size));
            }
        }
    }

    pub fn trade(&mut self, size: i32, bid_aggressor: bool) {
        let volume = if bid_aggressor { &mut self.bought } else { &mut self.sold };
        *volume = volume.wrapping_add(size);
    }

    pub fn timer(&mut self, now: i64, out: &mut Out) {
        let s = self.settings;
        self.volume.insert(now, (f64::from(self.bought), f64::from(self.sold)));
        (self.bought, self.sold) = (0, 0);
        let ask = self.asks.sizes.first_key_value().map_or(0.0, |(&best, _)| {
            self.asks.average(best.saturating_add(s.average_from), best.saturating_add(s.average_to))
        });
        let bid = self.bids.sizes.last_key_value().map_or(0.0, |(&best, _)| {
            self.bids.average(best.saturating_sub(s.average_to), best.saturating_sub(s.average_from))
        });
        let cutoff = (now as f64 - f64::from(s.volume_window_s) * 1.0e9) as i64;
        self.volume = self.volume.split_off(&cutoff);
        let (buy, sell) = self.volume.values().fold((0.0, 0.0), |sum, v| (sum.0 + v.0, sum.1 + v.1));
        point(out, "liquidity.meter.ask_average", ask);
        point(out, "liquidity.meter.sell", sell);
        point(out, "liquidity.meter.buy", buy);
        point(out, "liquidity.meter.bid_average", bid);
        let value = buy / ask - sell / bid;
        if value.is_nan() {
            return;
        }
        point(out, "volatility", value);
        let name = if value < 0.0 { "price_dynamics.negative" } else { "price_dynamics.positive" };
        point(out, name, f64::from(((value * 100.0) as i32).wrapping_abs()));
    }

    pub fn drain(&mut self, out: &mut Out) {
        out.append(&mut self.pending);
    }
}

impl Module for Liquidity {
    fn interval_ns(&self) -> Option<i64> {
        Some(INTERVAL_NS)
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_depth(&mut self, is_bid: bool, price: i32, size: i32) {
        self.depth(is_bid, price, size);
    }
    fn on_depth_event(&mut self, out: &mut Out) {
        self.drain(out);
    }
    fn on_aggressor_trade(&mut self, _price: f64, size: i32, bid_aggressor: bool, _out: &mut Out) {
        self.trade(size, bid_aggressor);
    }
    fn on_time(&mut self, now_ns: i64) {
        self.now = now_ns;
    }
    fn on_interval(&mut self, out: &mut Out) {
        self.timer(self.now, out);
    }
}
