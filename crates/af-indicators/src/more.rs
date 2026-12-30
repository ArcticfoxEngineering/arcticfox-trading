use crate::base::*;

fn roc(c: &[f64], i: usize, n: usize) -> f64 {
    if i < n || c[i - n] == 0.0 { f64::NAN } else { 100.0 * (c[i] / c[i - n] - 1.0) }
}

pub fn macd(sc: &mut Ctx) {
    let s = src_in(sc, 0, 3);
    let f = len_in(sc, 1, "Fast Length", 12);
    let sl = len_in(sc, 2, "Slow Length", 26);
    let sg = len_in(sc, 3, "MACD Mov Avg Length", 9);
    let t = ma_in(sc, 4, 0);
    line(sc, 0, "MACD", BLUE);
    line(sc, 1, "MACD Mov Avg", ORANGE);
    bars_sg(sc, 2, "MACD Diff", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, s), sc.index());
    let (a, b) = (sc.ex(0, 0), sc.ex(0, 1));
    ta::movavg(t, x, a, i, f);
    ta::movavg(t, x, b, i, sl);
    let (m, g, d) = (sc.out(0), sc.out(1), sc.out(2));
    m[i] = a[i] - b[i];
    ta::movavg(t, m, g, i, sg);
    d[i] = m[i] - g[i];
}

fn one(sc: &mut Ctx, name: &str, f: impl Fn(&Bars, usize) -> f64) {
    line(sc, 0, name, ORANGE);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = f(&b, i);
}
pub fn typical_price(sc: &mut Ctx) { one(sc, "Typical Price", |b, i| px(b, 6, i)) }
pub fn median_price(sc: &mut Ctx) { one(sc, "Median Price", |b, i| px(b, 5, i)) }
pub fn weighted_close(sc: &mut Ctx) { one(sc, "Weighted Close", |b, i| (b.h[i] + b.l[i] + 2.0 * b.c[i]) / 4.0) }

