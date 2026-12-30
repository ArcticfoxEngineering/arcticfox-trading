use crate::t1::{cci, put_bars, rsi};
use crate::t2::{hull_avg, kd, marks, stoch};
use crate::t3::step;
use crate::tab::*;

fn shown(v: f64, zeros: bool) -> f64 {
    if v == 0.0 && !zeros { f64::NAN } else { v }
}
fn range_avg(s: &St, kind: i32, n: usize, k: usize, out: &mut [f64]) -> f64 {
    s.x(k)[s.i] = s.tr();
    if kind == 7 { hull_avg(s, s.x(k), n, k + 1, out) } else { s.ma(kind, s.x(k), out, n) }
}
pub fn poles(a: &[f64], o: &mut [f64], i: usize, n: f64, three: bool) {
    let pi = std::f64::consts::PI;
    if i < 2 + three as usize { o[i] = a[i]; return; }
    o[i] = if !three {
        let q = (-(2f64.sqrt()) * pi / n).exp();
        let (b, c) = (2.0 * q * (2f64.sqrt() * pi / n).cos(), -q * q);
        (1.0 - b - c) * a[i] + b * o[i - 1] + c * o[i - 2]
    } else {
        let q = (-pi / n).exp();
        let (b, c) = (2.0 * q * (1.738 * pi / n).cos(), q * q);
        let (k2, k3, k4) = (b + c, -(c + b * c), c * c);
        (1.0 - k2 - k3 - k4) * a[i] + k2 * o[i - 1] + k3 * o[i - 2] + k4 * o[i - 3]
    };
}
fn wide(s: &St, n: usize, body: bool, group: Option<usize>) -> bool {
    let (b, i) = (&s.b, s.i);
    match group {
        None => { let size = |k: usize| if body { (b.o[k] - b.c[k]).abs() } else { b.h[k] - b.l[k] }; i >= n && (1..=n).all(|k| size(i - k) <= size(i)) }
        Some(g) => { let r = |k: usize| hh(b.h, k, g) - ll(b.l, k, g); i + 1 >= n.max(g) && (1..=(n + 1).saturating_sub(g)).filter(|k| i - k + 1 >= g).all(|k| r(i - k) <= r(i)) }
    }
}
struct Leg {
    up: bool,
    from: usize,
    to: usize,
    turned: bool,
}
fn zigzag(s: &St, reset: bool, closed: bool) -> Option<Leg> {
    let (i, h, l, mode, link) = (s.i, s.src(15), s.src(16), s.int(17), s.x(5));
    let need = |p: f64| if mode == 1 { p.abs() * s.f(18) / 100.0 } else { s.f(19) };
    let start = i == 0 || reset && s.new_day();
    let at = |k: usize| s.x(k)[i - 1] as usize;
    let (mut d, mut e, mut t, mut lo, mut hi) = if start { (0.0, i, 0, i, i) } else { (s.x(0)[i - 1], at(1), at(2), at(3), at(4)) };
    let was = (t, e);
    let m = if closed { i.saturating_sub(1) } else { i };
    if !start && m >= lo.min(e) {
        if d == 0.0 {
            if h[m] > h[hi] { hi = m; }
            if l[m] < l[lo] { lo = m; }
            if hi != lo && h[hi] - l[lo] >= need(if hi > lo { l[lo] } else { h[hi] }) {
                (d, t, e) = if hi > lo { (1.0, lo + 1, hi) } else { (-1.0, hi + 1, lo) };
                link[t - 1] = 0.0;
            }
        } else {
            let (far, back) = if d > 0.0 { (h[m] - h[e], h[e] - l[m]) } else { (l[e] - l[m], h[m] - l[e]) };
            if far >= 0.0 { e = m; } else if back >= need(if d > 0.0 { h[e] } else { l[e] }) && (mode != 2 || m - e >= s.n(20)) {
                link[e] = t as f64;
                t = e + 1;
                e = (t..=m).max_by(|a, b| if d > 0.0 { l[*b].total_cmp(&l[*a]) } else { h[*a].total_cmp(&h[*b]) }).unwrap();
                d = -d;
            }
        }
    }
    for (k, v) in [d, e as f64, t as f64, lo as f64, hi as f64].into_iter().enumerate() { s.x(k)[i] = v; }
    let o = s.o(0);
    if d == 0.0 { o[i] = f64::NAN; return None; }
    let (a, up) = (t - 1, d > 0.0);
    let (p, q) = if up { (l[a], h[e]) } else { (h[a], l[e]) };
    for k in a..=e { o[k] = p + (q - p) * (k - a) as f64 / (e - a) as f64; }
    o[e + 1..=i].fill(f64::NAN);
    Some(Leg { up, from: a, to: e, turned: was.0 != t })
}
fn zig_volume(s: &St, kind: i32, k: usize) -> f64 {
    let b = &s.b;
    match kind { 1 => b.v[k], 2 => b.bv[k], 3 => b.av[k], 4 => b.av[k] - b.bv[k], _ => 0.0 }
}
fn zig_volumes(s: &St, kind: i32, leg: &Leg) {
    let (o, mut sum) = (s.o(4), 0.0);
    for k in leg.from + 1..=s.i { if k == leg.to + 1 { sum = 0.0; } sum += zig_volume(s, kind, k); o[k] = sum; }
}
fn short(v: f64) -> String {
    let a = v.abs();
    if a >= 1e6 { format!("{:.2}M", v / 1e6) } else if a >= 1e3 { format!("{:.1}K", v / 1e3) } else { format!("{v:.0}") }
}
fn zig_label(s: &St, a: usize, z: usize, up: bool) -> String {
    let (o, b) = (s.o(0), &s.b);
    let (len, pre) = (o[z] - o[a], |t: &'static str| if s.yes(32) { "" } else { t });
    let vol: f64 = (a + 1..=z).map(|k| zig_volume(s, s.int(0).max(1), k)).sum();
    let mut v = vec![];
    if s.yes(21) { v.push(s.price(o[z])); }
    match s.int(26) { 1 => v.push(format!("{}{}", pre("L:"), s.price(len))), 2 => v.push(format!("{}{:.0}T", pre("L:"), len / s.tick())), 3 => v.push(format!("{}{:.2}%", pre("L:"), 100.0 * over(len, b.c[z]))), _ => {} }
    if s.yes(25) { let t = b.time[z]; v.push(if s.yes(37) { format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60) } else { format!("{}:{:02}", t / 3600, t / 60 % 60) }); }
    if s.yes(29) { v.push(format!("{}{}", pre("V:"), if s.yes(2) { short(vol) } else { format!("{vol:.0}") })); }
    if s.yes(30) {
        let q = (b.t[z] - b.t[a]) / 1_000_000_000;
        v.push(format!("{}{}{:02}:{:02}:{:02}", pre("D:"), if q >= 86_400 { format!("{}D ", q / 86_400) } else { String::new() }, q / 3600 % 24, q / 60 % 60, q % 60));
    }
    if s.yes(33) { v.push(format!("{}{}", pre("B:"), z - a)); }
    if s.yes(35) { v.push(format!("{}{:.0}", pre("V/L:"), over(vol, len.abs() / s.tick()))); }
    if let (true, Some(p)) = (s.yes(22), (s.x(5)[a] as usize).checked_sub(1)) { v.push(if up { if o[z] > o[p] { "HH" } else { "LH" } } else if o[z] < o[p] { "LL" } else { "HL" }.into()); }
    v.join(if s.yes(31) { "\n" } else { " " })
}
fn zig_text(s: &St, id: i32, a: usize, z: usize, up: bool) {
    let (t, b, (c, c2, size)) = (zig_label(s, a, z, up), &s.b, s.sc.look(1));
    let gap = if s.int(1) == 0 { s.f(23) / 100.0 * (b.h[z] - b.l[z]) } else { s.f(23) * s.tick() };
    let side = s.int(if s.yes(31) { 40 } else { 39 }).clamp(0, 2) as u32;
    s.sc.text(id, z, s.o(0)[z] + if up { gap } else { -gap }, &t, if up { c } else { c2 }, size.max(6), side | if up { 8 } else { 4 });
}

