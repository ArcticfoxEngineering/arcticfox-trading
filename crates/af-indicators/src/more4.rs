use crate::base::*;

fn hh(a: &[f64], i: usize, n: usize) -> f64 { a[i + 1 - n..=i].iter().cloned().fold(f64::MIN, f64::max) }
fn ll(a: &[f64], i: usize, n: usize) -> f64 { a[i + 1 - n..=i].iter().cloned().fold(f64::MAX, f64::min) }

pub fn zigzag(sc: &mut Ctx) {
    let pct = sc.input_float(0, "Reversal Percent", 1.0, 0.01..=50.0);
    line(sc, 0, "Zig Zag", YELLOW);
    if sc.set_defaults() { return; }
    if !sc.is_last_bar() { return; }
    let (b, n) = (sc.bars(), sc.index() + 1);
    let r = pct / 100.0;
    let (mut dir, mut piv, mut pi) = (0i32, b.c[0], 0usize);
    let mut pts = vec![(0usize, b.c[0])];
    for i in 1..n {
        let (h, l) = (b.h[i], b.l[i]);
        if dir >= 0 && h > piv { dir = 1; piv = h; pi = i; }
        else if dir <= 0 && l < piv { dir = -1; piv = l; pi = i; }
        else if dir == 1 && l < piv * (1.0 - r) { pts.push((pi, piv)); dir = -1; piv = l; pi = i; }
        else if dir == -1 && h > piv * (1.0 + r) { pts.push((pi, piv)); dir = 1; piv = h; pi = i; }
    }
    pts.push((pi, piv));
    let out = sc.out(0);
    for v in out.iter_mut().take(n) { *v = f64::NAN; }
    for w in pts.windows(2) {
        let ((i0, v0), (i1, v1)) = (w[0], w[1]);
        if i1 > i0 { for i in i0..=i1.min(n - 1) { out[i] = v0 + (v1 - v0) * (i - i0) as f64 / (i1 - i0) as f64; } }
    }
}

pub fn connors_rsi(sc: &mut Ctx) {
    let (r, s, p) = (len_in(sc, 0, "RSI Length", 3), len_in(sc, 1, "Streak RSI Length", 2), len_in(sc, 2, "Rank Length", 100));
    line(sc, 0, "Connors RSI", GREEN);
    hidden(sc, 1);
    hidden(sc, 2);
    line(sc, 3, "Overbought", GRAY);
    line(sc, 4, "Oversold", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    level(sc, 3, 70.0);
    level(sc, 4, 30.0);
    let streak = sc.out(1);
    streak[i] = if i == 0 { 0.0 } else if x[i] > x[i - 1] { streak[i - 1].max(0.0) + 1.0 } else if x[i] < x[i - 1] { streak[i - 1].min(0.0) - 1.0 } else { 0.0 };
    let roc = sc.out(2);
    roc[i] = if i == 0 || x[i - 1] == 0.0 { 0.0 } else { x[i] / x[i - 1] - 1.0 };
    if i < p.max(r + s) { sc.out(0)[i] = f64::NAN; return; }
    let (g1, l1, o1, g2, l2, o2) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2), sc.ex(1, 0), sc.ex(1, 1), sc.ex(1, 2));
    crate::osc::rsi_calc(x, o1, g1, l1, i, r);
    crate::osc::rsi_calc(sc.out(1), o2, g2, l2, i, s);
    let rk = sc.out(2);
    let below = rk[i + 1 - p..i].iter().filter(|v| **v < rk[i]).count() as f64;
    sc.out(0)[i] = (o1[i] + o2[i] + 100.0 * below / (p - 1) as f64) / 3.0;
}

