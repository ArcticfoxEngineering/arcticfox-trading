use crate::kit::*;


pub fn one_div(sc: &mut Ctx) {
    let s = In::new(sc).src(3);
    let (b, i) = go!(sc, true, "1/Price" => BLUE);
    let x = px(&b, s, i);
    sc.out(0)[i] = if x != 0.0 { 1.0 / x } else { f64::NAN };
}
pub fn bar_difference(sc: &mut Ctx) {
    let k = In::new(sc).list("Difference", 0, c"Last - Open;High - Low;Last - Prior Last");
    styled(sc, 0, "Difference", Draw::Histogram, BLUE, 2);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let v = match k { 0 => b.c[i] - b.o[i], 1 => b.h[i] - b.l[i], _ => if i > 0 { b.c[i] - b.c[i - 1] } else { 0.0 } };
    sc.out(0)[i] = v;
    tint(sc, 0, v >= 0.0);
}
pub fn bars_in_ticks(sc: &mut Ctx) {
    let (b, i) = go!(sc, true, "Range in Ticks" => BLUE);
    sc.out(0)[i] = ((b.h[i] - b.l[i]) / sc.tick_size().abs().max(1e-12)).round();
}
pub fn previous_bar_close(sc: &mut Ctx) {
    let (b, i) = go!(sc, false, "Previous Close" => YELLOW);
    sc.out(0)[i] = prev(b.c, i);
}
pub fn cumulative_adjusted(sc: &mut Ctx) {
    let (b, i) = go!(sc, true, "CAV" => BLUE);
    let o = sc.out(0);
    o[i] = b.c[i] - b.o[i] + if i > 0 { o[i - 1] } else { 0.0 };
}


fn weighted_ma(sc: &mut Ctx, kind: u8) {
    let mut q = In::new(sc);
    let (s, n) = (q.src(3), q.n("Length", 10));
    let (b, i) = go!(sc, false, "Average" => ORANGE);
    let x = feed(sc, s);
    let (mut a, mut w) = (0.0, 0.0);
    for k in 0..n.min(i) {
        let j = i - k;
        let mv = (x[j] - x[j - 1]).abs();
        let g = match kind { 0 => mv, 1 => mv * b.v[j], _ => mv * b.v[j] * (n - k) as f64 };
        a += x[j] * g;
        w += g;
    }
    sc.out(0)[i] = if w > 0.0 { a / w } else { x[i] };
}
pub fn ma_move(sc: &mut Ctx) { weighted_ma(sc, 0) }
pub fn ma_volume_move(sc: &mut Ctx) { weighted_ma(sc, 1) }
pub fn ma_weight_volume_move(sc: &mut Ctx) { weighted_ma(sc, 2) }

pub fn ma_skip_zeros(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, n) = (q.src(3), q.n("Length", 10));
    let (_, i) = go!(sc, false, "Average" => ORANGE);
    ta::movavg(ta::MA_SIMPLE_SKIP_ZEROS, feed(sc, s), sc.out(0), i, n);
}
pub fn ma_rolling(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, n) = (q.src(3), q.n("Length", 10));
    let (_, i) = go!(sc, false, "Average" => ORANGE);
    ta::sma(feed(sc, s), sc.out(0), i, n);
}
pub fn ma_block(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, n) = (q.src(3), q.n("Block Length", 10));
    let (_, i) = go!(sc, false, "Block Average" => ORANGE);
    let x = feed(sc, s);
    let k = i % n;
    sc.out(0)[i] = ta::sum(x, i, k + 1) / (k + 1) as f64;
}
pub fn ma_time(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, m) = (q.src(3), q.n("Time Period in Minutes", 30));
    let (b, i) = go!(sc, false, "Average" => ORANGE);
    let x = feed(sc, s);
    let from = b.t[i] - m as i64 * 60_000_000_000;
    let k = b.t[..=i].partition_point(|t| *t <= from).min(i);
    sc.out(0)[i] = x[k..=i].iter().sum::<f64>() / (i + 1 - k) as f64;
}
pub fn ma_exp_regression(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, n) = (q.src(3), q.n("Length", 10));
    let (_, i) = go!(sc, false, "Exponential Regression" => ORANGE);
    let (x, l) = (feed(sc, s), sc.ex(0, 0));
    l[i] = if x[i] > 0.0 { x[i].ln() } else { f64::NAN };
    sc.out(0)[i] = ta::linreg(l, i, n).exp();
}
pub fn adaptive_binary_wave(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, n, fast, slow, f) = (q.src(3), q.n("Length", 10), q.f("Fast Smoothing", 2.0), q.f("Slow Smoothing", 30.0), q.f("Filter Percent", 15.0));
    let (_, i) = go!(sc, true, "Binary Wave" => BLUE);
    let (x, a, d) = (feed(sc, s), sc.ex(0, 0), sc.ex(0, 1));
    if i < n { a[i] = x[i]; sc.out(0)[i] = 0.0; return; }
    let path: f64 = (i + 1 - n..=i).map(|k| (x[k] - x[k - 1]).abs()).sum();
    let er = div((x[i] - x[i - n]).abs(), path);
    let (kf, ks) = (2.0 / (fast + 1.0), 2.0 / (slow + 1.0));
    let k = (er * (kf - ks) + ks).powi(2);
    a[i] = a[i - 1] + k * (x[i] - a[i - 1]);
    d[i] = a[i] - a[i - 1];
    let lim = f / 100.0 * ta::stddev(d, i, n);
    let (lo, hi) = (ta::lowest(a, i, n), ta::highest(a, i, n));
    sc.out(0)[i] = if a[i] - lo > lim { 1.0 } else { 0.0 } - if hi - a[i] > lim { 1.0 } else { 0.0 };
}
pub fn three_averages(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let s = q.src(3);
    let v = [(q.ma(2), q.n("Length 1", 5)), (q.ma(2), q.n("Length 2", 10)), (q.ma(2), q.n("Length 3", 20))];
    let (_, i) = go!(sc, false, "Average 1" => BLUE, "Average 2" => ORANGE, "Average 3" => PURPLE);
    let x = feed(sc, s);
    for (k, (t, n)) in v.into_iter().enumerate() { ta::movavg(t, x, sc.out(k), i, n); }
}
pub fn moving_linreg(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, n) = (q.src(3), q.n("Length", 14));
    let (_, i) = go!(sc, false, "Regression" => ORANGE);
    sc.out(0)[i] = ta::linreg(feed(sc, s), i, n);
    if i > 0 { tint(sc, 0, sc.out(0)[i] >= sc.out(0)[i - 1]); }
}
fn rsi(sc: &Ctx, x: &[f64], i: usize, n: usize, kind: usize) -> f64 {
    let (u, d, au, ad) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 4), sc.ex(0, 5));
    let m = if i > 0 { x[i] - x[i - 1] } else { 0.0 };
    (u[i], d[i]) = (m.max(0.0), (-m).max(0.0));
    let t = [ta::MA_SIMPLE, ta::MA_EXP, ta::MA_WILDERS][kind];
    ta::movavg(t, u, au, i, n);
    ta::movavg(t, d, ad, i, n);
    let s = au[i] + ad[i];
    if s.is_nan() { f64::NAN } else if s == 0.0 { 50.0 } else { 100.0 * au[i] / s }
}
pub fn adaptive_rsi_ma(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, n, k, sm) = (q.src(3), q.n("RSI Length", 14), q.f("Scale Factor", 6.0), q.n("Smoothing Length", 5));
    let (_, i) = go!(sc, false, "ARSI" => ORANGE, "Smoothed" => BLUE);
    let x = feed(sc, s);
    let r = rsi(sc, x, i, n, 2);
    let o = sc.out(0);
    let a = if r.is_nan() { 1.0 } else { (k * (r / 100.0 - 0.5).abs()).clamp(0.0, 1.0) };
    o[i] = if i == 0 || o[i - 1].is_nan() { x[i] } else { o[i - 1] + a * (x[i] - o[i - 1]) };
    ta::sma(o, sc.out(1), i, sm);
}
fn rsi_with(sc: &mut Ctx, kind: usize) {
    let mut q = In::new(sc);
    let (s, n, m) = (q.src(3), q.n("RSI Length", 10), q.n("Average Length", 3));
    let (_, i) = go!(sc, true, "RSI" => BLUE, "Average" => ORANGE, "70" => GRAY, "30" => GRAY);
    sc.out(0)[i] = rsi(sc, feed(sc, s), i, n, kind);
    ta::sma(sc.out(0), sc.out(1), i, m);
    level(sc, 2, 70.0);
    level(sc, 3, 30.0);
}
pub fn rsi_ts(sc: &mut Ctx) { rsi_with(sc, 0) }
pub fn rsi_w(sc: &mut Ctx) { rsi_with(sc, 2) }

