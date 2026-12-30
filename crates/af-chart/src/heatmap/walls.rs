use af_core::{Nanos, Side, Ticks, Trade};
use std::collections::{BTreeMap, HashMap, VecDeque};

const MS: i64 = 1_000_000;

#[derive(Debug, Clone)]
pub struct WallParams {
    pub window_ticks: i64,
    pub k: f64,
    pub rank_pct: f64,
    pub rank_secs: i64,
    pub grace_ms: i64,
    pub fill_window_ms: i64,
    pub fill_ratio: f64,
    pub absorb_ratio: f64,
    pub absorb_hold_ms: i64,
}
impl Default for WallParams {
    fn default() -> Self {
        WallParams { window_ticks: 20, k: 5.0, rank_pct: 95.0, rank_secs: 300, grace_ms: 1000, fill_window_ms: 200, fill_ratio: 0.7, absorb_ratio: 0.5, absorb_hold_ms: 500 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallInfo {
    pub px: Ticks,
    pub qty: u32,
    pub age_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallKind {
    Appeared,
    Pulled,
    Filled,
    Absorbed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WallEvent {
    pub ts: Nanos,
    pub side: Side,
    pub px: Ticks,
    pub qty: u32,
    pub age_ms: i64,
    pub kind: WallKind,
}

struct Wall {
    since: Nanos,
    qty: u32,
    peak: u32,
    miss_since: Option<Nanos>,
    traded: u64,
    first_hit: Option<Nanos>,
    absorbed: bool,
}

pub struct WallTracker {
    pub p: WallParams,
    active: HashMap<(Side, Ticks), Wall>,
    pub events: Vec<WallEvent>,
    recent: VecDeque<(Nanos, Ticks, Side, u32)>,
    samples: VecDeque<(Nanos, Vec<u32>)>,
    thr: u32,
    thr_at: Nanos,
    cols_seen: u64,
}

fn median(v: &mut Vec<u32>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_unstable();
    let m = v.len() / 2;
    if v.len() % 2 == 1 { v[m] as f64 } else { (v[m - 1] + v[m]) as f64 / 2.0 }
}

impl WallTracker {
    pub fn new(p: WallParams) -> Self {
        WallTracker { p, active: HashMap::new(), events: vec![], recent: VecDeque::new(), samples: VecDeque::new(), thr: 0, thr_at: i64::MIN / 2, cols_seen: 0 }
    }

    pub fn active(&self) -> impl Iterator<Item = (Side, WallInfo)> + '_ {
        self.active.iter().map(|(&(s, px), w)| (s, WallInfo { px, qty: w.qty, age_ms: 0 }))
    }

    pub fn on_trade(&mut self, t: &Trade) {
        self.recent.push_back((t.ts, t.px, t.aggressor, t.qty));
        while self.recent.front().is_some_and(|r| t.ts - r.0 > 1000 * MS) {
            self.recent.pop_front();
        }
        let side = if t.aggressor == Side::Sell { Side::Buy } else { Side::Sell };
        if let Some(w) = self.active.get_mut(&(side, t.px)) {
            w.traded += t.qty as u64;
            w.first_hit.get_or_insert(t.ts);
        }
    }

    fn refresh_threshold(&mut self, now: Nanos) {
        if now - self.thr_at < 1000 * MS {
            return;
        }
        let mut all: Vec<u32> = self.samples.iter().flat_map(|(_, v)| v.iter().copied()).collect();
        if all.is_empty() {
            return;
        }
        all.sort_unstable();
        let idx = (((self.p.rank_pct / 100.0) * all.len() as f64).ceil() as usize).clamp(1, all.len()) - 1;
        self.thr = all[idx];
        self.thr_at = now;
    }

    pub fn on_column(&mut self, now: Nanos, bids: &BTreeMap<Ticks, u32>, asks: &BTreeMap<Ticks, u32>) -> (Option<WallInfo>, Option<WallInfo>) {
        self.cols_seen += 1;
        if self.cols_seen % 10 == 1 {
            self.samples.push_back((now, bids.values().chain(asks.values()).copied().collect()));
        }
        while self.samples.front().is_some_and(|s| now - s.0 > self.p.rank_secs * 1000 * MS) {
            self.samples.pop_front();
        }
        self.refresh_threshold(now);

        let mut thick: HashMap<(Side, Ticks), u32> = HashMap::new();
        for (side, book) in [(Side::Buy, bids), (Side::Sell, asks)] {
            for (&px, &qty) in book {
                let mut nb: Vec<u32> = book.range(px - self.p.window_ticks..=px + self.p.window_ticks).filter(|(&p, _)| p != px).map(|(_, &q)| q).collect();
                let score = qty as f64 / median(&mut nb).max(1.0);
                if score >= self.p.k && qty >= self.thr {
                    thick.insert((side, px), qty);
                }
            }
        }

        for (&(side, px), &qty) in &thick {
            match self.active.get_mut(&(side, px)) {
                Some(w) => {
                    w.qty = qty;
                    w.peak = w.peak.max(qty);
                    w.miss_since = None;
                }
                None => {
                    self.active.insert((side, px), Wall { since: now, qty, peak: qty, miss_since: None, traded: 0, first_hit: None, absorbed: false });
                    self.events.push(WallEvent { ts: now, side, px, qty, age_ms: 0, kind: WallKind::Appeared });
                }
            }
        }

        let keys: Vec<_> = self.active.keys().copied().collect();
        for key in keys {
            let (side, px) = key;
            let alive = thick.contains_key(&key);
            let w = self.active.get_mut(&key).unwrap();
            let age = (now - w.since) / MS;
            if alive {
                if !w.absorbed && w.traded as f64 >= self.p.absorb_ratio * w.peak as f64 && w.first_hit.is_some_and(|t| now - t >= self.p.absorb_hold_ms * MS) {
                    w.absorbed = true;
                    self.events.push(WallEvent { ts: now, side, px, qty: w.qty, age_ms: age, kind: WallKind::Absorbed });
                }
                continue;
            }
            let ms = *w.miss_since.get_or_insert(now);
            if now - ms < self.p.grace_ms * MS {
                continue;
            }
            let end_ts = ms;
            let near: u64 = self.recent.iter()
                .filter(|r| r.1 == px && r.2 != side && end_ts - r.0 <= self.p.fill_window_ms * MS && r.0 <= end_ts)
                .map(|r| r.3 as u64).sum();
            let kind = if near as f64 >= self.p.fill_ratio * w.qty.max(1) as f64 { WallKind::Filled } else { WallKind::Pulled };
            self.events.push(WallEvent { ts: end_ts, side, px, qty: w.qty, age_ms: (end_ts - w.since) / MS, kind });
            self.active.remove(&key);
        }

        let top = |side: Side| {
            thick.iter().filter(|((s, _), _)| *s == side).max_by_key(|(_, &q)| q)
                .map(|((_, px), &qty)| WallInfo { px: *px, qty, age_ms: self.active.get(&(side, *px)).map(|w| (now - w.since) / MS).unwrap_or(0) })
        };
        (top(Side::Buy), top(Side::Sell))
    }
}
