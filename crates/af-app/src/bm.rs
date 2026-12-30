use crate::data::Hub;
use af_core::{Nanos, Ticks};
use indicators::heat::{explorer::Exec, Mbo, Module, Out};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::{Duration, Instant};

const SEC: Nanos = 1_000_000_000;
const LOG: usize = 2_000_000;
const KEEP: usize = 30_000;

#[derive(Clone, Copy, Debug)]
pub enum Feed {
    Trade { ts: Nanos, px: Ticks, qty: u32, buy: bool, taker: u64, maker: u64 },
    Depth { ts: Nanos, bid: bool, px: Ticks, qty: u32 },
    Bbo { bid: Ticks, ask: Ticks },
    Order { ts: Nanos, id: u64, had: bool, gone: bool, bid: bool, px: i32, qty: u32 },
    Ready,
}

#[derive(Default)]
pub struct Base {
    pub since: Nanos,
    depth: HashMap<(bool, Ticks), u32>,
    orders: HashMap<u64, (bool, i32, u32)>,
    bbo: Option<(Ticks, Ticks)>,
    ready: bool,
}
impl Base {
    fn apply(&mut self, e: Feed) {
        match e {
            Feed::Trade { ts, .. } => self.since = ts,
            Feed::Depth { ts, bid, px, qty } => { self.since = ts; if qty > 0 { self.depth.insert((bid, px), qty); } else { self.depth.remove(&(bid, px)); } }
            Feed::Order { ts, id, gone, bid, px, qty, .. } => { self.since = ts.max(self.since); if gone { self.orders.remove(&id); } else { self.orders.insert(id, (bid, px, qty)); } }
            Feed::Bbo { bid, ask } => self.bbo = Some((bid, ask)),
            Feed::Ready => self.ready = true,
        }
    }
    pub fn of(hub: &Hub) -> Base {
        let depth = [(true, &hub.bids), (false, &hub.asks)].into_iter().flat_map(|(b, m)| m.iter().map(move |(p, q)| ((b, *p), *q))).collect();
        let orders = hub.singles.all().map(|(id, o)| (id, (!o.ask, o.px, o.qty))).collect();
        let bbo = hub.bids.keys().next_back().zip(hub.asks.keys().next()).map(|(b, a)| (*b, *a));
        Base { since: hub.clock(), depth, orders, bbo, ready: !hub.followed || hub.ordered }
    }
}

#[derive(Default)]
pub struct Log {
    first: u64,
    v: VecDeque<Feed>,
    pub epoch: u32,
    base: Base,
}
impl Log {
    pub fn new(base: Base) -> Log {
        Log { base, ..Default::default() }
    }
    pub fn push(&mut self, e: Feed) {
        if self.v.len() == LOG { if let Some(old) = self.v.pop_front() { self.base.apply(old); self.first += 1; } }
        self.v.push_back(e);
    }
    fn end(&self) -> u64 {
        self.first + self.v.len() as u64
    }
    pub fn restart(&mut self, base: Base) {
        self.first += self.v.len() as u64;
        self.v.clear();
        self.base = base;
        self.epoch += 1;
    }
}

pub struct Mark {
    pub ts: Nanos,
    pub name: String,
    pub px: f64,
    pub value: Option<f64>,
}

pub struct Run {
    module: Box<dyn Module>,
    pub spec: String,
    at: u64,
    epoch: u32,
    due: Nanos,
    out: Out,
    pub series: BTreeMap<String, VecDeque<(Nanos, f64)>>,
    pub marks: VecDeque<Mark>,
    pub depth: [BTreeMap<Ticks, u32>; 2],
    pub said: Vec<(Nanos, String)>,
    pub rows: BTreeMap<i32, [i64; 4]>,
    pub mid: f64,
    told: Nanos,
    pub now: Nanos,
    pub changes: Vec<(Nanos, bool, Ticks, u32)>,
    pub born: u64,
    pub behind: bool,
    catch: Option<(Instant, u64)>,
    orders: Option<HashMap<u64, (bool, i32, u32)>>,
}

