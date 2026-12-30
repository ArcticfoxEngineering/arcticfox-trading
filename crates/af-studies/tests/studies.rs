use af_chart::indicators as ind;
use af_chart::study_host::*;
use af_core::Bar;
use std::path::PathBuf;

const MIN: i64 = 60_000_000_000;
const DAY: i64 = 86_400_000_000_000;

fn dll() -> PathBuf {
    let name = format!("{}arcticfox_studies_64{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let t = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"));
    let prof = t.join(if cfg!(debug_assertions) { "debug" } else { "release" });
    let mut hits: Vec<PathBuf> = std::fs::read_dir(prof.join("build"))
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
        .map(|d| d.path().join("out").join(&name))
        .chain([prof.join(&name)])
        .filter(|p| p.exists())
        .collect();
    hits.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    hits.pop().expect("plugin DLL not built")
}
fn host() -> StudyHost {
    let mut h = StudyHost::default();
    h.load(&dll(), None, true).unwrap();
    h
}
fn bar(ts: i64, h: i64, l: i64, c: i64) -> Bar {
    Bar { ts, o: c, h, l, c, vol: 1, bid_vol: 0, ask_vol: 1, trades: 1, near: [0; 2] }
}
fn closes(c: &[i64]) -> Vec<Bar> {
    c.iter().enumerate().map(|(i, &c)| bar(i as i64 * MIN, c, c, c)).collect()
}
fn run(id: &str, inputs: &[(usize, f64)], bars: &[Bar], sg: usize) -> Vec<f64> {
    let h = host();
    let mut s = StudyInstance::new(h.find(id).unwrap());
    for &(k, v) in inputs {
        s.set_input(k, v);
    }
    s.calc(bars, 1.0, true);
    assert_eq!(s.failed, None);
    s.output(sg).to_vec()
}
fn eq(a: &[f64], b: &[f64]) {
    assert_eq!(a.len(), b.len(), "{a:?} vs {b:?}");
    for (x, y) in a.iter().zip(b) {
        assert!((x.is_nan() && y.is_nan()) || (x - y).abs() < 1e-9, "{a:?} vs {b:?}");
    }
}
const N: f64 = f64::NAN;

#[test]
fn all_builtin_ids_load() {
    let h = host();
    for id in ["sma", "ema", "wma", "vwap", "bollinger", "rsi", "macd", "atr", "stochastic", "volume", "pivots", "cum_delta", "opening_range"] {
        assert!(h.find(&format!("arcticfox.{id}")).is_some(), "{id}");
    }
}

#[test]
fn user_plugin_may_not_use_reserved_prefix() {
    let mut h = StudyHost::default();
    assert!(matches!(h.load(&dll(), None, false), Err(PluginError::ReservedId(_))));
}

#[test]
fn sma_ema_match_reference() {
    let b = closes(&[1, 2, 3, 4, 5]);
    eq(&run("arcticfox.sma", &[(0, 3.0)], &b, 0), &[N, N, 2.0, 3.0, 4.0]);
    eq(&run("arcticfox.ema", &[(0, 3.0)], &b, 0), &ind::ema(&[1., 2., 3., 4., 5.], 3));
}

#[test]
fn wma_hand() {
    eq(&run("arcticfox.wma", &[(0, 3.0)], &closes(&[1, 2, 3, 4, 5]), 0), &[N, N, 14.0 / 6.0, 20.0 / 6.0, 26.0 / 6.0]);
}

#[test]
fn bollinger_hand() {
    let b = closes(&[1, 2, 3]);
    let sd = (2.0f64 / 3.0).sqrt();
    eq(&run("arcticfox.bollinger", &[(0, 3.0), (1, 2.0)], &b, 1), &[N, N, 2.0 + 2.0 * sd]);
    eq(&run("arcticfox.bollinger", &[(0, 3.0), (1, 2.0)], &b, 2), &[N, N, 2.0 - 2.0 * sd]);
}

#[test]
fn rsi_hand() {
    eq(&run("arcticfox.rsi", &[(0, 2.0)], &closes(&[10, 11, 10, 12]), 0), &[N, N, 50.0, 100.0 - 100.0 / 6.0]);
}

#[test]
fn macd_hand() {
    let b = closes(&[1, 2, 3, 4, 5, 6]);
    let inp = [(0, 2.0), (1, 3.0), (2, 2.0)];
    eq(&run("arcticfox.macd", &inp, &b, 0)[..5], &[N, N, 0.5, 0.5, 0.5]);
    eq(&run("arcticfox.macd", &inp, &b, 1)[..5], &[N, N, N, 0.5, 0.5]);
    eq(&run("arcticfox.macd", &inp, &b, 2)[..5], &[N, N, N, 0.0, 0.0]);
}

