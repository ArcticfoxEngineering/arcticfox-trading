use crate::t1::rsi;
use crate::t2::{efficiency, marks};
use crate::t3::{avg, cross, grow};
use crate::t4::poles;
use crate::t5::{deal, fresh, tape, trigger_lines, Hold};
use crate::tab::*;
use af_sdk::sys::{AfDraw, AfOrder, AF_ASK_CLOSE_BOOK, AF_ASK_CLOSE_CHART, AF_ASK_EVENING, AF_ASK_PROFILE_NOW, AF_ASK_SCALE_AUTO, AF_TEXT_FIXED};
use std::f64::consts::{PI, TAU};

fn ago(a: &[f64], i: usize, k: usize) -> f64 {
    a[i.saturating_sub(k)]
}
fn four(a: impl Fn(usize) -> f64, i: usize) -> f64 {
    let v = |k: usize| a(i.saturating_sub(k));
    (v(0) + 2.0 * v(1) + 2.0 * v(2) + v(3)) / 6.0
}
pub fn cycle(s: &St, a: &[f64], n: f64, k: usize) -> f64 {
    let (i, x) = (s.i, s.x(k));
    x[i] = four(|j| a[j], i);
    high_pass(a, x, s.x(k + 1), i, 2.0 / (n + 1.0))
}
fn high_pass(a: &[f64], x: &[f64], y: &mut [f64], i: usize, q: f64) -> f64 {
    y[i] = if i < 6 { (a[i] - 2.0 * ago(a, i, 1) + ago(a, i, 2)) / 4.0 } else { (1.0 - 0.5 * q).powi(2) * (x[i] - 2.0 * x[i - 1] + x[i - 2]) + 2.0 * (1.0 - q) * y[i - 1] - (1.0 - q).powi(2) * y[i - 2] };
    y[i]
}
fn length(s: &St, a: &[f64], n: f64, m: usize, k: usize) -> f64 {
    cycle(s, a, n, k);
    let (i, y, q, d, raw, out) = (s.i, s.x(k + 1), s.x(k + 2), s.x(k + 3), s.x(k + 4), s.x(k + 5));
    let (old_raw, old_out) = if i == 0 { (0.0, 0.0) } else { (raw[i - 1], out[i - 1]) };
    q[i] = (0.0962 * (y[i] - ago(y, i, 6)) + 0.5769 * (ago(y, i, 2) - ago(y, i, 4))) * (0.5 + 0.08 * old_raw);
    let before = ago(q, i, 1);
    let (now, old) = (over(ago(y, i, 3), q[i]), over(ago(y, i, 4), before));
    d[i] = if q[i] != 0.0 && before != 0.0 { (over(now - old, 1.0 + now * old)).clamp(0.1, 1.1) } else { 0.1 };
    let mut v = d[i + 1 - m.min(i + 1)..=i].to_vec();
    v.sort_by(f64::total_cmp);
    raw[i] = 0.33 * (TAU / v[v.len() / 2] + 0.5) + 0.67 * old_raw;
    out[i] = 0.15 * raw[i] + 0.85 * old_out;
    out[i]
}
fn phase(y: &[f64], i: usize, n: usize) -> f64 {
    let (u, v) = (0..n).fold((0.0, 0.0), |t, k| { let w = TAU * k as f64 / n as f64; (t.0 + w.sin() * ago(y, i, k), t.1 + w.cos() * ago(y, i, k)) });
    let p = if v.abs() > 0.001 { (u / v).atan().to_degrees() + 90.0 } else if u == 0.0 { 0.0 } else { 90.0 * u.signum() + 90.0 };
    if v < 0.0 { p + 180.0 } else { p }
}
fn gravity(a: &[f64], i: usize, n: usize) -> f64 {
    let (u, d) = (0..n).fold((0.0, 0.0), |m, k| (m.0 + (k + 1) as f64 * ago(a, i, k), m.1 + ago(a, i, k)));
    if d == 0.0 { 0.0 } else { (n as f64 + 1.0) / 2.0 - u / d }
}
fn fisher(v: f64, absolute: bool) -> f64 {
    let q = 1.98 * (v - 0.5);
    let a = over(1.0 + q, 1.0 - q);
    if a == 0.0 || a < 0.0 && !absolute { 0.0 } else { 0.5 * a.abs().ln() }
}
fn ranged(s: &St, a: &[f64], n: usize, no: usize, transform: Option<bool>, k: usize) {
    let (i, r) = (s.i, s.x(k));
    let (h, l) = (hh(a, i, n), ll(a, i, n));
    r[i] = over(a[i] - l, h - l);
    let v = 2.0 * ((0..4).map(|j| (4 - j) as f64 * ago(r, i, j)).sum::<f64>() / 10.0 - 0.5);
    s.set(no, v);
    let (no, t) = match transform { Some(q) => { s.set(no + 1, fisher(v, q)); (no + 1, ago(s.o(no + 1), i, 1)) } None => (no, 0.96 * (ago(s.o(no), i, 1) + 0.02)) };
    s.sets(&[(no + 1, t), (no + 2, 0.0)]);
}
fn vigor4(s: &St, k: usize) {
    let (b, i) = (&s.b, s.i);
    (s.x(k)[i], s.x(k + 1)[i]) = (four(|j| b.c[j] - b.o[j], i), four(|j| b.h[j] - b.l[j], i));
}
fn vigor(s: &St, n: usize, k: usize) -> f64 {
    let sum = |a: &[f64]| (0..n).map(|j| ago(a, s.i, j)).sum::<f64>();
    over(sum(s.x(k)), sum(s.x(k + 1)))
}
fn vigor3(s: &St, n: usize, k: usize) -> f64 {
    vigor4(s, k);
    vigor(s, n, k)
}
fn laguerre(s: &St, a: &[f64], g: f64, k: usize) -> [f64; 4] {
    let i = s.i;
    let old = [0, 1, 2, 3].map(|j| if i > 0 { s.x(k + j)[i - 1] } else { 0.0 });
    let mut v = [(1.0 - g) * a[i] + g * old[0]; 4];
    for j in 1..4 { v[j] = old[j - 1] + g * (old[j] - v[j - 1]); }
    for j in 0..4 { s.x(k + j)[i] = v[j]; }
    v
}
fn score(s: &St, a: &[f64], n: usize, kind: i32, k: usize) -> f64 {
    over(a[s.i] - s.ma(kind, a, s.x(k), n), ta::stddev(a, s.i, n))
}
fn breadth(s: &St, absolute: bool, zero_skips: bool) -> Option<f64> {
    let (i, d) = (s.i, s.sc.chart(s.int(3), 2003)?[s.i]);
    let (v, x, y) = (s.b.c[i] - d, s.x(0), s.x(1));
    if i == 0 { (x[0], y[0]) = if v.is_finite() { (v, v) } else { (0.0, 0.0) }; return None; }
    if !v.is_finite() { (x[i], y[i]) = (x[i - 1], y[i - 1]); return None; }
    if zero_skips && (d == 0.0 || s.b.c[i] == 0.0) { (x[i], y[i]) = (0.0, 0.0); return None; }
    (x[i], y[i]) = (0.9 * x[i - 1] + 0.1 * v, 0.95 * y[i - 1] + 0.05 * if absolute { v.abs() } else { v });
    Some(x[i] - y[i])
}
fn swing(s: &St, k: usize, n: usize, high: bool, equal: bool, both: bool) -> bool {
    let (a, m) = if high { (s.b.h, 1.0) } else { (s.b.l, -1.0) };
    let beats = |j: usize| { let d = (a[k] - a[j]) * m; if equal { d >= 0.0 } else { d > 0.0 } };
    (1..=n).all(|j| beats(k.saturating_sub(j))) && (!both || k + n <= s.i && (k + 1..=k + n).all(beats))
}
fn touched(s: &St, kind: i32, name: &str) {
    s.set(0, f64::NAN);
    if !s.sc.is_last_bar() { return; }
    let mut h = Hold(s.sc.keep());
    match s.sc.event() { Some((k @ (1 | 2), y)) => { h.drop_all(); (h.0[0], h.0[1]) = (if k == 1 { 1.0 } else { -1.0 }, y); } Some((3, _)) => h.drop_all(), _ => {} }
    let (side, y) = (h.0[0], h.0[1]);
    if side != 0.0 && fresh(s, &mut h).iter().any(|p| (y - p) * side >= 0.0) {
        let q = side * s.sc.position().map_or(1.0, |p| p.order_qty);
        if kind == 0 { deal(s, q, name); } else if s.sc.order(AfOrder { kind, qty: q, price: y, ..Default::default() }) { s.sc.log(&format!("{name}: {} limit at {} (simulated)", if side > 0.0 { "buy" } else { "sell" }, s.price(y))); }
        h.drop_all();
    }
    trigger_lines(s, &h, s.n(0), &[(0, 1)]);
    s.sc.menu(1, &format!("Set Buy {name} Price"));
    s.sc.menu(2, &format!("Set Sell {name} Price"));
    if h.0[0] != 0.0 { s.sc.menu(3, &format!("Cancel {name} Order")); }
}
fn fast_k(a: &[f64], i: usize, n: usize) -> f64 {
    let (t, l) = (hh(a, i, n), ll(a, i, n));
    if t == l { 100.0 } else { 100.0 * (a[i] - l) / (t - l) }
}
fn flag(on: bool) -> f64 {
    on as i32 as f64
}

