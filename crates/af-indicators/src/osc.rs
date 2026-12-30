use crate::base::*;

pub(crate) fn rsi_calc(x: &[f64], out: &mut [f64], g: &mut [f64], l: &mut [f64], i: usize, n: usize) {
    if i < n { out[i] = f64::NAN; return; }
    let (ag, al) = if i == n {
        let (mut a, mut b) = (0.0, 0.0);
        for j in 1..=n { let d = x[j] - x[j - 1]; if d > 0.0 { a += d } else { b -= d } }
        (a / n as f64, b / n as f64)
    } else {
        let d = x[i] - x[i - 1];
        ((g[i - 1] * (n as f64 - 1.0) + d.max(0.0)) / n as f64, (l[i - 1] * (n as f64 - 1.0) + (-d).max(0.0)) / n as f64)
    };
    g[i] = ag;
    l[i] = al;
    out[i] = if al == 0.0 { 100.0 } else { 100.0 - 100.0 / (1.0 + ag / al) };
}

pub fn rsi(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "RSI Length", 10);
    let m = len_in(sc, 2, "RSI Mov Avg Length", 3);
    let l1 = sc.input_float(3, "Line1 Value", 70.0, 0.0..=100.0);
    let l2 = sc.input_float(4, "Line2 Value", 30.0, 0.0..=100.0);
    let t = ma_in(sc, 5, 2);
    line(sc, 0, "RSI", GREEN);
    line(sc, 1, "Line1", GRAY);
    line(sc, 2, "Line2", GRAY);
    line(sc, 3, "RSI Avg", ORANGE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    rsi_calc(x, sc.out(0), sc.ex(0, 0), sc.ex(0, 1), i, n);
    level(sc, 1, l1);
    level(sc, 2, l2);
    ta::movavg(t, sc.out(0), sc.out(3), i, m);
}