pub fn woodies_cci(sc: &mut Ctx) {
    let (n, t) = (len_in(sc, 0, "CCI Length", 14), len_in(sc, 1, "Turbo CCI Length", 6));
    line(sc, 0, "CCI", BLUE);
    line(sc, 1, "Turbo CCI", RED);
    hidden(sc, 2);
    line(sc, 3, "+100", GRAY);
    line(sc, 4, "-100", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    level(sc, 3, 100.0);
    level(sc, 4, -100.0);
    sc.out(2)[i] = px(&b, 6, i);
    for (slot, len) in [(0usize, n), (1, t)] {
        if i + 1 < len { sc.out(slot)[i] = f64::NAN; continue; }
        let tp = sc.out(2);
        let m = tp[i + 1 - len..=i].iter().sum::<f64>() / len as f64;
        let md = tp[i + 1 - len..=i].iter().map(|v| (v - m).abs()).sum::<f64>() / len as f64;
        let v = if md == 0.0 { 0.0 } else { (tp[i] - m) / (0.015 * md) };
        sc.out(slot)[i] = v;
    }
}

pub fn macd_leader(sc: &mut Ctx) {
    let (f, s, g) = (len_in(sc, 0, "Fast Length", 12), len_in(sc, 1, "Slow Length", 26), len_in(sc, 2, "Signal Length", 9));
    line(sc, 0, "MACD Leader", GREEN);
    line(sc, 1, "Signal", RED);
    hidden(sc, 2);
    pane(sc);
    if sc.set_defaults() { return; }
    let (x, i) = (feed(sc, 3), sc.index());
    let (ef, es, e1, e2) = (sc.ex(0, 0), sc.ex(0, 1), sc.ex(0, 2), sc.ex(0, 3));
    ta::ema(x, ef, i, f);
    ta::ema(x, es, i, s);
    let d = sc.out(2);
    d[i] = x[i] - ef[i];
    ta::ema(d, e1, i, f);
    ta::ema(d, e2, i, s);
    sc.out(0)[i] = ef[i] + e1[i] - es[i] - e2[i];
    ta::ema(sc.out(0), sc.out(1), i, g);
}

pub fn gann_swing_osc(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 3);
    line(sc, 0, "Gann Swing (+1 up / -1 down)", GREEN);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i < n { sc.out(0)[i] = 0.0; return; }
    let o = sc.out(0);
    let (up, dn) = (b.c[i] > hh(&b.h, i - 1, n), b.c[i] < ll(&b.l, i - 1, n));
    o[i] = if up { 1.0 } else if dn { -1.0 } else { o[i - 1] };
}

pub fn value_chart(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 5);
    bars_sg(sc, 0, "Value Chart Close", GREEN);
    line(sc, 1, "Value Chart High", BLUE);
    line(sc, 2, "Value Chart Low", RED);
    hidden(sc, 3);
    line(sc, 4, "+8", GRAY);
    line(sc, 5, "-8", GRAY);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    level(sc, 4, 8.0);
    level(sc, 5, -8.0);
    sc.out(3)[i] = (b.h[i] + b.l[i]) / 2.0;
    if i + 1 < 2 * n { for k in 0..3 { nan(sc, k) } return; }
    let mid = sc.out(3);
    let avg = mid[i + 1 - n..=i].iter().sum::<f64>() / n as f64;
    let rng: f64 = (i + 1 - n..=i).map(|j| b.h[j] - b.l[j]).sum::<f64>() / n as f64;
    let d = 0.2 * rng;
    if d == 0.0 { for k in 0..3 { nan(sc, k) } return; }
    sc.out(0)[i] = (b.c[i] - avg) / d;
    sc.out(1)[i] = (b.h[i] - avg) / d;
    sc.out(2)[i] = (b.l[i] - avg) / d;
}

pub fn herrick_payoff(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 14);
    line(sc, 0, "Herrick Payoff Index", GREEN);
    hidden(sc, 1);
    pane(sc);
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    let m = sc.out(1);
    m[i] = if i == 0 { 0.0 } else {
        let (mid, pm) = ((b.h[i] + b.l[i]) / 2.0, (b.h[i - 1] + b.l[i - 1]) / 2.0);
        (mid - pm) * b.v[i]
    };
    ta::sma(sc.out(1), sc.out(0), i, n);
}

pub fn fibonacci_bands(sc: &mut Ctx) {
    let n = len_in(sc, 0, "Length", 20);
    for (k, (nm, c)) in [("Middle", YELLOW), ("Upper 1.618", GREEN), ("Lower 1.618", RED), ("Upper 2.618", GREEN), ("Lower 2.618", RED)].into_iter().enumerate() { line(sc, k, nm, c); }
    if sc.set_defaults() { return; }
    let (b, i) = (sc.bars(), sc.index());
    if i + 1 < n { for k in 0..5 { nan(sc, k) } return; }
    let m = { let e = sc.ex(0, 0); ta::ema(&b.c, e, i, n); e[i] };
    let atr = (i + 1 - n..=i).map(|j| ta::true_range(&b.h, &b.l, &b.c, j)).sum::<f64>() / n as f64;
    sc.out(0)[i] = m;
    sc.out(1)[i] = m + 1.618 * atr;
    sc.out(2)[i] = m - 1.618 * atr;
    sc.out(3)[i] = m + 2.618 * atr;
    sc.out(4)[i] = m - 2.618 * atr;
}
