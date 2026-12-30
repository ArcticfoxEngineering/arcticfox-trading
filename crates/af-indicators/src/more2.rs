use crate::base::*;
use std::f64::consts::PI;

fn at(a: &[f64], i: usize, back: usize, d: f64) -> f64 { if i >= back { a[i - back] } else { d } }
fn hh(a: &[f64], i: usize, n: usize) -> f64 { a[i + 1 - n..=i].iter().cloned().fold(f64::MIN, f64::max) }
fn ll(a: &[f64], i: usize, n: usize) -> f64 { a[i + 1 - n..=i].iter().cloned().fold(f64::MAX, f64::min) }

pub fn heikin_ashi(sc: &mut Ctx) {
    for (k, (n, c)) in [("HA Open", BLUE), ("HA High", GREEN), ("HA Low", RED), ("HA Close", WHITE)].into_iter().enumerate() { line(sc, k, n, c); }
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let hc = (b.o[i] + b.h[i] + b.l[i] + b.c[i]) / 4.0;
    let ho = if i == 0 { (b.o[0] + b.c[0]) / 2.0 } else { (sc.out(0)[i - 1] + sc.out(3)[i - 1]) / 2.0 };
    sc.out(0)[i] = ho;
    sc.out(1)[i] = b.h[i].max(ho).max(hc);
    sc.out(2)[i] = b.l[i].min(ho).min(hc);
    sc.out(3)[i] = hc;
}

pub fn wave_trend(sc: &mut Ctx) {
    let n1 = len_in(sc, 0, "Channel Length", 10);
    let n2 = len_in(sc, 1, "Average Length", 21);
    let n3 = len_in(sc, 2, "Signal Length", 4);
    line(sc, 0, "WT1", GREEN);
    line(sc, 1, "WT2", RED);
    hidden(sc, 2);
    pane(sc);
    if sc.set_defaults() { return; }
    let (ap, i) = (feed(sc, 6), sc.index());
    let (esa, dv, d, ci) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2), sc.out(2));
    ta::ema(ap, esa, i, n1);
    dv[i] = (ap[i] - esa[i]).abs();
    ta::ema(dv, d, i, n1);
    ci[i] = if d[i] == 0.0 { 0.0 } else { (ap[i] - esa[i]) / (0.015 * d[i]) };
    ta::ema(ci, sc.out(0), i, n2);
    ta::sma(sc.out(0), sc.out(1), i, n3);
}

pub fn schaff_trend_cycle(sc: &mut Ctx) {
    let (f, s, n) = (len_in(sc, 0, "Fast Length", 23), len_in(sc, 1, "Slow Length", 50), len_in(sc, 2, "Cycle Length", 10));
    line(sc, 0, "STC", BLUE);
    hidden(sc, 1);
    hidden(sc, 2);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    let (a, b, m, pf) = (sc.ex(0, 0), sc.ex(0, 1), sc.out(1), sc.out(2));
    ta::ema(x, a, i, f);
    ta::ema(x, b, i, s);
    m[i] = a[i] - b[i];
    let o = sc.out(0);
    if i + 1 < n { pf[i] = 0.0; o[i] = 0.0; return; }
    let (lo, hi) = (ll(m, i, n), hh(m, i, n));
    let f1 = if hi > lo { (m[i] - lo) / (hi - lo) * 100.0 } else { at(pf, i, 1, 0.0) };
    pf[i] = at(pf, i, 1, f1) + 0.5 * (f1 - at(pf, i, 1, f1));
    let (lo, hi) = (ll(pf, i, n), hh(pf, i, n));
    let f2 = if hi > lo { (pf[i] - lo) / (hi - lo) * 100.0 } else { at(o, i, 1, 0.0) };
    o[i] = at(o, i, 1, f2) + 0.5 * (f2 - at(o, i, 1, f2));
}

