use crate::time::{Clock, Session, SEC};
use af_core::store::civil;
use af_core::{Bar, Nanos, Ticks};

pub const TYPES: [&str; 18] = [
    "Days-Mins-Secs Per Bar", "Volume Per Bar", "Number Of Trades Per Bar", "Range Per Bar - Standard (in ticks)",
    "Range Per Bar - New Bar on Range Met (in ticks)", "Range Per Bar - True (in ticks)", "Range Per Bar - Fill Gaps (in ticks)",
    "Range Per Bar - Open=Close (in ticks)", "Range Per Bar - New Bar on Range Met & Open=Close (in ticks)",
    "Reversal Bar (in ticks) (ReversalAmount-MinLength)", "Renko Bar (in ticks)", "Aligned Renko Bar (in ticks)",
    "Flex Renko (BarSize-TrendOff-RevOff)", "Flex Renko Inverse Set (BarSize-TrendBarOffset-ReversalBarTrigger)", "Delta Volume Per Bar",
    "Price Changes Per Bar", "Monthly Bars", "Point And Figure Bar (BoxSize in ticks - ReversalSize)",
];

pub const GAPS: [&str; 4] = ["Gap Fill - None", "Gap Fill - Fill All Bar Gaps", "Gap Fill - Fill Bar Gap at Start of Day", "Gap Fill - Fill Bar Gaps except Start of Day"];
pub const BRICKS: [&str; 12] = [
    "New Trend Bar When Range Exceeded | New Reversal Bar When Reversal Amount Met", "New Trend Bar When Range Exceeded | New Bar When Open Crossed",
    "New Trend Bar When Range Exceeded | New Reversal Bar When Reversal Amount Met Plus 1 Tick and References Prior Close",
    "New Trend Bar When Range Met | New Reversal Bar When Reversal Amount Met", "New Trend Bar When Range Met | New Bar When Open Crossed",
    "New Trend Bar When Range Met | New Reversal Bar When Reversal Amount Met Plus 1 Tick and References Prior Close",
    "New Trend Bar After Range Met | New Reversal Bar When Reversal Amount Met", "New Trend Bar After Range Met | New Bar When Open Crossed",
    "New Trend Bar After Range Met | New Reversal Bar When Reversal Amount Met Plus 1 Tick and References Prior Close",
    "New Trend Bar After Range Met | Allow Change of Direction of Current Bar",
    "New Trend Bar After Range Met | New Reversal Bar When Reversal Amount Met | First Trend Bar Same Length as Reversal",
    "New Trend Bar When Range Exceeded | New Reversal Bar When Reversal Amount Met Plus 1 Tick and References Prior Close | First Trend Bar Same Length as Reversal",
];
pub const PULLS: [&str; 3] = ["None", "Reset and Accumulate on New High/Low", "Reset and Accumulate on New or Touch High/Low"];

pub const STARTS: [&str; 18] = ["0-1-0", "1000", "500", "8", "8", "8", "8", "8", "8", "8-0", "8", "8", "8-0-0", "8-0-0", "500", "50", "1", "2-3"];
pub fn presets(ty: usize) -> &'static [&'static str] {
    match ty {
        0 => &["0-0-1", "0-0-5", "0-0-15", "0-0-30", "0-1-0", "0-2-0", "0-3-0", "0-5-0", "0-10-0", "0-15-0", "0-30-0", "0-60-0", "0-120-0", "0-240-0", "1-0-0", "7-0-0"],
        1 => &["100", "250", "500", "1000", "2000", "5000", "10000", "25000", "50000"],
        2 => &["100", "250", "500", "1000", "2000", "5000", "10000"],
        3..=8 => &["2", "4", "5", "6", "8", "10", "12", "16", "20", "24", "32", "40", "50", "64", "100"],
        9 => &["4-0", "8-0", "8-2", "16-0", "16-4", "32-8", "64-16"],
        10 | 11 => &["1", "2", "3", "4", "5", "6", "8", "10", "12", "16", "20", "24", "32", "40", "50", "100"],
        12 => &["4-0-0", "8-0-0", "8-2-0", "8-2-4", "16-0-0", "16-4-2", "16-8-0", "32-0-0", "32-8-4"],
        13 => &["4-4-4", "8-8-8", "16-16-16", "8-6-10"],
        14 => &["50", "100", "250", "500", "1000", "2000", "5000"],
        15 => &["10", "25", "50", "100", "250"],
        16 => &["1", "3", "6", "12"],
        _ => &["1-3", "2-3", "4-1", "4-2", "4-3", "8-3", "10-3", "16-3"],
    }
}
pub fn parts(ty: usize) -> &'static str {
    match ty {
        0 => "Days-Minutes-Seconds",
        1 => "Volume of a bar",
        2 => "Number of trades in a bar",
        3..=8 => "Ticks from low to high",
        9 => "Ticks the price has to come back - Least length of a bar in ticks",
        10 | 11 => "Brick size in ticks",
        12 => "Brick size - Trend offset - Reversal offset, in ticks",
        13 => "Brick size - Trend offset - Trigger of a reversal brick, in ticks",
        14 => "Difference of ask and bid volume that ends a bar",
        15 => "Number of price changes in a bar",
        16 => "Months of a bar",
        _ => "Box size in ticks - Boxes to turn",
    }
}

pub fn fit_draw(ty: usize, draw: usize) -> usize {
    match (ty, draw) {
        (10..=13, 17 | 18) | (17, 15 | 16) => draw,
        (10..=13, _) => 17,
        (17, _) => 16,
        (_, 15..=18) => 1,
        _ => draw,
    }
}

