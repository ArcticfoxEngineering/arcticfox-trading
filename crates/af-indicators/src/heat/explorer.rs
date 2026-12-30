
use crate::heat::trend::{AtrSettings, TrendAtr};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use crate::heat::common::{
    AfterZeroCross, HalfLifeDecaySum, Immediate, OnPeak, OnPeakParams, RollingCountWindow, StopVolume,
    Thresholds, VolumeSignal,
};

use crate::heat::host::{point, Module, Out};

const MS: i64 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerMode {
    OnMax,
    Immediately,
    AfterZeroCross,
}

#[derive(Debug, Clone, Copy)]
pub struct MarketSignal {
    pub thresholds: Thresholds,
    pub mode: TriggerMode,
    pub peak: OnPeakParams,
}

impl Default for MarketSignal {
    fn default() -> Self {
        Self {
            thresholds: Thresholds { positive: 500.0, negative: 500.0 },
            mode: TriggerMode::AfterZeroCross,
            peak: OnPeakParams { reversal_percent: 10, backoff_minutes: 0, backoff_levels: 0 },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ExplorerSettings {
    pub sweep_min_range: i32,
    pub sweep_volume: f64,
    pub stop_sweep_volume: f64,
    pub legacy: bool,
    pub stop_run_min_range: i32,
    pub stop_run_volume: (f64, f64),
    pub absorption_volume: f64,
    pub absorption_window_s: f64,
    pub spike_volume: (f64, f64),
    pub spike_min_range: i32,
    pub spike_ratio: f64,
    pub spike_window_s: f64,
    pub stop_volume: Thresholds,
    pub stop_volume_half_life_s: i32,
    pub market_volume_half_life_s: i32,
    pub signals: [MarketSignal; 3],
    pub pace_window_buckets: usize,
    pub speed_window_buckets: usize,
    pub full_depth: bool,
    pub ordered_ids: bool,
    pub stop_trace: bool,
}

impl Default for ExplorerSettings {
    fn default() -> Self {
        Self {
            sweep_min_range: 9,
            sweep_volume: 1000.0,
            stop_sweep_volume: 200.0,
            legacy: false,
            stop_run_min_range: 4,
            stop_run_volume: (200.0, 200.0),
            absorption_volume: 1000.0,
            absorption_window_s: 1.0,
            spike_volume: (800.0, 800.0),
            spike_min_range: 8,
            spike_ratio: 10.0,
            spike_window_s: 1.0,
            stop_volume: Thresholds { positive: 150.0, negative: 150.0 },
            stop_volume_half_life_s: 10,
            market_volume_half_life_s: 60,
            signals: [MarketSignal::default(); 3],
            pace_window_buckets: 10,
            speed_window_buckets: 10,
            full_depth: false,
            ordered_ids: true,
            stop_trace: false,
        }
    }
}


#[derive(Debug)]
#[derive(Clone)]
struct Sweep {
    id: String,
    sell: bool,
    stop: bool,
    aggressive: i32,
    passive: i32,
    low: i32,
    high: i32,
    last_price: i32,
    last_time: i64,
    start_time: i64,
    fill_time: i64,
    rested: bool,
    finalized: bool,
    shown_volume: i32,
    shown_price: i32,
    shown_time: i64,
}

type SweepRef = Rc<RefCell<Sweep>>;

impl Sweep {
    fn new(id: &str, size: i32, price: i32, sell: bool, stop: bool, now: i64) -> Self {
        Self {
            id: id.to_string(),
            sell,
            stop,
            aggressive: size,
            passive: 0,
            low: price,
            high: price,
            last_price: price,
            last_time: now,
            start_time: now,
            fill_time: now,
            rested: false,
            finalized: false,
            shown_volume: 0,
            shown_price: 0,
            shown_time: 0,
        }
    }
    fn range(&self) -> i32 {
        self.high.wrapping_sub(self.low).wrapping_abs().wrapping_add(1)
    }
    fn total(&self) -> i32 {
        self.aggressive.wrapping_add(self.passive)
    }
    fn touch(&mut self, now: i64, price: i32) {
        self.last_time = now;
        self.fill_time = now;
        self.last_price = price;
        self.low = self.low.min(price);
        self.high = self.high.max(price);
    }
    fn fill(&mut self, now: i64, size: i32, price: i32) {
        self.aggressive = self.aggressive.wrapping_add(size);
        self.touch(now, price);
    }
    fn passive_fill(&mut self, now: i64, size: i32, price: i32) {
        self.passive = self.passive.wrapping_add(size);
        self.touch(now, price);
    }
    fn finalize(&mut self, now: i64) {
        self.finalized = true;
        self.last_time = now;
    }
    fn snapshot(&mut self) {
        self.shown_volume = self.aggressive;
        self.shown_time = self.last_time;
        self.shown_price = self.last_price;
    }
}


#[derive(Clone, Copy)]
enum Call {
    Done,
    Rested,
    Removed,
}

#[derive(Default)]
struct JavaMap {
    entries: Vec<SweepRef>,
    capacity: usize,
}

impl JavaMap {
    fn put(&mut self, sweep: SweepRef) {
        let id = sweep.borrow().id.clone();
        match self.entries.iter_mut().find(|e| e.borrow().id == id) {
            Some(slot) => *slot = sweep,
            None => self.entries.push(sweep),
        }
        self.capacity = self.capacity.max(16);
        if self.entries.len() > self.capacity * 3 / 4 {
            self.capacity *= 2;
        }
    }
    fn in_order(&self) -> Vec<SweepRef> {
        let bucket = |s: &SweepRef| {
            let h = s.borrow().id.encode_utf16().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(u32::from(c)));
            (h ^ (h >> 16)) as usize & (self.capacity.max(16) - 1)
        };
        let mut out = self.entries.clone();
        out.sort_by_key(bucket);
        out
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Exec<'a> {
    pub price: i32,
    pub size: i32,
    pub bid_aggressor: bool,
    pub aggressor_id: &'a str,
    pub passive_id: &'a str,
    pub execution_start: bool,
    pub execution_end: bool,
}

#[derive(Default)]
struct Grouper {
    current: Option<SweepRef>,
    ended: Option<SweepRef>,
    newest_id: String,
    pending: JavaMap,
    resting: HashMap<String, SweepRef>,
    full_depth: bool,
    ordered_ids: bool,
    legacy: bool,
}

impl Grouper {
    fn start(&mut self, now: i64, e: &Exec) -> SweepRef {
        if let Some(sweep) = self.resting.get(e.aggressor_id).filter(|_| !self.legacy) {
            sweep.borrow_mut().fill(now, e.size, e.price);
            return sweep.clone();
        }
        let older = self.ordered_ids && !self.newest_id.is_empty() && self.newest_id.as_str() > e.aggressor_id;
        if !older {
            self.newest_id = e.aggressor_id.to_string();
        }
        Rc::new(RefCell::new(Sweep::new(e.aggressor_id, e.size, e.price, !e.bid_aggressor, older, now)))
    }

    fn resume(&mut self, now: i64, e: &Exec, call: &mut dyn FnMut(Call, &SweepRef)) -> SweepRef {
        if let Some(previous) = self.ended.clone() {
            if previous.borrow().id == e.aggressor_id {
                previous.borrow_mut().fill(now, e.size, e.price);
                return previous;
            }
            call(Call::Done, &previous);
            if self.full_depth {
                self.pending.put(previous);
            } else {
                previous.borrow_mut().finalize(now);
                call(Call::Removed, &previous);
            }
        }
        self.start(now, e)
    }

    fn trade(&mut self, now: i64, e: &Exec, call: &mut dyn FnMut(Call, &SweepRef)) {
        if e.size > 0 {
            if let Some(sweep) = self.resting.get(e.aggressor_id).filter(|_| self.legacy) {
                sweep.borrow_mut().fill(now, e.size, e.price);
            }
            if let Some(sweep) = self.resting.get(e.passive_id) {
                sweep.borrow_mut().passive_fill(now, e.size, e.price);
            }
        }
        if e.execution_start || e.execution_end {
            if e.execution_end {
                self.ended = self.current.take();
            }
            if e.execution_start && !e.aggressor_id.is_empty() {
                self.current = Some(self.resume(now, e, call));
                self.ended = None;
            }
            return;
        }
        if e.aggressor_id.is_empty() {
            return;
        }
        match self.current.clone() {
            None => {
                self.current = Some(self.resume(now, e, call));
                self.ended = None;
            }
            Some(sweep) if sweep.borrow().id == e.aggressor_id => sweep.borrow_mut().fill(now, e.size, e.price),
            Some(sweep) => {
                call(Call::Done, &sweep);
                if self.full_depth {
                    self.pending.put(sweep);
                } else {
                    sweep.borrow_mut().finalize(now);
                    call(Call::Removed, &sweep);
                }
                self.current = Some(self.start(now, e));
            }
        }
    }

    fn order_update(&mut self, now: i64, id: &str, call: &mut dyn FnMut(Call, &SweepRef)) {
        if !self.full_depth {
            return;
        }
        if self.legacy {
            for sweep in [self.ended.clone(), self.current.clone()].into_iter().flatten() {
                if sweep.borrow().id == id {
                    let mut copy = sweep.borrow().clone();
                    copy.rested = true;
                    self.resting.insert(id.to_string(), Rc::new(RefCell::new(copy)));
                }
            }
            for sweep in self.pending.in_order() {
                if sweep.borrow().id == id {
                    sweep.borrow_mut().rested = true;
                    self.resting.insert(id.to_string(), sweep);
                } else {
                    sweep.borrow_mut().finalize(now);
                    call(Call::Removed, &sweep);
                }
            }
            self.pending.entries.clear();
            return;
        }
        if !self.resting.contains_key(id) {
            for sweep in [self.ended.clone(), self.current.clone()].into_iter().flatten() {
                if sweep.borrow().id == id {
                    sweep.borrow_mut().rested = true;
                    self.resting.insert(id.to_string(), sweep.clone());
                    call(Call::Rested, &sweep);
                }
            }
        }
        for sweep in self.pending.in_order() {
            let own = sweep.borrow().id.clone();
            if self.resting.contains_key(&own) {
                continue;
            }
            if own == id {
                sweep.borrow_mut().rested = true;
                self.resting.insert(own, sweep.clone());
                call(Call::Rested, &sweep);
            } else {
                sweep.borrow_mut().finalize(now);
                call(Call::Removed, &sweep);
            }
        }
        self.pending.entries.clear();
    }

    fn order_removed(&mut self, now: i64, id: &str, call: &mut dyn FnMut(Call, &SweepRef)) {
        if !self.full_depth {
            return;
        }
        if let Some(sweep) = self.resting.remove(id) {
            sweep.borrow_mut().finalize(now);
            call(Call::Removed, &sweep);
        }
    }
}


#[derive(Default)]
struct LevelMap {
    entries: BTreeMap<i64, (i32, f64)>,
    last_key: i64,
}

impl LevelMap {
    fn add(&mut self, now: i64, level: i32, volume: f64) {
        if now > self.last_key {
            self.last_key = now;
            self.entries.insert(now, (level, volume));
        } else if let Some(e) = self.entries.get_mut(&self.last_key) {
            e.1 += volume;
        }
    }
    fn drop_before(&mut self, start: i64) {
        self.entries = self.entries.split_off(&start);
    }
    fn sum_from(&self, start: i64) -> f64 {
        self.entries.range(start..).fold(0.0, |sum, (_, e)| sum + e.1)
    }
}

#[derive(Default)]
struct Absorption {
    map: LevelMap,
    active: bool,
    level: i32,
    volume: f64,
}

impl Absorption {
    const MAX_RANGE: i32 = 2;

    fn check(&mut self, start: i64, needed: f64) -> Option<(i32, f64)> {
        if self.map.entries.is_empty() {
            return None;
        }
        self.map.drop_before(start);
        let last_level = self.map.entries.values().next_back().map(|e| e.0);
        let mut volume = 0.0;
        let (mut low, mut high) = (i32::MAX, i32::MIN);
        for &(level, v) in self.map.entries.values() {
            volume += v;
            low = low.min(level);
            high = high.max(level);
        }
        let range = high.wrapping_sub(low).wrapping_abs();
        if self.active {
            if volume > self.volume && range < Self::MAX_RANGE {
                self.volume = volume;
                self.level = last_level.unwrap_or(self.level);
            }
            if volume < 0.9 * self.volume || range >= Self::MAX_RANGE {
                let found = (self.level, self.volume);
                *self = Self::default();
                return Some(found);
            }
        } else if volume >= needed && range < Self::MAX_RANGE {
            self.active = true;
            self.level = last_level.unwrap_or(0);
            self.volume = volume;
        }
        None
    }
}

struct Spike {
    up: bool,
    map: LevelMap,
    active: bool,
    level: i32,
    range: i32,
    since: i64,
    volume: f64,
    opposite: f64,
}

impl Spike {
    fn new(up: bool) -> Self {
        Self { up, map: LevelMap::default(), active: false, level: 0, range: 0, since: 0, volume: 0.0, opposite: 0.0 }
    }

    fn check(&mut self, start: i64, other: &LevelMap, needed: f64, min_range: i32) -> bool {
        if self.map.entries.is_empty() {
            return false;
        }
        self.map.drop_before(start);
        let mut volume = 0.0;
        let (mut low, mut edge, mut high) = (i32::MAX, i32::MAX, i32::MIN);
        let mut high_last = false;
        for &(level, v) in self.map.entries.range(self.since.max(start)..).map(|(_, e)| e) {
            volume += v;
            if self.up {
                edge = edge.min(level);
                if level < low {
                    low = level;
                    high_last = false;
                }
                if level > high {
                    high = level;
                    edge = level;
                    high_last = true;
                }
            } else {
                edge = edge.max(level);
                if level < low {
                    low = level;
                    edge = level;
                    high_last = false;
                }
                if level > high {
                    high = level;
                    high_last = true;
                }
            }
        }
        let range = if high_last { high.wrapping_sub(low) } else { low.wrapping_sub(high) };
        if self.active {
            if (self.up && high > self.level) || (!self.up && low < self.level) {
                self.level = if self.up { high } else { low };
                self.range = if self.up { range.max(self.range) } else { range.min(self.range) };
                self.volume = volume.max(self.volume);
                self.opposite = other.sum_from(start);
            }
            let pulled_back = if self.up { edge < self.level.wrapping_sub(1) } else { edge > self.level.wrapping_add(1) };
            return volume < 0.85 * self.volume || pulled_back;
        }
        let moved = if self.up { range >= min_range } else { range <= -min_range };
        if volume >= needed && moved {
            self.active = true;
            self.level = if self.up { high } else { low };
            self.range = range;
            self.volume = volume;
            self.opposite = other.sum_from(start);
        }
        false
    }

    fn ratio(&self) -> f64 {
        if self.opposite == 0.0 {
            if self.up { f64::INFINITY } else { f64::NEG_INFINITY }
        } else {
            self.volume / self.opposite
        }
    }

    fn restart(&mut self, now: i64) {
        self.active = false;
        self.level = 0;
        self.range = 0;
        self.volume = 0.0;
        self.opposite = 0.0;
        self.since = now;
    }
}

struct Signal {
    mode: TriggerMode,
    on_max: OnPeak,
    immediate: Immediate,
    zero_cross: AfterZeroCross,
}

impl Signal {
    fn new(s: MarketSignal) -> Self {
        Self {
            mode: s.mode,
            on_max: OnPeak::new(s.thresholds, s.peak),
            immediate: Immediate::new(s.thresholds, s.peak.reversal_percent),
            zero_cross: AfterZeroCross::new(s.thresholds),
        }
    }
    fn update(&mut self, now: i64, v: f64, level: i32) -> Option<VolumeSignal> {
        let on_max = self.on_max.update(now, v, level);
        let immediate = self.immediate.update(now, v, level);
        let zero_cross = self.zero_cross.update(now, v, level);
        match self.mode {
            TriggerMode::OnMax => on_max,
            TriggerMode::Immediately => immediate,
            TriggerMode::AfterZeroCross => zero_cross,
        }
    }
}

fn sample_index(samples: &[(String, i64, i32)], id: &str) -> Option<usize> {
    let n = samples.len();
    let at = |i: usize| samples[i].0.as_str();
    if n == 0 || id > at(n - 1) {
        return None;
    }
    if id < at(0) {
        return Some(0);
    }
    let mut step = n / 2;
    let mut i = step;
    while at(i) != id {
        step /= 2;
        if step == 0 {
            break;
        }
        if id < at(i) {
            i -= step;
        } else {
            i += step;
        }
    }
    while id <= at(i) && i > 0 {
        i -= 1;
    }
    while id > at(i) && i < n - 1 {
        i += 1;
    }
    Some(i)
}


fn side(bid: bool, ask_name: &'static str, bid_name: &'static str) -> &'static str {
    if bid { bid_name } else { ask_name }
}

struct Sink {
    settings: ExplorerSettings,
    last_done: Option<SweepRef>,
    samples: Vec<(String, i64, i32)>,
    markers: HashMap<String, (i32, &'static str)>,
    chain: Vec<SweepRef>,
    sweeps: i32,
    stop_buy: HalfLifeDecaySum,
    stop_sell: HalfLifeDecaySum,
}

impl Sink {
    fn marker(&self, plot: &str, price: i32, s: &Sweep, out: &mut Out) {
        let mut put = |field: &str, value: f64| point(out, &format!("{plot}.{field}"), value);
        let volume = f64::from(s.shown_volume);
        put("price", f64::from(price));
        put("volume", if s.sell { -volume } else { volume });
        put("R", f64::from(s.range()));
        if self.settings.legacy {
            if s.passive != 0 {
                put("A", f64::from(s.aggressive));
                put("P", f64::from(s.passive));
            }
        } else if s.shown_volume != s.total() {
            put("T", f64::from(s.total()));
        }
        put("stop", f64::from(u8::from(s.stop && !(s.rested && !s.finalized))));
    }

    fn trace(&self, sweep: &SweepRef, out: &mut Out) {
        let s = sweep.borrow();
        if !s.stop || !self.settings.stop_trace {
            return;
        }
        let Some(i) = sample_index(&self.samples, &s.id) else { return };
        let (_, time, price) = self.samples[i];
        for (field, value) in [
            ("sell", f64::from(u8::from(s.sell))),
            ("from", time as f64),
            ("to", s.fill_time as f64),
            ("start", f64::from(price)),
            ("end", f64::from(s.last_price)),
        ] {
            point(out, &format!("StopSweepTrace.{field}"), value);
        }
    }

    fn sample(&mut self) {
        if !self.settings.stop_trace || !self.settings.ordered_ids {
            return;
        }
        if let Some(sweep) = &self.last_done {
            let s = sweep.borrow();
            if !s.id.is_empty() {
                self.samples.push((s.id.clone(), s.fill_time, s.last_price));
            }
        }
    }

    fn try_mark(&mut self, sweep: &SweepRef, out: &mut Out) {
        let c = &self.settings;
        let s = sweep.borrow();
        let shown = if c.legacy { s.total() } else { s.aggressive };
        let volume = f64::from(shown);
        let in_range = s.range() >= c.sweep_min_range;
        let by_stop = s.stop && volume >= c.stop_sweep_volume && (in_range || c.legacy);
        drop(s);
        if in_range && volume >= c.sweep_volume || by_stop {
            sweep.borrow_mut().snapshot();
            sweep.borrow_mut().shown_volume = shown;
            let s = sweep.borrow();
            let plot = side(s.sell, "SweepAsk", "SweepBid");
            if !self.settings.legacy {
                self.markers.insert(s.id.clone(), (s.last_price, plot));
            }
            self.marker(plot, s.last_price, &s, out);
            drop(s);
            self.trace(sweep, out);
        }
    }

    fn done(&mut self, now: i64, sweep: &SweepRef, out: &mut Out) {
        let c = &self.settings;
        let s = sweep.borrow();
        if self.markers.contains_key(&s.id) {
            return;
        }
        drop(s);
        if !c.legacy {
            self.try_mark(sweep, out);
        }
        self.sweeps = self.sweeps.wrapping_add(1);
        self.stop_run(sweep, out);
        if !sweep.borrow().stop {
            self.last_done = Some(sweep.clone());
        }
        let s = sweep.borrow();
        if s.stop {
            let sum = if s.sell { &mut self.stop_sell } else { &mut self.stop_buy };
            sum.add(now, f64::from(s.total()));
        }
    }

    fn stop_run(&mut self, sweep: &SweepRef, out: &mut Out) {
        let (sell, stop) = {
            let s = sweep.borrow();
            (s.sell, s.stop)
        };
        let Some(last) = self.chain.last().cloned() else {
            if stop {
                self.chain.push(sweep.clone());
            }
            return;
        };
        if last.borrow().sell == sell && stop {
            self.chain.push(sweep.clone());
            return;
        }
        let (mut low, mut high, mut total) = (i32::MAX, i32::MIN, 0i32);
        for s in &self.chain {
            let s = s.borrow();
            low = low.min(s.low);
            high = high.max(s.high);
            total = total.wrapping_add(s.aggressive);
        }
        let volume = f64::from(total);
        let range = high.wrapping_sub(low).wrapping_abs().wrapping_add(1);
        let last = last.borrow();
        let c = &self.settings;
        let needed = if last.sell { c.stop_run_volume.0 } else { c.stop_run_volume.1 };
        if range >= c.stop_run_min_range && volume >= needed {
            let plot = side(last.sell, "StopRunAsk", "StopRunBid");
            let signed = if last.sell { -volume } else { volume };
            point(out, &format!("{plot}.price"), f64::from(last.last_price));
            point(out, &format!("{plot}.volume"), signed);
            point(out, &format!("{plot}.R"), f64::from(range));
            point(out, &format!("{plot}.#"), self.chain.len() as f64);
            if c.legacy {
                let first = self.chain[0].borrow().start_time;
                point(out, &format!("{plot}.T"), (last.fill_time.wrapping_sub(first) / MS) as f64);
            }
        }
        self.chain.clear();
        if stop {
            self.chain.push(sweep.clone());
        }
    }

    fn call(&mut self, call: Call, now: i64, sweep: &SweepRef, out: &mut Out) {
        let id = sweep.borrow().id.clone();
        if self.settings.legacy {
            match call {
                Call::Done => {
                    self.done(now, sweep, out);
                }
                Call::Removed => self.try_mark(sweep, out),
                Call::Rested => {}
            }
            return;
        }
        match call {
            Call::Done => self.done(now, sweep, out),
            Call::Rested => match self.markers.get(&id) {
                None => self.done(now, sweep, out),
                Some(&(price, plot)) => self.marker(&format!("{plot}.upd"), price, &sweep.borrow(), out),
            },
            Call::Removed => {
                let s = sweep.borrow();
                let Some((price, plot)) = self.markers.remove(&id) else { return };
                if !s.rested {
                    return;
                }
                self.marker(&format!("{plot}.upd"), price, &s, out);
                for (field, value) in [
                    ("sell", f64::from(u8::from(s.sell))),
                    ("from", s.shown_time as f64),
                    ("to", s.last_time as f64),
                    ("start", f64::from(s.shown_price)),
                    ("end", f64::from(s.last_price)),
                ] {
                    point(out, &format!("PassiveSweepTrace.{field}"), value);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    Detectors = 1,
    Volume = 2,
    Speed = 3,
    Trace = 4,
}

#[derive(Debug, Clone, Copy)]
pub struct TrendFactors {
    pub stop_run: f64,
    pub spike: f64,
    pub signals: [f64; 3],
    pub stop_volume: f64,
}

impl Default for TrendFactors {
    fn default() -> Self {
        TrendFactors { stop_run: 1.0, spike: 1.0, signals: [1.0; 3], stop_volume: 1.0 }
    }
}

fn adjust(first: f64, second: f64, factor: f64, up: Option<bool>) -> (f64, f64) {
    match up {
        Some(true) => (first * factor, second),
        Some(false) => (first, second * factor),
        None => (first, second),
    }
}

fn pair_mirrored(t: Thresholds, factor: f64, up: Option<bool>) -> Thresholds {
    let (positive, negative) = adjust(t.positive, t.negative, factor, up.map(|u| !u));
    Thresholds { positive, negative }
}

pub struct Explorer {
    base: ExplorerSettings,
    trend: Option<(TrendAtr, TrendFactors, i64)>,
    grouper: Grouper,
    sink: Sink,
    buy_volume: HalfLifeDecaySum,
    sell_volume: HalfLifeDecaySum,
    signals: [Signal; 3],
    stop_volume: StopVolume,
    up: Spike,
    down: Spike,
    buy_absorption: Absorption,
    sell_absorption: Absorption,
    pace: RollingCountWindow,
    speed: RollingCountWindow,
    price_changes: i32,
    last_price: i32,
    now: i64,
    due: [i64; 4],
}

fn decay(half_life_s: i32) -> HalfLifeDecaySum {
    let mut sum = HalfLifeDecaySum::default();
    sum.reset(half_life_s);
    sum
}

impl Explorer {
    pub fn new(settings: ExplorerSettings) -> Self {
        Self {
            base: settings,
            trend: None,
            grouper: Grouper { full_depth: settings.full_depth, ordered_ids: settings.ordered_ids, legacy: settings.legacy, ..Grouper::default() },
            sink: Sink {
                settings,
                last_done: None,
                samples: Vec::new(),
                markers: HashMap::new(),
                chain: Vec::new(),
                sweeps: 0,
                stop_buy: decay(settings.stop_volume_half_life_s),
                stop_sell: decay(settings.stop_volume_half_life_s),
            },
            buy_volume: decay(settings.market_volume_half_life_s),
            sell_volume: decay(settings.market_volume_half_life_s),
            signals: settings.signals.map(Signal::new),
            stop_volume: StopVolume::new(settings.stop_volume),
            up: Spike::new(true),
            down: Spike::new(false),
            buy_absorption: Absorption::default(),
            sell_absorption: Absorption::default(),
            pace: RollingCountWindow::new(settings.pace_window_buckets),
            speed: RollingCountWindow::new(settings.speed_window_buckets),
            price_changes: 0,
            last_price: 0,
            now: 0,
            due: [0; 4],
        }
    }

    pub fn with_trend(mut self, factors: TrendFactors) -> Self {
        let line = TrendAtr::new(AtrSettings::default(), AtrSettings::default());
        let line = if self.base.legacy { line.legacy() } else { line };
        self.trend = Some((line, factors, 0));
        self
    }

    pub fn set_trend(&mut self, up: Option<bool>, factors: &TrendFactors) {
        let base = self.base;
        let pair = |t: Thresholds, f: f64| {
            let (positive, negative) = adjust(t.positive, t.negative, f, up);
            Thresholds { positive, negative }
        };
        let c = &mut self.sink.settings;
        c.stop_run_volume = adjust(base.stop_run_volume.0, base.stop_run_volume.1, factors.stop_run, up.map(|u| !u));
        c.spike_volume = adjust(base.spike_volume.0, base.spike_volume.1, factors.spike, up);
        for (n, signal) in self.signals.iter_mut().enumerate() {
            let mirrored = !base.legacy && base.signals[n].mode == TriggerMode::AfterZeroCross;
            let t = pair(base.signals[n].thresholds, factors.signals[n]);
            let t = if mirrored { pair_mirrored(base.signals[n].thresholds, factors.signals[n], up) } else { t };
            if base.legacy {
                signal.on_max.set_thresholds(t);
            } else {
                signal.on_max.configure(t, base.signals[n].peak);
            }
            signal.immediate.configure(t, base.signals[n].peak.reversal_percent);
            signal.zero_cross.set_thresholds(t);
        }
        self.stop_volume.set_thresholds(pair(base.stop_volume, factors.stop_volume));
    }

    pub fn trade(&mut self, now: i64, e: &Exec, out: &mut Out) {
        self.now = now;
        let sink = &mut self.sink;
        self.grouper.trade(now, e, &mut |call, sweep| sink.call(call, now, sweep, out));
        if e.size <= 0 {
            return;
        }
        if self.last_price != e.price {
            self.price_changes = self.price_changes.wrapping_add(1);
        }
        self.last_price = e.price;
        let volume = f64::from(e.size);
        let (sum, spike, absorption) = if e.bid_aggressor {
            (&mut self.buy_volume, &mut self.up, &mut self.buy_absorption)
        } else {
            (&mut self.sell_volume, &mut self.down, &mut self.sell_absorption)
        };
        sum.add(now, volume);
        spike.map.add(now, e.price, volume);
        absorption.map.add(now, e.price, volume);
    }

    pub fn full_depth(&self) -> bool {
        self.grouper.full_depth
    }

    pub fn order_update(&mut self, now: i64, id: &str, out: &mut Out) {
        self.now = now;
        let sink = &mut self.sink;
        self.grouper.order_update(now, id, &mut |call, sweep| sink.call(call, now, sweep, out));
    }

    pub fn order_removed(&mut self, now: i64, id: &str, out: &mut Out) {
        self.now = now;
        let sink = &mut self.sink;
        self.grouper.order_removed(now, id, &mut |call, sweep| sink.call(call, now, sweep, out));
    }

    pub fn timer(&mut self, timer: Timer, now: i64, out: &mut Out) {
        match timer {
            Timer::Detectors => {
                self.spikes(now, out);
                self.absorptions(now, out);
            }
            Timer::Volume => self.volume_lines(now, out),
            Timer::Trace => self.sink.sample(),
            Timer::Speed => {
                self.pace.push(self.sink.sweeps);
                self.speed.push(self.price_changes);
                self.sink.sweeps = 0;
                self.price_changes = 0;
                point(out, "PaceOfTape", f64::from(self.pace.sum()));
                point(out, "MarketSpeed", f64::from(self.speed.sum()));
            }
        }
    }

    fn spikes(&mut self, now: i64, out: &mut Out) {
        let c = self.sink.settings;
        let start = (now as f64 - c.spike_window_s * 1.0e9) as i64;
        for up in [true, false] {
            let (own, other, needed) = if up {
                (&mut self.up, &self.down.map, c.spike_volume.0)
            } else {
                (&mut self.down, &self.up.map, c.spike_volume.1)
            };
            if !own.check(start, other, needed, c.spike_min_range) {
                continue;
            }
            let ratio = own.ratio();
            if ratio.abs() >= 1.0 && ratio.abs() >= c.spike_ratio {
                let plot = side(!up, "VolumeSpikeAsk", "VolumeSpikeBid");
                point(out, &format!("{plot}.price"), f64::from(own.level));
                point(out, &format!("{plot}.sell"), if up { own.opposite } else { own.volume });
                point(out, &format!("{plot}.buy"), if up { own.volume } else { own.opposite });
                point(out, &format!("{plot}.P"), f64::from(own.range));
                point(out, &format!("{plot}.R"), ratio);
            }
            own.restart(now);
        }
    }

    fn absorptions(&mut self, now: i64, out: &mut Out) {
        let c = self.sink.settings;
        let start = (now as f64 - c.absorption_window_s * 1.0e9) as i64;
        for (detector, plot, sign) in [
            (&mut self.buy_absorption, "AbsorptionAsk", 1.0),
            (&mut self.sell_absorption, "AbsorptionBid", -1.0),
        ] {
            if let Some((level, volume)) = detector.check(start, c.absorption_volume) {
                point(out, &format!("{plot}.price"), f64::from(level));
                point(out, &format!("{plot}.volume"), sign * volume);
            }
        }
    }

    fn volume_lines(&mut self, now: i64, out: &mut Out) {
        let sells = self.sell_volume.value_at(now);
        let delta = self.buy_volume.value_at(now) - sells;
        point(out, "MarketVolume", delta);
        for (n, signal) in self.signals.iter_mut().enumerate() {
            if let Some(s) = signal.update(now, delta, self.last_price) {
                let plot = format!("MarketVolumeMarker{}{}", side(s.negative, "Ask", "Bid"), n + 1);
                point(out, &format!("{plot}.price"), f64::from(s.level));
                point(out, &format!("{plot}.ratio"), f64::from(s.ratio));
            }
        }
        let sells = self.sink.stop_sell.value_at(now);
        let delta = self.sink.stop_buy.value_at(now) - sells;
        point(out, "MarketStop", delta);
        if let Some(s) = self.stop_volume.update(now, delta, self.last_price) {
            let plot = side(s.negative, "StopVolumeMarkerAsk", "StopVolumeMarkerBid");
            point(out, &format!("{plot}.price"), f64::from(s.level));
            point(out, &format!("{plot}.ratio"), f64::from(s.ratio));
        }
    }
}

const PERIODS: [(Timer, i64); 4] = [(Timer::Detectors, 100 * MS), (Timer::Volume, 300 * MS), (Timer::Speed, 500 * MS), (Timer::Trace, 5000 * MS)];

impl Module for Explorer {
    fn needs_mbo(&self) -> bool {
        self.full_depth()
    }
    fn interval_ns(&self) -> Option<i64> {
        Some(100 * MS)
    }
    fn on_price_scale(&self) -> bool {
        false
    }
    fn on_time(&mut self, now_ns: i64) {
        self.now = now_ns;
        if let Some((line, ..)) = &mut self.trend {
            line.on_time(now_ns);
        }
    }
    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        if let Some((line, ..)) = &mut self.trend {
            line.on_trade(f64::from(e.price), e.size, &mut Out::new());
        }
        self.trade(self.now, e, out);
    }
    fn on_order_update(&mut self, id: &str, out: &mut Out) {
        self.order_update(self.now, id, out);
    }
    fn on_order_removed(&mut self, id: &str, out: &mut Out) {
        self.order_removed(self.now, id, out);
    }
    fn on_interval(&mut self, out: &mut Out) {
        let now = self.now;
        if let Some((mut line, factors, mut due)) = self.trend.take() {
            if now >= due {
                due = now - now.rem_euclid(10 * MS * 100) + 10 * MS * 100;
                line.on_interval(&mut Out::new());
                self.set_trend(line.direction(), &factors);
            }
            self.trend = Some((line, factors, due));
        }
        for (n, (timer, period)) in PERIODS.into_iter().enumerate() {
            if self.due[n] == 0 {
                self.due[n] = now - now.rem_euclid(period);
            }
            if now >= self.due[n] {
                self.due[n] = now - now.rem_euclid(period) + period;
                self.timer(timer, now, out);
            }
        }
    }
}

#[cfg(test)]
mod trend_tests {
    use super::*;

    #[test]
    fn live_trend_raises_one_side() {
        let settings = ExplorerSettings { legacy: true, ..ExplorerSettings::default() };
        let factors = TrendFactors { stop_run: 2.0, spike: 2.0, signals: [2.0; 3], stop_volume: 2.0 };
        let mut explorer = Explorer::new(settings).with_trend(factors);
        let mut out = Out::new();
        for second in 0..1200i64 {
            explorer.on_time(second * 1_000_000_000);
            let e = Exec {
                price: 4000 + (second / 5) as i32,
                size: 1,
                bid_aggressor: true,
                execution_start: true,
                execution_end: true,
                aggressor_id: "1",
                passive_id: "p",
            };
            explorer.on_exec(&e, &mut out);
            explorer.on_interval(&mut out);
        }
        assert_eq!(explorer.sink.settings.spike_volume, (1600.0, 800.0));
        assert_eq!(explorer.sink.settings.stop_run_volume, (200.0, 400.0));
    }
}