pub fn mama(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, fast, slow) = (q.src(5), q.f("Fast Limit", 0.5), q.f("Slow Limit", 0.05));
    let (_, i) = go!(sc, false, "MAMA" => ORANGE, "FAMA" => BLUE);
    let x = feed(sc, s);
    let (o, f) = (sc.out(0), sc.out(1));
    let (sm, de, q1, i1, ph) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2), sc.ex(0, 4), sc.ex(0, 5));
    let (i2, q2, re, im, pe) = (sc.ex(1, 0), sc.ex(1, 1), sc.ex(1, 2), sc.ex(1, 3), sc.ex(1, 4));
    if i < 12 { (o[i], f[i], sm[i], pe[i]) = (x[i], x[i], x[i], 6.0); return; }
    let ht = |a: &[f64], i: usize| 0.0962 * a[i] + 0.5769 * a[i - 2] - 0.5769 * a[i - 4] - 0.0962 * a[i - 6];
    let g = 0.075 * pe[i - 1] + 0.54;
    sm[i] = (4.0 * x[i] + 3.0 * x[i - 1] + 2.0 * x[i - 2] + x[i - 3]) / 10.0;
    de[i] = ht(sm, i) * g;
    q1[i] = ht(de, i) * g;
    i1[i] = de[i - 3];
    let (ji, jq) = (ht(i1, i) * g, ht(q1, i) * g);
    i2[i] = 0.2 * (i1[i] - jq) + 0.8 * i2[i - 1];
    q2[i] = 0.2 * (q1[i] + ji) + 0.8 * q2[i - 1];
    re[i] = 0.2 * (i2[i] * i2[i - 1] + q2[i] * q2[i - 1]) + 0.8 * re[i - 1];
    im[i] = 0.2 * (i2[i] * q2[i - 1] - q2[i] * i2[i - 1]) + 0.8 * im[i - 1];
    let p = if im[i] != 0.0 && re[i] != 0.0 { 2.0 * PI / (im[i] / re[i]).atan() } else { pe[i - 1] };
    let p = p.clamp(0.67 * pe[i - 1], 1.5 * pe[i - 1]).clamp(6.0, 50.0);
    pe[i] = 0.2 * p + 0.8 * pe[i - 1];
    ph[i] = if i1[i] != 0.0 { (q1[i] / i1[i]).atan().to_degrees() } else { ph[i - 1] };
    let a = (fast / (ph[i - 1] - ph[i]).max(1.0)).max(slow);
    o[i] = a * x[i] + (1.0 - a) * o[i - 1];
    f[i] = 0.5 * a * o[i] + (1.0 - 0.5 * a) * f[i - 1];
}
pub fn bw_average(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, n, d) = (q.src(5), q.n("Length", 13), q.int("Displacement", 8, 0, 500) as usize);
    let (_, i) = go!(sc, false, "Average" => BLUE);
    let a = sc.ex(0, 0);
    ta::wilder(feed(sc, s), a, i, n);
    sc.out(0)[i] = if i >= d { a[i - d] } else { f64::NAN };
}
pub fn woodies_ema(sc: &mut Ctx) {
    let n = In::new(sc).n("Length", 34);
    let (b, i) = go!(sc, false, "EMA" => ORANGE);
    ta::ema(b.c, sc.out(0), i, n);
}
pub fn average_continuous(sc: &mut Ctx) {
    let s = In::new(sc).src(3);
    let (_, i) = go!(sc, false, "Average" => ORANGE);
    let (x, a) = (feed(sc, s), sc.ex(0, 0));
    a[i] = x[i] + if i > 0 { a[i - 1] } else { 0.0 };
    sc.out(0)[i] = a[i] / (i + 1) as f64;
}
pub fn true_bar_average(sc: &mut Ctx) {
    let n = In::new(sc).n("Length", 10);
    let (b, i) = go!(sc, false, "Average" => ORANGE);
    let a = sc.ex(0, 0);
    let p = if i > 0 { b.c[i - 1] } else { b.o[i] };
    a[i] = (b.h[i].max(p) + b.l[i].min(p)) / 2.0;
    ta::sma(a, sc.out(0), i, n);
}


