pub mod orders;
pub mod signals;
pub mod tape;
pub mod walls;

use af_core::{DepthUpdate, MdEvent, Nanos, Side, Ticks, Trade};
use std::collections::{BTreeMap, VecDeque};
use walls::{WallEvent, WallParams, WallTracker};

#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    pub px: Ticks,
    pub side: Side,
    pub end: u32,
    pub max: u32,
}

#[derive(Debug, Clone)]
pub struct Column {
    pub ts: Nanos,
    pub levels: Vec<Level>,
    pub top_bid_wall: Option<walls::WallInfo>,
    pub top_ask_wall: Option<walls::WallInfo>,
}

#[derive(Debug, Clone, Default)]
pub struct BarSummary {
    pub bid_wall: Option<walls::WallInfo>,
    pub ask_wall: Option<walls::WallInfo>,
    pub imbalance: f64,
    pub appeared: [u32; 2],
    pub pulled: [u32; 2],
    pub filled: [u32; 2],
    pub absorbed: [u32; 2],
    pub max: [u32; 2],
}

pub struct HeatmapStore {
    pub col_ns: i64,
    pub max_cols: usize,
    pub max_levels: usize,
    bids: BTreeMap<Ticks, u32>,
    asks: BTreeMap<Ticks, u32>,
    maxes: BTreeMap<(bool, Ticks), u32>,
    cur_start: Option<Nanos>,
    pub cols: VecDeque<Column>,
    pub trades: VecDeque<Trade>,
    pub max_trades: usize,
    pub walls: WallTracker,
}

impl HeatmapStore {
    pub fn new(col_ms: i64, max_cols: usize, wall: WallParams) -> Self {
        HeatmapStore {
            col_ns: col_ms * 1_000_000,
            max_cols,
            max_levels: 200,
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
            maxes: BTreeMap::new(),
            cur_start: None,
            cols: VecDeque::new(),
            trades: VecDeque::new(),
            max_trades: 200_000,
            walls: WallTracker::new(wall),
        }
    }

    pub fn bids(&self) -> &BTreeMap<Ticks, u32> {
        &self.bids
    }
    pub fn asks(&self) -> &BTreeMap<Ticks, u32> {
        &self.asks
    }
    pub fn events(&self) -> &[WallEvent] {
        &self.walls.events
    }

    pub fn on_event(&mut self, ev: &MdEvent) {
        match ev {
            MdEvent::Depth(d) => self.on_depth(d),
            MdEvent::Trade(t) => {
                self.roll(t.ts);
                self.walls.on_trade(t);
                self.trades.push_back(t.clone());
                if self.trades.len() > self.max_trades {
                    self.trades.pop_front();
                }
            }
            _ => {}
        }
    }

    fn on_depth(&mut self, d: &DepthUpdate) {
        self.roll(d.ts);
        let (book, is_ask) = if d.side == Side::Buy { (&mut self.bids, false) } else { (&mut self.asks, true) };
        if d.qty == 0 { book.remove(&d.px); } else { book.insert(d.px, d.qty); }
        let m = self.maxes.entry((is_ask, d.px)).or_insert(0);
        *m = (*m).max(d.qty);
    }

    fn roll(&mut self, ts: Nanos) {
        let start = *self.cur_start.get_or_insert_with(|| {
            let s = ts - ts.rem_euclid(self.col_ns);
            s
        });
        if self.maxes.is_empty() {
            self.reseed();
        }
        let mut s = start;
        let mut closed = 0;
        while ts >= s + self.col_ns {
            self.close_col(s);
            s += self.col_ns;
            closed += 1;
            if closed > 600 {
                s = ts - ts.rem_euclid(self.col_ns);
                break;
            }
        }
        self.cur_start = Some(s);
    }

    fn reseed(&mut self) {
        for (&p, &q) in &self.bids { self.maxes.insert((false, p), q); }
        for (&p, &q) in &self.asks { self.maxes.insert((true, p), q); }
    }

    fn close_col(&mut self, start: Nanos) {
        let mut levels: Vec<Level> = self.maxes.iter().filter_map(|(&(ask, px), &mx)| {
            let book = if ask { &self.asks } else { &self.bids };
            let end = book.get(&px).copied().unwrap_or(0);
            let max = mx.max(end);
            (max > 0).then_some(Level { px, side: if ask { Side::Sell } else { Side::Buy }, end, max })
        }).collect();
        levels.sort_by_key(|l| (l.side == Side::Sell, l.px));
        self.trim(&mut levels);
        let (tb, ta) = self.walls.on_column(start + self.col_ns, &self.bids, &self.asks);
        self.cols.push_back(Column { ts: start, levels, top_bid_wall: tb, top_ask_wall: ta });
        if self.cols.len() > self.max_cols {
            self.cols.pop_front();
        }
        self.maxes.clear();
        self.reseed();
    }

