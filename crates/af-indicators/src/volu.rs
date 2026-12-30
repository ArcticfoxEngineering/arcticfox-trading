use crate::base::*;

pub fn volume(sc: &mut Ctx) {
    bars_sg(sc, 0, "Volume", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    sc.out(0)[sc.index()] = sc.bars().v[sc.index()];
}
pub fn number_of_trades(sc: &mut Ctx) {
    bars_sg(sc, 0, "NumTrades", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    sc.out(0)[sc.index()] = sc.bars().nt[sc.index()];
}
pub fn bid_volume(sc: &mut Ctx) {
    bars_sg(sc, 0, "Bid Volume", RED);
    pane(sc);
    if sc.set_defaults() { return; }
    sc.out(0)[sc.index()] = sc.bars().bv[sc.index()];
}
pub fn ask_volume(sc: &mut Ctx) {
    bars_sg(sc, 0, "Ask Volume", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    sc.out(0)[sc.index()] = sc.bars().av[sc.index()];
}
pub fn volume_per_trade(sc: &mut Ctx) {
    bars_sg(sc, 0, "Volume/Trades", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = if b.nt[i] == 0.0 { 0.0 } else { b.v[i] / b.nt[i] };
}
pub fn delta_bar(sc: &mut Ctx) {
    bars_sg(sc, 0, "Ask - Bid Volume", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = b.av[i] - b.bv[i];
}
pub fn cum_delta_bars(sc: &mut Ctx) {
    let roll = sc.input_bool(0, "Perform Rolling Calculation", false);
    let n = len_in(sc, 1, "Rolling Calculation Length", 10);
    line(sc, 0, "Cumulative Delta", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let d = b.av[i] - b.bv[i];
    sc.ex(0, 0)[i] = d;
    sc.ex(0, 1)[i] = d + if i == 0 { 0.0 } else { sc.ex(0, 1)[i - 1] };
    sc.out(0)[i] = if roll { ta::sum(sc.ex(0, 0), i, n) } else { sc.ex(0, 1)[i] };
}
pub fn up_down_volume(sc: &mut Ctx) {
    bars_sg(sc, 0, "Up Volume", GREEN);
    bars_sg(sc, 1, "Down Volume", RED);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let up = b.c[i] >= b.o[i];
    sc.out(0)[i] = if up { b.v[i] } else { 0.0 };
    sc.out(1)[i] = if up { 0.0 } else { -b.v[i] };
}
pub fn bid_ask_ratio(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 14);
    let t = ma_in(sc, 1, 0);
    line(sc, 0, "Vol Ratio Avg", GREEN);
    line(sc, 1, "Zero Line", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let tot = b.av[i] + b.bv[i];
    sc.ex(0, 0)[i] = if tot == 0.0 { 0.0 } else { (b.av[i] - b.bv[i]) / tot };
    ta::movavg(t, sc.ex(0, 0), sc.out(0), i, n);
    level(sc, 1, 0.0);
}

pub fn obv(sc: &mut Ctx) {
    line(sc, 0, "OBV", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let p = if i == 0 { 0.0 } else { sc.out(0)[i - 1] };
    sc.out(0)[i] = if i == 0 { 0.0 } else if b.c[i] > b.c[i - 1] { p + b.v[i] } else if b.c[i] < b.c[i - 1] { p - b.v[i] } else { p };
}
pub fn obv_short(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 10);
    line(sc, 0, "OBV Length", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = if i == 0 || b.c[i] == b.c[i - 1] { 0.0 } else if b.c[i] > b.c[i - 1] { b.v[i] } else { -b.v[i] };
    sc.out(0)[i] = ta::sum(sc.ex(0, 0), i, n);
}
fn clv(b: &Bars, i: usize) -> f64 {
    let r = b.h[i] - b.l[i];
    if r == 0.0 { 0.0 } else { ((b.c[i] - b.l[i]) - (b.h[i] - b.c[i])) / r }
}
pub fn acc_dist(sc: &mut Ctx) {
    line(sc, 0, "A/D", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = clv(&b, i) * b.v[i] + if i == 0 { 0.0 } else { sc.out(0)[i - 1] };
}
pub fn chaikin_mf(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 10);
    line(sc, 0, "CMF", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = clv(&b, i) * b.v[i];
    if i + 1 < n { nan(sc, 0); return; }
    let v = ta::sum(b.v, i, n);
    sc.out(0)[i] = if v == 0.0 { 0.0 } else { ta::sum(sc.ex(0, 0), i, n) / v };
}
pub fn chaikin_osc(sc: &mut Ctx) {
    let long = len_in(sc, 0, "Long MovAvg Length", 10);
    let short = len_in(sc, 1, "Short MovAvg Length", 3);
    line(sc, 0, "Oscillator", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = clv(&b, i) * b.v[i] + if i == 0 { 0.0 } else { sc.ex(0, 0)[i - 1] };
    ta::ema(sc.ex(0, 0), sc.ex(0, 1), i, long);
    ta::ema(sc.ex(0, 0), sc.ex(0, 2), i, short);
    sc.out(0)[i] = sc.ex(0, 2)[i] - sc.ex(0, 1)[i];
}
pub fn mfi(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 14);
    line(sc, 0, "MFI", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let tp = (b.h[i] + b.l[i] + b.c[i]) / 3.0;
    sc.ex(0, 3)[i] = tp;
    let raw = tp * b.v[i];
    let (pos, neg) = if i == 0 { (0.0, 0.0) } else if tp > sc.ex(0, 3)[i - 1] { (raw, 0.0) } else if tp < sc.ex(0, 3)[i - 1] { (0.0, raw) } else { (0.0, 0.0) };
    sc.ex(0, 0)[i] = pos;
    sc.ex(0, 1)[i] = neg;
    if i < n { nan(sc, 0); return; }
    let (p, q) = (ta::sum(sc.ex(0, 0), i, n), ta::sum(sc.ex(0, 1), i, n));
    sc.out(0)[i] = if q == 0.0 { 100.0 } else { 100.0 - 100.0 / (1.0 + p / q) };
}
pub fn force_index(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Moving Average Length", 20);
    line(sc, 0, "Force Average", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = if i == 0 { 0.0 } else { (b.c[i] - b.c[i - 1]) * b.v[i] };
    ta::ema(sc.ex(0, 0), sc.out(0), i, n);
}
pub fn pvt(sc: &mut Ctx) {
    line(sc, 0, "PVT", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = if i == 0 || b.c[i - 1] == 0.0 { 0.0 } else { sc.out(0)[i - 1] + b.v[i] * (b.c[i] - b.c[i - 1]) / b.c[i - 1] };
}
pub fn pvi(sc: &mut Ctx) {
    let init = sc.input_float(0, "Initial Value", 2.5, 0.0..=1e9);
    line(sc, 0, "PVI", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = if i == 0 { init } else if b.v[i] > b.v[i - 1] && b.c[i - 1] != 0.0 { sc.out(0)[i - 1] * (1.0 + (b.c[i] - b.c[i - 1]) / b.c[i - 1]) } else { sc.out(0)[i - 1] };
}
pub fn nvi(sc: &mut Ctx) {
    let init = sc.input_float(0, "Initial Value", 2.5, 0.0..=1e9);
    line(sc, 0, "NVI", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = if i == 0 { init } else if b.v[i] < b.v[i - 1] && b.c[i - 1] != 0.0 { sc.out(0)[i - 1] * (1.0 + (b.c[i] - b.c[i - 1]) / b.c[i - 1]) } else { sc.out(0)[i - 1] };
}
pub fn klinger(sc: &mut Ctx) {
    let f = len_in(sc, 0, "Fast Moving Average Length", 34);
    let s = len_in(sc, 1, "Slow Moving Average Length", 55);
    let t = len_in(sc, 2, "Trigger Length", 13);
    line(sc, 0, "Klinger Volume Oscillator", GREEN);
    line(sc, 1, "Trigger Line", ORANGE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let hlc = b.h[i] + b.l[i] + b.c[i];
    sc.ex(0, 3)[i] = hlc;
    let trend = if i == 0 || hlc >= sc.ex(0, 3)[i - 1] { 1.0 } else { -1.0 };
    sc.ex(0, 0)[i] = b.v[i] * trend;
    ta::ema(sc.ex(0, 0), sc.ex(0, 1), i, f);
    ta::ema(sc.ex(0, 0), sc.ex(0, 2), i, s);
    sc.out(0)[i] = sc.ex(0, 1)[i] - sc.ex(0, 2)[i];
    ta::ema(sc.out(0), sc.out(1), i, t);
}
pub fn market_facilitation(sc: &mut Ctx) {
    let m = sc.input_float(0, "Multiplier", 1.0, 0.0..=1e9);
    line(sc, 0, "MFI", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = if b.v[i] == 0.0 { 0.0 } else { m * (b.h[i] - b.l[i]) / b.v[i] };
}
pub fn williams_ad(sc: &mut Ctx) {
    line(sc, 0, "AD", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let p = if i == 0 { 0.0 } else { sc.out(0)[i - 1] };
    sc.out(0)[i] = if i == 0 { 0.0 } else if b.c[i] > b.c[i - 1] { p + b.c[i] - b.l[i].min(b.c[i - 1]) } else if b.c[i] < b.c[i - 1] { p + b.c[i] - b.h[i].max(b.c[i - 1]) } else { p };
}
pub fn relative_volume(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 20);
    bars_sg(sc, 0, "Relative Volume", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    ta::sma(b.v, sc.ex(0, 0), i, n);
    let a = sc.ex(0, 0)[i];
    sc.out(0)[i] = if a.is_nan() || a == 0.0 { f64::NAN } else { b.v[i] / a };
}
pub fn normalized_volume(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 10);
    let t = ma_in(sc, 1, 2);
    line(sc, 0, "Normalized Volume", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    ta::movavg(t, b.v, sc.ex(0, 0), i, n);
    let a = sc.ex(0, 0)[i];
    sc.out(0)[i] = if a.is_nan() || a == 0.0 { f64::NAN } else { 100.0 * b.v[i] / a };
}

pub fn inside_bar(sc: &mut Ctx) {
    sc.subgraph(0, "IB", Draw::MarkerDown, YELLOW, 3);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = if i > 0 && b.h[i] < b.h[i - 1] && b.l[i] > b.l[i - 1] { b.h[i] } else { f64::NAN };
}
pub fn outside_bar(sc: &mut Ctx) {
    let eq = sc.input_bool(0, "Include Equal High Low", false);
    sc.subgraph(0, "OB", Draw::MarkerDown, YELLOW, 3);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let hit = i > 0 && if eq { b.h[i] >= b.h[i - 1] && b.l[i] <= b.l[i - 1] } else { b.h[i] > b.h[i - 1] && b.l[i] < b.l[i - 1] };
    sc.out(0)[i] = if hit { b.h[i] } else { f64::NAN };
}
pub fn narrow_range(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Lookback Length - NR n", 5);
    sc.subgraph(0, "Narrow Range", Draw::MarkerDown, YELLOW, 3);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = b.h[i] - b.l[i];
    sc.out(0)[i] = if i + 1 >= n && sc.ex(0, 0)[i] <= ta::lowest(sc.ex(0, 0), i, n) { b.h[i] } else { f64::NAN };
}
pub fn wide_range(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Lookback Length - WR n", 5);
    sc.subgraph(0, "Wide Range", Draw::MarkerDown, YELLOW, 3);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.ex(0, 0)[i] = b.h[i] - b.l[i];
    sc.out(0)[i] = if i + 1 >= n && sc.ex(0, 0)[i] >= ta::highest(sc.ex(0, 0), i, n) { b.h[i] } else { f64::NAN };
}
pub fn swing_high_low(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 1);
    sc.subgraph(0, "Swing High", Draw::MarkerDown, RED, 3);
    sc.subgraph(1, "Swing Low", Draw::MarkerUp, GREEN, 3);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    nan(sc, 0);
    nan(sc, 1);
    if i >= 2 * n {
        let p = i - n;
        if (1..=n).all(|k| b.h[p] > b.h[p - k] && b.h[p] > b.h[p + k]) { sc.out(0)[p] = b.h[p]; }
        if (1..=n).all(|k| b.l[p] < b.l[p - k] && b.l[p] < b.l[p + k]) { sc.out(1)[p] = b.l[p]; }
    }
}
pub fn previous_close(sc: &mut Ctx) {
    line(sc, 0, "PCL", GRAY);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = if i == 0 { f64::NAN } else { b.c[i - 1] };
}
pub fn price_vol_dispersion(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 14);
    line(sc, 0, "Typical Price MA", ORANGE);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 6), sc.index());
    ta::sma(x, sc.out(0), i, n);
}
