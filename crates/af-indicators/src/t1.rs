use crate::tab::*;

pub fn put_bars(s: &St, p: [f64; 4]) {
    let (i, b) = (s.i, &s.b);
    let [o, h, l, c] = p;
    s.sets(&[(0, o), (1, h), (2, l), (3, c), (4, b.v[i]), (5, b.nt[i]), (6, (o + h + l + c) / 4.0), (7, (h + l + c) / 3.0), (8, (h + l) / 2.0), (9, b.bv[i]), (10, b.av[i])]);
}
pub fn dmi(s: &St, n: usize, nx: usize) -> (f64, f64, f64) {
    let (b, i) = (&s.b, s.i);
    let (u, d) = if i == 0 { (0.0, 0.0) } else { (b.h[i] - b.h[i - 1], b.l[i - 1] - b.l[i]) };
    s.x(0)[i] = if u > d && u > 0.0 { u } else { 0.0 };
    s.x(1)[i] = if d > u && d > 0.0 { d } else { 0.0 };
    s.x(2)[i] = s.tr();
    for k in 0..3 { ta::wilder(s.x(k), s.x(3 + k), i, n); }
    if s.x(3)[i].is_nan() { s.x(6)[i] = 0.0; s.x(7)[i] = f64::NAN; return (f64::NAN, f64::NAN, f64::NAN); }
    let (p, m) = (100.0 * over(s.x(3)[i], s.x(5)[i]), 100.0 * over(s.x(4)[i], s.x(5)[i]));
    s.x(6)[i] = 100.0 * over((p - m).abs(), p + m);
    if i + 1 >= n + nx { ta::wilder(s.x(6), s.x(7), i, nx); } else { s.x(7)[i] = f64::NAN; }
    (p, m, s.x(7)[i])
}
pub fn rsi(s: &St, a: &[f64], n: usize, kind: i32, k: usize) -> f64 {
    let i = s.i;
    let m = if i > 0 { a[i] - a[i - 1] } else { 0.0 };
    (s.x(k)[i], s.x(k + 1)[i]) = (m.max(0.0), (-m).max(0.0));
    let (u, d) = (s.ma(kind, s.x(k), s.x(k + 2), n), s.ma(kind, s.x(k + 1), s.x(k + 3), n));
    if (u + d).is_nan() { f64::NAN } else if d == 0.0 { 100.0 } else { 100.0 * u / (u + d) }
}
pub fn cci(a: &[f64], i: usize, n: usize) -> f64 {
    if i + 1 < n { return f64::NAN; }
    let (m, dev) = mean_dev(&a[i + 1 - n..=i], None, n);
    over(a[i] as f32 as f64 - m, 0.015 * dev)
}
fn mean_dev(a: &[f64], mean: Option<f64>, n: usize) -> (f64, f64) {
    let m = mean.map_or_else(|| a.iter().fold(0f32, |t, x| t + *x as f32) / n as f32, |m| m as f32);
    (m as f64, a.iter().map(|x| (*x as f32 - m).abs() as f64).sum::<f64>() / n as f64)
}
pub fn gravity(a: &[f64], i: usize, n: usize) -> f64 {
    let (u, d) = (0..n.min(i + 1)).fold((0.0, 0.0), |m, k| (m.0 + (k + 1) as f64 * a[i - k], m.1 + a[i - k]));
    (n as f64 + 1.0) / 2.0 - over(u, d)
}
fn awesome(s: &St, slow: usize, fast: usize, kind: i32) -> f64 {
    let m = s.data(8);
    s.ma(kind, m, s.x(1), fast) - s.ma(kind, m, s.x(0), slow)
}
fn diff_text(s: &St, top: bool, off: f64) {
    let (c1, c2, w) = s.sc.look(0);
    let (i, d) = (s.i, s.o(0)[s.i]);
    let y = if top { s.b.h[i] + off * s.tick() } else { s.b.l[i] - off * s.tick() };
    s.sc.text(i as i32 + 1, i, y, &format!("{d:.0}"), if d >= 0.0 { c1 } else { c2 }, w.max(8), if top { 1 | 8 } else { 1 | 4 });
}
#[allow(dead_code)]
fn bar_text(s: &St, top: bool, off: f64, t: &str, c: u32) {
    let y = if top { s.b.h[s.i] + off * s.tick() } else { s.b.l[s.i] - off * s.tick() };
    s.sc.text(s.i as i32 + 1, s.i, y, t, c, 8, if top { 1 | 8 } else { 1 | 4 });
}
#[allow(dead_code)]
fn vol_text(v: f64) -> String {
    if v.abs() >= 1e4 { format!("{:.1}K", v / 1e3) } else if v.fract().abs() > 1e-9 { format!("{v:.2}") } else { format!("{v:.0}") }
}

