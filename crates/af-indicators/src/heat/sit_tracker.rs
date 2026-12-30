
use std::collections::{HashMap, HashSet, VecDeque};

use crate::heat::explorer::Exec;
use crate::heat::host::{point, Mbo, Module, Out};
use crate::heat::sitline::Method;

#[derive(Debug, Clone, Copy)]
pub struct LineSettings {
    pub method: Method,
    pub span_ns: i64,
    pub min_size: Option<i64>,
    pub max_size: Option<i64>,
}

impl Default for LineSettings {
    fn default() -> Self {
        Self { method: Method::Sliding, span_ns: 60_000_000_000, min_size: None, max_size: None }
    }
}

impl LineSettings {
    fn passes(&self, size: i64) -> bool {
        self.min_size.is_none_or(|m| size >= m) && self.max_size.is_none_or(|m| size <= m)
    }
}

#[derive(Clone, Copy)]
struct Resting {
    size: i64,
    left: i64,
    traded: i64,
    iceberg: bool,
}

#[derive(Clone, Copy)]
struct Fill {
    size: i64,
    traded: i64,
    now_size: i64,
    iceberg: bool,
}

struct Aggression {
    time: i64,
    is_bid: bool,
    stop: bool,
    total: i64,
    fills: Vec<(String, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transaction {
    pub time: i64,
    pub stops: f64,
    pub icebergs: f64,
}

pub struct Generator {
    stops: LineSettings,
    icebergs: LineSettings,
    orders: HashMap<String, Resting>,
    known: HashSet<String>,
    aggressions: Vec<Aggression>,
    by_aggressor: HashMap<String, usize>,
    fills: Vec<Fill>,
    by_passive: HashMap<String, usize>,
    flush_on_trade: bool,
    now: i64,
}

impl Generator {
    pub fn new(stops: LineSettings, icebergs: LineSettings) -> Self {
        Self {
            stops,
            icebergs,
            orders: HashMap::new(),
            known: HashSet::new(),
            aggressions: Vec::new(),
            by_aggressor: HashMap::new(),
            fills: Vec::new(),
            by_passive: HashMap::new(),
            flush_on_trade: true,
            now: 0,
        }
    }

    pub fn time(&mut self, now_ns: i64) {
        self.now = now_ns;
    }

    fn flush(&mut self, out: &mut Vec<Transaction>) {
        for a in self.aggressions.drain(..) {
            let fills = a.fills.iter().map(|(_, i)| &self.fills[*i]);
            let stops: i64 = if a.stop && self.stops.passes(a.total) {
                fills.clone().map(|f| f.size).sum()
            } else {
                0
            };
            let icebergs: i64 =
                fills.filter(|f| f.iceberg && self.icebergs.passes(f.traded + f.now_size)).map(|f| f.size).sum();
            let sign = if a.is_bid { 1.0 } else { -1.0 };
            out.push(Transaction { time: a.time, stops: sign * stops as f64, icebergs: -sign * icebergs as f64 });
        }
        self.by_aggressor.clear();
        self.fills.clear();
        self.by_passive.clear();
    }

    fn updated(&mut self, id: &str, order: Resting, out: &mut Vec<Transaction>) {
        self.flush_on_trade = true;
        if let Some(&at) = self.by_aggressor.get(id) {
            self.aggressions[at].total += order.size;
            return;
        }
        if let Some(&i) = self.by_passive.get(id) {
            let f = &mut self.fills[i];
            (f.traded, f.now_size, f.iceberg) = (order.traded, order.size, order.iceberg);
        } else if !self.aggressions.is_empty() {
            self.flush(out);
        }
    }

    pub fn send(&mut self, id: &str, size: i32, out: &mut Vec<Transaction>) {
        if !self.known.insert(id.to_string()) {
            return;
        }
        let size = i64::from(size);
        let order = Resting { size, left: size, traded: 0, iceberg: false };
        self.orders.insert(id.to_string(), order);
        self.updated(id, order, out);
    }

    pub fn replace(&mut self, id: &str, size: i32, out: &mut Vec<Transaction>) {
        let Some(order) = self.orders.get_mut(id) else { return };
        let size = i64::from(size);
        order.iceberg |= order.left == 0 && size > 0;
        order.left = size;
        order.size = size;
        let order = *order;
        self.updated(id, order, out);
    }

    pub fn cancel(&mut self, id: &str, out: &mut Vec<Transaction>) {
        if !self.known.remove(id) {
            return;
        }
        let Some(order) = self.orders.remove(id) else { return };
        self.updated(id, order, out);
    }

    pub fn trade(&mut self, size: i32, bid_aggressor: bool, aggressor_id: &str, passive_id: &str, out: &mut Vec<Transaction>) {
        if size == 0 || aggressor_id.is_empty() {
            return;
        }
        if std::mem::take(&mut self.flush_on_trade) {
            self.flush(out);
        }
        let size = i64::from(size);
        let passive = (!passive_id.is_empty()).then(|| self.orders.get_mut(passive_id)).flatten();
        let known = passive.is_some();
        if let Some(order) = passive {
            order.traded += size;
            order.left -= size;
            order.iceberg |= order.left < 0;
        }
        let index = self.fills.len();
        self.fills.push(Fill { size, traded: 0, now_size: 0, iceberg: false });
        if known {
            self.by_passive.insert(passive_id.to_string(), index);
        }
        let next = self.aggressions.len();
        let at = *self.by_aggressor.entry(aggressor_id.to_string()).or_insert(next);
        if at == next {
            let stop = next > 0;
            self.aggressions.push(Aggression { time: self.now, is_bid: bid_aggressor, stop, total: 0, fills: Vec::new() });
        }
        self.aggressions[at].total += size;
        let key = match (known, passive_id) {
            (true, id) => id.to_string(),
            (false, "") => format!("missing-{index}"),
            (false, id) => format!("missing-{id}"),
        };
        let fills = &mut self.aggressions[at].fills;
        match fills.iter_mut().find(|f| f.0 == key) {
            Some(f) => f.1 = index,
            None => fills.push((key, index)),
        }
    }
}

pub struct Line {
    method: Method,
    span: i64,
    sum: f64,
    time: i64,
    window: VecDeque<(i64, f64)>,
    low: f64,
    high: f64,
    threshold: f64,
    drawn: f64,
}

impl Line {
    pub fn new(method: Method, span_ns: i64) -> Self {
        Self {
            method,
            span: span_ns.max(1),
            sum: 0.0,
            time: 0,
            window: VecDeque::new(),
            low: f64::NAN,
            high: f64::NAN,
            threshold: f64::NAN,
            drawn: f64::NAN,
        }
    }

    pub fn push(&mut self, t: i64, value: f64, out: &mut Vec<(i64, f64)>) {
        match self.method {
            Method::Sum | Method::SumSameSide => {
                let sign = |v: f64| if v == 0.0 { 0.0 } else { v.signum() };
                if self.method == Method::SumSameSide && sign(value) != sign(self.sum) {
                    self.sum = 0.0;
                }
                if value != 0.0 {
                    self.sum += value;
                    self.draw(t, self.sum, out);
                }
            }
            Method::Sliding => {
                self.window.push_back((t, value));
                self.sum += value;
                while let Some(&(_, old)) = self.window.front().filter(|e| t - e.0 > self.span) {
                    self.sum -= old;
                    self.window.pop_front();
                }
                self.draw(t, self.sum, out);
            }
            Method::Exponential => {
                let rate = std::f64::consts::LN_2 / self.span as f64;
                self.sum *= (rate * 0i64.min(self.time - t) as f64).exp();
                self.sum += value;
                self.time = t;
                self.draw(t, self.sum, out);
            }
            Method::Reset => {
                if self.time == 0 {
                    self.time = self.span.wrapping_mul((t as f64 / self.span as f64).ceil() as i64);
                }
                if t >= self.time {
                    self.time = self.time.wrapping_add(self.span);
                    self.sum = 0.0;
                    self.draw(t, 0.0, out);
                }
                self.sum += value;
                self.draw(t, self.sum, out);
            }
        }
    }

    fn draw(&mut self, t: i64, v: f64, out: &mut Vec<(i64, f64)>) {
        if (v - self.drawn).abs() < self.threshold {
            return;
        }
        self.drawn = v;
        out.push((t, v));
        if !(v <= self.high) {
            self.high = v;
            self.threshold = 0.001 * (self.high - self.low);
        }
        if !(v >= self.low) {
            self.low = v;
            self.threshold = 0.001 * (self.high - self.low);
        }
    }

    pub fn restart_range(&mut self) {
        (self.low, self.high, self.threshold, self.drawn) = (f64::NAN, f64::NAN, f64::NAN, f64::NAN);
    }
}

pub struct SitTracker {
    pub generator: Generator,
    lines: [Line; 2],
}

impl SitTracker {
    pub fn new(stops: LineSettings, icebergs: LineSettings) -> Self {
        Self {
            generator: Generator::new(stops, icebergs),
            lines: [Line::new(stops.method, stops.span_ns), Line::new(icebergs.method, icebergs.span_ns)],
        }
    }

    fn draw(&mut self, transactions: &[Transaction], out: &mut Out) {
        let mut points = Vec::new();
        for t in transactions {
            for (i, (name, value)) in [("sit.stops", t.stops), ("sit.icebergs", t.icebergs)].into_iter().enumerate() {
                self.lines[i].push(t.time, value, &mut points);
                for (_, v) in points.drain(..) {
                    point(out, name, v);
                }
            }
        }
    }
}

impl Module for SitTracker {
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_time(&mut self, now_ns: i64) {
        self.generator.time(now_ns);
    }
    fn on_depth(&mut self, _is_bid: bool, _price: i32, _size: i32) {}
    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        let mut done = Vec::new();
        self.generator.trade(e.size, e.bid_aggressor, e.aggressor_id, e.passive_id, &mut done);
        self.draw(&done, out);
    }
    fn on_mbo(&mut self, event: &Mbo, out: &mut Out) {
        let mut done = Vec::new();
        match *event {
            Mbo::Send { id, size, .. } => self.generator.send(id, size, &mut done),
            Mbo::Replace { id, size, .. } => self.generator.replace(id, size, &mut done),
            Mbo::Cancel { id } => self.generator.cancel(id, &mut done),
        }
        self.draw(&done, out);
    }
    fn on_snapshot_end(&mut self) {
        self.lines.iter_mut().for_each(Line::restart_range);
    }
}
