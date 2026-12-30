use crate::types::*;
use std::collections::BTreeMap;

// A block of a closed day: every bit is predicted from the state of the book and coded with the probability it had so far.

#[derive(Clone, Copy)]
struct Bit(u16, u16);
impl Bit {
    fn p(self) -> u32 { ((self.0 as u32 + self.1 as u32) >> 1).clamp(32, 65_503) }
    fn learn(&mut self, b: bool) {
        if b { self.0 += (65_535 - self.0) >> 4; self.1 += (65_535 - self.1) >> 7; } else { self.0 -= self.0 >> 4; self.1 -= self.1 >> 7; }
    }
}

trait Coder {
    fn bit(&mut self, m: &mut Bit, b: bool) -> bool;
    fn raw(&mut self, n: u32, v: u64) -> u64;
}
struct Enc { lo: u32, hi: u32, out: Vec<u8> }
struct Dec { lo: u32, hi: u32, x: u32, d: std::vec::IntoIter<u8> }
fn middle(lo: u32, hi: u32, p: u32) -> u32 { lo + ((hi - lo) as u64 * p as u64 >> 16) as u32 }
impl Enc {
    fn put(&mut self, p: u32, b: bool) {
        let mid = middle(self.lo, self.hi, p);
        if b { self.hi = mid } else { self.lo = mid + 1 }
        while (self.lo ^ self.hi) >> 24 == 0 { self.out.push((self.hi >> 24) as u8); self.lo <<= 8; self.hi = self.hi << 8 | 255; }
    }
}
impl Coder for Enc {
    fn bit(&mut self, m: &mut Bit, b: bool) -> bool { self.put(m.p(), b); m.learn(b); b }
    fn raw(&mut self, n: u32, v: u64) -> u64 { for k in (0..n).rev() { self.put(1 << 15, v >> k & 1 == 1); } v }
}
impl Dec {
    fn get(&mut self, p: u32) -> bool {
        let mid = middle(self.lo, self.hi, p);
        let b = self.x <= mid;
        if b { self.hi = mid } else { self.lo = mid + 1 }
        while (self.lo ^ self.hi) >> 24 == 0 { self.lo <<= 8; self.hi = self.hi << 8 | 255; self.x = self.x << 8 | self.d.next().unwrap_or(0) as u32; }
        b
    }
}
impl Coder for Dec {
    fn bit(&mut self, m: &mut Bit, _: bool) -> bool { let b = self.get(m.p()); m.learn(b); b }
    fn raw(&mut self, n: u32, _: u64) -> u64 { (0..n).fold(0, |v, _| v << 1 | self.get(1 << 15) as u64) }
}

const LOW: usize = 6;
struct Num { len: Vec<[Bit; 128]>, top: Vec<[[Bit; 1 << LOW]; 65]> }
impl Num {
    fn new(n: usize) -> Num { Num { len: vec![[Bit(1 << 15, 1 << 15); 128]; n], top: vec![[[Bit(1 << 15, 1 << 15); 1 << LOW]; 65]; n] } }
    fn code(&mut self, c: &mut impl Coder, ctx: usize, v: u64) -> u64 {
        let want = 64 - v.leading_zeros() as usize;
        let mut n = 1;
        for k in (0..7).rev() { n = n << 1 | c.bit(&mut self.len[ctx][n], want >> k & 1 == 1) as usize; }
        let len = (n & 127).min(64);
        if len < 2 { return len as u64; }
        let (mut out, mut left, mut at) = (1u64, len as u32 - 1, 1);
        while left > 0 && at < 1 << LOW {
            left -= 1;
            let b = c.bit(&mut self.top[ctx][len][at], v >> left & 1 == 1) as u64;
            (out, at) = (out << 1 | b, at << 1 | b as usize);
        }
        if left > 0 { out = out << left | c.raw(left, v & ((1 << left) - 1)); }
        out
    }
}
fn zz(v: i64) -> u64 { ((v << 1) ^ (v >> 63)) as u64 }
fn unzz(v: u64) -> i64 { (v >> 1) as i64 ^ -((v & 1) as i64) }
fn size(v: u64) -> usize { 64 - v.leading_zeros() as usize }