    fn trim(&self, levels: &mut Vec<Level>) {
        let n = self.max_levels;
        let (bb, ba) = (self.bids.keys().next_back().copied(), self.asks.keys().next().copied());
        levels.retain(|l| match (l.side, bb, ba) {
            (Side::Buy, Some(b), _) => b - l.px < n as i64,
            (Side::Sell, _, Some(a)) => l.px - a < n as i64,
            _ => true,
        });
    }

    pub fn cells(&self, t0: Nanos, t1: Nanos, p0: Ticks, p1: Ticks) -> Vec<(Nanos, Level)> {
        self.cols.iter().filter(|c| c.ts + self.col_ns > t0 && c.ts < t1)
            .flat_map(|c| c.levels.iter().filter(|l| l.px >= p0 && l.px <= p1).map(|l| (c.ts, l.clone())))
            .collect()
    }

    fn col_range(&self, t0: Nanos, t1: Nanos) -> impl Iterator<Item = &Column> {
        let i = self.cols.partition_point(|c| c.ts < t0);
        self.cols.iter().skip(i).take_while(move |c| c.ts < t1)
    }

    pub fn summary(&self, t0: Nanos, t1: Nanos, levels: usize) -> Option<BarSummary> {
        let cols: Vec<&Column> = self.col_range(t0, t1).collect();
        if cols.is_empty() {
            return None;
        }
        let best = |f: fn(&Column) -> Option<walls::WallInfo>| cols.iter().filter_map(|c| f(c)).max_by_key(|w| w.qty);
        let mut s = BarSummary {
            bid_wall: best(|c| c.top_bid_wall),
            ask_wall: best(|c| c.top_ask_wall),
            imbalance: self.imbalance(t0, t1, levels).unwrap_or(0.0),
            max: [Side::Buy, Side::Sell].map(|s| cols.iter().flat_map(|c| &c.levels).filter(|l| l.side == s).map(|l| l.max).max().unwrap_or(0)),
            ..Default::default()
        };
        for e in self.walls.events.iter().rev().take_while(|e| e.ts >= t0).filter(|e| e.ts < t1) {
            let k = match (e.kind, e.side) {
                (walls::WallKind::Appeared, Side::Buy) => &mut s.appeared[0],
                (walls::WallKind::Appeared, Side::Sell) => &mut s.appeared[1],
                (walls::WallKind::Pulled, Side::Buy) => &mut s.pulled[0],
                (walls::WallKind::Pulled, Side::Sell) => &mut s.pulled[1],
                (walls::WallKind::Filled, Side::Buy) => &mut s.filled[0],
                (walls::WallKind::Filled, Side::Sell) => &mut s.filled[1],
                (walls::WallKind::Absorbed, Side::Buy) => &mut s.absorbed[0],
                (walls::WallKind::Absorbed, Side::Sell) => &mut s.absorbed[1],
            };
            *k += 1;
        }
        Some(s)
    }