impl Run {
    pub fn new(key: &str, settings: &str, hub: &Hub) -> Option<Run> {
        static BORN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let module = create(key, settings, hub.tick)?;
        let log = hub.bm.as_ref()?;
        let base = &log.base;
        let since = base.since;
        let mid = (hub.bids.keys().next_back().copied().unwrap_or(0) + hub.asks.keys().next().copied().unwrap_or(0)) as f64 / 2.0;
        let born = BORN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut r = Run { module, spec: spec(hub, key, settings), at: log.first, epoch: log.epoch, due: 0, out: vec![], series: Default::default(), marks: Default::default(), depth: Default::default(), said: vec![], rows: Default::default(), mid, told: 0, now: since, changes: vec![], born, behind: true, catch: Some((Instant::now(), log.first)), orders: (key == "of").then(HashMap::new) };
        if ["acvd", "trend", "bollinger", "keltner", "dtrend", "sma", "ema", "lwma", "aema", "cci", "vwap", "vwap_moving", "valines", "stochastic", "stochpower", "heikin", "renko", "mazones", "range_bars", "kb_vwap", "dom"].contains(&key) {
            r.due = hub.tape.deals.front().zip(r.module.interval_ns().filter(|i| *i > 0)).map_or(0, |(d, i)| d.ts - d.ts.rem_euclid(i) + i);
            for d in hub.tape.deals.iter().take_while(|d| d.ts < since) {
                r.timers(d.ts);
                let exec = Exec { price: d.px, size: int(d.qty), bid_aggressor: d.buy, aggressor_id: "", passive_id: "", execution_start: false, execution_end: false };
                r.module.on_time(d.ts);
                r.module.on_exec(&exec, &mut r.out);
                r.take(d.ts);
            }
        }
        for ((bid, p), q) in &base.depth { r.depth_event(since, *bid, *p, *q); }
        let mut orders: Vec<_> = base.orders.iter().collect();
        orders.sort_unstable_by_key(|o| o.0);
        for (id, o) in orders {
            if let Some(known) = &mut r.orders { known.insert(*id, *o); }
            r.mbo(since, &Mbo::Send { id: &id.to_string(), is_bid: o.0, price: o.1, size: int(o.2) });
        }
        if let Some((b, a)) = base.bbo { r.module.on_bbo(b as i32, a as i32); }
        if base.ready { r.ready(since); }
        r.due = r.module.interval_ns().filter(|i| *i > 0).map_or(0, |i| since - since.rem_euclid(i) + i);
        r.take(since);
        Some(r)
    }
    fn ready(&mut self, ts: Nanos) {
        self.module.on_snapshot_end();
        if let Some(known) = self.orders.take() {
            let mut all: Vec<_> = known.iter().collect();
            all.sort_unstable_by_key(|o| o.0);
            for (id, o) in all {
                let id = id.to_string();
                self.mbo(ts, &Mbo::Cancel { id: &id });
                self.mbo(ts, &Mbo::Send { id: &id, is_bid: o.0, price: o.1, size: int(o.2) });
            }
            self.orders = Some(known);
        }
        self.take(ts);
    }
    pub fn stale(&self, hub: &Hub) -> bool {
        hub.bm.as_ref().is_none_or(|l| l.epoch != self.epoch || self.at < l.first || self.at > l.end())
    }
    pub fn on_price_scale(&self) -> bool {
        self.module.on_price_scale()
    }

    pub fn run(&mut self, hub: &Hub) {
        let Some(log) = &hub.bm else { return };
        let began = Instant::now();
        let mut at = self.at;
        for e in log.v.range((self.at - log.first) as usize..) {
            if at % 1024 == 0 && at > self.at && began.elapsed() > Duration::from_millis(30) { break; }
            at += 1;
            match *e {
                Feed::Trade { ts, px, qty, buy, taker, maker } => {
                    self.timers(ts);
                    self.now = self.now.max(ts);
                    let (a, p) = (taker.to_string(), maker.to_string());
                    let id = |n: u64, s| if n > 0 { s } else { "" };
                    let exec = Exec { price: px as i32, size: int(qty), bid_aggressor: buy, aggressor_id: id(taker, &a), passive_id: id(maker, &p), execution_start: false, execution_end: false };
                    self.module.on_time(ts);
                    self.module.on_exec(&exec, &mut self.out);
                    self.take(ts);
                }
                Feed::Depth { ts, bid, px, qty } => { self.timers(ts); self.now = self.now.max(ts); self.depth_event(ts, bid, px, qty); }
                Feed::Bbo { bid, ask } => self.module.on_bbo(bid as i32, ask as i32),
                Feed::Ready => self.ready(self.now),
                Feed::Order { ts, id, had, gone, bid, px, qty } => {
                    self.timers(ts);
                    self.now = self.now.max(ts);
                    if let Some(known) = &mut self.orders { if gone { known.remove(&id); } else { known.insert(id, (bid, px, qty)); } }
                    let id = id.to_string();
                    let m = if gone { Mbo::Cancel { id: &id } } else if had { Mbo::Replace { id: &id, price: px, size: int(qty) } } else { Mbo::Send { id: &id, is_bid: bid, price: px, size: int(qty) } };
                    self.mbo(ts, &m);
                }
            }
        }
        self.at = at;
        self.behind = at < log.end();
        let now = hub.clock();
        self.said.retain(|s| now - s.0 < 10 * SEC);
        if !self.behind { self.now = now; self.timers(now); }
        if let Some((t, from)) = self.catch.filter(|_| !self.behind) {
            self.catch = None;
            if std::env::var_os("AF_BM_STATS").is_some() { eprintln!("bm {} caught up: {} events in {:.1} s", self.spec, at - from, t.elapsed().as_secs_f32()); }
        }
        if now - self.told >= 30 * SEC && std::env::var_os("AF_BM_STATS").is_some() {
            self.told = now;
            let lines: Vec<String> = self.series.iter().map(|(k, v)| format!("{k}={}x{:.2} max {:.2}", v.len(), v.back().map_or(0.0, |p| p.1), v.iter().fold(0.0f64, |m, p| m.max(p.1.abs())))).collect();
            eprintln!("bm {} marks={} book={}+{} {}", self.spec, self.marks.len(), self.depth[0].len(), self.depth[1].len(), lines.join(" "));
        }
    }

