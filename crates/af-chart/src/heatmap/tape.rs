use af_core::{MdEvent, Nanos, Side};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Change {
    pub(super) t: u32,
    pub(super) px: i32,
    pub(super) qty: u32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deal {
    pub ts: Nanos,
    pub px: i32,
    pub qty: u32,
    pub buy: bool,
}
pub use af_core::Kind;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dark {
    pub ts: Nanos,
    pub px: i32,
    pub qty: u32,
    pub buy: bool,
    pub kind: Kind,
}
#[derive(Clone)]
pub(super) struct Part {
    pub(super) t0: Nanos,
    pub(super) book: Vec<(i32, u32)>,
    pub(super) best: (i32, i32),
    pub(super) evs: Vec<Change>,
    pub(super) bbo: Vec<(u32, i32, i32)>,
}
const PART_NS: Nanos = 60_000_000_000;
pub const GAP_NS: Nanos = 5_000_000_000;
const MAX_CHANGES: usize = 8_000_000;
const MAX_DEALS: usize = 1_000_000;

#[derive(Clone, Default)]
pub struct Tape {
    pub(super) parts: VecDeque<Part>,
    pub deals: VecDeque<Deal>,
    pub dark: VecDeque<Dark>,
    pub(super) gone: (u64, u64, u64),
    front: (usize, usize, usize),
    pub made: u32,
    n: usize,
    told: bool,
    bids: BTreeMap<i32, u32>,
    asks: BTreeMap<i32, u32>,
    last: Nanos,
}

impl Tape {
    pub fn on_event(&mut self, e: &MdEvent) {
        match e {
            MdEvent::Depth(d) => self.change(d.ts, d.side == Side::Sell, d.px as i32, d.qty),
            MdEvent::Trade(t) => self.deal(Deal { ts: t.ts, px: t.px as i32, qty: t.qty, buy: t.aggressor == Side::Buy }),
            MdEvent::Hidden(h) => {
                self.dark.push_back(Dark { ts: h.ts.max(self.dark.back().map_or(h.ts, |b| b.ts)), px: h.px as i32, qty: h.qty, buy: h.side == Side::Buy, kind: h.kind });
                if self.dark.len() > MAX_DEALS / 4 { self.dark.pop_front(); self.gone.2 += 1; self.front.2 = self.front.2.saturating_sub(1); }
            }
            MdEvent::Bbo(b) if b.bid < b.ask && b.bid > 0 => {
                self.told = true;
                let ts = self.clock(b.ts);
                self.quote(ts, b.bid as i32, b.ask as i32);
            }
            _ => {}
        }
    }
    pub fn deal(&mut self, mut d: Deal) {
        d.ts = d.ts.max(self.deals.back().map_or(d.ts, |b| b.ts));
        self.deals.push_back(d);
        if self.deals.len() > MAX_DEALS {
            self.deals.pop_front();
            self.gone.1 += 1;
            self.front.1 = self.front.1.saturating_sub(1);
        }
    }
    pub fn forget(&mut self, t: Nanos) {
        while self.parts.get(1).is_some_and(|p| p.t0 <= t) {
            self.n -= self.parts.pop_front().unwrap().evs.len();
            self.gone.0 += 1;
            self.front.0 = self.front.0.saturating_sub(1);
        }
        let k = self.deals.partition_point(|d| d.ts < t);
        self.deals.drain(..k);
        self.gone.1 += k as u64;
        self.front.1 = self.front.1.saturating_sub(k);
    }
    fn clock(&mut self, ts: Nanos) -> Nanos {
        let ts = ts.max(self.last);
        self.last = ts;
        if self.parts.back().is_none_or(|p| ts - p.t0 > PART_NS) {
            let book = self.bids.iter().map(|(p, q)| (p * 2, *q)).chain(self.asks.iter().map(|(p, q)| (p * 2 + 1, *q))).collect();
            let best = self.parts.back().and_then(|p| p.bbo.last().map(|b| (b.1, b.2)).or(Some(p.best))).unwrap_or_default();
            if let Some(p) = self.parts.back_mut() { p.evs.shrink_to_fit(); p.bbo.shrink_to_fit(); }
            self.parts.push_back(Part { t0: ts, book, best, evs: vec![], bbo: vec![] });
            while self.n > MAX_CHANGES && self.parts.len() > 2 {
                self.n -= self.parts.pop_front().unwrap().evs.len();
                self.gone.0 += 1;
                self.front.0 = self.front.0.saturating_sub(1);
            }
        }
        ts
    }
    fn change(&mut self, ts: Nanos, ask: bool, px: i32, qty: u32) {
        let book = if ask { &mut self.asks } else { &mut self.bids };
        if book.get(&px).copied().unwrap_or(0) == qty { return; }
        let ts = self.clock(ts);
        let book = if ask { &mut self.asks } else { &mut self.bids };
        if qty == 0 { book.remove(&px); } else { book.insert(px, qty); }
        let p = self.parts.back_mut().unwrap();
        p.evs.push(Change { t: ((ts - p.t0) / 1000) as u32, px: px * 2 + ask as i32, qty });
        self.n += 1;
        if self.told { return; }
        if let (Some(b), Some(a)) = (self.bids.last_key_value(), self.asks.first_key_value()) {
            if b.0 < a.0 { let (b, a) = (*b.0, *a.0); self.quote(ts, b, a); }
        }
    }
    fn quote(&mut self, ts: Nanos, bid: i32, ask: i32) {
        let p = self.parts.back_mut().unwrap();
        if p.bbo.last().map_or(p.best, |b| (b.1, b.2)) != (bid, ask) { p.bbo.push((((ts - p.t0) / 1000) as u32, bid, ask)); }
    }
    pub fn clear_book(&mut self, ts: Nanos) {
        for (ask, px) in self.bids.keys().map(|p| (false, *p)).chain(self.asks.keys().map(|p| (true, *p))).collect::<Vec<_>>() { self.change(ts, ask, px, 0); }
        if !self.parts.is_empty() { let ts = self.clock(ts); self.quote(ts, 0, 0); }
    }
    pub fn first(&self) -> Option<Nanos> {
        self.parts.front().map(|p| p.t0).into_iter().chain(self.deals.front().map(|d| d.ts)).min()
    }
    pub fn end(&self) -> Nanos {
        self.last.max(self.deals.back().map_or(0, |d| d.ts))
    }
    pub fn len(&self) -> usize {
        self.n
    }
    pub fn is_full(&self) -> bool {
        self.n > MAX_CHANGES / 10 * 9
    }
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.deals.is_empty()
    }
    pub fn prepend(&mut self, mut old: Tape) {
        self.n -= self.parts.drain(..self.front.0).map(|p| p.evs.len()).sum::<usize>();
        self.deals.drain(..self.front.1);
        self.dark.drain(..self.front.2);
        let own = !self.parts.is_empty();
        if let Some(t) = self.parts.front().map(|p| p.t0) {
            if t - old.last > GAP_NS { old.clear_book(old.last); }
            while old.parts.back().is_some_and(|p| p.t0 >= t) { old.parts.pop_back(); }
            if let Some(p) = old.parts.back_mut() {
                let end = ((t - p.t0) / 1000) as u32;
                p.evs.retain(|e| e.t < end);
                p.bbo.retain(|e| e.0 < end);
            }
        }
        if let Some(t) = self.deals.front().map(|d| d.ts) { while old.deals.back().is_some_and(|d| d.ts >= t) { old.deals.pop_back(); } }
        if let Some(t) = self.dark.front().map(|d| d.ts).or(self.parts.front().map(|p| p.t0)) { while old.dark.back().is_some_and(|d| d.ts >= t) { old.dark.pop_back(); } }
        self.front = (old.parts.len(), old.deals.len(), old.dark.len());
        self.n += old.parts.iter().map(|p| p.evs.len()).sum::<usize>();
        for p in old.parts.into_iter().rev() { self.parts.push_front(p); }
        for d in old.deals.into_iter().rev() { self.deals.push_front(d); }
        for d in old.dark.into_iter().rev() { self.dark.push_front(d); }
        self.made += 1;
        if !own { self.last = old.last.max(self.last); }
    }
    pub fn book_at(&self, ts: Nanos) -> [BTreeMap<i32, u32>; 2] {
        let mut b = [BTreeMap::new(), BTreeMap::new()];
        let Some(p) = self.parts.partition_point(|p| p.t0 <= ts).checked_sub(1).and_then(|k| self.parts.get(k)) else { return b };
        let end = ((ts - p.t0) / 1000).min(u32::MAX as i64) as u32;
        for (k, q) in p.book.iter().copied().chain(p.evs.iter().take_while(|e| e.t <= end).map(|e| (e.px, e.qty))) { let m = &mut b[(k & 1) as usize]; if q == 0 { m.remove(&(k >> 1)); } else { m.insert(k >> 1, q); } }
        b
    }
    pub fn price_at(&self, ts: Nanos) -> Option<i32> {
        self.deals.get(self.deals.partition_point(|d| d.ts < ts).checked_sub(1)?).map(|d| d.px)
    }
    pub fn profile(&self, t0: Nanos, t1: Nanos, group: i32) -> BTreeMap<i32, [u64; 2]> {
        let mut m = BTreeMap::<i32, [u64; 2]>::new();
        let k = self.deals.partition_point(|d| d.ts < t0);
        for d in self.deals.iter().skip(k).take_while(|d| d.ts < t1) { m.entry(d.px.div_euclid(group)).or_default()[d.buy as usize] += d.qty as u64; }
        m
    }
}

