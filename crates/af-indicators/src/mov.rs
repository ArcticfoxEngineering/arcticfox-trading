use crate::base::*;

macro_rules! ma1 {
    ($f:ident, $label:literal, $len:expr, $calc:expr) => {
        pub fn $f(sc: &mut Ctx) {
            let s = src_in(sc, 0, 3);
            let n = len_in(sc, 1, "Length", $len);
            line(sc, 0, $label, ORANGE);
            if sc.set_defaults() { return; }
            let x = feed(sc, s);
            let i = sc.index();
            let f: fn(&[f64], &mut [f64], usize, usize) = $calc;
            f(x, sc.out(0), i, n);
        }
    };
}
ma1!(simple, "Avg", 10, ta::sma);
ma1!(exponential, "Avg", 10, ta::ema);
ma1!(weighted, "Avg", 10, ta::wma);
ma1!(smoothed, "SMMA", 5, ta::wilder);
ma1!(wilders, "MovAvg", 10, ta::wilder);
ma1!(linreg, "Avg", 10, |x, o, i, n| o[i] = ta::linreg(x, i, n));
ma1!(tsf, "TSF", 10, |x, o, i, n| o[i] = ta::linreg_at(x, i, n, 1.0));
ma1!(median, "Median", 7, |x, o, i, n| {
    if i + 1 < n { o[i] = f64::NAN; return; }
    let mut w = x[i + 1 - n..=i].to_vec();
    w.sort_by(|a, b| a.total_cmp(b));
    o[i] = if n % 2 == 1 { w[n / 2] } else { (w[n / 2 - 1] + w[n / 2]) / 2.0 };
});
ma1!(highest_close, "Highest", 10, |x, o, i, n| o[i] = ta::highest(x, i, n));

pub fn triangular(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 9);
    line(sc, 0, "MA", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    let m = (n + 2) / 2;
    ta::sma(x, sc.ex(0, 0), i, m);
    ta::sma(sc.ex(0, 0), sc.out(0), i, m);
}

pub fn hull(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Moving Average Length", 25);
    line(sc, 0, "Hull MA", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    ta::wma(x, sc.ex(0, 0), i, (n / 2).max(1));
    ta::wma(x, sc.ex(0, 1), i, n);
    sc.ex(0, 2)[i] = 2.0 * sc.ex(0, 0)[i] - sc.ex(0, 1)[i];
    ta::wma(sc.ex(0, 2), sc.out(0), i, ((n as f64).sqrt().round() as usize).max(1));
}

pub fn dema(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10);
    line(sc, 0, "DEMA", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    ta::ema(x, sc.ex(0, 0), i, n);
    ta::ema(sc.ex(0, 0), sc.ex(0, 1), i, n);
    sc.out(0)[i] = 2.0 * sc.ex(0, 0)[i] - sc.ex(0, 1)[i];
}

pub fn tema(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10);
    line(sc, 0, "TEMA", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    ta::ema(x, sc.ex(0, 0), i, n);
    ta::ema(sc.ex(0, 0), sc.ex(0, 1), i, n);
    ta::ema(sc.ex(0, 1), sc.ex(0, 2), i, n);
    sc.out(0)[i] = 3.0 * sc.ex(0, 0)[i] - 3.0 * sc.ex(0, 1)[i] + sc.ex(0, 2)[i];
}

pub fn zero_lag_ema(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Zero Lag EMA Length", 10);
    let s = src_in(sc, 1, 3);
    line(sc, 0, "Zero Lag EMA", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    let lag = (n - 1) / 2;
    let d = if i >= lag { 2.0 * x[i] - x[i - lag] } else { x[i] };
    sc.ex(0, 0)[i] = d;
    ta::ema(sc.ex(0, 0), sc.out(0), i, n);
}

pub fn t3(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 50);
    let b = sc.input_float(2, "Multiplier", 0.84, 0.0..=2.0);
    line(sc, 0, "T3", ORANGE);
    for k in 1..=5 { hidden(sc, k); }
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    ta::ema(x, sc.out(1), i, n);
    for k in 2..=5 { ta::ema(sc.out(k - 1), sc.out(k), i, n); }
    let (b2, b3) = (b * b, b * b * b);
    let (c1, c2, c3, c4) = (-b3, 3.0 * b2 + 3.0 * b3, -6.0 * b2 - 3.0 * b - 3.0 * b3, 1.0 + 3.0 * b + b3 + 3.0 * b2);
    ta::ema(sc.out(5), sc.ex(0, 0), i, n);
    let e6 = sc.ex(0, 0)[i];
    let (e3, e4, e5) = (sc.out(3)[i], sc.out(4)[i], sc.out(5)[i]);
    sc.out(0)[i] = c1 * e6 + c2 * e5 + c3 * e4 + c4 * e3;
}

pub fn adaptive(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10);
    let fast = sc.input_float(2, "Fast Smoothing Constant", 2.0, 1.0..=100.0);
    let slow = sc.input_float(3, "Slow Smoothing Constant", 30.0, 1.0..=500.0);
    line(sc, 0, "Avg", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    if i < n { sc.out(0)[i] = f64::NAN; return; }
    let change = (x[i] - x[i - n]).abs();
    let vol: f64 = (i + 1 - n..=i).map(|j| (x[j] - x[j - 1]).abs()).sum();
    let er = if vol == 0.0 { 0.0 } else { change / vol };
    let (f, sl) = (2.0 / (fast + 1.0), 2.0 / (slow + 1.0));
    let c = (er * (f - sl) + sl).powi(2);
    let o = sc.out(0);
    let p = if i > 0 && !o[i - 1].is_nan() { o[i - 1] } else { x[i - 1] };
    o[i] = p + c * (x[i] - p);
}

pub fn vwma(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 5);
    line(sc, 0, "VWMA", ORANGE);
    if sc.set_defaults() { return; }
    let (x, b, i) = (feed(sc, s), sc.bars(), sc.index());
    if i + 1 < n { nan(sc, 0); return; }
    let (mut pv, mut v) = (0.0, 0.0);
    for j in i + 1 - n..=i { pv += x[j] * b.v[j]; v += b.v[j]; }
    sc.out(0)[i] = if v == 0.0 { f64::NAN } else { pv / v };
}

