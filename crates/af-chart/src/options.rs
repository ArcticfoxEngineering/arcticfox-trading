use af_core::{Nanos, Opt};

const YEAR: f64 = 365.0 * 86_400.0 * 1e9;
const LEAST: f64 = 0.5 / 24.0 / 365.0;

pub fn years(from: Nanos, to: Nanos) -> f64 {
    ((to - from) as f64 / YEAR).max(LEAST)
}
fn pdf(x: f64) -> f64 {
    (-0.5 * x * x).exp() / (2.0 * std::f64::consts::PI).sqrt()
}
fn cdf(x: f64) -> f64 {
    let k = 1.0 / (1.0 + 0.2316419 * x.abs());
    let p = pdf(x) * k * (0.319381530 + k * (-0.356563782 + k * (1.781477937 + k * (-1.821255978 + k * 1.330274429))));
    if x >= 0.0 { 1.0 - p } else { p }
}
fn d1(f: f64, k: f64, t: f64, v: f64) -> f64 {
    ((f / k).ln() + 0.5 * v * v * t) / (v * t.sqrt())
}
pub fn price(f: f64, k: f64, t: f64, v: f64, call: bool) -> f64 {
    let d = d1(f, k, t, v);
    let e = d - v * t.sqrt();
    if call { f * cdf(d) - k * cdf(e) } else { k * cdf(-e) - f * cdf(-d) }
}
pub fn greeks(f: f64, k: f64, t: f64, v: f64, call: bool) -> (f64, f64) {
    let d = d1(f, k, t, v);
    (if call { cdf(d) } else { cdf(d) - 1.0 }, pdf(d) / (f * v * t.sqrt()))
}
pub fn implied(p: f64, f: f64, k: f64, t: f64, call: bool) -> Option<f64> {
    let (mut lo, mut hi) = (0.01, 8.0);
    if !(p > price(f, k, t, lo, call) && p < price(f, k, t, hi, call)) { return None; }
    for _ in 0..50 { let m = (lo + hi) / 2.0; if price(f, k, t, m, call) < p { lo = m } else { hi = m } }
    Some((lo + hi) / 2.0)
}

