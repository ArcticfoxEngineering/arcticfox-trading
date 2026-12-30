
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use crate::heat::host::{point, Mbo, Module, Out};

const LOST_AFTER_NS: i64 = 3_000_000_000;
const LOST_AFTER_EVENTS: i64 = 100;

#[derive(Debug, Clone, Copy)]
pub struct LtSettings {
    pub exponential_weights: bool,
    pub half_life_levels: f64,
    pub min_order: Option<f64>,
    pub max_order: Option<f64>,
    pub imbalance_percent: bool,
    pub average_per_level: bool,
    pub money_units: bool,
    pub smoothing: bool,
}

impl Default for LtSettings {
    fn default() -> Self {
        Self {
            exponential_weights: true,
            half_life_levels: 10.0,
            min_order: None,
            max_order: None,
            imbalance_percent: false,
            average_per_level: false,
            money_units: false,
            smoothing: true,
        }
    }
}

struct Weights {
    base: f64,
    table: Vec<f64>,
}

impl Weights {
    fn new(half_life: f64) -> Self {
        let base = std::hint::black_box(2f64).powf(-1.0 / half_life);
        let floor = (1023.0 * base.ln()).exp().max(1.0e-6);
        let n = (floor.ln() / base.ln()).ceil() as usize;
        let table = (0..n).map(|k| exact_pow(base, k as u32)).collect();
        Self { base, table }
    }

    fn at(&self, k: i64) -> f64 {
        self.table.get(k as usize).copied().unwrap_or_else(|| self.base.powf(k as f64))
    }
}

fn exact_pow(base: f64, mut k: u32) -> f64 {
    fn mul(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
        let p = a.0 * b.0;
        let e = a.0.mul_add(b.0, -p) + a.0 * b.1 + a.1 * b.0;
        let s = p + e;
        (s, e - (s - p))
    }
    let (mut out, mut x) = ((1.0, 0.0), (base, 0.0));
    while k > 0 {
        if k & 1 == 1 {
            out = mul(out, x);
        }
        x = mul(x, x);
        k >>= 1;
    }
    out.0
}

#[derive(Default, Clone, Copy)]
struct Side {
    value: f64,
    changed: bool,
    recalculate: bool,
}