struct Model {
    book: [BTreeMap<Ticks, u32>; 2],
    kind: Vec<[Bit; 16]>,
    odd: [Bit; 2],
    gone: Vec<Bit>,
    time: Num,
    px: Num,
    qty: Num,
    deal: Num,
    quote: Num,
    ts: Nanos,
    was: (usize, usize, usize),
    last: [Ticks; 2],
    far: [usize; 2],
    sold: Ticks,
    bbo: [i64; 4],
}
impl Model {
    fn new(ts: Nanos) -> Model {
        let half = Bit(1 << 15, 1 << 15);
        Model {
            book: Default::default(), kind: vec![[half; 16]; 16 * 16 * 2], odd: [half; 2], gone: vec![half; 16 * 16 * 2],
            time: Num::new(16 * 32), px: Num::new(2 * 2 * 16 * 2), qty: Num::new(34 * 2), deal: Num::new(8), quote: Num::new(4),
            ts, was: (0, 0, 0), last: [0; 2], far: [0; 2], sold: 0, bbo: [0; 4],
        }
    }
    fn best(&self, s: usize) -> Ticks {
        (if s == 0 { self.book[0].keys().next_back() } else { self.book[1].keys().next() }).copied().unwrap_or(self.last[s])
    }
    // The same steps write and read: a reader passes any event and gets the real one back.
    fn step(&mut self, c: &mut impl Coder, sym: &SymbolId, e: &MdEvent) -> MdEvent {
        let (kind, ts) = match e {
            MdEvent::Trade(t) => ((t.aggressor == Side::Sell) as usize, t.ts),
            MdEvent::Depth(d) => (2 | (d.side == Side::Sell) as usize, d.ts),
            MdEvent::Bbo(b) => (4, b.ts),
            MdEvent::Hidden(h) => (8 | (h.side == Side::Sell) as usize | match h.kind { Kind::Iceberg => 0, Kind::Stop => 2, Kind::Liquidation => 4 }, h.ts),
            _ => (15, 0),
        };
        let us = self.ts.div_euclid(1000);
        let dt = unzz(self.time.code(c, self.was.0 * 32 + self.was.2.min(31), zz(ts.div_euclid(1000).wrapping_sub(us))));
        let mut now = us.wrapping_add(dt).wrapping_mul(1000);
        let rest = self.ts.rem_euclid(1000);
        let own = c.bit(&mut self.odd[(rest != 0) as usize], ts.rem_euclid(1000) != 0);
        if own { now = now.wrapping_add(c.raw(10, ts.rem_euclid(1000) as u64) as i64); }
        (self.ts, self.was.2) = (now, size(zz(dt)));
        let ts = now;
        let t = &mut self.kind[(self.was.0 * 16 + self.was.1) * 2 + (dt == 0) as usize];
        let mut n = 1;
        for k in (0..4).rev() { n = n << 1 | c.bit(&mut t[n], kind >> k & 1 == 1) as usize; }
        let kind = n & 15;
        (self.was.0, self.was.1) = (kind, self.was.0);
        let s = kind & 1;
        let side = if s == 1 { Side::Sell } else { Side::Buy };
        match kind {
            2 | 3 => {
                let (px, qty) = if let MdEvent::Depth(d) = e { (d.px, d.qty) } else { (0, 0) };
                let (best, dir) = (self.best(s), if s == 1 { 1 } else { -1 });
                let go = dt == 0 && self.last[s] != 0;
                let from = if go { self.last[s] } else { best };
                let f = self.px.code(c, ((s * 2 + go as usize) * 16 + self.far[s].min(15)) * 2, zz((px.wrapping_sub(from)).wrapping_mul(dir)));
                let px = from.wrapping_add(unzz(f).wrapping_mul(dir));
                (self.last[s], self.far[s]) = (px, size(f));
                let old = self.book[s].get(&px).copied().unwrap_or(0);
                let far = size(px.wrapping_sub(best).unsigned_abs()).min(15);
                let gone = c.bit(&mut self.gone[(size(old as u64).min(15) * 16 + far) * 2 + (dt == 0) as usize], qty == 0);
                let qty = if gone { 0 } else {
                    let q = self.qty.code(c, size(old as u64) * 2 + (far == 0) as usize, zz(qty as i64 - old as i64));
                    (old as i64).wrapping_add(unzz(q)) as u32
                };
                if gone { self.book[s].remove(&px); } else { self.book[s].insert(px, qty); }
                MdEvent::Depth(DepthUpdate { sym: sym.clone(), ts, side, px, qty })
            }
            4 => {
                let v = if let MdEvent::Bbo(b) = e { [b.bid, b.bid_qty as i64, b.ask, b.ask_qty as i64] } else { [0; 4] };
                for k in 0..4 { self.bbo[k] = self.bbo[k].wrapping_add(unzz(self.quote.code(c, k, zz(v[k].wrapping_sub(self.bbo[k]))))); }
                let b = self.bbo;
                MdEvent::Bbo(Bbo { sym: sym.clone(), ts, bid: b[0], bid_qty: b[1] as u32, ask: b[2], ask_qty: b[3] as u32 })
            }
            _ => {
                let (px, qty) = match e { MdEvent::Trade(t) => (t.px, t.qty), MdEvent::Hidden(h) => (h.px, h.qty), _ => (0, 0) };
                let more = dt == 0 && self.sold != 0;
                let k = (kind >= 8) as usize * 2 + more as usize;
                let from = if more { self.sold } else { self.best(1 - s) };
                let px = from.wrapping_add(unzz(self.deal.code(c, k, zz(px.wrapping_sub(from)))));
                let qty = self.deal.code(c, 4 + k, qty as u64) as u32;
                self.sold = px;
                if kind < 2 { return MdEvent::Trade(Trade { sym: sym.clone(), ts, px, qty, aggressor: side }); }
                MdEvent::Hidden(Hidden { sym: sym.clone(), ts, px, qty, side, kind: match kind >> 1 { 4 => Kind::Iceberg, 5 => Kind::Stop, _ => Kind::Liquidation } })
            }
        }
    }
}

pub fn encode(ev: &[MdEvent]) -> Vec<u8> {
    let (mut m, mut c) = (Model::new(0), Enc { lo: 0, hi: u32::MAX, out: vec![] });
    let sym = SymbolId::new();
    for e in ev { m.step(&mut c, &sym, e); }
    c.out.extend(c.lo.to_be_bytes());
    c.out
}

pub struct Unpack { m: Model, c: Dec, left: u32 }
impl Unpack {
    pub fn new(d: Vec<u8>, n: u32) -> Unpack {
        let mut c = Dec { lo: 0, hi: u32::MAX, x: 0, d: d.into_iter() };
        for _ in 0..4 { c.x = c.x << 8 | c.d.next().unwrap_or(0) as u32; }
        Unpack { m: Model::new(0), c, left: n }
    }
    pub fn next(&mut self, sym: &SymbolId) -> Option<MdEvent> {
        self.left = self.left.checked_sub(1)?;
        Some(self.m.step(&mut self.c, sym, &MdEvent::DepthSnapshotEnd(String::new())))
    }
}