pub fn double_stochastic(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Stochastic Length", 10);
    let m = len_in(sc, 1, "Smoothing Length", 3);
    line(sc, 0, "Double Stochastic", GREEN);
    hidden(sc, 1);
    hidden(sc, 2);
    hidden(sc, 3);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (a, s, num, den) = (sc.ex(0, 0), sc.out(1), sc.ex(0, 1), sc.ex(0, 2));
    if i + 1 < n { a[i] = 50.0; s[i] = 50.0; num[i] = 0.0; den[i] = 1.0; sc.out(2)[i] = 0.0; sc.out(3)[i] = 1.0; sc.out(0)[i] = 50.0; return; }
    let (lo, hi) = (ll(&b.l, i, n), hh(&b.h, i, n));
    a[i] = if hi > lo { (b.c[i] - lo) / (hi - lo) * 100.0 } else { 50.0 };
    ta::ema(a, s, i, m);
    let (sl, sh) = (ll(s, i, n.min(i + 1)), hh(s, i, n.min(i + 1)));
    num[i] = s[i] - sl;
    den[i] = sh - sl;
    ta::ema(num, sc.out(2), i, m);
    ta::ema(den, sc.out(3), i, m);
    let d = sc.out(3)[i];
    sc.out(0)[i] = if d == 0.0 { 50.0 } else { 100.0 * sc.out(2)[i] / d };
}

pub fn super_smoother(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10) as f64;
    line(sc, 0, "Super Smoother", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    let (a1, o) = ((-1.414 * PI / n).exp(), sc.out(0));
    let (c2, c3) = (2.0 * a1 * (1.414 * PI / n).cos(), -a1 * a1);
    o[i] = if i < 2 { x[i] } else { (1.0 - c2 - c3) * (x[i] + x[i - 1]) / 2.0 + c2 * o[i - 1] + c3 * o[i - 2] };
}

pub fn butterworth(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10) as f64;
    line(sc, 0, "Butterworth 2-Pole", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    let (a, o) = ((-1.414 * PI / n).exp(), sc.out(0));
    let (c2, c3) = (2.0 * a * (1.414 * PI / n).cos(), -a * a);
    o[i] = if i < 2 { x[i] } else { (1.0 - c2 - c3) / 4.0 * (x[i] + 2.0 * x[i - 1] + x[i - 2]) + c2 * o[i - 1] + c3 * o[i - 2] };
}

pub fn alma(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 9);
    let off = sc.input_float(2, "Offset", 0.85, 0.0..=1.0);
    let sg = sc.input_float(3, "Sigma", 6.0, 0.1..=100.0);
    line(sc, 0, "ALMA", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    if i + 1 < n { nan(sc, 0); return; }
    let (m, sd) = (off * (n as f64 - 1.0), n as f64 / sg);
    let (mut num, mut den) = (0.0, 0.0);
    for k in 0..n {
        let w = (-((k as f64 - m).powi(2)) / (2.0 * sd * sd)).exp();
        num += w * x[i + 1 - n + k];
        den += w;
    }
    sc.out(0)[i] = num / den;
}

pub fn ravi(sc: &mut Ctx) {
    let (f, s) = (len_in(sc, 0, "Short Length", 7), len_in(sc, 1, "Long Length", 65));
    line(sc, 0, "RAVI", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    let (a, b) = (sc.ex(0, 0), sc.ex(0, 1));
    ta::sma(x, a, i, f);
    ta::sma(x, b, i, s);
    sc.out(0)[i] = if b[i] == 0.0 { f64::NAN } else { 100.0 * (a[i] - b[i]).abs() / b[i] };
}

pub fn summation(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10);
    line(sc, 0, "Sum", ORANGE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    sc.out(0)[i] = if i + 1 < n { f64::NAN } else { ta::sum(x, i, n) };
}

pub fn random_walk_index(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 10).max(2);
    line(sc, 0, "RWI High", GREEN);
    line(sc, 1, "RWI Low", RED);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i < n { nan(sc, 0); nan(sc, 1); return; }
    let tr: Vec<f64> = (i + 1 - n..=i).map(|j| ta::true_range(&b.h, &b.l, &b.c, j)).collect();
    let (mut hi, mut lo) = (0.0f64, 0.0f64);
    for k in 2..=n {
        let atr = tr[n - k..].iter().sum::<f64>() / k as f64;
        if atr > 0.0 {
            let r = (k as f64).sqrt() * atr;
            hi = hi.max((b.h[i] - b.l[i + 1 - k]) / r);
            lo = lo.max((b.h[i + 1 - k] - b.l[i]) / r);
        }
    }
    sc.out(0)[i] = hi;
    sc.out(1)[i] = lo;
}