pub fn cumulative(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    line(sc, 0, "Avg", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    let t = if i == 0 { 0.0 } else { sc.ex(0, 0)[i - 1] } + x[i];
    sc.ex(0, 0)[i] = t;
    sc.out(0)[i] = t / (i + 1) as f64;
}

pub fn envelope(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10);
    let pct = sc.input_float(2, "Percentage (.01 = 1%)", 0.005, 0.0..=1.0);
    let t = ma_in(sc, 3, 2);
    line(sc, 0, "TopBand", BLUE);
    line(sc, 1, "BottomBand", BLUE);
    line(sc, 2, "Average", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    ta::movavg(t, x, sc.out(2), i, n);
    let a = sc.out(2)[i];
    sc.out(0)[i] = a * (1.0 + pct);
    sc.out(1)[i] = a * (1.0 - pct);
}

pub fn crossover(sc: &mut Ctx) {
    let t1 = sc.input_int(0, "Moving Average Type 1", 2, 0..=6);
    let n1 = len_in(sc, 1, "Length 1", 10);
    let t2 = sc.input_int(2, "Moving Average Type 2", 2, 0..=6);
    let n2 = len_in(sc, 3, "Length 2", 20);
    let s = src_in(sc, 4, 3);
    line(sc, 0, "Avg1", ORANGE);
    line(sc, 1, "Avg2", BLUE);
    sc.subgraph(2, "Cross From Bottom", Draw::MarkerUp, GREEN, 3);
    sc.subgraph(3, "Cross From Top", Draw::MarkerDown, RED, 3);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    ta::movavg(t1, x, sc.out(0), i, n1);
    ta::movavg(t2, x, sc.out(1), i, n2);
    nan(sc, 2);
    nan(sc, 3);
    if i > 0 {
        let (a, b, pa, pb) = (sc.out(0)[i], sc.out(1)[i], sc.out(0)[i - 1], sc.out(1)[i - 1]);
        if pa <= pb && a > b { sc.out(2)[i] = sc.bars().l[i]; }
        if pa >= pb && a < b { sc.out(3)[i] = sc.bars().h[i]; }
    }
}

pub fn difference(sc: &mut Ctx) {
    let s = src_in(sc, 0, 5);
    let n1 = len_in(sc, 1, "Moving Average 1 Length", 30);
    let n2 = len_in(sc, 2, "Moving Average 2 Length", 10);
    let t = ma_in(sc, 3, 2);
    bars_sg(sc, 0, "MovAvg Diff", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    ta::movavg(t, x, sc.ex(0, 0), i, n1);
    ta::movavg(t, x, sc.ex(0, 1), i, n2);
    sc.out(0)[i] = sc.ex(0, 1)[i] - sc.ex(0, 0)[i];
}
