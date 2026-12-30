use super::tape::{Dark, Deal, Tape};
use af_core::Nanos;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

pub const SLOT: Nanos = 250_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub step: i32,
    pub near: i32,
    pub bounce: i32,
    pub band: i32,
    pub small: u32,
    pub large: u32,
    pub mark: u32,
    pub stay: Option<(Nanos, i32)>,
}
impl Default for Setup {
    fn default() -> Self {
        Setup { step: 1, near: 20, bounce: 4, band: 1, small: 3, large: 20, mark: 100, stay: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub ts: Nanos,
    pub buy: bool,
    pub vol: u32,
    pub first: i32,
    pub last: i32,
    pub levels: u32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub from: Nanos,
    pub ts: Nanos,
    pub seen: Nanos,
    pub px: i32,
    pub bid: bool,
    pub vol: u32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub from: Nanos,
    pub ts: Nanos,
    pub buy: bool,
    pub first: i32,
    pub last: i32,
    pub vol: u32,
    pub hits: u32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub ts: Nanos,
    pub px: i32,
    pub ask: bool,
    pub added: bool,
    pub qty: u32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Slot {
    pub n: i64,
    pub open: i32,
    pub high: i32,
    pub low: i32,
    pub close: i32,
    pub vol: [u32; 2],
    pub pv: [f64; 2],
    pub size: [[u32; 2]; 3],
    pub hits: [u32; 2],
    pub sweep: [u32; 2],
    pub hold: [u32; 2],
    pub stop: [u32; 2],
    pub ice: [u32; 2],
    pub liq: [u32; 2],
    pub add: [u32; 2],
    pub pull: [u32; 2],
    pub rest: [u32; 2],
    pub msgs: u32,
}
impl Slot {
    pub fn total(&self) -> u32 {
        self.vol[0] + self.vol[1]
    }
    pub fn join(&mut self, o: &Slot) {
        if o.open != 0 {
            if self.open == 0 { (self.open, self.high, self.low) = (o.open, o.high, o.low); }
            (self.high, self.low, self.close) = (self.high.max(o.high), self.low.min(o.low), o.close);
        }
        (self.pv[0], self.pv[1]) = (self.pv[0] + o.pv[0], self.pv[1] + o.pv[1]);
        for k in 0..2 {
            for (a, b) in [(&mut self.vol, &o.vol), (&mut self.hits, &o.hits), (&mut self.sweep, &o.sweep), (&mut self.hold, &o.hold), (&mut self.stop, &o.stop), (&mut self.ice, &o.ice), (&mut self.liq, &o.liq), (&mut self.add, &o.add), (&mut self.pull, &o.pull)] { a[k] = a[k].saturating_add(b[k]); }
            for c in 0..3 { self.size[c][k] = self.size[c][k].saturating_add(o.size[c][k]); }
        }
        (self.rest, self.msgs) = (o.rest, self.msgs.saturating_add(o.msgs));
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tot {
    pub d: [i64; 4],
    pub p: [f64; 3],
}
impl Tot {
    pub fn of(q: &Slot) -> Tot {
        let d = |x: [u32; 2]| x[1] as i64 - x[0] as i64;
        Tot { d: [d(q.vol), d(q.size[0]), d(q.size[1]), d(q.size[2])], p: [q.total() as f64, q.pv[0], q.pv[1]] }
    }
    pub fn plus(&self, o: &Tot) -> Tot {
        Tot { d: std::array::from_fn(|k| self.d[k] + o.d[k]), p: std::array::from_fn(|k| self.p[k] + o.p[k]) }
    }
    pub fn minus(&self, o: &Tot) -> Tot {
        Tot { d: std::array::from_fn(|k| self.d[k] - o.d[k]), p: std::array::from_fn(|k| self.p[k] - o.p[k]) }
    }
}
pub struct Sums {
    pub size: i64,
    pub v: VecDeque<Slot>,
    seen: u64,
    base: Tot,
    cum: VecDeque<Tot>,
}
impl Sums {
    pub fn new(size: i64) -> Sums {
        Sums { size: size.max(1), v: VecDeque::new(), seen: 0, base: Tot::default(), cum: VecDeque::new() }
    }
    pub fn before(&self, k: usize) -> Tot {
        k.checked_sub(1).and_then(|k| self.cum.get(k).copied()).unwrap_or(self.base)
    }
    pub fn upto(&self, k: usize) -> Tot {
        self.cum.get(k).copied().unwrap_or(self.base)
    }
    pub fn dt(&self) -> Nanos {
        self.size * SLOT
    }
    pub fn run(&mut self, s: &Signals) {
        let mut from = self.v.back().map_or(i64::MIN, |b| b.n);
        for (_, n) in s.late.iter().rev().take_while(|l| l.0 > self.seen) { from = from.min(n.div_euclid(self.size)); }
        self.seen = s.late.back().map_or(self.seen, |l| l.0);
        while self.v.back().is_some_and(|b| b.n >= from) { self.v.pop_back(); self.cum.pop_back(); }
        if self.v.is_empty() { self.base = s.dropped; self.cum.clear(); }
        let first = from.saturating_mul(self.size);
        for q in s.slots.range(s.slots.partition_point(|q| q.n < first)..) {
            let n = q.n.div_euclid(self.size);
            match self.v.back_mut().filter(|b| b.n == n) { Some(b) => b.join(q), None => { self.v.push_back(Slot { n, ..*q }); self.cum.push_back(Tot::default()); } }
        }
        let k = self.v.partition_point(|b| b.n < from);
        for k in k.min(self.cum.len())..self.v.len() {
            let before = self.before(k);
            self.cum[k] = before.plus(&Tot::of(&self.v[k]));
        }
        let kept = s.slots.front().map_or(i64::MAX, |q| q.n);
        while self.v.len() > 1 && (self.v[0].n + 1) * self.size <= kept { self.v.pop_front(); self.base = self.cum.pop_front().unwrap_or(self.base); }
    }
    pub fn between(&self, t0: Nanos, t1: Nanos) -> std::ops::Range<usize> {
        let d = self.dt();
        let a = self.v.partition_point(|s| s.n < t0.div_euclid(d));
        a..self.v.partition_point(|s| s.n <= t1.div_euclid(d)).max(a)
    }
}

#[derive(Default)]
struct Test {
    ext: i32,
    from: Nanos,
    ts: Nanos,
    lv: Vec<(i32, u32)>,
}

pub struct Signals {
    pub set: Setup,
    pub from: Nanos,
    pub slots: VecDeque<Slot>,
    pub hits: VecDeque<Hit>,
    pub stands: VecDeque<Stand>,
    pub runs: VecDeque<Run>,
    pub moves: VecDeque<Move>,
    pub ices: VecDeque<Dark>,
    pub firm: Option<Firms>,
    pub dropped: Tot,
    late: VecDeque<(u64, i64)>,
    bids: BTreeMap<i32, u32>,
    asks: BTreeMap<i32, u32>,
    best: (i32, i32),
    now: (Nanos, [u32; 2], [u32; 2]),
    quiet: Nanos,
    taken: HashMap<i32, u32>,
    test: [Test; 2],
    hit: Option<Hit>,
    run: Option<Run>,
    at: Option<(u64, usize, usize)>,
    deal: u64,
    dark: u64,
    made: u32,
}
const KEEP: usize = 200_000;

impl Signals {
    pub fn new(set: Setup, from: Nanos, t: &Tape) -> Signals {
        Signals {
            set, from, slots: VecDeque::new(), hits: VecDeque::new(), stands: VecDeque::new(), runs: VecDeque::new(), moves: VecDeque::new(), ices: VecDeque::new(), firm: set.stay.map(|(t, n)| Firms::new(t, n, &set)), dropped: Tot::default(), late: VecDeque::new(), bids: BTreeMap::new(), asks: BTreeMap::new(), best: (0, 0), now: (0, [0; 2], [0; 2]), quiet: 0, taken: HashMap::new(),
            test: Default::default(), hit: None, run: None, at: None, deal: t.gone.1 + t.deals.partition_point(|d| d.ts < from) as u64, dark: t.gone.2 + t.dark.partition_point(|d| d.ts < from) as u64, made: t.made,
        }
    }
    pub fn stale(&self, t: &Tape) -> bool {
        self.made != t.made
    }
    pub fn tests(&self) -> [Option<Stand>; 2] {
        std::array::from_fn(|k| { let q = &self.test[k]; let l = q.lv.iter().max_by_key(|l| l.1)?; Some(Stand { from: q.from, ts: q.ts, seen: q.ts, px: l.0.abs(), bid: k == 0, vol: q.lv.iter().map(|l| l.1).sum() }) })
    }
    fn mend(&mut self, ts: Nanos, f: impl FnOnce(&mut Slot)) {
        let n = ts.div_euclid(SLOT);
        let Some(k) = self.slots.partition_point(|s| s.n <= n).checked_sub(1) else { return };
        f(&mut self.slots[k]);
        if k + 1 < self.slots.len() {
            let n = self.slots[k].n;
            self.late.push_back((self.late.back().map_or(1, |l| l.0 + 1), n));
            if self.late.len() > 4096 { self.late.pop_front(); }
        }
    }
    pub fn run(&mut self, t: &Tape, until: Nanos, budget: Duration) -> bool {
        let t0 = Instant::now();
        let mut at = match self.at {
            Some(a) if a.0 >= t.gone.0 => a,
            _ => (t.gone.0 + t.parts.partition_point(|p| p.t0 <= self.from).saturating_sub(1) as u64, 0, 0),
        };
        let mut n = 0u32;
        while let Some(p) = t.parts.get((at.0 - t.gone.0) as usize) {
            if p.t0 > until { break; }
            if at.1 == 0 && at.2 == 0 {
                self.trades(t, p.t0);
                let side = |a: i32| p.book.iter().filter(|x| x.0 & 1 == a).map(|x| (x.0 >> 1, x.1)).collect();
                (self.bids, self.asks, self.best) = (side(0), side(1), p.best);
                self.taken.clear();
                if let Some(f) = &mut self.firm { f.load(p.t0, &p.book, p.best); }
            }
            while at.1 < p.evs.len() || at.2 < p.bbo.len() {
                n += 1;
                if n % 2048 == 0 && t0.elapsed() > budget { self.at = Some(at); return false; }
                let (a, b) = (p.evs.get(at.1).map_or(u32::MAX, |e| e.t), p.bbo.get(at.2).map_or(u32::MAX, |e| e.0));
                let ts = p.t0 + a.min(b) as i64 * 1000;
                if ts > until { break; }
                self.trades(t, ts);
                if a <= b { let e = p.evs[at.1]; self.change(ts, e.px, e.qty); at.1 += 1; } else { let e = p.bbo[at.2]; self.best = (e.1, e.2); at.2 += 1; if let Some(f) = &mut self.firm { f.quote(ts, self.best); } }
            }
            if at.1 < p.evs.len() || at.2 < p.bbo.len() || at.0 - t.gone.0 + 1 >= t.parts.len() as u64 { break; }
            at = (at.0 + 1, 0, 0);
        }
        self.at = Some(at);
        self.trades(t, until);
        if let Some(f) = &mut self.firm { f.clock(until); }
        let rest = self.near();
        if let Some(s) = self.slots.back_mut() { s.rest = rest; }
        if self.slots.len() > KEEP { let k = self.slots.len() - KEEP; for q in self.slots.drain(..k) { self.dropped = self.dropped.plus(&Tot::of(&q)); } }
        if self.hits.len() > KEEP { let k = self.hits.len() - KEEP; self.hits.drain(..k); }
        true
    }
    fn slot(&mut self, ts: Nanos) -> &mut Slot {
        let n = ts.div_euclid(SLOT);
        if self.slots.back().is_none_or(|s| s.n < n) {
            let rest = self.near();
            if let Some(s) = self.slots.back_mut() { s.rest = rest; }
            self.slots.push_back(Slot { n, ..Default::default() });
        }
        self.slots.back_mut().unwrap()
    }
    fn near(&self) -> [u32; 2] {
        let far = self.set.near * self.set.step;
        let sum = |i: &mut dyn Iterator<Item = &u32>| i.fold(0u32, |a, q| a.saturating_add(*q));
        [self.bids.last_key_value().map_or(0, |b| sum(&mut self.bids.range(b.0 - far..).map(|x| x.1))), self.asks.first_key_value().map_or(0, |a| sum(&mut self.asks.range(..=a.0 + far).map(|x| x.1)))]
    }
    fn change(&mut self, ts: Nanos, key: i32, qty: u32) {
        let (ask, px) = (key & 1 == 1, key >> 1);
        let book = if ask { &mut self.asks } else { &mut self.bids };
        let none = book.is_empty();
        let old = if qty == 0 { book.remove(&px) } else { book.insert(px, qty) }.unwrap_or(0);
        if none || book.is_empty() {
            self.quiet = ts + 2_000_000_000;
            while self.moves.back().is_some_and(|m| m.ts == ts) { self.moves.pop_back(); }
            if self.now.0 == ts { let n = std::mem::take(&mut self.now); let s = self.slot(ts); for k in 0..2 { (s.add[k], s.pull[k]) = (s.add[k].saturating_sub(n.1[k]), s.pull[k].saturating_sub(n.2[k])); } }
        }
        if let Some(f) = &mut self.firm { f.change(ts, key, qty, ts < self.quiet); }
        let gone = self.taken.remove(&key).unwrap_or(0);
        if old > 0 && gone > old {
            self.ices.push_back(Dark { ts, px, qty: gone - old, buy: !ask, kind: super::tape::Kind::Iceberg });
            if self.ices.len() > KEEP { self.ices.pop_front(); }
        }
        let best = if ask { self.best.1 } else { self.best.0 };
        if best == 0 || ts < self.quiet || (px - best).abs() > self.set.near * self.set.step { return; }
        let k = ask as usize;
        let s = self.slot(ts);
        s.msgs += 1;
        let (add, pull) = (qty.saturating_sub(old), old.saturating_sub(qty).saturating_sub(gone));
        (s.add[k], s.pull[k]) = (s.add[k].saturating_add(add), s.pull[k].saturating_add(pull));
        if self.now.0 != ts { self.now = (ts, [0; 2], [0; 2]); }
        (self.now.1[k], self.now.2[k]) = (self.now.1[k].saturating_add(add), self.now.2[k].saturating_add(pull));
        if add.max(pull) >= self.set.mark {
            self.moves.push_back(Move { ts, px, ask, added: add > 0, qty: add.max(pull) });
            if self.moves.len() > KEEP { self.moves.pop_front(); }
        }
    }
    fn trades(&mut self, t: &Tape, until: Nanos) {
        self.deal = self.deal.max(t.gone.1);
        while let Some(d) = t.deals.get((self.deal - t.gone.1) as usize).copied().filter(|d| d.ts <= until) { self.deal += 1; self.trade(&d); }
        self.dark = self.dark.max(t.gone.2);
        while let Some(d) = t.dark.get((self.dark - t.gone.2) as usize).copied().filter(|d| d.ts <= until) { self.dark += 1; self.hidden(&d); }
    }
    fn hidden(&mut self, d: &Dark) {
        let (k, kind) = (d.buy as usize, d.kind);
        let s = self.slot(d.ts);
        match kind { super::tape::Kind::Stop => s.stop[k] += d.qty, super::tape::Kind::Iceberg => s.ice[k] += d.qty, super::tape::Kind::Liquidation => s.liq[k] += d.qty }
    }
    fn trade(&mut self, d: &Deal) {
        if let Some(f) = &mut self.firm { f.trade(d); }
        let (k, step) = (d.buy as usize, self.set.step.max(1));
        let s = self.slot(d.ts);
        if s.open == 0 { (s.open, s.high, s.low) = (d.px, d.px, d.px); }
        (s.high, s.low, s.close) = (s.high.max(d.px), s.low.min(d.px), d.px);
        s.vol[k] = s.vol[k].saturating_add(d.qty);
        let (p, q) = (d.px as f64, d.qty as f64);
        (s.pv[0], s.pv[1]) = (s.pv[0] + p * q, s.pv[1] + p * p * q);
        *self.taken.entry(row(d.px, d.buy, step) * 2 + d.buy as i32).or_default() += d.qty;
        match &mut self.hit {
            Some(h) if h.ts == d.ts && h.buy == d.buy => { (h.vol, h.last) = (h.vol + d.qty, d.px); h.levels = h.levels.max(((h.last - h.first).abs() / step) as u32 + 1); }
            _ => {
                self.finish();
                self.hit = Some(Hit { ts: d.ts, buy: d.buy, vol: d.qty, first: d.px, last: d.px, levels: 1 });
            }
        }
        for side in 0..2 {
            let x = d.px * if side == 1 { 1 } else { -1 };
            let (band, back) = (self.set.band * step, self.set.bounce.max(1) * step);
            let q = &mut self.test[side];
            if k == side {
                if q.lv.is_empty() || x > q.ext { if q.lv.is_empty() { q.from = d.ts; } q.ext = x; q.lv.retain(|l| l.0 >= x - band); }
                if x >= q.ext - band { match q.lv.iter_mut().find(|l| l.0 == x) { Some(l) => l.1 += d.qty, None => q.lv.push((x, d.qty)) } q.ts = d.ts; }
            }
            if !q.lv.is_empty() && q.ext - x >= back {
                let vol = q.lv.iter().map(|l| l.1).sum();
                let px = q.lv.iter().max_by_key(|l| l.1).unwrap().0.abs();
                self.stands.push_back(Stand { from: q.from, ts: q.ts, seen: d.ts, px, bid: side == 0, vol });
                let ts = q.ts;
                *q = Test::default();
                if self.stands.len() > KEEP { self.stands.pop_front(); }
                self.mend(ts, |s| s.hold[side] = s.hold[side].saturating_add(vol));
            }
        }
    }
    fn finish(&mut self) {
        let Some(h) = self.hit.take() else { return };
        let (k, set) = (h.buy as usize, self.set);
        let class = if h.vol >= set.large { 2 } else if h.vol < set.small { 0 } else { 1 };
        self.mend(h.ts, |s| {
            s.size[class][k] += h.vol;
            s.hits[k] += 1;
            if h.levels > 1 { s.sweep[k] += h.vol; }
        });
        self.hits.push_back(h);
        let dir = if h.buy { 1 } else { -1 };
        match &mut self.run {
            Some(r) if r.buy == h.buy && h.ts - r.ts <= 400_000_000 && (h.last - r.last) * dir >= 0 => { (r.ts, r.last, r.vol, r.hits) = (h.ts, h.last, r.vol + h.vol, r.hits + 1); }
            _ => {
                if let Some(r) = self.run.replace(Run { from: h.ts, ts: h.ts, buy: h.buy, first: h.first, last: h.last, vol: h.vol, hits: 1 }) {
                    if r.hits >= 3 && (r.last - r.first).abs() >= 3 * set.step { self.runs.push_back(r); }
                    if self.runs.len() > KEEP { self.runs.pop_front(); }
                }
            }
        }
    }
}

fn row(px: i32, buy: bool, step: i32) -> i32 {
    if buy { -(-px).div_euclid(step) * step } else { px.div_euclid(step) * step }
}


const MOMENT: Nanos = 100_000_000;
const TOUCH: Nanos = 5_000_000_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Firm {
    pub px: i32,
    pub ask: bool,
    pub from: Nanos,
    pub seen: Nanos,
    pub to: Nanos,
    pub qty: u32,
    pub adds: Vec<(Nanos, u32)>,
    pub hits: Vec<(Nanos, u32)>,
}
#[derive(Clone, Copy)]
struct Lot {
    ts: Nanos,
    qty: u32,
    maker: bool,
    into: bool,
}
#[derive(Default)]
struct Level {
    old: u32,
    from: Nanos,
    maker: u32,
    young: Vec<Lot>,
    near: Option<Nanos>,
    open: Option<u64>,
    spent: bool,
}
struct Step {
    ts: Nanos,
    key: i32,
    qty: u32,
    added: bool,
    maker: bool,
}
fn made(a: &Step, b: &Step, drift: i32, mid: i32, step: i32) -> bool {
    let (x, y) = (a.key >> 1, b.key >> 1);
    a.added && a.qty.abs_diff(b.qty) <= a.qty.max(b.qty) / 10 && if (a.key ^ b.key) & 1 == 1 { b.added && (x + y - mid).abs() <= 2 * step } else { !b.added && x != y && (b.maker || (x - y).signum() * drift > 0) }
}
fn take(lv: &mut [BTreeMap<i32, Level>; 2], rest: &mut VecDeque<(Nanos, i32, bool, u32)>, s: &mut Step) {
    if !s.maker {
        rest.push_back((s.ts, s.key >> 1, s.key & 1 == 1, s.qty));
        if rest.len() > KEEP { rest.pop_front(); }
    }
    s.maker = true;
    if let Some(q) = lv[(s.key & 1) as usize].get_mut(&(s.key >> 1)).and_then(|l| l.young.iter_mut().rev().find(|q| q.ts == s.ts)) { q.maker = true; }
}
fn entry<'a>(v: &'a mut VecDeque<Firm>, gone: &mut u64, l: &mut Level, key: i32, ts: Nanos) -> &'a mut Firm {
    if l.open.is_none_or(|n| n < *gone) {
        if v.len() >= KEEP { v.pop_front(); *gone += 1; }
        l.open = Some(*gone + v.len() as u64);
        v.push_back(Firm { px: key >> 1, ask: key & 1 == 1, from: l.from, seen: ts, to: i64::MAX, qty: l.old, adds: vec![], hits: vec![] });
    }
    let f = &mut v[(l.open.unwrap() - *gone) as usize];
    f.qty = f.qty.max(l.old);
    f
}
fn thin(v: &mut VecDeque<Firm>, gone: u64, l: &mut Level, ts: Nanos) {
    let Some(f) = l.open.and_then(|n| v.get_mut(n.checked_sub(gone)? as usize)) else { return };
    if l.old < f.qty.div_ceil(2) { f.to = ts; (l.open, l.spent) = (None, true); }
}
fn put(v: &mut Vec<(Nanos, u32)>, ts: Nanos, qty: u32) {
    match v.last_mut().filter(|l| ts - l.0 < TOUCH) { Some(l) => l.1 = l.1.saturating_add(qty), None => v.push((ts, qty)) }
}

pub struct Firms {
    stay: Nanos,
    reach: i32,
    step: i32,
    small: u32,
    pub v: VecDeque<Firm>,
    pub rest: VecDeque<(Nanos, i32, bool, u32)>,
    gone: u64,
    lv: [BTreeMap<i32, Level>; 2],
    best: (i32, i32),
    past: VecDeque<(Nanos, i32)>,
    last: VecDeque<Step>,
    wait: VecDeque<(Nanos, i32)>,
}
impl Firms {
    fn new(stay: Nanos, near: i32, set: &Setup) -> Firms {
        let step = set.step.max(1);
        Firms { stay: stay.max(2 * MOMENT), reach: near.max(1).saturating_mul(step), step, small: set.small, v: VecDeque::new(), rest: VecDeque::new(), gone: 0, lv: Default::default(), best: (0, 0), past: VecDeque::new(), last: VecDeque::new(), wait: VecDeque::new() }
    }
    fn drift(&mut self, ts: Nanos) -> i32 {
        while self.past.len() > 1 && self.past[1].0 <= ts - 1_000_000_000 { self.past.pop_front(); }
        self.past.front().zip(self.past.back()).map_or(0, |(a, b)| b.1 - a.1)
    }
    fn clock(&mut self, ts: Nanos) {
        while let Some((due, key)) = self.wait.front().copied().filter(|w| w.0 <= ts) {
            self.wait.pop_front();
            let Some(l) = self.lv[(key & 1) as usize].get_mut(&(key >> 1)) else { continue };
            let (mut add, n): (Option<(Nanos, u32)>, _) = (None, l.young.partition_point(|q| q.ts + self.stay <= due));
            for q in l.young.drain(..n) {
                if q.maker { l.maker += q.qty; continue; }
                l.old += q.qty;
                l.spent = false;
                l.from = if l.old == q.qty { q.ts } else { l.from + ((q.ts - l.from) as f64 * q.qty as f64 / l.old as f64) as Nanos };
                if q.into { add = Some(add.map_or((q.ts, q.qty), |a| (a.0, a.1 + q.qty))); }
            }
            if l.old == 0 || l.spent || add.is_none() && l.near.is_none_or(|t| t + self.stay > due) { continue; }
            let f = entry(&mut self.v, &mut self.gone, l, key, due);
            if let Some(a) = add { put(&mut f.adds, a.0, a.1); }
        }
    }
    fn change(&mut self, ts: Nanos, key: i32, qty: u32, quiet: bool) {
        self.clock(ts);
        let (ask, px, drift) = (key & 1 == 1, key >> 1, self.drift(ts));
        let best = if ask { self.best.1 } else { self.best.0 };
        let off = if ask { px - best } else { best - px };
        let near = best != 0 && (0..=self.reach).contains(&off);
        let l = self.lv[ask as usize].entry(px).or_insert_with(|| Level { near: near.then_some(ts), ..Default::default() });
        let have = l.old + l.maker + l.young.iter().map(|q| q.qty).sum::<u32>();
        let mut new = Step { ts, key, qty: qty.abs_diff(have), added: qty > have, maker: false };
        if new.added {
            let into = near && !quiet && if ask { -drift } else { drift } <= 2 * self.step;
            l.young.push(Lot { ts, qty: new.qty, maker: false, into });
            if l.young.len() > 48 { let q = l.young.remove(0); l.young[0].qty += q.qty; }
            self.wait.push_back((ts + self.stay, key));
        } else {
            let mut left = new.qty;
            if let Some(k) = l.young.iter().rposition(|q| q.qty == left) { (new.maker, left) = (l.young.remove(k).maker, 0); }
            while left > 0 {
                let Some(q) = l.young.last_mut() else { break };
                let x = q.qty.min(left);
                (q.qty, left) = (q.qty - x, left - x);
                if q.qty == 0 { l.young.pop(); }
            }
            let x = l.maker.min(left);
            (l.maker, l.old) = (l.maker - x, l.old - (left - x));
            new.maker |= x > 0;
            thin(&mut self.v, self.gone, l, ts);
            if qty == 0 { self.lv[ask as usize].remove(&px); }
        }
        if quiet || new.qty < self.small.max(1) || best == 0 || off.abs() > 2 * self.reach { return; }
        while self.last.len() > 96 || self.last.front().is_some_and(|s| ts - s.ts > MOMENT) { self.last.pop_front(); }
        let mid = self.best.0 + self.best.1;
        for o in self.last.iter_mut() {
            let (a, b) = if new.added { (&mut new, o) } else { (o, &mut new) };
            if made(a, b, drift, mid, self.step) { take(&mut self.lv, &mut self.rest, a); if b.added { take(&mut self.lv, &mut self.rest, b); } }
        }
        self.last.push_back(new);
    }
    fn quote(&mut self, ts: Nanos, best: (i32, i32)) {
        self.clock(ts);
        let old = std::mem::replace(&mut self.best, best);
        if old == best { return; }
        for (ask, (a, b)) in [(old.0, best.0), (old.1, best.1)].into_iter().enumerate() {
            let band = |p: i32| if p == 0 { i32::MAX..=i32::MAX } else if ask == 1 { p..=p.saturating_add(self.reach) } else { p.saturating_sub(self.reach)..=p };
            let (a, b) = (band(a), band(b));
            for (_, l) in self.lv[ask].range_mut(a.clone()).filter(|x| !b.contains(x.0)) { l.near = None; }
            for (p, l) in self.lv[ask].range_mut(b).filter(|x| !a.contains(x.0)) { (l.near, l.spent) = (Some(ts), false); self.wait.push_back((ts + self.stay, p * 2 + ask as i32)); }
        }
        if best.0 == 0 || best.1 == 0 { return self.past.clear(); }
        self.past.push_back((ts, best.0 + best.1));
        let (drift, mid) = (self.drift(ts), best.0 + best.1);
        let from = self.last.partition_point(|s| ts - s.ts > MOMENT);
        for k in from..self.last.len() {
            if !self.last[k].maker && self.last.range(from..).any(|b| !b.added && made(&self.last[k], b, drift, mid, self.step)) { take(&mut self.lv, &mut self.rest, &mut self.last[k]); }
        }
    }
    fn trade(&mut self, d: &Deal) {
        self.clock(d.ts);
        let px = row(d.px, d.buy, self.step);
        let Some(l) = self.lv[d.buy as usize].get_mut(&px) else { return };
        let x = l.old.min(d.qty);
        if x > 0 {
            if !l.spent { put(&mut entry(&mut self.v, &mut self.gone, l, px * 2 + d.buy as i32, d.ts).hits, d.ts, x); }
            l.old -= x;
            thin(&mut self.v, self.gone, l, d.ts);
        }
        let mut left = d.qty - x;
        let x = l.maker.min(left);
        (l.maker, left) = (l.maker - x, left - x);
        for q in &mut l.young { let x = q.qty.min(left); (q.qty, left) = (q.qty - x, left - x); }
        l.young.retain(|q| q.qty > 0);
    }
    fn load(&mut self, ts: Nanos, book: &[(i32, u32)], best: (i32, i32)) {
        for (key, q) in book { self.change(ts, *key, *q, true); }
        if self.lv[0].len() + self.lv[1].len() > book.len() {
            let there: HashSet<i32> = book.iter().map(|b| b.0).collect();
            let gone: Vec<i32> = (0..2).flat_map(|k| self.lv[k].keys().map(move |p| p * 2 + k as i32)).filter(|k| !there.contains(k)).collect();
            for k in gone { self.change(ts, k, 0, true); }
        }
        self.quote(ts, best);
    }
}

pub fn classes(t: &Tape) -> (u32, u32) {
    let mut v: Vec<u32> = vec![];
    let mut last = (0, false);
    for d in t.deals.iter().rev().take(40_000) { if (d.ts, d.buy) == last { *v.last_mut().unwrap() += d.qty; } else { v.push(d.qty); last = (d.ts, d.buy); } }
    if v.len() < 50 { return (3, 20); }
    let mut at = |p: usize| { let k = v.len() * p / 100; *v.select_nth_unstable(k).1 };
    let (a, b) = (at(60), at(97));
    ((a + 1).max(2), (b + 1).max(a + 2))
}

#[cfg(test)]
mod tests {
    use super::super::tape::Kind;
    use super::*;
    use af_core::{DepthUpdate, MdEvent, Side};
    const MS: Nanos = 1_000_000;

    fn tape(v: &[(i64, char, i32, u32)]) -> Tape {
        let mut t = Tape::default();
        for (ms, k, px, q) in v {
            let ts = ms * MS;
            match k {
                'b' | 'a' => t.on_event(&MdEvent::Depth(DepthUpdate { sym: "X".into(), ts, side: if *k == 'a' { Side::Sell } else { Side::Buy }, px: *px as i64, qty: *q })),
                _ => t.deal(Deal { ts, px: *px, qty: *q, buy: *k == '+' }),
            }
        }
        t
    }
    fn run(t: &Tape, set: Setup) -> Signals {
        let mut s = Signals::new(set, 0, t);
        assert!(s.run(t, 100_000 * MS, Duration::from_secs(9)));
        s
    }

    #[test]
    fn sweeps_and_levels_that_hold() {
        let t = tape(&[(0, '-', 102, 5), (100, '-', 100, 20), (300, '-', 101, 4), (400, '-', 100, 36), (500, '+', 102, 3), (900, '+', 104, 2), (1000, '+', 104, 7), (1000, '+', 105, 7), (1000, '+', 107, 7), (2000, '-', 106, 1)]);
        let s = run(&t, Setup { band: 1, bounce: 4, ..Default::default() });
        assert_eq!(s.stands.iter().map(|x| (x.px, x.bid, x.vol, x.ts / MS)).collect::<Vec<_>>(), [(100, true, 60, 400)]);
        assert_eq!(s.hits.iter().filter(|h| h.levels > 1).map(|h| (h.vol, h.levels, h.first, h.last)).collect::<Vec<_>>(), [(21, 4, 104, 107)]);
        assert_eq!(s.slots.iter().map(|q| (q.n, q.vol, q.hold[0])).collect::<Vec<_>>(), [(0, [25, 0], 0), (1, [40, 0], 60), (2, [0, 3], 0), (3, [0, 2], 0), (4, [0, 21], 0), (8, [1, 0], 0)]);
        assert_eq!((s.slots[4].sweep[1], s.slots[4].size[2][1]), (21, 21));
    }

    #[test]
    fn quick_orders_of_one_side_are_a_run() {
        let v: Vec<(i64, char, i32, u32)> = (0..8).map(|k| (k * 100, '-', 100 - k as i32, 5)).chain([(3000, '+', 95, 1), (9000, '+', 96, 1)]).collect();
        let s = run(&tape(&v), Setup::default());
        assert_eq!(s.runs.iter().map(|r| (r.first, r.last, r.vol, r.hits, r.buy)).collect::<Vec<_>>(), [(100, 93, 40, 8, false)]);
    }

    #[test]
    fn sizes_taken_by_trades_are_not_pulled() {
        let t = tape(&[(0, 'b', 100, 50), (0, 'a', 101, 40), (3000, 'b', 100, 80), (3300, '-', 100, 30), (3301, 'b', 100, 50), (3600, 'b', 100, 20), (3700, 'a', 130, 99), (3800, 'a', 101, 60)]);
        let s = run(&t, Setup { near: 10, ..Default::default() });
        let sum = |f: &dyn Fn(&Slot) -> [u32; 2]| s.slots.iter().fold([0; 2], |a, q| [a[0] + f(q)[0], a[1] + f(q)[1]]);
        assert_eq!((sum(&|q| q.pull), sum(&|q| q.add)), ([30, 0], [30, 20]));
        assert_eq!(s.slots.back().unwrap().rest, [20, 60]);
        assert!(s.ices.is_empty());
    }

    #[test]
    fn a_book_that_is_cleared_was_not_pulled() {
        let mut t = tape(&[(0, 'b', 100, 50), (0, 'b', 99, 70), (0, 'a', 101, 40), (3000, 'b', 100, 60), (3500, 'a', 101, 45)]);
        t.clear_book(6000 * MS);
        for e in [(8000, false, 100, 500), (8000, true, 101, 300), (8100, false, 99, 400), (12_000, false, 99, 401)] { t.on_event(&MdEvent::Depth(DepthUpdate { sym: "X".into(), ts: e.0 * MS, side: if e.1 { Side::Sell } else { Side::Buy }, px: e.2, qty: e.3 })); }
        let s = run(&t, Setup { mark: 1, ..Default::default() });
        assert_eq!(s.moves.iter().map(|m| (m.ts / MS, m.px, m.added, m.qty)).collect::<Vec<_>>(), [(3000, 100, true, 10), (3500, 101, true, 5), (12_000, 99, true, 1)]);
        assert!(s.slots.iter().all(|q| q.pull == [0, 0]));
    }

    #[test]
    fn more_traded_than_shown_is_an_iceberg() {
        let t = tape(&[(0, 'b', 100, 10), (0, 'a', 101, 40), (100, '-', 100, 8), (101, '-', 100, 9), (102, 'b', 100, 10), (300, '-', 100, 4), (301, 'b', 100, 6), (2900, 'a', 101, 400), (3200, 'a', 101, 30)]);
        let s = run(&t, Setup { mark: 300, ..Default::default() });
        assert_eq!(s.ices.iter().map(|d| (d.px, d.qty, d.buy)).collect::<Vec<_>>(), [(100, 11, true)], "21 traded where 10 were shown");
        assert_eq!(s.moves.iter().map(|m| (m.ts / MS, m.px, m.ask, m.added, m.qty)).collect::<Vec<_>>(), [(2900, 101, true, true, 360), (3200, 101, true, false, 370)]);
    }

    #[test]
    fn joined_sums_follow_changes_of_earlier_ones() {
        let mut t = tape(&[(0, '-', 100, 20), (300, '-', 100, 5), (1100, '+', 101, 3)]);
        let mut s = Signals::new(Setup { bounce: 3, ..Default::default() }, 0, &t);
        s.run(&t, 1200 * MS, Duration::from_secs(1));
        let mut j = Sums::new(4);
        j.run(&s);
        assert_eq!(j.v.iter().map(|q| (q.n, q.vol, q.hold, q.close)).collect::<Vec<_>>(), [(0, [25, 0], [0, 0], 100), (1, [0, 3], [0, 0], 101)]);
        t.deal(Deal { ts: 5000 * MS, px: 103, qty: 1, buy: true });
        s.run(&t, 5100 * MS, Duration::from_secs(1));
        j.run(&s);
        assert_eq!(j.v.iter().map(|q| (q.n, q.vol, q.hold[0])).collect::<Vec<_>>(), [(0, [25, 0], 25), (1, [0, 3], 0), (5, [0, 1], 0)]);
        let mut k = Sums::new(4);
        k.run(&s);
        assert_eq!(j.v, k.v);
        assert_eq!((j.between(1000 * MS, 4000 * MS), j.between(0, 9000 * MS)), (1..2, 0..3));
    }

    #[test]
    fn a_tape_that_grows_gives_the_same() {
        let mut z = 3u64;
        let mut r = |n: u64| { z = z.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (z >> 33) % n };
        let v: Vec<(i64, char, i32, u32)> = (0..30_000).map(|k| { let up = r(2) == 1; let px = 1000 + (k / 700 % 9) as i32; match r(4) { 0 => (k * 7, if up { '+' } else { '-' }, px + up as i32, 1 + r(9) as u32), _ => (k * 7, if up { 'a' } else { 'b' }, if up { px + 1 + r(9) as i32 } else { px - r(9) as i32 }, r(50) as u32) } }).collect();
        let whole = tape(&v);
        let mut a = Signals::new(Setup::default(), 60_000 * MS, &whole);
        while !a.run(&whole, 230_000 * MS, Duration::from_micros(50)) {}
        let mut t = tape(&v[..100]);
        let mut b = Signals::new(Setup::default(), 60_000 * MS, &t);
        for c in v[100..].chunks(333) {
            for (ms, k, px, q) in c { match k { 'a' | 'b' => t.on_event(&MdEvent::Depth(DepthUpdate { sym: "X".into(), ts: ms * MS, side: if *k == 'a' { Side::Sell } else { Side::Buy }, px: *px as i64, qty: *q })), _ => t.deal(Deal { ts: ms * MS, px: *px, qty: *q, buy: *k == '+' }) } }
            b.run(&t, c[c.len() - 1].0 * MS, Duration::from_secs(1));
        }
        b.run(&t, 230_000 * MS, Duration::from_secs(1));
        let vol = |s: &Signals| s.slots.iter().filter(|q| q.n * SLOT > 61_000 * MS).map(|q| (q.n, q.vol, q.add, q.pull)).collect::<Vec<_>>();
        assert_eq!(vol(&a), vol(&b));
        assert!(a.stands.len() > 5 && a.stands.iter().rev().take(4).eq(b.stands.iter().rev().take(4)));
    }

    #[test]
    fn trades_belong_to_the_row_of_a_joined_book() {
        assert_eq!((row(103, true, 5), row(103, false, 5), row(-3, true, 5), row(-3, false, 5), row(105, true, 5), row(7, true, 1)), (105, 100, 0, -5, 105, 7));
    }

    #[test]
    fn sums_keep_their_totals_when_old_quarter_seconds_are_dropped() {
        let mut s = Signals::new(Setup::default(), 0, &tape(&[]));
        let q = |n: i64| Slot { n, open: 1, high: 1, low: 1, close: 1, vol: [1, 3], size: [[1, 2], [0, 0], [0, 0]], ..Default::default() };
        s.slots = (0..10).map(q).collect();
        let (mut a, mut b) = (Sums::new(1), Sums::new(4));
        a.run(&s); b.run(&s);
        let all = |x: &Sums| x.upto(x.v.len() - 1);
        assert_eq!((all(&a).d, all(&b).d), ([20, 10, 0, 0], [20, 10, 0, 0]));
        for q in s.slots.drain(..4) { s.dropped = s.dropped.plus(&Tot::of(&q)); }
        let c = { let mut c = Sums::new(2); c.run(&s); c };
        a.run(&s); b.run(&s);
        assert_eq!((all(&a).d, all(&b).d, all(&c).d), ([20, 10, 0, 0], [20, 10, 0, 0], [20, 10, 0, 0]));
        assert_eq!(a.before(0).d, [8, 4, 0, 0]);
        assert_eq!(a.upto(1).minus(&a.before(1)).d, Tot::of(&a.v[1]).d);
    }

    #[test]
    fn sizes_of_market_makers_are_left_out() {
        let t = tape(&[
            (0, 'b', 100, 30), (0, 'a', 102, 30), (100, 'b', 95, 500),
            (3000, 'b', 99, 40), (3000, 'a', 103, 40), (4000, 'b', 98, 60), (5000, 'b', 97, 80), (6000, 'b', 98, 0), (20_000, '-', 100, 10), (20_001, 'b', 100, 20),
            (30_000, 'a', 102, 0), (30_050, 'b', 97, 0), (30_050, 'b', 98, 80),
        ]);
        let s = run(&t, Setup { stay: Some((10_000 * MS, 10)), ..Default::default() });
        let f = &s.firm.as_ref().unwrap().v;
        assert_eq!(f.iter().map(|f| (f.px, f.ask, f.qty, f.from / MS, f.seen / MS)).collect::<Vec<_>>(), [(100, false, 30, 0, 10_000), (102, true, 30, 0, 10_000), (95, false, 500, 100, 10_100), (97, false, 80, 5000, 15_000)]);
        assert_eq!(f.iter().map(|f| if f.to == i64::MAX { -1 } else { f.to / MS }).collect::<Vec<_>>(), [-1, 30_000, -1, 30_050]);
        assert_eq!((&f[0].hits, &f[3].adds), (&vec![(20_000 * MS, 10)], &vec![(5000 * MS, 80)]));
        assert!(f[0].adds.is_empty() && f[2].adds.is_empty() && f[2].hits.is_empty());
    }

    #[test]
    fn a_size_counts_once_the_price_is_near_and_ends_when_most_is_gone() {
        let mut v = vec![(0, 'b', 100, 5), (0, 'a', 101, 5), (0, 'b', 80, 400), (30_000, 'b', 85, 7), (30_000, 'b', 100, 0), (30_000, 'a', 86, 5)];
        v.extend([(45_000, 'b', 85, 0), (45_000, 'b', 80, 520), (60_000, '-', 80, 200), (60_001, 'b', 80, 320), (61_000, '-', 80, 100), (61_001, 'b', 80, 220), (62_000, '-', 80, 50), (62_001, 'b', 80, 170)]);
        let s = run(&tape(&v), Setup { stay: Some((10_000 * MS, 10)), ..Default::default() });
        let f: Vec<&Firm> = s.firm.as_ref().unwrap().v.iter().filter(|f| f.px == 80).collect();
        assert_eq!((f.len(), f[0].seen / MS, f[0].to / MS, f[0].qty), (1, 40_000, 61_000, 520));
        assert_eq!((&f[0].adds, &f[0].hits), (&vec![(45_000 * MS, 120)], &vec![(60_000 * MS, 300)]));
    }

    #[test]
    fn firm_sizes_are_the_same_when_the_tape_grows() {
        let mut z = 11u64;
        let mut r = |n: u64| { z = z.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (z >> 33) % n };
        let v: Vec<(i64, char, i32, u32)> = (0..30_000).map(|k| { let up = r(2) == 1; let px = 1000 + (k / 700 % 9) as i32; match r(4) { 0 => (k * 7, if up { '+' } else { '-' }, px + up as i32, 1 + r(9) as u32), _ => (k * 7, if up { 'a' } else { 'b' }, if up { px + 1 + r(9) as i32 } else { px - r(9) as i32 }, r(50) as u32) } }).collect();
        let set = Setup { stay: Some((500 * MS, 5)), ..Default::default() };
        let whole = tape(&v);
        let mut a = Signals::new(set, 0, &whole);
        while !a.run(&whole, 230_000 * MS, Duration::from_micros(50)) {}
        let mut t = tape(&v[..100]);
        let mut b = Signals::new(set, 0, &t);
        for c in v[100..].chunks(333) {
            for (ms, k, px, q) in c { match k { 'a' | 'b' => t.on_event(&MdEvent::Depth(DepthUpdate { sym: "X".into(), ts: ms * MS, side: if *k == 'a' { Side::Sell } else { Side::Buy }, px: *px as i64, qty: *q })), _ => t.deal(Deal { ts: ms * MS, px: *px, qty: *q, buy: *k == '+' }) } }
            b.run(&t, c[c.len() - 1].0 * MS, Duration::from_secs(1));
        }
        b.run(&t, 230_000 * MS, Duration::from_secs(1));
        let (a, b) = (a.firm.unwrap(), b.firm.unwrap());
        assert!(a.v.len() > 100 && a.v == b.v);
        for (k, book) in t.book_at(230_000 * MS).iter().enumerate() { for (p, l) in &a.lv[k] { assert!(l.old + l.maker + l.young.iter().map(|q| q.qty).sum::<u32>() <= book[p]); } }
    }

    #[test]
    fn hidden_executions_are_summed() {
        let mut t = tape(&[(0, '+', 100, 1)]);
        for (ms, buy, kind) in [(100, true, Kind::Stop), (120, true, Kind::Stop), (400, false, Kind::Iceberg), (410, false, Kind::Liquidation)] { t.dark.push_back(Dark { ts: ms * MS, px: 100, qty: 4, buy, kind }); }
        let s = run(&t, Setup::default());
        assert_eq!((s.slots[0].stop, s.slots[1].ice, s.slots[1].liq), ([0, 8], [4, 0], [4, 0]));
    }
}
