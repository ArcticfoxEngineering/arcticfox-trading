
use std::collections::{HashMap, HashSet, VecDeque};

use crate::heat::explorer::Exec;
use crate::heat::host::{point, Mbo, Module, Out};

const TEN_SECONDS: i64 = 10_000_000_000;

#[derive(Debug, Clone, Copy)]
pub struct OrderFilter {
    pub include_special: bool,
    pub include_others: bool,
    pub min_size: Option<i64>,
    pub max_size: Option<i64>,
}

impl Default for OrderFilter {
    fn default() -> Self {
        Self { include_special: true, include_others: true, min_size: None, max_size: None }
    }
}

impl OrderFilter {
    fn accepts(&self, special: bool, size: i64) -> bool {
        (if special { self.include_special } else { self.include_others })
            && self.min_size.is_none_or(|min| size >= min)
            && self.max_size.is_none_or(|max| size <= max)
    }
}

#[derive(Debug, Clone, Default)]
struct Order {
    price: i32,
    size: i32,
    expected: i64,
    max_shown: i64,
    traded: i64,
    last_trade: i64,
    last_replace: i64,
    native_iceberg: bool,
    custom_iceberg: bool,
}

impl Order {
    fn resize(&mut self, size: i32) {
        if size > 0 {
            if self.expected <= 0 {
                self.native_iceberg = true;
            } else {
                let after_trade = self.last_replace - self.last_trade;
                if self.traded > 0 && size > self.size && after_trade > 0 && after_trade < TEN_SECONDS {
                    self.custom_iceberg = true;
                }
            }
        }
        self.expected = i64::from(size);
        self.max_shown = self.max_shown.max(i64::from(size));
        self.size = size;
    }
    fn traded(&mut self, now: i64, size: i32) {
        self.last_trade = now;
        self.traded = self.traded.wrapping_add(i64::from(size));
        self.expected = self.expected.wrapping_sub(i64::from(size));
        self.native_iceberg |= self.expected < 0;
    }
}

struct Passive {
    id: String,
    price: i64,
    traded: i64,
    iceberg: bool,
    max_shown: i64,
}

struct Pending {
    id: String,
    buy: bool,
    stop: bool,
    size: i64,
    passives: Vec<Passive>,
    waiting: HashSet<String>,
    done: bool,
}

impl Pending {
    fn passive_updated(&mut self, id: &str, order: &Order) {
        if self.done {
            return;
        }
        if let Some(p) = self.passives.iter_mut().find(|p| p.id == id) {
            p.iceberg = order.native_iceberg || order.custom_iceberg;
            p.max_shown = order.max_shown;
            self.waiting.remove(id);
            self.done |= self.buy && self.waiting.is_empty();
        }
    }
    fn own_order_updated(&mut self, id: &str, order: &mut Order) {
        if self.done || id != self.id {
            return;
        }
        order.traded = order.traded.wrapping_add(self.passives.iter().map(|p| p.traded).sum());
        self.size = self.size.wrapping_add(i64::from(order.size));
        self.done |= !self.buy && self.waiting.is_empty();
    }
}

#[derive(Default)]
pub struct Acvd {
    aggressive: OrderFilter,
    passive: OrderFilter,
    orders: HashMap<String, Order>,
    pending: VecDeque<Pending>,
    now: i64,
    in_trade: bool,
    buy: f64,
    sell: f64,
    lines: [f64; 5],
    position: i64,
    money: f64,
}

impl Acvd {
    pub fn new(aggressive: OrderFilter, passive: OrderFilter) -> Self {
        Self { aggressive, passive, ..Self::default() }
    }

    fn line(&mut self, index: usize, name: &str, value: f64, out: &mut Out) {
        if std::mem::replace(&mut self.lines[index], value) != value {
            point(out, name, value);
        }
    }

    fn transaction(&mut self, t: &Pending, out: &mut Out) {
        if !self.aggressive.accepts(t.stop, t.size) {
            return;
        }
        let accepted = t.passives.iter().filter(|p| self.passive.accepts(p.iceberg, p.max_shown));
        let (mut volume, mut notional) = (0i64, 0.0);
        for p in accepted {
            volume = volume.wrapping_add(p.traded);
            notional += p.traded.wrapping_mul(p.price) as f64;
        }
        if volume <= 0 {
            return;
        }
        let price = notional / volume as f64;
        let amount = volume as f64;
        if t.buy {
            self.buy += amount;
            self.line(0, "ACVD Buy", self.buy, out);
        } else {
            self.sell += amount;
            self.line(1, "ACVD Sell", self.sell, out);
        }
        self.line(2, "ACVD", self.buy - self.sell, out);
        self.line(3, "ACVD Volume", self.buy + self.sell, out);
        let signed = if t.buy { volume } else { volume.wrapping_neg() };
        self.position = self.position.wrapping_add(signed);
        self.money -= price * signed as f64;
        self.line(4, "ACVD P&L", self.money + self.position as f64 * price, out);
    }

    fn flush(&mut self, only_done: bool, out: &mut Out) {
        while self.pending.front().is_some_and(|p| !only_done || p.done) {
            if let Some(t) = self.pending.pop_front() {
                self.transaction(&t, out);
            }
        }
    }
}

impl Module for Acvd {
    fn interval_ns(&self) -> Option<i64> {
        None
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

    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        if e.size <= 0 {
            return;
        }
        if !self.in_trade {
            self.flush(false, out);
        }
        if self.pending.iter().all(|p| p.id != e.aggressor_id) {
            self.pending.push_back(Pending {
                id: e.aggressor_id.to_string(),
                buy: e.bid_aggressor,
                stop: self.in_trade,
                size: 0,
                passives: Vec::new(),
                waiting: HashSet::new(),
                done: false,
            });
        }
        let mut order = self.orders.get_mut(e.passive_id);
        for p in self.pending.iter_mut().filter(|p| p.id == e.aggressor_id) {
            p.size = p.size.wrapping_add(i64::from(e.size));
            let Some(order) = order.as_deref_mut() else { continue };
            order.traded(self.now, e.size);
            let fill = Passive {
                id: e.passive_id.to_string(),
                price: i64::from(order.price),
                traded: i64::from(e.size),
                iceberg: false,
                max_shown: 0,
            };
            match p.passives.iter_mut().find(|x| x.id == fill.id) {
                Some(slot) => *slot = fill,
                None => p.passives.push(fill),
            }
            p.waiting.insert(e.passive_id.to_string());
        }
        self.in_trade = true;
    }

    fn on_mbo(&mut self, event: &Mbo, out: &mut Out) {
        match *event {
            Mbo::Send { id, price, size, .. } => {
                let order = self.orders.entry(id.to_string()).or_default();
                *order = Order {
                    price,
                    size,
                    expected: i64::from(size),
                    max_shown: i64::from(size),
                    ..Order::default()
                };
                for p in &mut self.pending {
                    p.own_order_updated(id, order);
                }
            }
            Mbo::Replace { id, price, size } => {
                let Some(order) = self.orders.get_mut(id) else { return };
                order.last_replace = self.now;
                if price != order.price {
                    order.resize(0);
                    order.price = price;
                }
                order.resize(size);
                for p in &mut self.pending {
                    p.passive_updated(id, order);
                }
                for p in &mut self.pending {
                    p.own_order_updated(id, order);
                }
            }
            Mbo::Cancel { id } => {
                let Some(mut order) = self.orders.remove(id) else { return };
                order.resize(0);
                for p in &mut self.pending {
                    p.passive_updated(id, &order);
                }
            }
        }
        self.flush(true, out);
        self.in_trade = false;
    }
}