pub fn envelope(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, k, v) = (q.src(3), q.list("Band Type", 1, c"Fixed Value;Percentage"), q.f("Value", 1.0));
    let (_, i) = go!(sc, false, "Top" => BLUE, "Bottom" => BLUE);
    let x = feed(sc, s)[i];
    let d = if k == 0 { v } else { x * v / 100.0 };
    (sc.out(0)[i], sc.out(1)[i]) = (x + d, x - d);
}
pub fn hurst_bands(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, n) = (q.src(5), q.n("Length", 10));
    let p = [q.f("Inner Band Percent", 1.6), q.f("Outer Band Percent", 2.6), q.f("Extreme Band Percent", 4.2)];
    let (_, i) = go!(sc, false, "Centre" => GRAY, "Inner Top" => GREEN, "Inner Bottom" => GREEN, "Outer Top" => ORANGE, "Outer Bottom" => ORANGE, "Extreme Top" => RED, "Extreme Bottom" => RED);
    let (x, a) = (feed(sc, s), sc.ex(0, 0));
    ta::sma(x, a, i, n);
    let d = n / 2 + 1;
    let m = if i >= d { a[i - d] } else { f64::NAN };
    sc.out(0)[i] = m;
    for (k, p) in p.iter().enumerate() { sc.out(1 + 2 * k)[i] = m * (1.0 + p / 100.0); sc.out(2 + 2 * k)[i] = m * (1.0 - p / 100.0); }
}
pub fn linreg_end_channel(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, n, k) = (q.src(3), q.n("Length", 50), q.f("Standard Deviations", 2.0));
    let (_, i) = go!(sc, false, "Regression" => ORANGE, "Top" => BLUE, "Bottom" => BLUE);
    let x = feed(sc, s);
    let (m, g) = (ta::linreg(x, i, n), ta::slope(x, i, n));
    if m.is_nan() { for k in 0..3 { nan(sc, k); } return; }
    let e = ((0..n).map(|j| (x[i - j] - (m - g * j as f64)).powi(2)).sum::<f64>() / n as f64).sqrt() * k;
    (sc.out(0)[i], sc.out(1)[i], sc.out(2)[i]) = (m, m + e, m - e);
}
fn macd_bands(sc: &mut Ctx, improved: bool) {
    let mut q = In::new(sc);
    let (f, s, n, k) = (q.n("Fast Length", 12), q.n("Slow Length", 26), q.n("Band Length", 10), q.f("Standard Deviations", 1.0));
    let (b, i) = go!(sc, true, "MACD" => BLUE, "Top" => GRAY, "Middle" => YELLOW, "Bottom" => GRAY);
    let (a, c, o) = (sc.ex(0, 0), sc.ex(0, 1), sc.out(0));
    ta::ema(b.c, a, i, f);
    ta::ema(b.c, c, i, s);
    o[i] = a[i] - c[i];
    if improved { ta::sma(o, sc.out(2), i, n); } else { ta::ema(o, sc.out(2), i, n); }
    let (m, d) = (sc.out(2)[i], ta::stddev(o, i, n) * k);
    (sc.out(1)[i], sc.out(3)[i]) = (m + d, m - d);
    tint(sc, 0, i == 0 || o[i] >= o[i - 1]);
}
pub fn macd_bb_standard(sc: &mut Ctx) { macd_bands(sc, false) }
pub fn macd_bb_improved(sc: &mut Ctx) { macd_bands(sc, true) }

fn squeeze(sc: &mut Ctx, regression: bool) {
    let mut q = In::new(sc);
    let (n, bb, kc) = (q.n("Length", 20), q.f("Bollinger Multiplier", 2.0), q.f("Keltner Multiplier", 1.5));
    styled(sc, 0, "Momentum", Draw::Histogram, BLUE, 3);
    styled(sc, 1, "Squeeze", Draw::Points, RED, 4);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (tr, av, d) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2));
    let r = atr(&b, i, n, tr, av);
    let m = mean(b.c, i, n);
    let mid = if regression { ((ta::highest(b.h, i, n) + ta::lowest(b.l, i, n)) / 2.0 + m) / 2.0 } else { m };
    d[i] = if mid.is_nan() { 0.0 } else { b.c[i] - mid };
    let o = sc.out(0);
    let v = if regression { ta::linreg(d, i, n) } else { d[i] };
    o[i] = if v.is_nan() { 0.0 } else { v };
    sc.out(1)[i] = 0.0;
    tint(sc, 1, div(ta::stddev(b.c, i, n) * bb, r * kc) > 1.0);
    let up = i == 0 || o[i] >= o[i - 1];
    sc.color(0, i, match (o[i] >= 0.0, up) { (true, true) => GREEN, (true, false) => rgb(20, 90, 60), (false, false) => RED, _ => rgb(110, 35, 45) });
}
pub fn bollinger_squeeze(sc: &mut Ctx) { squeeze(sc, true) }
pub fn bollinger_squeeze3(sc: &mut Ctx) { squeeze(sc, false) }

fn trail(sc: &mut Ctx, mid: bool) {
    let mut q = In::new(sc);
    let (n, k) = (q.n("ATR Length", 10), q.f("Multiplier", 3.0));
    let (b, i) = go!(sc, false, "Stop" => GREEN);
    let (tr, av, dir) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2));
    let r = atr(&b, i, n, tr, av);
    let o = sc.out(0);
    if r.is_nan() || i == 0 { (o[i], dir[i]) = (f64::NAN, 1.0); return; }
    let p = if mid { (b.h[i] + b.l[i]) / 2.0 } else { b.c[i] };
    let (up, dn, old) = (p - k * r, p + k * r, o[i - 1]);
    let was = dir[i - 1] > 0.0;
    dir[i] = if old.is_nan() { 1.0 } else if was && b.c[i] < old { -1.0 } else if !was && b.c[i] > old { 1.0 } else { dir[i - 1] };
    let now = dir[i] > 0.0;
    o[i] = if now { if was && !old.is_nan() { up.max(old) } else { up } } else if !was { dn.min(old) } else { dn };
    tint(sc, 0, now);
}
pub fn supertrend_stop(sc: &mut Ctx) { trail(sc, true) }
pub fn volatility_trend(sc: &mut Ctx) { trail(sc, false) }

pub fn value_chart_levels(sc: &mut Ctx) {
    let n = In::new(sc).n("Length", 5);
    let (b, i) = go!(sc, false, "+8" => RED, "+4" => ORANGE, "Middle" => GRAY, "-4" => GREEN, "-8" => BLUE);
    let (m, r) = (sc.ex(0, 0), sc.ex(0, 1));
    m[i] = (b.h[i] + b.l[i]) / 2.0;
    r[i] = b.h[i] - b.l[i];
    let (a, u) = (mean(m, i, n), mean(r, i, n) * 0.2);
    for (k, l) in [8.0, 4.0, 0.0, -4.0, -8.0].iter().enumerate() { sc.out(k)[i] = a + l * u; }
}