fn hist(sc: &mut Ctx, name: &str, f: impl Fn(&Bars, usize) -> f64) {
    bars_sg(sc, 0, name, BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    sc.out(0)[i] = f(&b, i);
}
pub fn bar_range(sc: &mut Ctx) { hist(sc, "Bar Range", |b, i| b.h[i] - b.l[i]) }
pub fn bar_body(sc: &mut Ctx) { hist(sc, "Bar Body", |b, i| b.c[i] - b.o[i]) }

pub fn ease_of_movement(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 14);
    line(sc, 0, "EMV", GREEN);
    hidden(sc, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let raw = sc.out(1);
    raw[i] = if i == 0 || b.h[i] == b.l[i] || b.v[i] == 0.0 {
        0.0
    } else {
        let dm = (b.h[i] + b.l[i]) / 2.0 - (b.h[i - 1] + b.l[i - 1]) / 2.0;
        dm / ((b.v[i] / 1.0e4) / (b.h[i] - b.l[i]))
    };
    ta::sma(raw, sc.out(0), i, n);
}

pub fn volume_oscillator(sc: &mut Ctx) {
    let f = len_in(sc, 0, "Fast Length", 5);
    let s = len_in(sc, 1, "Slow Length", 10);
    bars_sg(sc, 0, "Volume Oscillator", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (v, i) = (feed(sc, 4), sc.index());
    let (a, b) = (sc.ex(0, 0), sc.ex(0, 1));
    ta::sma(v, a, i, f);
    ta::sma(v, b, i, s);
    sc.out(0)[i] = if b[i] == 0.0 { f64::NAN } else { 100.0 * (a[i] - b[i]) / b[i] };
}

pub fn price_oscillator(sc: &mut Ctx) {
    let x = src_in(sc, 0, 3);
    let f = len_in(sc, 1, "Fast Length", 10);
    let s = len_in(sc, 2, "Slow Length", 20);
    let t = ma_in(sc, 3, 2);
    line(sc, 0, "Price Oscillator", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (p, i) = (feed(sc, x), sc.index());
    let (a, b) = (sc.ex(0, 0), sc.ex(0, 1));
    ta::movavg(t, p, a, i, f);
    ta::movavg(t, p, b, i, s);
    sc.out(0)[i] = a[i] - b[i];
}

pub fn mass_index(sc: &mut Ctx) {
    let n = len_in(sc, 0, "EMA Length", 9);
    let w = len_in(sc, 1, "Sum Length", 25);
    line(sc, 0, "Mass Index", PURPLE);
    hidden(sc, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let (r, e1, e2, q) = (sc.out(1), sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2));
    r[i] = b.h[i] - b.l[i];
    ta::ema(r, e1, i, n);
    ta::ema(e1, e2, i, n);
    q[i] = if e2[i] == 0.0 { f64::NAN } else { e1[i] / e2[i] };
    sc.out(0)[i] = if i + 1 < w + 2 * n { f64::NAN } else { q[i + 1 - w..=i].iter().sum() };
}

pub fn kst(sc: &mut Ctx) {
    let p = [10, 15, 20, 30].map(|d| d as usize);
    let m = [10, 10, 10, 15];
    let ps: Vec<usize> = (0..4).map(|k| len_in(sc, k, &format!("ROC {} Length", k + 1), p[k] as i32)).collect();
    let ms: Vec<usize> = (0..4).map(|k| len_in(sc, 4 + k, &format!("ROC {} Average", k + 1), m[k])).collect();
    let sg = len_in(sc, 8, "Signal Length", 9);
    line(sc, 0, "KST", GREEN);
    line(sc, 1, "KST Signal", ORANGE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let mut tot = 0.0;
    for k in 0..4 {
        let (r, a) = (ps[k], ms[k]);
        if i + 1 < r + a { sc.out(0)[i] = f64::NAN; ta::sma(sc.out(0), sc.out(1), i, sg); return; }
        let s: f64 = (0..a).map(|j| roc(&b.c, i - j, r)).sum::<f64>() / a as f64;
        tot += s * (k + 1) as f64;
    }
    sc.out(0)[i] = tot;
    ta::sma(sc.out(0), sc.out(1), i, sg);
}

pub fn ulcer_index(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 14);
    line(sc, 0, "Ulcer Index", RED);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i + 1 < 2 * n - 1 { nan(sc, 0); return; }
    let mut s = 0.0;
    for j in i + 1 - n..=i {
        let mx = b.c[j + 1 - n..=j].iter().cloned().fold(f64::MIN, f64::max);
        let d = if mx == 0.0 { 0.0 } else { 100.0 * (b.c[j] - mx) / mx };
        s += d * d;
    }
    sc.out(0)[i] = (s / n as f64).sqrt();
}

fn path(c: &[f64], i: usize, n: usize) -> f64 {
    (i + 1 - n..=i).map(|j| (c[j] - c[j - 1]).abs()).sum()
}
pub fn efficiency_ratio(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 10);
    line(sc, 0, "Efficiency Ratio", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let p = if i >= n { path(&b.c, i, n) } else { 0.0 };
    sc.out(0)[i] = if i < n || p == 0.0 { f64::NAN } else { (b.c[i] - b.c[i - n]).abs() / p };
}
pub fn vhf(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 28);
    line(sc, 0, "VHF", BLUE);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let p = if i >= n { path(&b.c, i, n) } else { 0.0 };
    sc.out(0)[i] = if i < n || p == 0.0 {
        f64::NAN
    } else {
        let w = &b.c[i + 1 - n..=i];
        (w.iter().cloned().fold(f64::MIN, f64::max) - w.iter().cloned().fold(f64::MAX, f64::min)) / p
    };
}

pub fn pivot_bar(sc: &mut Ctx) {
    for (k, (n, c)) in [("Pivot", YELLOW), ("R1", RED), ("S1", GREEN), ("R2", RED), ("S2", GREEN)].into_iter().enumerate() {
        line(sc, k, n, c);
    }
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i == 0 { for k in 0..5 { nan(sc, k) } return; }
    let (h, l, c) = (b.h[i - 1], b.l[i - 1], b.c[i - 1]);
    let p = (h + l + c) / 3.0;
    for (k, v) in [p, 2.0 * p - l, 2.0 * p - h, p + h - l, p - (h - l)].into_iter().enumerate() {
        sc.out(k)[i] = v;
    }
}