    fn depth_event(&mut self, ts: Nanos, bid: bool, px: Ticks, qty: u32) {
        self.module.on_time(ts);
        self.module.on_depth(bid, px as i32, int(qty));
        self.module.on_depth_event(&mut self.out);
        self.take(ts);
    }
    fn mbo(&mut self, ts: Nanos, m: &Mbo) {
        self.module.on_time(ts);
        self.module.on_mbo(m, &mut self.out);
        match *m {
            Mbo::Send { id, .. } | Mbo::Replace { id, .. } => self.module.on_order_update(id, &mut self.out),
            Mbo::Cancel { id } => self.module.on_order_removed(id, &mut self.out),
        }
        self.take(ts);
    }
    fn timers(&mut self, now: Nanos) {
        let Some(every) = self.module.interval_ns().filter(|i| *i > 0) else { return };
        if now - self.due > 600 * SEC { self.due = now - now.rem_euclid(every); }
        while self.due > 0 && self.due <= now {
            let at = self.due;
            self.due += every;
            self.module.on_time(at);
            self.module.on_interval(&mut self.out);
            self.take(at);
        }
    }

    fn take(&mut self, ts: Nanos) {
        if self.out.is_empty() { return; }
        let out = std::mem::take(&mut self.out);
        let mut level: [Option<Ticks>; 2] = [None, None];
        for (name, v) in &out {
            if let Some(rest) = name.strip_prefix("depth.") {
                let k = !rest.starts_with("bid") as usize;
                if rest.ends_with(".price") { level[k] = Some(*v as Ticks); }
                else if let Some(p) = level[k].take() {
                    let q = v.max(0.0) as u32;
                    let had = if q > 0 { self.depth[k].insert(p, q) } else { self.depth[k].remove(&p) };
                    if had.unwrap_or(0) != q { self.changes.push((ts, k == 0, p, q)); }
                }
            } else if name.starts_with("order.") || name == "resync" || name.starts_with("trade.") {
            } else if let Some(row) = name.strip_prefix("row.") {
                match row.split_once('.') {
                    Some(("reset", _)) => self.rows.values_mut().for_each(|r| (r[1], r[2]) = (0, 0)),
                    Some((p, col)) => if let (Ok(p), Ok(col)) = (p.parse::<i32>(), col.parse::<usize>()) { if let Some(x) = self.rows.entry(p).or_default().get_mut(col) { *x = *v as i64; } }
                    None => {}
                }
            } else if name.starts_with("alert.") {
                self.said.push((ts, format!("{} {v}", name[6..].replace('.', " "))));
            } else if let Some(of) = name.strip_suffix(".price") {
                let value = out.iter().find(|(n, _)| n.strip_prefix(of).is_some_and(|t| [".volume", ".value", ".total", ".buy", ".sell", ".ratio"].contains(&t))).map(|p| p.1);
                if self.marks.len() == KEEP { self.marks.pop_front(); }
                self.marks.push_back(Mark { ts, name: of.into(), px: *v, value });
            } else if v.is_finite() && !out.iter().any(|(n, _)| n.ends_with(".price") && name.starts_with(n.trim_end_matches("price"))) {
                let s = self.series.entry(name.clone()).or_default();
                if s.len() == KEEP { s.pop_front(); }
                match s.back_mut() { Some(b) if b.0 == ts => b.1 = *v, _ => s.push_back((ts, *v)) }
            }
        }
    }
}

fn int(q: u32) -> i32 {
    q.min(i32::MAX as u32) as i32
}

pub fn spec(hub: &Hub, key: &str, settings: &str) -> String {
    format!("{}|{}|{key}|{settings}", hub.sym, hub.tick)
}

pub fn merged(defaults: &str, user: &str) -> String {
    let mut all = pairs(defaults);
    all.remove("name");
    all.extend(pairs(user));
    all.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(";")
}

fn pairs(s: &str) -> BTreeMap<&str, &str> {
    s.split(';').filter_map(|w| w.split_once('=')).map(|(k, v)| (k.trim(), v.trim())).collect()
}

