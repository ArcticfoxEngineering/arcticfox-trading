use crate::base::*;

fn hh(a: &[f64], i: usize, n: usize) -> f64 { a[i + 1 - n..=i].iter().cloned().fold(f64::MIN, f64::max) }
fn ll(a: &[f64], i: usize, n: usize) -> f64 { a[i + 1 - n..=i].iter().cloned().fold(f64::MAX, f64::min) }
const DAY: i64 = 86_400_000_000_000;

pub(crate) fn same_day(sc: &mut Ctx, n: usize) -> bool {
    let (b, i) = (sc.bars(), sc.index());
    if i == 0 || b.t[i].div_euclid(DAY) != b.t[i - 1].div_euclid(DAY) { return false; }
    for k in 0..n { let o = sc.out(k); o[i] = o[i - 1]; }
    true
}
pub(crate) fn prev_day(b: &Bars, i: usize) -> Option<(f64, f64, f64)> {
    let ts = b.t;
    let d = ts[i].div_euclid(DAY);
    let mut j = i;
    while j > 0 && ts[j].div_euclid(DAY) == d { j -= 1; }
    if ts[j].div_euclid(DAY) == d { return None; }
    let pd = ts[j].div_euclid(DAY);
    let (c, mut h, mut l) = (b.c[j], b.h[j], b.l[j]);
    while j > 0 && ts[j - 1].div_euclid(DAY) == pd { j -= 1; h = h.max(b.h[j]); l = l.min(b.l[j]); }
    Some((h, l, c))
}

fn pivots(sc: &mut Ctx, kind: u8) {
    let names: [&str; 7] = ["Pivot", "R1", "S1", "R2", "S2", "R3", "S3"];
    for (k, nm) in names.iter().enumerate() { line(sc, k, nm, if k == 0 { YELLOW } else if k % 2 == 1 { GREEN } else { RED }); }
    if sc.set_defaults() || same_day(sc, 7) { return; }
    let (b, i) = (sc.bars(), sc.index());
    let Some((h, l, c)) = prev_day(&b, i) else { for k in 0..7 { nan(sc, k) } return };
    let (p, r) = ((h + l + c) / 3.0, h - l);
    let v: [f64; 7] = match kind {
        0 => [p, 2.0 * p - l, 2.0 * p - h, p + r, p - r, h + 2.0 * (p - l), l - 2.0 * (h - p)],
        1 => [p, p + 0.382 * r, p - 0.382 * r, p + 0.618 * r, p - 0.618 * r, p + r, p - r],
        _ => [p, c + r * 1.1 / 12.0, c - r * 1.1 / 12.0, c + r * 1.1 / 6.0, c - r * 1.1 / 6.0, c + r * 1.1 / 4.0, c - r * 1.1 / 4.0],
    };
    for (k, x) in v.iter().enumerate() { sc.out(k)[i] = *x; }
}
pub fn pivot_classic(sc: &mut Ctx) { pivots(sc, 0) }
pub fn pivot_fibonacci(sc: &mut Ctx) { pivots(sc, 1) }
pub fn pivot_camarilla(sc: &mut Ctx) { pivots(sc, 2) }

pub fn prior_day_hlc(sc: &mut Ctx) {
    for (k, (nm, c)) in [("Prior High", GREEN), ("Prior Low", RED), ("Prior Close", YELLOW)].into_iter().enumerate() { line(sc, k, nm, c); }
    if sc.set_defaults() || same_day(sc, 3) { return; }
    let (b, i) = (sc.bars(), sc.index());
    match prev_day(&b, i) { Some((h, l, c)) => { sc.out(0)[i] = h; sc.out(1)[i] = l; sc.out(2)[i] = c; } None => for k in 0..3 { nan(sc, k) } }
}

pub fn murrey_math(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 64);
    for k in 0..9 { line(sc, k, &format!("{}/8", k), if k == 4 { YELLOW } else if k < 4 { RED } else { GREEN }); }
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i + 1 < n { for k in 0..9 { nan(sc, k) } return; }
    let (hi, lo) = (hh(&b.h, i, n), ll(&b.l, i, n));
    let range = hi - lo;
    if range <= 0.0 { for k in 0..9 { nan(sc, k) } return; }
    let frame = 10f64.powf(range.log10().ceil());
    let step = frame / 8.0;
    let base = (lo / step).floor() * step;
    for k in 0..9 { sc.out(k)[i] = base + step * k as f64; }
}

