
use std::collections::{HashMap, HashSet};

use crate::heat::explorer::Exec;
use crate::heat::host::{point, Mbo, Module, Out};
use crate::heat::sitline::{Accumulator, Method};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Detected,
    Trade,
    Moved,
    Canceled,
    Executed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub kind: Kind,
    pub price: i32,
    pub volume: i32,
    pub total: i32,
    pub buy: bool,
}

#[derive(Debug, Clone, Copy)]
struct Order {
    buy: bool,
    price: i32,
    size: i32,
    remaining: i32,
    traded: i32,
    notional: f64,
}

impl Order {
    fn event(&self, kind: Kind, volume: i32) -> Event {
        Event { kind, price: self.price, volume, total: self.traded, buy: self.buy }
    }
    fn replace(&mut self, price: i32, size: i32) -> bool {
        let moved = price != self.price;
        self.price = price;
        if size != 0 {
            (self.size, self.remaining) = (size, size);
        }
        moved
    }
    fn fill(&mut self, size: i32) {
        self.notional += f64::from(self.price) * f64::from(size);
        self.traded = self.traded.wrapping_add(size);
        self.remaining = self.remaining.wrapping_sub(size);
    }
}

#[derive(Default)]
pub struct IcebergsOnChart {
    known: HashSet<String>,
    watched: HashMap<String, (i64, bool)>,
    all: HashMap<String, Order>,
    icebergs: HashMap<String, Order>,
}

impl IcebergsOnChart {
    fn detected(&mut self, id: &str, events: &mut Vec<Event>) {
        if let Some(order) = self.all.get(id) {
            let copy = Order { remaining: order.size, ..*order };
            events.push(copy.event(Kind::Detected, copy.traded));
            self.icebergs.insert(id.to_string(), copy);
        }
    }

    pub fn send(&mut self, id: &str, buy: bool, price: i32, size: i32) {
        if !self.known.insert(id.to_string()) {
            return;
        }
        self.watched.insert(id.to_string(), (i64::from(size), false));
        self.all.insert(id.to_string(), Order { buy, price, size, remaining: size, traded: 0, notional: 0.0 });
    }

    pub fn replace(&mut self, id: &str, price: i32, size: i32, events: &mut Vec<Event>) {
        if !self.known.contains(id) {
            return;
        }
        if let Some((shown, reported)) = self.watched.get_mut(id) {
            let found = !*reported && *shown == 0;
            *reported |= found;
            *shown = i64::from(size);
            if found {
                self.detected(id, events);
            }
        }
        if let Some(order) = self.all.get_mut(id) {
            order.replace(price, size);
        }
        if let Some(order) = self.icebergs.get_mut(id) {
            if order.replace(price, size) {
                events.push(order.event(Kind::Moved, 0));
            }
        }
    }

    pub fn cancel(&mut self, id: &str, events: &mut Vec<Event>) {
        if !self.known.remove(id) {
            return;
        }
        self.watched.remove(id);
        self.all.remove(id);
        if let Some(order) = self.icebergs.get(id) {
            let kind = if order.remaining <= 0 { Kind::Executed } else { Kind::Canceled };
            events.push(order.event(kind, 0));
        }
    }

    pub fn trade(&mut self, price: i32, size: i32, aggressor: &str, passive: &str, events: &mut Vec<Event>) {
        if size <= 0 {
            return;
        }
        let key = if passive.is_empty() { "0" } else { passive };
        if let Some((shown, reported)) = self.watched.get_mut(key) {
            if !*reported {
                *shown -= i64::from(size);
                if *shown < 0 {
                    *reported = true;
                    self.detected(key, events);
                }
            }
        }
        for id in [aggressor, passive] {
            if let Some(order) = self.all.get_mut(id) {
                order.price = price;
                order.fill(size);
            }
        }
        for id in [aggressor, passive] {
            if let Some(order) = self.icebergs.get_mut(id) {
                if order.price != price {
                    order.price = price;
                    events.push(order.event(Kind::Moved, 0));
                }
                order.fill(size);
                events.push(order.event(Kind::Trade, size));
            }
        }
    }