studies! {
    one_div, "1 Divided by Price", 0, |s, i| {
        let (b, q) = (&s.b, |v: f64| if v != 0.0 { 1.0 / v } else { 0.0 });
        s.sets(&[(0, q(b.o[i])), (1, q(b.l[i])), (2, q(b.h[i])), (3, q(b.c[i])), (4, b.v[i]), (5, b.nt[i]), (6, q((b.o[i] + b.h[i] + b.l[i] + b.c[i]) / 4.0)), (7, q((b.h[i] + b.l[i] + b.c[i]) / 3.0)), (8, q((b.h[i] + b.l[i]) / 2.0)), (9, b.bv[i]), (10, b.av[i])]);
    }
    three_ten, "3/10 Oscillator", 4, |s, i| {
        let a = s.src(0);
        let m = s.ma(2, a, s.x(0), s.n(1)) - s.ma(2, a, s.x(1), s.n(2));
        s.x(2)[i] = m;
        let avg = s.ma(2, s.x(2), s.x(3), s.n(3));
        let on = i >= s.n(3) + s.n(1).max(s.n(2));
        let g = |v: f64| if on { v } else { f64::NAN };
        s.sets(&[(0, g(m)), (1, g(avg)), (2, g(m - avg)), (3, g(0.0))]);
    }
    acdc, "AC/DC Histogram", 5, |s, i| {
        let a = s.src(0);
        s.x(2)[i] = s.ma(2, a, s.x(1), s.n(3)) - s.ma(2, a, s.x(0), s.n(2));
        let ac = s.x(2)[i] - s.ma(2, s.x(2), s.x(3), s.n(5));
        s.x(4)[i] = ac;
        let v = s.ma(2, s.x(4), s.o(0), s.n(4));
        if i < s.n(2).max(s.n(3)) + s.n(4) + s.n(5) { s.set(0, f64::NAN); } else { s.set(0, v); }
    }
    adx, "ADX", 8, |s, _i| { let a = dmi(&s, s.n(3), s.n(4)).2; s.set(0, a); }
    adxr, "ADXR", 9, |s, i| { s.x(8)[i] = dmi(&s, s.n(3), s.n(4)).2; s.set(0, (s.x(8)[i] + back(s.x(8), i, s.n(5) - 1)) / 2.0); }
    ad, "Accumulation/Distribution", 0, |s, i| {
        let (b, rv) = (&s.b, (s.b.h[i] - s.b.l[i]) * s.b.v[i]);
        s.set(0, if rv == 0.0 { if i > 0 { s.o(0)[i - 1] } else { 0.0 } } else { (2.0 * b.c[i] - b.h[i] - b.l[i]) / rv });
    }
    ad_williams, "Accumulation/Distribution (Williams)", 0, |s, i| {
        let b = &s.b;
        let v = if i == 0 { 0.0 } else { let p = b.c[i - 1]; s.o(0)[i - 1] + if b.c[i] > p { b.c[i] - b.l[i].min(p) } else if b.c[i] < p { b.c[i] - b.h[i].max(p) } else { 0.0 } };
        s.set(0, v);
    }
    ad_flow, "Accumulation/Distribution Flow", 1, |s, i| {
        let b = &s.b;
        let from = if s.yes(4) && i > 0 { b.c[i - 1] } else { b.o[i] };
        let prev = if i > 0 { s.x(0)[i - 1] } else { 0.0 };
        s.x(0)[i] = if i == 0 { 5000.0 } else if b.h[i] == b.l[i] { prev } else { single(single(single((b.c[i] - from) / (b.h[i] - b.l[i])) * b.v[i]) + prev) };
        s.ma(2, s.x(0), s.o(1), s.n(3));
        let on = i >= s.n(3);
        s.set(0, if on { s.x(0)[i] } else { f64::NAN });
        if !on { s.set(1, f64::NAN); }
    }
    arsi, "Adaptive RSI Moving Average With Smoothing", 8, |s, i| {
        let mut a: &[f64] = s.src(2);
        if s.yes(3) { s.ma(s.int(5), a, s.x(0), s.n(4)); if s.x(0)[i].is_nan() { s.x(0)[i] = a[i]; } a = s.x(0); }
        s.x(5)[i] = rsi(&s, a, s.n(0), s.int(1), 1);
        if s.x(5)[i].is_nan() { s.x(5)[i] = 50.0; }
        let r = if s.yes(6) { s.ma(s.int(8), s.x(5), s.x(6), s.n(7)) } else { s.x(5)[i] };
        let k = if r.is_nan() { 1.0 } else { (r / 100.0 - 0.5).abs() * 2.0 * s.f(9) };
        let p = if i > 0 { s.x(7)[i - 1] } else { a[i] };
        s.x(7)[i] = if i < s.n(0) { a[i] } else { p + k * (a[i] - p) };
        s.set(0, if i + 1 < s.n(0) { f64::NAN } else { s.x(7)[i] });
    }
    adl, "Advance Decline Line", 0, |s, i| { s.set(0, single(s.b.c[i] + if i == 0 || s.yes(1) && s.new_day() { 0.0 } else { s.o(0)[i - 1] })); }
    emv, "Arms Ease of Movement", 0, |s, i| {
        let b = &s.b;
        let mid = |k: usize| (b.h[k] + b.l[k]) / 2.0;
        s.set(0, if i == 0 { 0.0 } else { { let r = (b.h[i] - b.l[i]) as f32; if r == 0.0 || b.v[i] == 0.0 { 0.0 } else { ((mid(i) - mid(i - 1)) as f32 / ((b.v[i] / s.f(0).max(1.0)) as f32 / r)) as f64 } } });
        s.ma(s.int(2), s.o(0), s.o(1), s.n(1));
    }
    aroon, "Aroon Indicator", 0, |s, i| {
        let n = s.n(1);
        let f = |k: usize| 100.0 * (n as f64 - k as f64) / n as f64;
        let m = (n + 1).min(i + 1);
        s.sets(&[(0, f(ta::bars_since_highest(s.src(0), i, m))), (1, f(ta::bars_since_lowest(s.src(2), i, m)))]);
    }
    aroon_osc, "Aroon Oscillator", 0, |s, i| {
        let (n, m) = (s.n(1) as f64, (s.n(1) + 1).min(i + 1));
        s.set(0, 100.0 * (ta::bars_since_lowest(s.src(2), i, m) as f64 - ta::bars_since_highest(s.src(0), i, m) as f64) / n);
    }
    ask_vol, "Ask Volume", 0, |s, i| { s.set(0, s.b.av[i]); }
    bid_vol, "Bid Volume", 0, |s, i| { s.set(0, s.b.bv[i]); }
    ab_text, "Ask Volume Bid Volume Difference Text", 0, |s, i| {
        s.set(0, s.b.av[i] - s.b.bv[i]);
        diff_text(&s, s.int(0) == 0, s.f(1));
    }
    bar_delta, "Bar Delta Below Bar", 0, |s, i| {
        s.set(0, s.b.av[i] - s.b.bv[i]);
        diff_text(&s, false, s.f(1));
    }
    avg_cont, "Average - Continuous", 2, |s, i| {
        let v = s.sg(0).map_or(0.0, |a| if a[i].is_finite() { a[i] } else { 0.0 });
        let fresh = i == 0 || s.yes(1) && s.new_day();
        s.x(0)[i] = v + if fresh { 0.0 } else { s.x(0)[i - 1] };
        s.x(1)[i] = 1.0 + if fresh { 0.0 } else { s.x(1)[i - 1] };
        s.set(0, if i == 0 { f64::NAN } else { s.x(0)[i] / s.x(1)[i] });
    }
    adr, "Average Daily Range", 1, |s, i| { s.x(0)[i] = s.b.h[i] - s.b.l[i]; s.ma(2, s.x(0), s.o(0), s.n(0)); }
    avg_price, "Average Price For Bar", 0, |s, i| { let b = &s.b; s.set(0, match s.int(0) { 0 => (b.h[i] + b.l[i]) / 2.0, 1 => (b.h[i] + b.l[i] + b.c[i]) / 3.0, 2 => (b.o[i] + b.h[i] + b.l[i] + b.c[i]) / 4.0, _ => (b.h[i] + b.l[i] + 2.0 * b.c[i]) / 4.0 }); }
    atr, "Average True Range", 1, |s, i| { s.x(0)[i] = s.tr(); s.ma(s.int(0), s.x(0), s.o(0), s.n(3)); }
    natr, "Average True Range - Normalized", 1, |s, i| { s.x(0)[i] = s.tr(); let a = s.ma(s.int(0), s.x(0), s.o(0), s.n(1)); s.set(1, 100.0 * over(a, s.b.c[i])); }
    ao, "Awesome Oscillator", 2, |s, _i| { s.sets(&[(0, awesome(&s, s.n(2), s.n(3), s.int(4))), (1, 0.0)]); }
    bw_ao, "Bill Williams Awesome Oscillator", 2, |s, i| { let v = awesome(&s, s.n(2), s.n(3), s.int(4)); s.sets(&[(0, if i < s.n(2).max(s.n(3)) { f64::NAN } else { v }), (1, 0.0)]); }
    bop, "Balance of Power", 0, |s, i| { let b = &s.b; s.set(0, over(b.c[i] - b.o[i], b.h[i] - b.l[i])); s.ma(2, s.o(0), s.o(1), s.n(0));
        if (0..s.n(0).min(i + 1)).any(|k| b.h[i - k] == b.l[i - k]) { s.set(1, f64::NAN); }
    }
    bands, "Bands/Envelope", 0, |s, i| {
        let (a, v) = (s.src(0)[i], s.f(3));
        let d = match s.int(4) { 0 => a * v, 1 => v, _ => v * s.tick() };
        s.sets(&[(0, a + d), (1, a - d)]);
    }
    bar_diff, "Bar Difference", 0, |s, i| {
        let d = back(s.src(0), i, s.int(2).max(0) as usize) - back(s.src(1), i, s.int(3).max(0) as usize);
        s.set(0, if s.yes(4) { d / s.tick() } else { d });
    }
    bar_end, "Bar End Time", 0, |s, i| {
        let len = if s.sc.bar_seconds() > 0 { s.sc.bar_seconds() as f64 } else { (s.sc.bar_end(i) - s.sc.datetime(i)) as f64 / 1e9 };
        s.set(0, (s.b.time[i] as f64 + len - 1.0).rem_euclid(86_400.0) / 86_400.0);
    }
    bar_no, "Bar Numbering", 1, |s, i| {
        s.x(0)[i] = if i == 0 || s.new_day() && !s.yes(4) || s.yes(6) && s.in_session(i) != s.in_session(i - 1) { 1.0 } else { s.x(0)[i - 1] + 1.0 };
        s.set(0, f64::NAN);
        if s.x(0)[i] != 1.0 && s.x(0)[i] as usize % s.n(2) != 0 { return; }
        let v = if s.yes(5) { i as f64 } else { s.x(0)[i] };
        s.set(0, v);
        let (c, _, w) = s.sc.look(0);
        let t = format!("{v:.0}");
        if s.yes(0) { s.sc.text_bar(i as i32 + 1, i, 5.0, &t, c, w, 1); } else { s.sc.text(i as i32 + 1, i, s.b.l[i] - s.f(1) * s.tick(), &t, c, w, 1 | 4); }
    }
    change2, "Bar Price Change Difference - 2 Chart", 0, |s, i| { let a = s.chart(3, 3); s.set(0, match a { Some(a) if i > 0 => (s.b.c[i] - s.b.c[i - 1]) - (a[i] - a[i - 1]), _ => f64::NAN }); }
    duration, "Bar Time Duration", 0, |s, i| {
        let (per, most) = (s.sc.bar_seconds() as f64, if s.yes(1) { s.f(2) } else { f64::MAX });
        let rest = |k: usize| {
            let end = if s.in_session(k) { s.sc.session().1 } else { s.sc.evening().unwrap_or(s.sc.session()).1 };
            (end - s.b.time[k]).rem_euclid(86_400) as f64 - s.b.t[k].rem_euclid(1_000_000_000) as f64 / 1e9
        };
        let len = |k: usize| { let gap = ((s.sc.bar_end(k) - s.sc.datetime(k)) as f64 / 1e9).min(rest(k)); (if per <= 0.0 { gap } else if s.yes(3) { gap.min(per) } else { per }).max(0.0).min(most) / 86_400.0 };
        s.set(0, len(i));
        if i > 0 { s.o(0)[i - 1] = len(i - 1); }
    }
    ba_ratio, "Bid Ask Volume Ratio", 1, |s, i| {
        let (a, b) = (s.b.av[i], s.b.bv[i]);
        s.x(0)[i] = 100.0 * over(if s.int(2) == 0 { a - b } else { b - a }, a + b);
        s.ma(s.int(1), s.x(0), s.o(0), s.n(0));
        s.set(1, 0.0);
    }
    bid_vs_ask, "BidVolume vs. AskVolume", 0, |s, i| {
        let (a, b) = (s.b.av[i], s.b.bv[i]);
        let k = if s.yes(3) { -1.0 } else { 1.0 };
        let fill = |v: &[f64], x: f64| if x != 0.0 { x } else { v[..i].iter().rev().copied().find(|y| *y != 0.0).unwrap_or(0.0) };
        let d = if !s.yes(5) { a - b } else if a == 0.0 && b == 0.0 { 0.0 } else { fill(s.b.av, a) - fill(s.b.bv, b) };
        s.sets(&[(0, k * a), (1, if s.yes(4) { k * b } else { -k * b }), (3, 0.0), (4, d)]);
    }
    bw_ac, "Bill Williams AC", 7, |s, i| {
        s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, f64::NAN), (3, f64::NAN)]);
        if i < 50 { return; }
        let (l, sh, sg, c) = (s.n(0), s.n(1), s.n(2), s.b.c[i]);
        let pv = |k: usize| if i > 50 { s.x(k)[i - 1] } else { 0.0 };
        let avg4;
        let avg3 = match s.int(3) {
            1 => {
                let next = |was: f64, v: f64, n: usize| { let k = 2.0 / (n as f32 + 1.0); (was as f32 * (1.0 - k) + v as f32 * k) as f64 };
                s.x(1)[i] = next(pv(1), c, l);
                s.x(3)[i] = next(pv(3), c, sh);
                let m = single(s.x(3)[i] - s.x(1)[i]);
                s.x(6)[i] = next(pv(6), m, sg);
                avg4 = s.x(6)[i];
                m
            }
            k => {
                for (sum, avg, n) in [(0, 1, l), (2, 3, sh)] {
                    let mut t = single(pv(sum) + c);
                    if k == 0 { if i >= 50 + n { t = single(t - pv(avg)); } s.x(avg)[i] = single(t / n as f64); }
                    else { s.x(avg)[i] = single(t / n as f64); if i + 2 > 50 + n { t = single(t - s.b.c[i + 1 - n]); } }
                    s.x(sum)[i] = t;
                }
                let m = single(s.x(3)[i] - s.x(1)[i]);
                s.x(4)[i] = m;
                let t = single(pv(5) + m);
                avg4 = single(t / sg as f64);
                s.x(5)[i] = if i + 2 > 50 + sg { single(t - s.x(4)[i + 1 - sg]) } else { t };
                m
            }
        };
        let v = single(avg3 - avg4);
        let p = if i > 50 { s.o(3)[i - 1] } else { 0.0 };
        s.sets(&[(0, if v > p { v } else { f64::NAN }), (1, if v < p { v } else { f64::NAN }), (2, if v == p { v } else { f64::NAN }), (3, v)]);
    }
    alligator, "Bill Williams Alligator", 0, |s, _i| {
        for (k, (no, ahead)) in [(1, 8), (3, 5), (5, 3)].into_iter().enumerate() { s.ma(s.int(8), s.src(0), s.o(k), s.n(no)); s.sc.shift(k, ahead); }
    }
    fractals, "Bill Williams Fractals", 0, |s, i| {
        let (b, k) = (&s.b, s.f(0) / 100.0);
        s.sets(&[(0, f64::NAN), (1, f64::NAN)]);
        for m in i.saturating_sub(4)..=i.saturating_sub(2) {
            if m < 2 { continue; }
            let peak = |a: &[f64], sg: f64| {
                let v = |j: usize| (a[m] - a[j]) * sg;
                if v(m - 1) <= 0.0 || v(m - 2) <= 0.0 { return 0; }
                let same = (m + 1..=i).take_while(|j| a[*j] == a[m]).count();
                if same < 3 && m + same + 2 <= i && v(m + same + 1) > 0.0 && v(m + same + 2) > 0.0 { same + 1 } else { 0 }
            };
            let (h, l) = (peak(b.h, 1.0), peak(b.l, -1.0));
            let buy = h > 1 || h == 1 && b.h[m - 2] < b.h[m - 1] && b.h[m + 1] > b.h[m + 2] && b.l[m - 2] < b.l[m - 1] && b.l[m - 1] <= b.l[m] && b.l[m + 1] <= b.l[m];
            let sell = l > 1 || l == 1 && b.l[m + 1] < b.l[m + 2];
            s.o(0)[m] = if buy { b.h[m] + (b.h[m] - b.l[m]) * k } else { f64::NAN };
            s.o(1)[m] = if sell { b.l[m] - (b.h[m] - b.l[m]) * k } else { f64::NAN };
        }
    }
    bw_ma, "Bill Williams Moving Average", 0, |s, i| {
        if s.int(4) == 2 { s.ma(6, s.src(0), s.o(0), s.n(2)); return; }
        let (a, p) = (s.src(0)[i], was(s.o(0), i));
        s.set(0, if i == 0 { a } else { p + (a - p) / s.n(2) as f64 });
    }
    boll, "Bollinger Bands", 0, |s, i| { let (a, n) = (s.src(0), s.n(3)); let (m, d) = (s.ma(s.int(6), a, s.o(1), n), ta::stddev(a, i, n) * s.f(4)); s.sets(&[(0, m + d), (2, m - d)]); }
    boll_b, "Bollinger Bands %B", 1, |s, i| {
        let (a, n) = (s.src(0), s.n(3));
        let (m, d) = (s.ma(s.int(1), a, s.x(0), n), ta::stddev(a, i, n) * s.f(4));
        let (b, v) = (if s.int(5) == 0 { over(a[i] - (m - d), 2.0 * d) } else { over(a[i] - m, d) }, !m.is_nan());
        s.sets(&[(0, if v { b } else { f64::NAN }), (2, if v { s.f(6) } else { f64::NAN }), (3, if v { s.f(7) } else { f64::NAN })]);
    }
    boll_w, "Bollinger Bands: Bandwidth", 1, |s, i| { let (a, n) = (s.src(0), s.n(3)); let m = s.ma(s.int(1), a, s.x(0), n); s.set(0, if m.is_nan() { f64::NAN } else { over(2.0 * ta::stddev(a, i, n) * s.f(4), m) }); }
    squeeze, "Bollinger Squeeze", 4, |s, i| {
        let (a, t, nb) = (s.src(0), s.int(1), s.n(5));
        s.x(0)[i] = s.tr();
        let (kc, atr, bc) = (s.ma(t, a, s.x(2), s.n(2)), s.ma(t, s.x(0), s.x(1), nb), s.ma(t, a, s.x(3), nb));
        let (k, d) = (atr * s.f(4), ta::stddev(a, i, nb) * s.f(6));
        if i + 1 < s.n(2).max(s.n(3)).max(nb) { s.sets(&[(0, f64::NAN), (1, f64::NAN)]); return; }
        let r = if d == 0.0 { f64::NAN } else { k / d - 1.0 };
        s.sets(&[(0, r), (1, 0.0)]);
        s.tint(1, bc + d > kc + k && bc - d < kc - k);
        s.tint(0, r >= 0.0);
    }
    squeeze2, "Bollinger Squeeze 2", 2, |s, i| {
        let (a, t, nm) = (s.src(0), s.int(1), s.n(7));
        s.x(0)[i] = s.tr();
        let (m, r, mb) = (s.ma(t, a, s.o(2), s.n(2)), s.ma(2, s.x(0), s.o(4), s.n(2)), s.ma(t, a, s.x(1), s.n(5)));
        let d = ta::stddev(a, i, s.n(5)) * s.f(6);
        let mom = s.b.c[i] - back(s.b.c, i, nm);
        s.set(5, if mom.is_nan() { 0.0 } else { mom });
        let e = s.ma(0, s.o(5), s.o(0), nm);
        if i + 1 < s.n(2).max(s.n(3)).max(s.n(5)).max(nm) { s.sets(&[(0, f64::NAN), (1, f64::NAN), (6, f64::NAN), (7, f64::NAN), (8, f64::NAN), (9, f64::NAN)]); return; }
        let sq = mb + d > m + r * s.f(4) && mb - d < m - r * s.f(4);
        s.sets(&[(6, mb + d), (7, mb - d), (8, m + r * s.f(4)), (9, m - r * s.f(4)), (1, if sq { 0.0001 } else { -0.0001 })]);
        s.tint(1, sq);
        let (up, down, p) = (s.sc.look(0).0, s.sc.look(0).1, was(s.o(0), i));
        let half = |c: u32| ((c & 0xFF) / 2) | (((c >> 8 & 0xFF) / 2) << 8) | (((c >> 16 & 0xFF) / 2) << 16);
        if e > 0.0 { s.color(0, if e >= p { up } else { half(up) }); } else if e < 0.0 { s.color(0, if e <= p { down } else { half(down) }); }
    }
    squeeze3, "Bollinger Squeeze 3", 2, |s, i| {
        let (a, n) = (s.src(0), s.n(2));
        s.x(0)[i] = s.tr();
        let den = s.ma(s.int(1), s.x(0), s.x(1), n) * s.f(3);
        let r = if den == 0.0 { f64::NAN } else { ta::stddev(a, i, n) * s.f(4) / den };
        s.sets(&[(0, r), (1, 0.0)]);
        s.tint(1, r >= 1.0);
    }
    butter, "Butterworth Filter", 0, |s, i| {
        let (a, o, n, pi) = (s.src(0), s.o(0), s.f(1).max(2.0), std::f64::consts::PI);
        if i < 4 { o[i] = a[i]; return; }
        o[i] = if s.int(2) == 0 {
            let q = (-(2f64.sqrt()) * pi / n).exp();
            let b = 2.0 * q * (2f64.sqrt() * pi / n).cos();
            b * o[i - 1] - q * q * o[i - 2] + (1.0 - b + q * q) / 4.0 * (a[i] + 2.0 * a[i - 1] + a[i - 2])
        } else {
            let q = (-pi / n).exp();
            let (b, c) = (2.0 * q * (3f64.sqrt() * pi / n).cos(), q * q);
            (b + c) * o[i - 1] - (c + b * c) * o[i - 2] + c * c * o[i - 3] + (1.0 - b + c) * (1.0 - c) / 8.0 * (a[i] + 3.0 * a[i - 1] + 3.0 * a[i - 2] + a[i - 3])
        };
    }
    cci_pred, "CCI Predictor", 0, |s, i| {
        let v = if s.sc.is_last_bar() { cci(s.data(7), i, s.n(0)) } else { f64::NAN };
        s.sets(&[(0, v), (1, v)]);
    }
    no_tails, "Candles without Tails", 0, |s, i| { let b = &s.b; let (o, c) = (b.o[i], b.c[i]); s.sets(&[(0, o), (3, c), (4, b.v[i]), (5, b.nt[i])]); }
    cog, "Center of Gravity Oscillator", 0, |s, i| {
        s.set(0, gravity(s.src(0), i, s.n(1)));
        s.sets(&[(1, was(s.o(0), i)), (2, 0.0)]);
    }
    cmf, "Chaikin Money Flow", 1, |s, i| { let (b, n) = (&s.b, s.n(3).min(i + 1)); let r = b.h[i] - b.l[i]; let near = if r > 0.0 { (2.0 * b.c[i] - b.h[i] - b.l[i]) / r } else if i == 0 || b.c[i] >= b.c[i - 1] { 1.0 } else { -1.0 }; s.x(0)[i] = near * b.v[i]; s.set(0, over(ta::sum(s.x(0), i, n), ta::sum(b.v, i, n))); }
    chaikin, "Chaikin Oscillator", 3, |s, i| {
        let b = &s.b;
        s.x(0)[i] = single(single(single(over(2.0 * b.c[i] - b.h[i] - b.l[i], b.h[i] - b.l[i])) * b.v[i]) + if i > 0 { s.x(0)[i - 1] } else { 0.0 });
        let v = s.ma(0, s.x(0), s.x(2), s.n(3)) - s.ma(0, s.x(0), s.x(1), s.n(2));
        let on = i + 1 >= s.n(2).max(s.n(3));
        s.sets(&[(0, if on { over(v, s.int(4) as f64) } else { f64::NAN }), (2, if on { s.f(5).trunc() } else { f64::NAN }), (3, if on { s.f(6).trunc() } else { f64::NAN })]);
    }
    chande_f, "Chande Forecast Oscillator", 1, |s, i| { let a = s.src(0); let p = if s.n(1) == 1 { a[i] } else { ta::linreg(a, i, s.n(1)) }; s.sets(&[(0, 100.0 * over(a[i] - p, a[i])), (1, 0.0)]); }
    cmo, "Chande Momentum Oscillator", 2, |s, i| {
        let (a, n) = (s.src(0), s.n(1).min(i + 1));
        let m = if i > 0 { a[i] - a[i - 1] } else { 0.0 };
        (s.x(0)[i], s.x(1)[i]) = (m.max(0.0), (-m).max(0.0));
        let (u, d) = (ta::sum(s.x(0), i, n), ta::sum(s.x(1), i, n));
        let (v, on) = (if u + d == 0.0 { let p = was(s.o(0), i); if p.is_nan() { 0.0 } else { p } } else { 100.0 * (u - d) / (u + d) }, i >= s.n(1));
        s.sets(&[(0, if on { v } else { f64::NAN }), (1, if on { s.f(3) } else { f64::NAN }), (2, if on { s.f(2) } else { f64::NAN }), (3, if on { s.f(4) } else { f64::NAN })]);
    }
    chikou, "Chikou Span", 0, |s, i| {
        let n = s.n(0);
        s.set(0, f64::NAN);
        if i >= n { s.o(0)[i - n] = s.src(1)[i]; }
    }
    chop_zone, "Chop Zone", 1, |s, i| {
        let a = s.src(0);
        let e = s.ma(0, a, s.x(0), s.n(5));
        let d = ((a[i] - e) / if s.f(6) != 0.0 { s.f(6) } else { s.tick() }).round();
        let c = match d { d if d.abs() <= 1.0 => s.sc.look(0).0, d if d > 1.0 && d < 3.0 => s.sc.look(0).1, d if d >= 3.0 && d < 4.0 => s.sc.look(1).0, d if d >= 4.0 => s.sc.look(1).1, d if d > -3.0 => s.sc.look(4).0, d if d > -4.0 => s.sc.look(4).1, _ => s.sc.look(5).0 };
        if i < s.n(5) { s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, f64::NAN)]); return; }
        s.sets(&[(0, s.f(2)), (1, s.f(3)), (2, d)]);
        s.color(0, c);
        s.color(1, c);
    }
    chop, "Choppiness Index", 2, |s, i| {
        s.x(0)[i] = s.tr();
        let r = s.ma(2, s.x(0), s.x(1), s.n(1));
        if r.is_nan() { s.x(1)[i] = 0.0; }
        let n = s.n(0).min(i + 1);
        let span = hh(s.b.h, i, n) - ll(s.b.l, i, n);
        s.set(0, if i + 1 < s.n(0).max(s.n(1)) { f64::NAN } else if span == 0.0 { 0.0 } else { 100.0 * (ta::sum(s.x(1), i, n) / span).log10() / (s.n(0) as f64).log10() });
    }
    clear, "Clear Method Swing Line", 5, |s, i| {
        let b = &s.b;
        for k in 0..5 { s.x(k)[i] = if i > 0 { s.x(k)[i - 1] } else { 0.0 }; }
        if s.x(4)[i] == 1.0 {
            if b.h[i] > s.x(0)[i] { s.x(0)[i] = b.h[i]; }
            if b.l[i] > s.x(1)[i] { s.x(1)[i] = b.l[i]; }
            if b.h[i] < s.x(1)[i] { (s.x(4)[i], s.x(2)[i], s.x(3)[i]) = (0.0, b.l[i], b.h[i]); }
        }
        if s.x(4)[i] == 0.0 {
            if b.l[i] < s.x(2)[i] { s.x(2)[i] = b.l[i]; }
            if b.h[i] < s.x(3)[i] { s.x(3)[i] = b.h[i]; }
            if b.l[i] > s.x(3)[i] { (s.x(4)[i], s.x(0)[i], s.x(1)[i]) = (1.0, b.h[i], b.l[i]); }
        }
        let up = s.x(4)[i] == 1.0;
        s.set(0, if up { s.x(1)[i] } else { s.x(3)[i] });
        s.tint(0, up);
    }
    bar_vs_study, "Color Bar Based On Above/Below Study", 0, |s, i| {
        let (a, r) = (s.src(0)[i], s.sg(1).map_or(f64::NAN, |r| back(r, i, s.int(5).max(0) as usize)));
        let (up, down) = (a > r && s.int(3) != 1, a < r && s.int(3) != 2);
        s.set(0, if up || down { if s.yes(4) { a } else { 1.0 } } else { 0.0 });
        s.tint(0, up);
    }
    bar_slope, "Color Bar Based On Slope", 0, |s, i| { let a = s.src(0); let d = if i > 0 { a[i] - a[i - 1] } else { 0.0 }; s.set(0, if d == 0.0 { 0.0 } else if s.yes(1) { d.signum() } else { 1.0 }); s.tint(0, d > 0.0); }
    bar_hhll, "Color Bar HH/LL", 0, |s, i| {
        let b = &s.b;
        let (h, l) = if i == 0 { (false, false) } else { (b.h[i] > b.h[i - 1], b.l[i] < b.l[i - 1]) };
        s.sets(&[(0, if h || l { 1.0 } else { 0.0 }), (1, f64::NAN)]);
        if h && l { s.color(0, s.sc.look(1).0); } else { s.tint(0, h); }
    }
    bar_oc, "Color Bar Open/Close", 0, |s, i| {
        let b = &s.b;
        s.set(0, 1.0);
        s.tint(0, if b.c[i] != b.o[i] { b.c[i] > b.o[i] } else { i == 0 || b.c[i - 1] >= b.o[i - 1] });
    }
    cci_s, "Commodity Channel Index", 1, |s, i| {
        let (a, n) = (s.src(0), s.n(3));
        let m = s.ma(s.int(7), a, s.x(0), n);
        let (m, dev) = mean_dev(&a[(i + 1).saturating_sub(n)..=i], (s.int(7) != 2).then_some(m), n);
        let (k, on) = (if s.f(4) == 0.0 { 0.015 } else { s.f(4) }, i >= n);
        s.sets(&[(0, if on { over(a[i] as f32 as f64 - m, k * dev) } else { f64::NAN }), (1, 0.0), (2, if on { s.f(5) } else { f64::NAN }), (3, if on { s.f(6) } else { f64::NAN })]);
    }
    brown, "Connie Brown's Composite Index", 9, |s, i| {
        let a = s.src(0);
        for (no, n, k) in [(0, 1, 0), (1, 2, 4)] { let r = rsi(&s, a, s.n(n), s.int(7), k); s.set(no, if r.is_nan() { 50.0 } else { r }); }
        let m = s.o(0)[i] - back(s.o(0), i, s.n(3));
        s.set(2, if m.is_nan() { 0.0 } else { m });
        let v = s.ma(s.int(7), s.o(1), s.o(3), s.n(4));
        s.x(8)[i] = s.o(2)[i] + if v.is_nan() { 50.0 } else { v };
        let (b, c) = (s.ma(s.int(8), s.x(8), s.o(5), s.n(5)), s.ma(s.int(9), s.x(8), s.o(6), s.n(6)));
        let on = i + 1 >= (s.n(1) + s.n(3)).max(s.n(2) + s.n(4)) + s.n(5).max(s.n(6)) - 1;
        s.sets(&[(4, if on { s.x(8)[i] } else { f64::NAN }), (5, if on { b } else { f64::NAN }), (6, if on { c } else { f64::NAN })]);
    }
    coppock, "Coppock Curve", 1, |s, i| { let a = s.src(0); let r = |n: usize| { let p = back(a, i, n); if p.is_nan() { 0.0 } else { 100.0 * over(a[i] - p, p) } }; s.x(0)[i] = r(14) + r(11); s.ma(3, s.x(0), s.o(0), s.n(1)); }
    correl, "Correlation Coefficient", 0, |s, i| { s.set(0, if i < s.n(2) { f64::NAN } else { joint(&s, 0, 1, 2).map_or(f64::NAN, |(c, a, b)| over(c, (a * b).sqrt())) }); }
    covar, "Covariance", 0, |s, i| {
        let n = s.n(2);
        let v = (|| {
            let (x, y) = (s.sg(0)?, s.sg(1)?);
            if i < n { return None; }
            let (p, q) = (s.data(s.sub(0, 0) - 1), s.data(s.sub(1, 0) - 1));
            let m = |f: &dyn Fn(usize) -> f64| (i + 1 - n..=i).fold(0f32, |t, k| t + f(k) as f32) / n as f32;
            Some((m(&|k| p[k] * q[k]) - m(&|k| x[k]) * m(&|k| y[k])) as f64)
        })();
        s.set(0, v.unwrap_or(f64::NAN));
    }
    cum_adj, "Cumulative Adjusted Value", 1, |s, i| { let a = s.src(0); let m = s.ma(0, a, s.x(0), s.n(1)); s.set(0, if i == 0 { a[0] } else { single(single(a[i] - if m.is_nan() { a[i] } else { m }) + s.o(0)[i - 1]) }); }
    cum_vol, "Cumulative Daily Volume", 0, |s, i| { s.set(0, s.b.v[i] + if s.new_day() { 0.0 } else { s.o(0)[i - 1] }); }
    cum_delta, "Cumulative Delta Bars - Volume", 1, |s, i| {
        let b = &s.b;
        let d = b.av[i] - b.bv[i];
        s.x(0)[i] = d;
        let o = if s.yes(0) { ta::sum(s.x(0), i, s.n(1).min(i + 1)) - d } else if s.new_session(s.yes(3)) && (i == 0 || s.yes(2) || s.yes(3)) { 0.0 } else { s.o(3)[i - 1] };
        let c = o + d;
        let (h, l) = ((o + s.inside(12)).max(c), (o + s.inside(13)).min(c));
        let o = o.max(l).min(h);
        s.sets(&[(0, o), (1, h), (2, l), (3, c), (4, b.v[i]), (5, (o + h + l + c) / 4.0), (6, (h + l + c) / 3.0), (7, (h + l) / 2.0)]);
    }
    cum_delta_n, "Cumulative Delta Bars - Trades", 0, |s, _i| { let d = s.inside(11) - s.inside(10); delta_bar(&s, d, 16); }
    cum_delta_t, "Cumulative Delta Bars - Up/Down Tick Volume", 0, |s, _i| { let d = s.inside(8) - s.inside(9); delta_bar(&s, d, 14); }
    delta_bars, "Ask/Bid Volume Difference Bars", 0, |s, i| {
        inner_bar(&s, s.b.av[i] - s.b.bv[i], 12);
        if s.yes(0) && s.sc.is_last_bar() { let d = pullback(&s); s.sc.line(1, (i + 1, 0.0), (i + 1, d), s.sc.look(3).0, 5, false); }
    }
    updown_bars, "Up/Down Volume Difference Bars", 0, |s, _i| { inner_bar(&s, s.inside(8) - s.inside(9), 14); }
    cum_sum, "Cumulative Sum of Study", 0, |s, i| { let v = s.sg(3).map_or(0.0, |a| if a[i].is_finite() { a[i] } else { 0.0 }); s.set(0, v + if i == 0 || s.yes(2) && s.new_day() { 0.0 } else { s.o(0)[i - 1] }); s.o(0)[i] = s.o(0)[i] as f32 as f64; }
    cyber, "Cyber Cycle", 2, |s, i| {
        let v = crate::t8::cycle(&s, s.src(0), s.f(1), 0);
        let q = 1.0 / (s.f(2) + 1.0);
        s.sets(&[(0, v), (1, q * v + (1.0 - q) * if i == 0 { 0.0 } else { s.o(1)[i - 1] }), (2, 0.0)]);
    }
    dmi3, "DMI & ADX & ADXR", 8, |s, i| { let (p, m, a) = dmi(&s, s.n(3), s.n(4)); 
        let on = i >= s.n(3).max(s.n(3) + s.n(4) + s.n(5) - 2).max(s.n(3) + s.n(4) - 1);
        let r = (a + back(s.x(7), i, s.n(5) - 1)) / 2.0;
        let v = |x: f64| if on { x } else { f64::NAN };
        s.sets(&[(0, v(p)), (1, v(m)), (2, v(a)), (3, v(r))]);
    }
    dt_osc, "DT Oscillator", 6, |s, i| {
        let r = rsi(&s, s.b.c, s.n(0), s.int(1), 0);
        s.x(4)[i] = if r.is_nan() { 50.0 } else { r };
        let (h, l) = (hh(s.x(4), i, s.n(2)), ll(s.x(4), i, s.n(2)));
        s.x(5)[i] = if h - l == 0.0 { if i > 0 { s.x(5)[i - 1] } else { 0.0 } } else { 100.0 * (s.x(4)[i] - l) / (h - l) };
        s.ma(s.int(4), s.x(5), s.o(0), s.n(3));
        s.ma(s.int(6), s.o(0), s.o(1), s.n(5));
        s.sets(&[(2, s.f(7)), (3, 0.0), (4, s.f(8))]);
    }
}
fn delta_bar(s: &St, d: f64, high: i32) {
    let i = s.i;
    let o = if s.new_session(s.yes(3)) && (i == 0 || s.yes(2) || s.yes(3)) { 0.0 } else { s.o(3)[i - 1] };
    let c = o + d;
    let (h, l) = ((o + s.inside(high)).max(c), (o + s.inside(high + 1)).min(c));
    let o = o.max(l).min(h);
    s.sets(&[(0, o), (1, h), (2, l), (3, c), (6, (o + h + l + c) / 4.0), (7, (h + l + c) / 3.0), (8, (h + l) / 2.0)]);
}
fn inner_bar(s: &St, d: f64, high: i32) {
    let (h, l) = (s.inside(high).max(d), s.inside(high + 1).min(d));
    let o = if s.b.nt[s.i] == 1.0 { d } else { 0.0 };
    s.sets(&[(0, o.clamp(l, h)), (1, h), (2, l), (3, d)]);
}
fn pullback(s: &St) -> f64 {
    let (b, i) = (&s.b, s.i);
    let (lo, hi) = if b.h[i] - b.c[i] <= b.c[i] - b.l[i] { (b.c[i], b.h[i]) } else { (b.l[i], b.c[i]) };
    s.sc.vap(i).iter().filter(|v| (lo..=hi).contains(&(v.px as f64 * s.tick()))).map(|v| v.ask as f64 - v.bid as f64).sum()
}
fn joint(s: &St, a: usize, b: usize, len: usize) -> Option<(f64, f64, f64)> {
    let (x, y, n) = (s.sg(a)?, s.sg(b)?, s.n(len));
    if s.i + 1 < n { return None; }
    let r = s.i + 1 - n..=s.i;
    let m = |v: &[f64]| v[r.clone()].iter().sum::<f64>() / n as f64;
    let (p, q) = (m(x), m(y));
    Some(r.clone().fold((0.0, 0.0, 0.0), |t, k| { let (d, e) = (x[k] - p, y[k] - q); (t.0 + d * e / n as f64, t.1 + d * d / n as f64, t.2 + e * e / n as f64) }))
}
