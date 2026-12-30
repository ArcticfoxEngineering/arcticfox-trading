use crate::bars::Lvl;
use af_core::{Bar, Nanos};
pub use af_sdk_sys::value_area;
use std::ops::Range;

pub fn row_of(px: i64, step: i64) -> i64 {
    (2 * px + step).div_euclid(2 * step)
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct VRow {
    pub bid: u64,
    pub ask: u64,
    pub n: u64,
}
impl VRow {
    pub fn vol(&self) -> u64 {
        self.bid + self.ask
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Method { Total, Bid, Ask, Delta, Diagonal, Trades }

#[derive(Clone, Debug, Default)]
pub struct VolProfile {
    pub step: i64,
    pub lo: i64,
    pub rows: Vec<VRow>,
    pub poc: usize,
    pub vah: usize,
    pub val: usize,
    pub vwap: f64,
    pub mean: f64,
    pub sd: f64,
    pub hi_px: i64,
    pub lo_px: i64,
}

impl VolProfile {
    pub fn build<'a>(vap: impl Iterator<Item = &'a Vec<Lvl>> + Clone, step: i64, pct: f64, method: Method, va_total: bool) -> Option<VolProfile> {
        let (mut lo_px, mut hi_px) = (i64::MAX, i64::MIN);
        for v in vap.clone() {
            if let (Some(a), Some(b)) = (v.first(), v.last()) {
                lo_px = lo_px.min(a.px as i64);
                hi_px = hi_px.max(b.px as i64);
            }
        }
        if lo_px > hi_px { return None; }
        let (lo, hi) = (row_of(lo_px, step), row_of(hi_px, step));
        let mut p = VolProfile { step, lo, rows: vec![VRow::default(); (hi - lo + 1) as usize], lo_px, hi_px, ..Default::default() };
        let (mut pv, mut v, mut pn, mut n, mut ppn) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for l in vap.flatten() {
            let r = &mut p.rows[(row_of(l.px as i64, step) - lo) as usize];
            r.bid += l.bid as u64;
            r.ask += l.ask as u64;
            r.n += l.n as u64;
            let (x, q, k) = (l.px as f64, l.vol() as f64, l.n as f64);
            (pv, v, pn, n, ppn) = (pv + x * q, v + q, pn + x * k, n + k, ppn + x * x * k);
        }
        p.vwap = if v > 0.0 { pv / v } else { f64::NAN };
        p.mean = if n > 0.0 { pn / n } else { f64::NAN };
        p.sd = if n > 0.0 { (ppn / n - p.mean * p.mean).max(0.0).sqrt() } else { f64::NAN };
        let w: Vec<f64> = if va_total { p.rows.iter().map(|r| r.vol() as f64).collect() } else { p.values(method).into_iter().map(f64::abs).collect() };
        (p.poc, p.val, p.vah) = value_area(&w, pct, false).unwrap_or((0, 0, 0));
        Some(p)
    }

    pub fn values(&self, m: Method) -> Vec<f64> {
        (0..self.rows.len())
            .map(|i| {
                let r = self.rows[i];
                match m {
                    Method::Total => r.vol() as f64,
                    Method::Bid => r.bid as f64,
                    Method::Ask => r.ask as f64,
                    Method::Trades => r.n as f64,
                    Method::Delta => r.ask as f64 - r.bid as f64,
                    Method::Diagonal => r.ask as f64 - if i > 0 { self.rows[i - 1].bid as f64 } else { 0.0 },
                }
            })
            .collect()
    }
    pub fn px(&self, i: usize) -> i64 {
        (self.lo + i as i64) * self.step
    }
    pub fn total(&self) -> u64 {
        self.rows.iter().map(VRow::vol).sum()
    }
    pub fn sum(&self, r: Range<usize>) -> VRow {
        self.rows[r].iter().fold(VRow::default(), |a, b| VRow { bid: a.bid + b.bid, ask: a.ask + b.ask, n: a.n + b.n })
    }

    pub fn peaks(&self, sens: usize, ends: bool) -> Vec<(usize, bool)> {
        let w: Vec<f64> = self.rows.iter().map(|r| r.vol() as f64).collect();
        peaks(&w, sens, ends)
    }
}

pub fn developing(vap: &[Vec<Lvl>], step: i64, pct: f64, method: Method, va_total: bool) -> Vec<[f64; 4]> {
    let Some(mut p) = VolProfile::build(vap.iter(), step, pct, method, va_total) else { return vec![[f64::NAN; 4]; vap.len()] };
    p.rows.fill(VRow::default());
    let (mut a, mut b, mut pv, mut v) = (usize::MAX, 0, 0.0, 0.0);
    vap.iter()
        .map(|bar| {
            for l in bar {
                let r = (row_of(l.px as i64, step) - p.lo) as usize;
                (a, b) = (a.min(r), b.max(r));
                p.rows[r].bid += l.bid as u64;
                p.rows[r].ask += l.ask as u64;
                p.rows[r].n += l.n as u64;
                (pv, v) = (pv + l.px as f64 * l.vol() as f64, v + l.vol() as f64);
            }
            if a > b { return [f64::NAN; 4]; }
            let q = VolProfile { step, lo: p.lo + a as i64, rows: p.rows[a..=b].to_vec(), ..Default::default() };
            let w = if va_total { q.values(Method::Total) } else { q.values(method).into_iter().map(f64::abs).collect() };
            let (poc, lo, hi) = value_area(&w, pct, false).unwrap_or((0, 0, 0));
            [q.px(poc) as f64, q.px(hi) as f64, q.px(lo) as f64, if v > 0.0 { pv / v } else { f64::NAN }]
        })
        .collect()
}

pub fn peaks(w: &[f64], sens: usize, ends: bool) -> Vec<(usize, bool)> {
    let (n, k) = (w.len(), sens.max(1));
    let mut out = vec![];
    for i in 0..n {
        if !ends && (i < 1 || i + 1 >= n) { continue; }
        let (l, r) = (&w[i.saturating_sub(k)..i], &w[i + 1..(i + 1 + k).min(n)]);
        if l.iter().all(|x| *x < w[i]) && r.iter().all(|x| *x <= w[i]) && w[i] > 0.0 { out.push((i, true)); }
        else if !l.is_empty() && !r.is_empty() && l.iter().all(|x| *x > w[i]) && r.iter().all(|x| *x >= w[i]) { out.push((i, false)); }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sub {
    pub letter: u16,
    pub lo: i64,
    pub hi: i64,
    pub open: i64,
    pub close: i64,
}

#[derive(Clone, Debug, Default)]
pub struct TpoProfile {
    pub step: i64,
    pub bars: Range<usize>,
    pub start: Nanos,
    pub lo: i64,
    pub count: Vec<u16>,
    pub subs: Vec<Sub>,
    pub poc: usize,
    pub vah: usize,
    pub val: usize,
    pub open: i64,
    pub last: i64,
    pub evening: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct TpoStats {
    pub total: usize,
    pub above: usize,
    pub below: usize,
    pub midpoint: f64,
    pub ib_hi: i64,
    pub ib_lo: i64,
    pub avg_range: f64,
    pub rotation: i32,
    pub mean: f64,
    pub median: f64,
    pub mode: f64,
    pub sd: f64,
    pub pct: [f64; 4],
}

impl TpoProfile {
    pub fn build(bars: &[Bar], r: Range<usize>, step: i64, letter: &dyn Fn(usize) -> u16, pct: f64, pair: bool) -> Option<TpoProfile> {
        if r.is_empty() { return None; }
        let mut subs: Vec<Sub> = vec![];
        for i in r.clone() {
            let b = &bars[i];
            let (k, lo, hi, c) = (letter(i), row_of(b.l, step), row_of(b.h, step), row_of(b.c, step));
            match subs.last_mut() {
                Some(s) if s.letter == k => {
                    s.lo = s.lo.min(lo);
                    s.hi = s.hi.max(hi);
                    s.close = c;
                }
                _ => subs.push(Sub { letter: k, lo, hi, open: row_of(b.o, step), close: c }),
            }
        }
        let lo = subs.iter().map(|s| s.lo).min()?;
        let hi = subs.iter().map(|s| s.hi).max()?;
        let mut count = vec![0u16; (hi - lo + 1) as usize];
        for s in &subs { for c in &mut count[(s.lo - lo) as usize..=(s.hi - lo) as usize] { *c += 1; } }
        let w: Vec<f64> = count.iter().map(|c| *c as f64).collect();
        let (poc, val, vah) = value_area(&w, pct, pair)?;
        Some(TpoProfile { step, start: bars[r.start].ts, open: bars[r.start].o, last: bars[r.end - 1].c, bars: r, lo, count, subs, poc, vah, val, evening: false })
    }
    pub fn px(&self, i: usize) -> i64 {
        (self.lo + i as i64) * self.step
    }
    pub fn balance(&self, n: usize) -> (i64, i64) {
        let v = &self.subs[..n.clamp(1, self.subs.len())];
        (v.iter().map(|s| s.hi).max().unwrap_or(0), v.iter().map(|s| s.lo).min().unwrap_or(0))
    }
    pub fn stats(&self, ib: usize, skip_singles: bool, mid_tpo: bool) -> TpoStats {
        let total: usize = self.count.iter().map(|c| *c as usize).sum();
        let side = |r: Range<usize>| self.count[r].iter().filter(|c| !skip_singles || **c > 1).map(|c| *c as usize).sum::<usize>();
        let st = self.step as f64;
        let at = |q: f64| {
            let mut acc = 0.0;
            for (i, c) in self.count.iter().enumerate() {
                acc += *c as f64;
                if acc >= q * total as f64 { return self.px(i) as f64; }
            }
            self.px(self.count.len() - 1) as f64
        };
        let mean = self.count.iter().enumerate().map(|(i, c)| self.px(i) as f64 * *c as f64).sum::<f64>() / total as f64;
        let var = self.count.iter().enumerate().map(|(i, c)| (self.px(i) as f64 - mean).powi(2) * *c as f64).sum::<f64>() / total as f64;
        let (ih, il) = self.balance(ib);
        let ends = (self.lo + self.lo + self.count.len() as i64 - 1) as f64 / 2.0;
        TpoStats {
            total,
            above: side(self.poc + 1..self.count.len()),
            below: side(0..self.poc),
            midpoint: if mid_tpo { at(0.5) } else { (ends + 0.5).floor() * st },
            ib_hi: ih * self.step,
            ib_lo: il * self.step,
            avg_range: self.subs.iter().map(|s| (s.hi - s.lo) as f64 * st).sum::<f64>() / self.subs.len() as f64,
            rotation: self.subs.windows(2).map(|w| ((w[1].hi - w[0].hi).signum() + (w[1].lo - w[0].lo).signum()) as i32).sum(),
            mean,
            median: at(0.5),
            mode: self.px(self.poc) as f64,
            sd: var.sqrt(),
            pct: [at(0.1), at(0.25), at(0.75), at(0.9)],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bars::{Opts, Period, Series};

    #[test]
    fn prices_go_to_the_nearest_row() {
        assert_eq!([29_629, 29_630, 29_631, 29_632].map(|p| row_of(p, 2)), [14_815, 14_815, 14_816, 14_816]);
        assert_eq!([-3, -2, -1, 0, 1].map(|p| row_of(p, 2)), [-1, -1, 0, 0, 1]);
        assert_eq!([7, 8, 9].map(|p| row_of(p, 1)), [7, 8, 9]);
    }

    #[test]
    fn value_area_by_hand() {
        assert_eq!(value_area(&[5.0, 10.0, 40.0, 30.0, 15.0], 0.7, false), Some((2, 2, 3)));
        assert_eq!(value_area(&[1.0, 5.0, 1.0, 5.0], 0.4, false).unwrap().0, 1, "tie: the upper of two rows as close to the middle is index 1 or 2");
        assert_eq!(value_area(&[0.0, 0.0], 0.7, false), None);
        assert_eq!(value_area(&[1.0, 2.0, 0.0, 8.0, 2.0, 1.0], 0.65, false), Some((3, 1, 4)));
        assert_eq!(value_area(&[1.0, 1.0, 4.0, 2.0, 1.0], 0.7, false), Some((2, 2, 3)));
    }

    #[test]
    fn tpo_values_match_sierra() {
        let count = vec![1, 1, 1, 1, 1, 1, 1, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 5, 4, 4, 5, 6, 6, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 2, 1];
        let w: Vec<f64> = count.iter().map(|c| *c as f64).collect();
        let (poc, val, vah) = value_area(&w, 0.7, false).unwrap();
        let p = TpoProfile { step: 2, lo: 14_815, count, subs: vec![Sub { letter: 0, lo: 14_822, hi: 14_852, open: 0, close: 0 }], poc, val, vah, ..Default::default() };
        let q = |t: i64| t as f64 * 0.25;
        assert_eq!((q(p.px(poc)), q(p.px(val)), q(p.px(vah))), (7419.0, 7416.5, 7425.0));
        let s = p.stats(2, false, false);
        assert_eq!((s.total, s.above, s.below, s.midpoint * 0.25, q(s.ib_hi), q(s.ib_lo)), (138, 73, 59, 7417.0, 7426.0, 7411.0));
    }

    #[test]
    fn profiles_of_real_ticks_match_sierra() {
        let dir = std::env::var("AF_TEST_DATA").unwrap_or_default();
        let Ok(f) = af_core::store::TickFile::open_path(&std::path::Path::new(&dir).join("ESH7-CME.aft")) else { return };
        let t0 = 1_797_897_600 * 1_000_000_000i64;
        let mut s = Series::new(Period::Secs(60), Opts::default());
        f.read(t0, t0 + 14_360 * 1_000_000_000, &mut |r| { s.push(r); }).unwrap();
        let p = VolProfile::build(s.vap.iter(), 2, 0.7, Method::Total, true).unwrap();
        let q = |i: usize| p.px(i) as f64 * 0.25;
        assert_eq!((p.total(), q(p.poc), q(p.vah), q(p.val), p.rows[p.poc].vol()), (26_327, 7422.0, 7425.0, 7414.5, 1682));
        assert_eq!((p.sum(p.poc + 1..p.rows.len()).vol(), p.sum(0..p.poc).vol()), (6458, 18_187));
        assert!((p.vwap * 0.25 - 7417.94).abs() < 0.005);
        let t = TpoProfile::build(&s.bars, 0..s.len(), 2, &|i| ((s.bars[i].ts - t0) / 1_800_000_000_000) as u16, 0.7, false).unwrap();
        let q = |i: usize| t.px(i) as f64 * 0.25;
        assert_eq!((q(t.poc), q(t.vah), q(t.val), t.stats(2, false, false).total), (7419.0, 7425.0, 7416.5, 138));
    }

    #[test]
    fn peaks_and_valleys() {
        assert_eq!(peaks(&[1.0, 5.0, 2.0, 1.0, 3.0, 9.0, 4.0], 2, false), [(1, true), (3, false), (5, true)]);
    }
}