    fn publish(events: &[Event], out: &mut Out) {
        for e in events {
            let [price, volume, total, buy] = match e.kind {
                Kind::Detected => ["iceberg.detected.price", "iceberg.detected.volume", "iceberg.detected.total", "iceberg.detected.buy"],
                Kind::Trade => ["iceberg.trade.price", "iceberg.trade.volume", "iceberg.trade.total", "iceberg.trade.buy"],
                Kind::Moved => ["iceberg.moved.price", "iceberg.moved.volume", "iceberg.moved.total", "iceberg.moved.buy"],
                Kind::Canceled => ["iceberg.canceled.price", "iceberg.canceled.volume", "iceberg.canceled.total", "iceberg.canceled.buy"],
                Kind::Executed => ["iceberg.executed.price", "iceberg.executed.volume", "iceberg.executed.total", "iceberg.executed.buy"],
            };
            point(out, price, f64::from(e.price));
            point(out, volume, f64::from(e.volume));
            point(out, total, f64::from(e.total));
            point(out, buy, f64::from(u8::from(e.buy)));
        }
    }
}

impl Module for IcebergsOnChart {
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn needs_mbo(&self) -> bool {
        true
    }
    fn on_mbo(&mut self, event: &Mbo, out: &mut Out) {
        let mut events = Vec::new();
        match *event {
            Mbo::Send { id, is_bid, price, size } => self.send(id, is_bid, price, size),
            Mbo::Replace { id, price, size } => self.replace(id, price, size, &mut events),
            Mbo::Cancel { id } => self.cancel(id, &mut events),
        }
        Self::publish(&events, out);
    }
    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        let mut events = Vec::new();
        self.trade(e.price, e.size, e.aggressor_id, e.passive_id, &mut events);
        Self::publish(&events, out);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stop {
    Fill { price: i32, size: i32, total: i32, buy: bool },
    End { price: f64, total: i32, buy: bool },
    Cancel,
}

#[derive(Default)]
struct Chain {
    active: bool,
    total: i32,
    sum: f64,
    weight: f64,
    buy: bool,
}

pub struct StopsIcebergs {
    strict: bool,
    enabled: bool,
    known: HashSet<String>,
    watched: HashMap<String, (i32, bool)>,
    all: HashMap<String, Order>,
    icebergs: HashMap<String, Order>,
    aggressor: Option<String>,
    running: Option<bool>,
    chain: Chain,
    pub average: i32,
    pub touched: Vec<String>,
}

impl StopsIcebergs {
    pub fn new(strict: bool) -> Self {
        Self {
            strict,
            enabled: !strict,
            known: HashSet::new(),
            watched: HashMap::new(),
            all: HashMap::new(),
            icebergs: HashMap::new(),
            aggressor: None,
            running: None,
            chain: Chain::default(),
            average: 0,
            touched: Vec::new(),
        }
    }

    pub fn iceberg_total(&self, id: &str) -> Option<i64> {
        self.icebergs.get(id).map(|o| i64::from(o.traded))
    }

    fn detected(&mut self, id: &str, events: &mut Vec<Event>) {
        if let Some(&order) = self.all.get(id) {
            self.average = (order.notional / f64::from(order.traded) + 0.5).floor() as i32;
            events.push(order.event(Kind::Detected, order.traded));
            self.touched.push(id.to_string());
            self.icebergs.insert(id.to_string(), order);
        }
    }

    pub fn book_event(&mut self, stops: &mut Vec<Stop>) {
        if self.running.take().is_some() && std::mem::take(&mut self.chain.active) {
            let c = &self.chain;
            stops.push(Stop::End { price: c.sum / c.weight, total: c.total, buy: c.buy });
        }
        self.aggressor = None;
        self.enabled = true;
    }

    pub fn send(&mut self, id: &str, buy: bool, price: i32, size: i32, stops: &mut Vec<Stop>) {
        self.touched.clear();
        if !self.known.insert(id.to_string()) {
            return;
        }
        self.all.insert(id.to_string(), Order { buy, price, size, remaining: size, traded: 0, notional: 0.0 });
        self.book_event(stops);
        self.watched.insert(id.to_string(), (size, false));
    }