#[test]
fn atr_hand() {
    let b = [bar(0, 10, 8, 9), bar(MIN, 11, 9, 10), bar(2 * MIN, 13, 10, 12)];
    eq(&run("arcticfox.atr", &[(0, 2.0)], &b, 0), &[N, 2.0, 2.5]);
}

#[test]
fn stochastic_hand() {
    let b = [bar(0, 10, 5, 8), bar(MIN, 12, 6, 11), bar(2 * MIN, 11, 7, 9), bar(3 * MIN, 13, 8, 12)];
    let k = [N, N, 4.0 / 7.0 * 100.0, 6.0 / 7.0 * 100.0];
    eq(&run("arcticfox.stochastic", &[(0, 3.0), (1, 2.0)], &b, 0), &k);
    eq(&run("arcticfox.stochastic", &[(0, 3.0), (1, 2.0)], &b, 1), &[N, N, N, (k[2] + k[3]) / 2.0]);
}

#[test]
fn vwap_matches_reference_and_resets_daily() {
    let b = [bar(DAY - 2 * MIN, 10, 10, 10), bar(DAY - MIN, 20, 20, 20), bar(DAY, 30, 30, 30)];
    let got = run("arcticfox.vwap", &[], &b, 0);
    eq(&got, &ind::vwap(&b, DAY, 0));
    eq(&got, &[10.0, 15.0, 30.0]);
}

#[test]
fn cum_delta_resets_daily() {
    let b = [bar(DAY - 2 * MIN, 1, 1, 1), bar(DAY - MIN, 1, 1, 1), bar(DAY, 1, 1, 1)];
    eq(&run("arcticfox.cum_delta", &[], &b, 0), &[1.0, 2.0, 1.0]);
    eq(&run("arcticfox.cum_delta", &[(0, 0.0)], &b, 0), &[1.0, 2.0, 3.0]);
}

#[test]
fn volume_is_volume() {
    eq(&run("arcticfox.volume", &[], &closes(&[1, 2, 3]), 0), &[1.0, 1.0, 1.0]);
}

#[test]
fn pivots_from_previous_day() {
    let b = [bar(DAY - 2 * MIN, 10, 5, 8), bar(DAY - MIN, 12, 4, 9), bar(DAY, 11, 6, 10), bar(DAY + MIN, 15, 3, 10)];
    let p = (12.0 + 4.0 + 9.0) / 3.0;
    eq(&run("arcticfox.pivots", &[], &b, 0), &[N, N, p, p]);
    eq(&run("arcticfox.pivots", &[], &b, 1), &[N, N, 2.0 * p - 4.0, 2.0 * p - 4.0]);
    eq(&run("arcticfox.pivots", &[], &b, 2), &[N, N, 2.0 * p - 12.0, 2.0 * p - 12.0]);
}

#[test]
fn opening_range_freezes_after_window() {
    let b = [bar(DAY, 11, 6, 8), bar(DAY + 10 * MIN, 13, 5, 8), bar(DAY + 40 * MIN, 20, 1, 8)];
    eq(&run("arcticfox.opening_range", &[(0, 30.0)], &b, 0), &[11.0, 13.0, 13.0]);
    eq(&run("arcticfox.opening_range", &[(0, 30.0)], &b, 1), &[6.0, 5.0, 5.0]);
}

#[test]
fn incremental_update_equals_full_recalc() {
    let c: Vec<i64> = (0..40).map(|i| 100 + (i * 7 % 13) - (i % 5)).collect();
    let all = closes(&c);
    let h = host();
    for id in ["sma", "ema", "rsi", "atr", "vwap", "stochastic"] {
        let mut inc = StudyInstance::new(h.find(&format!("arcticfox.{id}")).unwrap());
        for n in [10, 11, 25, 40] {
            inc.calc(&all[..n], 1.0, false);
        }
        let mut full = StudyInstance::new(h.find(&format!("arcticfox.{id}")).unwrap());
        full.calc(&all, 1.0, true);
        eq(inc.output(0), full.output(0));
    }
}


mod liquidity {
    use super::*;
    use af_chart::heatmap::{walls::WallParams, HeatmapStore, StoreSource};
    use af_core::{DepthUpdate, MdEvent, Side, Trade};