    pub fn imbalance(&self, t0: Nanos, t1: Nanos, n: usize) -> Option<f64> {
        let (mut sum, mut cnt) = (0.0, 0);
        for c in self.col_range(t0, t1) {
            let mut b: Vec<&Level> = c.levels.iter().filter(|l| l.side == Side::Buy && l.end > 0).collect();
            let mut a: Vec<&Level> = c.levels.iter().filter(|l| l.side == Side::Sell && l.end > 0).collect();
            b.sort_by_key(|l| -l.px);
            a.sort_by_key(|l| l.px);
            let bd: f64 = b.iter().take(n).map(|l| l.end as f64).sum();
            let ad: f64 = a.iter().take(n).map(|l| l.end as f64).sum();
            if bd + ad > 0.0 {
                sum += (bd - ad) / (bd + ad);
                cnt += 1;
            }
        }
        (cnt > 0).then(|| sum / cnt as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(ts: i64, side: Side, px: i64, qty: u32) -> MdEvent {
        MdEvent::Depth(DepthUpdate { sym: "ES".into(), ts: ts * 1_000_000, side, px, qty })
    }

    #[test]
    fn columns_keep_flashes_and_end_state() {
        let mut h = HeatmapStore::new(100, 1000, WallParams::default());
        h.on_event(&d(0, Side::Buy, 100, 10));
        h.on_event(&d(10, Side::Buy, 100, 50));
        h.on_event(&d(60, Side::Buy, 100, 5));
        h.on_event(&d(250, Side::Buy, 101, 7));
        let c0 = &h.cols[0];
        assert_eq!(c0.levels, vec![Level { px: 100, side: Side::Buy, end: 5, max: 50 }]);
        let c1 = &h.cols[1];
        assert_eq!(c1.levels, vec![Level { px: 100, side: Side::Buy, end: 5, max: 5 }]);
    }

    #[test]
    fn removed_level_leaves_a_zero_end() {
        let mut h = HeatmapStore::new(100, 1000, WallParams::default());
        h.on_event(&d(0, Side::Sell, 105, 9));
        h.on_event(&d(150, Side::Sell, 105, 0));
        h.on_event(&d(350, Side::Sell, 106, 1));
        assert_eq!(h.cols[0].levels[0].end, 9);
        assert_eq!(h.cols[1].levels[0], Level { px: 105, side: Side::Sell, end: 0, max: 9 });
        assert!(h.cols[2].levels.iter().all(|l| l.px != 105));
    }

    #[test]
    fn ring_buffer_caps_columns() {
        let mut h = HeatmapStore::new(100, 5, WallParams::default());
        h.on_event(&d(0, Side::Buy, 100, 1));
        h.on_event(&d(2000, Side::Buy, 100, 2));
        assert_eq!(h.cols.len(), 5);
    }

    #[test]
    fn imbalance_math() {
        let mut h = HeatmapStore::new(100, 1000, WallParams::default());
        h.on_event(&d(0, Side::Buy, 100, 30));
        h.on_event(&d(0, Side::Sell, 101, 10));
        h.on_event(&d(150, Side::Buy, 99, 1));
        assert_eq!(h.imbalance(0, 100_000_000, 5), Some(0.5));
        assert_eq!(h.imbalance(0, 100_000_000, 0), None);
    }

    #[test]
    fn wall_scenario_appear_absorb_pull() {
        use walls::WallKind::*;
        let mut h = HeatmapStore::new(100, 10_000, WallParams::default());
        for i in 0..20 {
            h.on_event(&d(0, Side::Buy, 1000 - i, 10 + (i as u32 * 7) % 11));
            h.on_event(&d(0, Side::Sell, 1001 + i, 10 + (i as u32 * 5) % 11));
        }
        let tr = |ts: i64, px, qty| MdEvent::Trade(Trade { sym: "ES".into(), ts: ts * 1_000_000, px, qty, aggressor: Side::Sell });
        h.on_event(&d(1000, Side::Buy, 990, 500));
        h.on_event(&tr(3000, 990, 200));
        h.on_event(&d(3000, Side::Buy, 990, 300));
        h.on_event(&tr(3100, 990, 200));
        h.on_event(&d(3100, Side::Buy, 990, 100));
        h.on_event(&d(6000, Side::Buy, 990, 0));
        h.on_event(&d(8000, Side::Sell, 1030, 1));
        let kinds: Vec<_> = h.events().iter().map(|e| (e.kind, e.side, e.px)).collect();
        assert_eq!(kinds, vec![(Appeared, Side::Buy, 990), (Absorbed, Side::Buy, 990), (Pulled, Side::Buy, 990)]);
        let e = &h.events()[0];
        assert_eq!(e.qty, 500);
        let c = h.cols.iter().find(|c| c.ts == 2_000 * 1_000_000).unwrap();
        assert_eq!(c.top_bid_wall.map(|w| (w.px, w.qty)), Some((990, 500)));
    }
}

pub struct StoreSource<'a> {
    pub store: &'a HeatmapStore,
    pub tick_size: f64,
}

impl crate::study_host::HostData for StoreSource<'_> {
    fn heat_bar(&self, t0: i64, t1: i64, levels: usize) -> Option<af_sdk_sys::AfHeatBar> {
        let s = self.store.summary(t0, t1, levels)?;
        let ts = self.tick_size;
        let w = |w: Option<walls::WallInfo>| w.map(|w| (w.px as f64 * ts, w.qty as f64, w.age_ms as f64)).unwrap_or((0.0, 0.0, 0.0));
        let (b, a) = (w(s.bid_wall), w(s.ask_wall));
        Some(af_sdk_sys::AfHeatBar {
            bid_wall_px: b.0, bid_wall_qty: b.1, bid_wall_age_ms: b.2,
            ask_wall_px: a.0, ask_wall_qty: a.1, ask_wall_age_ms: a.2,
            imbalance: s.imbalance,
            appeared_bid: s.appeared[0], appeared_ask: s.appeared[1],
            pulled_bid: s.pulled[0], pulled_ask: s.pulled[1],
            filled_bid: s.filled[0], filled_ask: s.filled[1],
            absorbed_bid: s.absorbed[0], absorbed_ask: s.absorbed[1],
            bid_max: s.max[0] as f64, ask_max: s.max[1] as f64,
        })
    }
}