    pub fn replace(&mut self, id: &str, price: i32, size: i32, events: &mut Vec<Event>, stops: &mut Vec<Stop>) {
        self.touched.clear();
        if !self.known.contains(id) {
            return;
        }
        if let Some(order) = self.all.get_mut(id) {
            order.replace(price, size);
        }
        if let Some(order) = self.icebergs.get_mut(id) {
            if order.replace(price, size) {
                events.push(order.event(Kind::Moved, 0));
                self.touched.push(id.to_string());
            }
        }
        self.book_event(stops);
        if let Some((shown, reported)) = self.watched.get_mut(id) {
            let found = !*reported && *shown == 0;
            *reported |= found;
            *shown = size;
            if found {
                self.detected(id, events);
            }
        }
    }

    pub fn cancel(&mut self, id: &str, events: &mut Vec<Event>, stops: &mut Vec<Stop>) {
        self.touched.clear();
        if !self.known.remove(id) {
            return;
        }
        self.all.remove(id);
        if let Some(order) = self.icebergs.get(id) {
            let kind = if order.remaining <= 0 { Kind::Executed } else { Kind::Canceled };
            events.push(order.event(kind, 0));
            self.touched.push(id.to_string());
        }
        self.book_event(stops);
        self.watched.remove(id);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn trade(
        &mut self,
        price: i32,
        size: i32,
        bid_aggressor: bool,
        aggressor: &str,
        passive: &str,
        events: &mut Vec<Event>,
        stops: &mut Vec<Stop>,
    ) {
        self.touched.clear();
        if size <= 0 {
            return;
        }
        for id in [aggressor, passive] {
            if let Some(order) = self.all.get_mut(id) {
                order.price = price;
                order.fill(size);
            }
        }
        for id in [aggressor, passive] {
            if let Some(order) = self.icebergs.get_mut(id) {
                if order.price != price {
                    order.price = price;
                    events.push(order.event(Kind::Moved, 0));
                    self.touched.push(id.to_string());
                }
                order.fill(size);
                events.push(order.event(Kind::Trade, size));
                self.touched.push(id.to_string());
            }
        }
        if !self.enabled {
            return;
        }
        let zero = |id: &str| if id.is_empty() { "0".to_string() } else { id.to_string() };
        let aggressor = zero(aggressor);
        if self.strict && self.running.is_some_and(|side| side != bid_aggressor) {
            stops.push(Stop::Cancel);
            self.chain.active = false;
            self.running = None;
            self.aggressor = None;
            self.enabled = false;
        } else if self.aggressor.is_none() {
            self.aggressor = Some(aggressor);
        } else if self.running.is_none() && self.aggressor.as_deref() != Some(&aggressor) {
            self.running = Some(bid_aggressor);
            if !self.chain.active {
                self.chain = Chain { active: true, ..Chain::default() };
            }
        }
        let passive = zero(passive);
        if let Some((shown, reported)) = self.watched.get_mut(&passive) {
            if !*reported {
                *shown = shown.wrapping_sub(size);
                if *shown < 0 {
                    *reported = true;
                    self.detected(&passive, events);
                }
            }
        }
        if self.chain.active {
            self.chain.total = self.chain.total.wrapping_add(size);
            self.chain.sum += f64::from(price) * f64::from(size);
            self.chain.weight += f64::from(size);
            self.chain.buy = bid_aggressor;
            stops.push(Stop::Fill { price, size, total: self.chain.total, buy: bid_aggressor });
        }
    }

    fn publish(events: &[Event], stops: &[Stop], out: &mut Out) {
        IcebergsOnChart::publish(events, out);
        for stop in stops {
            match *stop {
                Stop::Fill { price, size, total, buy } => {
                    point(out, "stop.price", f64::from(price));
                    point(out, "stop.volume", f64::from(size));
                    point(out, "stop.total", f64::from(total));
                    point(out, "stop.buy", f64::from(u8::from(buy)));
                }
                Stop::End { price, total, buy } => {
                    point(out, "stop.run.price", price);
                    point(out, "stop.run.total", f64::from(total));
                    point(out, "stop.run.buy", f64::from(u8::from(buy)));
                }
                Stop::Cancel => point(out, "stop.run.canceled", 1.0),
            }
        }
    }
}

impl Module for StopsIcebergs {
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn needs_mbo(&self) -> bool {
        true
    }
    fn on_depth_event(&mut self, out: &mut Out) {
        if self.strict {
            let mut stops = Vec::new();
            self.book_event(&mut stops);
            Self::publish(&[], &stops, out);
        }
    }
    fn on_mbo(&mut self, event: &Mbo, out: &mut Out) {
        let (mut events, mut stops) = (Vec::new(), Vec::new());
        match *event {
            Mbo::Send { id, is_bid, price, size } => self.send(id, is_bid, price, size, &mut stops),
            Mbo::Replace { id, price, size } => self.replace(id, price, size, &mut events, &mut stops),
            Mbo::Cancel { id } => self.cancel(id, &mut events, &mut stops),
        }
        Self::publish(&events, &stops, out);
    }
    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        let (mut events, mut stops) = (Vec::new(), Vec::new());
        self.trade(e.price, e.size, e.bid_aggressor, e.aggressor_id, e.passive_id, &mut events, &mut stops);
        Self::publish(&events, &stops, out);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubEvent {
    pub iceberg: bool,
    pub buy: bool,
    pub size: i64,
    pub price: f64,
    pub cumulative: i64,
    pub run: bool,
}

pub struct StopsIcebergsSubChart {
    inner: StopsIcebergs,
    run: Vec<(i32, i32, bool)>,
    lines: [Accumulator; 2],
    min_size: i64,
    runs_only: bool,
    now: i64,
}

impl StopsIcebergsSubChart {
    pub fn new(strict: bool) -> Self {
        let line = || Accumulator::new(Method::Sliding, 60_000_000_000, !strict);
        Self {
            inner: StopsIcebergs::new(strict),
            run: Vec::new(),
            lines: [line(), line()],
            min_size: 0,
            runs_only: false,
            now: 0,
        }
    }

