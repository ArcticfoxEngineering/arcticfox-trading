use crate::base::*;

pub fn bollinger(sc: &mut Ctx) {
    let s = src_in(sc, 0, 6);
    let n = len_in(sc, 1, "Length", 10);
    let k = sc.input_float(2, "Standard Deviations", 2.0, 0.0..=20.0);
    let t = ma_in(sc, 3, 2);
    line(sc, 0, "Top Band", BLUE);
    line(sc, 1, "Middle Band", ORANGE);
    line(sc, 2, "Bottom Band", BLUE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    ta::movavg(t, x, sc.out(1), i, n);
    let sd = ta::stddev(x, i, n);
    let m = sc.out(1)[i];
    sc.out(0)[i] = m + k * sd;
    sc.out(2)[i] = m - k * sd;
}

pub fn percent_b(sc: &mut Ctx) {
    let s = src_in(sc, 0, 6);
    let t = ma_in(sc, 1, 2);
    let n = len_in(sc, 2, "Length", 10);
    let k = sc.input_float(3, "Standard Deviations", 2.0, 0.0..=20.0);
    line(sc, 0, "%B", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    ta::movavg(t, x, sc.ex(0, 0), i, n);
    let (m, sd) = (sc.ex(0, 0)[i], ta::stddev(x, i, n));
    let w = 2.0 * k * sd;
    sc.out(0)[i] = if w.is_nan() || w == 0.0 { f64::NAN } else { (x[i] - (m - k * sd)) / w };
}

pub fn bandwidth(sc: &mut Ctx) {
    let s = src_in(sc, 0, 6);
    let t = ma_in(sc, 1, 2);
    let n = len_in(sc, 2, "Length", 5);
    let k = sc.input_float(3, "Standard Deviations", 2.0, 0.0..=20.0);
    line(sc, 0, "Bandwidth", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    ta::movavg(t, x, sc.ex(0, 0), i, n);
    let (m, sd) = (sc.ex(0, 0)[i], ta::stddev(x, i, n));
    sc.out(0)[i] = if m == 0.0 || sd.is_nan() { f64::NAN } else { 2.0 * k * sd / m };
}

pub fn keltner(sc: &mut Ctx) {
    let s = src_in(sc, 0, 7);
    let n = len_in(sc, 1, "Keltner Mov Avg Length", 10);
    let na = len_in(sc, 2, "True Range Avg Length", 10);
    let top = sc.input_float(3, "Top Band Multiplier", 1.6, 0.0..=50.0);
    let bot = sc.input_float(4, "Bottom Band Multiplier", 1.6, 0.0..=50.0);
    let t = ma_in(sc, 5, 2);
    line(sc, 0, "Keltner Average", ORANGE);
    line(sc, 1, "Top", BLUE);
    line(sc, 2, "Bottom", BLUE);
    if sc.set_defaults() { return; }
    let (x, b, i) = (feed(sc, s), sc.bars(), sc.index());
    ta::movavg(t, x, sc.out(0), i, n);
    sc.ex(0, 0)[i] = ta::true_range(b.h, b.l, b.c, i);
    ta::sma(sc.ex(0, 0), sc.ex(0, 1), i, na);
    let (m, a) = (sc.out(0)[i], sc.ex(0, 1)[i]);
    sc.out(1)[i] = m + top * a;
    sc.out(2)[i] = m - bot * a;
}

pub fn starc(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Starc Mov Avg Length", 6);
    let na = len_in(sc, 2, "True Range Avg Length", 15);
    let top = sc.input_float(3, "Top Band Multiplier", 2.0, 0.0..=50.0);
    let bot = sc.input_float(4, "Bottom Band Multiplier", 2.0, 0.0..=50.0);
    line(sc, 0, "Starc Average", ORANGE);
    line(sc, 1, "Top", BLUE);
    line(sc, 2, "Bottom", BLUE);
    if sc.set_defaults() { return; }
    let (x, b, i) = (feed(sc, s), sc.bars(), sc.index());
    ta::sma(x, sc.out(0), i, n);
    sc.ex(0, 0)[i] = ta::true_range(b.h, b.l, b.c, i);
    ta::sma(sc.ex(0, 0), sc.ex(0, 1), i, na);
    let (m, a) = (sc.out(0)[i], sc.ex(0, 1)[i]);
    sc.out(1)[i] = m + top * a;
    sc.out(2)[i] = m - bot * a;
}

pub fn donchian(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 5);
    let close = sc.input_bool(1, "Use Close instead of High and Low", false);
    line(sc, 0, "Highest High", BLUE);
    line(sc, 1, "Lowest Low", BLUE);
    line(sc, 2, "Mid Line", ORANGE);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (h, l) = if close { (b.c, b.c) } else { (b.h, b.l) };
    let (hi, lo) = (ta::highest(h, i, n), ta::lowest(l, i, n));
    sc.out(0)[i] = hi;
    sc.out(1)[i] = lo;
    sc.out(2)[i] = (hi + lo) / 2.0;
}

pub fn highest_lowest(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 30);
    sc.subgraph(0, "Highest High", Draw::Line, GREEN, 1);
    sc.subgraph(1, "Lowest Low", Draw::Line, RED, 1);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = ta::highest(b.h, i, n);
    sc.out(1)[i] = ta::lowest(b.l, i, n);
}

pub fn std_dev_bands(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 10);
    let k = sc.input_float(1, "Multiplication", 2.0, 0.0..=20.0);
    line(sc, 0, "Top", BLUE);
    line(sc, 1, "Bottom", BLUE);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    ta::sma(b.h, sc.ex(0, 0), i, n);
    ta::sma(b.l, sc.ex(0, 1), i, n);
    sc.out(0)[i] = sc.ex(0, 0)[i] + k * ta::stddev(b.h, i, n);
    sc.out(1)[i] = sc.ex(0, 1)[i] - k * ta::stddev(b.l, i, n);
}