pub fn ad_flow(sc: &mut Ctx) {
    let (b, i) = go!(sc, true, "Flow" => BLUE);
    let o = sc.out(0);
    o[i] = div(b.c[i] - b.o[i], b.h[i] - b.l[i]) * b.v[i] + if i > 0 { o[i - 1] } else { 0.0 };
}
pub fn arms_ease(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (t, n, d) = (q.ma(2), q.n("Length", 10), q.f("Volume Divisor", 10_000.0));
    let (b, i) = go!(sc, true, "Ease of Movement" => BLUE);
    let a = sc.ex(0, 0);
    let mid = |k: usize| (b.h[k] + b.l[k]) / 2.0;
    a[i] = if i == 0 { 0.0 } else { (mid(i) - mid(i - 1)) * div(b.h[i] - b.l[i], b.v[i] / d.abs().max(1.0)) };
    ta::movavg(t, a, sc.out(0), i, n);
}
fn awesome(sc: &mut Ctx, accel: bool) {
    let mut q = In::new(sc);
    let (f, s, n) = (q.n("Fast Length", 5), q.n("Slow Length", 34), q.n("Signal Length", 5));
    styled(sc, 0, if accel { "AC" } else { "AO" }, Draw::Histogram, GREEN, 3);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (m, a) = (sc.ex(0, 0), sc.ex(0, 1));
    m[i] = (b.h[i] + b.l[i]) / 2.0;
    a[i] = mean(m, i, f) - mean(m, i, s);
    let o = sc.out(0);
    o[i] = if accel { a[i] - mean(a, i, n) } else { a[i] };
    tint(sc, 0, i == 0 || !(o[i] < o[i - 1]));
}
pub fn bw_awesome(sc: &mut Ctx) { awesome(sc, false) }
pub fn bw_accelerator(sc: &mut Ctx) { awesome(sc, true) }

pub fn cci_predictor(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (n, l) = (q.n("CCI Length", 14).max(2), q.f("CCI Level", 100.0));
    let (b, i) = go!(sc, false, "Upper" => GREEN, "Zero" => GRAY, "Lower" => RED);
    let t = sc.ex(0, 0);
    t[i] = px(&b, 6, i);
    if i + 1 < n { for k in 0..3 { nan(sc, k); } return; }
    let old = &t[i + 2 - n..=i];
    let m0 = old.iter().sum::<f64>();
    let of = |x: f64| { let m = (m0 + x) / n as f64; let d = (old.iter().map(|v| (v - m).abs()).sum::<f64>() + (x - m).abs()) / n as f64; div(x - m, 0.015 * d) };
    let span = (ta::highest(t, i, n) - ta::lowest(t, i, n)).max(1e-9) * 20.0;
    for (k, want) in [l, 0.0, -l].into_iter().enumerate() {
        let (mut lo, mut hi) = (t[i] - span, t[i] + span);
        for _ in 0..48 { let c = (lo + hi) / 2.0; if of(c) < want { lo = c } else { hi = c } }
        sc.out(k)[i] = if (of(hi) - want).abs() < 1.0 { (lo + hi) / 2.0 } else { f64::NAN };
    }
}
fn angle(b: &Bars, m: &[f64], i: usize, n: usize) -> f64 {
    if i < n { return 0.0; }
    let (h, l) = (ta::highest(b.h, i, n), ta::lowest(b.l, i, n));
    (div(m[i] - m[i - 1], px(b, 6, i)) * div(25.0, h - l) * l).atan().to_degrees()
}
pub fn chop_zone(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (n, e) = (q.n("High/Low Length", 30), q.n("EMA Length", 34));
    styled(sc, 0, "Chop Zone", Draw::Histogram, YELLOW, 8);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let m = sc.ex(0, 0);
    ta::ema(b.c, m, i, e);
    sc.out(0)[i] = 1.0;
    let a = angle(&b, m, i, n);
    const UP: [u32; 4] = [rgb(0, 150, 136), rgb(165, 214, 167), rgb(67, 160, 71), rgb(38, 198, 218)];
    const DOWN: [u32; 4] = [rgb(255, 183, 77), rgb(255, 109, 0), rgb(233, 30, 99), rgb(213, 0, 0)];
    let k = [0.71, 2.14, 3.57, 5.0].iter().filter(|l| a.abs() >= **l).count();
    sc.color(0, i, if k == 0 { YELLOW } else if a > 0.0 { UP[k - 1] } else { DOWN[k - 1] });
}
pub fn sidewinder(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (e, l, lim) = (q.n("EMA Length", 34), q.n("LSMA Length", 25), q.f("Angle Threshold", 3.57));
    styled(sc, 0, "Sidewinder", Draw::Histogram, YELLOW, 8);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (m, r) = (sc.ex(0, 0), sc.ex(0, 1));
    ta::ema(b.c, m, i, e);
    let g = ta::linreg(b.c, i, l);
    r[i] = if g.is_nan() { b.c[i] } else { g };
    let (x, y) = (angle(&b, m, i, 30), angle(&b, r, i, 30));
    sc.out(0)[i] = 1.0;
    let s = if x * y > 0.0 { x.abs() + y.abs() } else { 0.0 };
    sc.color(0, i, if s > 2.0 * lim { GREEN } else if s > lim { YELLOW } else { RED });
}
pub fn clear_method(sc: &mut Ctx) {
    let (b, i) = go!(sc, false, "Swing" => GREEN);
    let (dir, c) = (sc.ex(0, 0), sc.ex(0, 1));
    (dir[i], c[i]) = if i == 0 { (1.0, b.l[0]) } else if dir[i - 1] > 0.0 { if b.h[i] < c[i - 1] { (-1.0, b.h[i]) } else { (1.0, c[i - 1].max(b.l[i])) } } else if b.l[i] > c[i - 1] { (1.0, b.l[i]) } else { (-1.0, c[i - 1].min(b.h[i])) };
    sc.out(0)[i] = c[i];
    tint(sc, 0, dir[i] > 0.0);
}
pub fn demand_index(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (n, s) = (q.n("Length", 19), q.n("Smoothing Length", 10));
    let (b, i) = go!(sc, true, "Demand Index" => BLUE, "Average" => ORANGE);
    let (w, r, av, bp, sp) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2), sc.ex(0, 4), sc.ex(0, 5));
    let (eb, es, ev) = (sc.ex(1, 0), sc.ex(1, 1), sc.ex(1, 2));
    w[i] = (b.h[i] + b.l[i] + 2.0 * b.c[i]) / 4.0;
    r[i] = if i == 0 { b.h[i] - b.l[i] } else { b.h[i].max(b.h[i - 1]) - b.l[i].min(b.l[i - 1]) };
    ta::ema(r, av, i, n);
    ta::ema(b.v, ev, i, n);
    let v = div(b.v[i], ev[i]);
    let ch = if i == 0 { 0.0 } else { div(w[i] - w[i - 1], w[i].min(w[i - 1])) };
    let k = v / (3.0 * div(w[i], av[i]) * ch.abs()).min(88.0).exp();
    (bp[i], sp[i]) = if ch >= 0.0 { (v, k) } else { (k, v) };
    ta::ema(bp, eb, i, n);
    ta::ema(sp, es, i, n);
    sc.out(0)[i] = 100.0 * if eb[i] >= es[i] { 1.0 - div(es[i], eb[i]) } else { div(eb[i], es[i]) - 1.0 };
    ta::sma(sc.out(0), sc.out(1), i, s);
}
fn demarker(sc: &mut Ctx, second: bool) {
    let n = In::new(sc).n("Length", if second { 8 } else { 13 });
    let (b, i) = go!(sc, true, "DeMarker" => BLUE, "70" => GRAY, "30" => GRAY);
    let (u, d) = (sc.ex(0, 0), sc.ex(0, 1));
    (u[i], d[i]) = if i == 0 { (0.0, 0.0) } else if second { ((b.h[i] - b.c[i - 1]).max(0.0) + b.c[i] - b.l[i], (b.c[i - 1] - b.l[i]).max(0.0) + b.h[i] - b.c[i]) } else { ((b.h[i] - b.h[i - 1]).max(0.0), (b.l[i - 1] - b.l[i]).max(0.0)) };
    let (a, c) = (ta::sum(u, i, n), ta::sum(d, i, n));
    sc.out(0)[i] = if i < n { f64::NAN } else if a + c > 0.0 { 100.0 * a / (a + c) } else { 50.0 };
    level(sc, 1, 70.0);
    level(sc, 2, 30.0);
}
pub fn demarker1(sc: &mut Ctx) { demarker(sc, false) }
pub fn demarker2(sc: &mut Ctx) { demarker(sc, true) }