pub fn gold(sym: &str, key: &str) -> &'static str {
    if !(sym.starts_with("GC") || sym.starts_with("MGC")) { return ""; }
    match key {
        "market_explorer" => "sweepTicks=5;sweep=25;stopSweep=25;runTicks=4;run=150;absorption=30;spike=30;spikeTicks=5;stopVolume=150;signal=50",
        "liquidity" => "change=50;absolute=50",
        "absorption" => "size=20",
        "absorption_fv" => "size=30",
        "block_orders" => "small=10;middle=25;large=50",
        "cvd_volume" => "reset=200",
        "stops_icebergs_alerts" => "icebergs=150;stops=150",
        _ => "",
    }
}

#[derive(Default)]
struct OneTrade {
    all: indicators::heat::consolidate::Consolidator,
    min: i32,
}
impl OneTrade {
    fn tell(&self, c: Option<indicators::heat::consolidate::Consolidated>, out: &mut Out) {
        let Some(c) = c.filter(|c| c.size >= self.min) else { return };
        let side = if c.buy { "consolidated.buy" } else { "consolidated.sell" };
        out.push((format!("{side}.price"), c.price));
        out.push((format!("{side}.volume"), c.size as f64));
    }
}
impl Module for OneTrade {
    fn interval_ns(&self) -> Option<i64> { None }
    fn on_price_scale(&self) -> bool { true }
    fn needs_mbo(&self) -> bool { true }
    fn on_exec(&mut self, e: &Exec, out: &mut Out) {
        let done = self.all.trade(f64::from(e.price), e.size, e.bid_aggressor, e.aggressor_id, e.passive_id);
        self.tell(done, out);
    }
    fn on_mbo(&mut self, m: &Mbo, out: &mut Out) {
        let done = match *m { Mbo::Send { id, is_bid, .. } => self.all.send(id, is_bid), Mbo::Replace { .. } => self.all.replace(), Mbo::Cancel { id } => self.all.cancel(id) };
        self.tell(done, out);
    }
}

struct PriceLines {
    at: Vec<f64>,
    unread: bool,
}
impl Module for PriceLines {
    fn interval_ns(&self) -> Option<i64> { Some(SEC) }
    fn on_price_scale(&self) -> bool { true }
    fn on_interval(&mut self, out: &mut Out) {
        if std::mem::take(&mut self.unread) { out.push(("alert.price.lines.file.unreadable".into(), 0.0)); }
        for (k, p) in self.at.iter().enumerate() { out.push((format!("line{k:03}"), *p)); }
    }
}

#[derive(Default)]
struct KbVwap(indicators::heat::kb::SessionVwap);
impl Module for KbVwap {
    fn interval_ns(&self) -> Option<i64> { None }
    fn on_price_scale(&self) -> bool { true }
    fn on_aggressor_trade(&mut self, price: f64, size: i32, bid_aggressor: bool, out: &mut Out) {
        out.push(("kb.vwap".into(), self.0.trade(price, size, bid_aggressor)));
    }
}

struct Ladder {
    dom: indicators::heat::dom::Dom,
    events: Vec<indicators::heat::dom::DomEvent>,
}
impl Ladder {
    fn tell(&mut self, out: &mut Out) {
        use indicators::heat::dom::DomEvent as E;
        for e in self.events.drain(..) {
            match e {
                E::Session { price, volume } => out.push((format!("row.{price}.0"), volume as f64)),
                E::Current { bid, price, size } => out.push((format!("row.{price}.{}", if bid { 1 } else { 2 }), size as f64)),
                E::Delta { price, delta, .. } => out.push((format!("row.{price}.3"), delta as f64)),
                E::ResetCurrent => out.push(("row.reset.current".into(), 0.0)),
                _ => {}
            }
        }
    }
}
impl Module for Ladder {
    fn interval_ns(&self) -> Option<i64> { None }
    fn on_price_scale(&self) -> bool { false }
    fn on_time(&mut self, now_ns: i64) { self.dom.time(now_ns); }
    fn on_aggressor_trade(&mut self, price: f64, size: i32, bid_aggressor: bool, out: &mut Out) {
        self.dom.trade(price, size, bid_aggressor, &mut self.events);
        self.tell(out);
    }
    fn on_bbo(&mut self, bid: i32, ask: i32) { self.dom.bbo(bid, ask, &mut self.events); }
}

