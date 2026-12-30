use crate::base::*;
use crate::more5::{prev_day, same_day};

const DAY: i64 = 86_400_000_000_000;
fn day(b: &Bars, i: usize) -> i64 { b.t[i].div_euclid(DAY) }
fn day_start(b: &Bars, i: usize) -> usize { let d = day(b, i); let mut j = i; while j > 0 && day(b, j - 1) == d { j -= 1; } j }

pub fn kurtosis(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 20);
    line(sc, 0, "Kurtosis", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i + 1 < n.max(4) { return nan(sc, 0); }
    let w = &b.c[i + 1 - n..=i];
    let m = w.iter().sum::<f64>() / n as f64;
    let v = w.iter().map(|x| (x - m).powi(2)).sum::<f64>() / n as f64;
    sc.out(0)[i] = if v > 0.0 { w.iter().map(|x| (x - m).powi(4)).sum::<f64>() / n as f64 / (v * v) - 3.0 } else { 0.0 };
}

pub fn polarized_fractal_efficiency(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 10);
    let s = len_in(sc, 1, "Smoothing Length", 5);
    line(sc, 0, "PFE", BLUE);
    hidden(sc, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let raw = sc.out(1);
    raw[i] = if i < n { 0.0 } else {
        let d = b.c[i] - b.c[i - n];
        let path: f64 = (i + 1 - n..=i).map(|k| ((b.c[k] - b.c[k - 1]).powi(2) + 1.0).sqrt()).sum();
        if path > 0.0 { d.signum() * 100.0 * (d * d + (n * n) as f64).sqrt() / path } else { 0.0 }
    };
    ta::ema(raw, sc.out(0), i, s);
}

pub fn ergodic(sc: &mut Ctx) {
    let r = len_in(sc, 0, "Long Length", 32);
    let s = len_in(sc, 1, "Short Length", 5);
    let g = len_in(sc, 2, "Signal Length", 5);
    line(sc, 0, "Ergodic", BLUE);
    line(sc, 1, "Signal", ORANGE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (m, a) = (sc.ex(0, 0), sc.ex(0, 1));
    m[i] = if i > 0 { b.c[i] - b.c[i - 1] } else { 0.0 };
    a[i] = m[i].abs();
    let (m1, a1, m2, a2) = (sc.ex(0, 2), sc.ex(0, 3), sc.ex(1, 2), sc.ex(1, 3));
    ta::ema(m, m1, i, r); ta::ema(a, a1, i, r); ta::ema(m1, m2, i, s); ta::ema(a1, a2, i, s);
    sc.out(0)[i] = if a2[i] != 0.0 { 100.0 * m2[i] / a2[i] } else { 0.0 };
    ta::ema(sc.out(0), sc.out(1), i, g);
}

pub fn inertia(sc: &mut Ctx) {
    let sd = len_in(sc, 0, "Std Dev Length", 10);
    let sm = len_in(sc, 1, "RVI Smoothing", 14);
    let lr = len_in(sc, 2, "Regression Length", 20);
    line(sc, 0, "Inertia", BLUE);
    hidden(sc, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (u, d, ue, de) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2), sc.ex(0, 3));
    let v = if i + 1 >= sd { ta::stddev(&b.c, i, sd) } else { 0.0 };
    let up = i > 0 && b.c[i] > b.c[i - 1];
    u[i] = if up { v } else { 0.0 };
    d[i] = if i > 0 && !up && b.c[i] < b.c[i - 1] { v } else { 0.0 };
    ta::ema(u, ue, i, sm); ta::ema(d, de, i, sm);
    let rvi = sc.out(1);
    rvi[i] = if ue[i] + de[i] > 0.0 { 100.0 * ue[i] / (ue[i] + de[i]) } else { 50.0 };
    sc.out(0)[i] = if i + 1 >= lr { ta::linreg(rvi, i, lr) } else { rvi[i] };
}

pub fn smoothed_ma(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 14);
    line(sc, 0, "SMMA", ORANGE);
    if sc.set_defaults() { return; }
    let i = sc.index();
    ta::wilder(feed(sc, s), sc.out(0), i, n);
}