pub fn stoch_rsi(sc: &mut Ctx) {
    let n = len_in(sc, 0, "RSI Length", 14);
    let k = len_in(sc, 1, "RSI Highest Lowest Length", 14);
    line(sc, 0, "Stochastic RSI", GREEN);
    hidden(sc, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    rsi_calc(x, sc.out(1), sc.ex(0, 0), sc.ex(0, 1), i, n);
    let r = sc.out(1);
    let (hi, lo) = (ta::highest(r, i, k), ta::lowest(r, i, k));
    sc.out(0)[i] = if hi.is_nan() || hi == lo { f64::NAN } else { 100.0 * (r[i] - lo) / (hi - lo) };
}

fn fast_k(b: &Bars, i: usize, n: usize) -> f64 {
    if i + 1 < n { return f64::NAN; }
    let (hi, lo) = (ta::highest(b.h, i, n), ta::lowest(b.l, i, n));
    if hi == lo { 50.0 } else { 100.0 * (b.c[i] - lo) / (hi - lo) }
}

pub fn stoch_fast(sc: &mut Ctx) {
    let k = len_in(sc, 0, "%K Length", 10);
    let d = len_in(sc, 1, "%D Length", 3);
    let l1 = sc.input_float(2, "Line1 Value", 70.0, 0.0..=100.0);
    let l2 = sc.input_float(3, "Line2 Value", 30.0, 0.0..=100.0);
    let t = ma_in(sc, 4, 2);
    line(sc, 0, "%K", GREEN);
    line(sc, 1, "%D", ORANGE);
    line(sc, 2, "Line1", GRAY);
    line(sc, 3, "Line2", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = fast_k(&b, i, k);
    ta::movavg(t, sc.out(0), sc.out(1), i, d);
    level(sc, 2, l1);
    level(sc, 3, l2);
}

pub fn stoch_slow(sc: &mut Ctx) {
    let k = len_in(sc, 0, "Fast %K Length", 10);
    let d1 = len_in(sc, 1, "Fast %D Length (Slow %K)", 3);
    let d2 = len_in(sc, 2, "Slow %D Length", 3);
    let l1 = sc.input_float(3, "Line1 Value", 70.0, 0.0..=100.0);
    let l2 = sc.input_float(4, "Line2 Value", 30.0, 0.0..=100.0);
    let t = ma_in(sc, 5, 2);
    line(sc, 0, "Slow %K", GREEN);
    line(sc, 1, "Slow %D", ORANGE);
    line(sc, 2, "Line1", GRAY);
    line(sc, 3, "Line2", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = fast_k(&b, i, k);
    ta::movavg(t, sc.ex(0, 0), sc.out(0), i, d1);
    ta::movavg(t, sc.out(0), sc.out(1), i, d2);
    level(sc, 2, l1);
    level(sc, 3, l2);
}

pub fn cci(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10);
    line(sc, 0, "CCI", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    if i + 1 < 2 * n { nan(sc, 0); return; }
    ta::sma(x, sc.ex(0, 0), i, n);
    let m = sc.ex(0, 0)[i];
    let dev = (i + 1 - n..=i).map(|j| (m - x[j]).abs()).sum::<f64>() / n as f64;
    sc.out(0)[i] = if dev == 0.0 { 0.0 } else { (x[i] - m) / (dev * 0.015) };
}

pub fn williams_r(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 10);
    let inv = sc.input_bool(1, "Invert Output", true);
    line(sc, 0, "%R", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i + 1 < n { nan(sc, 0); return; }
    let (hi, lo) = (ta::highest(b.h, i, n), ta::lowest(b.l, i, n));
    let r = if hi == lo { 0.0 } else { 100.0 * (hi - b.c[i]) / (hi - lo) };
    sc.out(0)[i] = if inv { -r } else { r };
}

pub fn momentum(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10);
    let q = sc.input_int(2, "Momentum Type (0 Difference, 1 Quotient)", 0, 0..=1);
    line(sc, 0, "Momentum", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    sc.out(0)[i] = if i < n { f64::NAN } else if q == 0 { x[i] - x[i - n] } else { 100.0 * x[i] / x[i - n] };
}

pub fn roc_pct(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10);
    let f = sc.input_float(2, "Multiplication Factor", 100.0, 0.0..=1e6);
    line(sc, 0, "ROC", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    sc.out(0)[i] = if i < n || x[i - n] == 0.0 { f64::NAN } else { f * (x[i] - x[i - n]) / x[i - n] };
}

pub fn roc_points(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10);
    line(sc, 0, "ROC", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    sc.out(0)[i] = if i < n { f64::NAN } else { x[i] - x[i - n] };
}

pub fn trix(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 3);
    bars_sg(sc, 0, "TRIX", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    ta::ema(x, sc.ex(0, 0), i, n);
    ta::ema(sc.ex(0, 0), sc.ex(0, 1), i, n);
    ta::ema(sc.ex(0, 1), sc.ex(0, 2), i, n);
    let e = sc.ex(0, 2);
    sc.out(0)[i] = if i == 0 || e[i - 1] == 0.0 { f64::NAN } else { 100.0 * (e[i] - e[i - 1]) / e[i - 1] };
}

pub fn cmo(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "CMO Length", 14);
    line(sc, 0, "CMO", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    if i < n { nan(sc, 0); return; }
    let (mut u, mut d) = (0.0, 0.0);
    for j in i + 1 - n..=i { let c = x[j] - x[j - 1]; if c > 0.0 { u += c } else { d -= c } }
    sc.out(0)[i] = if u + d == 0.0 { 0.0 } else { 100.0 * (u - d) / (u + d) };
}

pub fn aroon(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 5);
    line(sc, 0, "Aroon Up", GREEN);
    line(sc, 1, "Aroon Down", RED);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i < n { nan(sc, 0); nan(sc, 1); return; }
    let w = n + 1;
    sc.out(0)[i] = 100.0 * (n - ta::bars_since_highest(b.h, i, w)) as f64 / n as f64;
    sc.out(1)[i] = 100.0 * (n - ta::bars_since_lowest(b.l, i, w)) as f64 / n as f64;
}

pub fn aroon_osc(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 5);
    line(sc, 0, "Aroon Oscillator", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i < n { nan(sc, 0); return; }
    let w = n + 1;
    sc.out(0)[i] = 100.0 * (ta::bars_since_lowest(b.l, i, w) as f64 - ta::bars_since_highest(b.h, i, w) as f64) / n as f64;
}

pub fn awesome(sc: &mut Ctx) {
    let n1 = len_in(sc, 0, "Moving Average 1 Length", 34);
    let n2 = len_in(sc, 1, "Moving Average 2 Length", 5);
    let t = ma_in(sc, 2, 2);
    bars_sg(sc, 0, "AO", GREEN);
    line(sc, 1, "Zero Line", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 3)[i] = (b.h[i] + b.l[i]) / 2.0;
    ta::movavg(t, sc.ex(0, 3), sc.ex(0, 0), i, n1);
    ta::movavg(t, sc.ex(0, 3), sc.ex(0, 1), i, n2);
    sc.out(0)[i] = sc.ex(0, 1)[i] - sc.ex(0, 0)[i];
    level(sc, 1, 0.0);
}

pub fn ac_dc(sc: &mut Ctx) {
    let n1 = len_in(sc, 0, "Moving Average 1 Length", 34);
    let n2 = len_in(sc, 1, "Moving Average 2 Length", 5);
    let n3 = len_in(sc, 2, "Moving Average 3 Length", 5);
    bars_sg(sc, 0, "AC/DC", GREEN);
    hidden(sc, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 3)[i] = (b.h[i] + b.l[i]) / 2.0;
    ta::sma(sc.ex(0, 3), sc.ex(0, 0), i, n1);
    ta::sma(sc.ex(0, 3), sc.ex(0, 1), i, n2);
    sc.ex(0, 2)[i] = sc.ex(0, 1)[i] - sc.ex(0, 0)[i];
    ta::sma(sc.ex(0, 2), sc.out(1), i, n3);
    sc.out(0)[i] = sc.ex(0, 2)[i] - sc.out(1)[i];
}

pub fn ultimate(sc: &mut Ctx) {
    let (a, b2, c2) = (len_in(sc, 0, "Length 1", 7), len_in(sc, 1, "Length 2", 14), len_in(sc, 2, "Length 3", 28));
    line(sc, 0, "UO", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i == 0 { nan(sc, 0); sc.ex(0, 0)[0] = 0.0; sc.ex(0, 1)[0] = 0.0; return; }
    let lo = b.l[i].min(b.c[i - 1]);
    let hi = b.h[i].max(b.c[i - 1]);
    sc.ex(0, 0)[i] = b.c[i] - lo;
    sc.ex(0, 1)[i] = hi - lo;
    let avg = |n: usize| -> f64 {
        let (bp, tr) = (ta::sum(sc.ex(0, 0), i, n), ta::sum(sc.ex(0, 1), i, n));
        if tr == 0.0 { 0.0 } else { bp / tr }
    };
    sc.out(0)[i] = if i < c2 { f64::NAN } else { 100.0 * (4.0 * avg(a) + 2.0 * avg(b2) + avg(c2)) / 7.0 };
}

pub fn ppo(sc: &mut Ctx) {
    let long = len_in(sc, 0, "Long Mov Avg Length", 30);
    let short = len_in(sc, 1, "Short Mov Avg Length", 10);
    let t = ma_in(sc, 2, 0);
    let s = src_in(sc, 3, 3);
    line(sc, 0, "PPO", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    ta::movavg(t, x, sc.ex(0, 0), i, long);
    ta::movavg(t, x, sc.ex(0, 1), i, short);
    let l = sc.ex(0, 0)[i];
    sc.out(0)[i] = if l == 0.0 { f64::NAN } else { 100.0 * (sc.ex(0, 1)[i] - l) / l };
}

pub fn coppock(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Moving Average Length", 10);
    line(sc, 0, "CC", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    let roc = |k: usize| if i < k || x[i - k] == 0.0 { f64::NAN } else { 100.0 * (x[i] - x[i - k]) / x[i - k] };
    sc.ex(0, 0)[i] = roc(14) + roc(11);
    ta::wma(sc.ex(0, 0), sc.out(0), i, n);
}

pub fn detrended(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Mov Avg Length", 7);
    line(sc, 0, "Oscillator", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    let k = n / 2 + 1;
    ta::sma(x, sc.ex(0, 0), i, n);
    sc.out(0)[i] = if i < n + k || sc.ex(0, 0)[i - k].is_nan() { f64::NAN } else { x[i] - sc.ex(0, 0)[i - k] };
}

pub fn demarker(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 14);
    line(sc, 0, "Demarker", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i == 0 { sc.ex(0, 0)[0] = 0.0; sc.ex(0, 1)[0] = 0.0; nan(sc, 0); return; }
    sc.ex(0, 0)[i] = (b.h[i] - b.h[i - 1]).max(0.0);
    sc.ex(0, 1)[i] = (b.l[i - 1] - b.l[i]).max(0.0);
    if i < n { nan(sc, 0); return; }
    let (u, d) = (ta::sum(sc.ex(0, 0), i, n), ta::sum(sc.ex(0, 1), i, n));
    sc.out(0)[i] = if u + d == 0.0 { 0.5 } else { u / (u + d) };
}

pub fn rmi(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "RMI Length", 5);
    let mo = len_in(sc, 2, "Momentum", 1);
    line(sc, 0, "RMI", GREEN);
    hidden(sc, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    if i < mo { sc.ex(0, 0)[i] = 0.0; sc.ex(0, 1)[i] = 0.0; nan(sc, 0); return; }
    let d = x[i] - x[i - mo];
    sc.ex(0, 0)[i] = d.max(0.0);
    sc.ex(0, 1)[i] = (-d).max(0.0);
    ta::wilder(sc.ex(0, 0), sc.ex(0, 2), i, n);
    let (u, dn) = (sc.ex(0, 2)[i], { ta::wilder(sc.ex(0, 1), sc.out(1), i, n); sc.out(1)[i] });
    sc.out(0)[i] = if u.is_nan() { f64::NAN } else if dn == 0.0 { 100.0 } else { 100.0 - 100.0 / (1.0 + u / dn) };
}

pub fn elder_ray(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Moving Average Length", 10);
    bars_sg(sc, 0, "Bull Power", GREEN);
    bars_sg(sc, 1, "Bear Power", RED);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, b, i) = (feed(sc, 3), sc.bars(), sc.index());
    ta::ema(x, sc.ex(0, 0), i, n);
    sc.out(0)[i] = b.h[i] - sc.ex(0, 0)[i];
    sc.out(1)[i] = b.l[i] - sc.ex(0, 0)[i];
}

pub fn balance_of_power(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Moving Average Length", 10);
    line(sc, 0, "BOP", GREEN);
    line(sc, 1, "BOP Average", ORANGE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let r = b.h[i] - b.l[i];
    sc.out(0)[i] = if r == 0.0 { 0.0 } else { (b.c[i] - b.o[i]) / r };
    ta::sma(sc.out(0), sc.out(1), i, n);
}

pub fn fisher(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Period", 10);
    line(sc, 0, "Zero", GRAY);
    line(sc, 1, "FisherTransform", GREEN);
    line(sc, 2, "FisherTransformOffset", ORANGE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 3)[i] = (b.h[i] + b.l[i]) / 2.0;
    level(sc, 0, 0.0);
    let x = sc.ex(0, 3);
    let (hi, lo) = (ta::highest(x, i, n), ta::lowest(x, i, n));
    if hi.is_nan() { nan(sc, 1); nan(sc, 2); return; }
    let r = if hi == lo { 0.0 } else { (x[i] - lo) / (hi - lo) - 0.5 };
    let prev = if i > 0 { sc.ex(0, 0)[i - 1] } else { 0.0 };
    let v = (0.66 * r + 0.67 * prev).clamp(-0.999, 0.999);
    sc.ex(0, 0)[i] = v;
    let pf = if i > 0 && !sc.out(1)[i - 1].is_nan() { sc.out(1)[i - 1] } else { 0.0 };
    let f = 0.5 * ((1.0 + v) / (1.0 - v)).ln() + 0.5 * pf;
    sc.out(1)[i] = f;
    sc.out(2)[i] = if i > 0 && !sc.out(1)[i - 1].is_nan() { sc.out(1)[i - 1] } else { f64::NAN };
}

pub fn zscore(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let nm = len_in(sc, 1, "Mean Length", 10);
    let nd = len_in(sc, 2, "Standard Deviation Length", 10);
    line(sc, 0, "Z-Score", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    ta::sma(x, sc.ex(0, 0), i, nm);
    let (m, sd) = (sc.ex(0, 0)[i], ta::stddev(x, i, nd));
    sc.out(0)[i] = if m.is_nan() || sd.is_nan() || sd == 0.0 { f64::NAN } else { (x[i] - m) / sd };
}

pub fn choppiness(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Summation Period", 14);
    line(sc, 0, "Choppiness Index", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = ta::true_range(b.h, b.l, b.c, i);
    if i + 1 < n { nan(sc, 0); return; }
    let (hi, lo) = (ta::highest(b.h, i, n), ta::lowest(b.l, i, n));
    sc.out(0)[i] = if hi == lo || n < 2 { f64::NAN } else { 100.0 * (ta::sum(sc.ex(0, 0), i, n) / (hi - lo)).log10() / (n as f64).log10() };
}

pub fn qstick(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 4);
    line(sc, 0, "QS", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = b.c[i] - b.o[i];
    ta::sma(sc.ex(0, 0), sc.out(0), i, n);
}

pub fn tsi(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let long = len_in(sc, 1, "Long Exp MovAvg Length", 15);
    let short = len_in(sc, 2, "Short Exp MovAvg Length", 5);
    line(sc, 0, "TSI", GREEN);
    for k in 1..=4 { hidden(sc, k); }
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    let d = if i == 0 { 0.0 } else { x[i] - x[i - 1] };
    sc.ex(0, 0)[i] = d;
    sc.ex(0, 1)[i] = d.abs();
    ta::ema(sc.ex(0, 0), sc.out(1), i, long);
    ta::ema(sc.out(1), sc.out(2), i, short);
    ta::ema(sc.ex(0, 1), sc.out(3), i, long);
    ta::ema(sc.out(3), sc.out(4), i, short);
    sc.out(0)[i] = if sc.out(4)[i] == 0.0 { 0.0 } else { 100.0 * sc.out(2)[i] / sc.out(4)[i] };
}

pub fn rvi(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Smoothed RVI Length", 10);
    line(sc, 0, "RVI", GREEN);
    line(sc, 1, "Signal Line", ORANGE);
    hidden(sc, 2);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let sw = |a: &[f64], j: usize| (a[j] + 2.0 * a[j - 1] + 2.0 * a[j - 2] + a[j - 3]) / 6.0;
    sc.ex(0, 0)[i] = b.c[i] - b.o[i];
    sc.ex(0, 1)[i] = b.h[i] - b.l[i];
    if i < 3 { nan(sc, 0); nan(sc, 1); return; }
    sc.ex(0, 2)[i] = sw(sc.ex(0, 0), i);
    sc.out(2)[i] = sw(sc.ex(0, 1), i);
    if i < 3 + n { nan(sc, 0); nan(sc, 1); return; }
    let (num, den) = (ta::sum(sc.ex(0, 2), i, n), ta::sum(sc.out(2), i, n));
    sc.out(0)[i] = if den == 0.0 { 0.0 } else { num / den };
    sc.out(1)[i] = if i >= 3 + n + 3 { sw(sc.out(0), i) } else { f64::NAN };
}
