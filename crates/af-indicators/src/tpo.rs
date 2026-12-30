use crate::base::*;

const NS_MIN: i64 = 60_000_000_000;
const NS_DAY: i64 = 86_400 * 1_000_000_000;

pub fn profile(b: &Bars, lo: usize, hi: usize, period_ns: i64, tick: f64, va_pct: f64) -> Option<(f64, f64, f64)> {
    if lo >= hi || tick <= 0.0 { return None; }
    let (mut pmin, mut pmax) = (i64::MAX, i64::MIN);
    for j in lo..hi {
        pmin = pmin.min((b.l[j] / tick).round() as i64);
        pmax = pmax.max((b.h[j] / tick).round() as i64);
    }
    let rows = (pmax - pmin + 1) as usize;
    if rows == 0 || rows > 100_000 { return None; }
    let mut tpo = vec![0u32; rows];
    let t0 = b.t[lo];
    let mut j = lo;
    while j < hi {
        let bracket = (b.t[j] - t0).div_euclid(period_ns);
        let (mut h, mut l) = (i64::MIN, i64::MAX);
        while j < hi && (b.t[j] - t0).div_euclid(period_ns) == bracket {
            h = h.max((b.h[j] / tick).round() as i64);
            l = l.min((b.l[j] / tick).round() as i64);
            j += 1;
        }
        for r in l..=h { tpo[(r - pmin) as usize] += 1; }
    }
    let w: Vec<f64> = tpo.iter().map(|n| *n as f64).collect();
    let (poc, vl, vh) = af_sdk::sys::value_area(&w, va_pct / 100.0, false)?;
    let px = |r: usize| (pmin + r as i64) as f64 * tick;
    Some((px(poc), px(vh), px(vl)))
}

fn session_start(b: &Bars, i: usize) -> bool {
    i == 0 || b.t[i].div_euclid(NS_DAY) != b.t[i - 1].div_euclid(NS_DAY)
}

pub fn tpo_levels(sc: &mut Ctx) {
    let period = sc.input_int(0, "TPO Period (minutes)", 30, 1..=240) as i64;
    let va = sc.input_float(1, "Value Area %", 70.0, 1.0..=100.0);
    let ib_periods = sc.input_int(2, "Initial Balance Periods", 2, 1..=24) as i64;
    line(sc, 0, "Prior POC", RED);
    line(sc, 1, "Prior VA High", BLUE);
    line(sc, 2, "Prior VA Low", BLUE);
    line(sc, 3, "IB High", GREEN);
    line(sc, 4, "IB Low", GREEN);
    if sc.set_defaults() { return; }
    let (b, i, tick) = (sc.bars(), sc.index(), sc.tick_size());
    if session_start(&b, i) {
        let mut start = i;
        while start > 0 && !session_start(&b, start - 1) { start -= 1; }
        let mut s0 = if i == 0 { 0 } else { i - 1 };
        while s0 > 0 && !session_start(&b, s0) { s0 -= 1; }
        let _ = start;
        let p = if i == 0 { None } else { profile(&b, s0, i, period * NS_MIN, tick, va) };
        let (poc, vh, vl) = p.unwrap_or((f64::NAN, f64::NAN, f64::NAN));
        sc.out(0)[i] = poc;
        sc.out(1)[i] = vh;
        sc.out(2)[i] = vl;
        sc.ex(0, 0)[i] = (b.t[i] / NS_MIN) as f64;
        sc.ex(0, 1)[i] = b.h[i];
        sc.ex(0, 2)[i] = b.l[i];
    } else {
        for k in 0..3 { let v = sc.out(k)[i - 1]; sc.out(k)[i] = v; }
        let t0 = sc.ex(0, 0)[i - 1];
        sc.ex(0, 0)[i] = t0;
        let in_ib = (b.t[i] / NS_MIN) as f64 - t0 < (ib_periods * period) as f64;
        sc.ex(0, 1)[i] = if in_ib { sc.ex(0, 1)[i - 1].max(b.h[i]) } else { sc.ex(0, 1)[i - 1] };
        sc.ex(0, 2)[i] = if in_ib { sc.ex(0, 2)[i - 1].min(b.l[i]) } else { sc.ex(0, 2)[i - 1] };
    }
    sc.out(3)[i] = sc.ex(0, 1)[i];
    sc.out(4)[i] = sc.ex(0, 2)[i];
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mk(rows: &[(i64, f64, f64)]) -> (Vec<i64>, Vec<f64>, Vec<f64>) {
        (rows.iter().map(|r| r.0).collect(), rows.iter().map(|r| r.1).collect(), rows.iter().map(|r| r.2).collect())
    }
    #[test]
    fn poc_and_value_area_by_hand() {
        let m = 30 * NS_MIN;
        let (t, h, l) = mk(&[(0, 12.0, 10.0), (m, 13.0, 11.0), (2 * m, 12.0, 11.0), (3 * m, 11.0, 10.0)]);
        let o = vec![0.0; 4];
        let b = Bars { o: &o, h: &h, l: &l, c: &o, v: &o, nt: &o, bv: &o, av: &o, t: &t, day: &[], time: &[] };
        let (poc, vh, vl) = profile(&b, 0, 4, m, 1.0, 70.0).unwrap();
        assert_eq!((poc, vh, vl), (11.0, 12.0, 11.0), "poc {poc} vah {vh} val {vl}");
    }
    #[test]
    fn two_bars_in_one_period_count_once() {
        let m = 30 * NS_MIN;
        let (t, h, l) = mk(&[(0, 11.0, 10.0), (NS_MIN, 11.0, 10.0), (m, 12.0, 11.0)]);
        let o = vec![0.0; 3];
        let b = Bars { o: &o, h: &h, l: &l, c: &o, v: &o, nt: &o, bv: &o, av: &o, t: &t, day: &[], time: &[] };
        assert_eq!(profile(&b, 0, 3, m, 1.0, 70.0).unwrap().0, 11.0);
    }
}