pub fn std_error_bands(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 14);
    let k = sc.input_float(2, "Standard Deviations", 2.0, 0.0..=20.0);
    line(sc, 0, "Top Band", BLUE);
    line(sc, 1, "Middle Band", ORANGE);
    line(sc, 2, "Bottom Band", BLUE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    let m = ta::linreg(x, i, n);
    sc.out(1)[i] = m;
    if m.is_nan() { nan(sc, 0); nan(sc, 2); return; }
    let sse: f64 = (0..n).map(|j| {
        let idx = i + 1 - n + j;
        let fit = m - ta::slope(x, i, n) * (n - 1 - j) as f64;
        (x[idx] - fit).powi(2)
    }).sum();
    let se = (sse / (n.max(3) - 2) as f64).sqrt();
    sc.out(0)[i] = m + k * se;
    sc.out(2)[i] = m - k * se;
}

pub fn standard_deviation(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 14);
    line(sc, 0, "Deviation", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    sc.out(0)[i] = ta::stddev(x, i, n);
}

pub fn std_error(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 30);
    line(sc, 0, "Std Err", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    if i + 1 < n || n < 3 { nan(sc, 0); return; }
    let (m, sl) = (ta::linreg(x, i, n), ta::slope(x, i, n));
    let sse: f64 = (0..n).map(|j| (x[i + 1 - n + j] - (m - sl * (n - 1 - j) as f64)).powi(2)).sum();
    sc.out(0)[i] = (sse / (n - 2) as f64).sqrt();
}