pub fn least_squares_ma(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 25);
    line(sc, 0, "LSMA", PURPLE);
    if sc.set_defaults() { return; }
    let i = sc.index();
    let x = feed(sc, s);
    sc.out(0)[i] = if i + 1 >= n { ta::linreg(x, i, n) } else { x[i] };
}

pub fn average_daily_range(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Number of Days", 14);
    line(sc, 0, "ADR", YELLOW);
    pane(sc);
    if sc.set_defaults() || same_day(sc, 1) { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (mut j, mut sum, mut cnt) = (day_start(&b, i), 0.0, 0);
    while j > 0 && cnt < n {
        let e = j - 1;
        let s = day_start(&b, e);
        let (h, l) = (b.h[s..=e].iter().cloned().fold(f64::MIN, f64::max), b.l[s..=e].iter().cloned().fold(f64::MAX, f64::min));
        sum += h - l; cnt += 1; j = s;
    }
    sc.out(0)[i] = if cnt > 0 { sum / cnt as f64 } else { f64::NAN };
}

pub fn initial_balance(sc: &mut Ctx) {
    let m = len_in(sc, 0, "Initial Balance Minutes", 60) as i64;
    for (k, (nm, c)) in [("IB High", GREEN), ("IB Low", RED), ("IB Mid", YELLOW), ("IB Ext Up", BLUE), ("IB Ext Down", PURPLE)].into_iter().enumerate() { line(sc, k, nm, c); }
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let s = day_start(&b, i);
    let end = b.t[s] + m * 60_000_000_000;
    let (mut h, mut l) = (f64::MIN, f64::MAX);
    let mut k = s;
    while k <= i && b.t[k] < end { h = h.max(b.h[k]); l = l.min(b.l[k]); k += 1; }
    let r = h - l;
    for (slot, v) in [h, l, (h + l) / 2.0, h + r, l - r].into_iter().enumerate() { sc.out(slot)[i] = v; }
}

pub fn rotation_factor(sc: &mut Ctx) {
    bars_sg(sc, 0, "Rotation Factor", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let o = sc.out(0);
    o[i] = if i == 0 || day(&b, i) != day(&b, i - 1) { 0.0 } else { o[i - 1] + (b.h[i] - b.h[i - 1]).signum() + (b.l[i] - b.l[i - 1]).signum() };
}

pub fn volume_zone_oscillator(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 14);
    line(sc, 0, "VZO", BLUE);
    for k in 1..5 { line(sc, k, ["+60", "+40", "-40", "-60"][k - 1], GRAY); }
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (sv, v, se, ve) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2), sc.ex(0, 3));
    v[i] = b.v[i];
    sv[i] = if i > 0 { (b.c[i] - b.c[i - 1]).signum() * b.v[i] } else { 0.0 };
    ta::ema(sv, se, i, n); ta::ema(v, ve, i, n);
    sc.out(0)[i] = if ve[i] != 0.0 { 100.0 * se[i] / ve[i] } else { 0.0 };
    for (k, x) in [60.0, 40.0, -40.0, -60.0].into_iter().enumerate() { level(sc, k + 1, x); }
}