struct Sums {
    settings: LtSettings,
    weights: Option<Weights>,
    levels: [BTreeMap<i64, i64>; 2],
    sides: [Side; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Totals {
    pub bid: f64,
    pub bid_changed: bool,
    pub ask: f64,
    pub ask_changed: bool,
}

impl Sums {
    fn new(settings: LtSettings) -> Self {
        Self {
            weights: settings.exponential_weights.then(|| Weights::new(settings.half_life_levels)),
            settings,
            levels: Default::default(),
            sides: Default::default(),
        }
    }

    fn amount(&self, price: i64, size: i64) -> i64 {
        if self.settings.money_units {
            price.wrapping_mul(size)
        } else {
            size
        }
    }

    fn best(&self, side: usize) -> Option<i64> {
        let book = &self.levels[side];
        if side == 0 { book.keys().next_back() } else { book.keys().next() }.copied()
    }

    fn update(&mut self, is_bid: bool, price: i64, delta: i64) {
        let side = usize::from(!is_bid);
        let best = self.best(side).unwrap_or(price);
        let entry = self.levels[side].entry(price);
        let merged = match entry {
            std::collections::btree_map::Entry::Vacant(v) => Some(*v.insert(delta)),
            std::collections::btree_map::Entry::Occupied(mut o) => {
                let sum = *o.get() + delta;
                if sum == 0 {
                    o.remove();
                    None
                } else {
                    *o.get_mut() = sum;
                    Some(sum)
                }
            }
        };
        let amount = self.amount(price, delta) as f64;
        let distance = if is_bid { best - price } else { price - best };
        let state = &mut self.sides[side];
        state.changed = true;
        let Some(weights) = &self.weights else {
            state.value += amount;
            return;
        };
        if state.recalculate {
            return;
        }
        if distance < 0 {
            state.value = state.value * weights.at(-distance) + amount;
        } else if distance > 0 {
            state.value += amount * weights.at(distance);
        } else if merged.is_some_and(|m| m != 0) {
            state.value += amount;
        } else {
            state.recalculate = true;
            state.changed = false;
        }
    }

    fn weighted(&self, side: usize) -> f64 {
        let Some(weights) = &self.weights else { return self.sides[side].value };
        let Some(best) = self.best(side) else { return 0.0 };
        let mut sum = 0.0;
        let mut add = |(&price, &size): (&i64, &i64)| {
            let distance = (price - best).abs();
            let inside = (distance as usize) < weights.table.len();
            if inside {
                sum += weights.at(distance) * self.amount(price, size) as f64;
            }
            inside
        };
        if side == 0 {
            self.levels[0].iter().rev().all(&mut add);
        } else {
            self.levels[1].iter().all(&mut add);
        }
        sum
    }

    fn shown(&self, side: usize) -> f64 {
        if self.levels[side].is_empty() {
            return 0.0;
        }
        let value = self.sides[side].value;
        if !self.settings.average_per_level {
            return value;
        }
        match &self.weights {
            Some(w) => value * ((1.0 - w.base) / (1.0 - w.at(w.table.len() as i64 - 1))),
            None => value / self.levels[side].len() as f64,
        }
    }

    fn totals(&mut self) -> Option<Totals> {
        let changed = [0, 1].map(|s| std::mem::take(&mut self.sides[s].changed));
        if !changed[0] && !changed[1] {
            return None;
        }
        for side in 0..2 {
            let flagged = changed[side] && std::mem::take(&mut self.sides[side].recalculate);
            if flagged || self.sides[side].value < 0.0 {
                self.sides[side].value = self.weighted(side);
            }
        }
        Some(Totals { bid: self.shown(0), bid_changed: changed[0], ask: self.shown(1), ask_changed: changed[1] })
    }
}

#[derive(Clone, Copy)]
struct Order {
    is_bid: bool,
    price: i32,
    size: i32,
}

#[derive(Default)]
struct Orders {
    orders: HashMap<String, Order>,
    levels: [BTreeMap<i32, Vec<String>>; 2],
}

impl Orders {
    fn send(&mut self, id: &str, is_bid: bool, price: i32, size: i32) {
        self.orders.insert(id.to_string(), Order { is_bid, price, size });
        self.levels[usize::from(!is_bid)].entry(price).or_default().push(id.to_string());
    }

    fn unlink(&mut self, id: &str, side: usize, price: i32) {
        let Some(level) = self.levels[side].get_mut(&price) else { return };
        if level.len() == 1 {
            self.levels[side].remove(&price);
        } else {
            level.retain(|x| x != id);
        }
    }

    fn replace(&mut self, id: &str, price: i32, size: i32) -> Option<Order> {
        let order = *self.orders.get(id)?;
        let side = usize::from(!order.is_bid);
        if price != order.price {
            self.unlink(id, side, order.price);
            self.levels[side].entry(price).or_default().push(id.to_string());
        } else if size > order.size {
            if let Some(level) = self.levels[side].get_mut(&price) {
                if let Some(at) = level.iter().position(|x| x == id) {
                    let moved = level.remove(at);
                    level.push(moved);
                }
            }
        }
        self.orders.insert(id.to_string(), Order { price, size, ..order });
        Some(order)
    }

    fn cancel(&mut self, id: &str) -> Option<Order> {
        let order = self.orders.remove(id)?;
        self.unlink(id, usize::from(!order.is_bid), order.price);
        Some(order)
    }
}

struct Suspect {
    id: String,
    since_ns: i64,
    since_events: i64,
}

pub struct LiquidityBook {
    sums: Sums,
    all: Orders,
    counted: HashMap<String, (Order, bool)>,
    orders_mode: bool,
    suspects: VecDeque<Suspect>,
    suspected: HashSet<String>,
    traded: HashSet<String>,
    lost: HashSet<String>,
    ignored: HashSet<String>,
    last_trade: Option<(bool, i32)>,
    events: i64,
    now: i64,
}

impl LiquidityBook {
    pub fn new(settings: LtSettings) -> Self {
        Self {
            sums: Sums::new(settings),
            all: Orders::default(),
            counted: HashMap::new(),
            orders_mode: false,
            suspects: VecDeque::new(),
            suspected: HashSet::new(),
            traded: HashSet::new(),
            lost: HashSet::new(),
            ignored: HashSet::new(),
            last_trade: None,
            events: 0,
            now: 0,
        }
    }

    pub fn settings(&self) -> LtSettings {
        self.sums.settings
    }

    pub fn time(&mut self, now_ns: i64) {
        self.now = now_ns;
    }

    pub fn depth(&mut self, is_bid: bool, price: i32, size: i32) -> Option<Totals> {
        if self.orders_mode {
            return None;
        }
        let (price, side) = (i64::from(price), usize::from(!is_bid));
        let delta = i64::from(size) - self.sums.levels[side].get(&price).copied().unwrap_or(0);
        if delta == 0 {
            return None;
        }
        self.sums.update(is_bid, price, delta);
        self.sums.totals()
    }

    fn passes(&self, size: i32) -> bool {
        let s = &self.sums.settings;
        s.min_order.is_none_or(|m| f64::from(size) >= m) && s.max_order.is_none_or(|m| f64::from(size) <= m)
    }

    fn count(&mut self, is_bid: bool, price: i32, delta: i32) {
        self.sums.update(is_bid, i64::from(price), i64::from(delta));
    }

    fn report(&mut self, out: &mut Vec<Totals>) {
        out.extend(self.sums.totals());
    }

    pub fn send(&mut self, id: &str, is_bid: bool, price: i32, size: i32, out: &mut Vec<Totals>) {
        if !self.orders_mode {
            self.orders_mode = true;
            self.sums = Sums::new(self.sums.settings);
        }
        self.all.send(id, is_bid, price, size);
        let counted = self.passes(size);
        if counted {
            self.count(is_bid, price, size);
            self.report(out);
        }
        self.counted.insert(id.to_string(), (Order { is_bid, price, size }, counted));
        self.check(id, Some((is_bid, price)), out);
    }

    fn replace_counted(&mut self, id: &str, price: i32, size: i32, out: &mut Vec<Totals>) -> bool {
        let pass = self.passes(size);
        let Some(&(order, counted)) = self.counted.get(id) else { return false };
        let now_counted = counted || pass;
        if counted {
            if order.price != price {
                self.count(order.is_bid, price, size);
                self.count(order.is_bid, order.price, order.size.wrapping_neg());
            } else {
                self.count(order.is_bid, price, size.wrapping_sub(order.size));
            }
            self.report(out);
        } else if pass {
            self.count(order.is_bid, price, size);
            self.report(out);
        }
        self.counted.insert(id.to_string(), (Order { price, size, ..order }, now_counted));
        true
    }

    fn cancel_counted(&mut self, id: &str, out: &mut Vec<Totals>) -> bool {
        let Some((order, counted)) = self.counted.remove(id) else { return false };
        if counted {
            self.count(order.is_bid, order.price, order.size.wrapping_neg());
            self.report(out);
        }
        true
    }

    pub fn replace(&mut self, id: &str, price: i32, size: i32, out: &mut Vec<Totals>) {
        if self.ignored.remove(id) {
            return;
        }
        if self.lost.contains(id) {
            self.ignored.insert(id.to_string());
            return;
        }
        let Some(before) = self.all.replace(id, price, size) else { return };
        if !self.replace_counted(id, price, size, out) {
            return;
        }
        let price = if before.is_bid { price.max(price) } else { price.min(price) };
        self.check(id, Some((before.is_bid, price)), out);
    }

    pub fn cancel(&mut self, id: &str, out: &mut Vec<Totals>) {
        if self.ignored.remove(id) || self.lost.remove(id) {
            return;
        }
        if self.all.cancel(id).is_none() || !self.cancel_counted(id, out) {
            return;
        }
        self.check(id, None, out);
    }

    pub fn trade(&mut self, price: i32, bid_aggressor: bool, aggressor_id: &str, passive_id: &str) {
        self.last_trade = Some((bid_aggressor, price));
        for id in [aggressor_id, passive_id] {
            if !id.is_empty() {
                self.traded.insert(id.to_string());
            }
        }
    }

    fn suspect(&mut self, is_bid: bool, price: i32) {
        let found: Vec<String> = if is_bid {
            self.all.levels[1].range(..=price).flat_map(|l| l.1).cloned().collect()
        } else {
            self.all.levels[0].range(price..).rev().flat_map(|l| l.1).cloned().collect()
        };
        for id in found {
            if self.suspected.insert(id.clone()) {
                self.suspects.push_back(Suspect { id, since_ns: self.now, since_events: self.events });
            }
        }
    }

    fn check(&mut self, id: &str, event: Option<(bool, i32)>, out: &mut Vec<Totals>) {
        if self.traded.remove(id) {
            return;
        }
        if let Some((is_bid, price)) = self.last_trade.take() {
            self.suspect(is_bid, price);
        }
        let Some((is_bid, price)) = event else { return };
        self.events += 1;
        self.suspect(is_bid, price);
        while let Some(s) = self.suspects.front() {
            if self.now - s.since_ns < LOST_AFTER_NS && self.events - s.since_events < LOST_AFTER_EVENTS {
                break;
            }
            let Some(s) = self.suspects.pop_front() else { break };
            self.suspected.remove(&s.id);
            let Some(&order) = self.all.orders.get(&s.id) else { continue };
            let opposite = &self.all.levels[usize::from(order.is_bid)];
            let best = if order.is_bid { opposite.keys().next() } else { opposite.keys().next_back() };
            let crossed = best.is_some_and(|&b| (b - order.price) * if order.is_bid { 1 } else { -1 } <= 0);
            if crossed {
                self.lost.insert(s.id.clone());
                self.all.cancel(&s.id);
                self.cancel_counted(&s.id, out);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct Line {
    smoothing: bool,
    value: f64,
    time: i64,
    low: f64,
    high: f64,
    drawn: f64,
}

impl Line {
    pub fn new(smoothing: bool) -> Self {
        Self { smoothing, value: 0.0, time: 0, low: f64::NAN, high: f64::NAN, drawn: 0.0 }
    }

    pub fn push(&mut self, now_ns: i64, input: f64) -> Option<f64> {
        let k = std::f64::consts::LN_2 / 1.0e9;
        self.value = if self.smoothing && now_ns >= self.time && !self.value.is_nan() {
            input + (k * (self.time - now_ns) as f64).exp() * (self.value - input)
        } else {
            input
        };
        self.time = now_ns;
        let v = self.value;
        if (self.drawn - v).abs() < 0.001 * (self.high - self.low) {
            return None;
        }
        self.drawn = v;
        if !(v <= self.high) {
            self.high = v;
        }
        if !(v >= self.low) {
            self.low = v;
        }
        Some(v)
    }

    pub fn restart_range(&mut self) {
        self.low = f64::NAN;
        self.high = f64::NAN;
    }
}

pub struct LiquidityTracker {
    pub book: LiquidityBook,
    lines: [Line; 3],
    now: i64,
    pending: Vec<Totals>,
}

impl LiquidityTracker {
    pub fn new(settings: LtSettings) -> Self {
        Self { book: LiquidityBook::new(settings), lines: [Line::new(settings.smoothing); 3], now: 0, pending: Vec::new() }
    }

    pub fn draw(&mut self, totals: &[Totals], out: &mut Out) {
        const NAMES: [&str; 3] = ["lt.bid", "lt.ask", "lt.diff"];
        for t in totals {
            let mut diff = t.bid - t.ask;
            if self.book.settings().imbalance_percent {
                diff /= 0.01 * (t.bid + t.ask).max(1.0e-6);
            }
            let values = [t.bid_changed.then_some(t.bid), t.ask_changed.then_some(t.ask), Some(diff)];
            for (i, value) in values.into_iter().enumerate() {
                if let Some(v) = value.and_then(|v| self.lines[i].push(self.now, v)) {
                    point(out, NAMES[i], v);
                }
            }
        }
    }
}

impl Module for LiquidityTracker {
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_time(&mut self, now_ns: i64) {
        self.now = now_ns;
        self.book.time(now_ns);
    }
    fn on_depth(&mut self, is_bid: bool, price: i32, size: i32) {
        let totals = self.book.depth(is_bid, price, size);
        self.pending.extend(totals);
    }
    fn on_depth_event(&mut self, out: &mut Out) {
        let pending = std::mem::take(&mut self.pending);
        self.draw(&pending, out);
    }
    fn on_exec(&mut self, e: &crate::heat::explorer::Exec, _out: &mut Out) {
        if e.size > 0 {
            self.book.trade(e.price, e.bid_aggressor, e.aggressor_id, e.passive_id);
        }
    }
    fn on_mbo(&mut self, event: &Mbo, out: &mut Out) {
        let mut totals = Vec::new();
        match *event {
            Mbo::Send { id, is_bid, price, size } => self.book.send(id, is_bid, price, size, &mut totals),
            Mbo::Replace { id, price, size } => self.book.replace(id, price, size, &mut totals),
            Mbo::Cancel { id } => self.book.cancel(id, &mut totals),
        }
        self.draw(&totals, out);
    }
    fn on_snapshot_end(&mut self) {
        self.lines.iter_mut().for_each(Line::restart_range);
    }
}