    pub fn with_lines(mut self, method: Method, span_ns: i64, min_size: i64, runs_only: bool) -> Self {
        let legacy = !self.inner.strict;
        self.lines = [(); 2].map(|_| Accumulator::new(method, span_ns, legacy));
        (self.min_size, self.runs_only) = (min_size, runs_only);
        self
    }

    fn delta(&self, e: &SubEvent) -> Option<f64> {
        let big = |v: i64| v >= self.min_size;
        let value = if e.iceberg {
            if !big(e.cumulative) {
                return None;
            }
            if big(e.cumulative - e.size) { e.size } else { e.cumulative }
        } else {
            if !big(e.size) || (self.runs_only && !e.run) {
                return None;
            }
            e.size
        };
        Some(if e.buy { value as f64 } else { -(value as f64) })
    }

    fn line(&mut self, index: usize, value: f64, out: &mut Out) {
        let mut points = Vec::new();
        self.lines[index].push(self.now, value, &mut points);
        let name = ["stops.line", "icebergs.line"][index];
        for (_, v) in points {
            point(out, name, v);
        }
    }

    fn emit(&mut self, events: &[SubEvent], out: &mut Out) {
        Self::publish(events, out);
        for e in events {
            if let Some(value) = self.delta(e) {
                self.line(usize::from(e.iceberg), value, out);
            }
        }
    }

    fn close(&mut self, stops: &[Stop], out: &mut Vec<SubEvent>) {
        for stop in stops {
            match *stop {
                Stop::Fill { price, size, buy, .. } => self.run.push((price, size, buy)),
                Stop::Cancel => self.run.clear(),
                Stop::End { .. } => {
                    let run = std::mem::take(&mut self.run);
                    let head = if self.inner.strict { run.last() } else { run.first() };
                    let Some(&(_, _, buy)) = head else { continue };
                    let size: i64 = run.iter().map(|f| i64::from(f.1)).sum();
                    let notional: f64 = run.iter().map(|f| f64::from(f.0) * f64::from(f.1)).sum();
                    out.push(SubEvent {
                        iceberg: false,
                        buy,
                        size,
                        price: notional / size as f64,
                        cumulative: size,
                        run: run.iter().any(|f| f.0 != run[0].0),
                    });
                }
            }
        }
    }