pub fn detrended(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, n) = (q.src(3), q.n("Length", 10));
    let (_, i) = go!(sc, true, "Detrended" => BLUE);
    let (x, a, d) = (feed(sc, s), sc.ex(0, 0), n / 2 + 1);
    ta::sma(x, a, i, n);
    sc.out(0)[i] = if i >= d { x[i] - a[i - d] } else { f64::NAN };
}
fn dmi(sc: &Ctx, b: &Bars, i: usize, n: usize, nx: usize) -> (f64, f64, f64) {
    let (p, m, t, sp, sm, st) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2), sc.ex(0, 3), sc.ex(0, 4), sc.ex(0, 5));
    let (dx, ax) = (sc.ex(1, 0), sc.ex(1, 1));
    let (u, d) = if i == 0 { (0.0, 0.0) } else { (b.h[i] - b.h[i - 1], b.l[i - 1] - b.l[i]) };
    p[i] = if u > d && u > 0.0 { u } else { 0.0 };
    m[i] = if d > u && d > 0.0 { d } else { 0.0 };
    t[i] = ta::true_range(b.h, b.l, b.c, i);
    ta::wilder(p, sp, i, n);
    ta::wilder(m, sm, i, n);
    ta::wilder(t, st, i, n);
    if sp[i].is_nan() { (dx[i], ax[i]) = (0.0, f64::NAN); return (f64::NAN, f64::NAN, f64::NAN); }
    let (dp, dm) = (100.0 * div(sp[i], st[i]), 100.0 * div(sm[i], st[i]));
    dx[i] = 100.0 * div((dp - dm).abs(), dp + dm);
    if i + 1 >= n + nx { ta::wilder(dx, ax, i, nx); } else { ax[i] = f64::NAN; }
    (dp, dm, ax[i])
}
pub fn dmi_adx_adxr(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (n, nx, k) = (q.n("DX Length", 14), q.n("DX Mov Avg Length", 14), q.n("ADXR Interval", 14));
    let (b, i) = go!(sc, true, "DI+" => GREEN, "DI-" => RED, "ADX" => BLUE, "ADXR" => ORANGE);
    let (p, m, a) = dmi(sc, &b, i, n, nx);
    (sc.out(0)[i], sc.out(1)[i], sc.out(2)[i]) = (p, m, a);
    sc.out(3)[i] = if i >= k { (a + sc.out(2)[i - k]) / 2.0 } else { f64::NAN };
}
pub fn dm_oscillator(sc: &mut Ctx) {
    let n = In::new(sc).n("Length", 14);
    let (b, i) = go!(sc, true, "DM Oscillator" => BLUE, "ADX" => ORANGE);
    let (p, m, a) = dmi(sc, &b, i, n, n);
    (sc.out(0)[i], sc.out(1)[i]) = (p - m, a);
}
pub fn dispersion(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, n) = (q.src(3), q.n("Length", 20));
    let (_, i) = go!(sc, true, "Dispersion %" => BLUE);
    let x = feed(sc, s);
    sc.out(0)[i] = 100.0 * div(ta::stddev(x, i, n), mean(x, i, n));
}
pub fn force_index(sc: &mut Ctx) {
    let (b, i) = go!(sc, true, "Force Index" => BLUE);
    sc.out(0)[i] = if i == 0 { 0.0 } else { b.v[i] * (b.c[i] - b.c[i - 1]) };
}
pub fn gann_trend(sc: &mut Ctx) {
    let (b, i) = go!(sc, true, "Trend" => BLUE);
    let (hi, lo, o) = (sc.ex(0, 0), sc.ex(0, 1), sc.out(0));
    if i < 2 { (hi[i], lo[i], o[i]) = (b.h[i], b.l[i], 0.0); return; }
    hi[i] = if b.h[i - 1] > b.h[i - 2] && b.h[i - 1] > b.h[i] { b.h[i - 1] } else { hi[i - 1] };
    lo[i] = if b.l[i - 1] < b.l[i - 2] && b.l[i - 1] < b.l[i] { b.l[i - 1] } else { lo[i - 1] };
    o[i] = if b.h[i] > hi[i] { 1.0 } else if b.l[i] < lo[i] { -1.0 } else { o[i - 1] };
}
pub fn high_low_volatility(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (n, y) = (q.n("Length", 20), q.f("Bars Per Year", 252.0));
    let (b, i) = go!(sc, true, "Volatility %" => BLUE);
    let a = sc.ex(0, 0);
    a[i] = if b.l[i] > 0.0 { (b.h[i] / b.l[i]).ln().powi(2) } else { 0.0 };
    sc.out(0)[i] = (mean(a, i, n) / (4.0 * 2f64.ln()) * y.abs()).sqrt() * 100.0;
}
pub fn hv_ratio(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, l) = (q.n("Short Length", 5), q.n("Long Length", 100));
    let (b, i) = go!(sc, true, "Ratio" => BLUE);
    let a = sc.ex(0, 0);
    a[i] = if i > 0 && b.c[i] > 0.0 && b.c[i - 1] > 0.0 { (b.c[i] / b.c[i - 1]).ln() } else { 0.0 };
    sc.out(0)[i] = div(ta::stddev(a, i, s), ta::stddev(a, i, l));
}
pub fn rvi2(sc: &mut Ctx) {
    let n = In::new(sc).n("Length", 10);
    let (b, i) = go!(sc, true, "RVI" => BLUE, "Signal" => ORANGE);
    let (u, d) = (sc.ex(0, 0), sc.ex(0, 1));
    let w = |f: &dyn Fn(usize) -> f64| if i < 3 { f(i) } else { (f(i) + 2.0 * f(i - 1) + 2.0 * f(i - 2) + f(i - 3)) / 6.0 };
    u[i] = w(&|k| b.c[k] - b.o[k]);
    d[i] = w(&|k| b.h[k] - b.l[k]);
    let o = sc.out(0);
    o[i] = div(ta::sum(u, i, n), ta::sum(d, i, n));
    sc.out(1)[i] = w(&|k| o[k]);
}
pub fn inertia2(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (n, l) = (q.n("RVI Length", 10), q.n("Regression Length", 20));
    let (b, i) = go!(sc, true, "Inertia" => BLUE);
    let (u, d, r) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2));
    (u[i], d[i]) = (b.c[i] - b.o[i], b.h[i] - b.l[i]);
    r[i] = 100.0 * div(ta::sum(u, i, n), ta::sum(d, i, n));
    sc.out(0)[i] = ta::linreg(r, i, l);
}
pub fn inverse_fisher(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (n, w) = (q.n("Stochastic Length", 5), q.n("Smoothing Length", 9));
    let (b, i) = go!(sc, true, "Inverse Fisher" => BLUE, "0.5" => GRAY, "-0.5" => GRAY);
    let (a, s) = (sc.ex(0, 0), sc.ex(0, 1));
    a[i] = 0.1 * (stoch(&b, i, n) - 50.0);
    ta::wma(a, s, i, w);
    let e = (2.0 * if s[i].is_nan() { 0.0 } else { s[i] }).exp();
    sc.out(0)[i] = (e - 1.0) / (e + 1.0);
    level(sc, 1, 0.5);
    level(sc, 2, -0.5);
}
fn kd(sc: &mut Ctx, slow: bool) {
    let mut q = In::new(sc);
    let (n, k, d) = (q.n("%K Length", 10), q.n("%K Smoothing", 3), q.n("%D Length", 3));
    let (b, i) = go!(sc, true, "%K" => BLUE, "%D" => ORANGE, "80" => GRAY, "20" => GRAY);
    let a = sc.ex(0, 0);
    a[i] = stoch(&b, i, n);
    if slow { ta::sma(a, sc.out(0), i, k); } else { sc.out(0)[i] = a[i]; }
    ta::sma(sc.out(0), sc.out(1), i, d);
    level(sc, 2, 80.0);
    level(sc, 3, 20.0);
}
pub fn kd_fast(sc: &mut Ctx) { kd(sc, false) }
pub fn kd_slow(sc: &mut Ctx) { kd(sc, true) }
pub fn stoch_dinapoli(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (n, k, d) = (q.n("%K Length", 8), q.n("%K Smoothing", 3), q.n("%D Smoothing", 3));
    let (b, i) = go!(sc, true, "%K" => BLUE, "%D" => ORANGE, "70" => GRAY, "30" => GRAY);
    let x = stoch(&b, i, n);
    let (a, o) = (sc.out(0), sc.out(1));
    a[i] = if i == 0 { x } else { a[i - 1] + (x - a[i - 1]) / k as f64 };
    o[i] = if i == 0 { x } else { o[i - 1] + (a[i] - o[i - 1]) / d as f64 };
    level(sc, 2, 70.0);
    level(sc, 3, 30.0);
}
pub fn stoch_percentile(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (s, n) = (q.src(3), q.n("Length", 14));
    let (_, i) = go!(sc, true, "Percentile" => BLUE);
    let x = feed(sc, s);
    let k = n.min(i + 1);
    sc.out(0)[i] = 100.0 * x[i + 1 - k..=i].iter().filter(|v| **v < x[i]).count() as f64 / (k - 1).max(1) as f64;
}
pub fn smi(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (n, a1, a2, g) = (q.n("Length", 13), q.n("First Smoothing", 25), q.n("Second Smoothing", 2), q.n("Signal Length", 9));
    let (b, i) = go!(sc, true, "SMI" => BLUE, "Signal" => ORANGE);
    let (d, r, d1, r1, d2, r2) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2), sc.ex(0, 3), sc.ex(0, 4), sc.ex(0, 5));
    let k = n.min(i + 1);
    let (h, l) = (ta::highest(b.h, i, k), ta::lowest(b.l, i, k));
    (d[i], r[i]) = (b.c[i] - (h + l) / 2.0, h - l);
    ta::ema(d, d1, i, a1);
    ta::ema(r, r1, i, a1);
    ta::ema(d1, d2, i, a2);
    ta::ema(r1, r2, i, a2);
    sc.out(0)[i] = 200.0 * div(d2[i], r2[i]);
    ta::ema(sc.out(0), sc.out(1), i, g);
}
fn lsma_side(sc: &mut Ctx, on_price: bool) {
    let mut q = In::new(sc);
    let (n, l) = (q.n("LSMA Length", 25), q.f("Level", 100.0));
    styled(sc, 0, "Upper", if on_price { Draw::Line } else { Draw::Points }, GREEN, 3);
    if !on_price { styled(sc, 1, "Lower", Draw::Points, RED, 3); pane(sc); }
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let r = ta::linreg(b.c, i, n);
    if on_price { sc.out(0)[i] = r; } else { (sc.out(0)[i], sc.out(1)[i]) = (l, -l); }
    let c = if r.is_nan() || b.c[i] == r { GRAY } else if b.c[i] > r { GREEN } else { RED };
    sc.color(0, i, c);
    if !on_price { sc.color(1, i, c); }
}
pub fn lsma_cci(sc: &mut Ctx) { lsma_side(sc, false) }
pub fn lsma_last(sc: &mut Ctx) { lsma_side(sc, true) }