fn renko_levels(ty: i32, p: [f64; 4], c: f64, up: bool, t: f64) -> (f64, f64) {
    let (n, rev) = (p[0], p[2]);
    let tr = p[1] - if p[3] <= 2.0 || p[3] == 11.0 { 1.0 } else { 0.0 };
    let (hi, lo) = match (ty == 13, up) {
        (false, true) => (-tr + n, rev - 2.0 * n),
        (false, false) => (2.0 * n - rev, tr - n),
        (true, true) => (tr, -rev),
        (true, false) => (rev, -tr),
    };
    (c + hi * t, c + lo * t)
}

#[cfg(test)]
mod renko_tests {
    use super::renko_levels;
    #[test]
    fn predicted_prices_follow_the_offsets_of_the_next_open() {
        assert_eq!(renko_levels(10, [4.0, 0.0, 0.0, 0.0], 104.0, true, 1.0), (109.0, 96.0));
        assert_eq!(renko_levels(10, [4.0, 0.0, 0.0, 3.0], 104.0, true, 1.0), (108.0, 96.0));
        assert_eq!(renko_levels(12, [4.0, 0.0, 1.0, 3.0], 104.0, true, 1.0).1, 97.0);
        assert_eq!(renko_levels(12, [4.0, 0.0, 1.0, 3.0], 96.0, false, 1.0).0, 103.0);
        assert_eq!(renko_levels(13, [4.0, 2.0, 5.0, 3.0], 104.0, true, 0.25), (104.5, 102.75));
    }
}