pub fn stochastic_momentum_index(sc: &mut Ctx) {
    let (n, s, d) = (len_in(sc, 0, "Length", 13), len_in(sc, 1, "Smooth 1", 25), len_in(sc, 2, "Smooth 2", 2));
    line(sc, 0, "SMI", GREEN);
    line(sc, 1, "SMI Signal", RED);
    hidden(sc, 2);
    hidden(sc, 3);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i + 1 < n { sc.out(2)[i] = 0.0; sc.out(3)[i] = 0.0; nan(sc, 0); nan(sc, 1); return; }
    let (hi, lo) = (hh(&b.h, i, n), ll(&b.l, i, n));
    let (rel, rng) = (sc.ex(0, 0), sc.ex(0, 1));
    rel[i] = b.c[i] - (hi + lo) / 2.0;
    rng[i] = hi - lo;
    let (a1, a2, c1, c2) = (sc.ex(0, 2), sc.ex(1, 0), sc.ex(1, 1), sc.ex(1, 2));
    ta::ema(rel, a1, i, s);
    ta::ema(a1, a2, i, d);
    ta::ema(rng, c1, i, s);
    ta::ema(c1, c2, i, d);
    sc.out(0)[i] = if c2[i] == 0.0 { 0.0 } else { 200.0 * a2[i] / c2[i] };
    ta::ema(sc.out(0), sc.out(1), i, d.max(3));
}

pub fn chande_forecast(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 14);
    line(sc, 0, "Chande Forecast Oscillator", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    if i + 1 < n { nan(sc, 0); return; }
    let f = ta::linreg(x, i, n);
    sc.out(0)[i] = if x[i] == 0.0 { 0.0 } else { 100.0 * (x[i] - f) / x[i] };
}

pub fn rmo(sc: &mut Ctx) {
    let n = len_in(sc, 0, "MA Length", 2);
    line(sc, 0, "Rahul Mohindar Oscillator", GREEN);
    hidden(sc, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    if i + 1 < 10 * n { nan(sc, 0); return; }
    let (m1, m2) = (sc.ex(0, 0), sc.ex(0, 1));
    ta::sma(x, m1, i, n);
    ta::sma(m1, m2, i, n);
    let hi = hh(x, i, 10);
    let lo = ll(x, i, 10);
    let d = hi - lo;
    sc.out(0)[i] = if d == 0.0 { 0.0 } else { 100.0 * (x[i] - m2[i]) / d };
}

pub fn trend_intensity(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 30);
    line(sc, 0, "Trend Intensity Index", GREEN);
    line(sc, 1, "80", GRAY);
    line(sc, 2, "20", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    level(sc, 1, 80.0);
    level(sc, 2, 20.0);
    let m = n / 2 + 1;
    if i + 1 < n + m { nan(sc, 0); return; }
    let ma = sc.ex(0, 0);
    ta::sma(&b.c, ma, i, m);
    let (mut up, mut dn) = (0.0, 0.0);
    for j in i + 1 - n..=i { let d = b.c[j] - ma[j]; if d > 0.0 { up += d } else { dn -= d } }
    sc.out(0)[i] = if up + dn == 0.0 { 50.0 } else { 100.0 * up / (up + dn) };
}

pub fn price_channel(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 20);
    line(sc, 0, "Upper", GREEN);
    line(sc, 1, "Lower", RED);
    line(sc, 2, "Middle", YELLOW);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i + 1 < n { for k in 0..3 { nan(sc, k) } return; }
    let (h, l) = (hh(&b.h, i, n), ll(&b.l, i, n));
    sc.out(0)[i] = h;
    sc.out(1)[i] = l;
    sc.out(2)[i] = (h + l) / 2.0;
}

pub fn ma_ribbon(sc: &mut Ctx) {
    let cols = [GREEN, BLUE, YELLOW, ORANGE, RED, GRAY];
    for k in 0..6 { line(sc, k, &format!("MA {}", 10 + 10 * k), cols[k]); }
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    for k in 0..6 { ta::sma(x, sc.out(k), i, 10 + 10 * k); }
}

pub fn bar_close_position(sc: &mut Ctx) {
    line(sc, 0, "Close Location Value", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let r = b.h[i] - b.l[i];
    sc.out(0)[i] = if r == 0.0 { 0.0 } else { ((b.c[i] - b.l[i]) - (b.h[i] - b.c[i])) / r };
}
