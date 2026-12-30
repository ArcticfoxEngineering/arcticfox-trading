use crate::t1::{cci, rsi};
use crate::t2::{macd, stoch};
use crate::t3::{grow, step};
use crate::tab::*;
use af_sdk::sys::{AfDraw, AF_LINE, AF_TEXT};

const PER_TURN: usize = 40;

fn is_low(a: &[f64], p: usize, left: usize, to: usize) -> bool {
    p >= left && a[p - left..p].iter().all(|x| *x > a[p]) && a[p + 1..=to].iter().all(|x| *x >= a[p])
}
fn above_line(a: &[f64], q: usize, p: usize) -> bool {
    let k = (a[p] - a[q]) / (p - q) as f64;
    (q + 1..p).all(|j| a[j] >= a[q] + k * (j - q) as f64 - 1e-9 * a[q].abs())
}
fn from(price: &[f64], osc: &[f64], lows: &[usize], p: usize, hidden: bool, clean: bool) -> Option<usize> {
    lows.iter().copied().find(|&q| {
        let (a, b) = (price[p] - price[q], osc[p] - osc[q]);
        (if hidden { a > 0.0 && b < 0.0 } else { a < 0.0 && b > 0.0 }) && (!clean || above_line(price, q, p) && above_line(osc, q, p))
    })
}

