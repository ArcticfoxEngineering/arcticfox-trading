use crate::t1::{put_bars, rsi};
use crate::t2::{dwell, stay, stoch};
use crate::tab::*;

pub fn weighted(a: &[f64], i: usize, n: usize, w: impl Fn(usize) -> f64) -> f64 {
    let (u, d) = (0..n.min(i + 1)).fold((0.0, 0.0), |t, k| (t.0 + w(k) * a[i - k], t.1 + w(k)));
    if d > 0.0 { u / d } else { a[i] }
}
pub fn vidya(a: &[f64], out: &mut [f64], i: usize, n: f64, dev: usize, reference: f64) -> f64 {
    let sd = single(ta::stddev(a, i, dev));
    out[i] = if i == 0 || sd.is_nan() || out[i - 1].is_nan() { a[i] } else { let k = (2.0 / (n + 1.0)) as f32 * (sd as f32 / reference as f32); (k * a[i] as f32 + (1.0 - k) * out[i - 1] as f32) as f64 };
    out[i]
}
fn at_start(s: &St, a: &[f64], chart: bool, unit: i32, len: i32) -> f64 {
    let i = s.i;
    s.x(0)[i] = if i == 0 || !chart && s.period(unit, len, i) != s.period(unit, len, i - 1) { a[i] } else { s.x(0)[i - 1] };
    s.x(0)[i]
}
pub fn step(a: &[f64], i: usize) -> f64 {
    if i == 0 || a[i] == a[i - 1] { 0.0 } else { (a[i] - a[i - 1]).signum() }
}
pub fn grow(o: &mut [f64], i: usize, v: f64) -> f64 {
    o[i] = v + if i > 0 && o[i - 1].is_finite() { o[i - 1] } else { 0.0 };
    o[i]
}
pub fn avg(kind: i32, a: &[f64], out: &mut [f64], i: usize, n: usize) -> f64 {
    let unset = |v: f64| v == 0.0 || !v.is_finite();
    let part = n.min(i + 1);
    let skip = |at: usize| { let w: Vec<f64> = a[at + 1 - n.min(at + 1)..=at].iter().cloned().filter(|v| *v != 0.0).collect(); if w.is_empty() { f64::NAN } else { w.iter().sum::<f64>() / w.len() as f64 } };
    out[i] = match kind {
        0 if i == 0 => f64::NAN,
        0 => {
            let k = 2.0 / (part as f32 + 1.0);
            if unset(out[i - 1]) { out[i - 1] = a[i - 1]; }
            out[i - 1] + k as f64 * (a[i] - out[i - 1])
        }
        1 => ta::linreg(a, i, n),
        3 => (0..part).map(|k| a[i - k] * (part - k) as f64).sum::<f64>() / (part * (part + 1) / 2) as f64,
        4 if i == 0 => f64::NAN,
        4 => {
            if unset(out[i - 1]) { out[i - 1] = skip(i - 1); }
            if unset(out[i - 1]) { f64::NAN } else { out[i - 1] + (a[i] - out[i - 1]) / n as f64 }
        }
        5 => skip(i),
        6 if i + 1 < n => f64::NAN,
        6 if i + 1 == n => ta::sum(a, i, n) / n as f64,
        6 => (out[i - 1] * (n as f64 - 1.0) + a[i]) / n as f64,
        _ => (sum32(&a[i + 1 - part..=i]) / part as f32) as f64,
    } as f32 as f64;
    out[i]
}
pub fn avg0(kind: i32, a: &[f64], out: &mut [f64], i: usize, n: usize) -> f64 {
    let v = avg(kind, a, out, i, n);
    if v.is_finite() { v } else { 0.0 }
}
pub fn cross(a: &[f64], b: &[f64], i: usize) -> i32 {
    if i == 0 { return 0; }
    let (x2, y2, mut p) = (a[i], b[i], i - 1);
    let (mut x1, mut y1) = (a[p], b[p]);
    while x2 != y2 && x1 == y1 && p > 0 && p + 100 > i { p -= 1; (x1, y1) = (a[p], b[p]); }
    if x1 > y1 && x2 < y2 { -1 } else if x1 < y1 && x2 > y2 { 1 } else { 0 }
}
fn rsi_lines(s: &St) {
    let r = rsi(s, s.src(0), s.n(3), s.int(7), 0) - if s.yes(8) { 50.0 } else { 0.0 };
    let off = if s.yes(8) { 50.0 } else { 0.0 };
    s.sets(&[(0, r), (1, s.f(5) - off), (2, s.f(6) - off)]);
    s.ma(s.int(7), s.o(0), s.o(3), s.n(4));
}
fn fit(y: &[f64], d: usize) -> [f64; 5] {
    let (n, m) = (y.len(), d + 1);
    let mut e = [[0.0; 6]; 5];
    for (k, v) in y.iter().enumerate() {
        let x = 2.0 * k as f64 / (n - 1).max(1) as f64 - 1.0;
        for r in 0..m { for c in 0..m { e[r][c] += x.powi((r + c) as i32); } e[r][5] += v * x.powi(r as i32); }
    }
    for c in 0..m {
        let p = (c..m).max_by(|a, b| e[*a][c].abs().total_cmp(&e[*b][c].abs())).unwrap();
        e.swap(c, p);
        if e[c][c].abs() < 1e-12 { return [f64::NAN; 5]; }
        for r in 0..m { if r != c { let q = e[r][c] / e[c][c]; for k in c..6 { e[r][k] -= q * e[c][k]; } } }
    }
    std::array::from_fn(|k| if k < m { e[k][5] / e[k][k] } else { 0.0 })
}
pub fn pivots(kind: i32, open: f64, [o, h, l, c]: [f64; 4]) -> [f64; 33] {
    const NO: f64 = f64::NAN;
    let (w, mean, half) = (h - l, (h + l + c) / 3.0, (h + l) / 2.0);
    let (mut r, mut s, mut rh, mut sh, mut hi, mut lo) = ([NO; 11], [NO; 11], [NO; 5], [NO; 5], NO, NO);
    let (p, base, whole, between): (f64, f64, &[f64], &[f64]) = match kind {
        2 => ((open + h + l + c) / 4.0, 0.0, &[], &[]),
        3 => ((h + l + 2.0 * open) / 4.0, 0.0, &[], &[]),
        5 => (mean, c, &[1.1 / 12.0, 1.1 / 6.0, 1.1 / 4.0, 1.1 / 2.0], &[1.1 / 18.0, 1.1 / 9.0, 1.1 / 5.0, 1.1 / 3.0, 1.1 / 1.33]),
        6 => ((h + l + if c < o { l + c } else if c > o { h + c } else { 2.0 * c }) / 4.0, 0.0, &[], &[]),
        7 => (mean, mean, &[0.5, 0.618, 1.0], &[]),
        11 => (mean, mean, &[0.618, 1.272, 2.0, 2.618], &[0.5, 1.0, 1.618]),
        12 => (open, open, &[0.0; 4], &[0.0; 3]),
        13 => (mean, mean, &[0.382, 0.618, 1.0], &[]),
        15 => (mean, mean, &[0.5, 1.0], &[NO, 0.618, 1.382]),
        18 => (mean, mean, &[0.75], &[]),
        19 => { let p = (h + l + 2.0 * open) / 4.0; (p, p, &[2.0], &[]) }
        21 => (open, open, &[0.618, 1.0, 1.618, 2.618, 3.0], &[0.382, 0.786, 1.27, 2.0]),
        23 => (mean, mean, &[0.5, 0.618, 1.0, 1.382, 1.618, 2.0, 2.618], &[]),
        24 => (c, c, &[], &[]),
        26 => (mean, mean, &[0.382, 0.618, 0.786, 1.0, 1.382, 1.618, 2.0], &[]),
        27 => (open, open, &[0.382, 0.618, 1.0, 1.618, 2.0, 2.618, 3.0], &[0.236, 0.5, 0.786, 1.27]),
        _ => (mean, 0.0, &[], &[]),
    };
    for (k, m) in whole.iter().enumerate() { (r[k + 1], s[k + 1]) = (base + m * w, base - m * w); }
    for (k, m) in between.iter().enumerate() { (rh[k], sh[k]) = (base + m * w, base - m * w); }
    let floor = |n: usize| { let m = n as f64 - 1.0; if n == 1 { (2.0 * p - l, 2.0 * p - h) } else { (m * p + h - m * l, m * p - m * h + l) } };
    for n in 1..=match kind { 0 => 10, 1..=4 | 8 | 17 => 4, 10 | 14 | 28 => 2, 6 => 1, _ => 0 } { (r[n], s[n]) = floor(n); }
    let mut both = |n: usize, up: f64, down: f64| (r[n], s[n]) = (up, down);
    match kind {
        1 => { both(3, h + w, 2.0 * p - 2.0 * h + l); both(4, p + 3.0 * w, p - 3.0 * w); }
        4 => for n in 3..=4 { let q = (n - 1) as f64 * w; both(n, p + q, p - q); },
        5 => both(5, h / l * c, 2.0 * c - h / l * c),
        9 => for n in 1..=3 { let q = n as f64 * p.max(0.0).sqrt().sqrt(); both(n, p + q, p - q); },
        10 | 28 => { let ((r1, s1), (r2, s2)) = (floor(1), floor(2)); both(3, r1 + w, s1 - w); both(4, r1 + w + r2 - r1, s1 - w - s1 + s2); }
        14 => { let ((_, s1), (r2, _)) = (floor(1), floor(2)); both(3, p - s1 + r2, p - r2 + s1); }
        16 => both(1, 2.0 * p - half, half),
        20 => { let d = (half - p).abs(); both(1, p + d, p - d); }
        22 => for (k, m) in [0.382, 0.618, 1.0, 1.272, 1.382, 1.618, 2.0, 2.272, 2.382, 2.618].iter().enumerate() { both(k + 1, p + m * (p - l), p - m * (h - p)); },
        24 => for (k, (a, b)) in [(0.0916, 0.0916), (0.183, 0.183), (0.275, 0.275), (0.555, 0.55), (0.8244, 0.8244), (1.0076, 1.0992)].iter().enumerate() { both(k + 1, c + a * w, c - b * w); },
        25 => { both(1, 2.0 * p - half, half); for n in 2..=5 { let q = 0.25 * (n - 1) as f64 * w; both(n, h + q, l - q); } }
        _ => {}
    }
    if kind == 28 { (hi, lo) = (2.0 * p - half, half); }
    for k in 0..match kind { 0 | 8 | 10 => 4, 1..=4 | 7 | 9 | 13 => 3, _ => 0 } {
        let (a, b) = if k == 0 { (p, p) } else { (r[k], s[k]) };
        (rh[k], sh[k]) = ((a + r[k + 1]) / 2.0, (b + s[k + 1]) / 2.0);
    }
    if kind == 17 {
        for (half, v) in [(&mut rh, &r), (&mut sh, &s)] { half[0] = (p + v[2]) / 2.0; half[1] = (half[0] + v[2]) / 2.0; half[2] = (v[2] + v[3]) / 2.0; }
        (r[4], s[4]) = (NO, NO);
    }
    [r[1], r[2], s[1], s[2], rh[0], rh[1], rh[2], r[3], sh[0], sh[1], sh[2], s[3], p, hi, lo, r[4], s[4], rh[3], sh[3], r[5], s[5], r[6], s[6], r[7], s[7], r[8], s[8], r[9], s[9], r[10], s[10], rh[4], sh[4]]
}
fn in_days(s: &St, no: usize) -> bool {
    let n = if s.f(no) < 1.0 { 1000.0 } else { s.f(no) };
    ((s.sc.last_day() - s.b.day[s.i]) as f64) < n
}
fn levels<const N: usize>(s: &St, new: bool, shown: bool, tick: bool, forward: i32, make: impl FnOnce() -> Option<[f64; N]>) {
    let i = s.i;
    let v = if !shown { [f64::NAN; N] } else if new { make().unwrap_or([f64::NAN; N]).map(|v| s.round(v, tick)) } else { std::array::from_fn(|k| s.o(k)[i - 1]) };
    for (k, v) in v.into_iter().enumerate() { s.set(k, v); if forward > 0 && v.is_finite() { s.ahead(k, forward); } }
}