studies! {
    renko_pred, "Renko Bar Predictor", 0, |s, i| {
        let (ty, p) = s.sc.bar_type();
        s.sets(&[(0, 0.0), (1, 0.0)]);
        if i == 0 { return; }
        s.o(0)[i - 1] = 0.0;
        s.o(1)[i - 1] = 0.0;
        if !(10..=13).contains(&ty) || !s.sc.is_last_bar() { return; }
        let Some((o, c)) = s.sc.brick(i - 1) else { return };
        let (hi, lo) = renko_levels(ty, p, c, c > o, s.tick());
        s.sets(&[(0, hi), (1, lo)]);
    }
    renko_oc, "Renko Visual Open/Close Values", 0, |s, i| { 
        let (o, c) = match (s.sc.brick(i), s.sc.bar_type().0) { (Some(q), 10..=13) => q, (Some(q), 17) => (q.0.max(q.1), q.0.min(q.1)), _ => (f64::NAN, f64::NAN) };
        s.sets(&[(0, o), (1, c)]); }
    mirror, "Reverse Copy of Base Graph", 0, |s, i| {
        for k in 0..11 { s.set(k, f64::NAN); }
        if !s.sc.is_last_bar() { return; }
        let n = s.n(1).min(i + 1);
        for k in 0..11 { let (a, o) = (s.data(k as i32), s.o(k)); o[..=i].fill(f64::NAN); for j in 0..n { o[i + 1 - n + j] = if (6..=8).contains(&k) { let b = &s.b; let q = i - j; match k { 6 => (b.o[q] + b.h[q] + b.l[q] + b.c[q]) / 4.0, 7 => (b.h[q] + b.l[q] + b.c[q]) / 3.0, _ => (b.h[q] + b.l[q]) / 2.0 } } else { a[i - j] }; } }
    }
    round_bars, "Round Price Bars To Tick Size", 0, |s, i| { let b = &s.b; put_bars(&s, [b.o[i], b.h[i], b.l[i], b.c[i]].map(|v| s.round(v, true))); }
    round_sg, "Round Study Subgraph to Tick Size", 0, |s, i| { s.set(0, s.round(s.src(0)[i], true)); }
    stix, "STIX", 0, |s, i| {
        let (a, d) = (s.b.c[i], s.sc.study(s.int(0), 4).or_else(|| s.sc.study(s.int(0), 1)).map_or(f64::NAN, |d| d[i]));
        let v = 100.0 * over(a, a + d);
        let p = Some(was(s.o(0), i)).filter(|p| !p.is_nan()).unwrap_or(0.0);
        s.set(0, if d.is_nan() { f64::NAN } else if a == 0.0 || d == 0.0 { p } else { 0.09 * v + 0.91 * p });
    }
    span_a, "Senkou Span A", 0, |s, i| { let m = |n: usize| (hh(s.b.h, i, n) + ll(s.b.l, i, n)) / 2.0; s.set(0, (m(s.n(1)) + m(s.n(2))) / 2.0); s.sc.shift(0, 26); }
    span_ab, "Senkou Span A & B", 0, |s, i| {
        let m = |n: usize| (hh(s.src(0), i, n) + ll(s.src(4), i, n)) / 2.0;
        s.sets(&[(0, (m(s.n(2)) + m(s.n(3))) / 2.0), (1, m(s.n(1)))]);
        for k in 0..2 { s.sc.shift(k, 26); }
    }
    span_b, "Senkou Span B", 0, |s, i| { s.set(0, (hh(s.src(0), i, s.n(1)) + ll(s.src(2), i, s.n(1))) / 2.0); s.sc.shift(0, 26); }
    sidewinder, "Sidewinder", 2, |s, i| {
        let c = s.b.c;
        s.x(0)[i] = ta::linreg(c, i, s.n(0));
        s.ma(0, c, s.x(1), s.n(1));
        if i < 2 { return; }
        let per = if s.f(6) != 0.0 && s.f(6) != 1.0 { s.f(6) } else { s.tick() };
        let angle = |a: &[f64]| if i < 2 || a[i - 2].is_nan() { 0.0 } else { ((a[i] - (a[i - 1] + a[i - 2]) / 2.0) / per).atan().to_degrees() };
        let (l, e) = (angle(s.x(0)), angle(s.x(1)));
        let sum = l + e;
        let state = if e.abs() >= 15.0 && sum.abs() >= s.f(3) { 2.0 * sum.signum() } else if (e > 5.0 && l > 0.0 && sum >= s.f(4)) || (e < 5.0 && l < 0.0 && sum <= -s.f(4)) { sum.signum() } else { 0.0 };
        s.sets(&[(0, s.f(5)), (1, -s.f(5)), (2, 0.0), (3, state), (7, e)]);
        let (normal, strong, _) = s.sc.look(if state < 0.0 { 1 } else { 0 });
        for k in 0..2 { s.color(k, if state == 0.0 { s.own(2) } else if state.abs() > 1.0 { strong } else { normal }); }
    }
    sma_1, "Simple Moving Average", 0, |s, _i| { s.ma(2, s.b.c, s.o(0), s.n(0)); }
    sine, "Sine Wave Weighted Moving Average", 0, |s, i| { s.set(0, if i < 5 { f64::NAN } else { crate::t3::weighted(s.src(0), i, 5, |k| ((k + 1) as f64 * std::f64::consts::PI / 6.0).sin()) }); }
    square9, "Square of 9", 0, |s, i| {
        for k in 0..4 { s.o(k)[i] = f64::NAN; }
        if !s.sc.is_last_bar() { return; }
        let mul = if s.f(6) == 0.0 { 1.0 } else { s.f(6) };
        let from = (0..=i).rev().take_while(|k| s.date(i) - s.date(*k) < s.int(0).max(1) as i64).last().unwrap_or(i);
        let root = if s.f(2) > 0.0 { s.f(2) } else { s.b.c[i] * mul }.max(0.0).sqrt();
        let (deg, level) = (s.f(3), s.f(4).round());
        let at = |d: f64| (root + d / 180.0).powi(2) / mul;
        let mut turn = 0.0;
        for k in from..=i {
            if s.yes(5) && deg > 0.0 { while s.b.c[k] > at(turn + deg) { turn += deg; } while s.b.c[k] < at(turn - deg) && root + (turn - deg) / 180.0 > 0.0 { turn -= deg; } }
            for (o, v) in [(0, at(0.0)), (1, at(turn + level * deg)), (2, at(turn - level * deg))] { s.o(o)[k] = v; }
            if s.yes(5) { s.o(3)[k] = at(turn); }
        }
    }
    squeeze_i2, "Squeeze Indicator 2", 4, |s, i| {
        let (a, b, n) = (s.b.c, &s.b, s.n(6));
        let mid = (hh(b.h, i, n) + ll(b.l, i, n)) / 2.0;
        let m = s.ma(s.int(5), a, s.x(0), s.n(1));
        s.x(1)[i] = if m.is_nan() { 0.0 } else { b.o[i] - (mid + m) / 2.0 };
        let v = ta::linreg(s.x(1), i, n);
        s.set(0, v);
        let (up, down, p) = (s.sc.look(2), s.sc.look(3), was(s.o(0), i));
        s.color(0, if v < 0.0 && v < p { down.0 } else if v <= 0.0 && v > p { down.1 } else if v > 0.0 && v > p { up.0 } else if v >= 0.0 && v < p { up.1 } else { s.sc.look(0).0 });
        let q = s.n(2);
        s.x(2)[i] = s.tr();
        let quiet = ta::stddev(b.c, i, q) * s.f(4) < s.ma(6, s.x(2), s.x(3), q) * s.f(3);
        s.sets(&[(1, 0.0), (2, 0.0), (3, 0.0), (6, if quiet { 0.0 } else { 1.0 })]);
        for k in [1, 6] { s.color(k, if quiet { RED } else { GREEN }); }
    }
    sd, "Standard Deviation", 0, |s, i| { s.set(0, ta::stddev(s.src(0), i, s.n(1))); }
    sd_bands, "Standard Deviation Bands", 0, |s, i| {
        for (k, sign) in [(0, 1.0), (1, -1.0)] { let (a, n) = (s.src(k), s.n(3)); let m = s.ma(s.int(6), a, s.o(2 + k), n); s.set(k, m + sign * s.f(5) * ta::stddev(a, i, n)); }
    }
    se, "Standard Error", 0, |s, i| { s.set(0, std_error(s.b.c, i, s.n(0))); }
    se_bands, "Standard Error Bands", 0, |s, i| { let (a, n) = (s.src(0), s.n(2)); let (m, d) = (ta::linreg(a, i, n), s.f(3) * std_error(a, i, n)); s.sets(&[(0, m + d), (1, m), (2, m - d)]); }
    starc, "Starc Bands", 2, |s, i| {
        let m = s.ma(s.int(7), s.src(0), s.o(0), s.n(3));
        s.x(0)[i] = s.tr();
        let r = s.ma(s.int(8), s.x(0), s.x(1), s.n(4));
        s.sets(&[(1, m + r * s.f(5)), (2, m - r * s.f(6))]);
    }
    sto_fast, "Stochastic - Fast", 1, |s, _i| { kd(&s, false); }
    sto_slow, "Stochastic - Slow", 1, |s, _i| { kd(&s, true); }
    sto_pct, "Stochastic - Percentile", 0, |s, i| {
        let (a, n) = (s.src(0), s.n(1));
        s.set(0, if i + 1 < n || n < 2 { f64::NAN } else { 100.0 * a[i + 1 - n..=i].iter().filter(|v| **v < a[i]).count() as f64 / (n - 1) as f64 });
        s.ma(2, s.o(0), s.o(1), s.n(2));
        s.sets(&[(2, s.f(3)), (3, s.f(4))]);
    }
    sto_cross, "Stochastic Crossover System", 3, |s, i| {
        let b = &s.b;
        s.x(0)[i] = stoch(&s, b.h, b.l, b.c, s.n(0));
        s.ma(2, s.x(0), s.x(1), s.n(1));
        s.ma(2, s.x(1), s.x(2), s.n(2));
        let (k, d) = (s.x(1), s.x(2));
        let c = crate::t3::cross(k, d, i);
        let (up, down) = (c == 1, c == -1);
        marks(&s, up && (!s.yes(5) || k[i] < s.f(4)), down && (!s.yes(5) || k[i] > s.f(3)), (b.h[i] - b.l[i]) * s.f(6) / 100.0);
    }
    smi, "Stochastic Momentum Indicator", 6, |s, i| {
        let (b, n, d) = (&s.b, s.n(3), s.n(2));
        let (h, l) = (hh(b.h, i, n), ll(b.l, i, n));
        (s.x(0)[i], s.x(1)[i]) = (b.c[i] - (h + l) / 2.0, h - l);
        for (a, m) in [(0, 2), (1, 4)] { s.ma(0, s.x(a), s.x(m), d); s.ma(0, s.x(m), s.x(m + 1), d); }
        s.set(0, if s.x(5)[i] != 0.0 { 200.0 * over(s.x(3)[i], s.x(5)[i]) } else if i > 0 && s.o(0)[i - 1].is_finite() { s.o(0)[i - 1] } else { 0.0 });
        s.ma(0, s.o(0), s.o(1), s.n(4));
        s.sets(&[(2, s.f(0)), (3, s.f(1))]);
        if i < n.max(d) { s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, f64::NAN), (3, f64::NAN)]); }
    }
    sto_rsi, "Stochastic RSI", 5, |s, i| {
        let r = rsi(&s, s.b.c, s.n(0), s.int(1), 0);
        s.x(4)[i] = if r.is_nan() { 50.0 } else { r };
        if i == 0 { return; }
        let n = if s.n(2) == 1 { s.n(0) } else { s.n(2) };
        let (h, l) = (hh(s.x(4), i, n), ll(s.x(4), i, n));
        s.set(0, if h > l { (s.x(4)[i] - l) / (h - l) } else if i > 0 { s.o(0)[i - 1] } else { 0.0 });
    }
    angle, "Study Angle", 1, |s, i| {
        let (a, n) = (s.src(0), s.n(1));
        s.x(0)[i] = if s.new_day() { i as f64 } else { s.x(0)[i - 1] };
        let skip = i < n || s.yes(3) && i - n < s.x(0)[i] as usize;
        let per = if s.f(2) == 0.0 { 0.01 } else { s.f(2) };
        s.sets(&[(0, if skip { 0.0 } else { ((a[i] - a[i - n]) / per).atan2(n as f64).to_degrees() }), (1, 0.0)]);
    }
    sg_text, "Study Subgraph Above/Below Bar as Text", 0, |s, i| {
        let v = s.sg(0).map_or(f64::NAN, |a| a[i]);
        s.set(0, v);
        let t = if v.is_nan() || v == 0.0 && !s.yes(3) { String::new() } else if v.fract() == 0.0 { format!("{v:.0}") } else { s.price(v) };
        let t = if s.int(6) == 1 { t.chars().map(String::from).collect::<Vec<_>>().join("\n") } else { t };
        let (gap, far, (c, _, size)) = (s.f(2) * s.tick(), s.int(5).unsigned_abs() * 256, s.sc.look(0));
        let (id, size) = (i as i32 + 1, size.max(8));
        match s.int(1) { 0 => s.sc.text(id, i, s.b.h[i] + gap, &t, c, size, 9 + far), 1 => s.sc.text(id, i, s.b.l[i] - gap, &t, c, size, 5 + far), 2 => s.sc.text_bar(id, i, 5.0, &t, c, size, 9 + far), _ => s.sc.text_bar(id, i, 95.0, &t, c, size, 5 + far) }
    }
    sg_abs, "Study Subgraph Absolute Value", 0, |s, i| { s.set(0, s.src(0)[i].abs()); }
    sg_add, "Study Subgraph Add", 0, |s, i| { let v = s.src(0)[i]; s.set(0, shown(if v == 0.0 && !s.yes(3) { v } else { v + s.f(1) }, s.yes(2))); }
    sg_sub, "Study Subgraph Subtract", 0, |s, i| { let v = s.src(0)[i]; s.set(0, shown(if v == 0.0 && !s.yes(3) { v } else { v - s.f(1) }, s.yes(2))); }
    sg_mul, "Study Subgraph Multiply", 0, |s, i| { s.set(0, shown(s.src(0)[i] * s.f(1), s.yes(2))); }
    sg_div, "Study Subgraph Divide", 0, |s, i| { s.set(0, shown(over(s.src(0)[i], s.f(1)), s.yes(2))); }
    sg_inv, "Study Subgraph Invert", 0, |s, i| { let v = s.src(0)[i]; s.set(0, shown(if v == 0.0 { f64::NAN } else { 1.0 / v }, s.yes(1)));  }
    sg_money, "Study Subgraph as Currency Value", 0, |s, i| { s.set(0, (s.src(0)[i] / s.tick()).round() * s.sc.point_value() * s.tick()); }
    sg_ticks, "Study Subgraph in Ticks", 0, |s, i| { s.set(0, (s.src(0)[i] / s.tick()).round()); }
    sg_ref, "Study Subgraph Reference", 0, |s, i| { s.set(0, shown(s.sg(0).map_or(f64::NAN, |a| a[i]), s.yes(1))); }
    sg_refs, "Study Subgraphs Reference", 0, |s, i| { for k in 0..2 { s.set(k, shown(s.sg(k).map_or(f64::NAN, |a| a[i]), s.yes(2))); } }
    sg_day, "Study Subgraph Daily High Low", 0, |s, i| {
        let Some(a) = s.sg(0) else { return };
        let (h, l) = if i == 0 || s.new_day() { (0.0, 0.0) } else { (s.o(0)[i - 1], s.o(1)[i - 1]) };
        let (h, l) = (if h.is_nan() { 0.0 } else { h }, if l.is_nan() { 0.0 } else { l });
        s.sets(&[(0, if h == 0.0 || h < a[i] { a[i] } else { h }), (1, if l == 0.0 || l > a[i] { a[i] } else { l })]);
    }
    sg_back, "Study Subgraph Reverse Order", 0, |s, i| {
        s.set(0, f64::NAN);
        if s.sc.is_last_bar() { let (a, o) = (s.src(0), s.o(0)); for k in 0..=i { o[k] = shown(a[i - k], s.yes(1)); } }
    }
    sg_sd, "Study Subgraph Standard Deviation", 0, |s, i| { let a = s.src(0); let d = s.f(2) * ta::stddev(a, i, s.n(1)); s.sets(&[(0, a[i] + d), (1, a[i] - d)]); }
    sgs_add, "Study Subgraphs Add", 0, |s, _i| { two(&s, 0, 1, 2, 3, s.yes(4), |a, b| a + b); }
    sgs_sub, "Study Subgraphs Subtract/Difference", 0, |s, _i| { two(&s, 5, 6, 7, 9, s.yes(10), |a, b| a - b); }
    sgs_mul, "Study Subgraphs Multiply", 0, |s, _i| { two(&s, 0, 1, 2, 3, true, |a, b| a * b); }
    sgs_div, "Study Subgraphs Divide/Ratio", 0, |s, _i| { two(&s, 0, 1, 2, 3, true, over); }
    sgs_avg, "Study Subgraphs Average", 0, |s, i| { s.set(0, match (s.sg(7), s.sg(8)) { (Some(a), Some(b)) => (a[i] + b[i]) / 2.0, _ => f64::NAN }); }
    sgs_many, "Study Subgraphs Average - Multiple", 0, |s, i| {
        let v: Vec<f64> = (0..20).filter(|k| s.yes(2 * k)).filter_map(|k| s.sg(2 * k + 1)).map(|a| a[i]).filter(|v| *v != 0.0 && v.is_finite()).collect();
        s.set(0, if v.is_empty() { f64::NAN } else { v.iter().sum::<f64>() / v.len() as f64 });
    }
    summation, "Summation", 0, |s, i| { s.set(0, single(s.src(0)[i] + if i > 0 { s.o(0)[i - 1] } else { 0.0 })); }
    sum_n, "Summation - Periodic", 0, |s, i| { s.set(0, shown(ta::sum(s.src(0), i, s.n(1)), s.yes(2))); }
    sum_sg, "Summation of Study Subgraph - Periodic", 0, |s, i| { let Some(a) = s.sg(1) else { return }; let n = s.n(0).min(i + 1); s.set(0, a[i + 1 - n..=i].iter().filter(|v| v.is_finite()).sum()); }
    smoother, "Super Smoother Filter", 0, |s, i| {
        poles(s.src(0), s.o(0), i, s.f(1).max(2.0), s.int(2) != 0);
    }
    supertrend, "SuperTrend", 4, |s, i| {
        let (p, c) = (s.src(0)[i], s.b.c);
        let r = range_avg(&s, s.int(3), s.n(2), 0, s.o(3));
        let (bu, bl) = (p + s.f(1) * r, p - s.f(1) * r);
        let (ou, ol, pb, p) = (was(s.o(6), i), was(s.o(7), i), was(s.o(5), i), was(s.o(0), i));
        let u = if ou.is_nan() || bu < ou || c[i - 1] > ou { bu } else { ou };
        let l = if ol.is_nan() || bl > ol || c[i - 1] < ol { if pb.is_nan() { bl } else { pb } } else { ol };
        let v = if i == 0 { u } else if p == ou && c[i] < u { u } else if p == ou && c[i] > u { l } else if p == ol && c[i] > l { l } else if p == ol && c[i] < l { u } else { p };
        s.sets(&[(0, v), (2, s.x(0)[i]), (4, bu), (5, bl), (6, u), (7, l)]);
        s.sc.second(0, i, v != u);
    }
    supertrend_stop, "SuperTrend Stop", 6, |s, i| {
        let b = &s.b;
        let n = s.n(2).min(i + 1);
        let mut v: Vec<f64> = (0..n).map(|k| (b.h[i - k] + b.l[i - k]) / 2.0).collect();
        v.sort_by(f64::total_cmp);
        let m = (v[n / 2] + v[(n - 1) / 2]) / 2.0;
        range_avg(&s, if s.int(3) == 7 { 2 } else { s.int(3) }, s.n(1), 0, s.x(4));
        if i == 0 { s.x(5)[0] = 1.0; return s.set(0, b.c[0]); }
        let r = s.f(0) * s.x(4)[i - 1];
        let r = if r.is_nan() { 0.0 } else { r };
        let (old, dir) = (s.o(0)[i - 1], s.x(5)[i - 1]);
        let now = if b.c[i] > old { 1.0 } else if b.c[i] < old { -1.0 } else { dir };
        let new = m - now * r;
        s.set(0, if b.c[i] == old { old } else if now != dir { new } else if now > 0.0 { new.max(old) } else { new.min(old) });
        s.x(5)[i] = now;
        s.tint(0, now > 0.0);
    }
    swings, "Swing High And Low", 6, |s, i| {
        let (b, n) = (&s.b, s.n(1));
        s.sets(&[(0, 0.0), (1, 0.0)]);
        if i < 2 * n { return; }
        let m = i - n;
        let gap = (b.h[m] - b.l[m]) * s.f(0) / 100.0;
        let near = |f: &dyn Fn(usize) -> bool| (1..=n).all(|k| f(m - k) && f(m + k));
        let high = if s.yes(2) { near(&|k| b.h[k] <= b.h[m]) } else { near(&|k| b.h[k] < b.h[m]) };
        let low = if s.yes(2) { near(&|k| b.l[k] >= b.l[m]) } else { near(&|k| b.l[k] > b.l[m]) };
        (s.o(0)[m], s.o(1)[m]) = (if high { b.h[m] + gap } else { 0.0 }, if low { b.l[m] - gap } else { 0.0 });
        if s.yes(3) {
            s.rays(0, m, if high { b.h[m] + gap } else { f64::NAN }, (2, false), false, "");
            s.rays(3, m, if low { b.l[m] - gap } else { f64::NAN }, (2, true), false, "");
        }
    }
    syn_vix, "Synthetic VIX", 0, |s, i| { let h = hh(s.b.c, i, s.n(0)); s.set(0, 100.0 * over(h - s.b.l[i], h)); }
    t3, "T3", 6, |s, i| {
        let (v, n) = (s.f(2), s.n(1));
        let mut a: &[f64] = s.src(0);
        for k in 0..6 { s.ma(0, a, s.x(k), n); a = s.x(k); }
        let e = |k: usize| s.x(k)[i];
        if i + 1 < n { return s.set(0, f64::NAN); }
        s.set(0, -v.powi(3) * e(5) + (3.0 * v * v + 3.0 * v.powi(3)) * e(4) - (6.0 * v * v + 3.0 * v + 3.0 * v.powi(3)) * e(3) + (1.0 + 3.0 * v + v.powi(3) + 3.0 * v * v) * e(2));
    }
    trix, "TRIX", 3, |s, i| {
        let mut a: &[f64] = s.src(0);
        for k in 0..3 { s.ma(0, a, s.x(k), s.n(2)); a = s.x(k); }
        s.set(0, if i < (s.n(2) - 1) * 3 + 1 { f64::NAN } else { 100.0 * over(a[i] - a[i - 1], a[i - 1]) });
    }
    tenkan, "Tenkan-Sen", 0, |s, i| { s.set(0, (hh(s.src(1), i, s.n(0)) + ll(s.src(2), i, s.n(0))) / 2.0); }
    tsf, "Time Series Forecast", 0, |s, i| { s.set(0, ta::linreg_at(s.src(0), i, s.n(1), 1.0)); }
    tdi, "Traders Dynamic Index", 4, |s, i| {
        s.set(0, rsi(&s, s.src(4), s.n(3), 2, 0));
        let (r, n) = (s.o(0), s.n(5));
        s.ma(s.int(7), r, s.o(4), s.n(6));
        s.ma(s.int(9), r, s.o(5), s.n(8));
        let (m, d) = (s.ma(2, r, s.o(2), n), 1.6185 * ta::stddev(r, i, n));
        s.sets(&[(1, m + d), (3, m - d)]);
    }
    true_avg, "True Bar Average", 0, |s, i| {
        let v = s.sc.vap(i);
        s.set(0, if v.is_empty() { f64::NAN } else { v.iter().map(|l| l.px as f64).sum::<f64>() / v.len() as f64 * s.tick() });
    }
    true_range, "True Range", 0, |s, _i| { s.set(0, shown(s.tr(), false)); }
    tsi, "True Strength Index", 6, |s, i| {
        let a = s.src(0);
        let d = if i > 0 { a[i] - a[i - 1] } else { 0.0 };
        (s.x(0)[i], s.x(1)[i]) = (d, d.abs());
        let ty = s.int(7);
        for (k, o) in [(0, 2), (1, 4)] { s.ma(ty, s.x(k), s.x(o), s.n(3)); s.ma(ty, s.x(o), s.x(o + 1), s.n(4)); }
        let (l, sh, sg) = (s.n(3), s.n(4), s.n(6));
        s.set(0, if i + 2 < l + sh { f64::NAN } else { s.f(5) * over(s.x(3)[i], s.x(5)[i]) });
        let g = s.ma(ty, s.o(0), s.o(1), sg);
        if i + 3 < l + sh + sg { s.set(1, f64::NAN); }
        s.set(2, if i < l + sh + sg { f64::NAN } else { s.o(0)[i] - g });
    }
    turbo, "Turbo MACD", 2, |s, i| {
        let a = s.src(0);
        let m = s.n(2).max(s.n(5)).saturating_sub(2);
        if i < m { return s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, f64::NAN)]); }
        for (k, len, dev, reference) in [(0, s.f(1), s.n(2), s.f(3)), (1, s.f(4), s.n(5), s.f(6))] {
            let w = 2.0 / (len + 1.0) * over(ta::stddev(a, i, dev), reference);
            s.x(k)[i] = if i == m { a[i] } else { w * a[i] + (1.0 - w) * s.x(k)[i - 1] };
        }
        let ravi = s.x(1)[i] - s.x(0)[i];
        let k = 2.0 / (s.f(7).max(1.0) + 1.0);
        s.sets(&[(0, ravi), (2, 0.0), (1, if i == m { ravi } else { ravi - (k * ravi + (1.0 - k) * s.o(0)[i - 1]) })]);
    }
    ultimate, "Ultimate Oscillator", 2, |s, i| {
        let b = &s.b;
        let p = if i > 0 { b.c[i - 1] } else { b.o[0] };
        (s.x(0)[i], s.x(1)[i]) = (b.c[i] - b.l[i].min(p), b.h[i].max(p) - b.l[i].min(p));
        let part = |n: usize| { let n = n.min(i + 1); over(ta::sum(s.x(0), i, n), ta::sum(s.x(1), i, n)) };
        s.set(0, if i < s.n(3).max(s.n(4)).max(s.n(5)) { f64::NAN } else { 100.0 * (4.0 * part(s.n(3)) + 2.0 * part(s.n(4)) + part(s.n(5))) / 7.0 });
    }
    value_chart, "Value Chart", 2, |s, i| {
        let (b, n) = (&s.b, s.n(0));
        s.x(0)[i] = (b.h[i] + b.l[i]) / 2.0;
        s.x(1)[i] = s.tr();
        let m = ta::sum(s.x(0), i, n) / n.min(i + 1) as f64;
        let unit = if n > 7 {
            let q = (n as f64 / 5.0).round() as usize;
            let r = |k: usize| if i >= k * q { let z = i - k * q;
            let w = hh(b.h, if k == 1 { z.saturating_sub(1) } else { z }, q) - ll(b.l, z, q); if w == 0.0 && q == 1 && z > 0 { (b.c[z] - b.c[z - 1]).abs() } else { w } } else { 0.0 };
            (0..5).map(r).sum::<f64>() / 25.0
        } else { ta::sum(s.x(1), i, 5) / 5f64.min((i + 1) as f64) / 5.0 };
        for (k, p) in [b.o[i], b.h[i], b.l[i], b.c[i]].into_iter().enumerate() { s.set(k, over(p - m, unit)); }
    }
    value_levels, "Value Chart Levels", 0, |s, _i| { s.sets(&[(0, s.f(1)), (1, s.f(2)), (2, 0.0), (3, -s.f(1)), (4, -s.f(2))]); }
    vhf, "Vertical Horizontal Filter", 1, |s, i| { let (a, n) = (s.src(0), s.n(3)); s.x(0)[i] = if i > 0 { (a[i] - a[i - 1]).abs() } else { 0.0 }; s.set(0, if i < n { f64::NAN } else { over(hh(a, i, n) - ll(a, i, n), ta::sum(s.x(0), i, n)) }); }
    vol_chaikin, "Volatility - Chaikin's", 2, |s, i| { s.x(0)[i] = s.b.h[i] - s.b.l[i]; let e = s.ma(0, s.x(0), s.x(1), s.n(3)); let p = back(s.x(1), i, s.n(3)); s.set(0, if i < s.n(3) + 4 { f64::NAN } else { 100.0 * (e - p) / if p == 0.0 { f64::NAN } else { p } }); }
    vol_hist, "Volatility - Historical", 1, |s, i| {
        let (a, n) = (s.src(0), s.n(2));
        s.x(0)[i] = if i > 0 && a[i] > 0.0 && a[i - 1] > 0.0 { (a[i] / a[i - 1]).ln() } else { 0.0 };
        let q = n as f64;
        s.set(0, if n < 2 || i < n { f64::NAN } else { 100.0 * ta::stddev(s.x(0), i, n) * (q / (q - 1.0) * s.f(3)).sqrt() });
    }
    vol_trend, "Volatility Trend Indicator", 3, |s, i| {
        let a = s.src(4);
        s.x(0)[i] = s.tr();
        let r = s.ma(s.int(1), s.x(0), s.x(1), s.n(0));
        let r = if r.is_nan() { s.x(0)[i] } else { r };
        let up = a[i] > if i > 0 { s.o(0)[i - 1] } else { f64::MIN };
        s.x(2)[i] = if up { 1.0 } else { -1.0 };
        let same = i > 1 && s.x(2)[i - 1] == s.x(2)[i];
        let n = if same { (s.o(4)[i - 1] + 1.0).min(s.f(3)) } else { 1.0 };
        let start = i + 1 < s.n(0).max(2);
        s.sets(&[(0, if start { f64::NAN } else { (if up { hh(a, i, n as usize) - s.f(2) * r } else { ll(a, i, n as usize) + s.f(2) * r }) as f32 as f64 }), (4, n)]);
        s.tint(0, up);
    }
    vzo, "Volume Zone Oscillator", 2, |s, i| {
        for (k, no) in [(0, 2), (1, 3), (2, 4), (4, 5), (5, 6), (6, 7)] { s.set(k, s.f(no)); }
        s.x(0)[i] = if i > 0 && s.b.c[i] <= s.b.c[i - 1] { -s.b.v[i] } else { s.b.v[i] };
        let v = s.ma(0, s.x(0), s.x(1), s.n(1));
        s.sets(&[(3, 0.0), (7, 100.0 * over(v, s.ma(0, s.b.v, s.o(8), s.n(1))))]);
    }
    vortex, "Vortex", 3, |s, i| {
        let b = &s.b;
        (s.x(0)[i], s.x(1)[i], s.x(2)[i]) = if i == 0 { (0.0, 0.0, s.tr()) } else { ((b.h[i] - b.l[i - 1]).abs(), (b.l[i] - b.h[i - 1]).abs(), s.tr()) };
        let r = ta::sum(s.x(2), i, s.n(1));
        for k in 0..2 { s.set(k, over(ta::sum(s.x(k), i, s.n(1)), r)); }
    }
    wave_trend, "Wave Trend Oscillator", 4, |s, i| {
        let (a, t) = (s.src(0), s.int(1));
        let m = s.ma(t, a, s.x(0), s.n(3));
        s.x(1)[i] = if m.is_nan() { 0.0 } else { (a[i] - m).abs() };
        let d = s.ma(t, s.x(1), s.x(2), s.n(3));
        s.x(3)[i] = if m.is_nan() { 0.0 } else { over(a[i] - m, 0.015 * d) };
        s.ma(t, s.x(3), s.o(0), s.n(4));
        let g = s.ma(s.int(2), s.o(0), s.o(1), 4);
        s.sets(&[(2, s.o(0)[i] - g), (3, s.f(5)), (4, s.f(6)), (5, s.f(7)), (6, s.f(8))]);
    }
    wavg_osc, "Weighted Average Oscillator", 2, |s, _i| { let a = s.src(0); let l = s.ma(3, a, s.x(0), s.n(3)); s.set(0, s.ma(3, a, s.x(1), s.n(4)) - l); }
    wide_bar, "Wide Range Bar", 2, |s, i| {
        s.x(0)[i] = s.tr();
        s.ma(s.int(6), s.x(0), s.x(1), s.n(5));
        let on = match s.int(3) { 0 => wide(&s, s.n(0), s.yes(1), None), 1 => i >= s.n(2) && wide(&s, s.n(2), false, Some(s.n(4))), _ => i >= s.n(5) && s.b.h[i] - s.b.l[i] > was(s.x(1), i) };
        s.set(0, on as i32 as f64);
        s.sc.second(0, i, false);
        if on && s.int(3) == 1 { for k in 1..s.n(4).min(i + 1) { s.o(0)[i - k] = 1.0; s.sc.second(0, i - k, true); } }
    }
    williams, "Williams %R", 0, |s, i| { let (h, l) = (hh(s.src(5), i, s.n(3)), ll(s.src(6), i, s.n(3))); s.set(0, if i < s.n(3) { f64::NAN } else { 100.0 * over(h - s.src(7)[i], h - l) * if s.yes(4) { -1.0 } else { 1.0 } }); }
    woodies, "Woodies CCI Trend", 3, |s, i| {
        let v = cci(s.src(4), i, s.n(2));
        let v = if v.is_nan() { 0.0 } else { v };
        s.set(0, v);
        let old = if i > 0 { s.x(0)[i - 1] } else { 0.0 };
        s.x(0)[i] = if v > 0.0 { old.max(0.0) + 1.0 } else if v < 0.0 { old.min(0.0) - 1.0 } else { 0.0 };
        let (run, n, lvl, c) = (s.x(0)[i], s.f(0), s.f(3), s.o(0));
        let last = if i > 0 { s.x(1)[i - 1] } else { 0.0 };
        let seen = |sign: f64| (0..s.n(0).min(i + 1)).any(|k| sign * c[i - k] > lvl);
        let up = v > 0.0 && (last > 0.0 || run >= n && seen(1.0));
        let down = v < 0.0 && (last < 0.0 || run <= -n && seen(-1.0));
        s.x(1)[i] = if up { 1.0 } else if down { -1.0 } else { last };
        let neutral = !up && !down && run.abs() >= s.f(1);
        s.sets(&[(1, if down { v } else { 0.0 }), (2, if neutral { v } else { 0.0 }), (3, if up { v } else { 0.0 }), (4, lvl), (5, -lvl), (8, if up { 3.0 } else if down { 1.0 } else { 2.0 })]);
        let old = if i > 0 { s.x(2)[i - 1] } else { 0.0 };
        s.x(2)[i] = if i < 2 { 0.0 } else if c[i - 1] > c[i - 2] && v < c[i - 1] || old < 0.0 && v <= c[i - 1] { -1.0 } else if c[i - 1] < c[i - 2] && v > c[i - 1] || old > 0.0 && v >= c[i - 1] { 1.0 } else { 0.0 };
        let z = s.x(2)[i];
        s.set(9, if z * v > 0.0 { 200.0 * z } else { 0.0 });
        s.sc.second(9, i, z > 0.0);
    }
    woodies_old, "Woodies CCI Trend - Old", 7, |s, i| {
        let v = cci(s.data(7), i, s.n(2));
        let v = if v.is_nan() { 0.0 } else { v };
        let start = (2 * s.n(2)).saturating_sub(1).max(1);
        if i < start { s.x(0)[i] = -2.0; return s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, 0.0), (3, 0.0), (4, 0.0), (5, v)]); }
        let [mut ud, mut gp, mut gn, mut pb, mut nb, mut up, mut dn] = [0, 1, 2, 3, 4, 5, 6].map(|k| s.x(k)[i - 1]);
        let (alt, n, inter, fix, warn) = (s.int(1), s.f(3), s.f(4), s.f(5), s.yes(0));
        if v > 0.0 {
            if alt == 4 && inter <= up + 1.0 { dn = 0.0; }
            if ud <= 0.0 {
                if gp == 0.0 { (gp, up, dn, nb) = (1.0, 1.0, 0.0, 0.0); if alt == 4 && inter == 1.0 { ud = 0.0; } }
                else { up += 1.0; if up == n { dn = 0.0; } if alt == 4 && inter <= up { ud = 0.0; } }
            } else if ud >= 2.0 {
                if gn == 1.0 { pb += 1.0; if pb >= 2.0 { gn = 0.0; dn = 0.0; } } else { up += 1.0; }
            }
        }
        if v < 0.0 {
            if alt == 4 && inter <= dn + 1.0 { up = 0.0; }
            if ud >= 0.0 {
                if gn == 0.0 { (gn, dn, up, pb) = (1.0, 1.0, 0.0, 0.0); if alt == 4 && inter == 1.0 { ud = 0.0; } }
                else { dn += 1.0; if dn == n { up = 0.0; } if alt == 4 && inter <= dn { ud = 0.0; } }
            } else if ud <= -2.0 {
                if gp == 1.0 { nb += 1.0; if nb >= 2.0 { gp = 0.0; up = 0.0; } } else { dn += 1.0; }
            }
        }
        let next = warn && (up == n - 1.0 && (ud <= -2.0 || ud == 0.0 && alt == 4) || dn == n - 1.0 && (ud >= 2.0 || ud == 0.0 && alt == 4));
        if up >= n { ud = 2.0; }
        if dn >= n { ud = -2.0; }
        for (k, x) in [ud, gp, gn, pb, nb, up, dn].into_iter().enumerate() { s.x(k)[i] = x; }
        let mut below = 0.0;
        let c = if next {
            if alt == 1 { if fix == 0.0 { below = v / 2.0; } 0 } else { 2 }
        } else if ud == 0.0 && alt == 4 { 3 }
        else if ud >= 2.0 { if alt == 0 || v >= 0.0 { 0 } else if alt == 1 { 2 } else if alt == 2 || alt == 4 { 3 } else { 0 } }
        else if ud <= -2.0 { if alt == 0 || v <= 0.0 { 1 } else { 3 } }
        else { 0 };
        s.sets(&[(0, if fix != 0.0 { fix / 1000.0 } else { v }), (1, below), (2, c as f64 + 1.0), (3, 0.0), (4, 0.0), (5, v)]);
        s.color(0, s.own([0, 1, 3, 4][c]));
    }
    woodies_ema, "Woodies EMA", 1, |s, i| {
        let e = s.ma(0, s.src(6), s.x(0), s.n(2));
        let d = e - back(s.x(0), i, s.n(0));
        s.sets(&[(0, if i < s.n(2) + s.n(0) { f64::NAN } else if s.f(4) == 0.0 { e } else { s.f(4) }), (1, 0.0)]);
        let (up, down, _) = s.sc.look(1);
        if d >= s.f(1) { s.color(0, up); } else if d <= -s.f(1) { s.color(0, down); } else { s.sc.second(0, i, false); }
    }
    woodies_zlr, "Woodies ZLR System", 1, |s, i| {
        s.sets(&[(0, 0.0), (1, 0.0)]);
        let of = |no: usize, sg: i32| s.sc.study(s.int(no), sg);
        let (Some(c), Some(trend), Some(hook), Some(side), Some(chop)) = (of(0, 1), of(0, 9), of(0, 10), of(1, 4), of(2, 3)) else { return };
        s.x(0)[i] = if chop[i].is_nan() { 0.0 } else { chop[i] };
        let m = s.ma(3, s.x(0), s.o(2), s.n(7));
        if i == 0 || side[i] == 0.0 { return; }
        let d = c[i] - c[i - 1];
        let long = trend[i] == 3.0 && d >= s.f(5) && (0.0..=s.f(6)).contains(&c[i]) && hook[i] > 0.0 && m >= s.f(8);
        let sell = trend[i] == 1.0 && d <= s.f(4) && c[i] >= s.f(3) && c[i] < 0.0 && hook[i] < 0.0 && m <= -s.f(8);
        s.sets(&[(0, if long { -200.0 } else { 0.0 }), (1, if sell { 200.0 } else { 0.0 })]);
        s.sc.text(i as i32 + 1, i, if long { -200.0 } else { 200.0 }, if long || sell { "ZLR" } else { "" }, s.own(sell as usize), 8, if long { 5 } else { 9 });
        if (long || sell) && s.sc.is_last_bar() && s.int(9) > 0 { s.sc.alert(if long { "Long Trade" } else { "Short Trade" }, s.int(9)); }
    }
    z_score, "Z-Score", 0, |s, i| { let (a, n) = (s.src(0), s.n(1)); s.set(0, if i + 1 < n.max(s.n(2)) { f64::NAN } else { over(a[i] - ta::sum(a, i, n) / n as f64, ta::stddev(a, i, s.n(2))) }); }
    zig, "Zig Zag", 10, |s, i| {
        for k in 1..9 { s.o(k)[i] = f64::NAN; }
        let Some(g) = zigzag(&s, s.yes(34), s.yes(27)) else { return };
        let (o, c) = (s.o(0), s.b.c);
        s.set(8, c[i] - o[g.from]);
        s.o(6)[g.from + 1..=g.to].fill((o[g.from] + o[g.to]) / 2.0);
        if s.int(0) > 0 || s.yes(29) { zig_volumes(&s, s.int(0).max(1), &g); }
        if s.yes(24) { s.o(2)[g.to] = o[g.to]; s.o(3)[g.to] = o[g.to] - o[g.from]; s.o(5)[g.to] = (g.to - g.from) as f64; for k in [2, 3, 5] { s.o(k)[g.from + 1..g.to].fill(f64::NAN); s.o(k)[g.to + 1..=i].fill(f64::NAN); } }
        let mode = s.int(3);
        let mut trend = if g.up { 1.0 } else { -1.0 };
        if let (true, Some(p)) = (mode >= 2, (s.x(5)[g.from] as usize).checked_sub(1)) {
            let vol = |a: usize, z: usize| (a + 1..=z).map(|k| zig_volume(&s, s.int(0).max(1), k)).sum::<f64>();
            if (mode == 3 || trend != s.x(6)[g.from]) && vol(g.from, g.to) < vol(p, g.from) { trend = -trend; }
        }
        s.x(6)[g.to] = trend;
        for k in g.from + 1..=g.to { s.sc.second(0, k, mode > 0 && trend < 0.0); }
        let last = s.sc.is_last_bar();
        if g.turned || last { if let Some(p) = (s.x(5)[g.from] as usize).checked_sub(1) { zig_text(&s, g.from as i32 + 1, p, g.from, !g.up); } }
        if last { zig_text(&s, -1, g.from, g.to, g.up); s.sc.text(g.to as i32 + 1, g.to, 0.0, "", 0, 8, 0); }
        if s.yes(36) { s.rays(7, g.from, o[g.from], (7, g.up), s.yes(38), ""); }
    }
    zig_vol, "Zig Zag Cumulative Volume", 6, |s, i| {
        s.set(4, f64::NAN);
        let Some(g) = zigzag(&s, s.yes(26), s.yes(27)) else { return };
        zig_volumes(&s, s.int(0) + 1, &g);
        for k in g.from + 1..=i { s.sc.second(4, k, if k <= g.to { !g.up } else { g.up }); }
    }
    volume, "Volume", 0, |s, i| { s.set(0, s.b.v[i]); }
    vol_per, "Volume / NumberTrades", 0, |s, i| { s.set(0, over(s.b.v[i], s.b.nt[i])); }
    vol_range, "Volume Bar Range Ratio", 0, |s, i| { let r = s.b.h[i] - s.b.l[i]; s.set(0, if r > 0.0 { s.b.v[i] / r } else if i > 0 { s.o(0)[i - 1] } else { 0.0 }); }
    vol_close, "Volume-Colored Based on Bar Closes", 0, |s, i| { s.set(0, s.b.v[i]); s.tint(0, step(s.b.c, i) >= 0.0); }
    vol_vol, "Volume-Colored Based on Volume", 0, |s, i| { s.set(0, s.b.v[i]); s.tint(0, step(s.b.v, i) >= 0.0); }
    vol_up, "Volume-Up", 0, |s, i| { let b = &s.b; let on = if s.int(0) == 0 { step(b.c, i) > 0.0 } else { b.c[i] > b.o[i] }; s.set(0, if on { b.v[i] } else { 0.0 }); }
    vol_down, "Volume-Down", 0, |s, i| { let b = &s.b; let on = if s.int(0) == 0 { step(b.c, i) < 0.0 } else { b.c[i] < b.o[i] }; s.set(0, if on { b.v[i] } else { 0.0 }); }
    vol_uptick, "UpTick Volume", 0, |s, _i| { s.set(0, s.inside(8)); }
    vol_downtick, "DownTick Volume", 0, |s, _i| { s.set(0, s.inside(9)); }
    trades_ask, "Number of Trades - Ask", 0, |s, _i| { s.set(0, s.inside(11)); }
    trades_bid, "Number of Trades - Bid", 0, |s, _i| { s.set(0, s.inside(10)); }
    updown_ratio, "Up/Down Volume Ratio", 1, |s, i| {
        let (u, d) = match s.int(1) { 0 => (s.inside(8), s.inside(9)), 1 => (s.b.av[i], s.b.bv[i]), _ => (s.inside(11), s.inside(10)) };
        s.x(0)[i] = 100.0 * over(u - d, u + d);
        s.ma(s.int(2), s.x(0), s.o(0), s.n(0));
        s.set(1, 0.0);
    }
}
fn std_error(a: &[f64], i: usize, n: usize) -> f64 {
    if n < 3 || i + 1 < n { return f64::NAN; }
    let (m, g) = (ta::linreg(a, i, n), ta::slope(a, i, n));
    ((0..n).map(|k| (a[i - k] - (m - g * k as f64)).powi(2)).sum::<f64>() / (n - 2) as f64).sqrt()
}
fn two(s: &St, a: usize, b: usize, off: usize, zeros: usize, always: bool, f: fn(f64, f64) -> f64) {
    let v = match (s.sg(a), s.sg(b)) {
        (Some(x), Some(y)) => { let (p, q) = (x[s.i], { let o = s.int(off) as i64; let k = s.i as i64 - if off == 7 { o.abs() } else { o };  if k >= 0 && (k as usize) < y.len() { y[k as usize] } else { f64::NAN } }); if always || p != 0.0 && q != 0.0 { f(p, q) } else { 0.0 } }
        _ => f64::NAN,
    };
    s.set(0, shown(v, s.yes(zeros)));
}