pub fn inverse_fisher_rsi(sc: &mut Ctx) {
    let n = len_in(sc, 0, "RSI Length", 5);
    let w = len_in(sc, 1, "WMA Length", 9);
    line(sc, 0, "Inverse Fisher RSI", GREEN);
    hidden(sc, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    let (r, v) = (sc.ex(0, 0), sc.out(1));
    crate::osc::rsi_calc(x, r, sc.ex(0, 1), sc.ex(0, 2), i, n);
    v[i] = if r[i].is_nan() { f64::NAN } else { 0.1 * (r[i] - 50.0) };
    let y = sc.ex(1, 0);
    ta::wma(v, y, i, w);
    sc.out(0)[i] = if y[i].is_nan() { f64::NAN } else { let e = (2.0 * y[i]).exp(); (e - 1.0) / (e + 1.0) };
}

pub fn cyber_cycle(sc: &mut Ctx) {
    let a = sc.input_float(0, "Alpha", 0.07, 0.001..=1.0);
    line(sc, 0, "Cyber Cycle", GREEN);
    line(sc, 1, "Signal", ORANGE);
    hidden(sc, 2);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 5), sc.index());
    let (s, c) = (sc.out(2), sc.out(0));
    s[i] = if i < 3 { x[i] } else { (x[i] + 2.0 * x[i - 1] + 2.0 * x[i - 2] + x[i - 3]) / 6.0 };
    c[i] = if i < 7 { (x[i] - 2.0 * at(x, i, 1, x[i]) + at(x, i, 2, x[i])) / 4.0 } else {
        (1.0 - 0.5 * a).powi(2) * (s[i] - 2.0 * s[i - 1] + s[i - 2]) + 2.0 * (1.0 - a) * c[i - 1] - (1.0 - a).powi(2) * c[i - 2]
    };
    sc.out(1)[i] = at(c, i, 1, c[i]);
}

pub fn center_of_gravity(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 10);
    line(sc, 0, "COG", GREEN);
    line(sc, 1, "COG Signal", ORANGE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 5), sc.index());
    if i + 1 < n { nan(sc, 0); nan(sc, 1); return; }
    let (mut num, mut den) = (0.0, 0.0);
    for k in 0..n { num += (k + 1) as f64 * x[i - k]; den += x[i - k]; }
    sc.out(0)[i] = if den == 0.0 { 0.0 } else { -num / den };
    sc.out(1)[i] = at(sc.out(0), i, 1, sc.out(0)[i]);
}

pub fn instantaneous_trendline(sc: &mut Ctx) {
    let a = sc.input_float(0, "Alpha", 0.07, 0.001..=1.0);
    line(sc, 0, "Instantaneous Trendline", ORANGE);
    line(sc, 1, "Trigger", BLUE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 5), sc.index());
    let o = sc.out(0);
    o[i] = if i < 7 { (x[i] + 2.0 * at(x, i, 1, x[i]) + at(x, i, 2, x[i])) / 4.0 } else {
        (a - a * a / 4.0) * x[i] + 0.5 * a * a * x[i - 1] - (a - 0.75 * a * a) * x[i - 2] + 2.0 * (1.0 - a) * o[i - 1] - (1.0 - a).powi(2) * o[i - 2]
    };
    sc.out(1)[i] = if i < 2 { o[i] } else { 2.0 * o[i] - o[i - 2] };
}

