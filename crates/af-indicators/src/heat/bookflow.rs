
use std::collections::{BTreeMap, HashMap, VecDeque};

use regex::Regex;

use crate::heat::explorer::Exec;
use crate::heat::host::{point, Mbo, Module, Out};

const TICK_NS: i64 = 100_000_000;
const SECOND_NS: i64 = 1_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    Contains,
    StartsWith,
    EndsWith,
    RegEx,
}

#[derive(Debug, Clone)]
pub struct Change {
    pub show_changed: bool,
    pub price_or_size: bool,
    pub show_after_trade: bool,
    pub closer: bool,
    pub further: bool,
    pub up: bool,
    pub down: bool,
}

#[derive(Debug, Clone)]
pub struct OrderId {
    pub pattern_mode: bool,
    pub pattern: Pattern,
    pub text: String,
    pub keep: bool,
    pub by_aggressive_side: bool,
    pub order_brokers: Vec<String>,
    pub trade_brokers: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum Filter {
    Size { min: f64, max: f64 },
    SizePercent { percentage: f64, exclude_lowest: bool, threshold: f64 },
    Change(Change),
    OrderId(OrderId),
    DistributionBySize { split: bool },
    PriceInversion { symbol_mode: bool },
    BotRemover { size: i32, price_changes: i32, lifetime_s: i64 },
    OrdersPerPrice,
    AverageSize,
    Duration { seconds: i64 },
    Canceled { seconds: i64 },
}

impl Filter {
    pub fn parse(spec: &str) -> Option<Self> {
        let mut words = spec.split(' ');
        let kind = words.next()?;
        let kv: HashMap<&str, &str> = words.filter_map(|w| w.split_once('=')).collect();
        let num = |k: &str, d: f64| kv.get(k).map_or(Some(d), |v| v.parse().ok());
        let flag = |k: &str, d: bool| kv.get(k).map_or(Some(d), |v| v.parse().ok());
        let seconds = |d: f64| {
            Some((num("hours", 0.0)? * 3600.0 + num("minutes", 0.0)? * 60.0 + num("seconds", d)?) as i64)
        };
        Some(match kind {
            "size" => Self::Size { min: num("minSize", 1.0)?, max: num("maxSize", 10.0)? },
            "percent" => Self::SizePercent {
                percentage: num("percentage", 20.0)?,
                exclude_lowest: flag("isExcludeLowestPriceLevel", true)?,
                threshold: 0.0,
            },
            "change" => Self::Change(Change {
                show_changed: flag("isShowOrdersThatChanged", true)?,
                price_or_size: flag("isChangePriceOrSize", true)?,
                show_after_trade: flag("isShowOrderThatChangedAsResultOfTrade", false)?,
                closer: flag("isOrdersChangedCloserToBbo", true)?,
                further: flag("isOrdersChangedFurtherFromBbo", true)?,
                up: flag("isOrdersChangedUpSize", true)?,
                down: flag("isOrdersChangedDownSize", true)?,
            }),
            "id" => {
                let pattern = match kv.get("currentPatternType").copied().unwrap_or("Contains") {
                    "Contains" => Pattern::Contains,
                    "Starts_With" => Pattern::StartsWith,
                    "Ends_With" => Pattern::EndsWith,
                    "Reg_Ex" => Pattern::RegEx,
                    _ => return None,
                };
                let text = kv.get("patternMap").and_then(|v| v.split_once(':')).map_or("1", |p| p.1);
                let list = |k: &str| kv.get(k).map_or_else(Vec::new, |v| v.split(',').map(String::from).collect());
                Self::OrderId(OrderId {
                    pattern_mode: flag("isPatternMode", true)?,
                    pattern,
                    text: text.to_string(),
                    keep: flag("isKeepPattern", true)?,
                    by_aggressive_side: flag("isFilterByAggressiveSide", false)?,
                    order_brokers: list("orderBrokers"),
                    trade_brokers: list("tradeBrokers"),
                })
            }
            "bysize" => Self::DistributionBySize { split: flag("isSplit", true)? },
            "invert" => Self::PriceInversion { symbol_mode: flag("isInvertingSymbolMode", false)? },
            "bot" => Self::BotRemover {
                size: num("sizeThreshold", 0.0)? as i32,
                price_changes: num("priceChangesThreshold", 0.0)? as i32,
                lifetime_s: num("lifeTimeThreshold", 0.0)? as i64,
            },
            "perprice" => Self::OrdersPerPrice,
            "average" => Self::AverageSize,
            "duration" => Self::Duration { seconds: seconds(1.0)? },
            "canceled" => Self::Canceled { seconds: seconds(10.0)? },
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ev {
    Send { id: String, bid: bool, price: i32, size: i32 },
    Replace { id: String, price: i32, size: i32 },
    Cancel { id: String },
    Depth { bid: bool, price: i32, value: i32 },
    Trade { price: f64, size: i32, bid_aggressor: bool, start: bool, end: bool },
    Resync,
}

#[derive(Default, Clone, Copy)]
struct Flags {
    down: bool,
    up: bool,
    further: bool,
    closer: bool,
    traded: bool,
}

impl Flags {
    fn update(&mut self, old_price: i32, old_size: i32, price: i32, size: i32, bid: bool) {
        if old_size > size {
            self.down = true;
        } else if old_size < size {
            self.up = true;
        }
        if old_price != price {
            if (bid && old_price < price) || (!bid && old_price > price) {
                self.closer = true;
            } else {
                self.further = true;
            }
        }
    }
}

struct Order {
    bid: bool,
    price: i32,
    size: i32,
    hidden: bool,
    price_changes: i32,
    flags: Flags,
}

#[derive(Default)]
struct Level {
    ids: Vec<String>,
    total: i32,
    count: i32,
}

#[derive(Default)]
struct Book {
    asks: BTreeMap<i32, Level>,
    bids: BTreeMap<i32, Level>,
    orders: HashMap<String, Order>,
}

impl Book {
    fn side(&mut self, bid: bool) -> &mut BTreeMap<i32, Level> {
        if bid { &mut self.bids } else { &mut self.asks }
    }

    fn level(&self, price: i32, bid: bool) -> Option<&Level> {
        if bid { self.bids.get(&price) } else { self.asks.get(&price) }
    }

    fn total(&self, price: i32, bid: bool) -> i32 {
        self.level(price, bid).map_or(0, |l| l.total)
    }

    fn count(&self, price: i32, bid: bool) -> i32 {
        self.level(price, bid).map_or(0, |l| l.count)
    }

    fn join(&mut self, id: &str, bid: bool, price: i32, size: i32, hidden: bool) {
        let level = self.side(bid).entry(price).or_default();
        if !level.ids.iter().any(|i| i == id) {
            level.ids.push(id.to_string());
        }
        if !hidden {
            level.total = level.total.wrapping_add(size);
            level.count += i32::from(size != 0);
        }
    }

    fn leave(&mut self, id: &str, bid: bool, price: i32, size: i32, hidden: bool) {
        let side = self.side(bid);
        let Some(level) = side.get_mut(&price) else { return };
        level.ids.retain(|i| i != id);
        if !hidden {
            level.total = level.total.wrapping_sub(size);
            level.count -= i32::from(size != 0);
        }
        if level.ids.is_empty() {
            side.remove(&price);
        }
    }

    fn add(&mut self, id: &str, order: Order) {
        self.join(id, order.bid, order.price, order.size, order.hidden);
        self.orders.insert(id.to_string(), order);
    }

    fn update(&mut self, id: &str, price: i32, size: i32, hidden: bool) {
        let Some(o) = self.orders.get_mut(id) else { return };
        if price != o.price {
            o.price_changes += 1;
        }
        let (bid, was_price, was_size, was_hidden) = (o.bid, o.price, o.size, o.hidden);
        if price != was_price || hidden != was_hidden || (was_size == 0 && size != 0) {
            (o.price, o.size, o.hidden) = (price, size, hidden);
            self.leave(id, bid, was_price, was_size, was_hidden);
            self.join(id, bid, price, size, hidden);
        } else {
            o.size = size;
            if !hidden {
                if let Some(level) = self.side(bid).get_mut(&price) {
                    level.total = level.total.wrapping_add(size.wrapping_sub(was_size));
                }
            }
        }
    }

    fn remove(&mut self, id: &str) {
        if let Some(o) = self.orders.remove(id) {
            self.leave(id, o.bid, o.price, o.size, o.hidden);
        }
    }
}

#[derive(Clone)]
struct Send {
    id: String,
    bid: bool,
    price: i32,
    size: i32,
    price_changes: i32,
    history: Vec<Stored>,
    fresh: bool,
}

#[derive(Clone, Copy)]
enum Stored {
    Send { price: i32, size: i32 },
    Replace { price: i32, size: i32 },
}

struct Held {
    born: i64,
    events: Vec<Stored>,
    remaining: i32,
    price_changes: i32,
    price: i32,
    size: i32,
    bid: bool,
}

impl Held {
    fn new(s: &Send, born: i64) -> Self {
        Self {
            born,
            events: vec![Stored::Send { price: s.price, size: s.size }],
            remaining: s.size,
            price_changes: 0,
            price: s.price,
            size: s.size,
            bid: s.bid,
        }
    }

    fn replace(&mut self, price: i32, size: i32) {
        if price != self.price {
            self.price_changes += 1;
        }
        (self.price, self.size, self.remaining) = (price, size, size);
        self.events.push(Stored::Replace { price, size });
    }
}

fn bucket(key: &str, capacity: usize) -> usize {
    let h = key.encode_utf16().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(u32::from(c)));
    (h ^ (h >> 16)) as usize & (capacity - 1)
}

struct HeldMap {
    keys: Vec<String>,
    map: HashMap<String, Held>,
    capacity: usize,
}

impl Default for HeldMap {
    fn default() -> Self {
        Self { keys: Vec::new(), map: HashMap::new(), capacity: 16 }
    }
}

impl HeldMap {
    fn put(&mut self, id: &str, held: Held) {
        if self.map.insert(id.to_string(), held).is_none() {
            self.keys.push(id.to_string());
            if self.map.len() > self.capacity * 3 / 4 {
                self.capacity *= 2;
            }
        }
    }

    fn remove(&mut self, id: &str) -> Option<Held> {
        let held = self.map.remove(id)?;
        self.keys.retain(|k| k != id);
        Some(held)
    }

    fn iteration_order(&self) -> Vec<String> {
        let mut keys = self.keys.clone();
        keys.sort_by_key(|k| bucket(k, self.capacity));
        keys
    }
}

#[derive(Clone, Copy)]
enum Rule {
    Age { age_ns: i64, size: i32, price_changes: i32, strict: bool },
    Canceled { show_ns: i64 },
}

struct Prefilter {
    rule: Rule,
    held: HeldMap,
    next_tick: i64,
    released: Vec<String>,
    expiring: BTreeMap<i64, VecDeque<String>>,
    crossed: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Version {
    V3,
    V249,
    V111,
}

pub struct BookFlow {
    filters: Vec<Filter>,
    regex: Option<Regex>,
    book: Book,
    pre: Option<Prefilter>,
    raw: HashMap<String, (bool, i32, i32)>,
    pips: f64,
    size_multiplier: f64,
    now: i64,
    version: Version,
    in_trade: bool,
    out: Vec<Ev>,
}

impl BookFlow {
    pub fn new(filters: Vec<Filter>, pips: f64, size_multiplier: f64) -> Self {
        let regex = filters.iter().find_map(|f| match f {
            Filter::OrderId(s) if s.pattern == Pattern::RegEx => Regex::new(&s.text).ok(),
            _ => None,
        });
        let rule = filters
            .iter()
            .find_map(|f| match *f {
                Filter::Duration { seconds } => Some(Rule::Age {
                    age_ns: seconds.saturating_mul(SECOND_NS),
                    size: i32::MAX,
                    price_changes: i32::MAX,
                    strict: true,
                }),
                _ => None,
            })
            .or_else(|| {
                filters.iter().find_map(|f| match *f {
                    Filter::Canceled { seconds } => Some(Rule::Canceled { show_ns: seconds.saturating_mul(SECOND_NS) }),
                    _ => None,
                })
            })
            .or_else(|| {
                filters.iter().find_map(|f| match *f {
                    Filter::BotRemover { size, price_changes, lifetime_s } => Some(Rule::Age {
                        age_ns: lifetime_s.saturating_mul(SECOND_NS),
                        size,
                        price_changes,
                        strict: false,
                    }),
                    _ => None,
                })
            });
        let pre = rule.map(|rule| Prefilter {
            rule,
            held: HeldMap::default(),
            next_tick: 0,
            released: Vec::new(),
            expiring: BTreeMap::new(),
            crossed: Vec::new(),
        });
        Self {
            filters,
            regex,
            book: Book::default(),
            pre,
            raw: HashMap::new(),
            pips,
            size_multiplier,
            now: 0,
            version: Version::V3,
            in_trade: false,
            out: Vec::new(),
        }
    }

    pub fn v249(filters: Vec<Filter>, pips: f64, size_multiplier: f64) -> Self {
        Self { version: Version::V249, ..Self::new(filters, pips, size_multiplier) }
    }

    pub fn v111(filters: Vec<Filter>, pips: f64, size_multiplier: f64) -> Self {
        Self { version: Version::V111, ..Self::new(filters, pips, size_multiplier) }
    }

    fn in_any_range(&self, size: i32) -> bool {
        let mut ranges = self.filters.iter().filter(|f| matches!(f, Filter::Size { .. })).peekable();
        ranges.peek().is_none() || ranges.any(|f| self.size_passes(f, size))
    }

    pub fn drain(&mut self) -> std::vec::Drain<'_, Ev> {
        self.out.drain(..)
    }

    fn scaled(&self, size: i32) -> f64 {
        f64::from(size) / self.size_multiplier
    }

    pub fn apply_percent(&mut self) {
        let best_bid = self.raw.values().filter(|o| o.0).map(|o| o.1).max();
        let lowest_bid = self.raw.values().filter(|o| o.0).map(|o| o.1).min();
        let floor = match (best_bid, lowest_bid) {
            (Some(best), Some(low)) if low < best.wrapping_mul(2) / 100 => best.wrapping_mul(2) / 100,
            _ => 0,
        };
        for f in &mut self.filters {
            if let Filter::SizePercent { percentage, exclude_lowest, threshold } = f {
                let floor = if *exclude_lowest { f64::from(floor) } else { -1.0 };
                let mut sizes: Vec<i32> =
                    self.raw.values().filter(|o| f64::from(o.1) > floor).map(|o| o.2).collect();
                sizes.sort_unstable();
                sizes.dedup();
                let index = sizes.len() as i64 * i64::from(100 - *percentage as i32) / 100;
                *threshold = usize::try_from(index)
                    .ok()
                    .and_then(|i| sizes.get(i))
                    .map_or(0.0, |&s| f64::from(s) / self.size_multiplier);
            }
        }
    }

    fn inverted(&self, price: i32) -> i32 {
        (1.0 / (f64::from(price) * self.pips) / self.pips).ceil() as i32
    }

    fn depth_value(&mut self, price: i32, bid: bool) {
        let by_size = self.filters.iter().find_map(|f| match *f {
            Filter::DistributionBySize { split } => Some(split),
            _ => None,
        });
        let has = |want: fn(&Filter) -> bool| self.filters.iter().any(want);
        let (mut price, mut bid) = (price, bid);
        let value = if let Some(split) = by_size {
            let n = if price != 0 && split {
                let n = self.book.total(price, bid);
                if if self.version == Version::V3 { (price > 0) == bid } else { bid } {
                    price = price.wrapping_neg();
                }
                n
            } else {
                let n = self.book.total(price, true).wrapping_add(self.book.total(price, false));
                bid = true;
                n
            };
            if self.version != Version::V3 {
                (f64::from(n) * self.size_multiplier) as i32
            } else {
                n.wrapping_mul(self.size_multiplier as i32)
            }
        } else if has(|f| matches!(f, Filter::OrdersPerPrice)) {
            (f64::from(self.book.count(price, bid)) * self.size_multiplier + 0.5).floor() as i32
        } else if has(|f| matches!(f, Filter::AverageSize)) && self.book.total(price, bid) > 0 {
            (self.book.total(price, bid) as f32 / self.book.count(price, bid) as f32 + 0.5).floor() as i32
        } else {
            self.book.total(price, bid)
        };
        self.out.push(Ev::Depth { bid, price, value });
    }

    fn size_passes(&self, filter: &Filter, size: i32) -> bool {
        let size = self.scaled(size);
        match *filter {
            Filter::Size { min, max } => size >= min && size <= max,
            Filter::SizePercent { threshold, .. } => size >= threshold,
            _ => true,
        }
    }

    fn change_passes(c: &Change, f: Flags) -> bool {
        let price = c.further && f.further || c.closer && f.closer;
        let size = c.down && f.down || c.up && f.up;
        let changed = if c.price_or_size { price || size } else { price && size };
        changed == c.show_changed
    }

    fn id_passes(&self, s: &OrderId, id: &str, trade: bool) -> bool {
        if id.is_empty() {
            return false;
        }
        if s.pattern_mode {
            let found = match s.pattern {
                Pattern::Contains => id.contains(&s.text),
                Pattern::StartsWith => id.starts_with(&s.text),
                Pattern::EndsWith => id.ends_with(&s.text),
                Pattern::RegEx => match &self.regex {
                    Some(r) => r.is_match(id),
                    None => return !s.keep,
                },
            };
            return s.keep == found;
        }
        let broker = id.split("@@@").next().unwrap_or("");
        let selected = if trade { &s.trade_brokers } else { &s.order_brokers };
        selected.iter().any(|b| b == broker)
    }

    fn filter_send(&mut self, s: &mut Send) -> bool {
        let mut pass = true;
        let mut flags = Flags::default();
        if self.version == Version::V111 {
            pass = self.in_any_range(s.size);
        }
        for i in 0..self.filters.len() {
            match &self.filters[i] {
                f @ (Filter::Size { .. } | Filter::SizePercent { .. }) if self.version != Version::V111 => {
                    pass = self.size_passes(f, s.size)
                }
                Filter::Change(c) => {
                    let (mut price, mut size) = (0, 0);
                    for e in &s.history {
                        match *e {
                            Stored::Send { price: p, size: n } => (price, size) = (p, n),
                            Stored::Replace { price: p, size: n } => flags.update(price, size, p, n, s.bid),
                        }
                    }
                    pass = Self::change_passes(c, flags);
                }
                Filter::OrderId(o) => pass = self.id_passes(o, &s.id, false),
                Filter::DistributionBySize { .. } => {
                    s.price = s.size;
                    s.size = 1;
                }
                &Filter::PriceInversion { symbol_mode } => {
                    s.price = if symbol_mode { self.inverted(s.price) } else { s.price.wrapping_neg() };
                    s.bid = !s.bid;
                }
                _ => {}
            }
            if !pass && self.version != Version::V111 {
                break;
            }
        }
        let order = Order {
            bid: s.bid,
            price: s.price,
            size: s.size,
            hidden: !pass,
            price_changes: s.price_changes,
            flags,
        };
        self.book.add(&s.id, order);
        pass
    }

    fn filter_replace(&mut self, id: &str, price: &mut i32, size: &mut i32) -> bool {
        let mut pass = true;
        if self.version == Version::V111 {
            let Some(o) = self.book.orders.get(id) else { return false };
            pass = if o.size != *size { self.in_any_range(*size) } else { !o.hidden };
        }
        for i in 0..self.filters.len() {
            let Some(o) = self.book.orders.get(id) else { return false };
            let (was_price, was_size, bid) = (o.price, o.size, o.bid);
            let (hidden, changes, mut flags) = (o.hidden, o.price_changes, o.flags);
            match &self.filters[i] {
                f @ (Filter::Size { .. } | Filter::SizePercent { .. }) if self.version != Version::V111 => {
                    pass = self.size_passes(f, *size)
                }
                Filter::Change(c) => {
                    if c.show_after_trade || !flags.traded {
                        flags.update(was_price, was_size, *price, *size, bid);
                    }
                    pass = Self::change_passes(c, flags);
                    if let Some(o) = self.book.orders.get_mut(id) {
                        o.flags = flags;
                    }
                }
                Filter::OrderId(_) => pass = !hidden,
                Filter::DistributionBySize { .. } => {
                    *price = *size;
                    *size = 1;
                }
                &Filter::PriceInversion { symbol_mode } => {
                    *price = if symbol_mode { self.inverted(*price) } else { price.wrapping_neg() };
                }
                &Filter::BotRemover { size: max, price_changes, .. } => {
                    let moved = changes + i32::from(*price != was_price);
                    pass = self.scaled(*size) < f64::from(max) || moved < price_changes;
                }
                _ => {}
            }
            if !pass && self.version != Version::V111 {
                break;
            }
        }
        self.book.update(id, *price, *size, !pass);
        pass
    }

    fn process_send(&mut self, mut s: Send) {
        if s.fresh {
            if let Some(pre) = &mut self.pre {
                pre.held.put(&s.id.clone(), Held::new(&s, self.now));
                return;
            }
        }
        if self.filter_send(&mut s) {
            self.out.push(Ev::Send { id: s.id, bid: s.bid, price: s.price, size: s.size });
            self.depth_value(s.price, s.bid);
        }
    }

    fn process_replace(&mut self, id: &str, mut price: i32, mut size: i32, fresh: bool) {
        if fresh {
            if let Some(mut pre) = self.pre.take() {
                if let Some(held) = pre.held.map.get_mut(id) {
                    held.replace(price, size);
                } else {
                    match pre.rule {
                        Rule::Canceled { .. } => self.out.push(Ev::Resync),
                        Rule::Age { .. } if pre.released.iter().any(|r| r == id) => {
                            self.process_replace(id, price, size, false)
                        }
                        Rule::Age { .. } => {}
                    }
                }
                self.pre = Some(pre);
                return;
            }
        }
        let Some(o) = self.book.orders.get(id) else {
            self.out.push(Ev::Resync);
            return;
        };
        let (was_price, was_hidden, bid) = (o.price, o.hidden, o.bid);
        let hidden = !self.filter_replace(id, &mut price, &mut size);
        match (hidden, was_hidden) {
            (false, false) => {
                self.out.push(Ev::Replace { id: id.to_string(), price, size });
                self.depth_value(price, bid);
                if was_price != price {
                    self.depth_value(was_price, bid);
                }
            }
            (false, true) => {
                self.out.push(Ev::Send { id: id.to_string(), bid, price, size });
                self.depth_value(price, bid);
            }
            (true, false) => {
                self.out.push(Ev::Cancel { id: id.to_string() });
                self.depth_value(was_price, bid);
            }
            (true, true) => {}
        }
    }

    fn process_cancel(&mut self, id: &str, fresh: bool) {
        let before = self.book.orders.get(id).map(|o| (o.price, o.bid));
        if fresh {
            if let Some(mut pre) = self.pre.take() {
                self.prefilter_cancel(&mut pre, id);
                self.pre = Some(pre);
                return;
            }
        }
        let Some(o) = self.book.orders.get(id) else {
            self.out.push(Ev::Resync);
            return;
        };
        let visible = !o.hidden;
        self.book.remove(id);
        if let (true, Some((price, bid))) = (visible, before) {
            self.out.push(Ev::Cancel { id: id.to_string() });
            self.depth_value(price, bid);
        }
    }

    fn prefilter_cancel(&mut self, pre: &mut Prefilter, id: &str) {
        let held = pre.held.remove(id);
        match pre.rule {
            Rule::Age { .. } => {
                if held.is_none() {
                    if let Some(i) = pre.released.iter().position(|r| r == id) {
                        pre.released.remove(i);
                        self.process_cancel(id, false);
                    }
                }
            }
            Rule::Canceled { show_ns } => {
                let Some(held) = held else {
                    self.process_cancel(id, false);
                    return;
                };
                if held.remaining == 0 {
                    return;
                }
                self.clear_crossed(pre, held.price, held.bid);
                self.process_send(Send {
                    id: id.to_string(),
                    bid: held.bid,
                    price: held.price,
                    size: held.size,
                    price_changes: 0,
                    history: Vec::new(),
                    fresh: false,
                });
                pre.expiring.entry(self.now.saturating_add(show_ns)).or_default().push_back(id.to_string());
            }
        }
    }

    fn clear_crossed(&mut self, pre: &mut Prefilter, price: i32, bid: bool) {
        let levels: Vec<Vec<String>> = if bid {
            self.book.asks.range(..price.saturating_add(1)).map(|l| l.1.ids.clone()).collect()
        } else {
            self.book.bids.range(price..).rev().map(|l| l.1.ids.clone()).collect()
        };
        for mut ids in levels {
            let capacity = (((ids.len() as f64) / 0.75).ceil() as usize).next_power_of_two();
            ids.sort_by_key(|k| bucket(k, capacity));
            for id in ids {
                pre.crossed.push(id.clone());
                self.process_cancel(&id, false);
            }
        }
    }

    fn tick(&mut self, now: i64) {
        let Some(mut pre) = self.pre.take() else { return };
        if now > pre.next_tick {
            match pre.rule {
                Rule::Age { age_ns, size, price_changes, strict } => {
                    if pre.next_tick == 0 {
                        pre.next_tick = now;
                    }
                    for id in pre.held.iteration_order() {
                        let Some(h) = pre.held.map.get(&id) else { continue };
                        let old = age_ns <= now - h.born;
                        let small = self.scaled(h.size) < f64::from(size);
                        let calm = h.price_changes < price_changes;
                        let release = if strict {
                            old
                        } else if old {
                            small || calm
                        } else {
                            small
                        };
                        if !release {
                            continue;
                        }
                        let Some(h) = pre.held.remove(&id) else { continue };
                        pre.released.push(id.clone());
                        self.process_send(Send {
                            id,
                            bid: h.bid,
                            price: h.price,
                            size: h.size,
                            price_changes: h.price_changes,
                            history: h.events,
                            fresh: false,
                        });
                    }
                    pre.next_tick += TICK_NS;
                }
                Rule::Canceled { .. } => {
                    while let Some(entry) = pre.expiring.first_entry().filter(|e| *e.key() < now) {
                        for id in entry.remove() {
                            match pre.crossed.iter().position(|c| *c == id) {
                                Some(i) => {
                                    pre.crossed.remove(i);
                                }
                                None => self.process_cancel(&id, false),
                            }
                        }
                    }
                    pre.next_tick = now + TICK_NS;
                }
            }
        }
        self.pre = Some(pre);
    }

    pub fn time(&mut self, now: i64) {
        self.now = now;
        self.tick(now);
    }

    pub fn send(&mut self, id: &str, bid: bool, price: i32, size: i32) {
        self.raw.insert(id.to_string(), (bid, price, size));
        self.process_send(Send {
            id: id.to_string(),
            bid,
            price,
            size,
            price_changes: 0,
            history: Vec::new(),
            fresh: true,
        });
    }

    pub fn replace(&mut self, id: &str, price: i32, size: i32) {
        if let Some(o) = self.raw.get_mut(id) {
            (o.1, o.2) = (price, size);
        }
        self.process_replace(id, price, size, true);
    }

    pub fn cancel(&mut self, id: &str) {
        self.raw.remove(id);
        self.process_cancel(id, true);
    }

    pub fn trade(&mut self, e: &Exec) {
        if let Some(pre) = &mut self.pre {
            if matches!(pre.rule, Rule::Canceled { .. }) {
                for id in [e.passive_id, e.aggressor_id] {
                    if let Some(h) = pre.held.map.get_mut(id) {
                        h.remaining = h.remaining.wrapping_sub(e.size);
                    }
                }
            }
        }
        let mut pass = true;
        let mut price = f64::from(e.price);
        let (mut bid_aggressor, mut start, mut end) = (e.bid_aggressor, e.execution_start, e.execution_end);
        for i in 0..self.filters.len() {
            match &self.filters[i] {
                Filter::Change(_) => {
                    for id in [e.aggressor_id, e.passive_id] {
                        if let Some(o) = self.book.orders.get_mut(id) {
                            o.flags.traded = true;
                        }
                    }
                }
                Filter::OrderId(o) if self.version == Version::V249 => {
                    let id = if o.by_aggressive_side { e.aggressor_id } else { e.passive_id };
                    pass = self.id_passes(o, id, true);
                    if pass {
                        (start, end) = (true, true);
                    }
                }
                Filter::OrderId(o) => {
                    if e.execution_end {
                        pass = self.in_trade;
                        self.in_trade = false;
                    } else {
                        let id = if o.by_aggressive_side { e.aggressor_id } else { e.passive_id };
                        pass = self.id_passes(o, id, true);
                        if !self.in_trade && pass {
                            start = true;
                            self.in_trade = true;
                        }
                    }
                }
                Filter::DistributionBySize { .. } => pass = false,
                &Filter::PriceInversion { symbol_mode } => {
                    price = if symbol_mode { f64::from(self.inverted(price as i32)) } else { -price };
                    bid_aggressor = !bid_aggressor;
                }
                _ => {}
            }
            if !pass {
                break;
            }
        }
        if pass {
            self.out.push(Ev::Trade { price, size: e.size, bid_aggressor, start, end });
        }
    }

    fn publish(&mut self, out: &mut Out) {
        for e in self.out.drain(..) {
            match e {
                Ev::Depth { bid, price, value } => {
                    let side = if bid { "bid" } else { "ask" };
                    point(out, &format!("depth.{side}.price"), f64::from(price));
                    point(out, &format!("depth.{side}.value"), f64::from(value));
                }
                Ev::Trade { price, size, bid_aggressor, .. } => {
                    point(out, "trade.price", price);
                    point(out, if bid_aggressor { "trade.buy" } else { "trade.sell" }, f64::from(size));
                }
                Ev::Send { .. } => point(out, "order.send", 1.0),
                Ev::Replace { .. } => point(out, "order.replace", 1.0),
                Ev::Cancel { .. } => point(out, "order.cancel", 1.0),
                Ev::Resync => point(out, "resync", 1.0),
            }
        }
    }
}

impl Module for BookFlow {
    fn interval_ns(&self) -> Option<i64> {
        self.pre.as_ref().map(|_| TICK_NS)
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
    fn on_interval(&mut self, out: &mut Out) {
        self.tick(self.now);
        self.publish(out);
    }
    fn on_mbo(&mut self, event: &Mbo, out: &mut Out) {
        self.tick(self.now);
        match *event {
            Mbo::Send { id, is_bid, price, size } => self.send(id, is_bid, price, size),
            Mbo::Replace { id, price, size } => self.replace(id, price, size),
            Mbo::Cancel { id } => self.cancel(id),
        }
        self.publish(out);
    }
    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        self.tick(self.now);
        self.trade(e);
        self.publish(out);
    }
    fn on_trade(&mut self, _price: f64, _size: i32, _out: &mut Out) {}
    fn on_snapshot_end(&mut self) {
        self.apply_percent();
    }
}