pub fn macd_volume_weighted(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (f, s, g) = (q.n("Fast Length", 12), q.n("Slow Length", 26), q.n("Signal Length", 9));
    let (b, i) = go!(sc, true, "MACD" => BLUE, "Signal" => ORANGE, "Difference" => GRAY);
    let a = sc.ex(0, 0);
    a[i] = b.c[i] * b.v[i];
    let w = |n: usize| div(ta::sum(a, i, n), ta::sum(b.v, i, n));
    sc.out(0)[i] = w(f) - w(s);
    ta::ema(sc.out(0), sc.out(1), i, g);
    sc.out(2)[i] = sc.out(0)[i] - sc.out(1)[i];
}
pub fn mfi_colored(sc: &mut Ctx) {
    styled(sc, 0, "MFI", Draw::Histogram, GREEN, 4);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let o = sc.out(0);
    o[i] = div(b.h[i] - b.l[i], b.v[i]);
    if i > 0 { sc.color(0, i, match (o[i] > o[i - 1], b.v[i] > b.v[i - 1]) { (true, true) => GREEN, (false, false) => rgb(140, 90, 60), (true, false) => BLUE, _ => rgb(236, 72, 153) }); }
}
fn breadth(sc: &mut Ctx, kind: u8) {
    let mut q = In::new(sc);
    let (f, s) = (q.n("Fast Length", 19), q.n("Slow Length", 39));
    let (b, i) = go!(sc, true, ["Oscillator", "Summation", "A/D Line"][kind as usize] => BLUE);
    let (a, c, o) = (sc.ex(0, 0), sc.ex(0, 1), sc.out(0));
    ta::ema(b.c, a, i, f);
    ta::ema(b.c, c, i, s);
    let old = if i > 0 { o[i - 1] } else { 0.0 };
    o[i] = match kind { 0 => a[i] - c[i], 1 => a[i] - c[i] + old, _ => b.c[i] + old };
}
pub fn mcclellan_osc(sc: &mut Ctx) { breadth(sc, 0) }
pub fn mcclellan_sum(sc: &mut Ctx) { breadth(sc, 1) }
pub fn advance_decline(sc: &mut Ctx) { breadth(sc, 2) }