    const MS: i64 = 1_000_000;

    fn store() -> HeatmapStore {
        let d = |ts: i64, side, px, qty| MdEvent::Depth(DepthUpdate { sym: "ES".into(), ts: ts * MS, side, px, qty });
        let tr = |ts: i64, px, qty| MdEvent::Trade(Trade { sym: "ES".into(), ts: ts * MS, px, qty, aggressor: Side::Sell });
        let mut h = HeatmapStore::new(100, 10_000, WallParams::default());
        for i in 0..20 {
            h.on_event(&d(0, Side::Buy, 1000 - i, 10 + (i as u32 * 7) % 11));
            h.on_event(&d(0, Side::Sell, 1001 + i, 10 + (i as u32 * 5) % 11));
        }
        for e in [d(1000, Side::Buy, 990, 500), tr(3000, 990, 200), d(3000, Side::Buy, 990, 300), tr(3100, 990, 200),
                  d(3100, Side::Buy, 990, 100), d(6000, Side::Buy, 990, 0), d(8000, Side::Sell, 1030, 1)] {
            h.on_event(&e);
        }
        h
    }
    fn secs_bars(n: i64) -> Vec<Bar> {
        (0..n).map(|k| Bar { ts: k * 1_000_000_000, o: 10, h: 15, l: 5, c: 10, vol: 1, bid_vol: 0, ask_vol: 1, trades: 1, near: [0; 2] }).collect()
    }
    fn run_heat(id: &str, inputs: &[(usize, f64)], sg: usize) -> Vec<f64> {
        let h = host();
        let st = store();
        let src = StoreSource { store: &st, tick_size: 1.0 };
        let mut s = StudyInstance::new(h.find(id).unwrap());
        for &(k, v) in inputs {
            s.set_input(k, v);
        }
        let bars = secs_bars(9);
        s.calc_with(&CalcIn { bars: &bars, day: &[], time: &[], tick: 1.0, unit: 1.0, point: 1.0, secs: 1, chart: 1, data: Some(&src), ..Default::default() }, true);
        assert_eq!(s.failed, None);
        s.output(sg).to_vec()
    }

    #[test]
    fn wall_tracker_follows_the_wall() {
        let px = run_heat("arcticfox.wall_tracker", &[], 0);
        let qty = run_heat("arcticfox.wall_tracker", &[], 2);
        eq(&px[..8], &[N, 990.0, 990.0, 990.0, 990.0, 990.0, N, N]);
        eq(&qty[..8], &[N, 500.0, 500.0, 300.0, 100.0, 100.0, N, N]);
    }

    #[test]
    fn wall_events_mark_absorbed_then_pulled() {
        let bull = run_heat("arcticfox.wall_events", &[], 0);
        let bear = run_heat("arcticfox.wall_events", &[], 1);
        eq(&bull[..8], &[N, N, N, 5.0, N, N, N, N]);
        eq(&bear[..8], &[N, N, N, N, N, N, 15.0, N]);
    }

    #[test]
    fn depth_imbalance_sees_the_big_bid() {
        let im = run_heat("arcticfox.depth_imbalance", &[(0, 20.0)], 0);
        assert!(im[2] > 0.4, "{im:?}");
        assert!(im[8].is_nan() || im[8].abs() < 0.5);
    }

    #[test]
    fn no_heat_data_means_no_output_and_no_crash() {
        let h = host();
        let mut s = StudyInstance::new(h.find("arcticfox.wall_tracker").unwrap());
        s.calc(&secs_bars(3), 1.0, true);
        assert_eq!(s.failed, None);
        assert!(s.output(0).iter().all(|v| v.is_nan()));
    }

    #[test]
    fn layer_studies_declare_flags() {
        let h = host();
        use af_sdk_sys::{AF_DECL_BUBBLE_LAYER, AF_DECL_HEATMAP_LAYER, AF_DECL_SEPARATE_PANE};
        assert_eq!(StudyInstance::new(h.find("arcticfox.liquidity_heatmap").unwrap()).decl_flags(), AF_DECL_HEATMAP_LAYER);
        assert_eq!(StudyInstance::new(h.find("arcticfox.trade_bubbles").unwrap()).decl_flags(), AF_DECL_BUBBLE_LAYER);
        assert_eq!(StudyInstance::new(h.find("arcticfox.depth_imbalance").unwrap()).decl_flags(), AF_DECL_SEPARATE_PANE);
    }
}