pub struct Grid {
    pub dt: Nanos,
    pub cols: usize,
    pub p0: i32,
    pub group: i32,
    pub rows: usize,
    pub cells: Vec<f32>,
    pub best: Vec<(i32, i32)>,
    pub from: i64,
    pub col: i64,
    lv: Vec<u32>,
    sum: Vec<u32>,
    max: Vec<u32>,
    bb: (i32, i32),
    at: Option<(u64, usize, usize)>,
    made: u32,
}

impl Grid {
    pub fn new(dt: Nanos, from: Nanos, cols: usize, p0: i32, group: i32, rows: usize) -> Grid {
        let (dt, group) = (dt.max(1000), group.max(1));
        let c = from.div_euclid(dt);
        Grid { dt, cols, p0, group, rows, cells: vec![0.0; cols * rows], best: vec![(0, 0); cols], from: c, col: c, lv: vec![0; rows * group as usize * 2], sum: vec![0; rows], max: vec![0; rows], bb: (0, 0), at: None, made: 0 }
    }
    pub fn has(&self, c: i64) -> bool {
        c >= self.from && c <= self.col && c > self.col - self.cols as i64
    }
    pub fn stale(&self, t: &Tape) -> bool {
        self.at.is_some() && self.made != t.made
    }
    fn index(&self, c: i64) -> usize {
        c.rem_euclid(self.cols as i64) as usize
    }
    pub fn column(&self, c: i64) -> &[f32] {
        let k = self.index(c) * self.rows;
        &self.cells[k..k + self.rows]
    }
    pub fn best_at(&self, c: i64) -> (i32, i32) {
        self.best[self.index(c)]
    }
    fn write(&mut self) {
        let i = self.index(self.col);
        for (c, m) in self.cells[i * self.rows..(i + 1) * self.rows].iter_mut().zip(&self.max) { *c = *m as f32; }
        self.best[i] = self.bb;
    }
    fn close(&mut self) {
        self.write();
        self.col += 1;
        self.max.copy_from_slice(&self.sum);
    }
    fn go(&mut self, c: i64) {
        if c - self.col > self.cols as i64 { self.close(); self.col = c - self.cols as i64; }
        while self.col < c { self.close(); }
    }
    fn set(&mut self, px: i32, qty: u32) {
        let i = px as i64 - self.p0 as i64 * 2;
        if i < 0 || i >= self.lv.len() as i64 { return; }
        let r = i as usize / 2 / self.group as usize;
        let old = std::mem::replace(&mut self.lv[i as usize], qty);
        self.sum[r] = (self.sum[r] - old).saturating_add(qty);
        self.max[r] = self.max[r].max(self.sum[r]);
    }
    fn load(&mut self, p: &Part) {
        self.lv.fill(0);
        self.sum.fill(0);
        for (px, q) in &p.book { self.set(*px, *q); }
        self.bb = p.best;
    }
    pub fn run(&mut self, t: &Tape, until: Nanos) -> Option<(i64, i64)> {
        let end = until.div_euclid(self.dt);
        if end < self.col { return None; }
        let first = self.col;
        let mut at = match self.at {
            Some(a) if a.0 >= t.gone.0 => a,
            _ => {
                let start = self.col * self.dt;
                let k = t.parts.partition_point(|p| p.t0 <= start).saturating_sub(1);
                self.made = t.made;
                if let Some(p) = t.parts.get(k) {
                    self.load(p);
                    if p.t0 > start { self.lv.fill(0); self.sum.fill(0); self.bb = (0, 0); }
                }
                self.max.copy_from_slice(&self.sum);
                (t.gone.0 + k as u64, 0, 0)
            }
        };
        while let Some(p) = t.parts.get((at.0 - t.gone.0) as usize) {
            if p.t0 > until { break; }
            if at.1 == 0 && at.2 == 0 { let c = p.t0.div_euclid(self.dt); if c >= self.col { self.go(c); } self.load(p); }
            let mut early = false;
            while at.1 < p.evs.len() || at.2 < p.bbo.len() {
                let (a, b) = (p.evs.get(at.1).map_or(u32::MAX, |e| e.t), p.bbo.get(at.2).map_or(u32::MAX, |e| e.0));
                let ts = p.t0 + a.min(b) as i64 * 1000;
                if ts > until { early = true; break; }
                let c = ts.div_euclid(self.dt);
                if c > self.col { self.go(c); }
                if a <= b { let e = p.evs[at.1]; self.set(e.px, e.qty); at.1 += 1; } else { let e = p.bbo[at.2]; self.bb = (e.1, e.2); at.2 += 1; }
                if c < self.col { self.max.copy_from_slice(&self.sum); }
            }
            if early || at.0 - t.gone.0 + 1 >= t.parts.len() as u64 { break; }
            at = (at.0 + 1, 0, 0);
        }
        self.at = Some(at);
        self.go(end);
        self.write();
        Some((first.max(end - self.cols as i64 + 1), end))
    }
    pub fn spread(&self, c0: i64, c1: i64, r0: usize, r1: usize, low: f32, high: f32) -> Option<(f32, f32)> {
        let (c0, c1, r1) = (c0.max(self.from).max(self.col - self.cols as i64 + 1), c1.min(self.col), r1.min(self.rows));
        if c0 > c1 || r0 >= r1 { return None; }
        let step = ((c1 - c0) as usize * (r1 - r0) / 30_000).max(1);
        let mut v: Vec<f32> = (c0..=c1).step_by(step).flat_map(|c| self.column(c)[r0..r1].iter().copied()).filter(|x| *x > 0.0).collect();
        if v.is_empty() { return None; }
        let mut at = |p: f32| { let k = ((v.len() - 1) as f32 * p / 100.0) as usize; *v.select_nth_unstable_by(k, f32::total_cmp).1 };
        Some((at(low), at(high)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clump {
    pub n: i64,
    pub vol: [u64; 2],
    pub pv: f64,
}
pub struct Clumps {
    pub dt: Nanos,
    pub v: VecDeque<Clump>,
    pub from: Nanos,
    at: u64,
    made: u32,
}
impl Clumps {
    pub fn new(dt: Nanos, from: Nanos, t: &Tape) -> Clumps {
        let from = from.div_euclid(dt) * dt;
        Clumps { dt, v: VecDeque::new(), from, at: t.gone.1 + t.deals.partition_point(|d| d.ts < from) as u64, made: t.made }
    }
    pub fn stale(&self, t: &Tape) -> bool {
        self.made != t.made
    }
    pub fn run(&mut self, t: &Tape) {
        self.at = self.at.max(t.gone.1);
        for d in t.deals.iter().skip((self.at - t.gone.1) as usize) {
            let n = d.ts.div_euclid(self.dt);
            if self.v.back().is_none_or(|c| c.n != n) { self.v.push_back(Clump { n, vol: [0; 2], pv: 0.0 }); }
            let c = self.v.back_mut().unwrap();
            c.vol[d.buy as usize] += d.qty as u64;
            c.pv += d.px as f64 * d.qty as f64;
        }
        self.at = t.gone.1 + t.deals.len() as u64;
    }
}

pub struct Quotes {
    pub dt: Nanos,
    pub from: Nanos,
    pub v: VecDeque<(i64, i32, i32)>,
    at: (u64, usize),
    made: u32,
}
impl Quotes {
    pub fn new(dt: Nanos, from: Nanos, t: &Tape) -> Quotes {
        Quotes { dt, from, v: VecDeque::new(), at: (t.gone.0 + t.parts.partition_point(|p| p.t0 <= from).saturating_sub(1) as u64, 0), made: t.made }
    }
    pub fn stale(&self, t: &Tape) -> bool {
        self.made != t.made
    }
    pub fn run(&mut self, t: &Tape) {
        if self.at.0 < t.gone.0 { self.at = (t.gone.0, 0); }
        while let Some(p) = t.parts.get((self.at.0 - t.gone.0) as usize) {
            if self.v.is_empty() && self.at.1 == 0 && p.best != (0, 0) { self.v.push_back((p.t0.div_euclid(self.dt), p.best.0, p.best.1)); }
            for (us, bid, ask) in &p.bbo[self.at.1.min(p.bbo.len())..] {
                let n = (p.t0 + *us as i64 * 1000).div_euclid(self.dt);
                match self.v.back_mut().filter(|b| b.0 == n) { Some(b) => *b = (n, *bid, *ask), None => self.v.push_back((n, *bid, *ask)) }
            }
            self.at.1 = p.bbo.len();
            if self.at.0 - t.gone.0 + 1 >= t.parts.len() as u64 { break; }
            self.at = (self.at.0 + 1, 0);
        }
    }
}

pub struct Profile {
    pub group: i32,
    pub rows: BTreeMap<i32, [u64; 2]>,
    at: (u64, u64),
    made: u32,
}
impl Profile {
    pub fn new(group: i32) -> Profile {
        Profile { group: group.max(1), rows: BTreeMap::new(), at: (0, 0), made: u32::MAX }
    }
    fn count(&mut self, t: &Tape, a: u64, b: u64, add: bool) {
        for d in t.deals.range((a.max(t.gone.1) - t.gone.1) as usize..(b.max(t.gone.1) - t.gone.1) as usize) {
            let g = d.px.div_euclid(self.group);
            let r = self.rows.entry(g).or_default();
            let q = &mut r[d.buy as usize];
            *q = if add { *q + d.qty as u64 } else { q.saturating_sub(d.qty as u64) };
            if *r == [0, 0] { self.rows.remove(&g); }
        }
    }
    pub fn run(&mut self, t: &Tape, t0: Nanos, t1: Nanos) {
        let at = |x: Nanos| t.gone.1 + t.deals.partition_point(|d| d.ts < x) as u64;
        let (a, b) = (at(t0), at(t1).max(at(t0)));
        let (a0, b0) = self.at;
        if self.made != t.made || a >= b0 || b <= a0 || a > a0 && a0 < t.gone.1 || (a.abs_diff(a0) + b.abs_diff(b0)) > b - a {
            self.rows.clear();
            self.count(t, a, b, true);
        } else {
            if a > a0 { self.count(t, a0, a, false); } else { self.count(t, a, a0, true); }
            if b > b0 { self.count(t, b0, b, true); } else { self.count(t, b, b0, false); }
        }
        (self.at, self.made) = ((a, b), t.made);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cut {
    Time(Nanos),
    Volume(u64),
    Range(i32),
    Renko(i32),
    Delta(u64),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Candle {
    pub t0: Nanos,
    pub t1: Nanos,
    pub o: i32,
    pub h: i32,
    pub l: i32,
    pub c: i32,
    pub vol: [u64; 2],
    pub lv: BTreeMap<i32, [u32; 2]>,
}
pub struct Candles {
    pub cut: Cut,
    pub from: Nanos,
    pub v: VecDeque<Candle>,
    at: u64,
    made: u32,
}
impl Candles {
    pub fn new(cut: Cut, from: Nanos, t: &Tape) -> Candles {
        let from = if let Cut::Time(d) = cut { from.div_euclid(d.max(1)) * d.max(1) } else { from };
        Candles { cut, from, v: VecDeque::new(), at: t.gone.1 + t.deals.partition_point(|d| d.ts < from) as u64, made: t.made }
    }
    pub fn stale(&self, t: &Tape) -> bool {
        self.made != t.made
    }
    pub fn run(&mut self, t: &Tape) {
        self.at = self.at.max(t.gone.1);
        for d in t.deals.range((self.at - t.gone.1) as usize..) {
            let full = match (self.v.back(), self.cut) {
                (None, _) => true,
                (Some(b), Cut::Time(n)) => d.ts.div_euclid(n.max(1)) != b.t0.div_euclid(n.max(1)),
                (Some(b), Cut::Volume(n)) => b.vol[0] + b.vol[1] >= n.max(1),
                (Some(b), Cut::Range(n)) => b.h.max(d.px) - b.l.min(d.px) > n.max(1),
                (Some(b), Cut::Delta(n)) => b.vol[0].abs_diff(b.vol[1]) >= n.max(1),
                (Some(b), Cut::Renko(n)) => {
                    let n = n.max(1);
                    let up = self.v.iter().rev().nth(1).map_or(0, |p| (p.c - p.o).signum());
                    let (x, y) = (b.o + if up < 0 { 2 * n } else { n }, b.o - if up > 0 { 2 * n } else { n });
                    if d.px >= x || d.px <= y {
                        let dir = if d.px >= x { 1 } else { -1 };
                        let b = self.v.back_mut().unwrap();
                        if up == -dir { b.o += dir * n; }
                        b.c = b.o + dir * n;
                        (b.h, b.l, b.t1) = (b.o.max(b.c), b.o.min(b.c), d.ts);
                        while (d.px - self.v.back().unwrap().c) * dir >= n { let o = self.v.back().unwrap().c; self.v.push_back(Candle { t0: d.ts, t1: d.ts, o, h: o.max(o + dir * n), l: o.min(o + dir * n), c: o + dir * n, vol: [0; 2], lv: BTreeMap::new() }); }
                        true
                    } else { false }
                }
            };
            if full {
                let o = match self.cut { Cut::Renko(_) => self.v.back().map_or(d.px, |b| b.c), _ => d.px };
                let t0 = if let Cut::Time(n) = self.cut { d.ts.div_euclid(n.max(1)) * n.max(1) } else { d.ts };
                self.v.push_back(Candle { t0, t1: d.ts, o, h: o, l: o, c: o, vol: [0; 2], lv: BTreeMap::new() });
            }
            let b = self.v.back_mut().unwrap();
            (b.h, b.l, b.c, b.t1) = (b.h.max(d.px), b.l.min(d.px), d.px, if let Cut::Time(n) = self.cut { b.t0 + n } else { d.ts });
            b.vol[d.buy as usize] += d.qty as u64;
            let q = &mut b.lv.entry(d.px).or_default()[d.buy as usize];
            *q = q.saturating_add(d.qty);
        }
        self.at = t.gone.1 + t.deals.len() as u64;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    pub ts: Nanos,
    pub px: f64,
    pub vol: u64,
    pub buy: bool,
    n: i64,
    last: Nanos,
}
pub struct Balls {
    pub dt: Nanos,
    pub reach: i64,
    pub from: Nanos,
    pub v: VecDeque<Ball>,
    pub line: VecDeque<(Nanos, i32)>,
    at: u64,
    made: u32,
}
impl Balls {
    pub fn new(dt: Nanos, reach: i64, from: Nanos, t: &Tape) -> Balls {
        let from = from.div_euclid(dt) * dt;
        Balls { dt, reach, from, v: VecDeque::new(), line: VecDeque::new(), at: t.gone.1 + t.deals.partition_point(|d| d.ts < from) as u64, made: t.made }
    }
    pub fn stale(&self, t: &Tape) -> bool {
        self.made != t.made
    }
    pub fn run(&mut self, t: &Tape) {
        self.at = self.at.max(t.gone.1);
        for d in t.deals.iter().skip((self.at - t.gone.1) as usize) {
            let n = d.ts.div_euclid(self.dt);
            match self.line.back_mut().filter(|l| l.0.div_euclid(self.dt) == n) { Some(l) => *l = (d.ts, d.px), None => self.line.push_back((d.ts, d.px)) }
            let same = self.v.iter_mut().rev().take_while(|b| b.n == n).take(64).find(|b| b.buy == d.buy && (b.last == d.ts || (b.px - d.px as f64).abs() <= self.reach as f64));
            match same {
                Some(b) => {
                    let vol = b.vol + d.qty as u64;
                    b.px += (d.px as f64 - b.px) * d.qty as f64 / vol.max(1) as f64;
                    (b.vol, b.last) = (vol, d.ts);
                }
                None => self.v.push_back(Ball { ts: d.ts, px: d.px as f64, vol: d.qty as u64, buy: d.buy, n, last: d.ts }),
            }
        }
        self.at = t.gone.1 + t.deals.len() as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_core::{DepthUpdate, Trade};
    const MS: Nanos = 1_000_000;

    fn d(ms: i64, ask: bool, px: i64, qty: u32) -> MdEvent {
        MdEvent::Depth(DepthUpdate { sym: "ES".into(), ts: ms * MS, side: if ask { Side::Sell } else { Side::Buy }, px, qty })
    }
    fn tr(ms: i64, px: i64, qty: u32, buy: bool) -> MdEvent {
        MdEvent::Trade(Trade { sym: "ES".into(), ts: ms * MS, px, qty, aggressor: if buy { Side::Buy } else { Side::Sell } })
    }
    fn tape(v: &[MdEvent]) -> Tape {
        let mut t = Tape::default();
        for e in v { t.on_event(e); }
        t
    }

    #[test]
    fn columns_keep_short_flashes_and_repeat_a_quiet_book() {
        let t = tape(&[d(0, false, 100, 10), d(10, false, 100, 50), d(60, false, 100, 5), d(70, true, 101, 7), d(320, true, 101, 0)]);
        let mut g = Grid::new(100 * MS, 0, 16, 90, 1, 20);
        assert_eq!(g.run(&t, 450 * MS), Some((0, 4)));
        let at = |c: i64, px: usize| g.column(c)[px - 90];
        assert_eq!((0..5).map(|c| at(c, 100)).collect::<Vec<_>>(), [50.0, 5.0, 5.0, 5.0, 5.0]);
        assert_eq!((0..5).map(|c| at(c, 101)).collect::<Vec<_>>(), [7.0, 7.0, 7.0, 7.0, 0.0]);
        assert_eq!(g.best_at(2), (100, 101));
    }

    #[test]
    fn every_order_is_a_ball_until_they_would_overlap() {
        let mut t = tape(&[tr(1, 100, 5, true), tr(1, 101, 5, true), tr(1, 100, 2, false), tr(3, 100, 1, true), tr(9, 107, 4, true)]);
        let look = |dt: i64, reach: i64, t: &Tape| { let mut b = Balls::new(dt * MS, reach, 0, t); b.run(t); (b.v.iter().map(|b| (b.px, b.vol, b.buy)).collect::<Vec<_>>(), b.line.iter().map(|l| (l.0 / MS, l.1)).collect::<Vec<_>>()) };
        assert_eq!(look(1, 0, &t), (vec![(100.5, 10, true), (100.0, 2, false), (100.0, 1, true), (107.0, 4, true)], vec![(1, 100), (3, 100), (9, 107)]));
        assert_eq!(look(10, 2, &t), (vec![((1005.0 + 100.0) / 11.0, 11, true), (100.0, 2, false), (107.0, 4, true)], vec![(9, 107)]));
        let mut b = Balls::new(10 * MS, 2, 0, &t);
        b.run(&t);
        t.on_event(&tr(9, 108, 6, true));
        b.run(&t);
        assert_eq!((b.v.len(), b.v[2].vol, b.v[2].px, b.line.back()), (3, 10, 107.6, Some(&(9 * MS, 108))));
    }

    #[test]
    fn piece_by_piece_gives_the_same_table_as_all_at_once() {
        let mut z = 7u64;
        let mut r = |n: u64| { z = z.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (z >> 33) % n };
        let evs: Vec<MdEvent> = (0..40_000).map(|i| { let ask = r(2) == 1; d(i * 5, ask, if ask { 1000 + r(30) as i64 } else { 999 - r(30) as i64 }, r(90) as u32) }).collect();
        let whole = tape(&evs);
        assert!(whole.parts.len() > 3);
        let end = 200_000 * MS;
        let mut a = Grid::new(16 * MS, 150_000 * MS, 4096, 960, 2, 40);
        a.run(&whole, end);
        let (mut t, mut b) = (Tape::default(), Grid::new(16 * MS, 150_000 * MS, 4096, 960, 2, 40));
        for (i, e) in evs.iter().enumerate() { t.on_event(e); if i % 97 == 0 { b.run(&t, i as i64 * 5 * MS); } }
        b.run(&t, end);
        assert_eq!((a.col, a.cells == b.cells, a.best == b.best), (b.col, true, true));
        let mut c = Grid::new(16 * MS, 0, 4096, 960, 2, 40);
        c.run(&whole, end);
        assert!((a.col - 3000..=a.col).all(|n| a.column(n) == c.column(n)));
        assert!(!c.has(100) && c.has(c.col - 4095));
    }

    #[test]
    fn older_data_goes_in_front_and_can_be_replaced() {
        let live = [d(5000, false, 100, 9), tr(5100, 100, 1, false), d(5200, false, 100, 8)];
        let mut late = tape(&[d(60_000, false, 100, 9)]);
        late.prepend(tape(&[d(1000, false, 100, 3)]));
        let mut g = Grid::new(1000 * MS, 0, 64, 100, 1, 1);
        g.run(&late, 60_500 * MS);
        assert_eq!([g.column(1)[0], g.column(2)[0], g.column(60)[0]], [3.0, 0.0, 9.0]);
        let mut t = tape(&live);
        for _ in 0..2 {
            t.prepend(tape(&[d(1000, false, 100, 3), tr(1500, 101, 2, true), d(5100, false, 100, 77), tr(5100, 100, 1, false)]));
            assert_eq!((t.deals.len(), t.len(), t.first()), (2, 3, Some(1000 * MS)));
        }
        let mut g = Grid::new(1000 * MS, 0, 16, 100, 1, 1);
        g.run(&t, 5900 * MS);
        assert_eq!((0..6).map(|c| g.column(c)[0]).collect::<Vec<_>>(), [0.0, 3.0, 3.0, 3.0, 3.0, 9.0]);
        assert!(!g.stale(&t));
        t.prepend(Tape::default());
        assert!(g.stale(&t));
    }

    #[test]
    fn a_tape_that_is_still_reading_the_past_takes_older_data_and_goes_on() {
        let mut t = tape(&[d(2000, false, 100, 4)]);
        t.prepend(tape(&[d(1000, false, 100, 9), d(30_000, false, 100, 7)]));
        t.on_event(&d(4000, false, 100, 6));
        let mut g = Grid::new(1000 * MS, 0, 64, 100, 1, 1);
        g.run(&t, 6000 * MS);
        assert_eq!([g.column(1)[0], g.column(3)[0], g.column(5)[0]], [9.0, 4.0, 6.0]);
    }

    #[test]
    fn a_lost_connection_leaves_an_empty_stretch() {
        let mut t = tape(&[d(0, false, 100, 9), d(0, true, 102, 4)]);
        t.clear_book(2000 * MS);
        t.on_event(&d(70_000, false, 100, 6));
        let mut g = Grid::new(1000 * MS, 0, 100, 100, 1, 3);
        g.run(&t, 71_000 * MS);
        assert_eq!([g.column(1)[0], g.column(3)[0], g.column(69)[0], g.column(70)[0]], [9.0, 0.0, 0.0, 6.0]);
        assert_eq!([g.best_at(1), g.best_at(3)], [(100, 102), (0, 0)]);
        t.deal(Deal { ts: 1000 * MS, px: 100, qty: 1, buy: true });
        t.deal(Deal { ts: 70_500 * MS, px: 100, qty: 2, buy: true });
        t.forget(70_200 * MS);
        assert_eq!((t.parts.len(), t.gone, t.deals.len()), (1, (1, 1, 0), 1));
        let mut g = Grid::new(1000 * MS, 70, 100, 100, 1, 3);
        g.run(&t, 71_000 * MS);
        assert_eq!(g.column(70)[0], 6.0);
    }

    #[test]
    fn the_book_of_a_moment_and_its_best_prices() {
        let mut t = tape(&[d(0, false, 100, 9), d(0, true, 102, 4), d(1000, false, 101, 5), d(2000, false, 100, 0), tr(2500, 101, 1, false), d(65_000, false, 101, 0), d(65_000, false, 99, 7)]);
        let at = |t: &Tape, ms: i64| { let b = t.book_at(ms * MS); (b[0].clone().into_iter().collect::<Vec<_>>(), b[1].clone().into_iter().collect::<Vec<_>>()) };
        assert_eq!(at(&t, 999), (vec![(100, 9)], vec![(102, 4)]));
        assert_eq!(at(&t, 2000), (vec![(101, 5)], vec![(102, 4)]));
        assert_eq!(at(&t, 70_000), (vec![(99, 7)], vec![(102, 4)]));
        assert_eq!((t.price_at(2500 * MS), t.price_at(2501 * MS)), (None, Some(101)));
        let mut q = Quotes::new(1000 * MS, 0, &t);
        q.run(&t);
        assert_eq!(q.v, [(0, 100, 102), (1, 101, 102), (65, 99, 102)]);
        t.on_event(&d(66_500, false, 100, 3));
        q.run(&t);
        assert_eq!(q.v.back(), Some(&(66, 100, 102)));
    }

    #[test]
    fn a_profile_that_moves_on_equals_a_new_one() {
        let mut z = 5u64;
        let mut r = |n: u64| { z = z.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (z >> 33) % n };
        let v: Vec<MdEvent> = (0..3000).map(|k| tr(k * 10, 100 + r(40) as i64, 1 + r(9) as u32, r(2) == 0)).collect();
        let t = tape(&v);
        let mut p = Profile::new(3);
        for (a, b) in [(0, 5000), (400, 5600), (300, 5700), (900, 5200), (20_000, 21_000), (19_000, 20_500), (0, 30_000)] {
            p.run(&t, a * MS, b * MS);
            assert_eq!(p.rows, t.profile(a * MS, b * MS, 3), "{a} to {b}");
        }
    }

    #[test]
    fn bars_end_by_time_volume_range_delta_or_brick() {
        let t = tape(&[tr(0, 100, 2, true), tr(400, 103, 3, false), tr(900, 101, 1, true), tr(1100, 104, 6, true), tr(1200, 99, 1, false), tr(2500, 98, 1, false), tr(2600, 94, 2, false), tr(2700, 95, 2, true)]);
        let look = |cut: Cut| { let mut c = Candles::new(cut, 0, &t); c.run(&t); c.v.iter().map(|b| (b.t0 / MS, b.o, b.h, b.l, b.c, b.vol)).collect::<Vec<_>>() };
        assert_eq!(look(Cut::Time(1000 * MS)), [(0, 100, 103, 100, 101, [3, 3]), (1000, 104, 104, 99, 99, [1, 6]), (2000, 98, 98, 94, 95, [3, 2])]);
        assert_eq!(look(Cut::Volume(5)).iter().map(|b| b.5).collect::<Vec<_>>(), [[3, 2], [0, 7], [4, 2]]);
        assert_eq!(look(Cut::Range(3)).iter().map(|b| (b.2, b.3)).collect::<Vec<_>>(), [(103, 100), (104, 104), (99, 98), (95, 94)]);
        assert_eq!(look(Cut::Delta(4)).iter().map(|b| b.5).collect::<Vec<_>>(), [[3, 9], [4, 0], [0, 2]]);
        assert_eq!(look(Cut::Renko(2)).iter().map(|b| (b.1, b.4)).collect::<Vec<_>>(), [(100, 102), (102, 104), (102, 100), (100, 98), (98, 96), (96, 94), (94, 95)]);
    }

    #[test]
    fn trades_join_by_time() {
        let t = tape(&[tr(10, 100, 5, true), tr(90, 102, 5, false), tr(250, 101, 1, true)]);
        let mut c = Clumps::new(100 * MS, 0, &t);
        c.run(&t);
        c.run(&t);
        assert_eq!(c.v, [Clump { n: 0, vol: [5, 5], pv: 1010.0 }, Clump { n: 2, vol: [0, 1], pv: 101.0 }]);
        assert_eq!(t.profile(0, 200 * MS, 1).into_iter().collect::<Vec<_>>(), [(100, [0, 5]), (102, [5, 0])]);
    }

    #[test]
    fn spread_ignores_empty_cells() {
        let t = tape(&(0..10).map(|k| d(0, false, 100 + k, 10 * (k as u32 + 1))).collect::<Vec<_>>());
        let mut g = Grid::new(100 * MS, 0, 8, 50, 1, 100);
        g.run(&t, 500 * MS);
        assert_eq!(g.spread(0, 5, 0, 100, 0.0, 100.0), Some((10.0, 100.0)));
    }
}