studies! {
    mit, "Trading: Market if Touched Order", 0, |s, _i| { touched(&s, 0, "MIT"); }
    lit, "Trading: Limit if Touched Order", 0, |s, _i| { touched(&s, 1, "LIT"); }
    dyn_sma, "Simple Moving Average With Dynamic Length", 0, |s, i| {
        let m = s.sc.bar_seconds() as usize / 60;
        let n = if m > 0 { 30 / m * 50 } else { s.n(0) };
        s.ma(2, s.b.c, s.o(0), n);
        if i < n { s.set(0, f64::NAN); }
    }
    inside_mt, "Inside Bar - Markttechnik", 0, |s, i| { let b = &s.b; s.set(0, if i > 0 && b.h[i] < b.h[i - 1] && b.l[i] > b.l[i - 1] { b.h[i] } else { 0.0 }); }
    ts_ms, "Time and Sales Milliseconds", 0, |s, _i| { tape(&s, |_| true, |t| [(t.time / 1_000_000).rem_euclid(1000) as f64]); }
    sma_colored, "Simple Moving Average (Colored)", 0, |s, i| { let v = s.ma(2, s.b.c, s.o(0), s.n(0)); s.tint(0, v > was(s.o(0), i)); }
    price_colored, "Colored Price Graph", 0, |s, i| { let b = &s.b; for (k, a) in [b.o, b.h, b.l, b.c].into_iter().enumerate() { s.set(k, a[i]); s.tint(k, a[i] > was(a, i)); } }
    candles_colored, "Colored Candlesticks", 0, |s, i| {
        let (b, p) = (&s.b, was(s.b.c, i));
        if i == 0 { for k in 0..4 { s.set(k, f64::NAN); } return; }
        let c = if b.c[i] > p { 0x00b92f } else if b.c[i] < p { 0xff0080 } else { 0x82cdfb };
        for (k, a) in [b.o, b.h, b.l, b.c].into_iter().enumerate() { s.set(k, a[i]); s.color(k, c); }
    }
    base_copy, "Copy of BaseGraph Example", 0, |s, i| { for k in 0..9 { s.set(k, s.data(k as i32)[i]); } }
    vertical, "Vertical Line", 0, |s, i| { s.set(0, 0.0); if s.sc.is_last_bar() { let o = s.o(0); o[..=i].fill(0.0); if i >= 6 { o[i - 6] = 3.0; } } }
    highlight_b, "Bar Highlight", 0, |s, i| { s.sets(&[(0, 0.0), (1, 0.0)]); if s.sc.is_last_bar() { for (k, v) in [(0, 2.0), (1, 1.0)] { let o = s.o(k); o[..=i].fill(0.0); if i >= 9 { o[i - 9] = v; } } } }
    behind_last, "Background Coloring", 0, |s, i| { for (k, v) in [(0, 2.0), (1, 1.0)] { let o = s.o(k); if i > 0 { o[i - 1] = 0.0; } o[i] = if s.sc.is_last_bar() { v } else { 0.0 }; } }
    adl_two, "Advance Decline Line - 2 Chart", 0, |s, i| { grow(s.o(0), i, s.b.c[i]); }
    bar_closed, "Bar Has Closed", 1, |s, i| {
        let new = s.x(0)[i] == 0.0;
        s.x(0)[i] = 1.0;
        if i > 0 && !s.sc.is_full_recalc() { if new { s.sc.log("Bar Has Closed"); } else if s.sc.is_last_bar() { s.sc.log("Bar Has  Not Closed"); } }
    }
    stop_range, "Stop", 4, |s, i| {
        let b = &s.b;
        s.x(0)[i] = s.tr();
        let r = 2.0 * s.ma(4, s.x(0), s.x(1), 10);
        (s.x(2)[i], s.x(3)[i]) = (b.c[i] - r, b.c[i] + r);
        let (up, down) = (b.c[i] > ll(b.l, i, 20) + r, b.c[i] < hh(b.h, i, 20) - r);
        s.sets(&[(0, if up && i > 20 { hh(s.x(2), i, 15) } else { f64::NAN }), (1, if down && i > 20 { ll(s.x(3), i, 15) } else { f64::NAN })]);
    }
    depth_max, "Depth Bars - Max Depth Quantity", 0, |s, i| { let h = s.sc.heat_bar(i, 1); s.sets(&[(0, h.map_or(f64::NAN, |h| h.bid_max)), (1, h.map_or(f64::NAN, |h| h.ask_max))]); }
    line_fit, "Linear Estimation", 0, |s, i| { let (a, n) = (s.src(0), s.n(1)); s.sets(&[(0, ta::slope(a, i, n)), (1, ta::linreg_at(a, i, n, -(n as f64)))]); }
    day_change, "Change For Day", 2, |s, i| {
        (s.x(0)[i], s.x(1)[i]) = if s.new_day() { (s.b.o[i], i as f64) } else { (s.x(0)[i - 1], s.x(1)[i - 1]) };
        let show = |k: usize| {
            let (from, v) = (s.x(1)[k] as usize, (s.b.c[k] - s.x(0)[k]) / if s.f(0) > 0.0 { s.f(0) } else { s.tick() });
            s.o(0)[from..=k].fill(v);
            for j in from..=k { s.sc.second(0, j, v < 0.0); }
        };
        if s.new_day() && i > 0 { show(i - 1); }
        if s.sc.is_last_bar() { show(i); } else { s.set(0, f64::NAN); }
    }
    mom_gauge, "Momentum Gauging", 2, |s, i| {
        let (a, n, b) = (s.src(0), s.n(2), &s.b);
        s.x(1)[i] = a[i] - ((hh(b.h, i, n) + ll(b.l, i, n)) / 2.0 + s.ma(0, b.c, s.x(0), n)) / 2.0;
        s.set(0, if i < n { f64::NAN } else { ta::linreg(s.x(1), i, n) });
    }
    hhll_b, "HH LL Bars", 0, |s, i| {
        let b = &s.b;
        let (up, down) = if i == 0 { (false, false) } else { (b.c[i] > b.h[i - 1], b.c[i] < b.l[i - 1]) };
        s.sets(&[(0, flag(up)), (1, flag(down)), (2, flag(i > 0 && !up && !down))]);
    }
    vol_slope, "Color Volume Based On Slope", 0, |s, i| { let a = s.src(0); let d = a[i] - was(a, i); s.set(0, if d == 0.0 || d.is_nan() { 0.0 } else { s.b.v[i] }); s.tint(0, d > 0.0); }
    vol_mid, "Volume - Close To Midpoint Colored", 0, |s, i| { let b = &s.b; s.set(0, b.v[i]); s.tint(0, b.c[i] >= (b.h[i] + b.l[i]) / 2.0); }
    vol_two, "Volume - Colored Based on Volume 2", 0, |s, i| {
        let v = s.b.v;
        s.set(0, v[i]);
        if i == 0 || v[i] > v[i - 1] { s.tint(0, true); } else if v[i] == v[i - 1] { s.color(0, s.own(2)); } else if i > 1 && v[i] < v[i - 2] { s.color(0, s.own(1)); } else { s.tint(0, false); }
    }
    vol_zero, "Volume with 0 Color", 0, |s, i| { let b = &s.b; s.set(0, b.v[i]); if b.c[i] == b.o[i] { s.color(0, s.own(1)); } else { s.tint(0, b.c[i] > b.o[i]); } }
    vol_down_b, "Volume - With Negative Down Volume", 0, |s, i| { let b = &s.b; let up = b.c[i] >= b.o[i]; s.set(0, if up { b.v[i] } else { -b.v[i] }); s.tint(0, up); }
    sum_bars, "Cumulative Sum Over N Bars", 0, |s, i| { if let Some(a) = s.sg(1) { s.set(0, if i < s.n(2) { f64::NAN } else { a[i + 1 - s.n(2)..=i].iter().filter(|v| v.is_finite()).sum() }); } }
    vbp_reset, "Volume Profile Reset Button", 0, |s, _i| {
        if !s.sc.is_last_bar() { return; }
        if matches!(s.sc.event(), Some((k, _)) if k == s.int(1)) { s.sc.ask(AF_ASK_PROFILE_NOW, s.f(0)); }
        s.sc.menu(s.int(1), "Reset Volume Profile");
    }
    stamps, "Duplicate Timestamps Detector", 0, |s, i| { s.set(0, flag(i > 0 && s.b.t[i] == s.b.t[i - 1])); }
    bb_average, "Bollinger Bands - StandardDeviationOfAverage", 0, |s, i| { let n = s.n(1); let m = s.ma(s.int(3), s.src(0), s.o(1), n); let d = s.f(2) * ta::stddev(s.o(1), i, n); s.sets(&[(0, m + d), (2, m - d)]); }
    dss, "Double Stochastic", 3, |s, i| {
        let (b, n, m, kind) = (&s.b, s.n(0), s.n(2), s.int(3));
        let pct = |h: &[f64], l: &[f64], c: &[f64]| { let (t, d) = (hh(h, i, n), ll(l, i, n)); (c[i] - d) / if t > d { t - d } else { 1.0 } * 100.0 };
        s.x(0)[i] = pct(b.h, b.l, b.c);
        let a = s.x(1);
        s.x(2)[i] = if s.ma(kind, s.x(0), a, m).is_nan() { 50.0 } else { pct(a, a, a) };
        s.ma(kind, s.x(2), s.o(0), m);
        s.sets(&[(5, s.f(4)), (6, s.f(5))]);
    }
    avg_avg, "Average of Average", 1, |s, i| { let v = ta::linreg(s.b.c, i, s.n(0)); s.x(0)[i] = if v.is_nan() { s.b.c[i] } else { v }; s.ma(0, s.x(0), s.o(0), s.n(1)); }
    ema_side, "EMA Above/Below Last", 1, |s, i| {
        let d = s.b.c[i] - s.ma(0, s.b.c, s.x(0), s.n(0));
        if i < s.n(0) { s.sets(&[(0, f64::NAN), (2, f64::NAN)]); return; }
        s.sets(&[(0, 0.0), (2, if d == 0.0 { 0.0 } else { d.signum() })]); s.tint(0, d >= 0.0);
    }
    connors, "RSI - Connors", 9, |s, i| {
        let (a, kind, n, o) = (s.src(0), s.int(2), s.n(3), s.o(1));
        let d = if i == 0 { 0.0 } else { a[i] - a[i - 1] };
        o[i] = if d > 0.0 { o[i - 1].max(0.0) + 1.0 } else if d < 0.0 { o[i - 1].min(0.0) - 1.0 } else { 0.0 };
        s.x(8)[i] = d;
        let less = (1..=n.min(i)).filter(|k| s.x(8)[i - k] < d).count();
        let (r, q, p) = (rsi(&s, a, s.n(1), kind, 0), rsi(&s, o, 2, kind, 4), 100.0 * less as f64 / n as f64);
        s.sets(&[(0, r), (2, q), (3, p), (4, (r + q + p) / 3.0), (5, s.f(4)), (6, s.f(5))]);
    }
    vol_score, "Relative Volume Standard Deviation", 1, |s, _i| { let v = score(&s, s.b.v, s.n(0), s.int(2), 0); s.set(0, v); s.tint(0, v > s.f(1)); }
    freedom, "Freedom of Movement", 5, |s, i| {
        let (a, n, kind) = (s.src(0), s.n(1), s.int(3));
        s.x(0)[i] = if i == 0 { 0.0 } else { over(a[i] - a[i - 1], a[i - 1]) };
        s.x(1)[i] = score(&s, s.b.v, n, kind, 2);
        let ten = |a: &[f64]| { let (h, l) = (hh(a, i, n), ll(a, i, n)); if h > l { 1.0 + 9.0 * (a[i] - l) / (h - l) } else { 0.0 } };
        let (m, v) = (ten(s.x(0)), ten(s.x(1)));
        s.x(3)[i] = over(v, m);
        let q = score(&s, s.x(3), n, kind, 4);
        s.sets(&[(0, m), (1, v), (2, q)]);
        s.tint(2, q > s.f(2));
    }
    menu_state, "Trade Menu Status", 0, |s, _i| { let t = s.sc.name(-1, 6, 0).unwrap_or_default(); for k in 0..3 { s.set(k, flag(t.as_bytes().get(k) == Some(&b'1'))); } }
    stoch_bands, "Stochastic Bands", 6, |s, i| {
        let (a, kind) = (s.src(0), s.int(1));
        for (j, at) in [(0, 2), (1, 5)] {
            s.x(j)[i] = fast_k(a, i, s.n(at));
            let k = s.ma(kind, s.x(j), s.x(2 + 2 * j), s.n(at + 1));
            let d = s.ma(kind, s.x(2 + 2 * j), s.x(3 + 2 * j), s.n(at + 2));
            let on = i >= 50;
            s.sets(&[(2 * j, if on { k } else { f64::NAN }), (2 * j + 1, if on { d } else { f64::NAN })]);
            s.tint(2 * j, k > d);
            s.tint(2 * j + 1, k > d);
        }
    }
    b_line, "Buffys B-Line", 2, |s, i| {
        let (a, o) = (s.data(if s.yes(4) { 8 } else { 3 }), s.x(1));
        s.x(0)[i] = fast_k(a, i, s.n(1));
        let v = if s.yes(0) { s.ma(2, s.x(0), o, s.n(2)) } else { let old = if i == 0 { a[0] } else { o[i - 1] }; o[i] = old + (s.x(0)[i] - old) / s.n(2) as f64; o[i] };
        let on = i >= 50;
        s.sets(&[(0, if on { v } else { f64::NAN }), (1, if on && v >= 80.0 { v } else { f64::NAN }), (2, if on && v <= 20.0 { v } else { f64::NAN })]);
    }
    buffy, "Buffy's MA Lines", 4, |s, i| {
        for (k, kind) in [2, 2, 3, 3].into_iter().enumerate() {
            let (v, old) = (s.ma(kind, s.src(2 * k), s.x(k), s.n(2 * k + 1)), was(s.x(k), i));
            s.set(k, if i >= 10 && if k % 2 == 0 { v <= old } else { v >= old } { s.round(v, k > 1) } else { f64::NAN });
        }
    }
    since, "NumberOfBarsSinceHighestValue / NumberOfBarsSinceLowestValue", 0, |s, i| { let a = s.src(2); if i + 1 < s.n(0).max(s.n(1)) { s.sets(&[(0, f64::NAN), (1, f64::NAN)]); return; } s.sets(&[(0, ta::bars_since_highest(a, i, s.n(0)) as f64), (1, ta::bars_since_lowest(a, i, s.n(1)) as f64)]); }
    close_chart, "Close Chart", 0, |s, _i| { if s.sc.is_last_bar() && s.int(0) > 0 { s.sc.ask(AF_ASK_CLOSE_CHART, s.f(0)); } }
    close_book, "Close Chartbook", 0, |s, _i| { if s.sc.is_last_bar() && !s.text(60).is_empty() { s.sc.ask(AF_ASK_CLOSE_BOOK, 60.0); } }
    scale_auto, "sc.ResetAllScales Example", 0, |s, _i| { if s.sc.is_last_bar() { s.sc.ask(AF_ASK_SCALE_AUTO, 0.0); } }
    day_only, "Load Day Session Only at Open", 1, |s, _i| {
        if !s.sc.is_last_bar() { return; }
        let t = ((s.sc.now() - s.b.t[s.i]) / 1_000_000_000 + s.b.time[s.i] as i64).rem_euclid(86_400) as f64;
        let (seen, (open, close), eve) = (s.x(0), s.sc.session(), s.sc.evening().is_some());
        let old = std::mem::replace(&mut seen[0], t + 1.0) - 1.0;
        if old < 0.0 { return; }
        if eve && old < open as f64 && t >= open as f64 { s.sc.ask(AF_ASK_EVENING, 0.0); } else if !eve && old <= close as f64 && t > close as f64 { s.sc.ask(AF_ASK_EVENING, 1.0); }
    }
    stoch_cc, "Stochastic Cyber Cycle", 3, |s, _i| { s.set(0, cycle(&s, s.src(0), s.f(1), 0)); ranged(&s, s.o(0), s.n(1), 1, None, 2); }
    fisher_cc, "Fisher Cyber Cycle", 3, |s, _i| { s.set(0, cycle(&s, s.src(0), s.f(1), 0)); ranged(&s, s.o(0), s.n(1), 1, Some(s.yes(2)), 2); }
    stoch_cg, "Stochastic Center of Gravity Oscillator", 1, |s, i| { s.set(0, gravity(s.src(0), i, s.n(1))); ranged(&s, s.o(0), s.n(1), 1, None, 0); }
    fisher_cg, "Fisher Center of Gravity Oscillator", 1, |s, i| { s.set(0, gravity(s.src(0), i, s.n(1))); ranged(&s, s.o(0), s.n(1), 1, Some(s.yes(2)), 0); }
    rvi3, "Relative Vigor Index 3", 2, |s, i| { s.set(0, vigor3(&s, s.n(0), 0)); s.sets(&[(1, ago(s.o(0), i, 1)), (2, 0.0)]); }
    stoch_rvi3, "Stochastic Relative Vigor Index 3", 3, |s, _i| { s.set(0, vigor3(&s, s.n(0), 0)); ranged(&s, s.o(0), s.n(0), 1, None, 2); }
    fisher_rvi3, "Fisher Relative Vigor Index 3", 3, |s, _i| { s.set(0, vigor3(&s, s.n(0), 0)); ranged(&s, s.o(0), s.n(0), 1, Some(s.yes(1)), 2); }
    kaufman, "Kaufman Efficiency Ratio", 0, |s, i| { s.set(0, efficiency(s.src(0), i, s.n(1).min(i))); }
    stoch_fn, "Stochastic Function", 1, |s, _i| { ranged(&s, s.src(0), s.n(1), 0, None, 0); }
    fisher_fn, "Fisher Function", 1, |s, _i| { ranged(&s, s.src(0), s.n(1), 0, Some(s.yes(2)), 0); }
    trix_two, "Double Trix", 3, |s, i| {
        let n = s.n(0);
        avg(0, s.b.c, s.x(0), i, n);
        avg(0, s.x(0), s.x(1), i, n);
        let v = avg(0, s.x(1), s.x(2), i, n);
        let old = was(s.x(2), i);
        s.set(0, over(10.0 * (v - old), old));
        avg(0, s.o(0), s.o(1), i, s.n(1));
    }
    cycle_len, "Cycle Period", 6, |s, _i| { s.set(2, length(&s, s.src(0), s.f(1), s.n(2), 0)); }
    lag_filter, "Laguerre Filter", 4, |s, i| {
        let a = s.src(0);
        let v = laguerre(&s, a, s.f(1), 0);
        s.sets(&[(0, four(|j| a[j], i)), (1, (v[0] + 2.0 * v[1] + 2.0 * v[2] + v[3]) / 6.0)]);
    }
    lag_rsi, "Laguerre RSI", 4, |s, _i| {
        let v = laguerre(&s, s.src(0), s.f(1), 0);
        let (u, d) = v.windows(2).fold((0.0, 0.0), |t: (f64, f64), w| { let x = w[0] - w[1]; (t.0 + x.max(0.0), t.1 + (-x).max(0.0)) });
        s.sets(&[(1, over(u, u + d)), (2, s.f(2)), (3, s.f(3))]);
    }
    vpn, "Volume Positive Negative Indicator", 4, |s, i| {
        let (a, v, n) = (s.src(0), s.b.v, s.n(2));
        s.x(0)[i] = s.tr();
        let (gap, d) = (s.f(1) * avg(s.int(5), s.x(0), s.o(0), i, n), if i == 0 { 0.0 } else { a[i] - a[i - 1] });
        (s.x(1)[i], s.x(2)[i]) = (if i > 0 && d >= gap { v[i] } else { 0.0 }, if i > 0 && d <= -gap { v[i] } else { 0.0 });
        s.x(3)[i] = if i + 1 < n { 0.0 } else { 100.0 * over(ta::sum(s.x(1), i, n) - ta::sum(s.x(2), i, n), ta::sum(v, i, n)) };
        let q = avg(s.int(6), s.x(3), s.o(1), i, s.n(3));
        avg(s.int(7), s.o(1), s.o(2), i, s.n(4));
        s.sets(&[(3, s.f(8)), (4, 0.0)]);
        s.tint(1, q > s.f(8));
    }
    half_trend, "HalfTrend", 6, |s, i| {
        let (b, n, o) = (&s.b, s.n(0), s.o(0));
        s.x(0)[i] = s.tr();
        let r = avg(s.int(2), s.x(0), s.x(1), i, s.n(1));
        let r = if r.is_nan() { 0.0 } else { r };
        s.sets(&[(1, 0.0), (2, 0.0)]);
        if i == 0 { (o[0], s.x(2)[0], s.x(3)[0], s.x(4)[0], s.x(5)[0]) = (b.c[0], 0.0, 0.0, b.l[0], b.h[0]); s.sets(&[(3, f64::NAN), (4, f64::NAN)]); return; }
        let was = s.x(2)[i - 1];
        let (mut down, mut next, mut lo, mut hi) = (was, s.x(3)[i - 1], s.x(4)[i - 1], s.x(5)[i - 1]);
        let (top, low, m) = (hh(b.h, i, n), ll(b.l, i, n), n.min(i + 1));
        if next == 1.0 { lo = lo.max(low); if ta::sum(b.h, i, m) / (m as f64) < lo && b.c[i] < b.l[i - 1] { (down, next, hi) = (1.0, 0.0, top); } }
        if next == 0.0 { hi = hi.min(top); if ta::sum(b.l, i, m) / m as f64 > hi && b.c[i] > b.h[i - 1] { (down, next, lo) = (0.0, 1.0, low); } }
        (s.x(2)[i], s.x(3)[i], s.x(4)[i], s.x(5)[i]) = (down, next, lo, hi);
        let old = if i == 1 { 0.0 } else { o[i - 1] };
        o[i] = if down != was { old } else if down == 0.0 { lo.max(old) } else { hi.min(old) };
        if down != was { if down == 0.0 { s.set(1, o[i] - r / 2.0); } else { s.set(2, o[i] + r / 2.0); } }
        s.sets(&[(3, o[i] + s.f(3) * r / 2.0), (4, o[i] - s.f(3) * r / 2.0)]);
        s.tint(0, down > 0.0);
    }
    cc_adaptive, "Adaptive Cyber Cycle", 6, |s, i| {
        let a = s.src(0);
        let p = length(&s, a, s.f(1), s.n(2), 0);
        high_pass(a, s.x(0), s.o(3), i, if p > 0.0 { 2.0 / (p + 1.0) } else { 0.0 });
        s.sets(&[(4, ago(s.o(3), i, 1)), (5, 0.0)]);
    }
    cg_adaptive, "Adaptive Center of Gravity Oscillator", 6, |s, i| {
        let a = s.src(0);
        let n = (length(&s, a, s.f(1), s.n(2), 0) / 2.0) as usize;
        s.set(3, gravity(a, i, n));
        s.sets(&[(4, ago(s.o(3), i, 1)), (5, 0.0)]);
    }
    rvi_adaptive, "Adaptive Relative Vigor Index", 8, |s, i| {
        length(&s, s.src(0), s.f(1), s.n(2), 0);
        vigor4(&s, 6);
        let p = |k: usize| ago(s.x(5), i, k);
        let n = ((4.0 * p(0) + 3.0 * p(1) + 2.0 * p(3) + p(4)) / 20.0) as usize;
        s.set(3, vigor(&s, n, 6));
        s.sets(&[(4, ago(s.o(3), i, 1)), (5, 0.0)]);
    }
    sinewave, "Sinewave Indicator", 6, |s, i| {
        let n = length(&s, s.src(0), s.f(1), s.n(2), 0) as usize;
        let p = phase(s.x(5), i, n);
        s.sets(&[(4, p.to_radians().sin()), (5, (p + 45.0).to_radians().sin())]);
    }
    sinewave_two, "Even Better Sinewave Indicator", 0, |s, i| {
        let (a, w, h, f) = (s.src(0), TAU / s.f(1).max(1.0), s.o(0), s.o(1));
        if i == 0 { (h[0], f[0]) = (0.0, 0.0); return s.set(2, 0.0); }
        let k = over(1.0 - w.sin(), w.cos());
        h[i] = 0.5 * (1.0 + k) * (a[i] - a[i - 1]) + k * h[i - 1];
        let q = (-1.414 * PI / 10.0).exp();
        let (c2, c3) = (2.0 * q * (1.414 * PI / 10.0).cos(), -q * q);
        f[i] = (1.0 - c2 - c3) * (h[i] + h[i - 1]) / 2.0 + c2 * f[i - 1] + c3 * ago(f, i, 2);
        s.set(2, over(ta::sum(f, i, 3) / 3.min(i + 1) as f64, ((f[i].powi(2) + f[i - 1].powi(2) + ago(f, i, 2).powi(2)) / 3.0).sqrt()));
    }
    mom_adaptive, "Smoothed Adaptive Momentum", 7, |s, i| {
        let a = s.src(0);
        let n = length(&s, a, s.f(1), s.n(2), 0) as usize;
        s.x(6)[i] = a[i] - ago(a, i, n);
        poles(s.x(6), s.o(3), i, s.f(3), true);
        s.set(4, 0.0);
    }
    leading, "Leading Indicator", 1, |s, i| {
        let (a, x, p, q) = (s.src(0), s.x(0), 2.0 / (s.f(1) + 1.0), 2.0 / (s.f(2) + 1.0));
        x[i] = 2.0 * a[i] + (p - 2.0) * ago(a, i, 1) + (1.0 - p) * if i > 0 { x[i - 1] } else { 0.0 };
        s.set(0, q * x[i] + (1.0 - q) * ago(x, i, 1));
        avg(s.int(4), s.o(0), s.o(1), i, s.n(3));
    }
    atr_example, "Average True Range Example", 1, |s, i| { s.x(0)[i] = s.tr(); s.ma(2, s.x(0), s.o(0), s.n(1)); }
    mcc_two, "McClellan Oscillator", 2, |s, i| { let v = breadth(&s, s.yes(4), false); s.set(0, v.unwrap_or(was(s.o(0), i))); }
    mcc_sum_two, "McClellan Summation Index", 2, |s, i| { let v = breadth(&s, false, true).unwrap_or(0.0); grow(s.o(0), i, if v.is_finite() { v } else { 0.0 }); }
    inner_extremes, "Maximum/Minimum UpTick Volume Downtick Volume Difference", 0, |s, _i| { for (k, w) in [15, 14, 13, 12].into_iter().enumerate() { s.set(k, s.inside(w)); } }
    study_average, "Reference Study Data", 1, |s, i| { let Some(a) = s.sg_of(0, s.int(1) + 1) else { return }; s.x(0)[i] = a[i] + 10.0; avg(2, s.x(0), s.o(0), i, 15); }
    rockwell, "Rockwell Trading", 0, |s, i| {
        let b = &s.b;
        let of = |no: usize, sg: i32| s.sc.study(s.int(no), sg).map_or(f64::NAN, |a| a[i]);
        s.sets(&[(1, b.l[i] + s.f(0)), (2, b.h[i] - s.f(0)), (6, 1.0)]);
        let (line, diff) = (of(3, 1), of(3, 3));
        if line > 0.0 && diff > 0.0 { s.tint(6, true); } else if line < 0.0 && diff < 0.0 { s.tint(6, false); } else { s.color(6, s.own(0)); }
        let (r, high, low) = (of(4, 1), of(4, 2), of(4, 3));
        s.sets(&[(7, flag(r < low)), (8, flag(r > high))]);
        let (Some(a), true) = (s.csg(9), s.sc.is_last_bar()) else { return };
        let Some(k) = (0..=i).rev().find(|k| b.day[*k] != b.day[i]).filter(|k| a[*k].is_finite()) else { return };
        let v = [a[k], s.round(a[k] * s.f(6), true), s.round(a[k] * s.f(7), true)];
        for (j, name) in ["DailyRangeAvg", "StopLoss", "Target"].into_iter().enumerate().take(if s.yes(8) { 3 } else { 1 }) {
            let (color, _, size) = s.sc.look(3 + j);
            s.sc.draw(AfDraw { id: 1 + j as i32, kind: AF_TEXT_FIXED, bar1: 3, bar2: 0, y1: 95.0 - 5.0 * j as f64, y2: 0.0, color, background: u32::MAX, width: size.max(8), align: 16, ..Default::default() }, &format!("{name}: {}", s.price(v[j])));
        }
    }
    swing_hollow, "Swing High And Low Hollow Bar", 1, |s, i| {
        let (b, n, equal, o, kind) = (&s.b, s.n(1), s.yes(2), s.o(2), s.x(0));
        s.sets(&[(0, 0.0), (1, 0.0)]);
        kind[i] = if swing(&s, i, n, true, equal, false) { 1.0 } else if swing(&s, i, n, false, equal, false) { -1.0 } else { 0.0 };
        o[i] = b.h[i];
        s.color(2, s.own(match kind[i] as i32 { 1 => 4, -1 => 5, _ => 3 }));
        for k in i.saturating_sub(n)..i { if kind[k] == 0.0 || kind[k] == kind[i] { o[k] = 0.0; } }
        let Some(m) = i.checked_sub(n + 1).filter(|m| *m >= n) else { return };
        o[m] = 0.0;
        for (no, high, y) in [(0, true, b.h[m] + s.f(0)), (1, false, b.l[m] - s.f(0))] { s.o(no)[m] = if swing(&s, m, n, high, equal, true) { y } else { 0.0 }; }
    }
    cci_colored, "Colored CCI", 0, |s, i| {
        let (n, q) = (s.n(3), if s.f(4) == 0.0 { 0.015 } else { s.f(4) });
        if i < n { return; }
        let v = |k: usize| crate::t1::cci(s.src(0), k, n) * 0.015 / q;
        s.sets(&[(0, v(i)), (2, s.f(5)), (3, s.f(6))]);
        s.tint(0, !(v(i - 1) < -50.0 && v(i) > 50.0));
    }
    bars_by_ma, "Color Bars Based on Moving Average", 1, |s, i| {
        let (a, n) = (s.src(0), s.n(3));
        let m = avg(2, a, s.x(0), i, n);
        let (shown, on) = (i + 1 >= n, i + 1 >= n && a[i] > m && m > ago(s.x(0), i, 1));
        s.sets(&[(0, if shown { m } else { f64::NAN }), (1, flag(on)), (2, if on { s.b.l[i] } else { 0.0 })]);
    }
    body_gap, "Candlestick Body Gap Extend", 0, |s, i| {
        let b = &s.b;
        let body = |k: usize| (b.o[k].min(b.c[k]), b.o[k].max(b.c[k]));
        s.set(0, flag(i > 0 && (body(i - 1).0 > body(i).1 || body(i - 1).1 < body(i).0)));
    }
    ma_colored, "Moving Average - Colored", 2, |s, i| {
        let (a, kind) = (s.src(1), s.int(0));
        let (x, y) = (avg(kind, a, s.x(0), i, s.n(3)), avg(kind, a, s.x(1), i, s.n(4)));
        let up = x > y;
        s.sets(&[(0, if up { x } else { y }), (1, if up { y } else { x })]);
        s.color(0, s.own(if up { if s.b.c[i] > x { 0 } else { 1 } } else if s.b.c[i] < x { 3 } else { 2 }));
    }
    runs, "Elliott Waves", 2, |s, i| {
        let (a, part) = (s.src(0), s.f(1));
        s.sets(&[(0, 0.0), (1, 0.0)]);
        (s.x(0)[i], s.x(1)[i]) = (0.0, 0.0);
        let Some(m) = i.checked_sub(1).filter(|m| *m > 0) else { return };
        let d = a[m] - a[m - 1];
        for (k, d) in [(0, d), (1, -d)] {
            let n = s.x(k);
            n[m] = if d >= -part * d.abs() { n[m - 1] + 1.0 } else { 0.0 };
            let len = n[m - 1] as usize;
            if n[m] > 0.0 || len < 2 { continue; }
            let from = m - len;
            for j in 0..len { s.o(k)[from + j] = a[from] + (a[m - 1] - a[from]) * j as f64 / (len - 1) as f64; }
        }
    }
    macd_zero, "MACD Zero Cross Over System", 5, |s, i| {
        let (a, kind, n) = (s.src(0), s.int(4), [s.n(1), s.n(2), s.n(3)]);
        let d = avg(kind, a, s.x(2), i, n[0]) - avg(kind, a, s.x(3), i, n[1]);
        s.x(0)[i] = if d.is_nan() { 0.0 } else { d };
        if i >= n[0].max(n[1]) + n[2] { avg(kind, s.x(0), s.x(1), i, n[2]); } else { s.x(1)[i] = 0.0; }
        let c = cross(s.x(1), s.x(4), i);
        marks(&s, c > 0, c < 0, s.f(5) / 100.0 * (s.b.h[i] - s.b.l[i]));
    }
    tick_index, "Custom Tick Index", 0, |s, i| {
        let v = s.text(60).split(',').filter_map(|c| c.trim().parse::<i32>().ok()).filter_map(|c| Some((s.sc.chart(c, 3)?, s.sc.chart(c, 18)?))).map(|(p, t)| {
            let old = (0..i).rev().take(1000).find(|k| t[*k] != t[i]).map_or(f64::NAN, |k| p[k]);
            if p[i] > old { 1.0 } else if p[i] < old { -1.0 } else { 0.0 }
        }).sum();
        s.set(0, v);
    }
    mama, "MESA Adaptive Moving Average", 14, |s, i| {
        let (x, o, f) = (s.src(0), s.x(12), s.x(13));
        let (sm, de, q1, i1, ph, i2, q2, re, im, pe) = (s.x(0), s.x(1), s.x(2), s.x(3), s.x(4), s.x(5), s.x(6), s.x(7), s.x(8), s.x(9));
        let old = |a: &[f64]| if i > 0 { a[i - 1] } else { 0.0 };
        let one = |v: f64| v as f32;
        let g = 0.075 * one(old(pe)) + 0.54;
        let turn = |a: &[f64]| (0.0962 * one(a[i]) + 0.5769 * one(ago(a, i, 2)) - 0.5769 * one(ago(a, i, 4)) - 0.0962 * one(ago(a, i, 6))) * g;
        let slow = |v: f32, was: f64| (0.2 * v + 0.8 * one(was)) as f64;
        sm[i] = ((4.0 * one(x[i]) + 3.0 * one(ago(x, i, 1)) + 2.0 * one(ago(x, i, 2)) + one(ago(x, i, 3))) / 10.0) as f64;
        de[i] = turn(sm) as f64;
        q1[i] = turn(de) as f64;
        i1[i] = ago(de, i, 3);
        i2[i] = slow(one(i1[i]) - turn(q1), old(i2));
        q2[i] = slow(one(q1[i]) + turn(i1), old(q2));
        re[i] = slow(one(i2[i]) * one(old(i2)) + one(q2[i]) * one(old(q2)), old(re));
        im[i] = slow(one(i2[i]) * one(old(q2)) - one(q2[i]) * one(old(i2)), old(im));
        let p = if im[i] != 0.0 && re[i] != 0.0 { 360.0 / (57.3 * (one(im[i]) / one(re[i])).atan()) } else { 0.0 };
        let p = p.min(1.5 * one(old(pe))).max(0.67 * one(old(pe))).clamp(6.0, 50.0);
        pe[i] = if i > 0 { slow(p, pe[i - 1]) } else { p as f64 };
        ph[i] = if i1[i] != 0.0 { (57.3 * (one(q1[i]) / one(i1[i])).atan()) as f64 } else { 0.0 };
        let a = (one(s.f(1)) / (one(old(ph)) - one(ph[i])).max(1.0)).max(one(s.f(2)));
        o[i] = (a * one(x[i]) + (1.0 - a) * one(old(o))) as f64;
        f[i] = (0.5 * a * one(o[i]) + (1.0 - 0.5 * a) * one(old(f))) as f64;
        if i >= 50 { s.sets(&[(0, o[i]), (1, f[i])]); }
        s.set(14, 0.33 * pe[i] + 0.67 * old(s.o(14)));
    }
    repulse, "Repulse", 4, |s, i| {
        let (b, n) = (&s.b, s.n(0).min(i + 1));
        let (h, l, o, c) = (hh(b.h, i, n), ll(b.l, i, n), b.o[i + 1 - n], b.c[i]);
        (s.x(0)[i], s.x(1)[i]) = (100.0 * over(3.0 * c - 2.0 * l - o, c), 100.0 * over(o + 2.0 * h - 3.0 * c, c));
        s.set(0, avg(0, s.x(0), s.x(2), i, 5 * s.n(0)) - avg(0, s.x(1), s.x(3), i, 5 * s.n(0)));
    }
}
#[test]
fn before_the_first_bar_stands_the_first() {
    let a = [4.0, 1.0, 1.0, 1.0];
    assert_eq!((ago(&a, 1, 5), four(|k| a[k], 0), four(|k| a[k], 1)), (4.0, 4.0, 21.0 / 6.0));
    assert_eq!((gravity(&a, 0, 5), gravity(&[0.0], 0, 5)), (0.0, 0.0));
    assert_eq!(phase(&a, 3, 0), 0.0);
    let y: Vec<f64> = (0..8).map(|k| (TAU * k as f64 / 8.0).cos()).collect();
    assert!((phase(&y, 7, 8) - 45.0).abs() < 1e-6);
}