    fn detections(&self, events: &[Event], out: &mut Vec<SubEvent>) {
        for e in events.iter().filter(|e| e.kind == Kind::Detected) {
            out.push(SubEvent {
                iceberg: true,
                buy: e.buy,
                size: i64::from(e.total),
                price: f64::from(self.inner.average),
                cumulative: i64::from(e.total),
                run: false,
            });
        }
    }

    pub fn book_event(&mut self, out: &mut Vec<SubEvent>) {
        if !self.inner.strict {
            return;
        }
        let mut stops = Vec::new();
        self.inner.book_event(&mut stops);
        self.close(&stops, out);
    }

    pub fn mbo(&mut self, event: &Mbo, out: &mut Vec<SubEvent>) {
        let (mut events, mut stops) = (Vec::new(), Vec::new());
        match *event {
            Mbo::Send { id, is_bid, price, size } => self.inner.send(id, is_bid, price, size, &mut stops),
            Mbo::Replace { id, price, size } => self.inner.replace(id, price, size, &mut events, &mut stops),
            Mbo::Cancel { id } => self.inner.cancel(id, &mut events, &mut stops),
        }
        self.close(&stops, out);
        self.detections(&events, out);
    }

    pub fn trade(&mut self, price: i32, size: i32, bid_aggressor: bool, aggressor: &str, passive: &str, out: &mut Vec<SubEvent>) {
        if size == 0 {
            return;
        }
        let known = [passive, aggressor].map(|id| self.inner.iceberg_total(id).map(|_| id));
        let (mut events, mut stops) = (Vec::new(), Vec::new());
        self.inner.trade(price, size, bid_aggressor, aggressor, passive, &mut events, &mut stops);
        let [resting, aggressive] = known.map(|id| id.and_then(|id| self.inner.iceberg_total(id)));
        for (total, buy) in [(resting, !bid_aggressor), (aggressive, bid_aggressor)] {
            if let Some(cumulative) = total {
                let (size, price) = (i64::from(size), f64::from(price));
                out.push(SubEvent { iceberg: true, buy, size, price, cumulative, run: false });
            }
        }
        self.detections(&events, out);
        self.close(&stops, out);
    }

    fn publish(events: &[SubEvent], out: &mut Out) {
        for e in events {
            let [price, size, total, buy] = if e.iceberg {
                ["iceberg.price", "iceberg.volume", "iceberg.total", "iceberg.buy"]
            } else if e.run {
                ["stoprun.price", "stoprun.volume", "stoprun.total", "stoprun.buy"]
            } else {
                ["stop.price", "stop.volume", "stop.total", "stop.buy"]
            };
            point(out, price, e.price);
            point(out, size, e.size as f64);
            point(out, total, e.cumulative as f64);
            point(out, buy, f64::from(u8::from(e.buy)));
        }
    }
}

impl Module for StopsIcebergsSubChart {
    fn interval_ns(&self) -> Option<i64> {
        Some(200_000_000)
    }
    fn on_time(&mut self, now_ns: i64) {
        self.now = now_ns;
    }
    fn on_interval(&mut self, out: &mut Out) {
        for index in 0..2 {
            self.line(index, f64::NAN, out);
        }
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn needs_mbo(&self) -> bool {
        true
    }
    fn on_depth_event(&mut self, out: &mut Out) {
        let mut events = Vec::new();
        self.book_event(&mut events);
        self.emit(&events, out);
    }
    fn on_mbo(&mut self, event: &Mbo, out: &mut Out) {
        let mut events = Vec::new();
        self.mbo(event, &mut events);
        self.emit(&events, out);
    }
    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        let mut events = Vec::new();
        self.trade(e.price, e.size, e.bid_aggressor, e.aggressor_id, e.passive_id, &mut events);
        self.emit(&events, out);
    }
}