pub fn volume_up(sc: &mut Ctx) {
    bars_sg(sc, 0, "Volume Up", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = if b.c[i] >= b.o[i] { b.v[i] } else { 0.0 };
}
pub fn volume_down(sc: &mut Ctx) {
    bars_sg(sc, 0, "Volume Down", RED);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = if b.c[i] < b.o[i] { b.v[i] } else { 0.0 };
}

pub fn average_price(sc: &mut Ctx) {
    line(sc, 0, "Average Price", ORANGE);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = px(&b, 7, i);
}

pub fn momentum_with_ma(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Momentum Length", 10);
    let m = len_in(sc, 1, "Average Length", 10);
    let t = ma_in(sc, 2, 2);
    line(sc, 0, "Momentum", GREEN);
    line(sc, 1, "Momentum Avg", ORANGE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    sc.out(0)[i] = if i < n { f64::NAN } else { x[i] - x[i - n] };
    ta::movavg(t, sc.out(0), sc.out(1), i, m);
}

pub fn vidya(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 9);
    let c = len_in(sc, 2, "CMO Length", 9);
    line(sc, 0, "VIDYA", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    let o = sc.out(0);
    if i < c { o[i] = x[i]; return; }
    let (mut up, mut dn) = (0.0, 0.0);
    for j in i + 1 - c..=i { let d = x[j] - x[j - 1]; if d > 0.0 { up += d } else { dn -= d } }
    let k = if up + dn == 0.0 { 0.0 } else { ((up - dn) / (up + dn)).abs() };
    let al = 2.0 / (n as f64 + 1.0) * k;
    o[i] = al * x[i] + (1.0 - al) * o[i - 1];
}

pub fn sine_wma(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10);
    line(sc, 0, "Sine WMA", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    if i + 1 < n { nan(sc, 0); return; }
    let (mut num, mut den) = (0.0, 0.0);
    for k in 0..n { let w = (PI * (k + 1) as f64 / (n as f64 + 1.0)).sin(); num += w * x[i + 1 - n + k]; den += w; }
    sc.out(0)[i] = num / den;
}

pub fn gdema(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 20);
    let v = sc.input_float(2, "Volume Factor", 0.7, 0.0..=1.0);
    line(sc, 0, "GD", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    let (a, b) = (sc.ex(0, 0), sc.ex(0, 1));
    ta::ema(x, a, i, n);
    ta::ema(a, b, i, n);
    sc.out(0)[i] = a[i] * (1.0 + v) - b[i] * v;
}

pub fn osc_3_10(sc: &mut Ctx) {
    line(sc, 0, "3/10 Oscillator", GREEN);
    line(sc, 1, "16 Signal", ORANGE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 5), sc.index());
    let (a, b) = (sc.ex(0, 0), sc.ex(0, 1));
    ta::sma(x, a, i, 3);
    ta::sma(x, b, i, 10);
    sc.out(0)[i] = a[i] - b[i];
    ta::sma(sc.out(0), sc.out(1), i, 16);
}

pub fn kdj(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 9);
    line(sc, 0, "K", BLUE);
    line(sc, 1, "D", ORANGE);
    line(sc, 2, "J", PURPLE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let rsv = if i + 1 < n { 50.0 } else { let (lo, hi) = (ll(&b.l, i, n), hh(&b.h, i, n)); if hi > lo { (b.c[i] - lo) / (hi - lo) * 100.0 } else { 50.0 } };
    let (k0, d0) = (at(sc.out(0), i, 1, 50.0), at(sc.out(1), i, 1, 50.0));
    let k = 2.0 / 3.0 * k0 + rsv / 3.0;
    let d = 2.0 / 3.0 * d0 + k / 3.0;
    sc.out(0)[i] = k;
    sc.out(1)[i] = d;
    sc.out(2)[i] = 3.0 * k - 2.0 * d;
}

pub fn alligator(sc: &mut Ctx) {
    for (k, (n, c)) in [("Jaw", BLUE), ("Teeth", RED), ("Lips", GREEN)].into_iter().enumerate() { line(sc, k, n, c); }
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 5), sc.index());
    for (k, n) in [13usize, 8, 5].into_iter().enumerate() { ta::wilder(x, sc.out(k), i, n); }
}

pub fn elder_impulse(sc: &mut Ctx) {
    let n = len_in(sc, 0, "EMA Length", 13);
    bars_sg(sc, 0, "Elder Impulse (+1 bull, -1 bear, 0 neutral)", BLUE);
    hidden(sc, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    let (e, a, b, m) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2), sc.out(1));
    ta::ema(x, e, i, n);
    ta::ema(x, a, i, 12);
    ta::ema(x, b, i, 26);
    m[i] = a[i] - b[i];
    sc.out(0)[i] = if i == 0 { 0.0 } else if e[i] > e[i - 1] && m[i] > m[i - 1] { 1.0 } else if e[i] < e[i - 1] && m[i] < m[i - 1] { -1.0 } else { 0.0 };
}