pub fn r_squared(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 14);
    let s = src_in(sc, 1, 3);
    line(sc, 0, "R Squared", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    if i + 1 < n || n < 2 { nan(sc, 0); return; }
    let nf = n as f64;
    let (mut sx, mut sy, mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for k in 0..n { let (a, y) = (k as f64, x[i + 1 - n + k]); sx += a; sy += y; sxy += a * y; sxx += a * a; syy += y * y; }
    let num = nf * sxy - sx * sy;
    let den = (nf * sxx - sx * sx) * (nf * syy - sy * sy);
    sc.out(0)[i] = if den <= 0.0 { 0.0 } else { num * num / den };
}

pub fn lrs(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10);
    line(sc, 0, "LRS", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    sc.out(0)[i] = ta::slope(x, i, n);
}

pub fn true_range(sc: &mut Ctx) {
    line(sc, 0, "TR", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = ta::true_range(b.h, b.l, b.c, i);
}

pub fn atr(sc: &mut Ctx) {
    let t = ma_in(sc, 0, 2);
    let n = len_in(sc, 1, "Moving Average Length", 14);
    line(sc, 0, "ATR", ORANGE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = ta::true_range(b.h, b.l, b.c, i);
    ta::movavg(t, sc.ex(0, 0), sc.out(0), i, n);
}

pub fn natr(sc: &mut Ctx) {
    let t = ma_in(sc, 0, 2);
    let n = len_in(sc, 1, "Moving Average Length", 14);
    hidden(sc, 0);
    line(sc, 1, "NATR", ORANGE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = ta::true_range(b.h, b.l, b.c, i);
    ta::movavg(t, sc.ex(0, 0), sc.out(0), i, n);
    sc.out(1)[i] = if b.c[i] == 0.0 { f64::NAN } else { 100.0 * sc.out(0)[i] / b.c[i] };
}

pub fn chaikin_volatility(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 10);
    let r = len_in(sc, 1, "Rate of Change Length", 10);
    line(sc, 0, "Volatility", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = b.h[i] - b.l[i];
    ta::ema(sc.ex(0, 0), sc.ex(0, 1), i, n);
    let e = sc.ex(0, 1);
    sc.out(0)[i] = if i < r || e[i - r] == 0.0 { f64::NAN } else { 100.0 * (e[i] - e[i - r]) / e[i - r] };
}

pub fn hist_volatility(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let n = len_in(sc, 1, "Length", 10);
    let per_year = sc.input_float(2, "Number of Bars Per Year", 262.0, 1.0..=1e7);
    line(sc, 0, "Volatility", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    sc.ex(0, 0)[i] = if i == 0 || x[i - 1] <= 0.0 || x[i] <= 0.0 { 0.0 } else { (x[i] / x[i - 1]).ln() };
    if i < n { nan(sc, 0); return; }
    let sd = ta::stddev(sc.ex(0, 0), i, n);
    sc.out(0)[i] = 100.0 * sd * per_year.sqrt();
}

pub fn parabolic_sar(sc: &mut Ctx) {
    let start = sc.input_float(0, "Start Acceleration Factor", 0.02, 0.0001..=1.0);
    let inc = sc.input_float(1, "Acceleration Increment", 0.02, 0.0001..=1.0);
    let max = sc.input_float(2, "Max Acceleration Factor", 0.2, 0.0001..=1.0);
    sc.subgraph(0, "Parabolic", Draw::Points, ORANGE, 2);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i == 0 { sc.ex(0, 0)[0] = 0.0; nan(sc, 0); return; }
    if i == 1 {
        let up = b.c[1] >= b.c[0];
        sc.ex(0, 0)[1] = if up { 1.0 } else { -1.0 };
        sc.ex(0, 1)[1] = if up { b.h[1].max(b.h[0]) } else { b.l[1].min(b.l[0]) };
        sc.ex(0, 2)[1] = start;
        sc.out(0)[1] = if up { b.l[1].min(b.l[0]) } else { b.h[1].max(b.h[0]) };
        return;
    }
    let (tr, ep, af, psar) = (sc.ex(0, 0)[i - 1], sc.ex(0, 1)[i - 1], sc.ex(0, 2)[i - 1], sc.out(0)[i - 1]);
    let mut next = psar + af * (ep - psar);
    let (mut ntr, mut nep, mut naf) = (tr, ep, af);
    if tr > 0.0 {
        next = next.min(b.l[i - 1]).min(b.l[i - 2]);
        if b.l[i] < next { ntr = -1.0; next = ep; nep = b.l[i]; naf = start; }
        else if b.h[i] > ep { nep = b.h[i]; naf = (af + inc).min(max); }
    } else {
        next = next.max(b.h[i - 1]).max(b.h[i - 2]);
        if b.h[i] > next { ntr = 1.0; next = ep; nep = b.h[i]; naf = start; }
        else if b.l[i] < ep { nep = b.l[i]; naf = (af + inc).min(max); }
    }
    sc.ex(0, 0)[i] = ntr;
    sc.ex(0, 1)[i] = nep;
    sc.ex(0, 2)[i] = naf;
    sc.out(0)[i] = next;
}

pub fn supertrend(sc: &mut Ctx) {
    let mult = sc.input_float(0, "ATR Multiplier", 2.0, 0.1..=50.0);
    let n = len_in(sc, 1, "ATR Period", 3);
    line(sc, 0, "SuperTrend", ORANGE);
    hidden(sc, 1);
    hidden(sc, 2);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = ta::true_range(b.h, b.l, b.c, i);
    ta::sma(sc.ex(0, 0), sc.ex(0, 1), i, n);
    let a = sc.ex(0, 1)[i];
    if a.is_nan() { nan(sc, 0); return; }
    let hl = (b.h[i] + b.l[i]) / 2.0;
    let (mut up, mut dn) = (hl + mult * a, hl - mult * a);
    let (pu, pl) = (sc.out(1)[i.saturating_sub(1)], sc.out(2)[i.saturating_sub(1)]);
    if i > 0 && !pu.is_nan() {
        if !(up < pu || b.c[i - 1] > pu) { up = pu; }
        if !(dn > pl || b.c[i - 1] < pl) { dn = pl; }
    }
    sc.out(1)[i] = up;
    sc.out(2)[i] = dn;
    let was_up = i > 0 && sc.ex(0, 2)[i - 1] > 0.0;
    let up_trend = if i == 0 || pu.is_nan() { b.c[i] >= hl } else if was_up { b.c[i] >= dn } else { b.c[i] > up };
    sc.ex(0, 2)[i] = if up_trend { 1.0 } else { -1.0 };
    sc.out(0)[i] = if up_trend { dn } else { up };
}

pub fn gann_hilo(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 3);
    let t = ma_in(sc, 1, 2);
    line(sc, 0, "Gann HiLo Activator", ORANGE);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    ta::movavg(t, b.h, sc.ex(0, 0), i, n);
    ta::movavg(t, b.l, sc.ex(0, 1), i, n);
    if sc.ex(0, 1)[i].is_nan() { nan(sc, 0); return; }
    let prev_hi = if i > 0 { sc.ex(0, 0)[i - 1] } else { f64::NAN };
    let prev_lo = if i > 0 { sc.ex(0, 1)[i - 1] } else { f64::NAN };
    let dir = if !prev_hi.is_nan() && b.c[i] > prev_hi { 1.0 } else if !prev_lo.is_nan() && b.c[i] < prev_lo { -1.0 } else if i > 0 { sc.ex(0, 2)[i - 1] } else { 0.0 };
    sc.ex(0, 2)[i] = dir;
    sc.out(0)[i] = if dir > 0.0 { sc.ex(0, 1)[i] } else if dir < 0.0 { sc.ex(0, 0)[i] } else { f64::NAN };
}

fn mid(h: &[f64], l: &[f64], i: usize, n: usize) -> f64 {
    if i + 1 < n { f64::NAN } else { (ta::highest(h, i, n) + ta::lowest(l, i, n)) / 2.0 }
}
pub fn tenkan(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Tenkan-Sen Length", 9);
    line(sc, 0, "Tenkan-Sen", RED);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = mid(b.h, b.l, i, n);
}
pub fn kijun(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Kijun-Sen Length", 26);
    line(sc, 0, "Kijun-Sen", BLUE);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = mid(b.h, b.l, i, n);
}
pub fn senkou_b(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Senkou Span B Length", 52);
    line(sc, 0, "Span B", GREEN);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = mid(b.h, b.l, i, n);
}
pub fn senkou_a(sc: &mut Ctx) {
    let t = len_in(sc, 0, "Tenkan-Sen Length", 9);
    let k = len_in(sc, 1, "Kijun-Sen Length", 26);
    line(sc, 0, "Span A", GREEN);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = (mid(b.h, b.l, i, t) + mid(b.h, b.l, i, k)) / 2.0;
}
pub fn chikou(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Chikou Span Length", 26);
    let s = src_in(sc, 1, 3);
    line(sc, 0, "Chikou Span", PURPLE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    sc.out(0)[i] = f64::NAN;
    if i >= n { sc.out(0)[i - n] = x[i]; }
}

pub fn atr_stop(sc: &mut Ctx) {
    let n = len_in(sc, 0, "ATR Length", 10);
    let m = sc.input_float(1, "ATR Multiplier", 3.0, 0.1..=50.0);
    sc.subgraph(0, "Stop L", Draw::Line, GREEN, 1);
    sc.subgraph(1, "Stop S", Draw::Line, RED, 1);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = ta::true_range(b.h, b.l, b.c, i);
    ta::wilder(sc.ex(0, 0), sc.ex(0, 1), i, n);
    let a = sc.ex(0, 1)[i];
    if a.is_nan() { nan(sc, 0); nan(sc, 1); return; }
    let (long, short) = (b.c[i] - m * a, b.c[i] + m * a);
    let (pl, ps) = (if i > 0 { sc.out(0)[i - 1] } else { f64::NAN }, if i > 0 { sc.out(1)[i - 1] } else { f64::NAN });
    sc.out(0)[i] = if pl.is_nan() || b.c[i - 1] < pl { long } else { long.max(pl) };
    sc.out(1)[i] = if ps.is_nan() || b.c[i - 1] > ps { short } else { short.min(ps) };
}