studies! {
    herrick, "Herrick Payoff Index", 0, |s, i| {
        let b = &s.b;
        s.set(1, 0.0);
        if i == 0 { return s.set(0, 0.0); }
        let (m, was, z) = ((b.h[i] + b.l[i]) / 2.0, (b.h[i - 1] + b.l[i - 1]) / 2.0, b.nt[i - 1]);
        let a = if b.nt[i] <= 0.0 { z } else { b.nt[i] };
        let top = if s.int(2) == 2 { a.min(z) } else { a.max(z) };
        let old = s.o(0)[i - 1];
        let k = s.f(0) * b.v[i] * (m - was) * (1.0 + if m > was { 1.0 } else { -1.0 } * 2.0 * (a - z).abs() / top) / s.f(3);
        s.set(0, if top > 0.0 { if i > 1 { old + s.f(1) * (k - old) } else { k } } else { old });
    }
    hlines, "Horizontal Lines", 0, |s, i| {
        for k in 0..59 { s.o(k)[i] = s.f(k); }
        if i == 0 && s.yes(59) { for k in 1..59 { if s.sc.style(k) != af_sdk::sys::AF_DRAW_IGNORE { s.sc.set_look(k, 0); } } }
    }
    hlines_inc, "Horizontal Lines at Increment", 0, |s, i| {
        let (n, by_study, last) = (s.n(4).min(60), s.int(5) == 0, s.sc.len() - 1);
        let named = |t: &str| af_sdk::sys::DRAW_STYLES.iter().position(|x| *x == t).unwrap_or(0) as u32;
        if i == 0 {
            for k in 0..60 {
                if k >= n { s.sc.set_style(k, af_sdk::sys::AF_DRAW_IGNORE); continue; }
                if s.sc.style(k) == af_sdk::sys::AF_DRAW_IGNORE { s.sc.set_style(k, 0); }
                if by_study { s.sc.set_style(k, named("Line at Last Bar Left to Right")); }
                if k > 0 && s.yes(2) { s.sc.set_look(k, 0); }
            }
        }
        let on = if by_study { i == last } else { last - i < s.n(8) };
        let start = if !on { f64::NAN } else if by_study { s.sg(6).map_or(0.0, |a| { let v = back(a, i, s.int(7).max(0) as usize); if v.is_nan() { a[i] } else { v } }) } else { s.f(0) };
        for k in 0..n {
            let step = if !s.yes(3) { k as f64 } else if k % 2 == 1 { k.div_ceil(2) as f64 } else { -((k / 2) as f64) };
            s.o(k)[i] = start + step * s.f(1);
        }
    }
    initial, "Initial Balance", 4, |s, i| {
        const DAY: i64 = 86_400;
        let kind = s.int(0);
        let local = |k: usize| s.date(k) * DAY + s.b.time[k] as i64;
        let (start, len) = if s.int(7) == 0 { (s.int(1) as i64, (s.int(2) as i64 - s.int(1) as i64).rem_euclid(DAY)) } else { (s.sc.session().0 as i64, s.int(8) as i64 * 60 - 1) };
        let begin = |k: usize| {
            let d = (local(k) - start).div_euclid(DAY);
            (if kind == 1 || kind == 2 { d - (d + 4 - (kind == 1) as i64).rem_euclid(7) } else { d }) * DAY + start
        };
        let part = |k: usize| if kind == 3 { (local(k) - begin(k)) / (60 * s.n(6) as i64) } else { 0 };
        let new = i == 0 || begin(i - 1) != begin(i) || part(i - 1) != part(i);
        let inside = local(i) <= begin(i) + len + if kind == 1 || kind == 2 { (s.n(3) as i64 - 1) * DAY } else { 0 };
        let (oh, ol) = if new { (f64::NAN, f64::NAN) } else { (s.x(0)[i - 1], s.x(1)[i - 1]) };
        (s.x(0)[i], s.x(1)[i]) = if inside { (oh.max(s.b.h[i]), ol.min(s.b.l[i])) } else if kind == 3 { (f64::NAN, f64::NAN) } else { (oh, ol) };
        s.x(2)[i] = if new { i as f64 } else { s.x(2)[i - 1] };
        let (h, l, from) = (s.x(0)[i], s.x(1)[i], s.x(2)[i] as usize);
        let (h, l) = if s.recent(5) { (h, l) } else { (f64::NAN, f64::NAN) };
        for k in 0..6 {
            let e = s.f(10 + k) * (h - l);
            s.flat(5 - k, from, s.round(h + e, s.yes(4)));
            s.flat(9 + k, from, s.round(l - e, s.yes(4)));
        }
        for (k, v) in [(6, h), (7, (h + l) / 2.0), (8, l)] { s.flat(k, from, v); }
    }
    island, "Island Reversal", 0, |s, i| {
        let b = &s.b;
        for k in 0..5 { s.set(k, if k > 0 && i > 0 { s.o(k)[i - 1] } else { 0.0 }); }
        if i == 0 { return; }
        if b.l[i] > b.h[i - 1] { s.sets(&[(1, 1.0), (3, i as f64)]); } else if b.h[i] < b.l[i - 1] { s.sets(&[(2, 1.0), (4, i as f64)]); }
        let (up, down) = (s.o(3)[i] as usize, s.o(4)[i] as usize);
        if s.o(1)[i] == 0.0 || s.o(2)[i] == 0.0 { return; }
        let (first, end) = (up.min(down), up.max(down));
        let above = up < down;
        let level = if above { b.h[first - 1].max(b.h[end]) } else { b.l[first - 1].min(b.l[end]) };
        if end - first > 1 && (first..end).all(|k| if above { b.l[k] >= level } else { b.h[k] <= level }) { (s.o(0)[first], s.o(0)[end - 1]) = (level, level); }
        let k = if above { 1 } else { 2 };
        s.sets(&[(k, 0.0), (k + 2, 0.0)]);
    }
    berg, "Jim Berg's Volatility System", 4, |s, i| {
        let b = &s.b;
        s.x(0)[i] = s.tr();
        let r = 2.0 * avg(4, s.x(0), s.x(1), i, 10).max(0.0);
        let r = if r.is_nan() { 0.0 } else { r };
        (s.x(2)[i], s.x(3)[i]) = (b.c[i] - r, b.c[i] + r);
        let (l, t) = if i < 21 { (f64::NAN, f64::NAN) } else { (if b.c[i] > ll(b.l, i, 20) + r { hh(s.x(2), i, 15) } else { 0.0 }, if b.c[i] < hh(b.h, i, 20) - r { ll(s.x(3), i, 15) } else { 0.0 }) };
        s.sets(&[(0, l), (1, t)]);
    }
    ma_time, "Moving Average - Time Period", 3, |s, i| {
        let a = s.src(0);
        let span = s.n(2) as i64 * [60, 86_400, 604_800, 2_592_000, 31_536_000, 1, 7_776_000][s.int(1).clamp(0, 6) as usize] * 1_000_000_000;
        grow(s.x(0), i, a[i]);
        grow(s.x(2), i, (a[i] != 0.0) as i32 as f64);
        let (t, cut) = (s.b.t, s.b.t[i] - span);
        let mut k = if i > 0 { s.x(1)[i - 1] as usize } else { 0 };
        while k < i && (t[k + 1] - cut).abs() <= (t[k] - cut).abs() { k += 1; }
        s.x(1)[i] = k as f64;
        let before = |x: &[f64]| if k > 0 { x[k - 1] } else { 0.0 };
        let count = s.x(2)[i] - before(s.x(2));
        s.set(0, if count > 0.0 { (s.x(0)[i] - before(s.x(0))) / count } else { f64::NAN });
    }
    ma_tri, "Moving Average - Triangular", 1, |s, i| {
        let (a, n) = (s.src(0), s.n(3));
        avg(2, a, s.x(0), i, n.div_ceil(2));
        avg(2, s.x(0), s.o(0), i, n / 2 + 1);
        if i < n { s.set(0, f64::NAN); }
    }
    tema, "Moving Average - Triple Exp", 3, |s, i| {
        let n = s.n(1);
        let a = avg(0, s.src(0), s.x(0), i, n);
        let b = avg(0, s.x(0), s.x(1), i, n);
        let c = avg(0, s.x(1), s.x(2), i, n);
        s.set(0, if i < n { f64::NAN } else { 3.0 * a - 3.0 * b + c });
    }
    ma_vidya, "Moving Average - Variable Index Dynamic", 0, |s, i| {
        if i + 2 < s.n(2) { return s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, f64::NAN)]); }
        let v = vidya(s.src(0), s.o(0), i, s.f(1), s.n(2), s.f(3).max(1e-9));
        s.sets(&[(1, v * (1.0 + s.f(4) / 100.0)), (2, v * (1.0 - s.f(4) / 100.0))]);
    }
    ma_vol_move, "Moving Average - Volume Move-Adjusted", 0, |s, i| {
        let (a, v, n) = (s.src(0), s.b.v, s.n(1));
        if i + if s.n(2) < n { n + 1 } else { s.n(2) } < s.sc.len() { return s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, f64::NAN)]); }
        let mv = |k: usize| if i > k { (a[i - k] - a[i - k - 1]).abs() } else { 0.0 };
        let (m, w) = (weighted(a, i, n, mv), weighted(a, i, n, |k| v[i - k]));
        s.sets(&[(0, m), (1, w), (2, (m + w) / 2.0)]);
    }
    vwma, "Moving Average - Volume Weighted", 0, |s, i| {
        let (v, n) = (s.b.v, s.n(1));
        let vol: f64 = (0..n.min(i + 1)).map(|k| v[i - k]).sum();
        s.set(0, if i < n || vol == 0.0 { f64::NAN } else { weighted(s.src(0), i, n, |k| v[i - k]) });
    }
    ma_all, "Moving Average - Weight Volume Move-Adjusted", 0, |s, i| {
        let (a, v, n) = (s.src(0), s.b.v, s.n(1));
        if i + if s.n(2) < n { n + 1 } else { s.n(2) } < s.sc.len() { return s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, f64::NAN), (3, f64::NAN)]); }
        let mv = |k: usize| if i > k { (a[i - k] - a[i - k - 1]).abs() } else { 0.0 };
        let (m, w, l) = (weighted(a, i, n, mv), weighted(a, i, n, |k| v[i - k]), avg(3, a, s.o(2), i, n));
        s.sets(&[(0, m), (1, w), (2, l), (3, (m + w + l) / 3.0)]);
    }
    wma, "Moving Average - Weighted", 0, |s, i| { avg(3, s.src(0), s.o(0), i, s.n(3)); }
    ma_wilder, "Moving Average - Welles Wilders", 0, |s, i| { avg(4, s.src(0), s.o(0), i, s.n(1)); }
    zlema, "Moving Average - Zero Lag Exponential", 1, |s, i| {
        let (a, n) = (s.src(1), s.n(0));
        let old = back(a, i, n / 2);
        s.x(0)[i] = if old.is_nan() { a[i] } else { 2.0 * a[i] - old };
        s.ma(0, s.x(0), s.o(0), n);
    }
    ma_cross_avg, "Moving Average Crossover", 1, |s, i| {
        for (x, k) in [(0, 0), (1, 3)] { avg(s.int(k), s.src(k + 1), s.x(x), i, s.n(k + 2)); }
        let c = cross(s.x(0), s.x(1), i) * if s.n(2) <= s.n(5) { 1 } else { -1 };
        let v = [s.x(0)[i], s.x(1)[i], if c == 1 { s.b.l[i] } else { 0.0 }, if c == -1 { s.b.h[i] } else { 0.0 }];
        for (k, v) in v.into_iter().enumerate() { s.set(k, if i < s.n(2).max(s.n(5)) { f64::NAN } else { v }); }
    }
    ma_cross, "Moving Average Crossover - Buy/Sell", 0, |s, i| {
        for (o, k) in [(0, 0), (1, 3)] { avg(s.int(k + 1), s.src(k), s.o(o), i, s.n(k + 2)); }
        let c = cross(s.o(0), s.o(1), i);
        s.set(2, match c { 1 => s.b.l[i], -1 => s.b.h[i], _ => 0.0 });
        s.tint(2, c == 1);
    }
    ma_diff, "Moving Average Difference", 2, |s, i| { let a = s.src(0); let d = avg(s.int(4), a, s.x(0), i, s.n(2)) - avg(s.int(4), a, s.x(1), i, s.n(3)); s.set(0, if i < s.n(2).max(s.n(3)) { f64::NAN } else { d }); }
    ma_env, "Moving Average Envelope", 0, |s, i| { let m = avg(s.int(4), s.src(0), s.o(2), i, s.n(5)); let d = if s.int(1) == 0 { m * s.f(3) } else { s.f(7) }; if i + 1 < s.n(5) { s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, f64::NAN)]); } else { s.sets(&[(0, m + d), (1, m - d)]); } }
    mas, "Moving Averages", 0, |s, i| { for k in 0..3 { avg(s.int(3 * k), s.src(3 * k + 1), s.o(k), i, s.n(3 * k + 2)); } }
    mlr, "Moving Linear Regression", 0, |s, i| { s.set(0, ta::linreg(s.src(0), i, s.n(2))); }
    median, "Moving Median", 0, |s, i| {
        let n = s.n(1).min(i + 1);
        let mut v = s.src(0)[i + 1 - n..=i].to_vec();
        v.sort_by(f64::total_cmp);
        s.set(0, (v[n / 2] + v[(n - 1) / 2]) / 2.0);
    }
    negate, "Multiply Bars By -1", 0, |s, i| { let b = &s.b; put_bars(&s, [-b.o[i], -b.l[i], -b.h[i], -b.c[i]]); }
    murrey, "Murrey Math", 0, |s, i| {
        for k in 0..25 { s.o(k)[i] = f64::NAN; }
        if !s.sc.is_last_bar() { return; }
        for k in 0..25 { s.o(k)[..=i].fill(f64::NAN); }
        let width = if s.int(7) > 0 { s.f(7) } else { 4.0 * 2f64.powi(s.int(3).clamp(0, 7)) };
        let n = (width * s.f(5)).round().max(2.0) as usize;
        let end = if s.yes(1) || s.f(2) <= 0.0 { i } else { s.b.day.partition_point(|d| *d as f64 <= s.f(2)).max(1) - 1 };
        let from = (end + 1).saturating_sub(n);
        let (h, l) = (hh(s.b.h, end, n), ll(s.b.l, end, n));
        if h <= l || h <= 0.0 { return; }
        let scale = if h > 25.0 { 10f64.powf((0.4 * h).log10().ceil()) } else { 100.0 * 8f64.powf((0.005 * h).log(8.0).trunc()) };
        let square = scale / 8f64.powf({ let m = (scale / (h - l)).log(8.0); if m <= 0.0 { 0.0 } else { m.trunc() + 1.0 } });
        let frame = square * 2f64.powf((((h - l) / square).log2() + 0.00001).trunc() - 1.0);
        let base = (((h + l) / 2.0 / frame).round() - 1.0) * frame;
        for k in 0..25 { s.o(k)[from..=i].fill(s.round(base + (k as f64 - 8.0) / 8.0 * 2.0 * frame, s.yes(6))); }
    }
    narrow, "Narrow Range Bar", 1, |s, i| {
        let b = &s.b;
        s.x(0)[i] = s.tr();
        let size = |k: usize| if s.yes(3) { (b.o[k] - b.c[k]).abs() } else { b.h[k] - b.l[k] };
        let yes = match s.int(2) {
            0 => { let n = s.n(0); i >= n && (1..=n).all(|k| size(i - k) >= size(i)) }
            1 => { let (n, g) = (s.n(1), s.n(4)); let r = |k: usize| hh(b.h, k, g) - ll(b.l, k, g); i >= n && (1..=(n + 1).saturating_sub(g)).filter(|k| i - k + 1 >= g).all(|k| r(i - k) >= r(i)) }
            _ => { avg(s.int(6), s.x(0), s.o(1), i, s.n(5)); i >= s.n(5) && i > 0 && b.h[i] - b.l[i] < s.o(1)[i - 1] }
        };
        s.set(0, yes as i32 as f64);
        if yes && s.int(2) == 1 { for k in 1..s.n(4) { if k <= i { s.o(0)[i - k] = 1.0; s.sc.second(0, i - k, true); } } }
    }
    nvi, "Negative Volume Index", 0, |s, i| { let a = s.src(0); s.set(0, if i == 0 { s.f(2) } else { s.o(0)[i - 1] * if s.b.v[i] < s.b.v[i - 1] { over(a[i], a[i - 1]) } else { 1.0 } }); }
    pvi, "Positive Volume Index", 0, |s, i| { let a = s.src(0); s.set(0, if i == 0 { s.f(2) } else { s.o(0)[i - 1] * if s.b.v[i] > s.b.v[i - 1] { over(a[i], a[i - 1]) } else { 1.0 } }); }
    norm_vol, "Normalized Volume", 1, |s, i| {
        let m = avg(s.int(1), s.b.v, s.x(0), i, s.n(0));
        let v = if m == 0.0 || m.is_nan() { if i > 0 { s.o(0)[i - 1] } else { f64::NAN } } else { 100.0 * s.b.v[i] / m };
        if i + 1 < s.n(0) { s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, f64::NAN)]); } else { s.sets(&[(0, v), (1, s.f(2)), (2, s.f(3))]); }
    }
    trades_n, "Number of Trades", 0, |s, i| { s.set(0, s.b.nt[i]); }
    oi, "Open Interest", 0, |s, i| { s.set(0, s.b.nt[i]); }
    oboi, "On Balance Open Interest", 0, |s, i| { if i == 0 { s.set(0, f64::NAN); } else { grow(s.o(0), i, step(s.b.c, i) * s.b.nt[i]); } }
    oboi_n, "On Balance Open Interest - Short Term", 1, |s, i| { s.x(0)[i] = step(s.b.c, i) * s.b.nt[i]; s.set(0, if i < s.n(0) { f64::NAN } else { ta::sum(s.x(0), i, s.n(0)) }); }
    obv, "On Balance Volume", 0, |s, i| { let v = step(s.b.c, i) * s.b.v[i]; if i == 0 { s.set(0, f64::NAN); } else if s.yes(0) && s.new_day() { s.set(0, v); } else { grow(s.o(0), i, v); } }
    obv_n, "On Balance Volume - Short Term", 1, |s, i| { s.x(0)[i] = step(s.b.c, i) * s.b.v[i]; s.set(0, ta::sum(s.x(0), i, s.n(3))); }
    obv_ma, "On Balance Volume with Mov Avg", 2, |s, i| {
        grow(s.x(0), i, step(s.b.c, i) * s.b.v[i]);
        avg(2, s.x(0), s.x(1), i, s.n(4));
        let on = |v: f64| if i < s.n(4) { f64::NAN } else { v };
        s.sets(&[(0, on(s.x(0)[i])), (1, on(s.x(1)[i]))]);
    }
    framing, "One Time Framing", 4, |s, i| {
        let b = &s.b;
        s.sets(&[(0, 0.0), (1, 0.0)]);
        if i < 2 { return; }
        let m = i - 1;
        let (hu, lu, hd, ld) = (b.h[m] > b.h[m - 1], b.l[m] > b.l[m - 1], b.h[m] < b.h[m - 1], b.l[m] < b.l[m - 1]);
        for (o, k, enter, on, y) in [(0, 0, hu && lu, b.h[m] >= b.h[m - 1] && lu, b.l[m] * (1.0 - s.f(0) / 100.0)), (1, 2, hd && ld, hd && b.l[m] <= b.l[m - 1], b.h[m] * (1.0 + s.f(0) / 100.0))] {
            let (entered, was) = (s.x(k)[m - 1] > 0.0, s.x(k + 1)[m - 1] > 0.0);
            let is = (entered || was) && on;
            (s.x(k)[m], s.x(k + 1)[m]) = (enter as i32 as f64, is as i32 as f64);
            s.o(o)[m] = if is != was { y } else { 0.0 };
            s.sc.second(o, m, was);
        }
    }
    outside, "Outside Bar", 0, |s, i| { let b = &s.b; s.set(0, (i > 0 && if s.yes(0) { b.h[i] >= b.h[i - 1] && b.l[i] < b.l[i - 1] || b.h[i] > b.h[i - 1] && b.l[i] <= b.l[i - 1] } else { b.h[i] > b.h[i - 1] && b.l[i] < b.l[i - 1] }) as i32 as f64 * b.h[i]); }
    parabolic, "Parabolic", 5, |s, i| {
        let (h, l, o) = (s.src(0), s.src(1), s.o(0));
        let (e, f, lo, hi, d) = (s.x(0), s.x(1), s.x(2), s.x(3), s.x(4));
        let (start, inc, top) = (s.f(3), s.f(4), s.f(5));
        if i == 0 { (o[0], e[0], f[0], lo[0], hi[0], d[0]) = (f64::NAN, 0.0, 0.0, l[0], h[0], 0.0); return; }
        (e[i], f[i], lo[i], hi[i], d[i], o[i]) = (e[i - 1], f[i - 1], lo[i - 1], hi[i - 1], 0.0, f64::NAN);
        if d[i - 1] == 0.0 {
            f[i] = start;
            (lo[i], hi[i]) = (lo[i].min(l[i]), hi[i].max(h[i]));
            if h[i] > h[i - 1] && l[i] > l[i - 1] { (e[i], o[i], d[i]) = (h[i], lo[i], 2.0); } else if h[i] < h[i - 1] && l[i] < l[i - 1] { (e[i], o[i], d[i]) = (l[i], hi[i], 1.0); }
            return;
        }
        let long = d[i - 1] == 2.0;
        d[i] = d[i - 1];
        if long && e[i - 1] < h[i - 1] { (e[i], f[i]) = (h[i - 1], f[i - 1] + inc); }
        if !long && e[i - 1] > l[i - 1] { (e[i], f[i]) = (l[i - 1], f[i - 1] + inc); }
        f[i] = f[i].min(top);
        o[i] = o[i - 1] + f[i] * (e[i] - o[i - 1]);
        let (b, mut gap) = (&s.b, 0.0);
        let new_date = s.date(i) != s.date(i - 1);
        let (before_h, before_l) = (if i < 2 || h[i - 1] >= l[i - 2] { h[i - 1] } else { l[i - 2] }, if i < 2 || l[i - 1] <= h[i - 2] { l[i - 1] } else { h[i - 2] });
        if s.yes(6) && new_date && b.o[i] > before_h { gap = b.o[i] - b.c[i - 1]; o[i] = o[i - 1] + gap; e[i] = e[i - 1] + gap; }
        if s.yes(6) && new_date && b.o[i] < before_l { gap = b.c[i - 1] - b.o[i]; o[i] = o[i - 1] - gap; e[i] = e[i - 1] - gap; }
        let (l2, h2) = if i >= 2 { (l[i - 2], h[i - 2]) } else { (l[i - 1], h[i - 1]) };
        if gap == 0.0 && long && (o[i] > l[i - 1] || o[i] > l2) { o[i] = l[i - 1].min(l2); } else if gap == 0.0 && !long && (o[i] < h[i - 1] || o[i] < h2) { o[i] = h[i - 1].max(h2); }
        if long && o[i] >= l[i] { (d[i], o[i], f[i], e[i]) = (1.0, e[i], start, l[i]); } else if !long && o[i] <= h[i] { (d[i], o[i], f[i], e[i]) = (2.0, e[i], start, h[i]); }
    }
    pct_open, "Percent Change Since Open", 1, |s, i| { let o = at_start(&s, s.src(4), s.int(0) == 1, s.int(5), s.int(6)); s.sets(&[(0, s.f(3) * over(s.src(1)[i] - o, o)), (1, 0.0)]); }
    chg_open, "Price Change Since Open", 1, |s, i| { let o = at_start(&s, s.src(3), s.int(0) == 1, s.int(1), s.int(2)); s.set(0, if o == 0.0 { 0.0 } else { s.f(5) * (s.src(4)[i] - o) }); }
    pct_close, "Percent Change Since Previous Close", 1, |s, i| {
        let a = s.src(1);
        s.x(0)[i] = if i == 0 { a[0] } else if s.new_day() { a[i - 1] } else { s.x(0)[i - 1] };
        let p = s.x(0)[i];
        s.sets(&[(0, s.f(3) * over(a[i] - p, p)), (1, 0.0)]);
    }
    ppo, "Percentage Price Oscillator", 2, |s, _i| { let a = s.src(3); let (l, n) = (s.ma(s.int(2), a, s.x(0), s.n(0)), s.ma(s.int(2), a, s.x(1), s.n(1))); s.set(0, if l == 0.0 { if _i > 0 { s.o(0)[_i - 1] } else { 0.0 } } else { 100.0 * (n - l) / l }); }
    period_ohlc, "Period OHLC-Variable Period", 5, |s, i| {
        let (unit, len) = (s.int(0), s.int(1));
        let new = i == 0 || s.period(unit, len, i) != s.period(unit, len, i - 1);
        let now = s.track(0, new, true);
        let from = s.x(4)[i] as usize;
        let v = if s.yes(2) { now } else if new { s.prior(0, unit, len, s.f(3), s.yes(8)).unwrap_or([f64::NAN; 4]) } else { [0, 1, 2, 3].map(|k| s.o(k)[i - 1]) };
        if new && s.yes(5) { s.sc.log(&format!("Period OHLC: period {} begins at bar {i}, values {v:?}", s.period(unit, len, i))); }
        let [o, h, l, c] = if s.recent(7) { v } else { [f64::NAN; 4] };
        for (k, v) in [(0, o), (1, h), (2, l), (3, c), (6, (o + h + l + c) / 4.0), (7, (h + l + c) / 3.0), (8, (h + l) / 2.0)] {
            if s.yes(2) && (!s.yes(9) || k == 0 || k == 3) { s.flat(k, from, v); } else { s.set(k, v); }
            if s.yes(6) { s.ahead(k, if s.int(4) == 0 { 10 } else { s.int(4) }); }
        }
    }
    pivot_day, "Pivot Points-Daily", 5, |s, i| {
        let new = s.new_day();
        s.track(0, new, !s.yes(17) || s.in_session(i));
        levels(&s, new, in_days(&s, 5), s.yes(6), if s.yes(11) { 20 } else { 0 }, || {
            let day = s.earlier(0).take(10).find(|p| p.2[3].is_finite() && (s.yes(7) || (s.b.day[p.0] + 4).rem_euclid(7) != 6));
            let mut v = day.map(|d| d.2);
            if let (true, Some(d)) = (s.yes(10) || s.yes(19), day) {
                let of = |w: i32| s.chart(9, w).map_or(f64::NAN, |a| a[d.1]);
                v = Some(if s.yes(10) && !s.yes(19) { [of(0), of(1), of(2), of(3)] } else { [d.2[0], d.2[1], d.2[2], of(3)] });
            }
            let mut open = s.b.o[i];
            if s.yes(12) && v.is_some() && s.b.day[i] == s.sc.last_day() { let (h, l, c) = (s.f(14), s.f(15), s.f(16)); (v, open) = (Some([(h + l + c) / 3.0, h, l, c]), s.f(13)); }
            Some(pivots(s.int(4), open, v?))
        });
    }
    pivot_var, "Pivot Points-Variable Period", 5, |s, i| {
        let (unit, len) = (s.int(0), s.int(1));
        let new = i == 0 || s.period(unit, len, i) != s.period(unit, len, i - 1);
        s.track(0, new, true);
        levels(&s, new, in_days(&s, 7), s.yes(4), if s.yes(6) { s.int(9) } else { 0 }, || {
            let v = s.prior(0, unit, len, s.f(3), s.yes(8));
            if s.yes(5) { s.sc.log(&format!("Pivot Points: period {} begins at bar {i}, from {v:?}", s.period(unit, len, i))); }
            Some(pivots(s.int(2), s.b.o[i], v?))
        });
    }
    pivot_rng, "Pivot Range-Variable Period", 5, |s, i| {
        let (unit, len) = (s.int(0), s.int(1));
        let new = i == 0 || s.period(unit, len, i) != s.period(unit, len, i - 1);
        s.track(0, new, true);
        levels(&s, new, in_days(&s, 7), s.yes(4), if s.yes(6) { 20 } else { 0 }, || {
            let v = s.prior(0, unit, len, s.f(3), s.yes(8));
            if s.yes(5) { s.sc.log(&format!("Pivot Range: period {} begins at bar {i}, from {v:?}", s.period(unit, len, i))); }
            let [_, h, l, c] = v?;
            let (p, m) = ((h + l + c) / 3.0, (h + l) / 2.0);
            Some([2.0 * p - m, p, p, m, m])
        });
    }
    pnf_boxes, "Point and Figure Box Count", 0, |s, i| { let (ty, p) = s.sc.bar_type(); s.set(0, s.sc.brick(i).filter(|_| ty == 17).map(|q| ((q.1 - q.0).abs() / (p[0] * s.tick())).round()).map_or(f64::NAN, |n| if n > 0.0 { n + 1.0 } else { 0.0 })); }
    pnf_turn, "Point and Figure Chart Reversal Marker", 0, |s, i| {
        let (ty, p) = s.sc.bar_type();
        s.set(0, 0.0);
        if i > 0 { s.o(0)[i - 1] = 0.0; }
        let d = p[0] * p[1].max(1.0) * s.tick();
        if let Some((a, z)) = s.sc.brick(i).filter(|_| ty == 17 && s.sc.is_last_bar()) { s.set(0, if z >= a { z - d } else { z + d }); }
    }
    fractal_eff, "Polarized Fractal Efficiency", 0, |s, i| {
        let (a, n) = (s.src(0), s.n(1));
        let v = if i < n { 0.0 } else {
            let path: f64 = (i + 2 - n..=i).map(|k| (a[k] - a[k - 1]).hypot(1.0)).sum();
            100.0 * (a[i] - a[i - n]).hypot(n as f64) / path * if a[i] < a[i - 1] { -1.0 } else { 1.0 }
        };
        s.set(0, v);
        s.ma(s.int(3), s.o(0), s.o(1), s.n(2));
    }
    poly, "Polynomial Regression Channel", 0, |s, i| {
        let (n, d) = (s.n(1) + 1, s.int(0).clamp(1, 4) as usize);
        for k in 0..5 { s.set(k, f64::NAN); }
        let last = s.sc.is_last_bar();
        if i + 1 < n || n <= d || s.yes(4) && !last { return; }
        let y = &s.b.c[i + 1 - n..=i];
        let e = fit(y, d);
        let at = |k: usize| { let x = 2.0 * k as f64 / (n - 1) as f64 - 1.0; e.iter().rev().fold(0.0, |v, c| v * x + c) };
        let sd = (y.iter().enumerate().map(|(k, v)| (v - at(k)).powi(2)).sum::<f64>() / n as f64).sqrt();
        if s.yes(4) { for k in 0..5 { s.o(k)[..=i].fill(f64::NAN); } }
        for k in if s.yes(4) { 0 } else { n - 1 }..n {
            let (m, j) = (at(k), i + 1 - n + k);
            for (o, q) in [(0, 0.0), (1, s.f(3)), (2, s.f(2)), (3, -s.f(2)), (4, -s.f(3))] { s.o(o)[j] = m + q * sd; }
        }
    }
    napoli, "Preferred Stochastic - DiNapoli", 0, |s, i| {
        let b = &s.b;
        let mut v = stoch(&s, b.h, b.l, b.c, s.n(3));
        if i < s.n(3) + s.n(4) + 1 { return s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, f64::NAN), (3, f64::NAN)]); }
        for k in 0..2 { let p = was(s.o(k), i); let w = if k == 0 { 2.0 / (s.f(4).max(1.0) + 1.0) } else { 1.0 / s.f(5).max(1.0) }; v = if p.is_nan() { v } else { p + (v - p) * w }; s.set(k, v); }
        s.sets(&[(2, s.f(6)), (3, s.f(7))]);
    }
    premier, "Premier Stochastic Oscillator", 3, |s, i| {
        s.set(0, stoch(&s, s.src(0), s.src(1), s.src(2), s.n(4)));
        s.ma(s.int(7), s.o(0), s.o(1), s.n(5));
        s.ma(s.int(7), s.o(1), s.o(2), s.n(6));
        let v = 0.1 * (s.o(s.int(3).clamp(0, 2) as usize)[i] - 50.0);
        s.x(0)[i] = if v.is_nan() { 0.0 } else { v };
        s.ma(s.int(9), s.x(0), s.x(1), s.n(8));
        let e = s.ma(s.int(9), s.x(1), s.x(2), s.n(8));
        s.set(3, if e.is_nan() { 0.0 } else { (e / 2.0).tanh() });
        s.sets(&[(4, s.f(10)), (5, s.f(11)), (6, s.f(12)), (7, s.f(13)), (8, 0.0)]);
    }
    prev_bar, "Previous Bar Close", 0, |s, i| { s.set(0, was(s.src(0), i)); }
    prev_line, "Previous Close Line", 1, |s, i| {
        s.x(0)[i] = if s.new_day() { if i > 0 { s.b.c[i - 1] } else { f64::NAN } } else { s.x(0)[i - 1] };
        if s.new_day() { s.o(0)[..i.saturating_sub(1)].fill(f64::NAN); }
        let last = s.b.day[i] == s.sc.last_day();
        let v = if s.yes(0) { s.sc.quote().map(|q| q.prev_close).filter(|p| *p > 0.0).unwrap_or(f64::NAN) } else { s.x(0)[i] };
        if last && s.new_day() && i > 0 { s.o(0)[i - 1] = v; }
        s.set(0, if last { v } else { f64::NAN });
    }
    pmo, "Price Momentum Oscillator", 0, |s, i| {
        let a = s.src(0);
        s.set(0, if i == 0 { 0.0 } else { 100.0 * over(a[i] - a[i - 1], a[i - 1]) });
        for (k, n, m) in [(1, s.f(1), 1.0), (2, s.f(2), 10.0)] { let old = if i > 1 { s.o(k)[i - 1] } else { 0.0 }; s.set(k, if i == 1 { m * s.o(k - 1)[i] } else { old + 2.0 / n * (m * s.o(k - 1)[i] - old) }); }
        s.ma(s.int(4), s.o(2), s.o(3), s.n(3));
    }
    pvt, "Price Volume Trend", 0, |s, i| { grow(s.o(0), i, if i == 0 { 0.0 } else { s.b.v[i] * over(s.b.c[i] - s.b.c[i - 1], s.b.c[i - 1]) }); }
    poiv, "Price, Open Interest, Volume", 1, |s, i| {
        let b = &s.b;
        s.x(0)[i] = single(step(b.c, i) * b.v[i] + if i > 0 { s.x(0)[i - 1] } else { 0.0 });
        if i == 0 { return s.set(0, 0.0); }
        let r = b.h[i].max(b.c[i - 1]) - b.l[i].min(b.c[i - 1]);
        s.set(0, if r > 0.0 { single(single(single(b.nt[i] * (b.c[i] - b.c[i - 1]) / r) + s.x(0)[i]) + s.o(0)[i - 1]) } else { s.o(0)[i - 1] });
    }
    qstick, "Q Stick", 1, |s, i| { s.x(0)[i] = s.b.c[i] - s.b.o[i]; s.ma(2, s.x(0), s.o(0), s.n(0)); }
    r2, "R Squared", 0, |s, i| {
        let (a, n) = (s.src(1), s.n(0));
        if i < n || n < 2 { return s.set(0, f64::NAN); }
        let (g, sd) = (ta::slope(a, i, n), ta::stddev(a, i, n));
        s.set(0, over(g * g * ((n * n - 1) as f64 / 12.0), sd * sd));
    }
    ravi, "RAVI", 2, |s, i| {
        let (a, st) = (s.src(0), (s.n(2).max(s.n(5)) as i64 - 2).max(0) as usize);
        if i < st { return s.set(0, f64::NAN); }
        let (l, n) = if i == st { (s.x(0)[i], s.x(1)[i]) = (a[i], a[i]); (a[i], a[i]) } else { (vidya(a, s.x(0), i, s.f(1), s.n(2), s.f(3).max(1e-9)), vidya(a, s.x(1), i, s.f(4), s.n(5), s.f(6).max(1e-9))) };
        s.set(0, single(n - l));
    }
    rsi_s, "RSI", 4, |s, _i| { rsi_lines(&s); }
    rsi_w, "RSI-W", 4, |s, _i| { rsi_lines(&s); }
    rsi_ts, "RSI-TS", 4, |s, i| {
        let (a, n) = (s.src(0), s.n(1));
        let nan = f64::NAN;
        if i < n { return s.sets(&[(0, nan), (1, nan), (2, nan), (3, nan)]); }
        let (net, all) = if i == n { ((a[i] - a[0]) / n as f64, (1..=i).map(|k| (a[k] - a[k - 1]).abs()).sum::<f64>() / n as f64) } else {
            let (d, w, p) = (a[i] - a[i - 1], 1.0 / n as f64, (s.x(2)[i - 1], s.x(3)[i - 1]));
            (p.0 + w * (d - p.0), p.1 + w * (d.abs() - p.1))
        };
        (s.x(2)[i], s.x(3)[i]) = (net, all);
        s.sets(&[(0, 50.0 * (if all != 0.0 { net / all } else { 0.0 } + 1.0)), (1, s.f(3)), (2, s.f(4))]);
        s.ma(2, s.o(0), s.o(3), s.n(5));
        if i < n + s.n(5) { s.set(3, nan); }
    }
    mohindar, "Rahul Mohindar Oscillator", 10, |s, i| {
        let mut a: &[f64] = s.src(5);
        let c = a;
        let mut sum = 0f32;
        for k in 0..10 { if s.ma(2, a, s.x(k), s.n(0)).is_nan() { s.x(k)[i] = a[i]; } a = s.x(k); sum += a[i] as f32; }
        let r = hh(c, i, s.n(1)) - ll(c, i, s.n(1));
        s.set(0, if r == 0.0 { 0.0 } else { (100.0 * (c[i] as f32 - sum / 10.0) / r as f32) as f64 });
        s.ma(0, s.o(0), s.o(1), s.n(2));
        s.ma(0, s.o(1), s.o(2), s.n(2));
        s.ma(0, s.o(0), s.o(3), s.n(3));
        let (p, q) = (s.o(2), s.o(1));
        let c = cross(p, q, i);
        let (up, down) = (c == 1, c == -1);
        let gap = s.f(4) * 0.01 * p[i];
        s.sets(&[(4, 0.0), (5, if up { p[i] - gap } else { 0.0 }), (6, if down { p[i] + gap } else { 0.0 })]);
    }
    walk, "Random Walk Index", 1, |s, i| {
        let b = &s.b;
        s.x(0)[i] = s.tr();
        if i < s.n(3) { return s.sets(&[(0, f64::NAN), (1, f64::NAN)]); }
        let (mut u, mut d, mut sum) = (0f64, 0f64, 0.0);
        for k in 1..=s.n(3) {
            sum += s.x(0)[i - k];
            let r = sum / k as f64 * (k as f64).sqrt();
            u = u.max(over(b.h[i] - b.l[i - k], r));
            d = d.max(over(b.h[i - k] - b.l[i], r));
        }
        s.sets(&[(0, u), (1, d)]);
    }
    range_pred, "Range Bar Predictor", 0, |s, i| {
        let (ty, p) = s.sc.bar_type();
        let r = p[0] * s.tick();
        s.sets(&if (3..=8).contains(&ty) && s.sc.is_last_bar() { [(0, s.b.l[i] + r), (1, s.b.h[i] - r)] } else { [(0, f64::NAN), (1, f64::NAN)] });
    }
    rei, "Range Expansion Index", 2, |s, i| {
        let b = &s.b;
        let (n, a1, a2, a3) = (s.n(0), s.n(1), s.n(2), s.n(3));
        let (x, y, advanced) = (s.src(6), s.src(7), s.int(8) == 1);
        let strict = advanced && s.int(9) == 1;
        let up = |v: f64, w: f64| if strict { v > w } else { v >= w };
        let meets = |h: f64, l: f64, t: &[f64], z: &[f64], k: usize| (up(h, back(t, i, k)) || up(h, back(t, i, k + 1))) && (up(back(z, i, k), l) || up(back(z, i, k + 1), l));
        let on = meets(b.h[i], b.l[i], x, y, a2) || meets(back(b.h, i, a1), back(b.l, i, a1), b.c, b.c, a3);
        s.x(0)[i] = on as i32 as f64;
        let factor = |k: usize| if advanced && k < i && s.x(0)[k + 1] == 0.0 { 0.0 } else { s.x(0)[k] };
        let sums = |e: usize| ((e + 1).saturating_sub(n)..=e).fold((0.0, 0.0), |t, k| { let j = k.saturating_sub(a1); let (p, q) = (b.h[k] - b.h[j], b.l[k] - b.l[j]); (t.0 + factor(k) * (p + q), t.1 + p.abs() + q.abs()) });
        let index = |e: usize, (u, d): (f64, f64)| if d > 0.0 { 100.0 * u / d } else if e > 0 { s.x(1)[e - 1] } else { 0.0 };
        let start = n + a1.max(a2).max(a3).max(s.n(4));
        if advanced && i > 0 {
            let t = sums(i - 1);
            s.x(1)[i - 1] = index(i - 1, t);
            if i > start { (s.o(0)[i - 1], s.o(1)[i - 1], s.o(2)[i - 1]) = (s.x(1)[i - 1], factor(i - 1), t.0); }
        }
        let t = sums(i);
        s.x(1)[i] = index(i, t);
        s.sets(&[(0, s.x(1)[i]), (1, s.x(0)[i]), (2, t.0), (3, t.1), (6, if i < start { f64::NAN } else { 0.0 })]);
        dwell(&s, 0, [s.f(4), s.f(5), s.f(5), s.f(10), s.f(11)], [4, 5, 7, 8], start);
    }
    roc_pct, "Rate Of Change - Percentage", 0, |s, i| { let a = s.src(0); let p = back(a, i, s.n(3)); s.set(0, if p.is_nan() { p } else { s.f(4) * over(a[i] - p, p) }); }
    roc_pts, "Rate Of Change - Points", 0, |s, i| { let a = s.src(0); s.set(0, a[i] - back(a, i, s.n(3))); }
    roc1, "Rate of Change Oscillator Type I", 4, |s, i| { let (a, n) = (s.src(0), s.n(1)); stay(&s, 100.0 * over(a[i], back(a, i, n)), 2, 2, 0, n); }
    roc2, "Rate of Change Oscillator Type II", 4, |s, i| {
        let (a, n) = (s.src(0), s.n(3));
        let v = 100.0 * over(a[i], back(a, i, n));
        s.set(0, if i < n { f64::NAN } else { v });
        let ratio = |a: &[f64]| 100.0 * over(a[i], a[i.saturating_sub(n)]);
        stay(&s, if v > s.f(4) { ratio(s.src(1)) } else if v < s.f(5) { ratio(s.src(2)) } else { v }, 6, 3, 0, n);
    }
    rmi, "Relative Momentum Index", 5, |s, i| {
        let (a, n, len) = (s.src(0), s.n(3), s.n(4));
        let m = a[i] - a[i.saturating_sub(n)];
        (s.x(0)[i], s.x(1)[i]) = (m.max(0.0), (-m).max(0.0));
        let (u, d) = (avg0(s.int(5), s.x(0), s.x(2), i, len), avg0(s.int(5), s.x(1), s.x(3), i, len));
        s.x(4)[i] = if u + d != 0.0 { 100.0 * u / (u + d) } else if i > 0 { s.x(4)[i - 1] } else { 0.0 };
        s.sets(&if i < n.max(len) { [0, 1, 2, 3].map(|k| (k, f64::NAN)) } else { [(0, s.x(4)[i]), (1, s.f(6)), (2, s.f(7)), (3, s.f(8))] });
    }
    rvi1, "Relative Vigor Index 1", 3, |s, i| {
        s.x(0)[i] = single(over(s.b.c[i] - s.b.o[i], s.b.h[i] - s.b.l[i]));
        s.x(1)[i] = avg0(s.int(1), s.x(0), s.x(1), i, s.n(0));
        s.x(2)[i] = avg0(s.int(3), s.x(0), s.x(2), i, s.n(2));
        vigor(&s, s.f(4), s.n(0).max(s.n(2)) - 1);
    }
    rvi2, "Relative Vigor Index 2", 7, |s, i| {
        let b = &s.b;
        let four = |f: &dyn Fn(usize) -> f64| { let v = |k: usize| f(i.saturating_sub(k)); single((v(0) + 2.0 * v(1) + 2.0 * v(2) + v(3)) / 6.0) };
        s.x(3)[i] = four(&|k| b.c[k] - b.o[k]);
        s.x(4)[i] = four(&|k| b.h[k] - b.l[k]);
        let r = b.h[i] - b.l[i];
        s.x(0)[i] = if r != 0.0 { (b.c[i] - b.o[i]) / r } else { s.x(3)[i.saturating_sub(1)] };
        s.x(1)[i] = single(avg0(s.int(1), s.x(3), s.x(5), i, s.n(0)) / avg0(s.int(1), s.x(4), s.x(6), i, s.n(0)));
        s.x(2)[i] = four(&|k| s.x(1)[k]);
        vigor(&s, s.f(2), s.n(0) + 5);
    }
    rotation, "Rotation Factor", 0, |s, i| {
        let b = &s.b;
        if s.new_day() { return s.set(0, if i == 0 { f64::NAN } else { 0.0 }); }
        grow(s.o(0), i, step(b.h, i) + step(b.l, i));
    }
    schaff, "Schaff Trend Cycle", 2, |s, i| {
        let (a, n) = (s.src(0), s.n(5));
        let r = |v: f64| v as f32 as f64;
        s.set(1, r(avg0(s.int(4), a, s.x(0), i, s.n(2)) - avg0(s.int(4), a, s.x(1), i, s.n(3))));
        for (from, raw, out) in [(1, 2, 3), (3, 4, 0)] {
            let (h, l) = (hh(s.o(from), i, n), ll(s.o(from), i, n));
            let old = |k: usize| if i > 0 { s.o(k)[i - 1] } else { 0.0 };
            let v = if h > l { r(100.0 * (s.o(from)[i] - l) / (h - l)) } else { old(raw) };
            s.sets(&[(raw, v), (out, if i == 0 { v } else { r(old(out) + s.f(6) * (v - old(out))) })]);
        }
        s.sets(&[(5, s.f(7)), (6, s.f(8))]);
    }
}
fn vigor(s: &St, off: f64, start: usize) {
    let i = s.i;
    if i < start { return s.sets(&[0, 1, 2, 3, 4].map(|k| (k, f64::NAN))); }
    let (q, turn) = (s.x(2)[i], cross(s.x(1), s.x(2), i));
    let gap = off / 100.0 * q;
    s.sets(&[(0, s.x(0)[i]), (1, s.x(1)[i]), (2, q), (3, if turn > 0 { q - gap } else { 0.0 }), (4, if turn < 0 { q + gap } else { 0.0 })]);
}
#[test]
fn pivot_levels_by_hand() {
    let v = pivots(0, 104.0, [101.0, 110.0, 100.0, 105.0]);
    assert_eq!((v[12], v[0], v[2], v[1], v[3], v[7], v[11]), (105.0, 110.0, 100.0, 115.0, 95.0, 120.0, 90.0));
    assert_eq!((v[4], v[8], v[5]), (107.5, 102.5, 112.5));
    let v = pivots(5, 104.0, [101.0, 110.0, 100.0, 105.0]);
    assert!((v[0] - (105.0 + 1.1 * 10.0 / 12.0)).abs() < 1e-9 && (v[16] - (105.0 - 5.5)).abs() < 1e-9);
    let v = pivots(6, 104.0, [101.0, 110.0, 100.0, 105.0]);
    assert_eq!((v[12], v[0], v[2]), (106.25, 112.5, 102.5));
    let v = pivots(10, 104.0, [101.0, 110.0, 100.0, 105.0]);
    assert_eq!((v[7], v[11], v[15], v[16]), (120.0, 90.0, 125.0, 85.0));
}
#[test]
fn sierra_averages_and_cross() {
    let a = [1.0, 2.0, 3.0, 4.0];
    let mut o = [f64::NAN; 4];
    for i in 0..4 { avg(2, &a, &mut o, i, 3); }
    assert_eq!((o[0], o[1], o[3]), (1.0, 1.5, 3.0));
    let mut e = [f64::NAN; 4];
    for i in 0..4 { avg(0, &a, &mut e, i, 3); }
    assert!((e[1] - (2.0 * 2.0 / 3.0 + 1.0 / 3.0)).abs() < 1e-6);
    let mut w = [f64::NAN; 4];
    for i in 0..4 { avg(4, &a, &mut w, i, 2); }
    assert_eq!((w[0], w[1]), (1.0, 1.5));
    assert_eq!(cross(&[1.0, 2.0, 3.0], &[2.0, 2.0, 2.0], 2), 1);
    assert_eq!(cross(&[3.0, 2.0, 3.0], &[2.0, 2.0, 2.0], 2), 0);
}
