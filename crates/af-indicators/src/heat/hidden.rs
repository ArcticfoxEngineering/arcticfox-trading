
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::heat::common::HalfLifeDecaySum;

use crate::heat::explorer::Exec;
use crate::heat::host::{point, Mbo, Module, Out};

const INTERVAL_NS: i64 = 300_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    Native,
    Synthetic,
    Combined,
}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Native,
    Underflow,
    ByOrder,
}

impl Filter {
    fn shows(self, source: Source) -> bool {
        match self {
            Filter::Native => source == Source::Native,
            Filter::Synthetic => source == Source::Underflow,
            Filter::Combined => source != Source::Underflow,
        }
    }
}

enum Found {
    Grew(i32),
    Done(i32, i32),
}

struct Underflow {
    price: i32,
    room: i32,
    volume: i32,
}

impl Default for Underflow {
    fn default() -> Self {
        Self { price: 0, room: i32::MIN, volume: 0 }
    }
}

impl Underflow {
    fn trade(&mut self, price: i32, size: i32, shown: i32, min_size: i32) -> Option<Found> {
        if self.price == 0 || self.price != price {
            self.price = price;
            self.room = if shown != 0 { shown.wrapping_neg() } else { i32::MIN };
            let volume = std::mem::take(&mut self.volume);
            return (volume != 0).then_some(Found::Done(volume, price));
        }
        if self.room == 0 {
            if size <= min_size {
                return None;
            }
            self.volume = self.volume.wrapping_add(size);
        } else {
            self.room = self.room.wrapping_add(size);
            if self.room <= 0 {
                return None;
            }
            self.volume = std::mem::take(&mut self.room);
        }
        Some(Found::Grew(size))
    }
}

#[derive(Default)]
struct ByOrder {
    price: i32,
    volume: i32,
    ids: HashSet<String>,
}

impl ByOrder {
    fn trade(&mut self, price: i32, size: i32, passive_id: &str) -> Option<Found> {
        if passive_id.is_empty() {
            return None;
        }
        if self.price == 0 || self.price != price {
            self.price = price;
            let volume = std::mem::take(&mut self.volume);
            self.ids.clear();
            return (volume != 0).then_some(Found::Done(volume, price));
        }
        if !self.ids.contains(passive_id) {
            return None;
        }
        self.volume = self.volume.wrapping_add(size);
        Some(Found::Grew(size))
    }
}

#[derive(Clone, Copy)]
struct Sweep {
    volume: i32,
    last_price: i32,
    last_ns: i64,
}

#[derive(Default)]
struct Order {
    is_bid: bool,
    display: i32,
    price: i32,
    filled: i32,
    filled_at_replace: i32,
    last_price: i32,
    last_ns: i64,
    unreported: i32,
    confirmed: bool,
}

impl Order {
    fn new(is_bid: bool, price: i32, size: i32, sweep: Option<Sweep>) -> Self {
        let mut o = Self { is_bid, display: size, price, ..Self::default() };
        if let Some(s) = sweep {
            o.filled = s.volume;
            o.filled_at_replace = s.volume;
            o.unreported = s.volume;
            o.last_price = s.last_price;
            o.last_ns = s.last_ns;
        }
        o
    }

    fn fill(&mut self, now: i64, size: i32, price: i32) -> i32 {
        self.filled = self.filled.wrapping_add(size);
        self.last_ns = now;
        self.last_price = price;
        self.display = self.display.wrapping_sub(size).max(0);
        if self.confirmed {
            size.wrapping_add(std::mem::take(&mut self.unreported))
        } else {
            self.unreported = self.unreported.wrapping_add(size);
            0
        }
    }

    fn replace(&mut self, size: i32, price: i32) {
        let (before, filled_before) = (self.display, self.filled_at_replace);
        self.price = price;
        self.display = size;
        self.filled_at_replace = self.filled;
        if !self.confirmed && size > before && self.filled != filled_before {
            self.confirmed = true;
        }
    }
}

pub struct HiddenOrders {
    pub marker_size: f64,
    pub filter: Filter,
    pub finished_filter: Filter,
    pub synthetic: bool,
    pub min_size: i32,
    depth: [BTreeMap<i32, i32>; 2],
    underflow: [Underflow; 2],
    by_order: [ByOrder; 2],
    orders: HashMap<String, Order>,
    sweeps: HashMap<String, Sweep>,
    current: Option<(String, Sweep)>,
    ask: HalfLifeDecaySum,
    bid: HalfLifeDecaySum,
    now: i64,
}

impl Default for HiddenOrders {
    fn default() -> Self {
        Self::new(300.0)
    }
}

impl HiddenOrders {
    pub fn new(marker_size: f64) -> Self {
        let mut ask = HalfLifeDecaySum::default();
        ask.reset(10);
        Self {
            marker_size,
            filter: Filter::Native,
            finished_filter: Filter::Native,
            synthetic: false,
            min_size: 2,
            depth: Default::default(),
            underflow: Default::default(),
            by_order: Default::default(),
            orders: HashMap::new(),
            sweeps: HashMap::new(),
            current: None,
            bid: ask.clone(),
            ask,
            now: 0,
        }
    }

    fn fill(&mut self, id: &str, now: i64, price: i32, size: i32) {
        let Some(order) = self.orders.get_mut(id) else { return };
        let hidden = order.fill(now, size, price);
        let is_bid = order.is_bid;
        if hidden != 0 {
            self.grew(Source::Native, is_bid, now, hidden);
        }
    }

    fn grew(&mut self, source: Source, is_bid: bool, now: i64, size: i32) {
        if self.filter.shows(source) {
            let sum = if is_bid { &mut self.bid } else { &mut self.ask };
            sum.add(now, f64::from(size));
        }
    }

