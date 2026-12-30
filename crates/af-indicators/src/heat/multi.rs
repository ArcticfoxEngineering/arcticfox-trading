
use std::collections::BTreeMap;

#[derive(Default)]
struct ArbSource {
    book: [BTreeMap<i32, i32>; 2],
    last_trade: Option<f64>,
    bid: i32,
    ask: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArbRow {
    pub bid: i32,
    pub ask: i32,
    pub spread: Option<i32>,
}

pub struct ArbMonitor {
    pub delta: i32,
    sources: Vec<ArbSource>,
}

impl ArbMonitor {
    pub fn new(instruments: usize, delta: i32) -> Self {
        Self { delta, sources: (0..instruments).map(|_| ArbSource::default()).collect() }
    }

    pub fn depth(&mut self, source: usize, is_bid: bool, price: i32, size: i32) {
        let book = &mut self.sources[source].book[usize::from(!is_bid)];
        if size == 0 {
            book.remove(&price);
        } else {
            book.insert(price, size);
        }
    }

    pub fn trade(&mut self, source: usize, price: f64) {
        if !price.is_nan() {
            self.sources[source].last_trade = Some(price);
        }
    }

    pub fn interval(&mut self) -> Vec<ArbRow> {
        for s in &mut self.sources {
            let Some(last) = s.last_trade else { continue };
            let last = last as i32;
            let [bids, asks] = &s.book;
            let find = |book: &BTreeMap<i32, i32>, step: i32| {
                (0..book.len() as i32)
                    .map(|i| last.wrapping_add(step * i))
                    .find(|p| book.contains_key(p))
                    .unwrap_or(0)
            };
            if !bids.is_empty() {
                s.bid = find(bids, -1);
            }
            if !asks.is_empty() {
                s.ask = find(asks, 1);
            }
        }
        let cheapest = self.sources.iter().map(|s| s.ask).min().unwrap_or(i32::MAX);
        let delta = self.delta;
        self.sources
            .iter()
            .map(|s| ArbRow {
                bid: s.bid,
                ask: s.ask,
                spread: (cheapest < s.bid.wrapping_sub(delta)).then(|| s.bid.wrapping_sub(cheapest)),
            })
            .collect()
    }
}

pub struct Overlay {
    period_ns: Option<i64>,
    next_ns: i64,
    chart_ref: f64,
    source_ref: f64,
    chart_last: f64,
    source_last: f64,
}

fn rebase(source_ref: f64, chart_ref: f64, price: f64) -> f64 {
    (price - source_ref) / source_ref * chart_ref + chart_ref
}

impl Overlay {
    pub fn new(period_ns: Option<i64>, start_ns: i64) -> Self {
        let next_ns = period_ns.map_or(i64::MAX, |p| start_ns - start_ns % p + p);
        let nan = f64::NAN;
        Self { period_ns, next_ns, chart_ref: nan, source_ref: nan, chart_last: nan, source_last: nan }
    }

    pub fn set_reference(&mut self, chart: f64, source: f64) {
        (self.chart_ref, self.source_ref) = (chart, source);
        (self.chart_last, self.source_last) = (chart, source);
    }

    pub fn chart(&mut self, price: f64) {
        if !price.is_nan() {
            self.chart_last = price;
        }
    }

    pub fn source(&mut self, price: f64) -> Option<f64> {
        let value = rebase(self.source_ref, self.chart_ref, price);
        if value.is_nan() {
            return None;
        }
        self.source_last = price;
        Some(value)
    }

    pub fn time(&mut self, now_ns: i64) -> Option<f64> {
        let period = self.period_ns?;
        if now_ns < self.next_ns {
            return None;
        }
        self.next_ns += period;
        (self.chart_ref, self.source_ref) = (self.chart_last, self.source_last);
        Some(self.chart_ref)
    }
}