pub fn momentum_trend(sc: &mut Ctx) {
    let n = In::new(sc).n("Length", 10);
    styled(sc, 0, "Up", Draw::Points, GREEN, 3);
    styled(sc, 1, "Down", Draw::Points, RED, 3);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let m = |k: usize| if k >= n { b.c[k] - b.c[k - n] } else { 0.0 };
    let (x, y) = (m(i), if i > 0 { m(i - 1) } else { 0.0 });
    let gap = sc.tick_size().abs() * 3.0;
    sc.out(0)[i] = if x > 0.0 && x >= y { b.l[i] - gap } else { f64::NAN };
    sc.out(1)[i] = if x < 0.0 && x <= y { b.h[i] + gap } else { f64::NAN };
}
pub fn obv_with_ma(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (t, n) = (q.ma(2), q.n("Length", 10));
    let (b, i) = go!(sc, true, "OBV" => BLUE, "Average" => ORANGE);
    let o = sc.out(0);
    o[i] = if i == 0 { 0.0 } else if b.c[i] > b.c[i - 1] { o[i - 1] + b.v[i] } else if b.c[i] < b.c[i - 1] { o[i - 1] - b.v[i] } else { o[i - 1] };
    ta::movavg(t, o, sc.out(1), i, n);
}
pub fn one_time_framing(sc: &mut Ctx) {
    styled(sc, 0, "Bars", Draw::Histogram, GREEN, 3);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let o = sc.out(0);
    if i == 0 { o[0] = 0.0; return; }
    o[i] = match (b.l[i] >= b.l[i - 1], b.h[i] <= b.h[i - 1]) { (true, false) => o[i - 1].max(0.0) + 1.0, (false, true) => o[i - 1].min(0.0) - 1.0, (true, true) => o[i - 1], _ => 0.0 };
    tint(sc, 0, o[i] >= 0.0);
}
fn since(sc: &mut Ctx, kind: usize) {
    let (b, i) = go!(sc, true, ["Change Since Open", "% Since Open", "% Since Previous Close"][kind] => BLUE);
    let a = sc.ex(0, 0);
    a[i] = if new_day(&b, i) { if kind == 2 && i > 0 { b.c[i - 1] } else { b.o[i] } } else { a[i - 1] };
    let d = b.c[i] - a[i];
    sc.out(0)[i] = if kind == 0 { d } else { 100.0 * div(d, a[i]) };
    tint(sc, 0, d >= 0.0);
}
pub fn change_since_open(sc: &mut Ctx) { since(sc, 0) }
pub fn percent_since_open(sc: &mut Ctx) { since(sc, 1) }
pub fn percent_since_close(sc: &mut Ctx) { since(sc, 2) }
pub fn pmo(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (a, c, g) = (q.n("First Smoothing", 35), q.n("Second Smoothing", 20), q.n("Signal Length", 10));
    let (b, i) = go!(sc, true, "PMO" => BLUE, "Signal" => ORANGE);
    let (s, o) = (sc.ex(0, 0), sc.out(0));
    let r = if i == 0 { 0.0 } else { 100.0 * div(b.c[i] - b.c[i - 1], b.c[i - 1]) };
    s[i] = if i == 0 { r } else { s[i - 1] + (r - s[i - 1]) * 2.0 / a.max(2) as f64 };
    o[i] = if i == 0 { 10.0 * s[i] } else { o[i - 1] + (10.0 * s[i] - o[i - 1]) * 2.0 / c.max(2) as f64 };
    ta::ema(o, sc.out(1), i, g);
}
pub fn rei(sc: &mut Ctx) {
    let n = In::new(sc).n("Length", 8);
    let (b, i) = go!(sc, true, "REI" => BLUE, "60" => GRAY, "-60" => GRAY);
    let (u, d) = (sc.ex(0, 0), sc.ex(0, 1));
    (u[i], d[i]) = if i < 8 { (0.0, 0.0) } else {
        let (x, y) = (b.h[i] - b.h[i - 2], b.l[i] - b.l[i - 2]);
        let hi = b.h[i - 2] < b.c[i - 7] && b.h[i - 2] < b.c[i - 8] && b.h[i] < b.h[i - 5].max(b.h[i - 6]);
        let lo = b.l[i - 2] > b.c[i - 7] && b.l[i - 2] > b.c[i - 8] && b.l[i] > b.l[i - 5].min(b.l[i - 6]);
        (if hi || lo { 0.0 } else { x + y }, x.abs() + y.abs())
    };
    sc.out(0)[i] = 100.0 * div(ta::sum(u, i, n), ta::sum(d, i, n));
    level(sc, 1, 60.0);
    level(sc, 2, -60.0);
}
pub fn repulse(sc: &mut Ctx) {
    let n = In::new(sc).n("Length", 5);
    let (b, i) = go!(sc, true, "Repulse" => BLUE);
    let (u, d, eu, ed) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2), sc.ex(0, 3));
    let k = n.min(i + 1);
    let (h, l, o, c) = (ta::highest(b.h, i, k), ta::lowest(b.l, i, k), b.o[i + 1 - k], b.c[i]);
    (u[i], d[i]) = (100.0 * div(3.0 * c - 2.0 * l - o, c), 100.0 * div(o + 2.0 * h - 3.0 * c, c));
    ta::ema(u, eu, i, 5 * n);
    ta::ema(d, ed, i, 5 * n);
    sc.out(0)[i] = eu[i] - ed[i];
}
pub fn stix(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (a, d) = (q.study("Advances (None = Ask Volume)"), q.study("Declines (None = Bid Volume)"));
    let (b, i) = go!(sc, true, "STIX" => BLUE);
    let (x, y) = (sc.study(a.0, a.1).map_or(b.av[i], |v| v[i]), sc.study(d.0, d.1).map_or(b.bv[i], |v| v[i]));
    let r = if x + y > 0.0 { 100.0 * x / (x + y) } else { 50.0 };
    let o = sc.out(0);
    o[i] = if i == 0 || o[i - 1].is_nan() { r } else { 0.09 * r + 0.91 * o[i - 1] };
}


