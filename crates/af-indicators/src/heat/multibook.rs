
use std::collections::{BTreeMap, VecDeque};

type Levels = [BTreeMap<i32, i64>; 2];

fn side(is_bid: bool) -> usize {
    usize::from(!is_bid)
}

fn size_at(book: &Levels, is_bid: bool, price: i32) -> i64 {
    book[side(is_bid)].get(&price).copied().unwrap_or(0)
}

fn put(book: &mut Levels, is_bid: bool, price: i32, size: i64) {
    if size == 0 {
        book[side(is_bid)].remove(&price);
    } else {
        book[side(is_bid)].insert(price, size);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub is_bid: bool,
    pub price: i32,
    pub size: i64,
}

struct Source {
    pips: f64,
    size_factor: i64,
    book: Levels,
}

pub struct Multibook {
    pips: f64,
    size_divisor: i64,
    sources: Vec<Source>,
    visible: Levels,
    hidden: Levels,
}

fn round_price(pips: f64, price: i32, merged_pips: f64) -> i32 {
    let v = (pips * f64::from(price) / merged_pips + 0.5).floor();
    if v >= 2_147_483_647.0 {
        1_073_741_823
    } else if v <= -2_147_483_648.0 {
        -1_073_741_824
    } else {
        v as i32
    }
}

impl Multibook {
    pub fn new(pips: f64, size_granularity: f64) -> Self {
        Self {
            pips,
            size_divisor: ((1_000_000.0 / size_granularity + 0.5).floor() as i64).max(1),
            sources: Vec::new(),
            visible: Default::default(),
            hidden: Default::default(),
        }
    }

    pub fn add_source(&mut self, pips: f64, size_multiplier: f64) -> usize {
        let size_factor = (1_000_000.0 / size_multiplier + 0.5).floor() as i64;
        self.sources.push(Source { pips, size_factor, book: Default::default() });
        self.sources.len() - 1
    }

    pub fn shown_size(&self, size: i64) -> i32 {
        (size / self.size_divisor).min(1_000_000_000) as i32
    }

    pub fn visible(&self, is_bid: bool) -> &BTreeMap<i32, i64> {
        &self.visible[side(is_bid)]
    }

    pub fn hidden(&self) -> &[BTreeMap<i32, i64>; 2] {
        &self.hidden
    }

    pub fn trade(&self, source: usize, price: f64, size: i32) -> (f64, i32) {
        let s = &self.sources[source];
        (price * s.pips / self.pips, self.shown_size(i64::from(size) * s.size_factor))
    }

    pub fn depth(&mut self, source: usize, is_bid: bool, price: i32, size: i32) -> Result<Vec<Change>, &'static str> {
        let s = &mut self.sources[source];
        let scaled = i64::from(size) * s.size_factor;
        let delta = scaled - size_at(&s.book, is_bid, price);
        put(&mut s.book, is_bid, price, scaled);
        let merged = round_price(s.pips, price, self.pips);
        self.apply(is_bid, merged, delta)
    }

    pub fn seed(&mut self, source: usize, is_bid: bool, price: i32, size: i32) {
        let s = &mut self.sources[source];
        put(&mut s.book, is_bid, price, i64::from(size) * s.size_factor);
    }

    pub fn rebuild(&mut self) -> Result<(), &'static str> {
        self.visible = Default::default();
        self.hidden = Default::default();
        for i in 0..self.sources.len() {
            for is_bid in [true, false] {
                let book = &self.sources[i].book[side(is_bid)];
                let mut levels: Vec<(i32, i64)> = book.iter().map(|(&p, &s)| (p, s)).collect();
                if is_bid {
                    levels.reverse();
                }
                for (price, size) in levels {
                    let merged = round_price(self.sources[i].pips, price, self.pips);
                    self.apply(is_bid, merged, size)?;
                }
            }
        }
        Ok(())
    }

    fn crosses(&self, is_bid: bool, price: i32) -> bool {
        let best = |s: &Source, bid: bool| {
            let book = &s.book[side(bid)];
            let raw = if bid { book.keys().next_back() } else { book.keys().next() };
            round_price(s.pips, raw.copied().unwrap_or(i32::MAX), self.pips)
        };
        if is_bid {
            self.sources.iter().map(|s| best(s, false)).min().is_some_and(|ask| price >= ask)
        } else {
            self.sources.iter().map(|s| best(s, true)).max().is_some_and(|bid| price <= bid)
        }
    }

    fn apply(&mut self, is_bid: bool, price: i32, delta: i64) -> Result<Vec<Change>, &'static str> {
        let changes = if !self.crosses(is_bid, price) {
            vec![self.add_visible(is_bid, price, delta)?]
        } else if delta >= 0 {
            self.cross(is_bid, price, delta)?
        } else {
            self.roll_back(is_bid, price, -delta)?
        };
        if changes.len() <= 1 {
            return Ok(changes);
        }
        let mut last: BTreeMap<(bool, i32), Change> = BTreeMap::new();
        for c in changes {
            last.insert((!c.is_bid, c.price), c);
        }
        let mut out: Vec<Change> = last.into_values().collect();
        out.sort_by_key(|c| c.size);
        Ok(out)
    }

    fn add_visible(&mut self, is_bid: bool, price: i32, delta: i64) -> Result<Change, &'static str> {
        let size = delta + size_at(&self.visible, is_bid, price);
        if size < 0 {
            return Err("newSize must be non negative");
        }
        put(&mut self.visible, is_bid, price, size);
        Ok(Change { is_bid, price, size })
    }

    fn add_hidden(&mut self, is_bid: bool, price: i32, delta: i64) -> Result<(), &'static str> {
        let size = delta + size_at(&self.hidden, is_bid, price);
        if size < 0 {
            return Err("newSize must be non negative");
        }
        put(&mut self.hidden, is_bid, price, size);
        Ok(())
    }

    fn cross(&mut self, is_bid: bool, price: i32, mut delta: i64) -> Result<Vec<Change>, &'static str> {
        let mut out = Vec::new();
        if delta == 0 {
            return Ok(out);
        }
        let worse: Vec<(i32, i64)> = if is_bid {
            self.hidden[0].range(..price).map(|(&p, &s)| (p, s)).collect()
        } else {
            self.hidden[1].range((std::ops::Bound::Excluded(price), std::ops::Bound::Unbounded)).rev().map(|(&p, &s)| (p, s)).collect()
        };
        let mut taken = 0;
        let mut released = Vec::new();
        for (p, size) in worse {
            if taken == delta {
                break;
            }
            let take = size.min(delta - taken);
            released.push(Change { is_bid, price: p, size: size - take });
            taken += take;
        }
        delta -= taken;
        if delta != 0 {
            for c in self.match_opposite(is_bid, price, delta)? {
                put(&mut self.visible, c.is_bid, c.price, c.size);
                out.push(c);
            }
        }
        for c in released {
            let freed = size_at(&self.hidden, c.is_bid, c.price) - c.size;
            put(&mut self.hidden, c.is_bid, c.price, c.size);
            for r in self.cross(c.is_bid, c.price, freed)? {
                put(&mut self.visible, r.is_bid, r.price, r.size);
                out.push(r);
            }
        }
        let held = taken + size_at(&self.hidden, is_bid, price);
        put(&mut self.hidden, is_bid, price, held);
        Ok(out)
    }

    fn match_opposite(&mut self, is_bid: bool, price: i32, mut delta: i64) -> Result<Vec<Change>, &'static str> {
        let reach: Vec<(i32, i64)> = if is_bid {
            self.visible[1].range(..=price).map(|(&p, &s)| (p, s)).collect()
        } else {
            self.visible[0].range(price..).rev().map(|(&p, &s)| (p, s)).collect()
        };
        let mut out = Vec::new();
        for (p, size) in reach {
            if delta == 0 {
                break;
            }
            let matched = size.min(delta);
            out.push(Change { is_bid: !is_bid, price: p, size: size - matched });
            self.add_hidden(is_bid, price, matched)?;
            self.add_hidden(!is_bid, p, matched)?;
            delta -= matched;
        }
        if delta != 0 {
            out.push(self.add_visible(is_bid, price, delta)?);
        }
        Ok(out)
    }

    fn roll_back(&mut self, is_bid: bool, price: i32, mut delta: i64) -> Result<Vec<Change>, &'static str> {
        let shown = size_at(&self.visible, is_bid, price);
        let size = (shown - delta).max(0);
        delta -= shown.min(delta);
        put(&mut self.visible, is_bid, price, size);
        let mut out = vec![Change { is_bid, price, size }];
        if delta == 0 {
            return Ok(out);
        }
        self.add_hidden(is_bid, price, -delta)?;
        let other = &self.hidden[side(!is_bid)];
        let held: Vec<(i32, i64)> = if is_bid {
            other.iter().rev().map(|(&p, &s)| (p, s)).collect()
        } else {
            other.iter().map(|(&p, &s)| (p, s)).collect()
        };
        let mut back = VecDeque::new();
        for (p, size) in held {
            if delta == 0 {
                break;
            }
            let take = size.min(delta);
            back.push_front(Change { is_bid: !is_bid, price: p, size: size - take });
            delta -= take;
        }
        for c in back {
            let freed = size_at(&self.hidden, c.is_bid, c.price) - c.size;
            put(&mut self.hidden, c.is_bid, c.price, c.size);
            for r in self.match_opposite(c.is_bid, c.price, freed)? {
                put(&mut self.visible, r.is_bid, r.price, r.size);
                out.push(r);
            }
        }
        Ok(out)
    }
}