pub fn fill_iv(v: &mut [Opt], at: Nanos) {
    v.sort_by(|a, b| a.expiry.cmp(&b.expiry).then(a.strike.total_cmp(&b.strike)).then(b.call.cmp(&a.call)));
    let mut i = 0;
    while i < v.len() {
        let e = v[i].expiry;
        let n = v[i..].iter().take_while(|o| o.expiry == e).count();
        let w = &mut v[i..i + n];
        i += n;
        let t = years(at, e);
        let f = w.windows(2).filter(|p| p[0].strike == p[1].strike && p[0].price > 0.0 && p[1].price > 0.0).min_by(|a, b| (a[0].price - a[1].price).abs().total_cmp(&(b[0].price - b[1].price).abs())).map(|p| p[0].strike + p[0].price - p[1].price);
        let mut known: Vec<(f64, f64)> = vec![];
        if let Some(f) = f { for o in w.iter().filter(|o| o.price > 0.0 && o.call == (o.strike >= f)) { if let Some(q) = implied(o.price, f, o.strike, t, o.call) { known.push((o.strike, q)); } } }
        for o in w.iter_mut().filter(|o| o.iv <= 0.0) {
            let k = known.partition_point(|x| x.0 < o.strike);
            o.iv = match (k.checked_sub(1).and_then(|k| known.get(k)), known.get(k)) {
                (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (o.strike - a.0) / (b.0 - a.0),
                (Some(a), None) | (None, Some(a)) => a.1,
                _ => 0.0,
            };
        }
    }
}

pub fn fill_live(v: &mut [Opt], at: Nanos) -> usize {
    let mut n = 0;
    for w in v.chunk_by_mut(|a, b| a.expiry == b.expiry) {
        if !w.windows(2).any(|p| p[0].strike == p[1].strike && p[0].call != p[1].call && p[0].quote > 0.0 && p[1].quote > 0.0) { continue; }
        let mut q: Vec<Opt> = w.iter().map(|o| Opt { price: o.quote, iv: 0.0, ..o.clone() }).collect();
        fill_iv(&mut q, at);
        if q.iter().all(|o| o.iv <= 0.0) { continue; }
        for (o, q) in w.iter_mut().zip(q) {
            if q.iv > 0.0 { o.iv = q.iv; }
            if q.quote > 0.0 { o.price = q.quote; }
        }
        n += 1;
    }
    n
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Level {
    pub strike: f64,
    pub gex: [f64; 2],
    pub dex: [f64; 2],
    pub oi: [f64; 2],
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exposure {
    pub levels: Vec<Level>,
    pub gex: f64,
    pub dex: f64,
    pub flip: Option<f64>,
    pub walls: (Option<f64>, Option<f64>),
}

pub fn exposure(v: &[Opt], f: f64, now: Nanos, usual: f64) -> Exposure {
    let mut m = std::collections::BTreeMap::<i64, Level>::new();
    let live: Vec<(&Opt, f64, f64)> = v.iter().filter(|o| o.expiry > now && o.oi > 0.0 && o.strike > 0.0).map(|o| (o, years(now, o.expiry), if o.iv > 0.0 { o.iv } else { usual })).collect();
    if !(f > 0.0) { return Exposure::default(); }
    for (o, t, iv) in &live {
        let (d, g) = greeks(f, o.strike, *t, *iv, o.call);
        let (k, n) = (!o.call as usize, o.oi * o.size);
        let l = m.entry((o.strike * 1e8).round() as i64).or_insert(Level { strike: o.strike, ..Default::default() });
        l.gex[k] += g * n * f * f * 0.01 * if o.call { 1.0 } else { -1.0 };
        l.dex[k] += d * n * f;
        l.oi[k] += o.oi;
    }
    let levels: Vec<Level> = m.into_values().collect();
    let sum = |k: fn(&Level) -> [f64; 2]| levels.iter().map(|l| k(l)[0] + k(l)[1]).sum::<f64>();
    let parts: Vec<(f64, f64, f64)> = live.iter().map(|(o, t, iv)| { let s = iv * t.sqrt(); (o.strike.ln(), s, o.oi * o.size / s * if o.call { 1.0 } else { -1.0 }) }).collect();
    let at = |k: i32| { let x = f * (1.0 + k as f64 * 0.0025); let l = x.ln(); (x, x * parts.iter().map(|(k, s, n)| n * pdf((l - k) / s + s / 2.0)).sum::<f64>()) };
    let cross = |a: (f64, f64), b: (f64, f64)| ((a.1 < 0.0) != (b.1 < 0.0)).then(|| a.0 + (b.0 - a.0) * a.1 / (a.1 - b.1));
    let (mut lo, mut hi) = (at(0), at(0));
    let flip = (1..=30).find_map(|k| {
        let (l, h) = (at(-k), at(k));
        let found = [cross(l, lo), cross(hi, h)].into_iter().flatten().min_by(|a, b| (a - f).abs().total_cmp(&(b - f).abs()));
        (lo, hi) = (l, h);
        found
    });
    let best = |k: usize| levels.iter().filter(|l| l.gex[k] != 0.0).max_by(|a, b| a.gex[k].abs().total_cmp(&b.gex[k].abs())).map(|l| l.strike);
    Exposure { gex: sum(|l| l.gex), dex: sum(|l| l.dex), flip, walls: (best(0), best(1)), levels }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    pub strike: f64,
    pub expiry: Nanos,
    pub iv: f64,
    pub calls: f64,
    pub puts: f64,
}
pub fn held(v: &[Opt], usual: f64) -> Vec<Held> {
    let mut m = std::collections::BTreeMap::<(Nanos, i64), Held>::new();
    for o in v.iter().filter(|o| o.oi > 0.0 && o.strike > 0.0) {
        let h = m.entry((o.expiry, (o.strike * 1e8).round() as i64)).or_insert(Held { strike: o.strike, expiry: o.expiry, iv: 0.0, calls: 0.0, puts: 0.0 });
        if o.iv > 0.0 { h.iv = if h.iv > 0.0 { (h.iv + o.iv) / 2.0 } else { o.iv }; }
        if o.call { h.calls += o.oi * o.size; } else { h.puts += o.oi * o.size; }
    }
    m.into_values().map(|h| Held { iv: if h.iv > 0.0 { h.iv } else { usual }, ..h }).collect()
}
pub fn gamma_at(v: &[Held], x: f64, t: Nanos) -> f64 {
    v.iter().filter(|h| h.expiry > t).map(|h| greeks(x, h.strike, years(t, h.expiry), h.iv, true).1 * (h.calls - h.puts)).sum::<f64>() * x * x * 0.01
}
pub fn delta_at(v: &[Held], x: f64, t: Nanos, more: f64) -> f64 {
    v.iter().map(|h| {
        if h.expiry <= t { return if x > h.strike { h.calls } else { h.puts }; }
        let d = greeks(x, h.strike, years(t, h.expiry), (h.iv + more).max(0.01), true).0;
        d * h.calls + (1.0 - d) * h.puts
    }).sum()
}
pub fn max_pain(v: &[Held]) -> Option<f64> {
    let pay = |x: f64| v.iter().map(|h| h.calls * (x - h.strike).max(0.0) + h.puts * (h.strike - x).max(0.0)).sum::<f64>();
    v.iter().map(|h| h.strike).min_by(|a, b| pay(*a).total_cmp(&pay(*b)))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub t: (Nanos, Nanos),
    pub p: (f64, f64),
    pub cols: usize,
    pub rows: usize,
    pub v: Vec<f32>,
    pub flip: Vec<Option<f64>>,
    pub most: f32,
}
pub fn field(v: &[Held], t: (Nanos, Nanos), p: (f64, f64), cols: usize, rows: usize, spot: f64) -> Field {
    let (cols, rows) = (cols.max(2), rows.max(2));
    let mut f = Field { t, p, cols, rows, v: Vec::with_capacity(cols * rows), flip: vec![], most: 0.0 };
    let at = |r: usize| p.0 + (p.1 - p.0) * r as f64 / (rows - 1) as f64;
    let mut near = spot;
    for c in 0..cols {
        let now = t.0 + ((t.1 - t.0) as f64 * c as f64 / (cols - 1) as f64) as Nanos;
        let q: Vec<(f64, f64, f64)> = v.iter().filter(|h| h.expiry > now && h.calls != h.puts).map(|h| { let s = h.iv * years(now, h.expiry).sqrt(); (h.strike.ln() - 0.5 * s * s, 1.0 / s, (h.calls - h.puts) / s) }).collect();
        let col: Vec<f64> = (0..rows).map(|r| { let x = at(r); let l = x.ln(); q.iter().map(|(k, i, w)| { let d = (l - k) * i; if d.abs() > 6.0 { 0.0 } else { (-0.5 * d * d).exp() * w } }).sum::<f64>() * x * 0.01 * 0.398_942_280_4 }).collect();
        let cross = (1..rows).filter(|r| (col[r - 1] < 0.0) != (col[*r] < 0.0)).map(|r| at(r - 1) + (at(r) - at(r - 1)) * col[r - 1] / (col[r - 1] - col[r])).min_by(|a, b| (a - near).abs().total_cmp(&(b - near).abs()));
        near = cross.unwrap_or(near);
        f.flip.push(cross);
        f.v.extend(col.iter().map(|x| *x as f32));
    }
    let mut a: Vec<f32> = f.v.iter().map(|x| x.abs()).collect();
    let k = a.len() * 97 / 100;
    f.most = *a.select_nth_unstable_by(k, f32::total_cmp).1;
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    const DAY: Nanos = 86_400_000_000_000;

    #[test]
    fn quotes_take_the_place_of_the_settlement() {
        let o = |k: f64, d: i64, call: bool, iv: f64, now: f64| Opt { strike: k, expiry: d * DAY, call, oi: 1.0, size: 1.0, price: price(100.0, k, years(0, d * DAY), iv, call), quote: if now > 0.0 { price(102.0, k, years(DAY, d * DAY), now, call) } else { 0.0 }, ..Default::default() };
        let mut v: Vec<Opt> = [(95.0, 0.0), (100.0, 0.3), (105.0, 0.3), (110.0, 0.0)].into_iter().flat_map(|(k, q)| [true, false].map(|c| o(k, 10, c, 0.2, q))).collect();
        v.extend([o(100.0, 20, true, 0.2, 0.3), o(100.0, 20, false, 0.2, 0.0)]);
        fill_iv(&mut v, 0);
        assert!(v.iter().all(|o| (o.iv - 0.2).abs() < 1e-6));
        assert_eq!(fill_live(&mut v, DAY), 1);
        assert!(v.iter().all(|o| (o.iv - if o.expiry == 10 * DAY { 0.3 } else { 0.2 }).abs() < 1e-6), "{v:?}");
    }
    #[test]
    fn model_prices_and_their_volatility() {
        assert!((price(100.0, 100.0, 1.0, 0.2, true) - 7.9656).abs() < 1e-3);
        for (k, call) in [(90.0, true), (100.0, false), (115.0, true), (80.0, false)] {
            let p = price(100.0, k, 0.1, 0.35, call);
            assert!((implied(p, 100.0, k, 0.1, call).unwrap() - 0.35).abs() < 1e-6);
            let (h, (d, g)) = (0.01, greeks(100.0, k, 0.1, 0.35, call));
            let (a, b) = (price(100.0 + h, k, 0.1, 0.35, call), price(100.0 - h, k, 0.1, 0.35, call));
            assert!((d - (a - b) / (2.0 * h)).abs() < 1e-4 && (g - (a - 2.0 * p + b) / (h * h)).abs() < 2e-2, "{g} {}", (a - 2.0 * p + b) / (h * h));
        }
        assert!((price(100.0, 95.0, 0.3, 0.25, true) - price(100.0, 95.0, 0.3, 0.25, false) - 5.0).abs() < 1e-6);
        assert_eq!(implied(0.5, 100.0, 90.0, 0.1, true), None);
    }

    #[test]
    fn volatility_comes_from_the_side_out_of_the_money() {
        let t = years(0, 10 * DAY);
        let smile = |k: f64| 0.2 + (100.0 - k) * 0.004;
        let mut v: Vec<Opt> = (85..=115).step_by(5).flat_map(|k| [true, false].map(|call| Opt { strike: k as f64, expiry: 10 * DAY, call, oi: 1.0, size: 1.0, iv: 0.0, price: price(101.3, k as f64, t, smile(k as f64), call), ..Default::default() })).collect();
        v.push(Opt { strike: 97.5, expiry: 10 * DAY, call: true, oi: 1.0, size: 1.0, ..Default::default() });
        fill_iv(&mut v, 0);
        for o in &v { assert!((o.iv - smile(o.strike)).abs() < 2e-3, "{o:?}"); }
    }

    #[test]
    fn hedgers_and_the_map_agree_with_the_sums() {
        let o = |k: f64, call: bool, oi: f64, d: i64| Opt { strike: k, expiry: d * DAY, call, oi, size: 50.0, iv: 0.15, ..Default::default() };
        let v = [o(7500.0, true, 900.0, 7), o(7300.0, false, 800.0, 7), o(7400.0, true, 300.0, 1), o(7400.0, false, 500.0, 1), o(7350.0, false, 0.0, 1)];
        let h = held(&v, 0.2);
        assert_eq!((h.len(), h[0].calls, h[0].puts), (3, 15_000.0, 25_000.0));
        let e = exposure(&v, 7390.0, 0, 0.2);
        assert!((gamma_at(&h, 7390.0, 0) / e.gex - 1.0).abs() < 1e-9);
        let step = (delta_at(&h, 7390.5, 0, 0.0) - delta_at(&h, 7389.5, 0, 0.0)) * 7390.0 * 7390.0 * 0.01;
        assert!((step / e.gex - 1.0).abs() < 1e-3, "{step} {}", e.gex);
        assert!((delta_at(&h[..1], 7450.0, 2 * DAY, 0.0) - 15_000.0).abs() < 1e-9 && (delta_at(&h[..1], 7350.0, 2 * DAY, 0.0) - 25_000.0).abs() < 1e-9);
        assert_eq!(max_pain(&h[..1]), Some(7400.0));
        let f = field(&h, (0, DAY / 2), (7200.0, 7600.0), 5, 41, 7390.0);
        for (c, r) in [(0, 0), (0, 19), (2, 20), (4, 33)] {
            let (x, t) = (7200.0 + 10.0 * r as f64, DAY / 8 * c as i64);
            let (a, b) = (f.v[c * 41 + r] as f64, gamma_at(&h, x, t));
            assert!((a - b).abs() < 1e-3 * f.most as f64 + 1.0, "{c} {r}: {a} {b}");
        }
        assert!((f.flip[0].unwrap() - e.flip.unwrap()).abs() < 12.0);
    }

    #[test]
    fn exposure_by_strike_with_flip_and_walls() {
        let o = |k: f64, call: bool, oi: f64| Opt { strike: k, expiry: 7 * DAY, call, oi, size: 50.0, iv: 0.15, ..Default::default() };
        let v = [o(7500.0, true, 9000.0), o(7450.0, true, 2000.0), o(7300.0, false, 9000.0), o(7350.0, false, 2000.0), o(7400.0, true, 0.0)];
        let e = exposure(&v, 7400.0, 0, 0.2);
        assert_eq!((e.levels.len(), e.walls), (4, (Some(7500.0), Some(7300.0))));
        assert!((e.flip.unwrap() - 7400.0).abs() < 25.0);
        assert!(exposure(&v, 7480.0, 0, 0.2).gex > 0.0 && exposure(&v, 7320.0, 0, 0.2).gex < 0.0);
        let g = greeks(7400.0, 7500.0, years(0, 7 * DAY), 0.15, true);
        assert!((e.levels[3].gex[0] - g.1 * 9000.0 * 50.0 * 7400.0f64.powi(2) * 0.01).abs() < 1.0 && (e.levels[3].dex[0] - g.0 * 9000.0 * 50.0 * 7400.0).abs() < 1.0);
        assert_eq!(exposure(&v, 7400.0, 8 * DAY, 0.2), Exposure::default());
    }
}
