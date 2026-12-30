use crate::t1::{cci, dmi, rsi};
use crate::t3::avg0;
use crate::tab::*;

pub fn stoch(s: &St, h: &[f64], l: &[f64], c: &[f64], n: usize) -> f64 {
    let (t, b) = (hh(h, s.i, n), ll(l, s.i, n));
    if t > b { single(100.0 * (c[s.i] - b) / (t - b)) } else { 50.0 }
}
pub fn marks(s: &St, up: bool, down: bool, gap: f64) {
    s.sets(&[(0, if up { s.b.l[s.i] - gap } else { 0.0 }), (1, if down { s.b.h[s.i] + gap } else { 0.0 })]);
}
pub fn macd(s: &St, a: &[f64], n: [usize; 3], kind: i32, kind2: i32, k: usize) -> (f64, f64) {
    s.x(k)[s.i] = s.ma(kind, a, s.x(k + 2), n[0]) - s.ma(kind, a, s.x(k + 3), n[1]);
    let m = if s.x(k)[s.i].is_nan() { s.x(k + 1)[s.i] = f64::NAN; f64::NAN } else { s.ma(kind2, s.x(k), s.x(k + 1), n[2]) };
    (s.x(k)[s.i], m)
}
fn macd_bands(s: &St, top: usize, zero: usize) {
    let (i, n) = (s.i, s.n(3));
    let (m, _) = macd(s, s.src(0), [s.n(1), s.n(2), n], s.int(5), s.int(5), 0);
    s.x(4)[i] = if m.is_nan() { 0.0 } else { m };
    let (a, d) = (s.ma(s.int(5), s.x(4), s.x(5), n), ta::stddev(s.x(4), i, n) * s.f(4));
    s.sets(&[(1, a), (top, a + d), (top + 1, a - d), (zero, 0.0)]);
}
fn demarker(s: &St, two: bool) {
    let (i, k) = (s.i, two as usize);
    let (h, l, d) = (s.src(0), s.src(1), s.n(2 + k));
    let (u, w) = if i < d { (0.0, 0.0) } else if two {
        let c = s.src(2);
        ((h[i] - c[i - d] + c[i] - l[i]).max(0.0), (c[i - d] - l[i] + h[i] - c[i]).max(0.0))
    } else { ((h[i] - h[i - d]).max(0.0), (l[i - d] - l[i]).max(0.0)) };
    s.sets(&[(0, u), (1, w)]);
    let n = s.n(3 + k).min(i + 1);
    let (a, b) = (ta::sum(s.o(0), i, n), ta::sum(s.o(1), i, n));
    stay(s, if a + b != 0.0 { 100.0 * a / (a + b) } else if i > 0 { s.x(0)[i - 1] } else { 0.0 }, 4 + k, 2, 0, d + s.n(3 + k) - 1);
}
pub fn stay(s: &St, mut v: f64, a: usize, o: usize, k: usize, mut start: usize) {
    for (on, x) in [(a, k), (a + 3, k + 2)] {
        s.x(x)[s.i] = v;
        if s.yes(on) { v = avg0(s.int(on + 2), s.x(x), s.x(x + 1), s.i, s.n(on + 1)); start += s.n(on + 1) - 1; }
    }
    s.set(o, v);
    let off = s.f(a + 7);
    dwell(s, o, [s.f(a + 6), off, -off, s.f(a + 8), s.f(a + 9)], [o + 1, o + 2, o + 3, o + 4], start);
}
pub fn dwell(s: &St, o: usize, [dur, up, down, hi, lo]: [f64; 5], [top, low, over, under]: [usize; 4], start: usize) {
    let (i, a) = (s.i, s.o(o));
    if i < start { for n in [o, top, low, over, under] { s.set(n, f64::NAN); } return; }
    let long = |beyond: &dyn Fn(f64) -> bool| a[start..=i].iter().rev().take(dur as usize + 1).take_while(|v| beyond(**v)).count() == dur as usize;
    let mark = |on: bool, off: f64| if on { a[i] + off / 100.0 * a[i] } else { 0.0 };
    s.sets(&[(top, hi), (low, lo), (over, mark(long(&|v| v > hi), up)), (under, mark(long(&|v| v < lo), down))]);
}
pub fn kd(s: &St, slow: bool) -> (f64, f64) {
    let kind = s.int(7);
    s.x(0)[s.i] = stoch(s, s.src(8), s.src(9), s.src(10), s.n(if slow { 2 } else { 3 }));
    let k = if slow { s.ma(kind, s.x(0), s.o(0), s.n(3)) } else { s.set(0, s.x(0)[s.i]); s.x(0)[s.i] };
    let d = if k.is_nan() { s.set(1, f64::NAN); f64::NAN } else { s.ma(kind, s.o(0), s.o(1), s.n(4)) };
    s.sets(&[(2, s.f(5)), (3, s.f(6))]);
    (k, d)
}
pub fn hull_avg(s: &St, a: &[f64], n: usize, k: usize, out: &mut [f64]) -> f64 {
    let v = 2.0 * s.ma(3, a, s.x(k), (n / 2).max(1)) - s.ma(3, a, s.x(k + 1), n);
    s.x(k + 2)[s.i] = if v.is_nan() { a[s.i] } else { v };
    s.ma(3, s.x(k + 2), out, ((n as f64).sqrt().round() as usize).max(1))
}
fn hide_before(s: &St, start: usize, nos: &[usize]) {
    if s.i < start { for n in nos { s.set(*n, f64::NAN); } }
}
fn sign(d: f64) -> f64 {
    if d > 0.0 { 1.0 } else if d < 0.0 { -1.0 } else { 0.0 }
}
fn tanh(v: f64) -> f64 {
    if v.is_nan() { 0.0 } else { v.tanh() }
}
pub fn efficiency(a: &[f64], i: usize, n: usize) -> f64 {
    over((a[i] - a[i - n]).abs(), (i + 1 - n..=i).map(|k| (a[k] - a[k - 1]).abs()).sum())
}
fn time_range(s: &St, h: &[f64], l: &[f64], weekend: bool) -> (f64, f64, Option<usize>) {
    let (i, b, a, z) = (s.i, &s.b, s.int(0), s.int(1));
    let inside = |k: usize| if a <= z { (a..=z).contains(&b.time[k]) } else { b.time[k] >= a || b.time[k] <= z };
    if !inside(i) {
        for k in 0..3 { s.x(k)[i] = if i > 0 { s.x(k)[i - 1] } else { f64::NAN }; }
        return (s.x(0)[i], s.x(1)[i], None);
    }
    let wd = |k: usize| (s.date(k) + 4).rem_euclid(7);
    let goes_on = i > 0 && inside(i - 1) && (a > z || s.date(i) == s.date(i - 1)) && (weekend || !(matches!(wd(i - 1), 5 | 6) && matches!(wd(i), 0 | 1)));
    if goes_on && s.x(0)[i - 1].is_finite() {
        (s.x(0)[i], s.x(1)[i], s.x(2)[i]) = (s.x(0)[i - 1].max(h[i]), s.x(1)[i - 1].min(l[i]), s.x(2)[i - 1]);
    } else { (s.x(0)[i], s.x(1)[i], s.x(2)[i]) = (h[i], l[i], i as f64); }
    (s.x(0)[i], s.x(1)[i], Some(s.x(2)[i] as usize))
}
studies! {
    dem1, "DeMarker Oscillator Type I", 4, |s, _i| { demarker(&s, false); }
    dem2, "DeMarker Oscillator Type II", 4, |s, _i| { demarker(&s, true); }
    demarker_s, "Demarker", 2, |s, i| {
        let b = &s.b;
        (s.x(0)[i], s.x(1)[i]) = if i == 0 { (0.0, 0.0) } else { ((b.h[i] - b.h[i - 1]).max(0.0), (b.l[i - 1] - b.l[i]).max(0.0)) };
        let n = s.n(0).min(i + 1);
        let (u, d) = (ta::sum(s.x(0), i, n), ta::sum(s.x(1), i, n));
        s.set(0, if u + d != 0.0 { u / (u + d) } else if i > 0 { s.o(0)[i - 1] } else { 0.0 });
    }
    demand, "Demand Index", 8, |s, i| {
        let (b, kind) = (&s.b, s.int(3));
        s.x(0)[i] = b.h[i] + b.l[i] + 2.0 * b.c[i];
        s.x(1)[i] = if i == 0 { b.h[i] - b.l[i] } else { b.h[i].max(b.h[i - 1]) - b.l[i].min(b.l[i - 1]) };
        let (_, vm) = (s.ma(kind, s.x(1), s.x(2), s.n(0)), s.ma(kind, b.v, s.x(3), s.n(0)));
        let (small, p) = (s.tick() / 4.0, s.x(0)[i]);
        let r0 = if s.x(2)[0].is_finite() { s.x(2)[0] } else { 0.0 };
        let (mut buy, mut sell) = (0.0, 0.0);
        if i > 0 && p > small {
            let q = s.x(0)[i - 1];
            let v = if vm > small { b.v[i] / vm } else { 0.0 };
            (buy, sell) = (v, v);
            if p < q { buy = v / (0.375 * (p + q) / r0 * (q - p) / p).exp(); } else if p > q { sell = v / (0.375 * (p + q) / r0 * (p - q) / q).exp(); }
        }
        (s.x(4)[i], s.x(5)[i]) = (buy, sell);
        let (bp, sp) = (s.ma(kind, s.x(4), s.x(6), s.n(1)), s.ma(kind, s.x(5), s.x(7), s.n(1)));
        let (hi, lo) = (bp.max(sp), bp.min(sp));
        let d = if hi != 0.0 { 1.0 - lo / hi } else { 0.0 };
        s.set(0, 100.0 * if sp > bp { -d } else { d });
        s.ma(2, s.o(0), s.o(1), s.n(2));
        s.set(2, 0.0);
    }
    detrend, "Detrended Oscillator", 1, |s, i| { let n = (s.n(0) / 2).max(1); s.ma(s.int(3), s.b.c, s.x(0), n); s.sets(&[(0, s.b.c[i] - back(s.x(0), i, n / 2 + 1)), (1, s.f(1)), (2, s.f(2))]); }
    detrend_dn, "Detrended Oscillator - Di Napoli", 1, |s, i| { let a = s.src(0); let m = s.ma(2, a, s.x(0), s.n(3)); let on = i >= s.n(3); s.sets(&[(0, if on { a[i] - m } else { f64::NAN }), (1, if on { s.f(4) } else { f64::NAN }), (2, if on { s.f(5) } else { f64::NAN })]); }
    dmi2, "Directional Movement Index", 8, |s, _i| { let (p, m, _) = dmi(&s, s.n(3), 1); s.sets(&[(0, p), (1, m)]); }
    dmo, "Directional Movement Oscillator", 8, |s, _i| { let (p, m, _) = dmi(&s, s.n(3), 1); let d = p - m; s.sets(&[(0, if s.yes(4) { d.abs() } else { d }), (1, 0.0)]); }
    disp, "Dispersion", 0, |s, i| { let (a, n) = (s.src(0), s.n(3)); s.set(0, if i + 1 < n { f64::NAN } else { ta::stddev(a, i, n).powi(2) }); }
    donch, "Donchian Channel", 0, |s, i| {
        let (b, n) = (&s.b, s.n(3));
        let (h, l) = if s.yes(4) { (hh(b.c, i, n), ll(b.c, i, n)) } else { (hh(b.h, i, n), ll(b.l, i, n)) };
        s.sets(&[(0, h), (1, l), (2, (h + l) / 2.0)]);
    }
    bressert, "Double Stochastic - Bressert", 3, |s, i| {
        let (b, n) = (&s.b, s.n(0));
        let pos = |v: f64, h: f64, l: f64| if h - l != 0.0 { 100.0 * (v - l) / (h - l) } else { 0.0 };
        s.x(0)[i] = pos(b.c[i], hh(b.h, i, n), ll(b.l, i, n));
        s.ma(0, s.x(0), s.o(3), s.n(1));
        s.x(1)[i] = pos(s.o(3)[i], hh(s.o(3), i, n), ll(s.o(3), i, n));
        s.ma(0, s.x(1), s.x(2), s.n(1));
        s.ma(0, s.x(2), s.o(0), s.n(5));
        s.sets(&[(1, s.f(2)), (2, s.f(3))]);
    }
    impulse, "Elder Impulse", 4, |s, i| {
        let a = s.src(0);
        let m = s.ma(s.int(5), a, s.o(0), s.n(1));
        let (x, g) = macd(&s, a, [s.n(2), s.n(3), s.n(4)], s.int(6), s.int(6), 0);
        s.sets(&[(1, s.x(2)[i]), (2, s.x(3)[i]), (3, x), (4, g), (5, x - g), (6, 1.0)]);
        let (d, e) = (m - was(s.o(0), i), x - g - was(s.o(5), i));
        s.color(6, s.f(if d > 0.0 && e > 0.0 { 8 } else if d < 0.0 && e < 0.0 { 9 } else { 7 }) as u32);
    }
    ray, "Elder Ray", 1, |s, i| { let m = s.ma(0, s.b.c, s.x(0), s.n(3)); s.sets(&[(0, s.b.h[i] - m), (1, s.b.l[i] - m), (2, 0.0)]); }
    ergodic, "Ergodic", 6, |s, i| {
        let (a, kind) = (s.src(0), s.int(1));
        let d = if i > 0 { a[i] - a[i - 1] } else { 0.0 };
        (s.x(0)[i], s.x(1)[i]) = (d, d.abs());
        for (k, o) in [(0, 2), (1, 4)] {
            for (x, y, n) in [(k, o, 3), (o, o + 1, 4)] { if s.ma(kind, s.x(x), s.x(y), s.n(n)).is_nan() { s.x(y)[i] = 0.0; } }
        }
        s.set(0, s.f(5) * over(s.x(3)[i], s.x(5)[i]));
        let g = s.ma(kind, s.o(0), s.o(1), s.n(6));
        s.set(2, s.o(0)[i] - g);
    }
    gap_lines, "Extend Bar Gap Until Future Intersection", 3, |s, i| {
        let b = &s.b;
        let p = if i == 0 { f64::NAN } else {
            let r = |k: usize| if s.yes(2) { (b.o[k].min(b.c[k]), b.o[k].max(b.c[k])) } else { (b.l[k], b.h[k]) };
            let ((pl, ph), (lo, hi)) = (r(i - 1), r(i));
            if ph < lo { ph } else if pl > hi { pl } else { f64::NAN }
        };
        s.rays(0, i.saturating_sub(1), p, (0, false), s.yes(0), &s.text(1));
    }
    value_lines, "Extend Bar Value Until Future Intersection", 3, |s, i| { s.rays(0, i, s.src(0)[i], (0, false), s.yes(1), &s.text(2)); }
    close_lines, "Extend Closes Until Future Intersection", 3, |s, i| {
        let p = if i > 0 && s.new_day() { s.b.c[i - 1] } else { f64::NAN };
        s.rays(0, i.saturating_sub(1), p, (0, false), s.yes(0), &s.text(1));
    }
    fib, "Fibonacci Bands", 2, |s, i| {
        let Some(a) = s.sg(0) else { return };
        s.x(0)[i] = s.tr();
        let (m, r) = (s.ma(s.int(2), a, s.o(0), s.n(4)), s.ma(s.int(3), s.x(0), s.x(1), s.n(5)));
        for k in 0..3 { s.sets(&[(1 + 2 * k, m + r * s.f(6 + k)), (2 + 2 * k, m - r * s.f(6 + k))]); }
    }
    fisher_t, "Fisher Transform", 1, |s, i| {
        s.set(0, 0.0);
        if i == 0 { return s.sets(&[(1, 0.0), (2, 0.0)]); }
        let (a, n) = (s.src(0), s.n(1));
        let (h, l) = (hh(a, i, n), ll(a, i, n));
        s.x(0)[i] = if h > l { 0.66 * ((a[i] - l) / (h - l) - 0.5) + 0.67 * s.x(0)[i - 1] } else { 0.0 };
        let t = if s.x(0)[i] > 0.99 { 0.999 } else if s.x(0)[i] < -0.99 { -0.999 } else { s.x(0)[i] };
        let old = s.o(1)[i - 1];
        s.sets(&[(1, t.atanh() + 0.5 * old), (2, old)]);
    }
    force, "Force Index", 0, |s, i| { s.set(0, if i == 0 { 0.0 } else { s.b.v[i] * (s.b.c[i] - s.b.c[i - 1]) }); }
    force_avg, "Force Index Average", 1, |s, i| { s.x(0)[i] = if i == 0 { 0.0 } else { s.b.v[i] * (s.b.c[i] - s.b.c[i - 1]) }; s.ma(0, s.x(0), s.o(0), s.n(0)); }
    contract, "Full Contract Value", 0, |s, i| { let a = s.src(0)[i]; s.set(0, if a == 0.0 && !s.yes(1) { f64::NAN } else { a * s.sc.point_value().max(1.0) }); }
    hilo, "Gann HiLo Activator", 1, |s, i| {
        s.ma(s.int(1), s.b.h, s.o(0), s.n(0));
        s.ma(s.int(1), s.b.l, s.o(1), s.n(0));
        let (h, l, c) = (was(s.o(0), i), was(s.o(1), i), s.b.c[i]);
        let d = if c > h { 1.0 } else if c < l { -1.0 } else { 0.0 };
        let held = if i > 0 { (s.x(0)[i - 1], s.o(3)[i - 1]) } else { (0.0, f64::NAN) };
        s.x(0)[i] = if d != 0.0 { d } else { held.0 };
        s.sets(&[(2, d), (3, if d > 0.0 { l } else if d < 0.0 { h } else { held.1 })]);
        s.tint(3, s.x(0)[i] >= 0.0);
    }
    gann_swing, "Gann Swing Oscillator", 0, |s, i| {
        let b = &s.b;
        if i == 0 { return s.set(2, 0.0); }
        let up = |k: usize| k > 0 && b.h[k - 1] < b.h[k] && b.l[k - 1] < b.l[k];
        let down = |k: usize| k > 0 && b.h[k - 1] > b.h[k] && b.l[k - 1] > b.l[k];
        s.o(0)[i - 1] = if down(i - 1) && up(i) { b.l[i - 1] } else { 0.0 };
        s.o(1)[i - 1] = if up(i - 1) && down(i) { b.h[i - 1] } else { 0.0 };
        let v = if i < 2 { 0.0 }
            else if s.o(0)[i - 2] == b.l[i - 2] && b.h[i - 2] < b.h[i - 1] && b.h[i - 1] < b.h[i] { 1.0 }
            else if s.o(1)[i - 2] == b.h[i - 2] && b.l[i - 2] > b.l[i - 1] && b.l[i - 1] > b.l[i] { -1.0 }
            else { s.o(2)[i - 1] };
        s.set(2, v);
    }
    gann_trend, "Gann Trend Oscillator", 2, |s, i| {
        let b = &s.b;
        if i == 0 { return s.set(0, 0.0); }
        s.set(0, if b.h[i - 1] < b.h[i] && b.l[i - 1] < b.l[i] { 1.0 } else if b.h[i - 1] > b.h[i] && b.l[i - 1] > b.l[i] { -1.0 } else { 0.0 });
    }
    swing_value, "Greatest Swing Value", 0, |s, i| {
        let b = &s.b;
        s.sets(&[(0, if b.c[i] < b.o[i] { b.h[i] - b.o[i] } else { 0.0 }), (1, if b.c[i] > b.o[i] { b.o[i] - b.l[i] } else { 0.0 })]);
        let n = s.n(0);
        s.ma(5, s.o(0), s.o(2), n);
        s.ma(5, s.o(1), s.o(3), n);
        let (px, py) = (if i > 0 { s.o(2)[i - 1] } else { 0.0 }, if i > 0 { s.o(3)[i - 1] } else { 0.0 });
        let zero = |v: f64| if v.is_nan() { 0.0 } else { v };
        s.sets(&[(4, b.o[i] + s.f(1) * zero(px)), (5, b.o[i] - s.f(1) * zero(py))]);
    }
    ha, "Heikin-Ashi", 1, |s, i| {
        let b = &s.b;
        let c = (b.o[i] + b.h[i] + b.l[i] + b.c[i]) / 4.0;
        s.x(0)[i] = c;
        let o = if i == 0 { b.o[0] } else { (s.o(0)[i - 1] + s.x(0)[i - 1]) / 2.0 };
        crate::t1::put_bars(&s, [o, b.h[i].max(o).max(c), b.l[i].min(o).min(c), if s.yes(0) && s.sc.is_last_bar() { b.c[i] } else { c }]);
    }
    ha_smooth, "Heikin-Ashi Smoothed", 8, |s, i| {
        let b = &s.b;
        for (k, a) in [b.o, b.h, b.l, b.c].into_iter().enumerate() { if s.ma(s.int(1), a, s.x(k), s.n(2)).is_nan() { s.x(k)[i] = a[i]; } }
        let (o1, h1, l1, c1) = (s.x(0)[i], s.x(1)[i], s.x(2)[i], s.x(3)[i]);
        let c = (o1 + h1 + l1 + c1) / 4.0;
        let o = if i == 0 { o1 } else { (s.x(4)[i - 1] + s.x(7)[i - 1]) / 2.0 };
        (s.x(4)[i], s.x(5)[i], s.x(6)[i], s.x(7)[i]) = (o, h1.max(o).max(c), l1.min(o).min(c), c);
        for k in 0..4 { if s.ma(s.int(3), s.x(4 + k), s.o(k), s.n(4)).is_nan() { s.set(k, s.x(4 + k)[i]); } }
        if s.yes(5) && s.sc.is_last_bar() { s.set(3, b.c[i]); }
    }
    hl_vol, "High Low Volatility", 0, |s, i| {
        s.set(0, hh(s.b.h, i, s.n(1)) - ll(s.b.l, i, s.n(1)));
        let (d, c) = (s.ma(s.int(0), s.o(0), s.o(1), s.n(1)), s.ma(s.int(0), s.b.c, s.o(2), s.n(1)));
        s.set(3, 100.0 * over(d, c));
    }
    hl_time, "High/Low for Time Period", 3, |s, _i| {
        let (h, l, from) = time_range(&s, s.src(3), s.src(4), false);
        match from.filter(|_| s.recent(6)) {
            None => s.sets(&[(0, f64::NAN), (1, f64::NAN)]),
            Some(_) if s.yes(5) => s.sets(&[(0, h), (1, l)]),
            Some(k) => { s.flat(0, k, h); s.flat(1, k, l); }
        }
    }
    hl_time_ext, "High/Low for Time Period - Extended", 3, |s, i| {
        let (h, l, from) = time_range(&s, s.src(7), s.src(8), s.yes(9));
        let (t, a, z, stop) = (s.b.time[i], s.int(0), s.int(1), s.int(5));
        let on = from.is_some() || if z <= stop { t > z && t <= stop } else { t > z || t <= stop } || stop == a;
        match from {
            _ if !on || !s.recent(2) => s.sets(&[(0, f64::NAN), (1, f64::NAN)]),
            Some(k) if !s.yes(6) => { s.flat(0, k, h); s.flat(1, k, l); }
            _ => s.sets(&[(0, h), (1, l)]),
        }
    }
    hhll, "Highest High / Lowest Low Over N Bars", 0, |s, i| { s.sets(&[(0, hh(s.src(5), i, s.n(3))), (1, ll(s.src(6), i, s.n(3)))]); }
    hhll2, "Highest High and Lowest Low", 0, |s, i| { s.sets(&[(0, hh(s.src(0), i, s.n(2))), (1, ll(s.src(1), i, s.n(2)))]); }
    hvr, "Historical Volatility Ratio", 1, |s, i| {
        s.x(0)[i] = if i > 0 && s.b.c[i] > 0.0 && s.b.c[i - 1] > 0.0 { (s.b.c[i] / s.b.c[i - 1]).ln() } else { 0.0 };
        s.set(0, if s.x(0)[i] == 0.0 { if i > 0 { s.o(0)[i - 1] } else { 0.0 } } else { over(ta::stddev(s.x(0), i, s.n(2)), ta::stddev(s.x(0), i, s.n(3))) });
    }
    hline_time, "Horizontal Line at Time", 5, |s, i| {
        let (b, at, day) = (&s.b, s.int(1), s.date(i));
        let late = b.time[i] - at;
        let hit = late >= 0 && (!s.yes(7) || late <= s.int(8) * 60) && (i == 0 && late == 0 || i > 0 && (s.date(i - 1) != day || b.time[i - 1] < at)) && !(s.yes(5) && matches!((day + 4).rem_euclid(7), 0 | 6));
        let ignore = s.yes(5) && matches!((day + 4).rem_euclid(7), 0 | 6);
        let (mut v, mut stop) = if i > 0 { (s.x(0)[i - 1], s.x(1)[i - 1]) } else { (f64::NAN, f64::NAN) };
        if stop.is_finite() && s.local(i) as f64 > stop && !ignore { (v, stop) = (f64::NAN, f64::NAN); }
        if hit {
            let midnight = (s.local(i) - b.time[i] as i64) as f64;
            (v, stop) = (s.src(0)[i], if s.yes(2) { midnight + s.int(3) as f64 + if at > s.int(3) { 86_400.0 } else { 0.0 } } else if s.yes(4) { midnight + (at + 86_399) as f64 } else { f64::NAN });
        }
        (s.x(0)[i], s.x(1)[i]) = (v, stop);
        if i64::from(s.sc.last_day() - b.day[i]) >= s.int(9) as i64 { (v, s.x(0)[i], s.x(1)[i]) = (f64::NAN, f64::NAN, f64::NAN); }
        s.set(0, v);
        if s.yes(6) { s.rays(2, i, if hit { s.x(0)[i] } else { f64::NAN }, (1, false), false, ""); }
    }
    hurst, "Hurst Bands", 1, |s, i| {
        let (a, n) = (s.src(0), s.n(1));
        s.ma(s.int(2), a, s.x(0), n);
        let c = back(s.x(0), i, n / 2 + 1);
        s.sets(&[(0, back(a, i, n / 2 + 1)), (1, c)]);
        for k in 0..3 { let m = s.f(3 + k) / 100.0; s.sets(&[(2 + 2 * k, c * (1.0 + m)), (3 + 2 * k, c * (1.0 - m))]); }
    }
    hurst_exp, "Hurst Exponent", 0, |s, i| {
        let len = [32, 64, 128][s.int(1).clamp(0, 2) as usize];
        let n = if s.yes(2) { let mut m = 32; while m * 2 <= i { m *= 2; } m } else { len };
        if i < n || s.yes(2) && !s.sc.is_last_bar() && i % 32 != 0 { return s.set(0, was(s.o(0), i)); }
        let a = s.src(0);
        let (mut pts, mut m) = (vec![], n);
        while m >= 8 {
            let (mut sum, mut cnt) = (0.0, 0);
            for p in 0..n / m {
                let at = i - n + 1 + p * m;
                let step = |k: usize| (a[at + k] / a[at + k - 1]).ln();
                let avg = (0..m).map(step).sum::<f64>() / m as f64;
                let (mut z, mut hi, mut lo, mut v) = (0.0, 0f64, 0f64, 0.0);
                for k in 0..m { let x = step(k) - avg; z += x; hi = hi.max(z); lo = lo.min(z); v += x * x; }
                let sd = (v / m as f64).sqrt();
                if sd > 0.0 { sum += (hi - lo) / sd; cnt += 1; }
            }
            if cnt > 0 && sum > 0.0 { pts.push(((m as f64).ln(), (sum / cnt as f64).ln())); }
            m /= 2;
        }
        let k = pts.len() as f64;
        let (mx, my) = (pts.iter().map(|p| p.0).sum::<f64>() / k, pts.iter().map(|p| p.1).sum::<f64>() / k);
        s.set(0, if pts.len() < 2 { f64::NAN } else { over(pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum(), pts.iter().map(|p| (p.0 - mx).powi(2)).sum()) });
    }
    inertia, "Inertia", 3, |s, i| {
        let (b, n) = (&s.b, s.n(0));
        let w = |f: &dyn Fn(usize) -> f64| if i >= 3 { (f(i) + 2.0 * f(i - 1) + 2.0 * f(i - 2) + f(i - 3)) / 6.0 } else { 0.0 };
        (s.x(0)[i], s.x(1)[i]) = (w(&|k| b.c[k] - b.o[k]), w(&|k| b.h[k] - b.l[k]));
        let m = n.min(i + 1);
        s.x(2)[i] = over(ta::sum(s.x(0), i, m), ta::sum(s.x(1), i, m));
        s.set(0, if i < n.max(s.n(1)) { f64::NAN } else { ta::linreg(s.x(2), i, s.n(1)) });
    }
    inertia2, "Inertia 2", 5, |s, i| {
        let (c, n) = (s.b.c, s.n(1) as f64);
        let sd = ta::stddev(c, i, s.n(0));
        let sd = if sd.is_nan() { 0.0 } else { sd };
        let up = i > 0 && c[i] > c[i - 1];
        let (u, d) = (if up { sd } else { 0.0 }, if up { 0.0 } else { sd });
        let prev = |k: usize| if i > 0 { s.x(k)[i - 1] } else { 0.0 };
        (s.x(0)[i], s.x(1)[i]) = (u, d);
        (s.x(2)[i], s.x(3)[i]) = if i < s.n(0).max(s.n(1)).max(s.n(2)) { (0.0, 0.0) } else { ((prev(2) * (n - 1.0) + u) / n, (prev(3) * (n - 1.0) + d) / n) };
        s.x(4)[i] = if s.x(2)[i] + s.x(3)[i] != 0.0 { 100.0 * s.x(2)[i] / (s.x(2)[i] + s.x(3)[i]) } else { 0.0 };
        s.set(0, if i < s.n(0).max(s.n(1)).max(s.n(2)) { f64::NAN } else { ta::linreg(s.x(4), i, s.n(2)) });
    }
    inside, "Inside Bar", 0, |s, i| { let b = &s.b; s.set(0, if i > 0 && b.h[i] < b.h[i - 1] && b.l[i] > b.l[i - 1] { b.h[i] } else { 0.0 }); }
    inside_eq, "Inside Or Equals Bar", 0, |s, i| { let b = &s.b; s.set(0, if i > 0 && b.h[i] <= b.h[i - 1] && b.l[i] >= b.l[i - 1] { b.h[i] } else { 0.0 }); }
    itrend, "Instantaneous Trendline", 0, |s, i| {
        let (a, o, k) = (s.src(0), s.o(0), 2.0 / (s.f(1) as f32 + 1.0));
        let (x, y) = (|n: usize| a[i.saturating_sub(n)] as f32, |n: usize| o[i.saturating_sub(n)] as f32);
        o[i] = if i < 6 { 0.25 * (x(0) + 2.0 * x(1) + x(2)) } else {
            (k - 0.25 * k * k) * x(0) + 0.5 * k * k * x(1) - (k - 0.75 * k * k) * x(2) + 2.0 * (1.0 - k) * y(1) - (1.0 - k) * (1.0 - k) * y(2)
        } as f64;
        s.set(1, 2.0 * o[i] - o[i.saturating_sub(2)]);
    }
    ift, "Inverse Fisher Transform", 2, |s, i| {
        let (a, n) = (s.src(0), s.n(6));
        let (h, l) = (hh(a, i, n), ll(a, i, n));
        s.x(0)[i] = if h > l { 10.0 * (a[i] - l) / (h - l) - 5.0 } else { 0.0 };
        s.sets(&[(0, tanh(s.ma(s.int(5), s.x(0), s.x(1), s.n(4)))), (1, s.f(1)), (2, -s.f(1))]);
        s.ma(s.int(3), s.o(0), s.o(3), s.n(2));
    }
    ift_rsi, "Inverse Fisher Transform RSI", 6, |s, i| {
        let r = rsi(&s, s.b.c, s.n(0), s.int(1), 0);
        s.x(4)[i] = if r.is_nan() { 0.0 } else { 0.1 * (r - 50.0) };
        s.sets(&[(0, tanh(s.ma(s.int(2), s.x(4), s.x(5), s.n(3)))), (1, s.f(4)), (2, -s.f(4))]);
    }
    kd_fast, "KD - Fast", 1, |s, _i| { kd(&s, false); }
    kd_slow, "KD - Slow", 1, |s, _i| { kd(&s, true); }
    kdj, "KDJ", 1, |s, _i| { let (k, d) = kd(&s, true); s.set(5, 3.0 * k - 2.0 * d); }
    keltner, "Keltner Channel", 2, |s, i| {
        let m = s.ma(s.int(7), s.src(0), s.o(0), s.n(3));
        s.x(0)[i] = s.tr();
        let r = s.ma(s.int(8), s.x(0), s.x(1), s.n(4));
        s.sets(&[(1, m + r * s.f(5)), (2, m - r * s.f(6))]);
    }
    kijun, "Kijun-Sen", 0, |s, i| { s.set(0, (hh(s.src(1), i, s.n(0)) + ll(s.src(2), i, s.n(0))) / 2.0); }
    kiwi, "Kiwi's Trailing Stop", 5, |s, i| {
        let (b, f, two) = (&s.b, s.f(3), s.yes(0));
        let (dir, hi, lo) = (s.x(0), s.x(1), s.x(2));
        if i == 0 {
            (dir[0], lo[0], hi[0]) = (1.0, b.c[0], b.c[0]);
            for k in 6..10 { s.set(k, b.h[0] - b.l[0]); }
            s.x(3)[0] = b.h[0] - b.l[0];
            s.x(4)[0] = b.h[0] - b.l[0];
            return s.sets(&[(0, f64::NAN), (1, f64::NAN)]);
        }
        let (c, pc) = (b.c[i], b.c[i - 1]);
        let ave = if !s.yes(4) {
            let p = (b.h[i] - b.l[i]).max(b.h[i] - pc).max(pc - b.l[i]);
            let w = 2.0 / (s.f(2) + 1.0);
            let mut e = [s.o(6), s.o(7), s.o(8), s.o(9), s.x(3), s.x(4)];
            let mut up = p;
            for a in e.iter_mut() { a[i] = w * up + (1.0 - w) * a[i - 1]; up = a[i]; }
            -0.125 * e[5][i] + 1.125 * e[4][i] - 3.375 * e[3][i] + 3.375 * e[2][i]
        } else {
            let n = (s.f(2) as usize).max(1);
            s.set(6, b.h[i] - b.l[i]);
            let tar = s.ma(2, s.o(6), s.o(7), n);
            let hilo = s.o(6)[i].min(s.f(5) * tar);
            let href = if b.l[i] <= b.h[i - 1] { b.h[i] - pc } else { (b.h[i] - pc) - (b.l[i] - b.h[i - 1]) / 2.0 };
            let lref = if b.h[i] >= b.l[i - 1] { pc - b.l[i] } else { (pc - b.l[i]) - (b.l[i - 1] - b.h[i]) / 2.0 };
            s.set(8, lref.max(hilo.max(href)));
            let a = s.ma(4, s.o(8), s.o(9), n);
            if a.is_nan() { 0.0 } else { a }
        };
        let (pd, ph, pl, m) = (dir[i - 1], hi[i - 1], lo[i - 1], ave * f);
        (dir[i], hi[i], lo[i]) = if (pd == 1.0 && c < pl) || (pd == -1.0 && c > ph) {
            if pd == 1.0 { (-1.0, c + m, 0.0) } else { (1.0, 0.0, c - m) }
        } else if pd == 1.0 {
            (pd, ph, if c - m > pl { c - m } else { pl })
        } else {
            (pd, if c + m < ph { c + m } else { ph }, pl)
        };
        let (long, v) = (dir[i] == 1.0, if dir[i] == 1.0 { lo[i] } else { hi[i] });
        if two { s.sets(&[(0, if long { v } else { 0.0 }), (1, if long { 0.0 } else { v })]); }
        else { s.sets(&[(0, v), (1, 0.0)]); s.tint(0, long); }
        hide_before(&s, 10, &[0, 1]);
    }
    klinger, "Klinger Volume Oscillator", 4, |s, i| {
        let b = &s.b;
        let (p, dm) = (b.h[i] + b.l[i] + b.c[i], b.h[i] - b.l[i]);
        s.x(0)[i] = p;
        s.x(1)[i] = if i == 0 || p > s.x(0)[i - 1] { 1.0 } else { -1.0 };
        s.x(2)[i] = if i == 0 { dm } else if s.x(1)[i] == s.x(1)[i - 1] { single(s.x(2)[i - 1] + dm) } else { b.h[i - 1] - b.l[i - 1] + dm };
        let none = |j: usize| s.x(2)[j] == 0.0;
        s.x(3)[i] = if none(i) { f64::NAN } else { (b.v[i] as f32 * (2.0 * (dm as f32 / s.x(2)[i] as f32 - 1.0)).abs() * s.x(1)[i] as f32 * 100.0) as f64 };
        let d = single(s.ma(s.int(2), s.x(3), s.o(0), s.n(0)) - s.ma(s.int(2), s.x(3), s.o(1), s.n(1)));
        s.set(2, if none(i) || i > 0 && none(i - 1) { f64::NAN } else if d.is_nan() { 0.0 } else { d });
        s.ma(s.int(4), s.o(2), s.o(3), s.n(3));
    }
    kurt, "Kurtosis", 1, |s, i| {
        let (a, n) = (s.src(0), s.n(1));
        s.x(0)[i] = if i + 1 >= n { ta::sum(a, i, n) / n as f64 } else { 0.0 };
        s.set(3, 0.0);
        if i + 1 < n { return s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, f64::NAN)]); }
        let q = n as f64;
        let k = |p: i32| (i + 1 - n..=i).map(|j| (a[j] - s.x(0)[j]).powi(p)).sum::<f64>() / q;
        let (m2, m4) = (k(2), k(4));
        let v = if s.int(2) == 1 { (q - 1.0) * (q + 1.0) / ((q - 2.0) * (q - 3.0)) * m4 / (m2 * m2) - 3.0 * (q - 1.0) * (q - 1.0) / ((q - 2.0) * (q - 3.0)) } else { m4 / (m2 * m2) - 3.0 };
        s.sets(&[(0, m2), (1, m4), (2, v)]);
        s.tint(2, v > 0.0);
    }
    lsma_cci, "LSMA Above/Below CCI", 0, |s, i| {
        let (r, c) = (ta::linreg(s.b.c, i, s.n(0)), cci(s.data(7), i, s.n(2)));
        s.sets(&[(0, match s.int(3) { 0 => c, 9999 => r, k => k as f64 / 1000.0 }), (4, sign(s.b.c[i] - r))]);
        s.tint(0, s.b.c[i] >= r);
        hide_before(&s, s.n(0).max(s.n(2)), &[0]);
    }
    lsma_last, "LSMA Above/Below Last", 0, |s, i| { let r = ta::linreg(s.b.c, i, s.n(0)); s.sets(&[(0, 0.0), (2, sign(s.b.c[i] - r))]); s.tint(0, s.b.c[i] >= r); hide_before(&s, s.n(0), &[0]); }
    line_s, "Line", 0, |s, i| { s.set(0, if s.f(0) <= 0.0 || (s.sc.last_day() - s.b.day[i]) as f64 + 1.0 <= s.f(0) { s.f(3) } else { f64::NAN }); }
    lin_end, "Linear Regression End Channel", 0, |s, i| {
        let (a, b) = (s.src(0), &s.b);
        let n = match s.int(1) { 0 => s.n(2), 1 if s.f(5) > 0.0 => (i + 1 - b.day.partition_point(|d| (*d as f64) < s.f(5)).min(i)).min(10_000), 1 => (i + 1).min(10_000), _ => i + 1 - b.day.partition_point(|d| *d < b.day[i]) };
        if !s.sc.is_last_bar() { return s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, f64::NAN)]); }
        let end = if s.yes(6) && i > 0 { i - 1 } else { i };
        let n = n.min(end + 1);
        for k in 0..3 { s.o(k)[..=i].fill(f64::NAN); }
        if n < 2 { return; }
        let (m, g) = (ta::linreg(a, end, n), ta::slope(a, end, n));
        let d = s.f(3) * ((0..n).map(|j| (a[end - j] - (m - g * j as f64)).powi(2)).sum::<f64>() / n as f64).sqrt();
        for j in 0..n { let v = m - g * j as f64; (s.o(0)[end - j], s.o(1)[end - j], s.o(2)[end - j]) = (v, v + d, v - d); }
    }
    lin_slope, "Linear Regressive Slope", 0, |s, i| { s.set(0, ta::slope(s.src(0), i, s.n(3))); hide_before(&s, s.n(3), &[0]); }
    macd_s, "MACD", 4, |s, _i| { let (m, g) = macd(&s, s.src(0), [s.n(3), s.n(4), s.n(5)], s.int(6), s.int(6), 0); s.sets(&[(0, m), (1, g), (2, m - g), (3, 0.0)]); hide_before(&s, if s.int(6) == 0 { 2 } else { s.n(5) + s.n(3).max(s.n(4)) }, &[0, 1, 2, 3]); }
    macd_bi, "MACD Bollinger Bands - Improved", 6, |s, i| {
        let (kind, n) = (s.int(5), s.n(3));
        let (m, g) = macd(&s, s.src(0), [s.n(1), s.n(2), n], kind, kind, 0);
        s.x(4)[i] = (m - g).abs();
        let (av, sd) = (s.ma(kind, s.x(4), s.x(5), n), ta::stddev(s.x(4), i, n) * s.f(4));
        s.sets(&[(1, g), (3, g + av + sd), (4, g - av - sd), (5, 0.0)]);
        hide_before(&s, 2 * n + s.n(1).max(s.n(2)), &[1, 3, 4, 5]);
    }
    macd_bs, "MACD Bollinger Bands - Standard", 6, |s, _i| { macd_bands(&s, 2, 4); hide_before(&s, 2 * s.n(3) + s.n(1).max(s.n(2)), &[1, 2, 3, 4]); }
    macd_x, "MACD Crossover System", 4, |s, i| {
        macd(&s, s.src(0), [s.n(1), s.n(2), s.n(3)], s.int(4), s.int(4), 0);
        let (m, g, b) = (s.x(0), s.x(1), &s.b);
        let c = crate::t3::cross(m, g, i);
        let (up, down) = (c == 1, c == -1);
        let live = i >= s.n(1).max(s.n(2)) + s.n(3) - 1;
        marks(&s, up && live, down && live, (b.h[i] - b.l[i]) * s.f(5) / 100.0);
    }
    macd_lead, "MACD Leader", 8, |s, i| {
        let a = s.src(0);
        let (m, g) = macd(&s, a, [s.n(1), s.n(2), s.n(3)], s.int(4), s.int(5), 0);
        let mut v = 0.0;
        for (k, sign) in [(2usize, 1.0), (3, -1.0)] {
            let e = s.x(k)[i];
            s.x(k + 2)[i] = if e.is_nan() { 0.0 } else { a[i] - e };
            v += sign * (e + s.ma(s.int(4), s.x(k + 2), s.x(k + 4), s.n(k - 1)));
        }
        s.sets(&[(0, m), (1, g), (2, v), (3, 0.0)]);
        hide_before(&s, s.n(3) + s.n(1).max(s.n(2)), &[0, 1, 2, 3]);
    }
    macd_vw, "MACD-Volume Weighted", 1, |s, i| {
        s.x(0)[i] = single(s.src(3)[i] * s.b.v[i]);
        let w = |n: usize| { let n = n.min(i + 1); let v = sum32(&s.b.v[i + 1 - n..=i]); if v == 0.0 { 0.0 } else { (sum32(&s.x(0)[i + 1 - n..=i]) / v) as f64 } };
        s.set(0, single(w(s.n(0)) - w(s.n(1))));
        if i < s.n(2) + s.n(0).max(s.n(1)) { return s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, f64::NAN), (3, f64::NAN)]); }
        let g = s.ma(0, s.o(0), s.o(1), s.n(2));
        s.sets(&[(2, s.o(0)[i] - g), (3, 0.0)]);
    }
    mfi_bw, "Market Facilitation Index", 0, |s, i| { s.set(0, s.f(0) * over(s.b.h[i] - s.b.l[i], s.b.v[i])); }
    mfi_col, "Market Facilitation Index Colored", 0, |s, i| {
        let v = s.f(0) * over(s.b.h[i] - s.b.l[i], s.b.v[i]);
        let (p, q) = (was(s.o(0), i), if i > 0 { s.b.v[i - 1] } else { f64::NAN });
        let w = s.b.v[i];
        let case = if i == 0 || (v > p && w > q) { 1 } else if v < p && w < q { 2 } else if v > p && w < q { 3 } else if v < p && w > q { 4 } else { 0 };
        s.sets(&[(0, v), (1, 0.0), (2, 0.0), (3, 0.0), (4, 0.0)]);
        s.color(0, s.own(case));
    }
    structure, "Market Structure MSL/MSH", 2, |s, i| {
        let b = &s.b;
        s.x(0)[i] = if b.c[i] < b.o[i] { 0.0 } else if b.c[i] > b.o[i] { 1.0 } else { 2.0 };
        s.x(1)[i] = 0.0;
        for k in 0..3 { s.set(k, 0.0); }
        if i < 3 { return; }
        let (m, t) = (i - 2, s.x(0));
        let msl = t[i - 3] == 0.0 && t[m] == 0.0 && t[i - 1] == 1.0 && b.l[i - 3] > b.l[m] && b.l[i - 1] > b.l[m];
        let msh = t[i - 3] == 1.0 && t[m] == 1.0 && t[i - 1] == 0.0 && b.h[i - 3] < b.h[m] && b.h[i - 1] < b.h[m];
        if msl { s.o(1)[m] = 1.0; }
        if msh { s.o(0)[m] = 1.0; }
        if !msl && !msh { return; }
        let lab = s.x(1);
        let (kinds, same, value) = if msh { ((1.0, 2.0), 1.0, b.h) } else { ((3.0, 4.0), -1.0, b.l) };
        let prev = (0..m).rev().find(|j| lab[*j] == kinds.0 || lab[*j] == kinds.1);
        lab[m] = match prev { None => kinds.0, Some(j) if value[j] == value[m] => lab[j], Some(j) if (value[m] - value[j]) * same > 0.0 => kinds.0, _ => kinds.1 };
        s.o(2)[m] = lab[m];
        if !s.yes(0) { return; }
        let (name, color) = (["", "HH", "LH", "LL", "HL"][lab[m] as usize], if msh { s.sc.look(2).0 } else { s.sc.look(2).1 });
        let gap = (b.h[m] - b.l[m]) * s.f(1) / 100.0;
        let y = if msh { b.h[m] } else { b.l[m] };
        let t = if s.yes(2) { format!("{name} {}", s.price(y)) } else { name.into() };
        s.sc.text(m as i32 + 1, m, if msh { y + gap } else { y - gap }, &t, color, s.sc.look(2).2.max(8), if msh { 9 } else { 5 });
    }
    mcc, "McClellan Oscillator - 1 Chart", 2, |s, i| {
        let c = s.b.c[i];
        if i == 0 { (s.x(0)[0], s.x(1)[0]) = (c, c); return s.set(0, f64::NAN); }
        let next = |k: usize, a: f32, c: f64, b: f32| (s.x(k)[i - 1] as f32 * a + c as f32 * b) as f64;
        s.x(0)[i] = next(0, 0.9, c, 0.1);
        s.x(1)[i] = next(1, 0.95, if s.yes(0) { c.abs() } else { c }, 0.05);
        s.set(0, single(s.x(0)[i] - s.x(1)[i]));
    }
    mcc_sum, "McClellan Sum. Index - 1 Chart", 3, |s, i| {
        let c = s.b.c[i];
        if i == 0 { (s.x(0)[0], s.x(1)[0], s.x(2)[0]) = (c, c, 0.0); return s.set(0, f64::NAN); }
        (s.x(0)[i], s.x(1)[i]) = if c == 0.0 { (0.0, 0.0) } else { let next = |k: usize, a: f32, b: f32| (s.x(k)[i - 1] as f32 * a + c as f32 * b) as f64; (next(0, 0.9, 0.1), next(1, 0.95, 0.05)) };
        s.x(2)[i] = single(s.x(2)[i - 1] + if c == 0.0 { 0.0 } else { single(s.x(0)[i] - s.x(1)[i]) });
        s.set(0, s.x(2)[i]);
    }
    mom, "Momentum", 0, |s, i| {
        let (a, q) = (s.src(0), s.int(4) == 1);
        let p = back(a, i, s.n(3));
        if p.is_nan() { return s.sets(&[(0, f64::NAN), (1, f64::NAN)]); }
        s.sets(&[(0, if q { if p != 0.0 { a[i] / p * 100.0 } else { 0.0 } } else { a[i] - p }), (1, if q { 100.0 } else { 0.0 })]);
    }
    mom_trend, "Momentum Trend", 1, |s, i| {
        let (a, b) = (s.src(0), &s.b);
        let p = back(a, i, s.n(3));
        s.x(0)[i] = if p.is_nan() { f64::NAN } else if s.int(4) == 1 { if p != 0.0 { a[i] / p * 100.0 } else { 0.0 } } else { a[i] - p };
        if i <= s.n(3) { return s.sets(&[(0, f64::NAN), (1, f64::NAN)]); }
        let up = s.x(0)[i] > s.x(0)[i - 1];
        s.sets(&[(0, if up { b.h[i] } else { 0.0 }), (1, if up { 0.0 } else { b.l[i] })]);
    }
    mom_ma, "Momentum with Moving Average", 1, |s, i| {
        let (a, q) = (s.src(0), s.int(5) == 1);
        let p = back(a, i, s.n(3));
        s.x(0)[i] = if p.is_nan() { 0.0 } else if q { if p != 0.0 { a[i] / p * 100.0 } else { 0.0 } } else { a[i] - p };
        s.ma(2, s.x(0), s.o(1), s.n(4));
        s.sets(&[(0, s.x(0)[i]), (2, if q { 100.0 } else { 0.0 })]);
        hide_before(&s, s.n(3) + s.n(4), &[0, 1, 2]);
    }
    mfi, "Money Flow Index", 2, |s, i| {
        let (t, b) = (s.data(7), &s.b);
        let (p, n) = (was(t, i), s.n(2).min(i + 1));
        (s.x(0)[i], s.x(1)[i]) = if t[i] > p { (t[i] * b.v[i], 0.0) } else if t[i] < p { (0.0, t[i] * b.v[i]) } else { (0.0, 0.0) };
        let (u, d) = (ta::sum(s.x(0), i, n), ta::sum(s.x(1), i, n));
        s.set(0, if u + d > 0.0 { 100.0 * u / (u + d) } else { 0.0 });
        hide_before(&s, s.n(2), &[0]);
    }
    kama, "Moving Average - Adaptive", 0, |s, i| {
        let (a, n, o) = (s.src(0), s.n(3), s.o(0));
        let (f, w) = (2.0 / (s.f(4) + 1.0), 2.0 / (s.f(5) + 1.0));
        o[i] = if i < n { a[i] } else { o[i - 1] + (efficiency(a, i, n) * (f - w) + w).powi(2) * (a[i] - o[i - 1]) };
    }
    wave, "Moving Average - Adaptive Binary Wave", 4, |s, i| {
        let (a, n, k) = (s.src(0), s.n(1), s.x(0));
        if i < n { (k[i], s.x(2)[i], s.x(3)[i]) = (a[i], a[i], a[i]); return s.set(0, 0.0); }
        let (f, w) = (2.0 / (s.f(2) + 1.0), 2.0 / (s.f(3) + 1.0));
        k[i] = (k[i - 1] + (efficiency(a, i, n) * (f - w) + w).powi(2) * (a[i] - k[i - 1])) as f32 as f64;
        s.x(2)[i] = if k[i] < k[i - 1] { k[i] } else { s.x(2)[i - 1] };
        s.x(3)[i] = if k[i] > k[i - 1] { k[i] } else { s.x(3)[i - 1] };
        let lim = s.f(4) / 100.0 * ta::stddev(s.x(0), i, n);
        s.set(0, if k[i] - s.x(2)[i] > lim { 1.0 } else if s.x(3)[i] - k[i] > lim { -1.0 } else { 0.0 });
    }
    alma, "Moving Average - Arnaud Legoux", 0, |s, i| {
        let (a, n) = (s.src(0), s.n(1));
        if i + 1 < n { return s.set(0, f64::NAN); }
        let (m, w) = (s.f(3) * (n as f64 - 1.0), n as f64 / s.f(2).max(1e-6));
        let (u, d) = (0..n).fold((0.0, 0.0), |t, k| { let q = (-(k as f64 - m).powi(2) / (2.0 * w * w)).exp(); (t.0 + q * a[i + 1 - n + k], t.1 + q) });
        s.set(0, over(u, d));
    }
    ma_block, "Moving Average - Block", 1, |s, i| {
        let b = &s.b;
        s.x(0)[i] = s.tr();
        let r = s.ma(s.int(1), s.x(0), s.o(0), s.n(0));
        let r = if r.is_nan() { ta::sum(s.x(0), i, i + 1) / (i + 1) as f64 } else { r };
        if i + 1 < s.n(0) { return s.sets(&(0..11).map(|k| (k, f64::NAN)).collect::<Vec<_>>()); }
        for (k, no) in [(1, 2), (6, 3)] {
            let w = 0.5 * r * s.f(no);
            let (half, dir, top, mid, low) = if i + 1 == s.n(0) { (w, 1.0, b.h[i], b.h[i] - w, b.h[i] - 2.0 * w) } else {
                let (h, t, l) = (s.o(k)[i - 1], s.o(k + 2)[i - 1], s.o(k + 4)[i - 1]);
                if b.h[i] > t { (w, 1.0, b.h[i], b.h[i] - w, b.h[i] - 2.0 * w) } else if b.l[i] < l { (w, -1.0, b.l[i] + 2.0 * w, b.l[i] + w, b.l[i]) } else { (h, s.o(k + 1)[i - 1], t, s.o(k + 3)[i - 1], l) }
            };
            s.sets(&[(k, half), (k + 1, dir), (k + 2, top), (k + 3, mid), (k + 4, low)]);
            s.tint(k + 3, dir >= 0.0);
        }
    }
    ma_cum, "Moving Average - Cumulative", 1, |s, i| { let a = s.src(0); s.x(0)[i] = a[i] + if i > 0 { s.x(0)[i - 1] } else { 0.0 }; s.set(0, if i == 0 { f64::NAN } else { s.x(0)[i] / (i + 1) as f64 }); }
    dema, "Moving Average - Double Exponential", 2, |s, _i| { let e = s.ma(0, s.src(0), s.x(0), s.n(1)); let f = s.ma(0, s.x(0), s.x(1), s.n(1)); s.set(0, if _i < s.n(1) { f64::NAN } else { 2.0 * e - f }); }
    evwma, "Moving Average - Elastic Volume Weighted", 1, |s, i| {
        let b = &s.b;
        s.x(0)[i] = b.v[i] + if i > 0 { s.x(0)[i - 1] } else { 0.0 };
        let v = if s.yes(0) { s.x(0)[i] } else { ta::sum(b.v, i, s.n(1).min(i + 1)) };
        let w = over(b.v[i], v);
        for k in 0..3 { let a = s.src(2 + k); s.set(k, if i == 0 { a[0] } else if v == 0.0 { 0.0 } else { (1.0 - w) * s.o(k)[i - 1] + w * a[i] }); }
    }
    ema, "Moving Average - Exponential", 1, |s, i| { s.ma(0, s.src(0), s.x(0), s.n(3)); s.set(0, if i + 1 < s.n(3) { f64::NAN } else { s.x(0)[i] }); }
    erma, "Moving Average - Exponential Regression", 1, |s, i| { let a = s.src(0)[i]; s.x(0)[i] = if a > 0.0 { a.ln() } else { f64::NAN }; s.set(0, ta::linreg(s.x(0), i, s.n(1)).exp()); }
    gdema, "Moving Average - Generalized Double Exponential", 30, |s, i| {
        let (mut a, v, n): (&[f64], f64, usize) = (s.src(0), s.f(2), s.n(1));
        for k in 0..s.n(3).min(10) {
            let (x, y, z) = (s.x(3 * k), s.x(3 * k + 1), s.x(3 * k + 2));
            z[i] = (1.0 + v) * s.ma(0, a, x, n) - v * s.ma(0, x, y, n);
            a = z;
        }
        s.set(0, if i < s.n(1) * s.n(3) { f64::NAN } else { a[i] });
    }
    hull, "Moving Average - Hull", 3, |s, _i| {
        let (a, n) = (s.src(0), s.n(1));
        let v = 2.0 * s.ma(3, a, s.x(0), (n / 2).max(1)) - s.ma(3, a, s.x(1), n);
        s.x(2)[s.i] = if v.is_nan() { a[s.i] } else { v };
        let m = (n as f64).sqrt().round() as usize;
        s.ma(3, s.x(2), s.o(0), m.max(1));
        hide_before(&s, n + m - 1, &[0]);
    }
    ma_lr, "Moving Average - Linear Regression", 0, |s, _i| { s.ma(1, s.src(0), s.o(0), s.n(3)); }
    ma_move, "Moving Average - Move-Adjusted", 0, |s, i| {
        if i + s.n(2).max(s.n(1) + 1) < s.sc.len() { return s.set(0, f64::NAN); }
        let (a, n) = (s.src(0), s.n(1).min(i));
        let (u, d) = (0..n).fold((0.0, 0.0), |t, k| { let w = (a[i - k] - a[i - k - 1]).abs(); (t.0 + w * a[i - k], t.1 + w) });
        s.set(0, if d > 0.0 { u / d } else { a[i] });
    }
    sma, "Moving Average - Simple", 0, |s, _i| { s.ma(2, s.src(0), s.o(0), s.n(3)); }
    sma_z, "Moving Average - Simple Skip Zeros", 0, |s, i| { let v = s.ma(5, s.src(0), s.o(0), s.n(3)); s.set(0, if i + 1 < s.n(3) { f64::NAN } else if v.is_nan() { 0.0 } else { v }); }
    smma, "Moving Average - Smoothed", 0, |s, _i| { s.ma(6, s.src(0), s.o(0), s.n(1)); }
}