    fn finished(&self, source: Source, is_bid: bool, volume: i32, price: i32, out: &mut Out) {
        let side = if is_bid { "bid" } else { "ask" };
        if self.finished_filter.shows(source) {
            point(out, &format!("hidden.finished.{side}"), f64::from(volume));
        }
        if self.filter.shows(source) && f64::from(volume) >= self.marker_size {
            point(out, &format!("hidden.marker.{side}.price"), f64::from(price));
        }
    }

    fn found(&mut self, found: Option<Found>, source: Source, is_bid: bool, now: i64, out: &mut Out) {
        match found {
            Some(Found::Grew(size)) => self.grew(source, is_bid, now, size),
            Some(Found::Done(volume, price)) => self.finished(source, is_bid, volume, price, out),
            None => {}
        }
    }

    fn shown(&self, price: i32) -> i32 {
        let [asks, bids] = &self.depth;
        let Some((&ask, _)) = asks.first_key_value() else { return 0 };
        let bid = bids.last_key_value().map_or(0, |(&p, _)| p);
        let side = if price >= ask {
            asks
        } else if price <= bid {
            bids
        } else {
            return 0;
        };
        side.get(&price).copied().unwrap_or(0)
    }

    pub fn depth(&mut self, is_bid: bool, price: i32, size: i32) {
        let side = &mut self.depth[usize::from(is_bid)];
        if size > 0 {
            side.insert(price, size);
        } else {
            side.remove(&price);
        }
    }

    fn sweep(&mut self, id: &str, now: i64, price: i32, size: i32) -> (String, Sweep) {
        let volume = self.sweeps.remove(id).map_or(0, |s| s.volume);
        (id.to_string(), Sweep { volume: volume.wrapping_add(size), last_price: price, last_ns: now })
    }

    fn park(&mut self) {
        if let Some((id, sweep)) = self.current.take() {
            self.sweeps.insert(id, sweep);
        }
    }

    pub fn exec(&mut self, now: i64, e: &Exec, out: &mut Out) {
        self.track(now, e);
        self.detect(now, e, out);
    }

    fn track(&mut self, now: i64, e: &Exec) {
        if e.size > 0 {
            self.fill(e.passive_id, now, e.price, e.size);
            self.fill(e.aggressor_id, now, e.price, e.size);
        }
        if !e.execution_start && !e.execution_end {
            if e.aggressor_id.is_empty() {
                return;
            }
            match &mut self.current {
                Some((id, s)) if id == e.aggressor_id => {
                    *s = Sweep { volume: s.volume.wrapping_add(e.size), last_price: e.price, last_ns: now };
                }
                _ => {
                    self.park();
                    self.current = Some(self.sweep(e.aggressor_id, now, e.price, e.size));
                }
            }
        } else {
            if e.execution_end {
                self.park();
            }
            if e.execution_start {
                self.current = Some(self.sweep(e.aggressor_id, now, e.price, e.size));
            }
        }
    }

    fn detect(&mut self, now: i64, e: &Exec, out: &mut Out) {
        if !self.synthetic || e.size <= 0 {
            return;
        }
        let is_bid = !e.bid_aggressor;
        let side = usize::from(is_bid);
        let shown = self.shown(e.price);
        let found = self.underflow[side].trade(e.price, e.size, shown, self.min_size);
        self.found(found, Source::Underflow, is_bid, now, out);
        let found = self.by_order[side].trade(e.price, e.size, e.passive_id);
        self.found(found, Source::ByOrder, is_bid, now, out);
    }

    pub fn send(&mut self, id: &str, is_bid: bool, price: i32, size: i32) {
        let detector = &mut self.by_order[usize::from(is_bid)];
        if self.synthetic && detector.price == price && size > self.min_size {
            detector.ids.insert(id.to_string());
        }
        let sweep = match &self.current {
            Some((current, s)) if current == id => Some(*s),
            _ => self.sweeps.remove(id),
        };
        self.orders.insert(id.to_string(), Order::new(is_bid, price, size, sweep));
        self.sweeps.clear();
    }

    pub fn replace(&mut self, id: &str, price: i32, size: i32) {
        if let Some(order) = self.orders.get_mut(id) {
            order.replace(size, price);
        }
    }

    pub fn cancel(&mut self, id: &str, out: &mut Out) {
        for detector in &mut self.by_order {
            detector.ids.remove(id);
        }
        let Some(o) = self.orders.remove(id) else { return };
        if !o.confirmed {
            return;
        }
        self.finished(Source::Native, o.is_bid, o.filled, o.last_price, out);
    }

    pub fn timer(&mut self, now: i64, out: &mut Out) {
        point(out, "hidden.ask", self.ask.value_at(now));
        point(out, "hidden.bid", -self.bid.value_at(now));
    }
}

impl Module for HiddenOrders {
    fn interval_ns(&self) -> Option<i64> {
        Some(INTERVAL_NS)
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn needs_mbo(&self) -> bool {
        true
    }
    fn on_time(&mut self, now_ns: i64) {
        self.now = now_ns;
    }
    fn on_depth(&mut self, is_bid: bool, price: i32, size: i32) {
        self.depth(is_bid, price, size);
    }
    fn on_exec(&mut self, exec: &Exec, out: &mut Out) {
        self.exec(self.now, exec, out);
    }
    fn on_mbo(&mut self, event: &Mbo, out: &mut Out) {
        match *event {
            Mbo::Send { id, is_bid, price, size } => self.send(id, is_bid, price, size),
            Mbo::Replace { id, price, size } => self.replace(id, price, size),
            Mbo::Cancel { id } => self.cancel(id, out),
        }
    }
    fn on_interval(&mut self, out: &mut Out) {
        self.timer(self.now, out);
    }
}
