
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy)]
pub struct DomSettings {
    pub bar_ticks: i32,
    pub reset_current_on_bar: bool,
    pub reset_profile_on_bar: bool,
    pub reset_on_strip: bool,
    pub strip_volume: i64,
    pub reset_ms: i64,
    pub depth_levels: i32,
    pub depth_percent: i32,
}

impl Default for DomSettings {
    fn default() -> Self {
        Self {
            bar_ticks: 12,
            reset_current_on_bar: false,
            reset_profile_on_bar: false,
            reset_on_strip: false,
            strip_volume: 5000,
            reset_ms: 5000,
            depth_levels: 20,
            depth_percent: 30,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DomEvent {
    LastPrice(i32),
    Ltq { price: i32, size: i64 },
    Touched(i32),
    ResetCurrent,
    ResetProfile,
    BarSide { buy: bool, price: i32 },
    ProfileTop(i32),
    Current { bid: bool, price: i32, size: i64 },
    StripReset(i32),
    Profile { bid: bool, price: i32, side: i64, total: i64 },
    Delta { price: i32, buy: bool, size: i32, delta: i64 },
    Session { price: i32, volume: i64 },
    Quote { bid: i32, ask: i32 },
}

#[derive(Debug, Clone, Copy, Default)]
struct Current {
    bid: i64,
    ask: i64,
    bid_ms: i64,
    ask_ms: i64,
}

#[derive(Debug, Clone, Copy, Default)]
struct Volume {
    buy: i64,
    sell: i64,
    total: i64,
}

#[derive(Default)]
pub struct Dom {
    pub settings: DomSettings,
    now_ms: i64,
    last: (i32, i64),
    bar: Option<(f64, f64, f64)>,
    current: HashMap<i32, Current>,
    profile: BTreeMap<i32, Volume>,
    session: HashMap<i32, i64>,
    previous: (i32, i32),
}

impl Dom {
    pub fn new(settings: DomSettings) -> Self {
        Self { settings, ..Self::default() }
    }

    pub fn time(&mut self, now_ns: i64) {
        self.now_ms = now_ns / 1_000_000;
    }

    pub fn trade(&mut self, price: f64, size: i32, buy: bool, out: &mut Vec<DomEvent>) {
        let p = (price + 0.5).floor() as i32;
        let size64 = i64::from(size);
        out.push(DomEvent::LastPrice(p));
        if self.last.0 != p {
            out.push(DomEvent::Ltq { price: self.last.0, size: 0 });
        }
        if size == 0 {
            return;
        }
        self.last = if self.last.0 == p { (p, self.last.1 + size64) } else { (p, size64) };
        out.push(DomEvent::Ltq { price: p, size: self.last.1 });
        out.push(DomEvent::Touched(p));

        let (high, low, _) = self.bar.unwrap_or((price, price, price));
        if (high - low).abs() < f64::from(self.settings.bar_ticks) || !(price > high) && !(price < low) {
            self.bar = Some((high.max(price), low.min(price), price));
        } else {
            if self.settings.reset_current_on_bar {
                out.push(DomEvent::ResetCurrent);
                self.current.clear();
            }
            if self.settings.reset_profile_on_bar {
                out.push(DomEvent::ResetProfile);
                self.profile.clear();
                out.push(DomEvent::BarSide { buy, price: p });
            }
            let close = self.bar.map_or(price, |b| b.2);
            self.bar = Some((close.max(price), close.min(price), price));
        }

        if let Some((&top, _)) = self.profile.last_key_value() {
            out.push(DomEvent::ProfileTop(top));
        }
        let mut current = self.current.get(&p).copied().unwrap_or_default();
        if buy {
            current.ask += size64;
            current.ask_ms = self.now_ms;
            out.push(DomEvent::Current { bid: false, price: p, size: current.ask });
        } else {
            current.bid += size64;
            current.bid_ms = self.now_ms;
            out.push(DomEvent::Current { bid: true, price: p, size: current.bid });
        }
        let mut volume = self.profile.get(&p).copied().unwrap_or_default();
        if buy {
            volume.buy += size64;
        } else {
            volume.sell += size64;
        }
        volume.total += size64;
        let stripped = self.settings.reset_on_strip && volume.total >= self.settings.strip_volume;
        if stripped {
            out.push(DomEvent::StripReset(p));
            out.push(DomEvent::ResetProfile);
            self.profile.clear();
        } else {
            let side = if buy { volume.buy } else { volume.sell };
            out.push(DomEvent::Profile { bid: !buy, price: p, side, total: volume.total });
            self.profile.insert(p, volume);
        }
        out.push(DomEvent::Delta { price: p, buy, size, delta: volume.buy - volume.sell });
        self.current.insert(p, current);
        let session = self.session.entry(p).or_insert(0);
        *session += size64;
        out.push(DomEvent::Session { price: p, volume: *session });
    }

    pub fn bbo(&mut self, bid: i32, ask: i32, out: &mut Vec<DomEvent>) {
        if self.previous.0 == 0 {
            self.previous = (bid, ask);
        }
        let (old_bid, old_ask) = self.previous;
        out.push(DomEvent::Quote { bid, ask });
        let (now, reset) = (self.now_ms, self.settings.reset_ms);
        if ask != old_ask {
            if let Some(c) = self.current.get_mut(&ask) {
                if c.ask_ms != 0 && now - c.ask_ms >= reset {
                    (c.ask, c.ask_ms) = (0, 0);
                    out.push(DomEvent::Current { bid: false, price: ask, size: 0 });
                }
                if let Some(old) = self.current.get_mut(&old_ask) {
                    old.ask_ms = now;
                }
            } else {
                self.current.insert(ask, Current { ask_ms: now, ..Current::default() });
            }
        }
        if bid != old_bid {
            if let Some(c) = self.current.get_mut(&bid) {
                if c.bid_ms != 0 && now - c.bid_ms >= reset {
                    (c.bid, c.bid_ms) = (0, 0);
                    out.push(DomEvent::Current { bid: true, price: bid, size: 0 });
                }
                if let Some(old) = self.current.get_mut(&old_bid) {
                    old.bid_ms = now;
                }
            } else {
                self.current.insert(bid, Current { bid_ms: now, ..Current::default() });
            }
        }
        self.previous = (bid, ask);
    }

    pub fn depth_highlight(&self, bids: &BTreeMap<i32, i64>, asks: &BTreeMap<i32, i64>) -> i32 {
        let levels = self.settings.depth_levels;
        let sum = |book: &BTreeMap<i32, i64>, best: Option<i32>, step: i32| {
            best.map_or(0i32, |best| {
                (0..levels).fold(0i32, |s, k| (i64::from(s) + book.get(&(best + k * step)).copied().unwrap_or(0)) as i32)
            })
        };
        let bid = sum(bids, bids.keys().next_back().copied(), -1);
        let ask = sum(asks, asks.keys().next().copied(), 1);
        let mean = f64::from(bid.wrapping_add(ask) / (levels * 2).max(1));
        (mean + mean * (f64::from(self.settings.depth_percent) / 100.0)) as i32
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct AveragePrice {
    pub quantity: i32,
    cost: f64,
    pub realized: f64,
    pub average: f64,
}

impl AveragePrice {
    pub fn fill(&mut self, qty: i32, price: f64) {
        let total = qty + self.quantity;
        let (side, held) = (qty.signum(), self.quantity.signum());
        let closed = if held != side { self.quantity.abs().min(qty.abs()) * side } else { 0 };
        let opened = if held == side { qty } else { qty - closed };
        let mut cost = self.cost + f64::from(opened) * price;
        if self.quantity != 0 {
            cost += f64::from(closed) * self.cost / f64::from(self.quantity);
            self.realized += f64::from(closed) * (self.cost / f64::from(self.quantity) - price);
        }
        self.quantity = total;
        self.cost = cost;
        self.average = if total != 0 { cost / f64::from(total) } else { 0.0 };
    }
}
