use crate::base::*;

fn hh(a: &[f64], i: usize, n: usize) -> f64 { a[i + 1 - n..=i].iter().cloned().fold(f64::MIN, f64::max) }
fn ll(a: &[f64], i: usize, n: usize) -> f64 { a[i + 1 - n..=i].iter().cloned().fold(f64::MAX, f64::min) }

pub fn premier_stochastic(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Stochastic Length", 8);
    let m = len_in(sc, 1, "Smoothing Length", 5);
    line(sc, 0, "Premier Stochastic", GREEN);
    hidden(sc, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let k = if i + 1 < n { 50.0 } else { let (lo, hi) = (ll(&b.l, i, n), hh(&b.h, i, n)); if hi > lo { (b.c[i] - lo) / (hi - lo) * 100.0 } else { 50.0 } };
    let (nk, e1, e2) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2));
    nk[i] = 0.1 * (k - 50.0);
    let p = ((m as f64).sqrt().round() as usize).max(1);
    ta::ema(nk, e1, i, p);
    ta::ema(e1, e2, i, p);
    let x = e2[i].exp();
    sc.out(0)[i] = (x - 1.0) / (x + 1.0);
}

pub fn traders_dynamic_index(sc: &mut Ctx) {
    let n = len_in(sc, 0, "RSI Length", 13);
    let bl = len_in(sc, 1, "Band Length", 34);
    let mult = sc.input_float(2, "Band Deviations", 1.6185, 0.1..=10.0);
    for (k, (nm, c)) in [("RSI Price Line", GREEN), ("Upper Band", BLUE), ("Lower Band", BLUE), ("Mid Band", YELLOW), ("Trade Signal", RED), ("Market Base", ORANGE)].into_iter().enumerate() { line(sc, k, nm, c); }
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    crate::osc::rsi_calc(x, sc.out(0), sc.ex(0, 0), sc.ex(0, 1), i, n);
    let r = sc.out(0);
    if i < n + bl { for k in 1..6 { nan(sc, k) } return; }
    ta::sma(r, sc.out(3), i, bl);
    let sd = ta::stddev(r, i, bl);
    sc.out(1)[i] = sc.out(3)[i] + mult * sd;
    sc.out(2)[i] = sc.out(3)[i] - mult * sd;
    ta::sma(r, sc.out(4), i, 2);
    ta::sma(r, sc.out(5), i, 7);
}

pub fn dt_oscillator(sc: &mut Ctx) {
    let (r, s, a, d) = (len_in(sc, 0, "RSI Length", 13), len_in(sc, 1, "Stochastic Length", 8), len_in(sc, 2, "SK Length", 5), len_in(sc, 3, "SD Length", 3));
    line(sc, 0, "DT SK", GREEN);
    line(sc, 1, "DT SD", RED);
    hidden(sc, 2);
    hidden(sc, 3);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    let rs = sc.out(2);
    crate::osc::rsi_calc(x, rs, sc.ex(0, 0), sc.ex(0, 1), i, r);
    let st = sc.out(3);
    if i < r + s { st[i] = f64::NAN; nan(sc, 0); nan(sc, 1); return; }
    let (lo, hi) = (ll(rs, i, s), hh(rs, i, s));
    st[i] = if hi > lo { (rs[i] - lo) / (hi - lo) * 100.0 } else { 50.0 };
    if i < r + s + a { nan(sc, 0); nan(sc, 1); return; }
    ta::sma(st, sc.out(0), i, a);
    if i < r + s + a + d { nan(sc, 1); return; }
    ta::sma(sc.out(0), sc.out(1), i, d);
}

pub fn roc_osc_1(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 12);
    line(sc, 0, "ROC Type I (points)", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    sc.out(0)[i] = if i < n { f64::NAN } else { x[i] - x[i - n] };
}
pub fn roc_osc_2(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 12);
    line(sc, 0, "ROC Type II (ratio x100)", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    sc.out(0)[i] = if i < n || x[i - n] == 0.0 { f64::NAN } else { 100.0 * x[i] / x[i - n] };
}

pub fn up_down_volume_ratio(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 14);
    line(sc, 0, "Up/Down Volume Ratio", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i + 1 < n { nan(sc, 0); return; }
    let (mut up, mut dn) = (0.0, 0.0);
    for j in i + 1 - n..=i { if b.c[j] >= b.o[j] { up += b.v[j] } else { dn += b.v[j] } }
    sc.out(0)[i] = if dn == 0.0 { f64::NAN } else { up / dn };
}

pub fn candles_without_tails(sc: &mut Ctx) {
    bars_sg(sc, 0, "No-Tail Candle (+1 up, -1 down)", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = if b.c[i] > b.o[i] && b.h[i] == b.c[i] && b.l[i] == b.o[i] { 1.0 } else if b.c[i] < b.o[i] && b.h[i] == b.o[i] && b.l[i] == b.c[i] { -1.0 } else { 0.0 };
}

pub fn percent_change(sc: &mut Ctx) {
    bars_sg(sc, 0, "Percent Change", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = if i == 0 || b.c[i - 1] == 0.0 { 0.0 } else { 100.0 * (b.c[i] / b.c[i - 1] - 1.0) };
}

pub fn squeeze(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 20);
    let bm = sc.input_float(1, "BB Multiplier", 2.0, 0.1..=10.0);
    let km = sc.input_float(2, "KC Multiplier", 1.5, 0.1..=10.0);
    bars_sg(sc, 0, "Squeeze Momentum", GREEN);
    line(sc, 1, "Squeeze On (1) / Off (0)", RED);
    hidden(sc, 2);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let x = feed(sc, 3);
    if i + 1 < n { nan(sc, 0); nan(sc, 1); sc.out(2)[i] = 0.0; return; }
    let (ma, tr) = (sc.ex(0, 0), sc.ex(0, 1));
    ta::sma(x, ma, i, n);
    tr[i] = ta::true_range(&b.h, &b.l, &b.c, i);
    let atr = ta::sum(tr, i, n) / n as f64;
    let sd = ta::stddev(x, i, n);
    let v = sc.out(2);
    v[i] = x[i] - (((hh(&b.h, i, n) + ll(&b.l, i, n)) / 2.0) + ma[i]) / 2.0;
    sc.out(0)[i] = if i + 1 < 2 * n { f64::NAN } else { ta::linreg(v, i, n) };
    sc.out(1)[i] = if bm * sd < km * atr { 1.0 } else { 0.0 };
}

pub fn vwap_rolling(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 20);
    line(sc, 0, "VWAP Rolling", ORANGE);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i + 1 < n { nan(sc, 0); return; }
    let (mut pv, mut v) = (0.0, 0.0);
    for j in i + 1 - n..=i { pv += px(&b, 6, j) * b.v[j]; v += b.v[j]; }
    sc.out(0)[i] = if v == 0.0 { f64::NAN } else { pv / v };
}