pub fn trade_volume_index(sc: &mut Ctx) {
    let mtv = sc.input_float(0, "Minimum Tick Value", 0.0, 0.0..=1e9);
    line(sc, 0, "TVI", BLUE);
    hidden(sc, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (o, dir) = (sc.out(0), sc.out(1));
    if i == 0 { o[i] = 0.0; dir[i] = 1.0; return; }
    let ch = b.c[i] - b.c[i - 1];
    dir[i] = if ch > mtv { 1.0 } else if ch < -mtv { -1.0 } else { dir[i - 1] };
    o[i] = o[i - 1] + dir[i] * b.v[i];
}

pub fn fractals(sc: &mut Ctx) {
    sc.subgraph(0, "Fractal High", Draw::Line, GREEN, 3);
    sc.subgraph(1, "Fractal Low", Draw::Line, RED, 3);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    nan(sc, 0); nan(sc, 1);
    if i < 4 { return; }
    let c = i - 2;
    let up = (c - 2..=i).all(|k| k == c || b.h[k] < b.h[c]);
    let dn = (c - 2..=i).all(|k| k == c || b.l[k] > b.l[c]);
    sc.out(0)[c] = if up { b.h[c] } else { f64::NAN };
    sc.out(1)[c] = if dn { b.l[c] } else { f64::NAN };
}

pub fn pivot_range(sc: &mut Ctx) {
    for (k, (nm, c)) in [("Pivot", YELLOW), ("Top Central", GREEN), ("Bottom Central", RED)].into_iter().enumerate() { line(sc, k, nm, c); }
    if sc.set_defaults() || same_day(sc, 3) { return; }
    let (b, i) = (sc.bars(), sc.index());
    let Some((h, l, c)) = prev_day(&b, i) else { for k in 0..3 { nan(sc, k) } return };
    let p = (h + l + c) / 3.0;
    let bc = (h + l) / 2.0;
    let tc = 2.0 * p - bc;
    sc.out(0)[i] = p; sc.out(1)[i] = tc.max(bc); sc.out(2)[i] = tc.min(bc);
}

pub fn hurst_exponent(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 100).max(8);
    line(sc, 0, "Hurst", BLUE);
    line(sc, 1, "0.5", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    level(sc, 1, 0.5);
    if i < n || b.c[i - n..=i].iter().any(|x| *x <= 0.0) { return nan(sc, 0); }
    let r: Vec<f64> = (i + 1 - n..=i).map(|k| (b.c[k] / b.c[k - 1]).ln()).collect();
    let m = r.iter().sum::<f64>() / n as f64;
    let (mut acc, mut hi, mut lo) = (0.0, f64::MIN, f64::MAX);
    for x in &r { acc += x - m; hi = hi.max(acc); lo = lo.min(acc); }
    let s = (r.iter().map(|x| (x - m).powi(2)).sum::<f64>() / n as f64).sqrt();
    sc.out(0)[i] = if s > 0.0 && hi > lo { ((hi - lo) / s).ln() / (n as f64).ln() } else { 0.5 };
}

pub fn jim_bergs_volatility(sc: &mut Ctx) {
    let ln = len_in(sc, 0, "Entry Lookback", 20);
    let xn = len_in(sc, 1, "Exit Lookback", 15);
    let an = len_in(sc, 2, "ATR Length", 10);
    let k = sc.input_float(3, "ATR Multiplier", 2.0, 0.0..=100.0);
    line(sc, 0, "Entry", GREEN);
    line(sc, 1, "Exit", RED);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (tr, atr) = (sc.ex(0, 0), sc.ex(0, 1));
    tr[i] = if i > 0 { ta::true_range(&b.h, &b.l, &b.c, i) } else { b.h[i] - b.l[i] };
    ta::wilder(tr, atr, i, an);
    if i + 1 < ln.max(xn) { nan(sc, 0); return nan(sc, 1); }
    sc.out(0)[i] = ta::lowest(&b.c, i, ln) + k * atr[i];
    sc.out(1)[i] = ta::highest(&b.h, i, xn) - k * atr[i];
}

pub fn greatest_swing_value(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 4);
    let k = sc.input_float(1, "Multiplier", 1.8, 0.0..=100.0);
    line(sc, 0, "Buy Level", GREEN);
    line(sc, 1, "Sell Level", RED);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i < n + 1 { nan(sc, 0); return nan(sc, 1); }
    let (mut bs, mut bn, mut ss, mut sn) = (0.0, 0, 0.0, 0);
    for j in i - n..i {
        if b.c[j] < b.o[j] { bs += b.h[j] - b.o[j]; bn += 1; }
        if b.c[j] > b.o[j] { ss += b.o[j] - b.l[j]; sn += 1; }
    }
    let avg = |s: f64, c: i32| if c > 0 { s / c as f64 } else { 0.0 };
    sc.out(0)[i] = b.o[i] + k * avg(bs, bn);
    sc.out(1)[i] = b.o[i] - k * avg(ss, sn);
}

