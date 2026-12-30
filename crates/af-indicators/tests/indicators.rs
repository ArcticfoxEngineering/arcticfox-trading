use af_chart::study_host::*;
use af_core::Bar;
use af_sdk::sys::{AfOrder, AfPosition, AfQuote, AfTrade};
use std::path::PathBuf;

const MIN: i64 = 60_000_000_000;
const N: f64 = f64::NAN;

fn dll() -> PathBuf {
    let name = format!("{}arcticfox_indicators_64{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let t = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"));
    let prof = t.join(if cfg!(debug_assertions) { "debug" } else { "release" });
    let mut hits: Vec<PathBuf> = std::fs::read_dir(prof.join("build"))
        .into_iter().flatten().flatten()
        .flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
        .map(|d| d.path().join("out").join(&name))
        .chain([prof.join(&name)])
        .filter(|p| p.exists())
        .collect();
    hits.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    hits.pop().expect("indicator DLL not built")
}
fn host() -> StudyHost {
    let mut h = StudyHost::default();
    h.load(&dll(), None, true).unwrap();
    h
}
fn bar(i: usize, o: i64, h: i64, l: i64, c: i64, v: i64) -> Bar {
    Bar { ts: i as i64 * MIN, o, h, l, c, vol: v as u64, bid_vol: (v / 2) as u64, ask_vol: (v - v / 2) as u64, trades: (1 + v / 10) as u32, near: [0; 2] }
}
fn flat(c: &[i64]) -> Vec<Bar> {
    c.iter().enumerate().map(|(i, &c)| bar(i, c, c, c, c, 10)).collect()
}
fn walk(n: usize) -> Vec<Bar> {
    let (mut x, mut p) = (12345u64, 50_000i64);
    (0..n).map(|i| {
        let mut r = || { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((x >> 33) % 21) as i64 - 10 };
        let o = p;
        p += r();
        let (h, l) = (o.max(p) + r().abs(), o.min(p) - r().abs());
        bar(i, o, h, l, p, 100 + (r().abs() * 20))
    }).collect()
}
fn run(id: &str, inputs: &[(usize, f64)], bars: &[Bar], tick: f64, sg: usize) -> Vec<f64> {
    let h = host();
    let mut s = StudyInstance::new(h.find(&format!("arcticfox.{id}")).unwrap_or_else(|| panic!("{id}")));
    for &(k, v) in inputs { s.set_input(k, v); }
    s.calc(bars, tick, true);
    assert_eq!(s.failed, None, "{id}");
    s.output(sg).to_vec()
}
fn near(a: f64, b: f64, tol: f64, what: &str) { assert!((a - b).abs() <= tol, "{what}: got {a}, want {b}"); }

#[test]
fn catalogue_is_big_and_ids_unique() {
    let h = host();
    let ids: Vec<String> = h.all().map(|s| s.id.clone()).collect();
    let mut u = ids.clone();
    u.sort();
    u.dedup();
    assert_eq!(u.len(), ids.len(), "duplicate ids");
    assert!(ids.len() >= 100, "only {}", ids.len());
}