pub fn create(key: &str, settings: &str, tick: f64) -> Option<Box<dyn Module>> {
    use indicators::heat::{absorption::*, acvd::*, ag::*, bands::*, book_wma::BookWma, charts::*, explorer::*, footprint::Footprint, fv, hidden::HiddenOrders, iceberg::*, imbalance, liquidity::{Liquidity, LiquiditySettings}, lt::*, ma::{Kind as MaKind, MaLines}, oscillators::*, price_alert::PriceAlerts, sit_chart::*, sit_tracker::*, stochastic::Params, tape::*, toolbox::*, bookflow::*, trend::*, volume::*};
    if key == "of" {
        let mut filters = vec![];
        let mut version = "3";
        for one in settings.split('|') {
            let mut words: Vec<&str> = one.split_whitespace().collect();
            words.retain(|w| match w.strip_prefix("version=") { Some(v) => { version = v; false } None => true });
            filters.push(Filter::parse(&words.join(" "))?);
        }
        filters.sort_by_key(|f| matches!(f, Filter::DistributionBySize { .. } | Filter::PriceInversion { .. } | Filter::OrdersPerPrice | Filter::AverageSize));
        return Some(Box::new(match version { "249" => BookFlow::v249(filters, 1.0, 1.0), "111" => BookFlow::v111(filters, 1.0, 1.0), _ => BookFlow::new(filters, 1.0, 1.0) }));
    }
    let set = pairs(settings);
    let p = |k: &str, d: f64| set.get(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(d);
    let n = |k: &str, d: usize| (p(k, d as f64).max(1.0) as usize).min(100_000);
    let secs = |k: &str, d: f64| (p(k, d).clamp(0.01, 86_400.0) * 1e9) as i64;
    let old = set.get("version") == Some(&"374");
    let explorer = || {
        let mut s = ExplorerSettings { full_depth: p("mbo", 0.0) > 0.0, ..ExplorerSettings::default() };
        s.sweep_min_range = p("sweepTicks", s.sweep_min_range as f64) as _;
        s.sweep_volume = p("sweep", s.sweep_volume);
        s.stop_sweep_volume = p("stopSweep", s.stop_sweep_volume);
        s.stop_run_min_range = p("runTicks", s.stop_run_min_range as f64) as _;
        let run = p("run", s.stop_run_volume.0);
        s.stop_run_volume = (run, run);
        s.absorption_volume = p("absorption", s.absorption_volume);
        s.absorption_window_s = p("absorptionSeconds", s.absorption_window_s);
        let spike = p("spike", s.spike_volume.0);
        s.spike_volume = (spike, spike);
        s.spike_min_range = p("spikeTicks", s.spike_min_range as f64) as _;
        s.spike_ratio = p("spikeRatio", s.spike_ratio);
        let stop = p("stopVolume", s.stop_volume.positive);
        (s.stop_volume.positive, s.stop_volume.negative) = (stop, stop);
        let signal = p("signal", s.signals[0].thresholds.positive);
        s.signals = s.signals.map(|mut x| { (x.thresholds.positive, x.thresholds.negative) = (signal, signal); x });
        if old { s.legacy = true; s.signals = s.signals.map(|x| MarketSignal { mode: TriggerMode::OnMax, ..x }); }
        s
    };
    let ma = |kind| {
        let mut lines = [(n("period", 14) as _, false); 5];
        lines[0].1 = true;
        Box::new(MaLines::new(kind, lines, secs("seconds", 1.0)))
    };
    Some(match key {
        "market_explorer" => {
            let f = p("trend", 0.0) as _;
            if p("trend", 0.0) > 0.0 { Box::new(Explorer::new(ExplorerSettings { stop_trace: true, ..explorer() }).with_trend(TrendFactors { stop_run: f, spike: f, signals: [f; 3], stop_volume: f })) } else { Box::new(Explorer::new(explorer())) }
        }
        "imbalance" if old => { let [a, b] = imbalance::LINES; Box::new(imbalance::Imbalance::new([a, imbalance::Line { above: false, ..b }])) }
        "imbalance" => { let t = p("percent", 20.0) as _; let [a, b] = imbalance::LINES; Box::new(imbalance::Imbalance::new([imbalance::Line { threshold: t, ..a }, imbalance::Line { threshold: t, ..b }])) }
        "liquidity" => {
            let d = LiquiditySettings::default();
            Box::new(Liquidity::new(LiquiditySettings { change_size: p("change", d.change_size as f64) as _, absolute_size: p("absolute", d.absolute_size as f64) as _, ..d }))
        }
        "hidden_orders" => {
            let mut e = HiddenOrders::default();
            if let Some(mode) = set.get("mode") {
                use indicators::heat::hidden::Filter as F;
                let f = match *mode { "combined" => F::Combined, "synthetic" => F::Synthetic, _ => F::Native };
                (e.filter, e.finished_filter, e.synthetic) = (f, f, *mode != "native");
            }
            Box::new(e)
        }
        "trend" => {
            let d = AtrSettings::default();
            let a = || AtrSettings { bar_units: p("bar", d.bar_units as f64 * 10.0) as i64 / 10, multiplier: p("multiplier", d.multiplier as f64) as _, atr_period: p("atr", d.atr_period as f64) as _, switch_ticks: p("switch", d.switch_ticks as f64) as _ };
            let t = TrendAtr::new(a(), a()).with_markers();
            Box::new(if old { t.legacy() } else { t })
        }
        "price_alert" => Box::new(PriceAlerts::new(&set.get("prices").map_or(vec![], |v| v.split('/').filter_map(|p| Some((p.trim().parse::<f64>().ok()? / tick).round() as _)).collect()))),
        "stops_icebergs" => Box::new(StopsIcebergs::new(p("version", 0.0) == 117.0)),
        "icebergs" => Box::new(IcebergsOnChart::default()),
        "sit_subchart" => Box::new(StopsIcebergsSubChart::new(p("version", 0.0) == 3619.0)),
        "stops_icebergs_tracker" => Box::new(SitTracker::new(LineSettings::default(), LineSettings::default())),
        "stops_icebergs_alerts" => {
            let auto = p("auto", 0.0) > 0.0;
            Box::new(SitAlerts::new(tick, Settings { icebergs_alert: true, stops_alert: true, icebergs_alert_auto: auto, stops_alert_auto: auto, icebergs_alert_threshold: p("icebergs", 10.0) as _, stops_alert_threshold: p("stops", 10.0) as _, ..Settings::default() }))
        }
        "absorption" => Box::new(Absorption::new(AbsorptionSettings { v123: p("version", 0.0) == 123.0, min_size: p("size", 100.0) as _, window_ns: (p("ms", 10.0) * 1e6) as _, ..AbsorptionSettings::default() })),
        "absorption_fv" => Box::new(fv::AbsModule(fv::AbsAlert::new(fv::AbsSettings { size: p("size", 5000.0) as _, ..Default::default() }))),
        "block_orders" => Box::new(fv::BlockModule::new(fv::BlockSettings { levels: [p("small", 50.0) as _, p("middle", 100.0) as _, p("large", 150.0) as _], ..Default::default() })),
        "cvd_volume" => Box::new(fv::CvdModule(fv::CvdVolume::new(fv::CvdSettings { ratio: p("ratio", 150.0) as _, reset_volume: p("reset", 1000.0) as _, ..Default::default() }))),
        "imbalance_fv" => {
            let mut m = fv::ImbalanceModule::default();
            m.alert = fv::Imbalance::new(fv::ImbalanceSettings { from_tick: p("from", 1.0) as _, to_tick: p("to", 3.0) as _, percent: p("percent", 100.0) as _ });
            Box::new(m)
        }
        "range_bars" => Box::new(fv::RangeModule(fv::FpRangeBars::new(fv::RangeSettings { ticks: p("ticks", 6.0) as _, ..Default::default() }))),
        "mph_alert" => Box::new(fv::MphModule(fv::MphAlert::new(fv::MphSettings { ticks: p("ticks", 6.0) as _, count: p("count", 2.0) as _, percent: p("percent", 200.0) as _, ..Default::default() }))),
        "pace_of_tape_fv" => Box::new(fv::PaceModule(fv::PaceOfTape::new(Default::default()))),
        "acvd" => Box::new(Acvd::new(OrderFilter::default(), OrderFilter::default())),
        "agaggr" => Box::new(AgAggressors::new(p("threshold", 10.0) as _)),
        "agma" => Box::new(AgMa::new(n("seconds", 30) as _, p("price", 1.0) > 0.0)),
        "deltaq" => Box::new(DeltaQ::new(Some(n("levels", 10) as _))),
        "paceoftape" => Box::new(PaceOfTape::new(n("a", 3) as _, n("b", 100) as _, secs("seconds", 2.0))),
        "balance" => Box::new(BalanceMeter::new(n("levels", 5) as _, p("mode", 0.0) as _)),
        "bookbracket" => Box::new(BookBracket::new(n("volume", 5) as _, SEC)),
        "htape" => Box::new(HorizontalTape::new(p("pro", 1.0) > 0.0)),
        "footprint" => Box::new(Footprint::new(set.contains_key("reversal").then(|| n("reversal", 10) as _), secs("seconds", 60.0))),
        "liquidity_tracker" => Box::new(LiquidityTracker::new(LtSettings { half_life_levels: p("halfLife", 10.0), ..LtSettings::default() })),
        "marketwatch" => Box::new(LastPrice::new("last.price", 1.0, SEC / 2)),
        "wma" => Box::new(BookWma::new([0.2; 5], n("levels", 5) as _, 1.0, SEC)),
        "bollinger" => Box::new(Bollinger::new(false, n("period", 14) as _, p("deviation", 2.0) as _, secs("seconds", 1.0))),
        "keltner" => Box::new(Keltner::new(false, n("period", 14) as _, n("atr", 14) as _, [p("width", 2.0) as _, 0.0, 0.0], false, secs("seconds", 1.0))),
        "dtrend" => Box::new(DTrend::new(p("length", 20.0) as _, secs("seconds", 1.0))),
        "sma" => ma(MaKind::Sma),
        "ema" => ma(MaKind::Ema),
        "lwma" => ma(MaKind::Lwma),
        "aema" => ma(MaKind::Aema),
        "cci" => Box::new(Cci::new(n("period", 40) as _, 0.015, secs("seconds", 1.0))),
        "vwap" => Box::new(Vwap::new(1.0, 86400, Vec::new())),
        "vwap_moving" => Box::new(MovingVwap::new(1.0, n("period", 1000) as _)),
        "valines" => Box::new(ValueArea::new(p("percent", 70.0) as _)),
        "stochastic" => Box::new(StochasticBars::new(Params { k_period: n("k", 15), d_period: n("d", 9), slowing: n("slowing", 9) }).every(secs("seconds", 1.0))),
        "stochpower" => Box::new(StochPower::new(n("period", 10) as _, secs("seconds", 30.0))),
        "heikin" => Box::new(HeikinAshi::new(n("seconds", 5) as _)),
        "renko" => Box::new(Renko::new(n("ticks", 10) as _)),
        "mazones" => Box::new(MaZones::new([(14, 28); 5], 1)),
        "consolidate" => Box::new(OneTrade { min: p("min", 1.0) as _, ..Default::default() }),
        "notes" => {
            let symbol = set.get("symbol").copied().unwrap_or("");
            let file = set.get("file").copied().unwrap_or("");
            let text = if file.is_empty() { Ok(String::new()) } else { std::fs::read_to_string(file) };
            let at = text.as_deref().map(|t| indicators::heat::notes::parse_price_lines(t.trim_start_matches('\u{feff}'), symbol, symbol.is_empty(), tick).0.lines.iter().map(|l| l.price).collect()).unwrap_or_default();
            Box::new(PriceLines { at, unread: text.is_err() })
        }
        "kb_vwap" => Box::<KbVwap>::default(),
        "dom" => {
            let d = indicators::heat::dom::DomSettings::default();
            Box::new(Ladder { dom: indicators::heat::dom::Dom::new(indicators::heat::dom::DomSettings { reset_ms: p("resetMs", d.reset_ms as f64) as _, ..d }), events: vec![] })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_menu_entry_has_an_engine() {
        for key in crate::heat::ids().filter_map(|id| id.strip_prefix("arcticfox.hm_bm_")).filter(|k| !crate::heat::of_two(k)) {
            let made = match key.strip_prefix("of_") { Some(kind) => create("of", kind, 0.25), None => create(key, "", 0.25) };
            assert!(made.is_some(), "{key}");
        }
    }

    #[test]
    fn every_engine_runs_a_market() {
        let mut hub = Hub::new("ES", 0.25, "");
        for k in 0..20 { hub.bids.insert(1000 - k, 30); hub.asks.insert(1001 + k, 30); }
        hub.bm = Some(Log::new(Base::of(&hub)));
        let mut runs: Vec<(&str, Run)> = crate::heat::ids().filter_map(|id| id.strip_prefix("arcticfox.hm_bm_")).filter(|k| !crate::heat::of_two(k)).map(|k| match k.strip_prefix("of_") { Some(kind) => (k, Run::new("of", kind, &hub).unwrap()), None => (k, Run::new(k, "", &hub).unwrap()) }).collect();
        let log = hub.bm.as_mut().unwrap();
        for n in 1u64..6000 {
            let ts = n as i64 * 50_000_000;
            let (bid, px) = (n % 2 == 0, 1000 + (n / 300 % 7) as i64 + (n % 2 == 1) as i64);
            log.push(Feed::Order { ts, id: n, had: false, gone: false, bid, px: px as i32 - if bid { 1 } else { -1 }, qty: 1 + (n % 90) as u32 });
            if n > 5 { log.push(Feed::Order { ts, id: n - 5, had: true, gone: n % 3 == 0, bid: (n - 5) % 2 == 0, px: px as i32, qty: (n % 40) as u32 + 1 }); }
            log.push(Feed::Depth { ts, bid, px: px - bid as i64, qty: (n % 70) as u32 });
            log.push(Feed::Bbo { bid: px - 1, ask: px });
            log.push(Feed::Trade { ts, px, qty: 1 + (n % 150) as u32, buy: n % 5 < 3, taker: n / 4 + 1, maker: n.saturating_sub(5) });
        }
        let mut silent = vec![];
        for (key, r) in &mut runs {
            println!("run {key}");
            r.run(&hub);
            while r.behind { r.run(&hub); }
            if r.series.is_empty() && r.marks.is_empty() && r.said.is_empty() && r.depth.iter().all(|d| d.is_empty()) { silent.push(*key); }
        }
        println!("silent: {silent:?}");
        assert!(silent.len() * 2 < runs.len(), "{silent:?}");
    }

    #[test]
    fn what_the_user_wrote_goes_over_the_defaults() {
        assert_eq!(merged("minSize=1; maxSize=10", " maxSize = 50 "), "maxSize=50;minSize=1");
        assert_eq!(merged("name=value; name=value", ""), "");
    }
    #[test]
    fn one_trade_and_one_book() {
        let mut m = create("consolidate", "", 0.1).unwrap();
        let mut out = Out::new();
        let fill = |price, id: &'static str| Exec { price, size: 2, bid_aggressor: true, aggressor_id: id, passive_id: "", execution_start: false, execution_end: false };
        for e in [fill(100, "1"), fill(102, "1"), fill(103, "2")] { m.on_exec(&e, &mut out); }
        assert_eq!(out, [("consolidated.buy.price".to_string(), 101.0), ("consolidated.buy.volume".to_string(), 4.0)]);
        let mut book = indicators::heat::multibook::Multibook::new(0.1, 1.0);
        for (multiplier, size) in [(1.0, 5), (10.0, 30)] {
            let k = book.add_source(0.1, multiplier);
            book.seed(k, true, 100, size);
        }
        book.rebuild().unwrap();
        assert_eq!(book.shown_size(book.visible(true)[&100]), 8);
    }

    #[test]
    fn the_adapter_gives_what_the_engine_gives() {
        let mut hub = Hub::new("ES", 0.25, "");
        hub.bm = Some(Log::default());
        let mut run = Run::new("of", "size minSize=5 maxSize=20", &hub).unwrap();
        let mut direct = create("of", "size minSize=5 maxSize=20", 0.25).unwrap();
        let (mut out, mut want) = (Out::new(), BTreeMap::new());
        for (n, qty) in [3u32, 7, 12, 40, 19].into_iter().enumerate() {
            let (id, px) = (n as u64 + 1, 100 + n as i32);
            hub.bm.as_mut().unwrap().push(Feed::Order { ts: n as i64, id, had: false, gone: false, bid: true, px, qty });
            direct.on_mbo(&Mbo::Send { id: &id.to_string(), is_bid: true, price: px, size: qty as i32 }, &mut out);
            if (5..=20).contains(&qty) { want.insert(px as Ticks, qty); }
        }
        run.run(&hub);
        assert_eq!(run.depth[0], want);
        assert!(out.iter().any(|p| p.0 == "depth.bid.value" && p.1 == 7.0));
        let mut later = Run::new("of", "size minSize=5 maxSize=20", &hub).unwrap();
        later.run(&hub);
        assert_eq!((&later.depth[0], later.changes.iter().map(|c| (c.0, c.2)).collect::<Vec<_>>()), (&want, vec![(1, 101), (2, 102), (4, 104)]));
        hub.bm.as_mut().unwrap().restart(Base::default());
        assert!(run.stale(&hub));
    }
}

#[cfg(test)]
mod measure {
    use af_core::{store::TickFile, MdEvent};

    fn show(name: &str, mut v: Vec<u64>, minutes: f64) {
        v.sort_unstable();
        let at = |q: f64| v.get(((v.len() as f64 - 1.0) * q) as usize).copied().unwrap_or(0);
        println!("{name}: n={} ({:.0}/min) p50={} p90={} p99={} p999={} max={}", v.len(), v.len() as f64 / minutes, at(0.5), at(0.9), at(0.99), at(0.999), at(1.0));
    }

    #[test]
    #[ignore]
    fn measure_recording() {
        let f = TickFile::open_path(std::path::Path::new(&std::env::var("AF_AFT").expect("AF_AFT"))).unwrap();
        let (mut single, mut sweeps) = (vec![], Vec::<(i64, bool, u64, i64, i64)>::new());
        f.read(f.last().unwrap() - af_core::store::DAY, i64::MAX, &mut |r| {
            let (qty, buy, px) = (r.vol as u64, r.ask_vol > 0, r.c as i64);
            single.push(qty);
            match sweeps.last_mut() {
                Some(s) if s.0 == r.ts && s.1 == buy => { s.2 += qty; s.3 = s.3.min(px); s.4 = s.4.max(px); }
                _ => sweeps.push((r.ts, buy, qty, px, px)),
            }
        }).unwrap();
        let minutes = sweeps.len() as f64 / sweeps.len().max(1) as f64 * ((sweeps.last().map_or(0, |l| l.0) - sweeps.first().map_or(0, |l| l.0)) as f64 / 6e10).max(1.0);
        println!("trade span {minutes:.0} min");
        show("trade", single, minutes);
        show("aggressive order", sweeps.iter().map(|s| s.2).collect(), minutes);
        show("sweep ticks", sweeps.iter().map(|s| (s.4 - s.3) as u64 + 1).collect(), minutes);
        let depth = af_core::aft::AftReader::open(std::path::Path::new(&std::env::var("AF_AFM").expect("AF_AFM"))).unwrap().filter_map(|e| match e { MdEvent::Depth(d) if d.qty > 0 => Some(d.qty as u64), _ => None }).collect();
        show("book level", depth, 1.0);
    }
}
