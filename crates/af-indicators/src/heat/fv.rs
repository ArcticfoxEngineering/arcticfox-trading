
use std::collections::{BTreeMap, VecDeque};

pub type Events = Vec<(&'static str, f64)>;


#[derive(Debug, Clone, Copy)]
pub struct BlockSettings {
    pub combine: bool,
    pub levels: [i64; 3],
}

impl Default for BlockSettings {
    fn default() -> Self {
        Self { combine: true, levels: [50, 100, 150] }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    pub update: bool,
    pub buy: bool,
    pub price: f64,
    pub size: i64,
}

#[derive(Default)]
pub struct BlockOrders {
    pub settings: BlockSettings,
    size: i64,
    pending: bool,
    level: u8,
    combined: i64,
    previous: Option<(bool, f64)>,
    rows: usize,
}

impl BlockOrders {
    pub fn new(settings: BlockSettings) -> Self {
        Self { settings, ..Self::default() }
    }

    pub fn trade(&mut self, price: f64, size: i32, buy: bool, execution_end: bool) -> (Option<Block>, Option<u8>) {
        if !execution_end {
            self.size += i64::from(size);
            if self.size >= self.settings.levels[0] {
                self.level = 1;
                self.pending = true;
                if self.size >= self.settings.levels[1] && self.size < self.settings.levels[2] {
                    self.level = 2;
                }
                if self.size >= self.settings.levels[2] {
                    self.level = 3;
                }
            }
            return (None, None);
        }
        let mut row = None;
        if !self.settings.combine {
            row = Some(Block { update: false, buy, price, size: self.size });
        } else if let Some((was_buy, was_price)) = self.previous {
            if buy == was_buy && price == was_price {
                self.combined += self.size;
                let update = self.rows > 0;
                row = Some(Block { update, buy, price, size: if update { self.combined } else { self.size } });
            } else {
                self.combined = self.size;
                row = Some(Block { update: false, buy, price, size: self.size });
            }
        }
        if row.is_some_and(|r| !r.update) {
            self.rows += 1;
        }
        let sound = std::mem::take(&mut self.pending).then_some(self.level);
        self.size = 0;
        self.previous = Some((buy, price));
        (row, sound)
    }
}


#[derive(Debug, Clone, Copy)]
pub struct AbsSettings {
    pub size: i64,
    pub stacked: bool,
    pub levels: i32,
}

impl Default for AbsSettings {
    fn default() -> Self {
        Self { size: 5000, stacked: false, levels: 3 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AbsSignal {
    pub buy: bool,
    pub price: i64,
    pub label: String,
}

fn percent_label(bid: i64, ask: i64) -> String {
    let (ratio, side) = if ask > bid { (ask as f64 / bid as f64, "A") } else { (bid as f64 / ask as f64, "B") };
    let v = ratio * 100.0 - 100.0;
    let text = if v.is_nan() {
        "NaN".to_string()
    } else if v.is_infinite() {
        "Infinity".to_string()
    } else {
        format!("{:.0}", v.round())
    };
    format!("{text}% {side}")
}

#[derive(Default)]
pub struct AbsAlert {
    pub settings: AbsSettings,
    bid: BTreeMap<i64, i64>,
    ask: BTreeMap<i64, i64>,
    run: Vec<i64>,
}

impl AbsAlert {
    pub fn new(settings: AbsSettings) -> Self {
        Self { settings, ..Self::default() }
    }

    fn clear(&mut self) {
        self.bid.clear();
        self.ask.clear();
        self.run.clear();
    }

    fn add(&mut self, buy: bool, price: i64, size: i64) -> bool {
        if size == 0 {
            return false;
        }
        let book = if buy { &mut self.ask } else { &mut self.bid };
        let total = book.entry(price).or_insert(0);
        *total += size;
        let total = *total;
        let threshold = self.settings.size;
        if !self.settings.stacked {
            return total >= threshold;
        }
        if total < threshold {
            return false;
        }
        let ordered: Vec<(i64, i64)> = if buy {
            self.ask.iter().map(|(&p, &s)| (p, s)).collect()
        } else {
            self.bid.iter().rev().map(|(&p, &s)| (p, s)).collect()
        };
        let Some(start) = (1..ordered.len()).find(|&i| ordered[i].1 >= threshold) else { return false };
        if ordered[start].0 <= 0 {
            return false;
        }
        self.run.clear();
        self.run.push(ordered[start].0);
        for k in 1..self.settings.levels.max(1) as usize {
            match ordered.get(start + k) {
                Some(&(p, s)) if s >= threshold => self.run.push(p),
                _ => return false,
            }
        }
        true
    }

    pub fn trade(&mut self, price: f64, size: i32, buy: bool) -> Option<AbsSignal> {
        let price = (price + 0.5).floor() as i64;
        if !self.add(buy, price, i64::from(size)) {
            return None;
        }
        if self.settings.stacked {
            let sum = |book: &BTreeMap<i64, i64>| self.run.iter().map(|p| book.get(p).copied().unwrap_or(0)).sum::<i64>();
            let (bid, ask) = (sum(&self.bid), sum(&self.ask));
            let signal = AbsSignal { buy, price: self.run[self.run.len() / 2], label: percent_label(bid, ask) };
            self.clear();
            Some(signal)
        } else {
            let book = if buy { &self.ask } else { &self.bid };
            let excess = book.get(&price).copied().unwrap_or(0) - self.settings.size;
            let at = |book: &BTreeMap<i64, i64>| book.get(&price).copied().unwrap_or(1);
            let label = percent_label(at(&self.bid), at(&self.ask));
            self.clear();
            self.add(buy, price, excess);
            Some(AbsSignal { buy, price, label })
        }
    }
}


#[derive(Debug, Clone, Copy)]
pub struct CvdSettings {
    pub ratio: i32,
    pub reset: bool,
    pub reset_volume: i64,
    pub max_percent: i32,
    pub min_percent: i32,
}

impl Default for CvdSettings {
    fn default() -> Self {
        Self { ratio: 150, reset: true, reset_volume: 1000, max_percent: 80, min_percent: 10 }
    }
}

#[derive(Default)]
pub struct CvdVolume {
    pub settings: CvdSettings,
    buy: i64,
    sell: i64,
    bought: bool,
    sold: bool,
}

impl CvdVolume {
    pub fn new(settings: CvdSettings) -> Self {
        Self { settings, ..Self::default() }
    }

    fn lopsided(&self, buy: bool) -> bool {
        let s = &self.settings;
        let part = |v: i64| if v == 0 { f64::NAN } else { v as f64 };
        let (b, a) = (part(self.buy), part(self.sell));
        let base = s.reset_volume as f64;
        let total = b + a;
        if !(total >= base * (f64::from(s.min_percent) / 100.0) && total <= base * (f64::from(s.max_percent) / 100.0)) {
            return false;
        }
        (if buy { b / a } else { a / b }) * 100.0 > f64::from(s.ratio)
    }

    pub fn trade(&mut self, price: f64, size: i32, buy: bool, out: &mut Events) {
        if self.settings.reset && self.buy + self.sell >= self.settings.reset_volume {
            *self = Self::new(self.settings);
        }
        if buy {
            self.buy += i64::from(size);
        } else {
            self.sell += i64::from(size);
        }
        out.push(("cvd.buy", self.buy as f64));
        out.push(("cvd.sell", self.sell as f64));
        if self.lopsided(true) {
            if !self.bought {
                out.push(("cvd.buy_alert", price));
            }
            self.bought = true;
        } else if self.lopsided(false) {
            if !self.sold {
                out.push(("cvd.sell_alert", price));
            }
            self.sold = true;
        }
    }
}


#[derive(Debug, Clone, Copy)]
pub struct ImbalanceSettings {
    pub from_tick: i32,
    pub to_tick: i32,
    pub percent: i32,
}

impl Default for ImbalanceSettings {
    fn default() -> Self {
        Self { from_tick: 1, to_tick: 3, percent: 100 }
    }
}

const IMBALANCE_STEP_NS: i64 = 500_000_000;
const IMBALANCE_QUIET_MS: i64 = 2000;

#[derive(Default)]
pub struct Imbalance {
    pub settings: ImbalanceSettings,
    book: [BTreeMap<i32, i64>; 2],
    best_bid: i32,
    best_ask: i32,
    now: i64,
    next: Option<i64>,
    shown: f64,
    ask_mark: (i32, i64),
    bid_mark: (i32, i64),
}

impl Imbalance {
    pub fn new(settings: ImbalanceSettings) -> Self {
        Self { settings, ..Self::default() }
    }

    pub fn time(&mut self, now_ns: i64) {
        self.now = now_ns;
    }

    pub fn depth(&mut self, is_bid: bool, price: i32, size: i32) {
        let side = &mut self.book[usize::from(!is_bid)];
        if size == 0 {
            side.remove(&price);
        } else {
            side.insert(price, i64::from(size));
        }
    }

    fn volume(&self, is_bid: bool) -> i64 {
        let book = &self.book[usize::from(!is_bid)];
        let best = if is_bid { book.keys().next_back() } else { book.keys().next() };
        let Some(&best) = best else { return 0 };
        let mut sum = 0i32;
        for k in self.settings.from_tick..=self.settings.to_tick {
            let Some(&v) = book.get(&(best + if is_bid { -k } else { k })) else { return -1 };
            sum = sum.wrapping_add(v as i32);
        }
        i64::from(sum)
    }

    fn check(&mut self, negative: bool, large: i64, small: i64, out: &mut Events) -> bool {
        if large == 0 || small == 0 || large <= small {
            return false;
        }
        let percent = ((large - small) as f64 / small as f64 * 100.0 + 0.5).floor();
        out.push(("imbalance.line", if negative { -percent } else { percent }));
        if percent >= f64::from(self.settings.percent) && self.shown != percent {
            self.shown = percent;
            return true;
        }
        false
    }

    pub fn bbo(&mut self, bid: i32, ask: i32, out: &mut Events) {
        (self.best_bid, self.best_ask) = (bid, ask);
        if self.now == 0 {
            return;
        }
        let Some(next) = self.next else {
            self.next = Some(IMBALANCE_STEP_NS * (1 + self.now / IMBALANCE_STEP_NS));
            return;
        };
        if self.now <= next {
            return;
        }
        self.next = Some(next + IMBALANCE_STEP_NS);
        let (bids, asks) = (self.volume(true), self.volume(false));
        if bids == -1 || asks == -1 {
            return;
        }
        let ms = self.now / 1_000_000;
        if self.check(true, bids, asks, out) && self.ask_mark.0 != self.best_ask && ms - self.ask_mark.1 >= IMBALANCE_QUIET_MS {
            out.push(("imbalance.sell", f64::from(self.best_ask)));
            self.ask_mark = (self.best_ask, ms);
        }
        if self.check(false, asks, bids, out) && self.bid_mark.0 != self.best_bid && ms - self.bid_mark.1 >= IMBALANCE_QUIET_MS {
            out.push(("imbalance.buy", f64::from(self.best_bid)));
            self.bid_mark = (self.best_bid, ms);
        }
    }
}


#[derive(Clone)]
struct Bar {
    open: f64,
    close: f64,
    high: f64,
    low: f64,
    bought: i64,
    sold: i64,
    cells: BTreeMap<i64, (i64, i64)>,
}

impl Bar {
    fn new(price: f64) -> Self {
        Self { open: price, close: price, high: price, low: price, bought: 0, sold: 0, cells: BTreeMap::new() }
    }

    fn add(&mut self, buy: bool, size: i64, price: f64) {
        if self.open.is_nan() {
            (self.open, self.high, self.low) = (price, price, price);
        }
        self.high = self.high.max(price);
        self.low = self.low.min(price);
        self.close = price;
        let cell = self.cells.entry(price as i64).or_default();
        if buy {
            self.bought += size;
            cell.0 += size;
        } else {
            self.sold += size;
            cell.1 += size;
        }
    }

    fn takes(&self, price: f64, range: i32) -> bool {
        (self.high - self.low).abs() < f64::from(range) || !(price > self.high) && !(price < self.low)
    }
}


#[derive(Debug, Clone, Copy)]
pub struct RangeSettings {
    pub ticks: i32,
    pub inclusive: bool,
}

impl Default for RangeSettings {
    fn default() -> Self {
        Self { ticks: 6, inclusive: true }
    }
}

pub struct FpRangeBars {
    pub settings: RangeSettings,
    bar: Bar,
}

impl FpRangeBars {
    pub fn new(settings: RangeSettings) -> Self {
        Self { settings, bar: Bar::new(f64::NAN) }
    }

    fn lines(&self, out: &mut Events) {
        if self.bar.close >= self.bar.open {
            out.push(("range.up_high", self.bar.high));
            out.push(("range.up_low", self.bar.low));
        } else {
            out.push(("range.down_high", self.bar.high));
            out.push(("range.down_low", self.bar.low));
        }
    }

    pub fn trade(&mut self, price: f64, size: i32, buy: bool, out: &mut Events) {
        if size == 0 {
            return;
        }
        let price = (price + 0.5).floor();
        let range = self.settings.ticks - i32::from(!self.settings.inclusive);
        if !self.bar.takes(price, range) {
            if !self.settings.inclusive {
                self.bar.add(buy, 0, price);
            }
            self.lines(out);
            self.bar = Bar::new(self.bar.close);
        }
        self.bar.add(buy, i64::from(size), price);
    }

    pub fn interval(&mut self, out: &mut Events) {
        self.lines(out);
    }
}


#[derive(Debug, Clone, Copy)]
pub struct MphSettings {
    pub ticks: i32,
    pub count: i32,
    pub percent: i32,
    pub filter: bool,
    pub large_min: i64,
    pub small_min: i64,
}

impl Default for MphSettings {
    fn default() -> Self {
        Self { ticks: 6, count: 2, percent: 200, filter: false, large_min: 100, small_min: 50 }
    }
}

pub struct MphAlert {
    pub settings: MphSettings,
    bar: Bar,
}

impl MphAlert {
    pub fn new(settings: MphSettings) -> Self {
        Self { settings, bar: Bar::new(f64::NAN) }
    }

    fn close(&self, out: &mut Events) {
        let s = &self.settings;
        let up = self.bar.bought - self.bar.sold >= 0;
        let mut found = Vec::new();
        for (&price, &(_, sell)) in &self.bar.cells {
            let Some(&(buy, _)) = self.bar.cells.get(&(price + 1)) else { continue };
            let (large, small) = if up { (buy, sell) } else { (sell, buy) };
            let imbalanced = if small > 0 { large as f64 / small as f64 * 100.0 >= f64::from(s.percent) } else { large > 0 };
            if imbalanced && (!s.filter || large >= s.large_min && small >= s.small_min) {
                found.push(if up { price + 1 } else { price });
            }
        }
        if (found.len() as i32) < s.count {
            return;
        }
        for price in found {
            out.push(("mph.price", price as f64));
        }
        if up {
            out.push(("mph.buy", self.bar.high));
        } else {
            out.push(("mph.sell", self.bar.low));
        }
    }

    pub fn trade(&mut self, price: f64, size: i32, buy: bool, out: &mut Events) {
        if size == 0 {
            return;
        }
        let price = (price + 0.5).floor();
        if !self.bar.takes(price, self.settings.ticks) {
            self.close(out);
            self.bar = Bar::new(self.bar.close);
        }
        self.bar.add(buy, i64::from(size), price);
    }
}


#[derive(Debug, Clone, Copy)]
pub struct PaceSettings {
    pub step_ns: i64,
    pub average_minutes: i32,
    pub alert_volume: i32,
}

impl Default for PaceSettings {
    fn default() -> Self {
        Self { step_ns: 1_000_000_000, average_minutes: 1, alert_volume: 100 }
    }
}

pub struct PaceOfTape {
    pub settings: PaceSettings,
    volume: i32,
    now: i64,
    next: Option<i64>,
    recent: VecDeque<i32>,
}

impl PaceOfTape {
    pub fn new(settings: PaceSettings) -> Self {
        Self { settings, volume: 0, now: 0, next: None, recent: VecDeque::new() }
    }

    pub fn time(&mut self, now_ns: i64) {
        self.now = now_ns;
    }

    pub fn trade(&mut self, size: i32, out: &mut Events) {
        self.volume = self.volume.wrapping_add(size);
        let step = self.settings.step_ns.max(1);
        let Some(next) = self.next else {
            self.next = Some(step * (1 + self.now / step));
            return;
        };
        if self.now <= next {
            return;
        }
        self.next = Some(next + step);
        out.push(("pot", f64::from(self.volume)));
        if self.volume >= self.settings.alert_volume {
            out.push(("pot.alert", f64::from(self.volume)));
        }
        let span = (i64::from(self.settings.average_minutes) * 60 / (step / 1_000_000_000).max(1)).max(1) as usize;
        if self.recent.len() >= span {
            self.recent.pop_front();
        }
        self.recent.push_back(self.volume);
        let sum: f64 = self.recent.iter().map(|&v| f64::from(v)).sum();
        out.push(("pot.avg", sum / self.recent.len() as f64));
        self.volume = 0;
    }
}


use crate::heat::explorer::Exec;
use crate::heat::host::{point, Module, Out};

fn forward(events: Events, out: &mut Out) {
    for (name, v) in events {
        let name = match name {
            "cvd.buy_alert" => "cvd.buy_alert.price",
            "cvd.sell_alert" => "cvd.sell_alert.price",
            "imbalance.buy" => "imbalance.buy.price",
            "imbalance.sell" => "imbalance.sell.price",
            "range.up_high" => "range.up_high.price",
            "range.up_low" => "range.up_low.price",
            "range.down_high" => "range.down_high.price",
            "range.down_low" => "range.down_low.price",
            "mph.buy" => "mph.buy.price",
            "mph.sell" => "mph.sell.price",
            "mph.price" => "mph.level.price",
            other => other,
        };
        point(out, name, v);
    }
}

macro_rules! adapter_defaults {
    () => {
        fn on_price_scale(&self) -> bool {
            false
        }
        fn on_depth(&mut self, _is_bid: bool, _price: i32, _size: i32) {}
    };
}

#[derive(Default)]
pub struct BlockModule {
    alert: BlockOrders,
    held: Option<(f64, bool, String)>,
}

impl BlockModule {
    pub fn new(settings: BlockSettings) -> Self {
        Self { alert: BlockOrders::new(settings), held: None }
    }
}

impl Module for BlockModule {
    adapter_defaults!();
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        if let Some((price, buy, id)) = &self.held {
            if id != e.aggressor_id {
                if let (Some(r), _) = self.alert.trade(*price, 0, *buy, true) {
                    point(out, if r.buy { "block.buy" } else { "block.sell" }, r.size as f64);
                    point(out, "block.price", r.price);
                }
            }
        }
        self.alert.trade(f64::from(e.price), e.size, e.bid_aggressor, false);
        self.held = Some((f64::from(e.price), e.bid_aggressor, e.aggressor_id.to_string()));
    }
}

#[derive(Default)]
pub struct AbsModule(pub AbsAlert);

impl Module for AbsModule {
    adapter_defaults!();
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        if let Some(s) = self.0.trade(f64::from(e.price), e.size, e.bid_aggressor) {
            point(out, if s.buy { "absorption_fv.buy.price" } else { "absorption_fv.sell.price" }, s.price as f64);
        }
    }
}

#[derive(Default)]
pub struct CvdModule(pub CvdVolume);

impl Module for CvdModule {
    adapter_defaults!();
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        let mut events = Events::new();
        self.0.trade(f64::from(e.price), e.size, e.bid_aggressor, &mut events);
        forward(events, out);
    }
}

#[derive(Default)]
pub struct ImbalanceModule {
    pub alert: Imbalance,
    pending: Events,
}

impl Module for ImbalanceModule {
    fn interval_ns(&self) -> Option<i64> {
        Some(100_000_000)
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_time(&mut self, now_ns: i64) {
        self.alert.time(now_ns);
    }
    fn on_depth(&mut self, is_bid: bool, price: i32, size: i32) {
        self.alert.depth(is_bid, price, size);
    }
    fn on_bbo(&mut self, bid: i32, ask: i32) {
        self.alert.bbo(bid, ask, &mut self.pending);
    }
    fn on_depth_event(&mut self, out: &mut Out) {
        forward(std::mem::take(&mut self.pending), out);
    }
}

pub struct RangeModule(pub FpRangeBars);

impl Module for RangeModule {
    adapter_defaults!();
    fn interval_ns(&self) -> Option<i64> {
        Some(1_000_000_000)
    }
    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        let mut events = Events::new();
        self.0.trade(f64::from(e.price), e.size, e.bid_aggressor, &mut events);
        forward(events, out);
    }
    fn on_interval(&mut self, out: &mut Out) {
        let mut events = Events::new();
        self.0.interval(&mut events);
        events.retain(|e| !e.1.is_nan());
        forward(events, out);
    }
}

pub struct MphModule(pub MphAlert);

impl Module for MphModule {
    adapter_defaults!();
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        let mut events = Events::new();
        self.0.trade(f64::from(e.price), e.size, e.bid_aggressor, &mut events);
        forward(events, out);
    }
}

pub struct PaceModule(pub PaceOfTape);

impl Module for PaceModule {
    adapter_defaults!();
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_time(&mut self, now_ns: i64) {
        self.0.time(now_ns);
    }
    fn on_trade(&mut self, _price: f64, size: i32, out: &mut Out) {
        let mut events = Events::new();
        self.0.trade(size, &mut events);
        forward(events, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_module_keeps_the_size_of_every_fill() {
        let mut m = BlockModule::default();
        let mut out = Out::new();
        let exec = |id, size| Exec {
            price: 4000,
            size,
            bid_aggressor: true,
            aggressor_id: id,
            passive_id: "",
            execution_start: false,
            execution_end: false,
        };
        for (id, size) in [("a", 1), ("b", 200), ("c", 30), ("c", 40), ("d", 1)] {
            m.on_exec(&exec(id, size), &mut out);
        }
        let sizes: Vec<f64> = out.iter().filter(|p| p.0 == "block.buy").map(|p| p.1).collect();
        assert_eq!(sizes, [200.0, 270.0]);
    }
}