#[test]
fn every_indicator_is_stable_and_incremental() {
    let h = host();
    let bars = walk(400);
    let mut bad: Vec<String> = vec![];
    for info in h.all() {
        let mut full = StudyInstance::new(info);
        full.calc(&bars, 1.0, true);
        if let Some(e) = &full.failed { bad.push(format!("{} failed: {e}", info.id)); continue; }
        let mut inc = StudyInstance::new(info);
        inc.calc(&bars[..250], 1.0, true);
        inc.calc(&bars, 1.0, false);
        if let Some(e) = &inc.failed { bad.push(format!("{} failed incrementally: {e}", info.id)); continue; }
        let lives = info.id == "arcticfox.t_project";
        'sg: for g in 0..full.subgraphs().len() {
            for (k, (a, b)) in full.output(g).iter().zip(inc.output(g)).enumerate() {
                if a.is_infinite() { bad.push(format!("{} sg{g} bar {k} infinite", info.id)); break 'sg; }
                if !(lives || (a.is_nan() && b.is_nan()) || (a - b).abs() <= 1e-6 * a.abs().max(1.0)) { bad.push(format!("{} sg{g} bar {k}: full {a} vs incremental {b}", info.id)); break 'sg; }
            }
        }
    }
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn moving_averages_of_a_constant_are_that_constant() {
    let b = flat(&[100; 120]);
    for id in ["simple", "exponential", "weighted", "smoothed", "wilders", "linreg", "tsf", "median", "triangular", "hull", "dema", "tema", "zero_lag_ema", "t3", "adaptive", "vwma", "cumulative"] {
        let o = run(id, &[], &b, 1.0, 0);
        near(*o.last().unwrap(), 100.0, 1e-9, id);
    }
}

#[test]
fn bollinger_on_a_ramp() {
    let b = flat(&[1, 2, 3, 4, 5]);
    let inp = [(0, 3.0), (1, 5.0), (2, 2.0)];
    near(run("bollinger.ind", &inp, &b, 1.0, 1)[4], 3.0, 1e-12, "mid");
    near(run("bollinger.ind", &inp, &b, 1.0, 0)[4], 3.0 + 2.0 * 2f64.sqrt(), 1e-12, "top");
    near(run("bollinger.ind", &inp, &b, 1.0, 2)[4], 3.0 - 2.0 * 2f64.sqrt(), 1e-12, "bottom");
}

#[test]
fn rsi_matches_the_textbook_example() {
    let c: [f64; 15] = [44.34, 44.09, 44.15, 43.61, 44.33, 44.83, 45.10, 45.42, 45.84, 46.08, 45.89, 46.03, 45.61, 46.28, 46.28];
    let b = flat(&c.iter().map(|v| (v * 100.0).round() as i64).collect::<Vec<_>>());
    let o = run("rsi.ind", &[(0, 3.0), (1, 14.0)], &b, 0.01, 0);
    near(o[14], 70.5, 0.3, "RSI(14)");
    assert!(o[13].is_nan());
}

#[test]
fn williams_r_and_stochastic_bounds() {
    let b = walk(300);
    for v in run("williams_r", &[(0, 10.0)], &b, 1.0, 0).iter().filter(|v| !v.is_nan()) { assert!((-100.0..=0.0).contains(v)); }
    for v in run("stoch_fast", &[], &b, 1.0, 0).iter().filter(|v| !v.is_nan()) { assert!((0.0..=100.0).contains(v)); }
    for v in run("rsi.ind", &[], &b, 1.0, 0).iter().filter(|v| !v.is_nan()) { assert!((0.0..=100.0).contains(v)); }
    for v in run("mfi", &[], &b, 1.0, 0).iter().filter(|v| !v.is_nan()) { assert!((0.0..=100.0).contains(v)); }
}

#[test]
fn trend_indicators_see_a_trend() {
    let up: Vec<Bar> = (0..120).map(|i| bar(i, 1000 + i as i64 * 10, 1000 + i as i64 * 10 + 6, 1000 + i as i64 * 10 - 4, 1000 + i as i64 * 10 + 5, 100)).collect();
    let dip = run("dmi", &[], &up, 1.0, 0);
    let dim = run("dmi", &[], &up, 1.0, 1);
    assert!(dip[119] > dim[119], "DI+ {} DI- {}", dip[119], dim[119]);
    assert!(run("adx", &[], &up, 1.0, 0)[119] > 50.0);
    let sar = run("parabolic_sar", &[], &up, 1.0, 0);
    assert!(sar[119] < up[119].l as f64, "SAR below price in an uptrend");
    let st = run("supertrend", &[], &up, 1.0, 0);
    assert!(st[119] < up[119].c as f64);
    let ao = run("aroon", &[], &up, 1.0, 0);
    near(ao[119], 100.0, 1e-9, "aroon up");
    assert!(run("obv", &[], &up, 1.0, 0)[119] > 0.0);
}

#[test]
fn donchian_keltner_and_cci() {
    let b = walk(200);
    let d = run("donchian", &[(0, 20.0)], &b, 1.0, 0);
    let hi = b[181..=200 - 1].iter().map(|x| x.h).max().unwrap() as f64;
    near(d[199], hi, 1e-9, "20-bar high");
    let k = (run("keltner", &[], &b, 1.0, 1)[199], run("keltner", &[], &b, 1.0, 0)[199], run("keltner", &[], &b, 1.0, 2)[199]);
    assert!(k.0 > k.1 && k.1 > k.2);
    assert!(run("cci", &[], &b, 1.0, 0)[199].is_finite());
}

#[test]
fn warmup_is_nan_not_zero() {
    let b = walk(50);
    let o = run("simple", &[(1, 10.0)], &b, 1.0, 0);
    assert!(o[8].is_nan() && !o[9].is_nan());
    let _ = N;
}

#[test]
fn tpo_levels_carry_the_prior_session() {
    let b = walk(3000);
    let poc = run("tpo_levels", &[], &b, 1.0, 0);
    let (vah, val) = (run("tpo_levels", &[], &b, 1.0, 1), run("tpo_levels", &[], &b, 1.0, 2));
    assert!(poc[1439].is_nan(), "no prior session on day 1");
    let day1 = &b[..1440];
    let (hi, lo) = (day1.iter().map(|x| x.h).max().unwrap() as f64, day1.iter().map(|x| x.l).min().unwrap() as f64);
    for i in [1440, 2000, 2879] {
        assert!(poc[i] >= lo && poc[i] <= hi && val[i] <= poc[i] && poc[i] <= vah[i], "bar {i}: {} {} {}", val[i], poc[i], vah[i]);
        assert_eq!(poc[i], poc[1440], "levels stay fixed inside a session");
    }
    assert_ne!(poc[2880], poc[1440]);
    let (ibh, ibl) = (run("tpo_levels", &[], &b, 1.0, 3), run("tpo_levels", &[], &b, 1.0, 4));
    assert!(ibh[1500] >= ibl[1500]);
}


#[derive(Default)]
struct Market {
    lines: [Vec<f64>; 2],
    when: Vec<bool>,
    pos: std::cell::Cell<f64>,
    trades: Vec<AfTrade>,
    orders: std::cell::RefCell<Vec<AfOrder>>,
}
impl HostData for Market {
    fn study(&self, id: i32, _sg: usize) -> Option<&[f64]> {
        self.lines.get(id as usize - 1).map(|v| &v[..])
    }
    fn condition(&self, bar: usize) -> Option<bool> {
        self.when.get(bar).copied()
    }
    fn position(&self) -> Option<AfPosition> {
        Some(AfPosition { qty: self.pos.get(), price: 100.0, order_qty: 3.0, ..Default::default() })
    }
    fn trades(&self) -> &[AfTrade] {
        &self.trades
    }
    fn quote(&self) -> Option<AfQuote> {
        Some(AfQuote { bid: 99.0, ask: 100.0, bid_size: 5.0, ask_size: 50.0, ..Default::default() })
    }
    fn order(&self, o: AfOrder) -> bool {
        self.orders.borrow_mut().push(o);
        true
    }
}
fn step(s: &mut StudyInstance, bars: &[Bar], m: &Market, full: bool) {
    let (day, time): (Vec<i32>, Vec<i32>) = bars.iter().map(|b| (0, (b.ts / 1_000_000_000) as i32)).unzip();
    s.calc_with(&CalcIn { bars, day: &day, time: &time, tick: 1.0, unit: 1.0, point: 1.0, secs: 60, chart: 1, session: [0, 86_399, -1, -1], now: bars.last().unwrap().ts, data: Some(m), ..Default::default() }, full);
    assert_eq!(s.failed, None);
}
fn live(id: &str, set: &[(usize, f64)], m: &Market) -> Vec<AfOrder> {
    let (h, bars) = (host(), walk(80));
    let mut s = StudyInstance::new(h.find(&format!("arcticfox.t_{id}")).unwrap());
    for (k, v) in set { s.set_input(*k, *v); }
    step(&mut s, &bars[..60], m, true);
    assert!(m.orders.borrow().is_empty(), "{id} ordered over old bars");
    for n in 60..=80 { for _ in 0..2 { step(&mut s, &bars[..n], m, false); } }
    m.orders.take()
}

#[test]
fn a_crossing_is_traded_once_and_only_when_switched_on() {
    let line = |f: &dyn Fn(usize) -> f64| (0..80).map(f).collect::<Vec<_>>();
    let m = Market { lines: [line(&|i| if i < 30 || (50..70).contains(&i) { 1.0 } else { 3.0 }), line(&|_| 2.0)], ..Default::default() };
    let set = [(0, 1.0), (1, 2.0), (63, 1.0), (62, 1.0), (4, 10.0)];
    assert_eq!(live("sys_cross", &set, &m), []);
    let on = [&set[..], &[(2, 1.0)]].concat();
    let o = live("sys_cross", &on, &m);
    assert_eq!(o.iter().map(|o| (o.action, o.kind, o.qty)).collect::<Vec<_>>(), [(0, 0, 3.0)], "one purchase at the market");
    for (what, want) in [(0.0, vec![]), (1.0, vec![(1, 0.0)]), (2.0, vec![(0, 5.0)])] {
        m.pos.set(-2.0);
        let o = live("sys_cross", &[&on[..], &[(5, what)]].concat(), &m);
        assert_eq!(o.iter().map(|o| (o.action, o.qty)).collect::<Vec<_>>(), want, "action {what}");
    }
}
#[test]
fn an_alert_condition_trades_when_it_turns_true() {
    let m = Market { when: (0..80).map(|i| (20..40).contains(&i) || (65..68).contains(&i) || i >= 74).collect(), ..Default::default() };
    let on = [(0, 1.0), (7, 10.0), (8, 9.0), (9, 9.0)];
    assert_eq!(live("sys_alert", &on, &m).iter().map(|o| o.qty).collect::<Vec<_>>(), [3.0, 3.0]);
    let sell = [&on[..], &[(4, 2.0)]].concat();
    assert_eq!(live("sys_alert", &sell, &m).iter().map(|o| o.qty).collect::<Vec<_>>(), [-3.0, -3.0]);
    assert_eq!(live("sys_alert", &[&on[..], &[(7, 1.0)]].concat(), &m).iter().map(|o| o.qty).collect::<Vec<_>>(), [1.0, 1.0]);
    m.pos.set(3.0);
    assert_eq!(live("sys_alert", &on, &m), []);
    assert_eq!(live("sys_alert", &[&on[..], &[(4, 1.0)]].concat(), &m).iter().map(|o| o.qty).collect::<Vec<_>>(), [-3.0, -3.0]);
    m.pos.set(-3.0);
    assert_eq!(live("sys_alert", &[&on[..], &[(4, 1.0)]].concat(), &m), []);
}
#[test]
fn stops_follow_a_study_one_way() {
    let m = Market { lines: [(0..80).map(|i| if (66..70).contains(&i) { 60.0 } else { i as f64 }).collect(), vec![0.0; 80]], ..Default::default() };
    m.pos.set(1.0);
    let set = [(0, 1.0), (2, 1.0), (63, 1.0), (9, 1.0)];
    let o = live("manage", &set, &m);
    assert!(o.len() > 10 && o.iter().all(|o| o.action == 3 && o.kind == 2), "{o:?}");
    assert!(o.windows(2).all(|w| w[1].price >= w[0].price), "a stop went back");
    assert_eq!(o[1].price, 57.0);
}
#[test]
fn a_trigger_price_sends_the_order_once() {
    let bars = walk(60);
    let last = bars[59].c as f64;
    let h = host();
    let trade = |p: f64, k: i64| AfTrade { time: bars[59].ts + k, price: p, qty: 1.0, side: 1, ..Default::default() };
    for (id, extra, want) in [("trig_limit", vec![(4usize, 1.0), (5, 4.0)], (1, last + 6.0)), ("trig_stop", vec![(2, 4.0)], (2, last + 14.0)), ("trig_market", vec![], (0, 0.0))] {
        let mut s = StudyInstance::new(h.find(&format!("arcticfox.t_{id}")).unwrap());
        for (k, v) in extra { s.set_input(k, v); }
        let mut m = Market { trades: vec![trade(last, 1)], ..Default::default() };
        step(&mut s, &bars, &m, true);
        let sell = id == "trig_market";
        let e = s.menu().iter().find(|e| if sell { e.1.contains("Sell") } else { e.1.contains("Set") && !e.1.contains("Sell") }).unwrap().0;
        s.choose(e, last + 10.0);
        step(&mut s, &bars, &m, false);
        assert!(s.menu().iter().any(|e| e.1.starts_with("Cancel")), "{id}: {:?}", s.menu());
        for (k, p) in [(2, 5.0), (3, 9.0)] { m.trades.push(trade(last + p, k)); step(&mut s, &bars, &m, false); }
        assert!(m.orders.borrow().is_empty(), "{id} fired early");
        for (k, p) in [(4, 10.0), (5, 12.0)] { m.trades.push(trade(last + p, k)); step(&mut s, &bars, &m, false); }
        let o = m.orders.take();
        assert_eq!(o.iter().map(|o| (o.kind, o.price, o.qty)).collect::<Vec<_>>(), [(want.0, want.1, if sell { -3.0 } else { 3.0 })], "{id}");
        assert!(!s.menu().iter().any(|e| e.1.starts_with("Cancel")));
    }
}

#[test]
fn divergences_are_found_and_only_the_latest_stay() {
    let bars = walk(1500);
    let h = host();
    let id = "arcticfox.t_diverge";
    let mut s = StudyInstance::new(h.find(id).unwrap());
    s.calc(&bars, 1.0, true);
    assert_eq!(s.failed, None);
    let n: Vec<usize> = (5..9).map(|k| s.output(k).iter().filter(|v| **v > 0.0).count()).collect();
    assert!(n.iter().all(|n| *n > 3), "{n:?}");
    let ends = |s: &StudyInstance| { let mut v: Vec<i32> = s.draws().iter().filter(|d| d.kind == af_sdk::sys::AF_LINE).map(|d| d.bar.1).collect(); v.sort_unstable(); v.dedup(); v };
    let all = ends(&s);
    let mut s = StudyInstance::new(h.find(id).unwrap());
    s.set_input(38, 2.0);
    for k in 1400..=bars.len() { s.calc(&bars[..k], 1.0, k == 1400); }
    assert!(all.len() > 50 && ends(&s) == all[all.len() - 2..], "{:?} {:?}", ends(&s), &all[all.len() - 4..]);
}

#[test]
fn table_studies_by_hand() {
    type B = (i64, i64, i64, i64, i64);
    let same = |n: usize, p: i64| vec![(p, p, p, p, 10); n];
    let close = |c: &[i64]| c.iter().map(|&p| (p, p, p, p, 10)).collect::<Vec<B>>();
    let range = |r: &[(i64, i64)]| r.iter().map(|&(h, l)| (l, h, l, h, 10)).collect::<Vec<B>>();
    let cases: Vec<(&str, Vec<(usize, f64)>, Vec<B>, f64, Vec<(usize, usize, f64)>)> = vec![
        ("1 Divided by Price", vec![], vec![(10, 20, 5, 8, 10)], 1.0, vec![(0, 0, 0.1), (1, 0, 0.2), (2, 0, 0.05), (3, 0, 0.125), (6, 0, 1.0 / 10.75), (8, 0, 0.08)]),
        ("Accumulation/Distribution", vec![], vec![(9, 12, 8, 11, 100), (9, 12, 8, 11, 0)], 1.0, vec![(0, 0, 0.005), (0, 1, 0.005)]),
        ("Accumulation/Distribution Flow", vec![(3, 3.0), (4, 0.0)], vec![(9, 9, 9, 9, 5), (10, 12, 10, 11, 100), (9, 9, 9, 9, 5), (9, 9, 9, 9, 5)], 1.0, vec![(0, 2, N), (0, 3, 5050.0)]),
        ("Bill Williams AC", vec![], same(51, 100), 1.0, vec![(3, 49, N), (3, 50, 13.647059), (0, 50, 13.647059), (1, 50, N)]),
        ("Bill Williams Fractals", vec![], vec![(4, 5, 4, 5, 9), (5, 6, 5, 6, 9), (8, 9, 7, 8, 9), (6, 7, 6, 6, 9), (5, 6, 5, 5, 9)], 1.0, vec![(0, 2, 9.04), (1, 2, N)]),
        ("Bollinger Squeeze 3", vec![(2, 2.0)], vec![(10, 11, 9, 10, 9), (12, 13, 11, 12, 9), (10, 11, 9, 10, 9), (12, 13, 11, 12, 9)], 1.0, vec![(0, 3, 4.0 / 9.0)]),
        ("Chande Momentum Oscillator", vec![(1, 2.0)], close(&[10, 11, 11]), 1.0, vec![(0, 0, N), (0, 1, N), (0, 2, 100.0)]),
        ("Fisher Transform", vec![], same(12, 50), 1.0, vec![(1, 11, 0.0)]),
        ("Gann Trend Oscillator", vec![], range(&[(10, 5), (11, 6), (11, 6), (10, 5)]), 1.0, vec![(0, 0, 0.0), (0, 1, 1.0), (0, 2, 0.0), (0, 3, -1.0)]),
        ("Horizontal Lines at Increment", vec![(0, 10.0), (1, 2.0), (3, 1.0), (4, 4.0), (8, 2.0)], same(3, 5), 1.0, vec![(0, 0, N), (0, 1, 10.0), (1, 2, 12.0), (2, 2, 8.0), (3, 2, 14.0)]),
        ("True Strength Index", vec![(3, 2.0), (4, 1.0)], close(&[10, 12, 11, 14]), 1.0, vec![(0, 3, 0.5)]),
        ("Inside Bar", vec![], range(&[(10, 5), (9, 6)]), 1.0, vec![(0, 1, 9.0)]),
        ("Inside Or Equals Bar", vec![], range(&[(10, 5), (10, 5)]), 1.0, vec![(0, 1, 10.0)]),
        ("Outside Bar", vec![], range(&[(10, 5), (12, 4)]), 1.0, vec![(0, 1, 12.0)]),
        ("Demarker", vec![(0, 2.0)], range(&[(10, 5), (11, 5), (11, 4)]), 1.0, vec![(0, 1, 1.0), (0, 2, 0.5)]),
        ("Hurst Bands", vec![], same(40, 100), 1.0, vec![(2, 30, 100.05), (3, 30, 99.95)]),
        ("Study Subgraph Invert", vec![], close(&[8, 1, 0]), 0.5, vec![(0, 0, 0.25), (0, 1, 2.0), (0, 2, N)]),
        ("Volume Weighted Average Price", vec![], vec![(100, 100, 100, 100, 10), (110, 110, 110, 110, 30)], 1.0, vec![(0, 1, 107.5)]),
        ("Double Stochastic", vec![], same(60, 100), 1.0, vec![(0, 59, 0.0)]),
        ("Stochastic Bands", vec![], same(60, 100), 1.0, vec![(0, 59, 100.0)]),
        ("Linear Estimation", vec![(1, 3.0)], close(&[1, 2, 3]), 1.0, vec![(0, 2, 1.0), (1, 2, 0.0)]),
        ("Moving Average - Block", vec![(0, 2.0)], vec![(9, 10, 8, 9, 9), (10, 11, 9, 10, 9), (11, 12, 10, 11, 9)], 1.0, vec![(4, 0, N), (4, 1, 10.0), (9, 1, 9.0), (4, 2, 11.0), (9, 2, 10.0)]),
        ("Moving Average - Elastic Volume Weighted", vec![(0, 0.0), (1, 2.0)], vec![(5, 5, 5, 5, 0), (6, 6, 6, 6, 0)], 1.0, vec![(0, 1, 0.0), (1, 1, 0.0), (2, 1, 0.0)]),
        ("Moving Average - Simple Skip Zeros", vec![(3, 3.0)], close(&[0, 4, 0, 6, 0, 0, 0]), 1.0, vec![(0, 1, N), (0, 2, 4.0), (0, 3, 5.0), (0, 6, 0.0)]),
        ("Moving Average - Cumulative", vec![], close(&[2, 4, 6]), 1.0, vec![(0, 0, N), (0, 1, 3.0), (0, 2, 4.0)]),
        ("Elliott Waves", vec![], close(&[5, 6, 8, 6, 7, 8, 7]), 1.0, vec![(0, 1, 6.0), (0, 2, 8.0), (0, 4, 0.0), (1, 3, 0.0)]),
        ("Kaufman Efficiency Ratio", vec![(1, 2.0)], close(&[10, 12, 11]), 1.0, vec![(0, 0, 0.0), (0, 1, 1.0), (0, 2, 1.0 / 3.0)]),
        ("Laguerre Filter", vec![], close(&[10]), 1.0, vec![(0, 0, 10.0), (1, 0, 0.056)]),
        ("Moving Average - Exponential", vec![(3, 3.0)], close(&[1, 2, 3, 4]), 1.0, vec![(0, 1, N), (0, 2, 7.0 / 3.0), (0, 3, 19.0 / 6.0)]),
        ("Random Walk Index", vec![(3, 1.0)], range(&[(10, 5), (12, 6)]), 1.0, vec![(0, 0, N), (0, 1, 1.4), (1, 1, 0.8)]),
        ("Range Expansion Index", vec![(0, 2.0), (1, 1.0), (2, 1.0), (3, 2.0), (4, 1.0), (8, 1.0)], range(&[(10, 5), (11, 6), (12, 7), (13, 8), (30, 25), (50, 45)]), 1.0, vec![(0, 3, N), (0, 4, 200.0 / 36.0), (0, 5, 0.0)]),
        ("Rate of Change Oscillator Type I", vec![(1, 1.0), (8, 2.0)], close(&[100, 110, 121, 121]), 1.0, vec![(2, 0, N), (2, 1, 110.0), (5, 1, 0.0), (5, 2, 111.1), (2, 3, 100.0)]),
        ("Rate of Change Oscillator Type I", vec![(1, 1.0), (2, 1.0), (3, 2.0), (8, 1.0)], close(&[100, 110, 121]), 1.0, vec![(2, 1, N), (3, 1, N), (2, 2, 110.0), (5, 2, 111.1)]),
        ("Relative Momentum Index", vec![(3, 1.0), (4, 1.0)], close(&[10, 12, 12]), 1.0, vec![(0, 0, N), (0, 1, 100.0), (0, 2, 100.0)]),
        ("Relative Vigor Index 1", vec![(0, 1.0), (2, 2.0)], vec![(10, 14, 10, 14, 9), (10, 14, 10, 10, 9), (10, 14, 10, 14, 9)], 1.0, vec![(2, 0, N), (1, 1, 0.0), (2, 1, 0.5), (3, 1, 0.0), (3, 2, 0.46)]),
        ("Relative Vigor Index 2", vec![(0, 1.0)], [vec![(10, 14, 10, 12, 9); 6], vec![(12, 12, 12, 12, 9)]].concat(), 1.0, vec![(0, 5, N), (0, 6, 2.0), (1, 6, 0.5), (2, 6, 0.5)]),
        ("Rotation Factor", vec![], range(&[(10, 5), (11, 6), (11, 5)]), 1.0, vec![(0, 0, N), (0, 1, 2.0), (0, 2, 1.0)]),
        ("Schaff Trend Cycle", vec![], close(&[10, 11]), 1.0, vec![(0, 0, 0.0), (5, 0, 75.0)]),
    ];
    let h = host();
    let mut bad = Vec::new();
    for (name, set, bars, tick, want) in cases {
        let bars: Vec<Bar> = bars.iter().enumerate().map(|(i, b)| bar(i, b.0, b.1, b.2, b.3, b.4)).collect();
        let mut s = StudyInstance::new(h.all().find(|s| s.name == name && s.id.contains(".t_")).unwrap_or_else(|| panic!("{name}")));
        for (k, v) in set { s.set_input(k, v); }
        s.calc(&bars, tick, true);
        if s.failed.is_some() { bad.push(format!("{name}: {:?}", s.failed)); }
        for (sg, i, w) in want {
            let v = s.output(sg).get(i).copied().unwrap_or(-9e99);
            if !(v.is_nan() && w.is_nan() || (v - w).abs() < 1e-5) { bad.push(format!("{name} subgraph {sg} bar {i}: got {v}, want {w}: {:?}", s.output(sg))); }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
#[ignore]
fn values_for_a_comparison() {
    let v = |k: &str| std::env::var(k).unwrap();
    let raw = std::fs::read(v("AF_BARS")).unwrap();
    let bars: Vec<Bar> = raw.chunks_exact(72).map(|b| {
        let x: Vec<i64> = b.chunks_exact(8).map(|q| i64::from_le_bytes(q.try_into().unwrap())).collect();
        Bar { ts: x[0], o: x[1], h: x[2], l: x[3], c: x[4], vol: x[5] as u64, bid_vol: x[6] as u64, ask_vol: x[7] as u64, trades: x[8] as u32, near: [0; 2] }
    }).collect();
    let time: Vec<i32> = bars.iter().map(|b| (b.ts.rem_euclid(86_400 * 1_000_000_000) / 1_000_000_000) as i32).collect();
    let day: Vec<i32> = bars.iter().zip(&time).map(|(b, t)| b.ts.div_euclid(86_400 * 1_000_000_000) as i32 + (*t >= 76_500) as i32).collect();
    let h = host();
    let mut out = Vec::new();
    let mut names = String::new();
    for id in std::fs::read_to_string(v("AF_IDS")).unwrap().lines() {
        let mut s = StudyInstance::new(h.find(id).unwrap());
        s.calc_with(&CalcIn { bars: &bars, day: &day, time: &time, tick: 0.25, unit: 1.0, point: 50.0, secs: 60, chart: 1, session: [52_200, 76_499, 76_500, 52_199], ..Default::default() }, true);
        names += &(s.subgraphs().iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join("|") + "\n");
        let n = (0..60).rev().find(|k| !s.output(*k).is_empty()).map_or(0, |k| k + 1);
        out.extend((n as i32).to_le_bytes());
        for k in 0..n { for i in 0..bars.len() { out.extend(s.output(k).get(i).copied().unwrap_or(f64::NAN).to_le_bytes()); } }
    }
    std::fs::write(v("AF_OUT"), out).unwrap();
    std::fs::write(v("AF_OUT") + ".names", names).unwrap();
}

#[test]
#[ignore = "a tool: AF_BARS, AF_OUT"]
fn what_studies_show_and_take() {
    let v = |k: &str| std::env::var(k).unwrap();
    let raw = std::fs::read(v("AF_BARS")).unwrap();
    let all: Vec<Bar> = raw.chunks_exact(72).map(|b| {
        let x: Vec<i64> = b.chunks_exact(8).map(|q| i64::from_le_bytes(q.try_into().unwrap())).collect();
        Bar { ts: x[0], o: x[1], h: x[2], l: x[3], c: x[4], vol: x[5] as u64, bid_vol: x[6] as u64, ask_vol: x[7] as u64, trades: x[8] as u32, near: [0; 2] }
    }).collect();
    let bars = &all[all.len().saturating_sub(14_000)..];
    let time: Vec<i32> = bars.iter().map(|b| (b.ts.rem_euclid(86_400 * 1_000_000_000) / 1_000_000_000) as i32).collect();
    let day: Vec<i32> = bars.iter().zip(&time).map(|(b, t)| b.ts.div_euclid(86_400 * 1_000_000_000) as i32 + (*t >= 76_500) as i32).collect();
    let part = |k: usize| {
    let h = host();
    let mut out = String::new();
    for info in h.all().skip(k).step_by(2) {
        let mut s = StudyInstance::new(info);
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut eat = |x: u64| hash = (hash ^ x).wrapping_mul(0x100_0000_01b3);
        let from = bars.len() - 50;
        let mut prices = Prices::default();
        let mut full = 0.0;
        let t = std::time::Instant::now();
        for n in from..=bars.len() {
            prices.follow(&bars[..n], &day[..n], &time[..n], 0.25, 1.0, n == from);
            s.calc_with(&CalcIn { prices: Some(&prices), bars: &bars[..n], day: &day[..n], time: &time[..n], tick: 0.25, unit: 1.0, point: 50.0, secs: 60, chart: 1, session: [52_200, 76_499, 76_500, 52_199], now: bars[n - 1].ts, ..Default::default() }, n == from);
            if n == from { full = t.elapsed().as_secs_f64() * 1000.0; }
            if n != from && n != bars.len() { continue; }
            for k in 0..68 {
                for x in s.output(k) { eat(x.to_bits()); }
                for (i, c) in s.colors(k).iter().enumerate().filter(|(_, c)| **c != 0) { eat((i as u64) << 32 | *c as u64); }
            }
            for b in format!("{:?}{:?}", s.draws(), s.failed).bytes() { eat(b as u64); }
        }
        let rest = (t.elapsed().as_secs_f64() * 1000.0 - full) / 50.0;
        let m = s.memory();
        out += &format!("{}\t{hash:016x}\t{full:.1}\t{rest:.3}\t{}\n", info.id, m.iter().map(|(a, b)| format!("{a}\t{b}")).collect::<Vec<_>>().join("\t"));
    }
    out
    };
    let out = std::thread::scope(|s| { let b = s.spawn(|| part(1)); part(0) + &b.join().unwrap() });
    std::fs::write(v("AF_OUT"), out).unwrap();
}

#[test]
fn studies_begin_with_the_first_bars() {
    let h = host();
    let b = walk(6);
    let mut bad = vec![];
    for info in h.all() {
        for from in 0..=2 {
            let mut s = StudyInstance::new(info);
            for n in from..=b.len() { s.calc(&b[..n], 0.25, n == from); }
            if let Some(e) = &s.failed { bad.push(format!("{} from {from} bars: {e}", info.id)); break; }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn rested_studies_show_the_same_again() {
    let h = host();
    let b = walk(400);
    let mut bad = vec![];
    let mut n = 0;
    for info in h.all() {
        let mut s = StudyInstance::new(info);
        s.calc(&b, 0.25, true);
        if s.failed.is_some() || !s.from_bars() { continue; }
        n += 1;
        let show = |s: &StudyInstance| format!("{:?}", (0..68).map(|k| (s.output(k).iter().map(|v| v.to_bits()).collect::<Vec<_>>(), s.colors(k).to_vec())).collect::<Vec<_>>()) + &format!("{:?}{:?}", s.draws(), s.failed);
        let was = show(&s);
        s.rest();
        assert_eq!(s.memory().iter().map(|m| m.1).sum::<usize>(), 0, "{}", info.id);
        s.calc(&b, 0.25, false);
        if show(&s) != was { bad.push(info.id.clone()); }
    }
    println!("{n} studies come from the bars alone");
    assert!(bad.is_empty() && n > 400, "{n} {bad:?}");
}

#[test]
fn the_trading_examples_order_at_crossings_of_closed_bars() {
    let (m, on) = (Market::default(), [(0, 1.0)]);
    assert!(live("ex_trade_exact", &[], &m).is_empty(), "switched off");
    let c: Vec<f64> = walk(80).iter().map(|b| b.c as f64).collect();
    let above = |i: usize, n: usize| c[i] > c[i + 1 - n..=i].iter().sum::<f64>() / n as f64;
    let turns = |n| (59..79).filter(|i| above(*i, n) != above(i - 1, n)).map(|i| if above(i, n) { 1.0 } else { -1.0 }).collect::<Vec<f64>>();
    let o = live("ex_trade_exact", &on, &m);
    assert!(!o.is_empty());
    assert_eq!(o.iter().map(|o| o.qty).collect::<Vec<_>>(), turns(10));
    assert!(o.iter().all(|o| (o.kind, o.target, o.stop) == (0, 8.0, 8.0)));
    let o = live("ex_trade_stop_all", &on, &m);
    assert_eq!(o[..2].iter().map(|o| (o.target, o.stop)).collect::<Vec<_>>(), [(8.0, 5.0), (12.0, 5.0)]);
    m.pos.set(2.0);
    assert!(live("ex_trade_exact", &on, &m).is_empty());
    let o = live("ex_trade_reverse", &on, &m);
    assert!(!o.is_empty() && o.iter().all(|o| (o.kind, o.qty, o.price) == (1, -3.0, 99.0)));
}