pub fn connie_brown_composite(sc: &mut Ctx) {
    let rn = len_in(sc, 0, "RSI Length", 14);
    let mn = len_in(sc, 1, "Momentum Length", 9);
    let sn = len_in(sc, 2, "Short RSI Length", 3);
    let (f, s) = (len_in(sc, 3, "Fast MA", 13), len_in(sc, 4, "Slow MA", 33));
    line(sc, 0, "Composite Index", BLUE);
    line(sc, 1, "Fast MA", ORANGE);
    line(sc, 2, "Slow MA", PURPLE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (r14, r3, g1, l1, g2, l2, r3a) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2), sc.ex(0, 3), sc.ex(1, 0), sc.ex(1, 1), sc.ex(1, 2));
    crate::osc::rsi_calc(&b.c, r14, g1, l1, i, rn);
    crate::osc::rsi_calc(&b.c, r3, g2, l2, i, sn);
    ta::sma(r3, r3a, i, sn);
    sc.out(0)[i] = if i >= mn { r14[i] - r14[i - mn] + r3a[i] } else { r3a[i] };
    ta::sma(sc.out(0), sc.out(1), i, f);
    ta::sma(sc.out(0), sc.out(2), i, s);
}

pub fn elastic_vwma(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 20);
    line(sc, 0, "eVWMA", YELLOW);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let o = sc.out(0);
    let nv = ta::sum(&b.v, i, n.min(i + 1));
    o[i] = if i == 0 || nv <= 0.0 { b.c[i] } else { ((nv - b.v[i]) * o[i - 1] + b.v[i] * b.c[i]) / nv };
}

pub fn polynomial_regression_channel(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 100).max(3);
    let k = sc.input_float(1, "Standard Deviations", 2.0, 0.0..=100.0);
    line(sc, 0, "Regression", YELLOW);
    line(sc, 1, "Upper", GREEN);
    line(sc, 2, "Lower", RED);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i + 1 < n { for s in 0..3 { nan(sc, s) } return; }
    let ys = &b.c[i + 1 - n..=i];
    let xc = (n as f64 - 1.0) / 2.0;
    let mut s = [0.0f64; 5];
    let mut t = [0.0f64; 3];
    for (j, y) in ys.iter().enumerate() {
        let x = j as f64 - xc;
        let mut p = 1.0;
        for e in 0..5 { s[e] += p; if e < 3 { t[e] += p * y; } p *= x; }
    }
    let m = [[s[0], s[1], s[2]], [s[1], s[2], s[3]], [s[2], s[3], s[4]]];
    let det = |m: [[f64; 3]; 3]| m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let d = det(m);
    if d.abs() < 1e-12 { for s in 0..3 { nan(sc, s) } return; }
    let col = |c: usize| { let mut q = m; for r in 0..3 { q[r][c] = t[r]; } det(q) / d };
    let (a0, a1, a2) = (col(0), col(1), col(2));
    let f = |x: f64| a0 + a1 * x + a2 * x * x;
    let se = (ys.iter().enumerate().map(|(j, y)| (y - f(j as f64 - xc)).powi(2)).sum::<f64>() / n as f64).sqrt();
    let e = f(n as f64 - 1.0 - xc);
    sc.out(0)[i] = e; sc.out(1)[i] = e + k * se; sc.out(2)[i] = e - k * se;
}

pub fn weighted_average_oscillator(sc: &mut Ctx) {
    let f = len_in(sc, 0, "Fast Length", 10);
    let s = len_in(sc, 1, "Slow Length", 30);
    bars_sg(sc, 0, "WAO", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (a, z) = (sc.ex(0, 0), sc.ex(0, 1));
    ta::wma(&b.c, a, i, f); ta::wma(&b.c, z, i, s);
    sc.out(0)[i] = a[i] - z[i];
}