studies! {
    diverge, "Auto Divergence Detector", 43, |s, i| {
        let (b, c) = (&s.b, s.b.c);
        let put = |k: usize, v: f64| -> &'static [f64] { s.x(k)[i] = v; s.x(k) };
        let mut osc: Vec<(&str, &[f64])> = vec![];
        let r = put(20, rsi(&s, c, s.n(12), 4, 0));
        let (m, avg) = macd(&s, c, [s.n(15), s.n(16), s.n(17)], 0, 0, 4);
        let hist = put(21, m - avg);
        let fast = put(8, stoch(&s, b.h, b.l, c, s.n(19)));
        s.ma(2, fast, s.x(9), s.n(20));
        let typical = s.data(7);
        let k = put(10, cci(typical, i, s.n(22)));
        let mo = put(11, if i >= s.n(24) { c[i] - c[i - s.n(24)] } else { f64::NAN });
        grow(s.x(12), i, step(c, i) * b.v[i]);
        let flow = typical[i] * b.v[i] * if i > 0 { (typical[i] - typical[i - 1]).signum() * f64::from(typical[i] != typical[i - 1]) } else { 0.0 };
        let (up, down) = (put(13, flow.max(0.0)), put(14, (-flow).max(0.0)));
        let sum = |a: &[f64], n: usize| if i + 1 >= n { ta::sum(a, i, n) } else { f64::NAN };
        let mfi = put(15, { let (u, d) = (sum(up, s.n(27)), sum(down, s.n(27))); if u + d == 0.0 { 50.0 } else { 100.0 * u / (u + d) } });
        let near = put(16, over(2.0 * c[i] - b.h[i] - b.l[i], b.h[i] - b.l[i]) * b.v[i]);
        let cmf = put(17, over(sum(near, s.n(29)), sum(b.v, s.n(29))));
        grow(s.x(18), i, b.av[i] - b.bv[i]);
        let mid = s.data(8);
        let ao = put(23, s.ma(2, mid, s.x(19), 5) - s.ma(2, mid, s.x(22), 34));
        let wr = put(24, stoch(&s, b.h, b.l, c, s.n(33)) - 100.0);
        for (no, name, a) in [(11, "RSI", r), (13, "MACD", s.x(4) as &[f64]), (14, "MACD Diff", hist), (18, "Stoch", s.x(9)), (21, "CCI", k), (23, "Mom", mo), (25, "OBV", s.x(12)), (26, "MFI", mfi), (28, "CMF", cmf), (30, "Delta", s.x(18)), (31, "AO", ao), (32, "W%R", wr)] { if s.yes(no) { osc.push((name, a)); } }
        if s.yes(34) { if let Some(a) = s.sg(35).filter(|a| a.len() > i) { osc.push(("Ind", a)); } }

        let (left, right) = (s.n(1), s.f(2) as usize);
        let price = [if s.int(0) == 1 { c } else { b.l }, if s.int(0) == 1 { c } else { b.h }];
        s.x(25)[i] = price[0][i];
        s.x(26)[i] = -price[1][i];
        for j in 0..osc.len() { s.x(28 + j)[i] = -osc[j].1[i]; }
        let done = i.saturating_sub(right);
        for no in 5..=8 { for j in done..=i { s.o(no)[j] = 0.0; } }
        s.set(9, 0.0);
        s.sc.draw(AfDraw { id: (done * PER_TURN) as i32 + 1, ..Default::default() }, "");
        let looks = [0, 1, 2, 3].map(|no| s.sc.look(no));
        let size = s.sc.look(4).2.clamp(6, 40);
        for high in [false, true] {
            let (chain, a): (&mut [f64], &[f64]) = (s.x(if high { 41 } else { 27 }), s.x(if high { 26 } else { 25 }));
            let last = if done > 0 { chain[done - 1] } else { 0.0 };
            chain[done..=i].fill(last);
            if i < right { continue; }
            if is_low(a, done, left, i) { chain[done..=i].fill(done as f64 + 1.0); }
            let open = (s.yes(10) && s.sc.is_last_bar()).then(|| (done + 1..=i).rfind(|q| is_low(a, *q, left, i))).flatten();
            for p in [is_low(a, done, left, i).then_some(done), open].into_iter().flatten() {
                if s.int(7) != 0 && (s.int(7) == 2) != high { continue; }
                let mut earlier = vec![];
                let mut at = if p > 0 { chain[p - 1] as usize } else { 0 };
                while at > 0 && p - (at - 1) <= s.n(5) && earlier.len() < s.n(3) {
                    let q = at - 1;
                    if p - q >= s.n(4) { earlier.push(q); }
                    at = if q > 0 { chain[q - 1] as usize } else { 0 };
                }
                for hidden in [false, true] {
                    if s.int(6) == !hidden as i32 { continue; }
                    let v: Vec<(usize, &str)> = osc.iter().enumerate().filter_map(|(j, o)| { let y: &[f64] = if high { s.x(28 + j) } else { o.1 }; if y[p].is_finite() { Some((from(a, y, &earlier, p, hidden, s.yes(9))?, o.0)) } else { None } }).collect();
                    if v.len() < s.n(8) { continue; }
                    let kind = high as usize + 2 * hidden as usize;
                    s.o(5 + kind)[p] = v.len() as f64;
                    let id = (p * PER_TURN) as i32 + 1 + kind as i32 * 9;
                    let ((color, _, width), sure) = (looks[kind], p == done);
                    if s.yes(36) {
                        let mut ends: Vec<usize> = v.iter().map(|x| x.0).collect();
                        ends.sort_unstable();
                        ends.dedup();
                        for (n, q) in ends.iter().take(8).enumerate() { s.sc.draw(AfDraw { id: id + n as i32, kind: AF_LINE, bar1: *q as i32, bar2: p as i32, y1: price[high as usize][*q], y2: price[high as usize][p], color, width: width.max(1), align: if sure { hidden as u32 } else { 2 }, ..Default::default() }, ""); }
                    }
                    let t = match s.int(37) { 0 => String::new(), 1 => v.iter().map(|x| x.1).collect::<Vec<_>>().join(", "), _ => v.len().to_string() };
                    if !t.is_empty() {
                        s.sc.draw(AfDraw { id: id + 8, kind: AF_TEXT, bar1: p as i32, y1: if high { b.h[p] } else { b.l[p] }, color, width: size, align: 1 | 64 | if high { 8 } else { 4 }, ..Default::default() }, &format!("{}{t}{}", if hidden { "H " } else { "" }, if sure { "" } else { " ?" }));
                    }
                    if sure {
                        s.set(9, if high { -1.0 } else { 1.0 });
                        let told = s.x(42);
                        if s.sc.is_last_bar() && told[0] < p as f64 + 1.0 && s.int(39) > 0 && !s.sc.is_full_recalc() {
                            told[0] = p as f64 + 1.0;
                            s.sc.alert(&format!("{}{} divergence at {}: {}", if hidden { "Hidden " } else { "" }, if high { "bearish" } else { "bullish" }, s.price(price[high as usize][p]), v.iter().map(|x| x.1).collect::<Vec<_>>().join(", ")), s.int(39));
                        }
                    }
                }
            }
        }
        if s.f(38) > 0.0 && s.sc.is_last_bar() && i > 1 {
            let found = |p: &usize| (5..=8).any(|no| s.o(no)[*p] != 0.0);
            let gone = s.x(42)[1] as usize;
            if let Some(first) = (gone..done).rev().filter(found).nth(s.n(38) - 1) {
                for p in (gone..first).filter(found) { for k in 0..PER_TURN { s.sc.text((p * PER_TURN + k) as i32 + 1, 0, 0.0, "", 0, 8, 0); } }
                s.x(42)[1] = first as f64;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_low_is_lower_than_what_surrounds_it() {
        let a = [5.0, 4.0, 3.0, 3.0, 4.0, 2.0, 6.0];
        assert_eq!((0..7).filter(|p| is_low(&a, *p, 2, (*p + 1).min(6))).collect::<Vec<_>>(), [2, 5]);
        assert!(!is_low(&a, 1, 2, 3));
    }
    #[test]
    fn price_and_oscillator_part() {
        let price = [9.0, 5.0, 8.0, 9.0, 8.0, 4.0, 8.0, 9.0, 8.0, 4.5, 8.0];
        let osc = [60.0, 20.0, 50.0, 60.0, 50.0, 30.0, 50.0, 60.0, 50.0, 25.0, 50.0];
        assert_eq!((from(&price, &osc, &[1], 5, false, true), from(&price, &osc, &[1], 5, true, true)), (Some(1), None));
        assert_eq!((from(&price, &osc, &[5, 1], 9, true, true), from(&price, &osc, &[5], 9, false, true)), (Some(5), None));
        assert_eq!((from(&price, &osc, &[1], 9, false, true), from(&price, &osc, &[1], 9, false, false)), (None, Some(1)));
    }
}
