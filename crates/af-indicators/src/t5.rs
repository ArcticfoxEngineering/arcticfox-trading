use crate::t3::grow;
use crate::tab::*;
use af_sdk::sys::{AfDraw, AfLevel, AfOrder, AF_DRAW_IGNORE, AF_ORDER_CANCEL, AF_ORDER_FLATTEN, AF_ORDER_MOVE, AF_TEXT_BAR, AF_TEXT_FIXED};
use af_sdk::AfTrade;

fn vwap(s: &St, k: usize, from: usize, (pv, v): (f64, f64), price: f64, method: i32) -> (f64, f64) {
    let i = s.i;
    (s.x(k)[i], s.x(k + 1)[i]) = (pv, v);
    let first = if i > from && i > 0 && s.x(k + 2)[i - 1] == from as f64 { i } else { from };
    s.x(k + 2)[i] = from as f64;
    let mut m = 0.0;
    for j in first..=i {
        let old = |q: usize| if j > from { s.x(k + q)[j - 1] } else { 0.0 };
        (s.x(k + 3)[j], s.x(k + 4)[j]) = (old(3) + s.x(k)[j], old(4) + s.x(k + 1)[j]);
        m = if s.x(k + 4)[j] > 0.0 { s.x(k + 3)[j] / s.x(k + 4)[j] } else { price };
        let p = if j == i { price } else { s.x(k + 6)[j] };
        s.x(k + 5)[j] = old(5) + (p - m).powi(2) * s.x(k + 1)[j];
        let zero = s.b.c[from];
        (s.x(k + 7)[j], s.x(k + 8)[j]) = (old(7) + (m - zero), old(8) + (m - zero).powi(2));
    }
    s.x(k + 6)[i] = price;
    let n = (i + 1 - from) as f64;
    let d = match method {
        0 => if s.x(k + 4)[i] > 0.0 { (s.x(k + 5)[i] / s.x(k + 4)[i]).sqrt() } else { 1.0 },
        1 => 1.0,
        2 => (s.x(k + 8)[i] / n - (s.x(k + 7)[i] / n).powi(2)).max(0.0).sqrt(),
        _ => m / 100.0,
    };
    (m, d)
}
fn sums(s: &St, price: f64, inside: bool, kind: i32) -> (f64, f64) {
    let (b, i) = (&s.b, s.i);
    let all = (match kind { 1 => b.bv[i], 2 => b.av[i], _ => b.v[i] }).max(0.0);
    if !inside { return (price * all, all); }
    let q = |l: &AfLevel| match kind { 1 => l.bid as f64, 2 => l.ask as f64, _ => l.bid as f64 + l.ask as f64 };
    let v = s.sc.vap(i).iter().fold((0.0, 0.0), |t, l| (t.0 + l.px as f64 * s.tick() * q(l), t.1 + q(l)));
    if v.1 > 0.0 { v } else { (price * all, all) }
}
fn banded(s: &St, m: f64, d: f64, first: usize) {
    s.set(0, m);
    for k in 0..4 { let q = s.f(first + k) * d; s.sets(&[(1 + 2 * k, m + q), (2 + 2 * k, m - q)]); }
}
fn window(s: &St, k: usize, kind: i32, len: usize, part: f64, no_weekend: bool, days: f64) -> usize {
    const DAY: i64 = 86_400_000_000_000;
    let (i, b) = (s.i, &s.b);
    let weekend = |k: usize| matches!((b.day[k] as i64 + 4).rem_euclid(7), 0 | 6);
    let len = len.max(1);
    let v = match kind {
        0 => {
            let (mut a, mut z) = (b.day.partition_point(|d| *d < b.day[i]), b.day.partition_point(|d| *d <= b.day[i]) - 1);
            for n in 0..len {
                for k in 0..10 {
                    if n + k > 0 {
                        if a == 0 { break; }
                        z = a - 1;
                        a = b.day.partition_point(|d| *d < b.day[z]);
                    }
                    let long = len == 1 || (b.t[z] - b.t[a]) as f64 / DAY as f64 * 100.0 > part;
                    if long && !(no_weekend && weekend(a)) { break; }
                }
            }
            a
        }
        1 => {
            let mut end = b.t[i];
            let mut left = len;
            for _ in 0..len * 4 + 8 {
                end -= DAY;
                let a = b.t.partition_point(|t| *t <= end);
                let z = b.t.partition_point(|t| *t <= end + DAY).max(1) - 1;
                if z >= a && a < b.t.len() && !(no_weekend && weekend(a) && weekend(z)) { left -= 1; }
                if left == 0 || a == 0 { break; }
            }
            b.t.partition_point(|t| *t <= end)
        }
        2 => { let end = b.t[i] + s.sc.bar_seconds() as i64 * 1_000_000_000; b.t.partition_point(|t| *t < end - len as i64 * 60_000_000_000).min(i) }
        _ => (i + 1).saturating_sub(len),
    };
    s.x(k)[i] = if i > 0 { s.x(k)[i - 1] } else { 0.0 };
    if (s.sc.last_day() - b.day[i]) as f64 + 1.0 > days.max(1.0) { s.x(k)[i] = i as f64 + 1.0; }
    v.max(s.x(k)[i] as usize).min(i)
}
fn days_back(kind: i32, days: f64, len: f64) -> f64 {
    let days = if days == 0.0 { 10.0 } else { days };
    if kind < 2 { days.max(len) } else { days }
}
fn value_area(s: &St, part: f64) -> Option<(f64, f64, f64)> {
    let v = s.sc.vap(s.i);
    let q = |k: usize| v[k].bid as f64 + v[k].ask as f64;
    if v.is_empty() { return None; }
    let w: Vec<f64> = (v[0].px..=v[v.len() - 1].px).map(|x| v.binary_search_by(|l| l.px.cmp(&x)).map_or(0.0, q)).collect();
    let (p, lo, hi) = af_sdk::sys::value_area(&w, part / 100.0, false)?;
    let y = |k: usize| (v[0].px as i64 + k as i64) as f64 * s.tick();
    Some((y(p), y(hi), y(lo)))
}
pub fn tape<const N: usize>(s: &St, keep: impl Fn(&AfTrade) -> bool, value: impl Fn(&AfTrade) -> [f64; N]) {
    let i = s.i;
    for k in 0..N { s.o(k)[i] = f64::NAN; }
    if !s.sc.is_last_bar() { return; }
    let v: Vec<[f64; N]> = s.sc.trades().iter().rev().filter(|t| keep(t)).take(i + 1).map(value).collect();
    for k in 0..N {
        let o = s.o(k);
        o[..=i - v.len().min(i)].fill(f64::NAN);
        for (j, x) in v.iter().enumerate() { o[i - j] = x[k]; }
    }
}
fn style(name: &str) -> u32 {
    af_sdk::sys::DRAW_STYLES.iter().position(|n| *n == name).unwrap_or(0) as u32
}
fn sized(s: &St, q: f64) -> bool {
    q >= s.f(2) && (s.f(3) <= 0.0 || q <= s.f(3))
}
fn last_line(s: &St, no: usize, v: f64, bars: i32, on: bool, ahead: i32) {
    let i = s.i;
    let o = s.o(no);
    o[i] = f64::NAN;
    if !s.sc.is_last_bar() { return; }
    let from = if bars > 0 { (i + 1).saturating_sub(bars as usize) } else { s.b.day.partition_point(|d| *d < s.b.day[i]) };
    o[..=i].fill(f64::NAN);
    if on { o[from..=i].fill(v); }
    s.sc.ahead(no, ahead.max(0) as usize).fill(v);
}
#[derive(Default, Clone, Copy)]
struct Book {
    pl: f64,
    closed: f64,
    trades: i32,
    filled: f64,
    longs: i32,
    shorts: i32,
    flat: f64,
    since: i64,
}
fn book(s: &St, today: bool) -> Book {
    let (mut r, mut pos, mut avg, mut run) = (Book::default(), 0.0f64, 0.0, 0.0);
    let day = s.b.t[s.b.day.partition_point(|d| *d < s.b.day[s.i])];
    for f in s.sc.fills() {
        let on = !today || f.time >= day;
        let shut = if pos * f.qty < 0.0 { f.qty.abs().min(pos.abs()) } else { 0.0 };
        let pl = (f.price - avg) * shut * pos.signum() * s.sc.point_value();
        if on { r.filled += f.qty.abs(); }
        if shut > 0.0 && on { r.pl += pl; r.closed += shut; r.trades += 1; }
        run += pl;
        if pos == 0.0 { r.since = f.time; }
        let open = f.qty.abs() - shut;
        if open > 0.0 {
            if on { if f.qty > 0.0 { r.longs += 1 } else { r.shorts += 1 } }
            let had = if shut > 0.0 { 0.0 } else { pos.abs() };
            avg = (avg * had + f.price * open) / (had + open);
        }
        pos += f.qty;
        if pos.abs() < 1e-9 { pos = 0.0; r.flat = run; run = 0.0; r.since = 0; }
    }
    r
}
fn money(s: &St, v: f64, qty: f64, kind: i32) -> String {
    let (pts, q) = (v / s.sc.point_value().max(1e-12), qty.abs().max(1.0));
    let t = s.tick();
    let extra = |k: i32| match k { 1 => format!("{}P", s.price(pts)), 2 => format!("{}p", s.price(pts / q)), 3 => format!("{:.0}T", pts / t), _ => format!("{:.0}t", pts / q / t) };
    match kind { 0 => format!("{v:.2}"), 1..=4 => extra(kind), k => format!("{v:.2} {}", extra(k - 4)) }
}
pub fn deal(s: &St, qty: f64, why: &str) {
    let sent = s.sc.order(AfOrder { qty, ..Default::default() });
    if sent { s.sc.log(&format!("{why}: {} {} at the market (simulated)", if qty > 0.0 { "buy" } else { "sell" }, qty.abs())); }
}
pub struct Hold(pub &'static mut [f64]);
impl Hold {
    pub fn drop_all(&mut self) {
        self.0[..5].fill(0.0);
    }
}
pub fn fresh(s: &St, h: &mut Hold) -> Vec<f64> {
    let t = s.sc.trades();
    let (seen, now) = (h.0[3], t.last().map_or(0.0, |t| t.time as f64));
    h.0[3] = now;
    if seen == 0.0 { vec![] } else { t.iter().rev().take_while(|t| t.time as f64 > seen).map(|t| t.price).collect() }
}
pub fn trigger_lines(s: &St, h: &Hold, bars: usize, lines: &[(usize, usize)]) {
    let i = s.i;
    for (no, k) in lines {
        let o = s.o(*no);
        o[..=i].fill(f64::NAN);
        if h.0[0] != 0.0 || h.0[*k] > 0.0 && *k == 1 { o[(i + 1).saturating_sub(bars.max(1))..=i].fill(h.0[*k]); }
    }
}

studies! {
    vwap_s, "Volume Weighted Average Price", 9, |s, i| {
        let none = |s: &St| for k in 0..9 { s.o(k)[s.i] = f64::NAN; };
        let start = s.f(11);
        if start > 0.0 && (s.b.day[i] as f64) < start { return none(&s); }
        let new = i == 0 || start > 0.0 && (s.b.day[i - 1] as f64) < start || !s.yes(7) && s.period(s.int(3), s.int(4), i) != s.period(s.int(3), s.int(4), i - 1);
        let from = if new { i } else { s.x(2)[i - 1] as usize };
        let p = s.src(0)[i];
        let (m, d) = vwap(&s, 0, from, sums(&s, p, s.yes(9), if s.yes(9) { s.int(2) } else { 0 }), p, s.int(1));
        banded(&s, m, d, 12);
        if i == 0 { none(&s); }
    }
    vwap_roll, "Volume Weighted Average Price - Rolling", 10, |s, i| {
        let from = window(&s, 9, s.int(3), s.n(4), s.f(2), s.yes(16), days_back(s.int(3), s.f(7), s.f(4)));
        if s.x(9)[i] > i as f64 { for k in 0..14 { s.set(k, f64::NAN); } return; }
        let p = s.src(0)[i];
        let (mut pv, v) = sums(&s, p, s.yes(9), s.int(17));
        if !s.yes(9) { pv = p * s.b.v[i].max(0.0); }
        let (m, d) = vwap(&s, 0, from, (pv, v), p, s.int(1));
        banded(&s, m, d, 12);
        s.sets(&[(9, m), (10, (p - m).powi(2) * s.x(1)[i]), (11, s.x(5)[i]), (12, s.x(4)[i]), (13, d)]);
    }
    ma_roll, "Moving Average - Rolling High Accuracy", 6, |s, i| {
        let t = s.tick();
        let v = s.sc.vap(i);
        let (sum, n) = if v.is_empty() { match s.int(0) { 0 => (s.b.c[i], 1.0), 1 => (s.b.v[i], 1.0), 2 => (s.b.nt[i], 1.0), _ => ((s.b.av[i] - s.b.bv[i]).abs(), 1.0) } } else {
            v.iter().fold((0.0, 0.0), |a, l| match s.int(0) { 0 => (a.0 + l.px as f64 * t * l.trades as f64, a.1 + l.trades as f64), 1 => (a.0 + (l.bid + l.ask) as f64, a.1 + 1.0), 2 => (a.0 + l.trades as f64, a.1 + 1.0), _ => (a.0 + (l.ask as f64 - l.bid as f64).abs(), a.1 + 1.0) })
        };
        grow(s.x(0), i, sum);
        grow(s.x(1), i, n);
        let from = window(&s, 2, s.int(3), s.n(4), s.f(2), s.yes(13), days_back(s.int(3), s.f(7), s.f(4)));
        if s.x(2)[i] > i as f64 { for k in 0..9 { s.set(k, f64::NAN); } return; }
        let of = |a: &[f64]| a[i] - if from > 0 { a[from - 1] } else { 0.0 };
        let m = if of(s.x(1)) > 0.0 { of(s.x(0)) / of(s.x(1)) } else { was(s.o(0), i) };
        s.set(0, m);
        let w = &s.o(0)[from..=i];
        let avg = w.iter().sum::<f64>() / w.len() as f64;
        banded(&s, m, if s.int(1) == 0 { (w.iter().map(|v| (v - avg).powi(2)).sum::<f64>() / w.len() as f64).sqrt() } else { 1.0 }, 9);
    }
    poc_bar, "Volume Point of Control for Bars", 0, |s, _i| { s.set(0, value_area(&s, 70.0).map_or(f64::NAN, |v| v.0)); }
    va_bar, "Volume Value Area for Bars", 0, |s, _i| { let v = value_area(&s, s.f(0)); s.sets(&[(0, v.map_or(f64::NAN, |v| v.1)), (1, v.map_or(f64::NAN, |v| v.2))]); }
    nb_avg, "Numbers Bars Avg Volume/Price Graph", 0, |s, i| { s.set(0, over(s.b.v[i], s.sc.vap(i).len() as f64)); }
    tvi, "Trade Volume Index", 0, |s, i| { let a = s.src(0); let d = if i > 0 { a[i] - a[i - 1] } else { 0.0 }; grow(s.o(0), i, if d.abs() > s.tick() * 1.000001 { d.signum() * s.b.v[i] } else { 0.0 }); }
    vap_alert, "Volume At Price Threshold Alert", 0, |s, i| {
        for (k, (no, what)) in [(1, "Bid"), (3, "Ask"), (5, "Total")].into_iter().enumerate() {
            let old = s.o(k)[i];
            if old.is_finite() && old != 0.0 { continue; }
            let q = |l: &AfLevel| match k { 0 => l.bid, 1 => l.ask, _ => l.bid + l.ask } as f64;
            let hit = s.sc.vap(i).iter().find(|l| s.f(no) > 0.0 && q(l) >= s.f(no));
            let p = hit.map_or(0.0, |l| l.px as f64 * s.tick());
            s.set(k, p);
            if let (Some(l), true, true) = (hit, s.sc.is_last_bar() && !s.sc.is_full_recalc(), s.int(no + 1) > 0 && (old.is_nan() || old == 0.0)) { s.sc.alert(&format!("{what} Volume {:.0} triggered alert at {}", q(l), s.price(p)), s.int(no + 1)); }
        }
    }
    vap_alert2, "Volume At Price Threshold Alert V2", 3, |s, i| {
        for k in 0..59 { s.o(k)[i] = 0.0; }
        s.o(59)[i] = f64::NAN;
        if !s.recent(11) { return; }
        let (v, t, need, pct, group) = (s.sc.vap(i), s.tick(), s.f(1), s.f(5), s.int(9).max(0) as usize);
        let enough = |q: f64, need: f64| if need > 0.0 { q >= need } else { q == 0.0 };
        let signed = |d: f64, need: f64| d * need > 0.0 && d.abs() >= need.abs();
        let least = s.f(13);
        let ratio = |bid: f64, ask: f64| -> f64 {
            let (big, small, sign) = if ask >= bid { (ask, bid, 1.0) } else { (bid, ask, -1.0) };
            if small > 0.0 { sign * (100.0 * big / small).round() } else if !s.yes(7) { 0.0 } else if s.int(8) == 1 { sign * 1000.0 } else { sign * 100.0 * big }
        };
        let (mut hits, mut lines) = (vec![], vec![]);
        for (k, l) in v.iter().enumerate() {
            let (bid, ask) = (l.bid as f64, l.ask as f64);
            let next = v.get(k + 1);
            let (mut at, mut line) = (l.px, l.px);
            let on = match s.int(0) {
                0 => enough(bid, need), 1 => enough(ask, need), 2 => enough(bid + ask, need), 3 => enough(l.trades as f64, need),
                4 => signed(ask - bid, need),
                5 => next.is_some_and(|n| { if n.ask > l.bid { line = n.px; } signed(n.ask as f64 - bid, need) }),
                6 => bid + ask >= least && signed(ratio(bid, ask), pct),
                7 => next.is_some_and(|n| bid + ask >= least && n.bid as f64 + n.ask as f64 >= least && { if n.ask >= l.bid { (at, line) = (n.px, n.px); } signed(ratio(bid, n.ask as f64), pct) }),
                _ => enough(bid, need) && enough(ask, s.f(6)),
            };
            if on { hits.push((k, at as f64 * t)); lines.push(line as f64 * t); }
        }
        for (k, h) in hits.iter().enumerate().take(47) { s.o(k)[i] = h.1; }
        s.o(58)[i] = hits.len() as f64;
        let mut runs: Vec<(usize, usize)> = vec![];
        for k in 0..hits.len() { match runs.last_mut() { Some(r) if hits[k].0 == hits[r.1].0 + 1 => r.1 = k, _ => runs.push((k, k)) } }
        runs.retain(|r| group > 0 && r.1 - r.0 + 1 >= group);
        for (g, r) in runs.iter().enumerate().take(5) { s.o(48 + 2 * g)[i] = hits[r.0].1; s.o(49 + 2 * g)[i] = hits[r.1].1; }
        if group > 0 && i == 0 && (48..58).all(|k| s.sc.style(k) == AF_DRAW_IGNORE) { for k in 48..58 { s.sc.set_style(k, style(if k % 2 == 0 { "Left Offset Box Top for Candlestick" } else { "Left Offset Box Bottom for Candlestick" })); } }
        let alert = s.int(2);
        if alert > 0 && !hits.is_empty() && s.sc.is_last_bar() && !s.sc.is_full_recalc() && s.x(0)[i] < hits.len() as f64 { s.sc.alert("Volume threshold triggered", alert); }
        s.x(0)[i] = hits.len() as f64;
        let mode = if group == 0 && s.int(3) > 1 { 1 } else { s.int(3) };
        let marks: Vec<f64> = match mode { 0 => vec![], 1 => lines, 2 => runs.iter().map(|r| hits[r.0].1).collect(), 3 => runs.iter().map(|r| hits[r.1].1).collect(), _ => runs.iter().flat_map(|r| hits[r.0..=r.1].iter().map(|h| h.1)).collect() };
        s.zones(1, &marks, 59, s.yes(4), s.yes(10));
    }
    rel_volume, "Relative Volume", 9, |s, i| {
        let (a, b) = (s.src(4), &s.b);
        for k in 0..9 { s.set(k, f64::NAN); }
        s.set(2, 100.0);
        let new = s.new_day();
        s.track(0, new, true);
        let on = |k: usize| !s.yes(2) || s.in_session(k);
        s.x(5)[i] = if on(i) { a[i] + if new { 0.0 } else { s.x(5)[i - 1] } } else { 0.0 };
        let bar = s.sc.bar_seconds() as f64;
        let n = if b.nt[i] > 0.0 { b.nt[i] } else { b.v[i] };
        s.x(7)[i] = bar * n / (n + 1.0) + if new { 0.0 } else { s.x(7)[i - 1] };
        if !on(i) { return; }
        s.set(5, s.x(5)[i]);
        let start = b.time[s.x(4)[i] as usize];
        let place = |t: i32| (t - start).rem_euclid(86_400);
        let full = |d: &(usize, usize)| if bar > 0.0 { s.x(7)[d.1] } else { (b.t[d.1] - b.t[d.0]) as f64 / 1e9 } >= 864.0 * s.f(6);
        let step = if s.int(1) == 0 { 1 } else { 7 };
        let far = b.day[i] - step * 4 * s.n(0) as i32;
        let old: Vec<(usize, usize)> = s.earlier(0).map(|d| (d.0, d.1)).take_while(|d| b.day[d.0] >= far).collect();
        let mut day = b.day[i];
        let v: Vec<(f64, f64, i64)> = (0..s.n(0)).filter_map(|_| {
            let mut found = None;
            for _ in 0..4 {
                day -= step;
                found = old.iter().find(|d| b.day[d.0] == day);
                if found.is_some_and(full) { break; }
            }
            let d = found?;
            let k = d.0 + b.time[d.0..=d.1].partition_point(|t| place(*t) <= place(b.time[i])).checked_sub(1)?;
            (place(b.time[i]) - place(b.time[k]) <= s.int(5) * 60).then(|| (a[k], s.x(5)[k], s.date(k)))
        }).collect();
        if v.is_empty() { return; }
        let avg = |f: &dyn Fn(&(f64, f64, i64)) -> f64| {
            let mut w: Vec<f64> = v.iter().map(f).collect();
            if s.int(3) == 0 { return w.iter().sum::<f64>() / w.len() as f64; }
            w.sort_by(f64::total_cmp);
            (w[w.len() / 2] + w[(w.len() - 1) / 2]) / 2.0
        };
        let (m, c) = (avg(&|x| x.0), avg(&|x| x.1));
        let r = 100.0 * over(a[i], m);
        s.sets(&[(0, r), (1, 100.0 * over(s.x(5)[i], c)), (3, m), (4, c), (6, b.v[i] - m), (7, s.x(5)[i] - c), (8, v[v.len() - 1].2 as f64 + 25_569.0)]);
        if s.yes(12) && s.sc.is_last_bar() && !s.sc.is_full_recalc() && s.x(8)[i] == 0.0 { s.x(8)[i] = 1.0; s.sc.log(&format!("Relative Volume: {} earlier days used, average volume {m:.2}, average cumulative volume {c:.2}", v.len())); }
        if s.f(10) > 0.0 && r <= s.f(10) { s.color(0, s.f(11) as u32); } else if s.f(8) > 0.0 && r >= s.f(8) { s.color(0, s.f(9) as u32); } else { s.sc.second(0, i, false); }
    }
    bid_ask, "Bid & Ask Prices", 0, |s, i| {
        let live = if s.sc.is_last_bar() && s.yes(0) { s.sc.quote().filter(|q| q.bid > 0.0 && q.ask > 0.0) } else { None };
        let sold = s.sc.chart(0, 19).map_or(s.b.c[i] < was(s.b.c, i), |a| a[i] == 1.0);
        let told = |k| s.sc.chart(0, k).map(|a| a[i]).filter(|v| v.is_finite());
        s.sets(&match (live, told(20).zip(told(21))) { (Some(q), _) => [(0, q.bid), (1, q.ask)], (_, Some(q)) => [(0, q.0), (1, q.1)], _ => [(0, if sold { s.b.c[i] } else { s.b.c[i] - s.tick() }), (1, if sold { s.b.c[i] + s.tick() } else { s.b.c[i] })] });
    }
    depth_s, "Depth of Market Data", 0, |s, i| {
        for k in 0..6 { s.o(k)[i] = f64::NAN; }
        if !s.sc.is_last_bar() { return; }
        for (side, k) in [(false, [0, 1, 4]), (true, [2, 3, 5])] {
            let v = s.sc.depth(side);
            for no in k { s.o(no)[..=i].fill(f64::NAN); }
            for (j, l) in v.iter().enumerate().take(i + 1) { (s.o(k[0])[i - j], s.o(k[1])[i - j], s.o(k[2])[i - j]) = (l.size, l.price, l.change); }
        }
    }
    ts_ba, "Time and Sales Bid & Ask", 0, |s, _i| { tape(&s, |_| true, |t| [t.bid, t.ask]); }
    ts_price, "Time and Sales Price", 0, |s, _i| { tape(&s, |t| sized(&s, t.qty), |t| [if t.side < 0 { t.price } else { f64::NAN }, if t.side > 0 { t.price } else { f64::NAN }, if t.side == 0 { t.price } else { f64::NAN }]); }
    ts_volume, "Time and Sales Volume", 0, |s, _i| { tape(&s, |t| sized(&s, t.qty), |t| [if t.side < 0 { t.qty } else { f64::NAN }, if t.side > 0 { t.qty } else { f64::NAN }, if t.side == 0 { t.qty } else { f64::NAN }]); }
    ts_time, "Time and Sales Time", 0, |s, i| {
        let zone = s.date(i) * 86_400 + s.b.time[i] as i64 - s.b.t[i] / 1_000_000_000;
        tape(&s, |t| sized(&s, t.qty), |t| { let q = (t.time / 1_000_000_000 + zone).rem_euclid(86_400); [(q / 3600 * 10_000 + q / 60 % 60 * 100 + q % 60) as f64] });
    }
    ts_bid, "Time and Sales Bid Size", 0, |s, _i| { tape(&s, |t| sized(&s, t.bid_size), |t| [t.bid_size]); }
    ts_ask, "Time and Sales Ask Size", 0, |s, _i| { tape(&s, |t| sized(&s, t.ask_size), |t| [t.ask_size]); }
    ts_bids, "Time and Sales Total Bid Size Depth", 0, |s, _i| { tape(&s, |t| sized(&s, t.bid_total), |t| [t.bid_total]); }
    ts_asks, "Time and Sales Total Ask Size Depth", 0, |s, _i| { tape(&s, |t| sized(&s, t.ask_total), |t| [t.ask_total]); }
    ba_lines, "Current Bid Ask Lines", 0, |s, _i| {
        let q = s.sc.quote();
        let ahead = if s.yes(2) { if s.n(3) == 0 { 10 } else { s.n(3) as i32 } } else { 0 };
        last_line(&s, 0, q.map_or(f64::NAN, |q| q.bid), s.int(0), s.yes(1), ahead);
        last_line(&s, 1, q.map_or(f64::NAN, |q| q.ask), s.int(0), s.yes(1), ahead);
    }
    price_line, "Current Price Line", 0, |s, i| {
        let v = if s.yes(5) { s.sc.quote().map_or(s.b.c[i], |q| q.last) } else { back(s.src(1), i, s.int(7).max(0) as usize) };
        last_line(&s, 0, v, s.int(0), s.yes(3), if s.yes(4) { if s.n(6) == 0 { 10 } else { s.n(6) as i32 } } else { 0 });
    }
    nines, "Trading the Nines", 6, |s, i| {
        let b = &s.b;
        for k in 0..2 { s.set(k, 0.0); }
        if i < 4 { return; }
        let (c, p) = (b.c[i], b.c[i - 4]);
        for (k, sign) in [(0, -1.0), (1, 1.0)] {
            let (ready, n) = (s.x(2 * k)[i - 1], s.x(2 * k + 1)[i - 1]);
            let beyond = (c - p) * sign > 0.0;
            let count = if ready > 0.0 && beyond { n + 1.0 } else { 0.0 };
            (s.x(2 * k)[i], s.x(2 * k + 1)[i]) = if count == 9.0 { (0.0, 0.0) } else if beyond { (ready, count) } else { (1.0, 0.0) };
            let far = |a: &[f64]| sign * a[i] >= (sign * a[i - 2]).max(sign * a[i - 3]) || sign * a[i - 1] >= (sign * a[i - 2]).max(sign * a[i - 3]);
            let perfect = count == 9.0 && if sign > 0.0 { far(b.h) } else { far(b.l) };
            let show = !s.sc.is_last_bar() && count > 0.0;
            let (c1, c2, size) = s.sc.look(k);
            let gap = |y: f64| if s.int(1) == 0 { s.f(0) * s.tick() } else { y.abs() * s.f(0) / 100.0 };
            let y = if sign > 0.0 { b.h[i] + gap(b.h[i]) } else { b.l[i] - gap(b.l[i]) };
            s.set(k, if show { count } else { 0.0 });
            s.sc.second(k, i, perfect);
            s.sc.text((i * 2 + k) as i32 + 1, i, y, &if show { format!("{count:.0}") } else { String::new() }, if perfect { c2 } else { c1 }, size.max(8), if sign > 0.0 { 9 } else { 5 });
        }
    }
    new_extreme, "New Daily High/Low Alert", 4, |s, i| {
        let new = s.new_day();
        for (k, v, name, small) in [(0usize, s.b.h[i], "High", "high"), (1, s.b.l[i], "Low", "low")] {
            let far = |a: f64, b: f64| if k == 0 { a.max(b) } else { a.min(b) };
            let day = if new { v } else { far(s.x(k)[i - 1], v) };
            let known = if s.x(2 + k)[i] != 0.0 { s.x(2 + k)[i] } else if new { day } else { s.x(k)[i - 1] };
            (s.x(k)[i], s.x(2 + k)[i]) = (day, day);
            if day != known && s.int(k) > 0 && s.sc.is_last_bar() && !s.sc.is_full_recalc() { s.sc.alert(&format!("New Daily {name}: {day:.6}. Previous {small}: {known:.6}"), s.int(k)); }
        }
    }
    trade_qty, "Trade Quantity Graph", 0, |s, _i| { s.set(0, s.sc.position().map_or(0.0, |p| p.order_qty)); }
    limits, "Trading Profit Management Status", 0, |s, i| {
        s.set(0, f64::NAN);
        if s.sc.is_last_bar() { let _ = i; s.label(0, &s.sc.name(-1, 1, 0).unwrap_or_default(), s.yes(3), s.yes(2), false); }
    }
    pl_text, "Trading: Profit/Loss Text", 0, |s, i| {
        if !s.sc.is_last_bar() { return; }
        let p = s.sc.position().unwrap_or_default();
        let (all, day) = (book(&s, false), book(&s, true));
        let (rate, m) = (s.f(4), |v: f64, q: f64| money(&s, v, q, s.int(3)));
        let mut t = vec![];
        let open = p.open_pl - rate * p.qty.abs() / 2.0;
        if s.yes(5) { t.push(format!("Open PL: {}", m(open, p.qty))); }
        if s.yes(6) { t.push(format!("Closed PL: {}", m(all.pl - rate * all.closed, all.closed))); }
        if s.yes(7) { let own = day.pl - rate * day.closed; t.push(if s.yes(8) { format!("Daily Net PL: {}", m(own + open, day.closed + p.qty.abs())) } else { format!("Daily PL: {}", m(own, day.closed)) }); }
        if s.yes(13) { t.push(format!("Total Trades: {}", all.trades)); }
        if s.yes(14) { t.push(format!("Total Filled Qty: {}", all.filled)); }
        if s.yes(15) { t.push(format!("Daily Trades: {}", day.trades)); }
        if s.yes(16) { t.push(format!("Daily Filled Qty: {}", day.filled)); }
        let from = s.b.t.partition_point(|x| *x <= all.since).max(1) - 1;
        let (h, l) = (s.b.h[from..=i].iter().cloned().fold(f64::MIN, f64::max), s.b.l[from..=i].iter().cloned().fold(f64::MAX, f64::min));
        let at = |y: f64| (y - p.price) * p.qty * s.sc.point_value();
        let (best, worst) = if p.qty == 0.0 { (0.0, 0.0) } else { (at(h).max(at(l)).max(0.0), at(h).min(at(l)).min(0.0)) };
        if s.yes(17) { t.push(format!("Max Open Profit: {}", m(best, p.qty))); }
        if s.yes(18) { t.push(format!("Max Open Loss: {}", m(worst, p.qty))); }
        if s.yes(19) { t.push(format!("FTF P/L: {}", m(day.flat, 0.0))); }
        if s.yes(20) && all.since > 0 { let q = ((s.sc.now() - all.since) / 1_000_000_000).max(0); t.push(format!("{}:{:02}:{:02}", q / 3600, q / 60 % 60, q % 60)); }
        if s.yes(21) { t.push(format!("AllSymbols Daily Net P/L: {}", m(p.account_pl, 0.0))); }
        let d = AfDraw { id: 1, kind: AF_TEXT_FIXED, bar1: (s.f(0) / 1.5).round() as i32, bar2: 0, y1: s.f(1), y2: 0.0, color: s.f(11) as u32, background: s.f(12) as u32, width: s.f(10) as u32, align: 16 + if s.yes(22) { 0 } else { 32 }, ..Default::default() };
        s.sc.draw(if s.yes(2) { AfDraw { kind: AF_TEXT_BAR, bar1: i as i32 + 2, ..d } } else { d }, &t.join("\n"));
    }
    sys_cross, "Trading System - Study Subgraph Crossover", 1, |s, i| {
        s.sets(&[(0, 0.0), (1, 0.0)]);
        let m = if s.yes(6) { if i == 0 { return; } i - 1 } else { i };
        let (Some(a), Some(b), true) = (s.sg(0), s.sg(1), s.yes(2) && m > 0) else { return };
        let (up, down) = (a[m - 1] <= b[m - 1] && a[m] > b[m], a[m - 1] >= b[m - 1] && a[m] < b[m]);
        (s.o(0)[m], s.o(1)[m]) = (up as i32 as f64, down as i32 as f64);
        let told = s.x(0)[m] != 0.0;
        if !(up || down) || told { return; }
        s.x(0)[m] = 1.0;
        if s.sc.is_full_recalc() { return; }
        let p = s.sc.position().unwrap_or_default();
        let side = if up { 1.0 } else { -1.0 };
        let q = p.order_qty.min(s.f(4).max(1.0));
        let why = "Subgraph Crossover";
        if p.qty == 0.0 { deal(&s, side * q, why); } else if p.qty * side < 0.0 && s.int(5) == 1 { s.sc.order(AfOrder { action: AF_ORDER_FLATTEN, ..Default::default() }); } else if p.qty * side < 0.0 && s.int(5) == 2 { deal(&s, side * (q + p.qty.abs()), why); }
    }
    sys_alert, "Trading System Based on Alert Condition", 3, |s, i| {
        s.sets(&[(0, 0.0), (1, 0.0)]);
        let m = if s.yes(5) { if i == 0 { return; } i - 1 } else { i };
        if !s.yes(0) || i + s.n(1) < s.sc.len() { return; }
        let Some(on) = s.sc.condition(m) else { return };
        let action = s.int(4);
        let (buy, side) = (action == 0 || action == 3, if action == 0 { 1.0 } else { -1.0 });
        if action < 4 { (s.o(0)[m], s.o(1)[m]) = ((on && buy) as i32 as f64, (on && !buy) as i32 as f64); }
        let state = on as i32 as f64;
        let changed = state != s.x(2)[0];
        s.x(2)[0] = state;
        let recalc = s.sc.is_full_recalc();
        if recalc { s.x(2)[0] = 0.0; }
        if !on || !changed || recalc || s.x(1)[m] != 0.0 && s.yes(15) { return; }
        let say = |t: &str| if s.yes(10) { s.sc.log(&format!("Alert condition system: {t}")); };
        let (t, a, z) = (s.b.time[i], s.int(13), s.int(14));
        if s.yes(12) && !if a <= z { (a..=z).contains(&t) } else { t >= a || t <= z } { s.x(2)[0] = 0.0; return say("not within the allowed time range"); }
        s.x(1)[m] = 1.0;
        let (p, day) = (s.sc.position().unwrap_or_default(), book(&s, true));
        let name = { let t = s.text(23); if t.is_empty() { "Alert condition system".into() } else { format!("Alert condition system ({t})") } };
        let cancel = |on: bool| if on && p.working > 0 { s.sc.order(AfOrder { action: AF_ORDER_CANCEL, ..Default::default() }); };
        match action {
            0 | 2 => {
                let against = p.qty * side < 0.0;
                if if side > 0.0 { day.longs >= s.int(8) } else { day.shorts >= s.int(9) } { return say("the maximum of trades for the day is reached"); }
                if against && !s.yes(17) || p.qty * side > 0.0 && !s.yes(18) { return say("a position exists"); }
                if p.working > 0 && !s.yes(19) && !s.yes(21) { return say("there are working orders"); }
                let room = s.f(7) - if against { 0.0 } else { p.qty.abs() };
                if room < 1.0 { return say("the maximum position is reached"); }
                cancel(s.yes(21) || against && s.yes(22));
                deal(&s, side * (p.order_qty.min(room) + if against { p.qty.abs() } else { 0.0 }), &name);
            }
            4 => { s.sc.order(AfOrder { action: AF_ORDER_FLATTEN, ..Default::default() }); }
            _ => {
                let long = action == 1;
                if if long { p.qty <= 0.0 } else { p.qty >= 0.0 } { if !s.yes(10) { s.x(2)[0] = 0.0; } return say("there is no position to leave"); }
                cancel(s.yes(11));
                deal(&s, -p.qty.signum() * p.order_qty.min(p.qty.abs()), &name);
            }
        }
    }
    manage, "Trade Management by Study", 3, |s, i| {
        if !s.yes(0) && i > 0 { s.x(2)[1] = 0.0; }
        let (Some(a), true) = (s.sg(2), s.yes(0) && s.sc.is_last_bar() && !s.sc.is_full_recalc()) else { return };
        let Some(p) = s.sc.position() else { return };
        if p.qty == 0.0 && i > 0 { s.x(2)[1] = 0.0; }
        let say = |t: &str| if s.yes(8) { s.sc.log(&format!("Trade Management by Study: {t}")); };
        if p.qty == 0.0 || s.int(7) == 1 && p.qty < 0.0 || s.int(7) == 2 && p.qty > 0.0 { return; }
        let closing = s.int(3) == 1;
        let now = s.sc.now() as f64 / 1e9;
        if s.x(1)[0] == 0.0 { s.x(1)[0] = now; }
        let at_once = !closing && s.yes(16) && i > 0 && s.x(2)[1] == 0.0;
        if closing && s.x(0)[i] != 0.0 || !closing && !at_once && (now - s.x(1)[0]).abs() < s.f(4) { return; }
        s.x(0)[i] = 1.0;
        s.x(1)[0] = now;
        let v = if closing { was(a, i) } else { a[i] };
        if !v.is_finite() || v == 0.0 && !s.yes(11) || v < 0.0 && !s.yes(12) { return say("the subgraph has no value to use"); }
        let stops = s.int(1) == 0;
        let off = -s.f(5) * s.tick() * p.qty.signum();
        let y = s.round(v + off, true);
        let last = s.x(2)[0];
        if stops && s.yes(9) && last != 0.0 && (y - last) * p.qty < 0.0 { return say("the stop would move back"); }
        s.x(2)[0] = y;
        if i > 0 { s.x(2)[1] = 1.0; }
        s.sc.order(AfOrder { action: AF_ORDER_MOVE, kind: if stops { 2 } else { 1 }, price: y, ..Default::default() });
        say(&format!("moved to {}", s.price(y)));
    }
    trig_limit, "Trading: Triggered Limit Order Entry", 0, |s, i| {
        for k in 0..3 { s.set(k, f64::NAN); }
        if !s.sc.is_last_bar() { return; }
        let mut h = Hold(s.sc.keep());
        let (last, gap) = (s.b.c[i], s.f(5) * s.tick());
        match s.sc.event() {
            Some((1, y)) => { h.drop_all(); h.0[1] = y; if s.yes(4) { let up = y >= last; (h.0[0], h.0[2]) = if up { (1.0, y - gap) } else { (-1.0, y + gap) }; } }
            Some((2, y)) if y >= h.0[1] => { (h.0[0], h.0[2], h.0[3]) = (-1.0, y, 0.0); }
            Some((3, y)) if y <= h.0[1] => { (h.0[0], h.0[2], h.0[3]) = (1.0, y, 0.0); }
            Some((2 | 3, _)) => s.sc.log("Triggered Limit Order: a sell price must be above the trigger price, a buy price below it"),
            Some((4, _)) => h.drop_all(),
            _ => {}
        }
        let side = h.0[0];
        if side != 0.0 && fresh(&s, &mut h).iter().any(|p| (p - h.0[1]) * side >= 0.0) {
            let q = s.sc.position().map_or(1.0, |p| p.order_qty);
            if s.sc.order(AfOrder { kind: 1, qty: side * q, price: h.0[2], ..Default::default() }) { s.sc.log(&format!("Triggered Limit Order: {} limit at {} (simulated)", if side > 0.0 { "buy" } else { "sell" }, s.price(h.0[2]))); } else { s.sc.log("Triggered Limit Order: automatic trading is off, no order was sent"); }
            h.drop_all();
        }
        trigger_lines(&s, &h, s.n(3), &[(0, 1), (1, 2)]);
        let t = if h.0[1] > 0.0 { format!("Trigger {}  {} {}", s.price(h.0[1]), if h.0[0] > 0.0 { "Buy Limit" } else if h.0[0] < 0.0 { "Sell Limit" } else { "set an order price" }, if h.0[2] > 0.0 { s.price(h.0[2]) } else { String::new() }) } else { String::new() };
        s.note(2, &t);
        s.sc.menu(1, "Set Trigger Price");
        if !s.yes(4) && h.0[1] > 0.0 { s.sc.menu(2, "Set Sell Order Price"); s.sc.menu(3, "Set Buy Order Price"); }
        if h.0[1] > 0.0 { s.sc.menu(4, "Cancel Triggered Limit Order"); }
    }
    trig_market, "Trading: Triggered Market Order for Trade Symbol", 0, |s, _i| {
        for k in 0..2 { s.set(k, f64::NAN); }
        if !s.sc.is_last_bar() { return; }
        let mut h = Hold(s.sc.keep());
        match s.sc.event() { Some((k @ (1 | 2), y)) => { h.drop_all(); (h.0[0], h.0[1]) = (if k == 1 { -1.0 } else { 1.0 }, y); } Some((3, _)) => h.drop_all(), _ => {} }
        let (side, y) = (h.0[0], h.0[1]);
        if side != 0.0 {
            if fresh(&s, &mut h).iter().any(|p| (p - y) * -side >= 0.0) { deal(&s, side * s.sc.position().map_or(1.0, |p| p.order_qty), "Triggered Market Order"); h.drop_all(); }
        }
        trigger_lines(&s, &h, s.n(2), &[(0, 1)]);
        s.note(1, &if h.0[0] != 0.0 { format!("{} at the market when {} trades", if h.0[0] > 0.0 { "Buy" } else { "Sell" }, s.price(h.0[1])) } else { String::new() });
        s.sc.menu(1, "Set Sell Order Trigger");
        s.sc.menu(2, "Set Buy Order Trigger");
        if h.0[0] != 0.0 { s.sc.menu(3, "Cancel Trigger"); }
    }
    trig_stop, "Trading: Triggered Stop Order", 0, |s, i| {
        for k in 0..2 { s.set(k, f64::NAN); }
        if !s.sc.is_last_bar() { return; }
        let mut h = Hold(s.sc.keep());
        match s.sc.event() {
            Some((1, y)) => { h.drop_all(); let up = y >= s.b.c[i]; let gap = s.f(2) * s.tick(); (h.0[0], h.0[1], h.0[2]) = if up { (1.0, y, y + gap) } else { (-1.0, y, y - gap) }; }
            Some((2, _)) => h.drop_all(),
            _ => {}
        }
        let side = h.0[0];
        if side != 0.0 && fresh(&s, &mut h).iter().any(|p| (p - h.0[1]) * side >= 0.0) {
            s.sc.order(AfOrder { kind: 2, qty: side * s.sc.position().map_or(1.0, |p| p.order_qty), price: h.0[2], ..Default::default() });
            s.sc.log(&format!("Triggered Stop Order: {} stop at {} (simulated)", if side > 0.0 { "buy" } else { "sell" }, s.price(h.0[2])));
            h.drop_all();
        }
        trigger_lines(&s, &h, s.n(0), &[(0, 1), (1, 2)]);
        s.sc.menu(1, "Set Stop Trigger Price");
        if h.0[0] != 0.0 { s.sc.menu(2, "Cancel Stop Order"); }
    }
    qty_stop, "Trading: Bid/Ask Quantity Triggered Stop Order", 0, |s, _i| {
        s.set(0, f64::NAN);
        if !s.sc.is_last_bar() { return; }
        let mut h = Hold(s.sc.keep());
        match s.sc.event() { Some((k @ (1 | 2), y)) => { h.drop_all(); (h.0[0], h.0[1]) = (if k == 1 { 1.0 } else { -1.0 }, y); } Some((3, _)) => h.drop_all(), _ => {} }
        if let (Some(q), true) = (s.sc.quote(), h.0[0] != 0.0) {
            let buy = h.0[0] > 0.0;
            let (p, size) = if buy { (q.ask, q.ask_size) } else { (q.bid, q.bid_size) };
            let past = (p - h.0[1]) * h.0[0] / s.tick();
            if past.abs() < 0.5 { h.0[4] = 1.0; }
            if h.0[4] != 0.0 && (past.abs() < 0.5 && size <= s.f(4) || past >= 0.5 && past <= 8.5) { deal(&s, h.0[0] * s.sc.position().map_or(1.0, |p| p.order_qty), "Quantity Triggered Stop"); h.drop_all(); }
            else if s.yes(5) { s.sc.log(&format!("Quantity Triggered Stop: price {} size {size}, stop {} at {} or less", s.price(p), s.price(h.0[1]), s.f(4))); }
        }
        trigger_lines(&s, &h, s.n(3), &[(0, 1)]);
        s.sc.menu(1, "Set Buy Stop Price");
        s.sc.menu(2, "Set Sell Stop Price");
        if h.0[0] != 0.0 { s.sc.menu(3, "Cancel Stop Order"); }
    }
}
