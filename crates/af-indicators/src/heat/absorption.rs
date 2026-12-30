
use std::collections::HashMap;

use crate::heat::host::{point, Module, Out};

#[derive(Debug, Clone, Copy)]
pub struct Trade {
    pub time_ns: i64,
    pub price: i32,
    pub size: i32,
    pub bid_aggressor: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct AbsorptionSettings {
    pub min_size: i32,
    pub window_ns: i64,
    pub aggressor_matters: bool,
    pub same_price: bool,
    pub v123: bool,
}

impl Default for AbsorptionSettings {
    fn default() -> Self {
        Self { min_size: 100, window_ns: 10_000_000, aggressor_matters: true, same_price: true, v123: false }
    }
}

fn walk(trades: &[Trade], list: &[usize], s: &AbsorptionSettings, same_price: bool, marked: &mut [bool]) {
    let (mut chain, mut total) = (Vec::new(), 0i32);
    for (i, &first) in list.iter().enumerate() {
        let price = trades[first].price;
        let end = trades[first].time_ns + s.window_ns;
        chain.push(first);
        total = trades[first].size;
        for (j, &k) in list.iter().enumerate().skip(i + 1) {
            let fits = !same_price || trades[k].price == price;
            if trades[k].time_ns > end {
                if total >= s.min_size {
                    chain.iter().filter(|&&m| !same_price || trades[m].price == price).for_each(|&m| marked[m] = true);
                }
                chain.clear();
                break;
            }
            if fits {
                chain.push(k);
                total = total.wrapping_add(trades[k].size);
            }
            if j == list.len() - 1 {
                if total >= s.min_size {
                    chain.iter().filter(|&&m| !same_price || trades[m].price == price).for_each(|&m| marked[m] = true);
                }
                return;
            }
        }
    }
    if total >= s.min_size {
        if let Some(&m) = chain.first() {
            marked[m] = true;
        }
    }
}

fn lists(trades: &[Trade], s: &AbsorptionSettings) -> Vec<Vec<usize>> {
    let mut prices: Vec<i32> = Vec::new();
    if s.v123 && s.same_price {
        prices = trades.iter().map(|t| t.price).collect();
        prices.sort_unstable();
        prices.dedup();
    }
    let groups: Vec<Option<i32>> = if prices.is_empty() { vec![None] } else { prices.into_iter().map(Some).collect() };
    let mut out = Vec::new();
    for group in groups {
        let side = |buy: bool| {
            (0..trades.len())
                .filter(|&i| trades[i].bid_aggressor == buy && trades[i].size > 0)
                .filter(|&i| group.is_none_or(|p| trades[i].price == p))
                .collect::<Vec<_>>()
        };
        let (mut buys, sells) = (side(true), side(false));
        if s.aggressor_matters {
            out.push(buys);
            out.push(sells);
        } else {
            buys.extend(sells);
            buys.sort_by_key(|&i| trades[i].time_ns);
            out.push(buys);
        }
    }
    out
}

pub fn mark(trades: &[Trade], s: &AbsorptionSettings) -> Vec<bool> {
    let mut marked = vec![false; trades.len()];
    for list in lists(trades, s) {
        walk(trades, &list, s, !s.v123 && s.same_price, &mut marked);
    }
    marked
}

pub fn chain_sizes(trades: &[Trade], window_ns: i64) -> Vec<i32> {
    let (mut out, mut total, mut end) = (Vec::new(), 0i32, 0i64);
    for t in trades {
        if total > 0 && t.time_ns <= end {
            total = total.wrapping_add(t.size);
        } else {
            if total > 0 {
                out.push(total);
            }
            end = t.time_ns + window_ns;
            total = t.size;
        }
    }
    if total > 0 {
        out.push(total);
    }
    out
}

pub fn auto_min_size(sizes: &[i32], deviations: f64) -> Option<f64> {
    let n = sizes.len() as f64;
    let mean = sizes.iter().map(|&x| f64::from(x)).sum::<f64>() / n;
    let variance = sizes.iter().map(|&x| (f64::from(x) - mean).powi(2)).sum::<f64>() / n;
    (n > 0.0).then(|| mean + variance.sqrt() * deviations)
}

#[derive(Default)]
pub struct Absorption {
    settings: AbsorptionSettings,
    lists: HashMap<(Option<i32>, Option<bool>), Vec<(Trade, bool)>>,
    now: i64,
}

impl Absorption {
    pub fn new(settings: AbsorptionSettings) -> Self {
        Self { settings, ..Self::default() }
    }

    pub fn trade(&mut self, trade: Trade) -> Vec<Trade> {
        let s = self.settings;
        let key = (
            (s.v123 && s.same_price).then_some(trade.price),
            s.aggressor_matters.then_some(trade.bid_aggressor),
        );
        let list = self.lists.entry(key).or_default();
        if let Some(previous) = list.last().map(|(t, _)| t.time_ns) {
            list.retain(|(t, _)| t.time_ns >= previous - s.window_ns);
        }
        list.push((trade, false));
        let trades: Vec<Trade> = list.iter().map(|r| r.0).collect();
        let order: Vec<usize> = (0..trades.len()).collect();
        let mut marked = vec![false; trades.len()];
        walk(&trades, &order, &s, !s.v123 && s.same_price, &mut marked);
        list.iter_mut()
            .zip(marked)
            .filter_map(|((t, done), hit)| {
                let new = hit && !*done;
                *done |= hit;
                new.then_some(*t)
            })
            .collect()
    }
}

impl Module for Absorption {
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_price_scale(&self) -> bool {
        true
    }
    fn on_time(&mut self, now_ns: i64) {
        self.now = now_ns;
    }
    fn on_aggressor_trade(&mut self, price: f64, size: i32, bid_aggressor: bool, out: &mut Out) {
        if size <= 0 {
            return;
        }
        for t in self.trade(Trade { time_ns: self.now, price: price as i32, size, bid_aggressor }) {
            let side = if t.bid_aggressor { "absorption.buy" } else { "absorption.sell" };
            point(out, side, f64::from(t.price));
        }
    }
}