fn arrows(sc: &Ctx, b: &Bars, i: usize, a: &[f64], c: &[f64]) {
    let gap = sc.tick_size().abs() * 4.0;
    let (u, d) = if i == 0 { (false, false) } else { (a[i - 1] <= c[i - 1] && a[i] > c[i], a[i - 1] >= c[i - 1] && a[i] < c[i]) };
    sc.out(0)[i] = if u { b.l[i] - gap } else { f64::NAN };
    sc.out(1)[i] = if d { b.h[i] + gap } else { f64::NAN };
}
fn marks(sc: &mut Ctx) {
    styled(sc, 0, "Buy", Draw::MarkerUp, GREEN, 4);
    styled(sc, 1, "Sell", Draw::MarkerDown, RED, 4);
}
pub fn macd_system(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (f, s, g) = (q.n("Fast Length", 12), q.n("Slow Length", 26), q.n("Signal Length", 9));
    marks(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (x, y, m, sg) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2), sc.ex(0, 4));
    ta::ema(b.c, x, i, f);
    ta::ema(b.c, y, i, s);
    m[i] = x[i] - y[i];
    ta::ema(m, sg, i, g);
    arrows(sc, &b, i, m, sg);
}
pub fn stochastic_system(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (n, k, d) = (q.n("%K Length", 10), q.n("%K Smoothing", 3), q.n("%D Length", 3));
    marks(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (a, x, y) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2));
    a[i] = stoch(&b, i, n);
    ta::sma(a, x, i, k);
    ta::sma(x, y, i, d);
    arrows(sc, &b, i, x, y);
}
pub fn market_structure(sc: &mut Ctx) {
    marks(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let gap = sc.tick_size().abs() * 4.0;
    let (l, h) = if i < 2 { (false, false) } else { (b.l[i - 1] < b.l[i - 2] && b.l[i - 1] < b.l[i] && b.c[i] > b.h[i - 1], b.h[i - 1] > b.h[i - 2] && b.h[i - 1] > b.h[i] && b.c[i] < b.l[i - 1]) };
    sc.out(0)[i] = if l { b.l[i] - gap } else { f64::NAN };
    sc.out(1)[i] = if h { b.h[i] + gap } else { f64::NAN };
}
fn cci_run(sc: &Ctx, b: &Bars, i: usize, n: usize) -> (&'static [f64], f64) {
    let (p, x, run) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2));
    p[i] = px(b, 6, i);
    x[i] = cci(p, i, n);
    let old = if i > 0 { run[i - 1] } else { 0.0 };
    run[i] = if x[i] > 0.0 { old.max(0.0) + 1.0 } else if x[i] < 0.0 { old.min(0.0) - 1.0 } else { old };
    (x, run[i])
}
pub fn woodies_cci_trend(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (n, t, k) = (q.n("CCI Length", 14), q.n("Turbo CCI Length", 6), q.int("Bars For A Trend", 6, 1, 50) as f64);
    styled(sc, 0, "CCI", Draw::Histogram, GREEN, 3);
    styled(sc, 1, "Turbo CCI", Draw::Line, YELLOW, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (x, run) = cci_run(sc, &b, i, n);
    (sc.out(0)[i], sc.out(1)[i]) = (x[i], cci(sc.ex(0, 0), i, t));
    sc.color(0, i, if run >= k { GREEN } else if run <= -k { RED } else { GRAY });
}
pub fn woodies_zlr(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (n, near, k) = (q.n("CCI Length", 14), q.f("Zero Zone", 100.0), q.int("Bars For A Trend", 6, 1, 50) as f64);
    marks(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (x, run) = cci_run(sc, &b, i, n);
    let gap = sc.tick_size().abs() * 4.0;
    let turn = |s: f64| i > 1 && run * s >= k && (x[i - 1] * s).abs() < near && x[i - 1] * s < x[i - 2] * s && x[i] * s > x[i - 1] * s;
    sc.out(0)[i] = if turn(1.0) { b.l[i] - gap } else { f64::NAN };
    sc.out(1)[i] = if turn(-1.0) { b.h[i] + gap } else { f64::NAN };
}
pub fn trading_nines(sc: &mut Ctx) {
    let mut q = In::new(sc);
    let (back, full) = (q.n("Compare With Bars Back", 4), q.int("Setup Length", 9, 2, 50) as f64);
    styled(sc, 0, "Count", Draw::Histogram, GREEN, 3);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let o = sc.out(0);
    if i < back { o[i] = 0.0; return; }
    let (old, d) = (o[i - 1], b.c[i] - b.c[i - back]);
    o[i] = if d > 0.0 { if old > 0.0 && old < full { old + 1.0 } else { 1.0 } } else if d < 0.0 { if old < 0.0 && old > -full { old - 1.0 } else { -1.0 } } else { 0.0 };
    sc.color(0, i, if o[i].abs() == full { YELLOW } else if o[i] > 0.0 { GREEN } else { RED });
}
pub fn zigzag_volume(sc: &mut Ctx) {
    let r = In::new(sc).f("Reversal in Ticks", 20.0);
    styled(sc, 0, "Volume", Draw::Histogram, GREEN, 3);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (dir, ext) = (sc.ex(0, 0), sc.ex(0, 1));
    let (o, k) = (sc.out(0), r.abs() * sc.tick_size().abs());
    if i == 0 { (dir[0], ext[0], o[0]) = (1.0, b.h[0], b.v[0]); return; }
    let up = dir[i - 1] > 0.0;
    let turn = if up { b.l[i] <= ext[i - 1] - k } else { b.h[i] >= ext[i - 1] + k };
    dir[i] = if turn { -dir[i - 1] } else { dir[i - 1] };
    ext[i] = match (dir[i] > 0.0, turn) { (true, true) => b.h[i], (false, true) => b.l[i], (true, _) => ext[i - 1].max(b.h[i]), _ => ext[i - 1].min(b.l[i]) };
    o[i] = if turn { b.v[i] } else { o[i - 1] + b.v[i] };
    tint(sc, 0, dir[i] > 0.0);
}