fn renko_back(n: i64, trend: i64, rev: i64, kind: u8) -> (i64, i64) {
    if kind == 2 { (n - trend, rev - n) } else { (trend, n - rev) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Period {
    Secs(i64),
    Months(i64),
    Weeks,
    Volume(u64),
    Trades(u32),
    Range(i64, u8),
    Reversal(i64, i64),
    Renko(i64, i64, i64, u8),
    Delta(i64),
    Changes(u32),
    PnF(i64, i64),
}

impl Period {
    pub fn parse(ty: usize, set: &str) -> Option<Period> {
        let v: Vec<i64> = set.split('-').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
        let n = *v.first()?;
        let k = |i: usize, d: i64| v.get(i).copied().unwrap_or(d);
        let p = match ty {
            0 => Period::Secs(if v.len() == 1 { n * 60 } else { n * 86_400 + k(1, 0) * 60 + k(2, 0) }),
            1 => Period::Volume(n.max(0) as u64),
            2 => Period::Trades(n.max(0) as u32),
            3..=8 => Period::Range(n, (ty - 3) as u8),
            9 => Period::Reversal(n, k(1, 0)),
            10 => Period::Renko(n, 0, 0, 0),
            11 => Period::Renko(n, 0, 0, 1),
            12 => Period::Renko(n, k(1, 0), k(2, 0), 0),
            13 => Period::Renko(n, k(1, 0), k(2, 0), 2),
            14 => Period::Delta(n),
            15 => Period::Changes(n.max(0) as u32),
            16 => Period::Months(n),
            _ => Period::PnF(n, k(1, 3)),
        };
        let ok = match p { Period::Secs(s) => s > 0, _ => n > 0 };
        ok.then_some(p)
    }

    pub fn is_time(&self) -> bool {
        matches!(self, Period::Secs(_) | Period::Months(_) | Period::Weeks)
    }
    pub fn is_daily(&self) -> bool {
        matches!(self, Period::Months(_) | Period::Weeks) || matches!(self, Period::Secs(s) if *s >= 86_400)
    }

    pub fn name(&self) -> String {
        match *self {
            Period::Secs(86_400) => "Daily".into(),
            Period::Secs(s) if s % 86_400 == 0 => format!("{} Days", s / 86_400),
            Period::Secs(s) if s % 3600 == 0 && s > 3600 => format!("{} Hour", s / 3600),
            Period::Secs(s) if s % 60 == 0 => format!("{} Min", s / 60),
            Period::Secs(s) if s > 60 => format!("{}:{:02} Min", s / 60, s % 60),
            Period::Secs(s) => format!("{s} Sec"),
            Period::Months(1) => "Monthly".into(),
            Period::Months(3) => "Quarterly".into(),
            Period::Months(12) => "Yearly".into(),
            Period::Months(n) => format!("{n} Months"),
            Period::Weeks => "Weekly".into(),
            Period::Volume(n) => format!("{n} Volume"),
            Period::Trades(n) => format!("{n} Trades"),
            Period::Range(n, _) => format!("{n} Range"),
            Period::Reversal(a, b) => format!("{a}-{b} Reversal"),
            Period::Renko(n, 0, 0, k) if k < 2 => format!("{n}{} Renko", if k == 1 { " Aligned" } else { "" }),
            Period::Renko(n, t, r, k) => format!("{n}-{t}-{r} Flex Renko{}", if k == 2 { " Inverse" } else { "" }),
            Period::Delta(n) => format!("{n} Delta"),
            Period::Changes(n) => format!("{n} Price Changes"),
            Period::PnF(b, r) => format!("{b}-{r} P&F"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Lvl {
    pub px: i32,
    pub bid: u32,
    pub ask: u32,
    pub n: u32,
}
impl Lvl {
    pub fn vol(&self) -> u32 {
        self.bid + self.ask
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Inner {
    pub up: i64,
    pub down: i64,
    pub bid_n: i64,
    pub ask_n: i64,
    pub delta: (i64, i64),
    pub tick: (i64, i64),
    pub count: (i64, i64),
    pub back: (i64, i64),
    pub touch: (Nanos, Nanos),
    pub rough: bool,
    pub sold: bool,
    pub near: [i16; 2],
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Take {
    pub ts: Nanos,
    pub buy: bool,
    pub vol: u64,
    pub trades: u32,
    pub lo: i32,
    pub hi: i32,
    pub px: i32,
    pub avg: f64,
}
const TAKES: usize = 24;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Opts {
    pub sess: Session,
    pub new_at_session: bool,
    pub split: bool,
    pub vol_min: u64,
    pub vol_max: u64,
    pub vap: i64,
    pub takes: Option<u64>,
    pub join: Nanos,
    pub gap: u8,
    pub brick: u8,
    pub pull: u8,
    pub prices: bool,
    pub one: bool,
    pub zero: bool,
    pub empty: bool,
    pub empty_weekend: bool,
    pub full: bool,
}
impl Default for Opts {
    fn default() -> Self {
        Opts { sess: Session::default(), new_at_session: true, split: true, vol_min: 0, vol_max: u64::MAX, vap: 1, takes: None, join: 0, gap: 0, brick: 1, pull: 1, prices: false, one: false, zero: true, empty: false, empty_weekend: false, full: true }
    }
}

#[derive(Clone, Copy, Default)]
struct Wall {
    u: i64,
    o: Ticks,
    c: Ticks,
    from: Ticks,
    full: bool,
    first: bool,
    seek: bool,
    back: Option<(Ticks, Ticks)>,
    fresh: Option<(Ticks, i64)>,
    flat: bool,
    turned: bool,
}

pub struct Series {
    pub period: Period,
    pub opts: Opts,
    pub bars: Vec<Bar>,
    pub vap: Vec<Vec<Lvl>>,
    pub inner: Vec<Inner>,
    pub pull: Vec<Lvl>,
    pub takes: Vec<Vec<Take>>,
    run: Option<(Take, Nanos, usize, Option<usize>)>,
    pub vap_step: i64,
    pub brick: Vec<[Ticks; 2]>,
    wall: Wall,
    pub day: Vec<i32>,
    pub time: Vec<i32>,
    clock: Clock,
    cur_day: i64,
    dir: i8,
    last_px: Option<Ticks>,
    eve: bool,
    free: bool,
    from: Ticks,
    changes: u32,
    flow: (Ticks, i64),
    side: Option<bool>,
    trade: (Nanos, Ticks, bool),
}

pub fn level(px: Ticks) -> i64 {
    let raw = px as f64 * 2e-5;
    if raw <= 1.5 { return 1; }
    let p = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * p).find(|v| *v >= raw * 0.75).unwrap_or(10.0 * p) as i64
}

pub struct Packed { n: usize, full: bool, bricks: bool, data: Box<[u8]> }
impl Packed {
    pub fn bytes(&self) -> usize { self.data.len() }
}
fn put(out: &mut Vec<u8>, v: impl Iterator<Item = i64>) {
    let mut was = 0i64;
    for x in v {
        let d = x.wrapping_sub(was);
        was = x;
        let mut z = ((d << 1) ^ (d >> 63)) as u64;
        while z > 127 { out.push(z as u8 | 128); z >>= 7; }
        out.push(z as u8);
    }
}
fn get(d: &mut &[u8], n: usize, mut f: impl FnMut(usize, i64)) {
    let mut was = 0i64;
    for k in 0..n {
        let (mut z, mut s) = (0u64, 0);
        loop {
            let b = d[0];
            *d = &d[1..];
            z |= ((b & 127) as u64) << s;
            s += 7;
            if b < 128 { break; }
        }
        was = was.wrapping_add((z >> 1) as i64 ^ -((z & 1) as i64));
        f(k, was);
    }
}
type Field<T> = (fn(&T) -> i64, fn(&mut T, i64));
macro_rules! field { ($($p:tt)+) => { (|b| b.$($p)+ as i64, |b, v| b.$($p)+ = v as _) }; }
const BAR: [Field<Bar>; 9] = [field!(ts), field!(o), field!(h), field!(l), field!(c), field!(vol), field!(bid_vol), field!(ask_vol), field!(trades)];
const INNER: [Field<Inner>; 18] = [
    field!(up), field!(down), field!(bid_n), field!(ask_n), field!(delta.0), field!(delta.1), field!(tick.0), field!(tick.1), field!(count.0), field!(count.1),
    field!(back.0), field!(back.1), field!(touch.0), field!(touch.1), (|b| b.rough as i64, |b, v| b.rough = v != 0), (|b| b.sold as i64, |b, v| b.sold = v != 0), field!(near[0]), field!(near[1]),
];
const LVL: [Field<Lvl>; 4] = [field!(px), field!(bid), field!(ask), field!(n)];

impl Series {
    pub fn pack(&mut self) -> Option<Packed> {
        let n = self.bars.len().checked_sub(2).filter(|n| *n > 500)?;
        if self.opts.takes.is_some() || self.run.is_some() || !self.takes.is_empty() { return None; }
        let full = self.vap.len() == n + 2 && self.inner.len() == n + 2;
        if !full && !self.vap.is_empty() { return None; }
        let mut d = Vec::with_capacity(n * if full { 80 } else { 16 });
        for f in BAR { put(&mut d, self.bars[..n].iter().map(f.0)); }
        put(&mut d, self.day[..n].iter().map(|x| *x as i64));
        put(&mut d, self.time[..n].iter().map(|x| *x as i64));
        let bricks = self.brick.len() == n + 2;
        if bricks {
            put(&mut d, self.brick.drain(..n).flatten());
        }
        if full {
            for f in INNER { put(&mut d, self.inner[..n].iter().map(f.0)); }
            put(&mut d, self.vap[..n].iter().map(|v| v.len() as i64));
            for f in LVL { put(&mut d, self.vap[..n].iter().flatten().map(f.0)); }
            self.inner.drain(..n);
            self.vap.drain(..n);
        }
        self.bars.drain(..n);
        self.day.drain(..n);
        self.time.drain(..n);
        self.trim();
        Some(Packed { n, full, bricks, data: d.into_boxed_slice() })
    }
    pub fn unpack(&mut self, p: Packed) {
        let (n, mut d) = (p.n, &p.data[..]);
        let all = n + self.bars.len() + 64;
        let mut bars = Vec::with_capacity(all);
        bars.resize(n, Bar { ts: 0, o: 0, h: 0, l: 0, c: 0, vol: 0, bid_vol: 0, ask_vol: 0, trades: 0, near: [0; 2] });
        for f in BAR { get(&mut d, n, |k, v| f.1(&mut bars[k], v)); }
        let (mut day, mut time) = (Vec::with_capacity(all), Vec::with_capacity(all));
        get(&mut d, n, |_, v| day.push(v as i32));
        get(&mut d, n, |_, v| time.push(v as i32));
        if p.bricks {
            let mut brick = Vec::with_capacity(all);
            brick.resize(n, [0; 2]);
            get(&mut d, n * 2, |k, v| brick[k / 2][k % 2] = v);
            brick.append(&mut self.brick);
            self.brick = brick;
        }
        if p.full {
            let mut inner = Vec::with_capacity(all);
            inner.resize(n, Inner::default());
            for f in INNER { get(&mut d, n, |k, v| f.1(&mut inner[k], v)); }
            let mut size = Vec::with_capacity(n);
            get(&mut d, n, |_, v| size.push(v as usize));
            let mut lv = vec![Lvl::default(); size.iter().sum()];
            let m = lv.len();
            for f in LVL { get(&mut d, m, |k, v| f.1(&mut lv[k], v)); }
            let mut vap = Vec::with_capacity(all);
            let mut at = 0;
            for s in size { vap.push(lv[at..at + s].to_vec()); at += s; }
            inner.append(&mut self.inner);
            vap.append(&mut self.vap);
            (self.inner, self.vap) = (inner, vap);
        }
        bars.append(&mut self.bars);
        day.append(&mut self.day);
        time.append(&mut self.time);
        (self.bars, self.day, self.time) = (bars, day, time);
    }
    pub fn new(period: Period, opts: Opts) -> Series {
        Series { period, opts, bars: vec![], vap: vec![], inner: vec![], pull: vec![], takes: vec![], run: None, vap_step: opts.vap.max(0), brick: vec![], day: vec![], time: vec![], clock: Clock::new(opts.sess.zone), cur_day: i64::MIN, dir: 0, last_px: None, eve: false, free: true, from: 0, wall: Wall::default(), changes: 0, flow: (0, 0), side: None, trade: (i64::MIN, 0, false) }
    }
    pub fn like(&self) -> Series {
        Series { vap_step: self.vap_step, ..Series::new(self.period, self.opts) }
    }
    pub fn next(&mut self, from: &Series) -> bool {
        let k = self.bars.len();
        let Some(b) = from.bars.get(k) else { return false };
        self.bars.push(b.clone());
        if self.opts.full { self.vap.push(from.vap.get(k).cloned().unwrap_or_default()); } else { self.inner.clear(); }
        self.inner.push(from.inner.get(k).copied().unwrap_or_default());
        self.day.push(from.day.get(k).copied().unwrap_or_default());
        self.time.push(from.time.get(k).copied().unwrap_or_default());
        if let Some(b) = from.brick.get(k) { self.brick.push(*b); }
        if !from.takes.is_empty() { self.takes.push(from.takes.get(k).cloned().unwrap_or_default()); }
        true
    }
    pub fn len(&self) -> usize {
        self.bars.len()
    }
    pub fn levels(&self, r: std::ops::Range<usize>) -> &[Vec<Lvl>] {
        self.vap.get(r).unwrap_or_default()
    }
    pub fn is_empty(&self) -> bool {
        self.bars.is_empty()
    }
    pub fn local(&self, k: usize) -> i64 {
        if self.period.is_daily() { self.day[k] as i64 * 86_400 } else { self.opts.sess.at(self.day[k] as i64, self.time[k] as i64) }
    }
    pub fn last_side(&self) -> Option<bool> {
        self.side
    }

    pub fn memory(&self) -> [usize; 3] {
        use std::mem::size_of;
        let vap = self.vap.capacity() * size_of::<Vec<Lvl>>() + self.vap.iter().map(|v| v.capacity() * size_of::<Lvl>()).sum::<usize>();
        let takes = self.takes.capacity() * size_of::<Vec<Take>>() + self.takes.iter().map(|v| v.capacity() * size_of::<Take>()).sum::<usize>();
        [self.bars.capacity() * size_of::<Bar>() + (self.day.capacity() + self.time.capacity()) * 4 + self.brick.capacity() * 16, vap + takes, self.inner.capacity() * size_of::<Inner>()]
    }
    pub fn trim(&mut self) {
        let n = self.bars.len() + 64;
        self.bars.shrink_to(n);
        self.day.shrink_to(n);
        self.time.shrink_to(n);
        self.inner.shrink_to(n);
        self.vap.shrink_to(n);
        self.takes.shrink_to(n);
        self.brick.shrink_to(n);
        for v in &mut self.vap { v.shrink_to_fit(); }
        for v in &mut self.takes { v.shrink_to_fit(); }
    }
    fn open(&mut self, ts: Nanos, px: Ticks) {
        if self.bars.len() == self.bars.capacity() {
            let more = self.bars.len() / 8 + 64;
            self.bars.reserve_exact(more);
            self.day.reserve_exact(more);
            self.time.reserve_exact(more);
            if self.opts.full { self.vap.reserve_exact(more); self.inner.reserve_exact(more); }
        }
        let first = self.day.last().is_none_or(|d| *d as i64 != self.cur_day);
        let fill = match self.opts.gap { 1 => true, 2 => first, 3 => !first, _ => false } && !matches!(self.period, Period::Renko(..) | Period::PnF(..));
        let o = self.bars.last().filter(|_| fill).map_or(px, |b| b.c);
        self.bars.push(Bar { ts, o, h: px.max(o), l: px.min(o), c: px, vol: 0, bid_vol: 0, ask_vol: 0, trades: 0, near: [0; 2] });
        if self.opts.full { self.vap.push(vec![]); } else { self.inner.clear(); }
        self.inner.push(Inner::default());
        self.day.push(self.cur_day as i32);
        self.time.push((ts.div_euclid(SEC) + self.clock.off(ts)).rem_euclid(86_400) as i32);
        if matches!(self.period, Period::Renko(..) | Period::PnF(..)) { self.brick.push([px, px]); }
        self.changes = 0;
        self.pull.clear();
    }

    fn at_price(&mut self, px: Ticks, bid: u32, ask: u32, n: u32) {
        let px = (px.div_euclid(self.vap_step) * self.vap_step) as i32;
        if let Some(v) = self.vap.last_mut() { Self::level_add(v, px, bid, ask, n); }
        Self::level_add(&mut self.pull, px, bid, ask, n);
    }
    fn level_add(v: &mut Vec<Lvl>, px: i32, bid: u32, ask: u32, n: u32) {
        let i = match v.last() {
            Some(l) if l.px < px => v.len(),
            _ => match v.binary_search_by_key(&px, |l| l.px) {
                Ok(i) => { let l = &mut v[i]; l.bid += bid; l.ask += ask; l.n += n; return; }
                Err(i) => i,
            },
        };
        v.insert(i, Lvl { px, bid, ask, n });
    }

    fn add(&mut self, r: &Bar) {
        let Some(b) = self.bars.last_mut() else { return };
        let touch = self.opts.pull == 2;
        let (top, bottom) = (r.h > b.h || touch && r.h == b.h || b.trades == 0, r.l < b.l || touch && r.l == b.l || b.trades == 0);
        b.h = b.h.max(r.h);
        b.l = b.l.min(r.l);
        b.c = r.c;
        b.vol += r.vol;
        b.bid_vol += r.bid_vol;
        b.ask_vol += r.ask_vol;
        let first = b.trades == 0;
        b.trades = b.trades.saturating_add(r.trades);
        let (vol, all) = (r.vol as i64, r.trades as i64);
        let up = if r.h > r.l { vol * (r.c - r.l) / (r.h - r.l) } else {
            if r.c != self.flow.0 { self.flow.1 = if self.flow.0 != 0 { (r.c - self.flow.0).signum() } else if r.trades == 1 { r.ask_vol as i64 - r.bid_vol as i64 } else { 0 }; }
            match self.flow.1 { 0 => vol / 2, d => if d > 0 { vol } else { 0 } }
        };
        self.flow.0 = r.c;
        let sold = if r.vol > 0 { (all as f64 * r.bid_vol.min(r.vol) as f64 / r.vol as f64).round() as i64 } else { 0 };
        let q = self.inner.last_mut().unwrap();
        (q.up, q.down, q.bid_n, q.ask_n) = (q.up + up, q.down + vol - up, q.bid_n + sold, q.ask_n + all - sold);
        for (v, d) in [(&mut q.delta, b.ask_vol as i64 - b.bid_vol as i64), (&mut q.tick, q.up - q.down), (&mut q.count, q.ask_n - q.bid_n)] { *v = if first { (d, d) } else { (v.0.max(d), v.1.min(d)) }; }
        let d = r.ask_vol as i64 - r.bid_vol as i64;
        if self.opts.pull > 0 { q.back = (if top { d } else { q.back.0 + d }, if bottom { d } else { q.back.1 + d }); }
        if r.h == b.h { q.touch.0 = r.ts; }
        if r.l == b.l { q.touch.1 = r.ts; }
        q.rough |= r.h > r.l;
        if d != 0 { q.sold = d < 0; }
        q.near = r.near;
        if d != 0 { self.side = Some(d > 0); }
        if !self.opts.full { return; }
        if top || bottom { self.pull.clear(); }
        if r.h == r.l {
            let bid = r.bid_vol.min(r.vol) as u32;
            return self.at_price(r.c, bid, r.vol as u32 - bid, r.trades);
        }
        let (st, mid) = (self.vap_step, r.c.div_euclid(self.vap_step));
        let (lo, hi) = (r.l.div_euclid(st), r.h.div_euclid(st));
        let skip = (hi - lo) / 400 + 1;
        let (lo, hi) = (lo - (lo - mid) % skip, hi - (hi - mid) % skip);
        let n = ((hi - lo) / skip + 1) as u64;
        let bid = if r.bid_vol + r.ask_vol == r.vol { r.bid_vol } else { r.vol / 2 };
        let share = |total: u64, k: u64| (total / n + u64::from(k < total % n)) as u32;
        for i in 0..n as i64 {
            let t = lo + i * skip;
            let (d, side) = (((t - mid) / skip).unsigned_abs(), ((mid - lo) / skip).min((hi - mid) / skip) as u64);
            let k = if d <= side { d * 2 - u64::from(t > mid) } else { side + d };
            self.at_price(t * st, share(bid, k), share(r.vol - bid, k), share(r.trades as u64, k));
        }
    }

    fn take(&mut self, r: &Bar) {
        let Some(min) = self.opts.takes else { return };
        self.takes.resize_with(self.bars.len(), Vec::new);
        if r.h > r.l || r.trades > 1 || r.vol == 0 { self.run = None; return; }
        let (buy, px, join) = (r.ask_vol >= r.bid_vol, r.c as i32, self.opts.join);
        let (mut t, at, slot) = match self.run.take().filter(|x| x.0.buy == buy && r.ts >= x.1 && r.ts - x.1 <= join) {
            Some((t, _, at, slot)) => (t, at, slot),
            None => (Take { ts: r.ts, buy, vol: 0, trades: 0, lo: px, hi: px, px, avg: 0.0 }, self.bars.len() - 1, None),
        };
        t.avg = (t.avg * t.vol as f64 + px as f64 * r.vol as f64) / (t.vol + r.vol) as f64;
        (t.vol, t.trades, t.lo, t.hi, t.px) = (t.vol + r.vol, t.trades + 1, t.lo.min(px), t.hi.max(px), px);
        let v = &mut self.takes[at];
        let slot = match slot {
            Some(k) => { v[k] = t; Some(k) }
            None => {
                let least = if v.len() < TAKES { None } else { v.iter().enumerate().min_by_key(|x| x.1.vol).map(|x| (x.0, x.1.vol)) };
                match least {
                    Some((k, s)) if s < min && s < t.vol => { v.remove(k); v.push(t); Some(v.len() - 1) }
                    Some(_) if t.vol < min => None,
                    _ => { v.push(t); Some(v.len() - 1) }
                }
            }
        };
        self.run = Some((t, r.ts, at, slot));
    }

    fn bucket(&self, lt: i64, day: i64, off: i64) -> Nanos {
        let start = match self.period {
            Period::Secs(s) if s >= 86_400 => {
                let n = s / 86_400;
                self.opts.sess.day_open(day.div_euclid(n) * n)
            }
            Period::Secs(s) if self.opts.new_at_session => {
                let o = self.opts.sess.day_open(day);
                o + (lt - o).div_euclid(s) * s
            }
            Period::Secs(s) => lt.div_euclid(s) * s,
            Period::Weeks => crate::time::week(day).1 * 86_400,
            Period::Months(n) => {
                let (y, m, _) = civil(day);
                let k = (y * 12 + m as i64 - 1).div_euclid(n) * n;
                af_core::store::days_from_civil(k.div_euclid(12), k.rem_euclid(12) as u32 + 1, 1) * 86_400
            }
            _ => lt,
        };
        (start - off) * SEC
    }

    pub fn push(&mut self, r: &Bar) -> bool {
        if !self.opts.zero && (r.o == 0 || r.h == 0 || r.l == 0 || r.c == 0) { return false; }
        let changed;
        let mut r = r;
        if r.vol < self.opts.vol_min || r.vol > self.opts.vol_max {
            if !self.opts.prices { return false; }
            changed = Bar { vol: 0, bid_vol: 0, ask_vol: 0, trades: 0, ..r.clone() };
            r = &changed;
        } else if self.opts.one && r.trades == 1 {
            let t = (r.ts, r.c, r.ask_vol >= r.bid_vol);
            if std::mem::replace(&mut self.trade, t) == t { changed = Bar { trades: 0, ..r.clone() }; r = &changed; }
        }
        if self.vap_step == 0 { self.vap_step = level(r.c); }
        let off = self.clock.off(r.ts);
        let lt = r.ts.div_euclid(SEC) + off;
        if !self.opts.sess.contains(lt) { return false; }
        let day = self.opts.sess.day(lt);
        let new_day = day != self.cur_day;
        self.cur_day = day;
        let n0 = self.bars.len();
        if self.period.is_time() {
            let ts = self.bucket(lt, day, off);
            if self.opts.empty { self.blank(ts); self.cur_day = day; }
            if self.bars.last().is_none_or(|b| b.ts < ts) { self.open(ts, r.o); }
            self.add(r);
            self.take(r);
            return self.bars.len() > n0;
        }
        let eve = self.opts.sess.is_evening(lt);
        let new = self.bars.is_empty() || (new_day || eve != self.eve) && self.opts.new_at_session;
        self.eve = eve;
        if r.h == r.l {
            self.trade(r, new);
            self.take(r);
        } else {
            let (a, b) = if r.c >= r.o { (r.l, r.h) } else { (r.h, r.l) };
            for (k, px) in [r.o, a, b, r.c].into_iter().enumerate() {
                let part = |v: u64| v / 4 + if k as u64 == 3 { v % 4 } else { 0 };
                self.trade(&Bar { ts: r.ts, o: px, h: px, l: px, c: px, vol: part(r.vol), bid_vol: part(r.bid_vol), ask_vol: part(r.ask_vol), trades: part(r.trades as u64) as u32, near: [0; 2] }, new && k == 0);
            }
        }
        self.bars.len() > n0
    }

    pub fn blank(&mut self, until: Nanos) {
        let (Period::Secs(s), Some(b)) = (self.period, self.bars.last()) else { return };
        if s >= 86_400 { return; }
        let (px, mut t) = (b.c, b.ts);
        for _ in 0..50_000 {
            t += s * SEC;
            if t >= until { return; }
            let off = self.clock.off(t);
            let lt = t.div_euclid(SEC) + off;
            if !self.opts.sess.contains(lt) || !self.opts.empty_weekend && matches!((lt.div_euclid(86_400) + 4).rem_euclid(7), 0 | 6) { continue; }
            self.cur_day = self.opts.sess.day(lt);
            let at = self.bucket(lt, self.cur_day, off);
            if self.bars.last().is_some_and(|b| b.ts < at) && at < until { self.open(at, px); }
        }
    }

    fn trade(&mut self, r: &Bar, start: bool) {
        let (px, ts) = (r.c, r.ts);
        let last = self.bars.last().cloned();
        if start { self.open(ts, px); }
        match self.period {
            Period::Volume(max) => {
                let mut left = r.clone();
                loop {
                    let have = self.bars.last().unwrap().vol;
                    if have >= max { self.open(ts, px); continue; }
                    let room = max - have;
                    if left.vol <= room || !self.opts.split { return self.add(&left); }
                    let bid = left.bid_vol.min(left.bid_vol * room / left.vol.max(1));
                    let trades = ((left.trades as u64 * room * 2 + left.vol.max(1) - 1) / (left.vol * 2).max(1)).min(left.trades as u64) as u32;
                    let part = Bar { vol: room, bid_vol: bid, ask_vol: room - bid, trades, ..left.clone() };
                    self.add(&part);
                    left.vol -= room;
                    left.trades -= trades;
                    left.bid_vol -= bid.min(left.bid_vol);
                    left.ask_vol -= (room - bid).min(left.ask_vol);
                }
            }
            Period::Trades(max) => {
                let mut left = r.clone();
                loop {
                    let have = self.bars.last().unwrap().trades;
                    if have >= max { self.open(ts, px); continue; }
                    let room = max - have;
                    if left.trades <= room || !self.opts.split { return self.add(&left); }
                    let share = |v: u64| (v as u128 * room as u128 / left.trades as u128) as u64;
                    let (bid, ask, vol) = (share(left.bid_vol), share(left.ask_vol), share(left.vol));
                    self.add(&Bar { vol, bid_vol: bid, ask_vol: ask, trades: room, ..left.clone() });
                    left = Bar { vol: left.vol - vol, bid_vol: left.bid_vol - bid, ask_vol: left.ask_vol - ask, trades: left.trades - room, ..left };
                }
            }
            Period::Delta(max) => {
                let split = self.opts.split && r.trades > 1;
                let mut left = r.clone();
                loop {
                    let b = self.bars.last().unwrap();
                    let (have, d) = (b.ask_vol as i64 - b.bid_vol as i64, left.ask_vol as i64 - left.bid_vol as i64);
                    if have.abs() >= max.max(1) { self.open(ts, px); continue; }
                    let room = max.max(1) - have * d.signum();
                    if d.abs() <= room || !split { return self.add(&left); }
                    let share = |v: u64| (v as u128 * room as u128 / d.unsigned_abs() as u128) as u64;
                    let (bid, ask) = if d > 0 { (share(left.bid_vol), share(left.bid_vol) + room as u64) } else { (share(left.ask_vol) + room as u64, share(left.ask_vol)) };
                    let (vol, trades) = ((bid + ask).min(left.vol), share(left.trades as u64) as _);
                    self.add(&Bar { vol, bid_vol: bid, ask_vol: ask, trades, ..left.clone() });
                    left = Bar { vol: left.vol - vol, bid_vol: left.bid_vol - bid, ask_vol: left.ask_vol - ask, trades: left.trades - trades, ..left };
                }
            }
            Period::Changes(max) => {
                if !start { self.changes += self.last_px.is_some_and(|p| p != px) as u32; }
                if self.changes >= max && !start { self.open(ts, px); }
                self.add(r);
            }
            Period::Range(n, kind) => self.range(r, n, kind, start),
            Period::Reversal(rev, min) => {
                let turn = last.is_some_and(|b| b.h - b.l >= min && (self.dir > 0 && b.h - px >= rev || self.dir < 0 && px - b.l >= rev));
                if turn { self.dir = -self.dir; }
                if turn && !start { self.open(ts, px); }
                self.add(r);
                if self.dir == 0 { self.dir = (px - self.bars.last().unwrap().o).signum() as i8; }
            }
            Period::Renko(n, trend, rev, kind) => { let (t, v) = renko_back(n, trend, rev, kind); self.renko(r, n, t, v, kind == 1, start) }
            Period::PnF(size, rev) => {
                let (down, up) = (|p: i64| p.div_euclid(size) * size, |p: i64| -(-p).div_euclid(size) * size);
                let b = self.bars.last().unwrap().clone();
                let (d, k) = (self.dir as i64, self.bars.len() - 1);
                if start {
                    self.dir = 0;
                    self.from = down(px + size / 2);
                } else if d == 0 {
                    if px != b.o { self.dir = if px < b.o { 1 } else { -1 }; }
                } else if d > 0 && px <= self.from.max(down(b.h)) - rev * size || d < 0 && px >= self.from.min(up(b.l)) + rev * size {
                    let end = self.brick[k][1];
                    self.open(ts, px);
                    self.dir = -self.dir;
                    self.from = if d < 0 { down(px) } else { up(px) };
                    self.brick[k + 1] = [end - d * size, 0];
                }
                self.add(r);
                let (b, k) = (self.bars.last().unwrap(), self.bars.len() - 1);
                let q = &mut self.brick[k];
                if start { *q = [self.from, self.from]; }
                q[1] = if self.dir < 0 { up(b.l).min(q[0]) } else { down(b.h).max(q[0]) };
            }
            _ => self.add(r),
        }
        self.last_px = Some(px);
    }

    fn shape(&mut self, h: Ticks, l: Ticks, c: Ticks) {
        let b = self.bars.last_mut().unwrap();
        (b.h, b.l, b.c) = (h, l, c);
    }

    fn range(&mut self, r: &Bar, n: i64, kind: u8, start: bool) {
        let (px, ts, chain) = (r.c, r.ts, kind > 3);
        let Some(at) = self.bars.len().checked_sub(1 + start as usize) else { self.free = true; return self.add(r) };
        let b = self.bars[at].clone();
        let over = px > b.l + n || px < b.h - n;
        if !(over || start || matches!(kind, 1 | 5) && b.h - b.l >= n) {
            if !self.free {
                let was = &self.bars[at - 1];
                let o = if px > was.h { Some(was.h + 1) } else if px < was.l { Some(was.l - 1) } else { None };
                if let Some(o) = o { self.bars[at].o = o; self.free = true; }
            }
            return self.add(r);
        }
        let mut end = b.clone();
        if kind != 2 && (over || start) {
            let up = px > b.l + n || !over && px > b.h;
            if over { if up { end.h = b.l + n } else { end.l = b.h - n } }
            let (low, high) = (b.c - end.l, end.h - b.c);
            end.c = if low < high || low == high && !up { end.l } else { end.h };
            let k = &mut self.bars[at];
            (k.h, k.l, k.c) = (end.h, end.l, end.c);
        }
        if !start { self.open(ts, px); }
        if !chain {
            self.free = kind == 2 || px > end.h || px < end.l || self.bars[at + 1].o != px;
            return self.add(r);
        }
        let mut o = end.c;
        self.add(r);
        loop {
            self.bars.last_mut().unwrap().o = o;
            let far = if px > o + n { o + n } else if px < o - n { o - n } else { break };
            self.shape(o.max(far), o.min(far), far);
            o = far;
            self.open(ts, px);
        }
        self.shape(o.max(px), o.min(px), px);
    }

    fn renko(&mut self, r: &Bar, n: i64, t: i64, rev: i64, aligned: bool, start: bool) {
        let p = r.c;
        let (t, rev) = (t.clamp(-n, n - 1), rev.clamp(1 - n, 4 * n));
        let (met, after, prior) = (matches!(self.opts.brick, 3 | 4), matches!(self.opts.brick, 6 | 7 | 9 | 10), matches!(self.opts.brick, 2 | 5 | 8 | 11));
        let whole = matches!(self.opts.brick, 0 | 3);
        let long = if matches!(self.opts.brick, 10 | 11) { (rev + n).max(1) } else { n };
        let mut w = self.wall;
        if start {
            w = Wall { u: 1, o: p, c: p + n, from: p, first: true, seek: aligned && p.rem_euclid(n) != 0, ..Wall::default() };
            self.add(r);
            return self.show(w);
        }
        if w.seek {
            self.add(r);
            if p.rem_euclid(n) == 0 { (w.seek, w.o, w.c, w.from) = (false, p, p + n, p); }
            return self.show(w);
        }
        if w.first && p <= w.o - n {
            (w.c, w.u, w.first) = (w.o - n, -1, false);
            w.full = p == w.c;
            if after && w.full { self.add(r); return self.show(w); }
        }
        let next = |c: Ticks, u: i64, len: i64| {
            let (mut o, mut k) = (c - u * t, 0);
            while (p - (o + u * len)) * u >= 0 { o += u * (len - t).max(1); k += 1; }
            (o, o + u * len, if k > 1 || k == 1 && t == 0 { o } else { c })
        };
        let past = |c: Ticks, u: i64| (p - c) * u > 0;
        let goes = |s: &mut Series, w: Wall, (o, c, from): (Ticks, Ticks, Ticks), u: i64| {
            s.close_brick(&w);
            s.open(r.ts, p);
            s.add(r);
            Wall { u, o, c, from, ..Wall::default() }
        };
        if (after || prior) && !w.first {
            let len = if w.back.is_some() || w.turned { long } else { n };
            if after && w.full {
                let turn = w.c - w.u * rev;
                if past(w.c, w.u) { w = goes(self, w, next(w.c, w.u, len), w.u); }
                else if (p - turn) * w.u <= 0 { let u = -w.u; w = goes(self, w, (turn, turn + u * n, turn), u); w.turned = true; }
                else { let (o, u) = (w.c - w.u * t, w.u); let b = (o, o + u * len, w.c); w = goes(self, w, b, u); }
                w.full = (p - w.c) * w.u >= 0;
                return self.show(w);
            }
            if past(w.c, w.u) { w = goes(self, w, next(w.c, w.u, len), w.u); return self.show(w); }
            if let Some(b) = w.back.filter(|b| past(b.1, -w.u)) {
                (w.o, w.c) = b;
                w = goes(self, w, next(b.1, -w.u, n), -w.u);
                return self.show(w);
            }
            let turn = w.from - w.u * rev;
            let (v, c) = (-w.u, turn - w.u * n);
            if w.back.is_none() && past(c, v) {
                self.turn_brick(&mut w, turn, c, v);
                if after { self.walk(r, &mut w, n, t, true, false); w.turned = false; } else { w = goes(self, w, next(c, v, long), v); }
                return self.show(w);
            }
            self.add(r);
            if after && w.back.is_some_and(|b| (p - b.1) * w.u <= 0) {
                (w.o, w.c) = w.back.take().unwrap();
                (w.u, w.full) = (-w.u, true);
            } else if after && p == w.c { w.full = true; }
            else if w.back.is_none() && (p - turn) * v >= 0 {
                w.back = Some((w.o, w.c));
                (w.o, w.c, w.u) = (turn, c, v);
                w.full = after && p == c;
            }
            return self.show(w);
        }
        if let Some((c, u)) = w.fresh.filter(|f| past(f.0, f.1)) {
            let (o, c, from) = next(c, u, n);
            w = Wall { u, o, c, from, back: Some((from - u * rev, from - u * rev - u * n)), ..Wall::default() };
            self.add(r);
            return self.show(w);
        }
        if past(w.c, w.u) || met && p == w.c { w = goes(self, w, next(w.c, w.u, n), w.u); return self.show(w); }
        if let Some(b) = w.back {
            if past(b.1, -w.u) || met && p == b.1 {
                (w.o, w.c) = b;
                w = goes(self, w, next(b.1, -w.u, n), -w.u);
                return self.show(w);
            }
            if p == b.1 {
                w = Wall { u: -w.u, o: b.0, c: b.1, from: w.from, full: true, ..Wall::default() };
                self.add(r);
                return self.show(w);
            }
        }
        let turn = if w.full { w.c } else { w.from } - w.u * rev;
        let (v, c) = (-w.u, turn - w.u * n);
        let over = past(c, v) || met && p == c;
        if !w.first && w.back.is_none() && w.fresh.is_none() && (past(turn, v) || p == turn && !w.full) && !(whole && w.full && !over && p != c) {
            if w.full && !over {
                let before = (w.c, w.u);
                w = goes(self, w, (turn, c, w.c), v);
                w.full = p == c;
                if w.full { let b = self.bars.last().unwrap(); let (h, l) = (b.h.max(turn), b.l.min(turn)); self.shape(h, l, p); } else { (w.fresh, w.flat) = (Some(before), true); }
                return self.show(w);
            }
            if over {
                if w.full {
                    self.close_brick(&w);
                    self.open(r.ts, c);
                    self.add(r);
                    self.shape(c.max(turn), c.min(turn), c);
                    w = Wall { u: v, o: turn, c, ..Wall::default() };
                    self.walk(r, &mut w, n, t, false, met);
                } else {
                    self.turn_brick(&mut w, turn, c, v);
                    self.walk(r, &mut w, n, t, true, met);
                }
                return self.show(w);
            }
            w.back = Some((w.o, w.c));
            (w.o, w.c, w.u) = (turn, c, v);
        }
        self.add(r);
        if p == w.c { w = Wall { full: true, first: false, fresh: None, back: None, flat: false, ..w }; }
        self.show(w);
    }
    fn close_brick(&mut self, w: &Wall) {
        if let Some(b) = self.brick.last_mut() { *b = [w.o, w.c]; }
    }
    fn turn_brick(&mut self, w: &mut Wall, o: Ticks, c: Ticks, u: i64) {
        *w = Wall { u, o, c, ..Wall::default() };
        let b = self.bars.last().unwrap();
        let (h, l) = if u > 0 { (c, b.l) } else { (b.h, c) };
        self.shape(h, l, c);
    }
    fn walk(&mut self, r: &Bar, w: &mut Wall, n: i64, t: i64, mut count: bool, met: bool) {
        let (p, u) = (r.c, w.u);
        loop {
            let from = w.c;
            self.close_brick(w);
            self.open(r.ts, from);
            if std::mem::take(&mut count) { self.add(r); }
            let c = from - u * t + u * n;
            *w = Wall { u, o: c - u * n, c, from, full: p == c, ..Wall::default() };
            let on = (p - c) * u > 0 || met && p == c;
            let to = if on { c } else { p };
            self.shape(from.max(to), from.min(to), to);
            if !on { return; }
        }
    }
    fn show(&mut self, w: Wall) {
        self.wall = w;
        let b = self.bars.last().unwrap();
        let q = if w.flat { [w.o, w.o] } else if w.full { [w.o, w.c] } else {
            let (o, c) = w.back.unwrap_or((w.o, w.c));
            [o, if c > o { b.h.max(o) } else { b.l.min(o) }]
        };
        *self.brick.last_mut().unwrap() = q;
    }

    pub fn from_days(period: Period, days: &[Bar], sundays: bool, weekend: bool) -> Series {
        let week = |b: &Bar| (b.ts.div_euclid(86_400 * SEC) + 4).rem_euclid(7);
        let mut v: Vec<Bar> = Vec::with_capacity(days.len());
        for (i, d) in days.iter().enumerate() {
            let next = days.get(i + 1).filter(|n| sundays && week(d) == 0 && n.ts - d.ts <= 86_400 * SEC);
            if next.is_some() || !weekend && matches!(week(d), 0 | 6) { continue; }
            let before = i.checked_sub(1).map(|k| &days[k]).filter(|p| sundays && week(p) == 0 && d.ts - p.ts <= 86_400 * SEC);
            v.push(before.map_or(d.clone(), |p| Bar { ts: d.ts, o: p.o, h: p.h.max(d.h), l: p.l.min(d.l), c: d.c, vol: p.vol + d.vol, bid_vol: p.bid_vol + d.bid_vol, ask_vol: p.ask_vol + d.ask_vol, trades: d.trades, near: [0; 2] }));
        }
        Self::from_daily(period, &v)
    }
    pub fn joined(&self, parts: &[(usize, usize, [Ticks; 4])]) -> Series {
        let mut s = Series::new(self.period, self.opts);
        s.vap_step = self.vap_step;
        for (a, z, [o, h, l, c]) in parts.iter().copied() {
            let sum = |f: &dyn Fn(&Bar) -> u64| self.bars[a..=z].iter().map(f).sum::<u64>();
            s.bars.push(Bar { ts: self.bars[a].ts, o, h, l, c, vol: sum(&|b| b.vol), bid_vol: sum(&|b| b.bid_vol), ask_vol: sum(&|b| b.ask_vol), trades: sum(&|b| b.trades as u64) as u32, near: [0; 2] });
            let mut v = vec![];
            for x in self.levels(a..z + 1).iter().flatten() { Self::level_add(&mut v, x.px, x.bid, x.ask, x.n); }
            if s.opts.full { s.vap.push(v); }
            let mut q = Inner::default();
            let mut d = [0i64; 3];
            for (b, i) in self.bars[a..=z].iter().zip(self.inner.get(a..=z).unwrap_or_default()) {
                (q.up, q.down, q.bid_n, q.ask_n) = (q.up + i.up, q.down + i.down, q.bid_n + i.bid_n, q.ask_n + i.ask_n);
                for (v, w, k, own) in [(&mut q.delta, i.delta, 0, b.ask_vol as i64 - b.bid_vol as i64), (&mut q.tick, i.tick, 1, i.up - i.down), (&mut q.count, i.count, 2, i.ask_n - i.bid_n)] { *v = (v.0.max(d[k] + w.0), v.1.min(d[k] + w.1)); d[k] += own; }
            }
            let end = self.inner.get(z).copied().unwrap_or_default();
            (q.touch, q.rough, q.sold, q.near) = (end.touch, true, end.sold, end.near);
            s.inner.push(q);
            if let (Some(x), Some(y)) = (self.brick.get(a), self.brick.get(z)) { s.brick.push([x[0], y[1]]); }
            s.day.push(self.day[a]);
            s.time.push(self.time[a]);
        }
        s
    }
    pub fn kagi(&self, percent: bool, amount: f64) -> Vec<(usize, usize, [Ticks; 4])> {
        let Some(b) = self.bars.first() else { return vec![] };
        let need = if percent { (b.c as f64 * amount / 100.0).round() } else { amount }.max(1.0);
        let mut v: Vec<(usize, Ticks, Ticks)> = vec![(0, b.c, b.c)];
        for (k, b) in self.bars.iter().enumerate().skip(1) {
            let l = v.last_mut().unwrap();
            let dir = (l.2 - l.1).signum();
            let back = (l.2 - b.c) * dir;
            if dir == 0 { if (b.c - l.1).abs() as f64 >= need { l.2 = b.c; } } else if back <= 0 { l.2 = b.c; } else if back as f64 >= need { let end = l.2; v.push((k, end, b.c)); }
        }
        (0..v.len()).map(|j| {
            let z = v.get(j + 1).map_or(self.bars.len(), |n| n.0) - 1;
            let c = self.bars[v[j].0..=z].iter().map(|b| b.c);
            (v[j].0, z, [v[j].1, c.clone().fold(v[j].1, i64::max), c.fold(v[j].1, i64::min), self.bars[z].c])
        }).collect()
    }
    pub fn line_break(&self, n: usize, short: bool, src: &dyn Fn(&Bar) -> Ticks) -> Vec<(usize, usize, [Ticks; 4])> {
        let mut v: Vec<(usize, usize, Ticks, Ticks, bool)> = vec![];
        let mut start = 0;
        for (k, b) in self.bars.iter().enumerate() {
            let c = src(b);
            let Some(l) = v.last() else { v.push((0, 0, b.o, c, c >= b.o)); start = 1; continue };
            let (up, row) = (l.4, v.iter().rev().take(n.max(2)).take_while(|x| x.4 == l.4).count());
            let far = if row >= n { v[v.len() - n].2 } else if !short { l.2 } else if row == 1 { self.bars[l.0].o } else { v[v.len() - row].2 };
            let sign = if up { 1 } else { -1 };
            let new = if (c - l.3) * sign > 0 { (l.3, up) } else if (c - far) * sign < 0 { (l.2, !up) } else { continue };
            v.push((start, k, new.0, c, new.1));
            start = k + 1;
        }
        if let (Some(l), Some(b)) = (v.last().copied(), self.bars.last()) { if start < self.bars.len() { v.push((start, self.bars.len() - 1, l.3, src(b), l.4)); } }
        v.into_iter().map(|(a, z, o, c, _)| { let q = &self.bars[a..=z]; (a, z, [o, q.iter().map(|b| b.h).max().unwrap(), q.iter().map(|b| b.l).min().unwrap(), c]) }).collect()
    }
    pub fn from_daily(period: Period, days: &[Bar]) -> Series {
        let mut s = Series::new(period, Opts { sess: Session { zone: crate::time::UTC, ..Default::default() }, ..Default::default() });
        for d in days { s.push(d); }
        if period != Period::Secs(86_400) {
            let mut k = 0;
            for d in days {
                while k + 1 < s.bars.len() && s.bars[k + 1].ts <= d.ts { k += 1; }
                if let Some(b) = s.bars.get_mut(k) { b.trades = d.trades; }
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn feed(p: Period, px: &[i64]) -> Series {
        let mut s = Series::new(p, Opts::default());
        for (i, x) in px.iter().enumerate() { s.push(&Bar::tick(i as i64 * SEC, *x, 1, false)); }
        s
    }
    #[test]
    fn bars_put_away_come_back_as_they_were() {
        for full in [true, false] {
            for (p, n) in [(Period::Secs(60), 900), (Period::Renko(2, 0, 4, 0), 40_000), (Period::Trades(7), 9000)] {
                let mut a = Series::new(p, Opts { full, ..Opts::default() });
                let mut x = 7u64;
                let mut px = 30_000i64;
                let mut all = vec![];
                for i in 0..n {
                    x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    px += (x >> 40) as i64 % 5 - 2;
                    let v = 1 + (x >> 50) % 90;
                    all.push(Bar { ts: i * 60_000_000_000, o: px, h: px + (x >> 60) as i64 % 3, l: px - 1, c: px, vol: v, bid_vol: v / 3, ask_vol: v - v / 3, trades: 1 + (x >> 61) as u32, near: [0; 2] });
                }
                let cut = all.len() - 150;
                for b in &all[..cut] { a.push(b); }
                let mut b = Series::new(p, Opts { full, ..Opts::default() });
                for t in &all[..cut] { b.push(t); }
                let was = b.memory().iter().sum::<usize>();
                let packed = b.pack().unwrap_or_else(|| panic!("{p:?}: {} bars", b.len()));
                assert!(b.len() == 2 && packed.bytes() * 2 < was, "{p:?}: {} of {was} bytes", packed.bytes());
                for t in &all[cut..] { a.push(t); b.push(t); }
                b.unpack(packed);
                let show = |s: &Series| format!("{:?}{:?}{:?}{:?}{:?}", s.bars, s.day, s.time, s.inner, s.vap);
                assert!(show(&a) == show(&b), "{p:?}, full {full}");
            }
        }
    }
    #[test]
    fn bars_are_the_same_without_their_inner_numbers() {
        let make = |full| {
            let mut s = Series::new(Period::Secs(60), Opts { full, ..Default::default() });
            for k in 0..500i64 { s.push(&Bar::tick(k * 7 * SEC, 100 + k % 13, 1 + (k % 5) as u32, k % 3 == 0)); }
            s.push(&Bar { ts: 4000 * SEC, o: 100, h: 120, l: 90, c: 95, vol: 50, bid_vol: 20, ask_vol: 30, trades: 9, near: [0; 2] });
            s
        };
        let (a, b) = (make(true), make(false));
        assert_eq!((&a.bars, &a.day, &a.time), (&b.bars, &b.day, &b.time));
        assert_eq!((a.vap.len(), a.inner.len(), b.vap.len(), b.inner.len()), (a.len(), a.len(), 0, 1));
        assert_eq!((a.levels(0..2).len(), b.levels(0..2).len()), (2, 0));
        let j = b.joined(&[(0, 1, [1, 2, 0, 1])]);
        assert_eq!((j.len(), j.vap.len(), j.bars[0].vol), (1, 0, a.bars[0].vol + a.bars[1].vol));
    }
    #[test]
    fn kagi_lines_and_line_breaks() {
        let s = feed(Period::Secs(1), &[100, 104, 103, 108, 104, 105, 101, 103, 109]);
        let k = s.kagi(false, 3.0);
        assert_eq!(k.iter().map(|x| (x.2[0], x.2[3])).collect::<Vec<_>>(), [(100, 108), (108, 103), (101, 109)]);
        let j = s.joined(&k);
        assert_eq!((j.len(), j.bars[1].vol, j.bars[0].ts, j.vap[1].len()), (3, 4, 0, 4));
        assert_eq!((j.bars.iter().map(|b| b.vol).sum::<u64>(), j.day.len(), j.inner.len()), (9, 3, 3));
        let s = feed(Period::Secs(1), &[10, 11, 12, 13, 11, 10, 9, 8, 9, 10, 11]);
        let b = |short: bool| s.line_break(3, short, &|b| b.c).iter().map(|x| (x.2[0], x.2[3])).collect::<Vec<_>>();
        assert_eq!(b(true), [(10, 10), (10, 11), (11, 12), (12, 13), (12, 9), (9, 8), (8, 11)]);
        assert_eq!(b(false), [(10, 10), (10, 11), (11, 12), (12, 13), (12, 9), (9, 8), (9, 10), (10, 11)]);
        let s = feed(Period::Secs(1), &[10, 11, 14, 12, 9, 12, 13, 12, 11]);
        assert_eq!(s.line_break(3, true, &|b| b.c).iter().map(|x| (x.2[0], x.2[3])).collect::<Vec<_>>(), [(10, 10), (10, 11), (11, 14), (11, 9), (11, 13), (11, 11)]);
    }
    #[test]
    fn the_last_touch_of_the_extremes() {
        let s = feed(Period::Secs(100), &[10, 12, 9, 12, 11, 9, 10]);
        assert_eq!((s.inner[0].touch, s.bars[0].h), ((3 * SEC, 5 * SEC), 12));
    }
    fn ohlc(s: &Series) -> Vec<(i64, i64, i64, i64)> {
        s.bars.iter().map(|b| (b.o, b.h, b.l, b.c)).collect()
    }

    #[test]
    fn minute_bars_and_volume_at_price() {
        let mut s = Series::new(Period::Secs(60), Opts::default());
        for (t, p, q, sell) in [(0, 100, 2, false), (30, 105, 1, false), (59, 98, 3, true), (60, 99, 1, true)] {
            s.push(&Bar::tick(t * SEC, p, q, sell));
        }
        assert_eq!(ohlc(&s), [(100, 105, 98, 98), (99, 99, 99, 99)]);
        assert_eq!((s.bars[0].vol, s.bars[0].bid_vol, s.bars[0].ask_vol, s.bars[1].ts), (6, 3, 3, 60 * SEC));
        assert_eq!(s.vap[0], [Lvl { px: 98, bid: 3, ask: 0, n: 1 }, Lvl { px: 100, bid: 0, ask: 2, n: 1 }, Lvl { px: 105, bid: 0, ask: 1, n: 1 }]);
    }

    #[test]
    fn inner_counts_of_a_bar() {
        let mut s = Series::new(Period::Secs(60), Opts::default());
        for (k, (p, q, sell)) in [(100, 2, false), (101, 5, true), (101, 1, true), (99, 4, false), (100, 3, false)].into_iter().enumerate() { s.push(&Bar::tick(k as i64 * SEC, p, q, sell)); }
        let q = s.inner[0];
        assert_eq!((q.up, q.down, q.bid_n, q.ask_n), (11, 4, 2, 3));
        assert_eq!((q.delta, q.tick, q.count), ((3, -4), (8, 2), (1, -1)));
        assert_eq!((q.back, &s.pull[..]), ((1, 7), &[Lvl { px: 99, bid: 0, ask: 4, n: 1 }, Lvl { px: 100, bid: 0, ask: 3, n: 1 }][..]));
        s.push(&Bar::tick(60 * SEC, 99, 7, true));
        assert_eq!((s.inner[1].down, s.inner[1].delta), (7, (-7, -7)));
    }

    #[test]
    fn volume_at_price_joins_ticks_and_loses_nothing() {
        for (vap, step) in [(1, 1), (5, 5), (0, 100)] {
            let mut s = Series::new(Period::Secs(60), Opts { vap, ..Default::default() });
            let r = Bar { ts: 0, o: 4_500_010, h: 4_507_999, l: 4_500_003, c: 4_501_234, vol: 7_777, bid_vol: 3_000, ask_vol: 4_777, trades: 99, near: [0; 2] };
            s.push(&r);
            s.push(&Bar::tick(1, 4_501_234, 5, true));
            let v = &s.vap[0];
            assert_eq!((s.vap_step, v.iter().map(|l| l.vol()).sum::<u32>(), v.iter().map(|l| l.bid).sum::<u32>()), (step, 7_782, 3_005));
            assert!(v.len() <= 420 && v.iter().all(|l| l.px as i64 % step == 0 && l.px as i64 >= r.l - step && l.px as i64 <= r.h), "{}", v.len());
        }
        assert_eq!([level(29_677), level(4_500_000), level(250_000)], [1, 100, 5]);
    }
    #[test]
    fn a_minute_record_is_spread_without_losing_volume() {
        let mut s = Series::new(Period::Secs(300), Opts::default());
        s.push(&Bar { ts: 0, o: 10, h: 14, l: 10, c: 12, vol: 103, bid_vol: 50, ask_vol: 53, trades: 7, near: [0; 2] });
        let v = &s.vap[0];
        assert_eq!((v.len(), v.iter().map(|l| l.vol()).sum::<u32>(), v.iter().map(|l| l.bid).sum::<u32>(), v.iter().map(|l| l.n).sum::<u32>()), (5, 103, 50, 7));
    }

    #[test]
    fn trade_bars_split_records_of_many_trades() {
        let mut s = Series::new(Period::Trades(500), Opts::default());
        s.push(&Bar { trades: 1200, ..Bar::tick(1, 100, 2401, false) });
        assert_eq!(s.bars.iter().map(|b| b.trades).collect::<Vec<_>>(), [500, 500, 200]);
        assert_eq!((s.bars.iter().map(|b| b.vol).sum::<u64>(), s.bars.iter().map(|b| b.ask_vol).sum::<u64>()), (2401, 2401));
    }
    #[test]
    fn delta_bars_split_records_of_many_trades() {
        let mut s = Series::new(Period::Delta(50), Opts::default());
        let rec = |bid, ask| Bar { vol: bid + ask, bid_vol: bid, ask_vol: ask, trades: 9, ..Bar::tick(1, 100, 1, false) };
        for r in [rec(30, 160), rec(200, 7), rec(5, 5)] { s.push(&r); }
        let delta: Vec<i64> = s.bars.iter().map(|b| b.ask_vol as i64 - b.bid_vol as i64).collect();
        assert_eq!(delta, [50, 50, -50, -50, -50, -13]);
        assert_eq!((s.bars.iter().map(|b| b.vol).sum::<u64>(), s.bars.iter().map(|b| b.trades).sum::<u32>()), (407, 27));
    }
    #[test]
    fn volume_bars_split_large_trades() {
        let mut s = Series::new(Period::Volume(10), Opts::default());
        s.push(&Bar::tick(0, 100, 4, false));
        s.push(&Bar::tick(1, 101, 23, true));
        assert_eq!(s.bars.iter().map(|b| b.vol).collect::<Vec<_>>(), [10, 10, 7]);
        assert_eq!(s.bars.iter().map(|b| b.bid_vol).sum::<u64>(), 23);
    }



    #[test]
    fn gaps_and_empty_time_are_filled_on_request() {
        let recs = [(0, 100), (60, 110), (400, 90), (86_400, 80)].map(|(t, p)| Bar::tick(t * SEC, p, 1, false));
        let make = |gap, empty| { let mut s = Series::new(Period::Secs(60), Opts { gap, empty, empty_weekend: true, ..Default::default() }); for r in &recs { s.push(r); } s };
        assert_eq!(ohlc(&make(1, false))[1..], [(100, 110, 100, 110), (110, 110, 90, 90), (90, 90, 80, 80)]);
        assert_eq!((make(2, false).bars[1].o, make(2, false).bars[3].o, make(3, false).bars[1].o, make(3, false).bars[3].o), (110, 90, 100, 80));
        let s = make(0, true);
        assert_eq!((s.len(), s.bars[3].trades, s.bars[3].c, s.bars[6].c, s.bars[1440].ts), (1441, 0, 110, 90, 86_400 * SEC));
    }

    #[test]
    fn left_out_trades_may_move_the_price_and_parts_of_one_trade_count_once() {
        let recs = [(0, 100, 5, false), (0, 100, 3, false), (1, 120, 500, false), (2, 101, 1, true)].map(|(t, p, q, sell)| Bar::tick(t * SEC, p, q, sell));
        let make = |o: Opts| { let mut s = Series::new(Period::Secs(60), o); for r in &recs { s.push(r); } s.bars[0].clone() };
        let b = make(Opts { vol_max: 100, ..Default::default() });
        assert_eq!((b.h, b.vol, b.trades), (101, 9, 3));
        let b = make(Opts { vol_max: 100, prices: true, one: true, ..Default::default() });
        assert_eq!((b.h, b.vol, b.trades), (120, 9, 2));
    }

    #[test]
    fn sundays_join_mondays() {
        let d = |n: i64, o, h, l, c| Bar { ts: n * 86_400 * SEC, o, h, l, c, vol: 10, bid_vol: 0, ask_vol: 0, trades: 1, near: [0; 2] };
        let v = [d(1, 5, 6, 4, 5), d(3, 7, 9, 6, 8), d(4, 8, 8, 2, 3)];
        assert_eq!(ohlc(&Series::from_days(Period::Secs(86_400), &v, true, true)), [(5, 6, 4, 5), (7, 9, 2, 3)]);
        assert_eq!(ohlc(&Series::from_days(Period::Secs(86_400), &v, false, false)), [(5, 6, 4, 5), (8, 8, 2, 3)]);
        assert_eq!(Series::from_days(Period::Secs(86_400), &v, false, true).len(), 3);
    }


    #[test]
    fn a_renko_chart_gets_bricks_and_every_preset_parses() {
        assert_eq!((fit_draw(10, 1), fit_draw(12, 18), fit_draw(17, 1), fit_draw(17, 15), fit_draw(3, 17), fit_draw(0, 2)), (17, 18, 16, 15, 1, 2));
        for ty in 0..TYPES.len() { assert!(presets(ty).iter().all(|p| Period::parse(ty, p).is_some() && p.split('-').count() == parts(ty).split(['-']).count()), "{ty}"); }
    }



    const RUN: [i64; 16] = [100, 104, 105, 109, 107, 103, 99, 102, 95, 96, 110, 111, 107, 106, 120, 113];
    #[test]
    fn range_bar_kinds() {
        let bars = |kind| ohlc(&feed(Period::Range(4, kind), &RUN));
        assert_eq!(bars(0), [(100, 104, 100, 104), (105, 109, 105, 105), (103, 103, 99, 103), (95, 99, 95, 95), (110, 111, 107, 107), (106, 110, 106, 106), (120, 120, 116, 120), (113, 113, 113, 113)]);
        assert_eq!(bars(1), [(100, 104, 100, 104), (105, 109, 105, 109), (104, 107, 103, 103), (99, 102, 98, 102), (95, 99, 95, 95), (110, 111, 107, 107), (106, 110, 106, 106), (120, 120, 116, 120), (113, 113, 113, 113)]);
        assert_eq!(bars(2), [(100, 104, 100, 104), (105, 109, 105, 107), (103, 103, 99, 102), (95, 96, 95, 96), (110, 111, 107, 107), (106, 106, 106, 106), (120, 120, 120, 120), (113, 113, 113, 113)]);
        assert_eq!(bars(3), bars(0));
        assert_eq!(bars(4)[..5], [(100, 104, 100, 104), (104, 108, 104, 104), (104, 108, 104, 108), (108, 109, 105, 105), (105, 105, 101, 101)]);
        let full = feed(Period::Range(4, 4), &[100, 112]);
        assert_eq!(full.bars.iter().map(|b| (b.o, b.c, b.vol)).collect::<Vec<_>>(), [(100, 100, 1), (100, 104, 1), (104, 108, 0), (108, 112, 0)]);
        assert_eq!((bars(4).len(), bars(5).len()), (19, 20));
    }
    fn renko(p: Period, brick: u8, px: &[i64]) -> Vec<(i64, i64, i64, i64, i64, i64)> {
        let mut s = Series::new(p, Opts { brick, ..Default::default() });
        for (i, x) in px.iter().enumerate() { s.push(&Bar::tick(i as i64 * SEC, *x, 1, false)); }
        assert_eq!((s.brick.len(), s.bars.iter().map(|b| b.vol).sum::<u64>()), (s.len(), px.len() as u64));
        let mut v: Vec<_> = s.bars.iter().zip(&s.brick).map(|(b, q)| (b.o, b.h, b.l, b.c, q[0], q[1])).collect();
        v.pop();
        v
    }
    #[test]
    fn renko_ends_and_turns_as_chosen() {
        let plain = Period::Renko(4, 0, 0, 0);
        let px = [100, 104, 105, 108, 106, 103, 102, 106, 109, 107, 104, 103, 99];
        assert_eq!(renko(plain, 0, &px), [(100, 104, 100, 104, 100, 104), (105, 108, 102, 106, 104, 108), (109, 109, 103, 103, 104, 100)]);
        assert_eq!(renko(plain, 1, &px), [(100, 104, 100, 104, 100, 104), (105, 108, 105, 106, 104, 108), (103, 109, 102, 103, 104, 100)]);
        assert_eq!(renko(plain, 2, &px), [(100, 104, 100, 104, 100, 104), (105, 108, 102, 106, 104, 108), (109, 109, 103, 103, 104, 100)]);
        assert_eq!(renko(plain, 3, &px), [(100, 100, 100, 100, 100, 104), (104, 105, 104, 105, 104, 108), (108, 109, 102, 103, 104, 100)]);
        assert_eq!(renko(plain, 6, &px), [(100, 104, 100, 104, 100, 104), (105, 108, 105, 108, 104, 108), (106, 109, 102, 103, 104, 100)]);
        let mut z = 5u64;
        let walk: Vec<i64> = (0..4000).scan(1000i64, |p, _| { z = z.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); *p += ((z >> 33) % 5) as i64 - 2; Some(*p) }).collect();
        for brick in 0..12 { for p in [plain, Period::Renko(8, 3, 2, 0), Period::Renko(8, 6, 10, 2), Period::Renko(5, -2, 7, 1)] {
            let v = renko(p, brick, &walk);
            assert!(v.len() > 20 && v.len() < 4000 && v.iter().all(|b| b.1 >= b.0.max(b.3) && b.2 <= b.0.min(b.3)), "{brick} {p:?} {}", v.len());
        } }
    }
    #[test]
    fn flex_renko_numbers_are_offsets_of_the_next_open() {
        assert_eq!(renko(Period::Renko(4, 1, 1, 0), 1, &RUN), [(100, 104, 100, 104, 100, 104), (105, 105, 105, 105, 103, 107), (109, 109, 103, 103, 104, 100), (99, 102, 99, 102, 101, 97), (95, 104, 95, 104, 100, 104), (104, 107, 104, 107, 103, 107), (107, 110, 107, 110, 106, 110), (111, 111, 106, 106, 109, 113)]);
        assert_eq!(renko(Period::Renko(4, 3, 7, 2), 1, &RUN), [(100, 104, 100, 104, 100, 104), (105, 105, 105, 105, 103, 107), (109, 109, 103, 103, 104, 100), (99, 102, 99, 102, 101, 97), (95, 104, 95, 104, 100, 104), (104, 107, 104, 107, 103, 107), (107, 110, 107, 110, 106, 110), (111, 111, 106, 106, 109, 113)]);
        assert_eq!(Period::parse(10, "4"), Some(Period::Renko(4, 0, 0, 0)));
        assert_eq!(Period::parse(12, "4-1-1").unwrap().name(), "4-1-1 Flex Renko");
    }
    #[test]
    fn aligned_bricks_begin_at_a_multiple() {
        let v = renko(Period::Renko(4, 0, 0, 1), 1, &[101, 103, 102, 104, 106, 109, 113]);
        assert_eq!(v, [(101, 106, 101, 106, 104, 108), (109, 109, 109, 109, 108, 112)]);
    }
    #[test]
    fn reversal_and_point_and_figure_turn() {
        assert_eq!(ohlc(&feed(Period::Reversal(3, 0), &RUN)), [(100, 109, 100, 107), (103, 103, 99, 99), (102, 102, 102, 102), (95, 96, 95, 96), (110, 111, 110, 111), (107, 107, 106, 106), (120, 120, 120, 120), (113, 113, 113, 113)]);
        let p = feed(Period::PnF(2, 3), &RUN);
        assert_eq!(ohlc(&p), [(100, 105, 100, 105), (109, 109, 103, 103), (99, 102, 95, 96), (110, 120, 106, 120), (113, 113, 113, 113)]);
        assert_eq!(p.brick[1..], [[102, 108], [106, 96], [98, 120], [118, 114]]);
    }
    #[test]
    fn the_evening_session_begins_with_a_new_bar() {
        let mut o = Opts::default();
        (o.sess.start, o.sess.end, o.sess.eve) = (9 * 3600, 17 * 3600 - 1, Some((18 * 3600, 9 * 3600 - 1)));
        let mut s = Series::new(Period::Volume(1000), o);
        for h in [1, 8, 10, 12, 18, 20, 33, 34] { s.push(&Bar::tick(h * 3600 * SEC, 100, 1, false)); }
        assert_eq!(s.bars.iter().map(|b| (b.ts / 3600 / SEC, b.vol)).collect::<Vec<_>>(), [(1, 2), (10, 2), (18, 2), (33, 2)]);
    }
    #[test]
    fn sessions_and_calendar_periods() {
        let mut o = Opts::default();
        o.sess = Session { zone: 5, start: 17 * 3600, end: 16 * 3600 - 1, eve: None, weekend: 3 };
        let mut s = Series::new(Period::Secs(86_400), o);
        for h in [22 * 3600 - 1, 23 * 3600, 47 * 3600 - 7200] { s.push(&Bar::tick(h * SEC, 10, 1, false)); }
        assert_eq!((s.len(), s.day.clone(), s.bars[1].ts), (2, vec![0, 1], 23 * 3600 * SEC));
        let days: Vec<Bar> = (0..70).map(|d| Bar::tick(d * 86_400 * SEC, 100 + d, 5, false)).collect();
        let w = Series::from_daily(Period::Weeks, &days);
        assert_eq!(w.bars[1].ts, 4 * 86_400 * SEC);
        let m = Series::from_daily(Period::Months(1), &days);
        assert_eq!((m.len(), m.bars[1].ts, m.bars[0].vol), (3, 31 * 86_400 * SEC, 155));
    }

    #[test]
    fn trades_of_one_moment_and_side_are_one_order() {
        let make = |takes, join| Series::new(Period::Secs(60), Opts { takes, join, ..Default::default() });
        let recs = [(0, 100, 2, false), (0, 101, 3, false), (0, 99, 4, true), (5, 99, 1, true), (SEC, 99, 7, true), (60 * SEC, 98, 9, true)].map(|(t, p, q, sell)| Bar::tick(t, p, q, sell));
        let mut s = make(Some(3), 0);
        for r in &recs { s.push(r); }
        let v: Vec<_> = s.takes.iter().map(|b| b.iter().map(|t| (t.buy, t.vol, t.trades, t.lo, t.hi, t.px)).collect::<Vec<_>>()).collect();
        assert_eq!(v, [vec![(true, 5, 2, 100, 101, 101), (false, 4, 1, 99, 99, 99), (false, 1, 1, 99, 99, 99), (false, 7, 1, 99, 99, 99)], vec![(false, 9, 1, 98, 98, 98)]]);
        assert_eq!(s.takes[0][0].avg, 100.6);
        let mut s = make(Some(3), 60 * SEC);
        for r in &recs { s.push(r); }
        assert_eq!((s.takes[0].len(), s.takes[0][1].vol, s.takes[1].len()), (2, 21, 0));
        for (min, n) in [(u64::MAX, TAKES), (61, 40)] {
            let mut s = make(Some(min), 0);
            for k in 0..100u32 { s.push(&Bar::tick(k as i64 * 1000, 100, 1 + k * 37 % 100, k % 2 == 0)); }
            let v = &s.takes[0];
            assert!(v.len() == n && v.iter().all(|t| t.vol > 100 - n as u64) && v.windows(2).all(|w| w[0].ts < w[1].ts), "{v:?}");
            s.push(&Bar { trades: 5, vol: 5000, ask_vol: 5000, ..Bar::tick(SEC, 100, 1, false) });
            assert!(s.takes[0].iter().all(|t| t.vol <= 100));
        }
        let mut s = make(None, 0);
        s.push(&recs[0]);
        assert!(s.takes.is_empty());
    }

    #[test]
    fn settings_text() {
        assert_eq!(Period::parse(0, "0-5-0"), Some(Period::Secs(300)));
        assert_eq!(Period::parse(0, "1-0-0").unwrap().name(), "Daily");
        assert_eq!(Period::parse(12, "8-2-4"), Some(Period::Renko(8, 2, 4, 0)));
        assert_eq!(Period::parse(1, "x"), None);
        assert_eq!(Period::parse(0, "0-0-0"), None);
    }
}
