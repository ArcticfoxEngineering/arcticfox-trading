use af_sdk::sys::{AF_DECL_BUBBLE_LAYER, AF_DECL_HEATMAP_LAYER, AF_DECL_SEPARATE_PANE};
use af_sdk::{export_studies, rgb, Ctx, Draw};

const NS_DAY: i64 = 86_400 * 1_000_000_000;
const ORANGE: u32 = rgb(255, 170, 0);
const BLUE: u32 = rgb(80, 180, 255);
const PURPLE: u32 = rgb(200, 100, 230);
const GREEN: u32 = rgb(40, 180, 110);
const RED: u32 = rgb(220, 70, 80);

fn day(sc: &Ctx, i: usize) -> i64 {
    sc.datetime(i).div_euclid(NS_DAY)
}
fn new_day(sc: &Ctx, i: usize) -> bool {
    i == 0 || day(sc, i) != day(sc, i - 1)
}

fn sma(sc: &mut Ctx) {
    let n = sc.input_int(0, "Length", 20, 1..=5000) as usize;
    sc.subgraph(0, "SMA", Draw::Line, ORANGE, 2);
    if sc.set_defaults() { return; }
    let i = sc.index();
    if i + 1 < n { return; }
    let s: f64 = (0..n).map(|k| sc.close(i - k)).sum();
    sc.sg(0)[i] = s / n as f64;
}

fn ema(sc: &mut Ctx) {
    let n = sc.input_int(0, "Length", 20, 1..=5000) as usize;
    sc.subgraph(0, "EMA", Draw::Line, BLUE, 2);
    if sc.set_defaults() { return; }
    let i = sc.index();
    let c = sc.close(i);
    if i + 1 < n { return; }
    let v = if i + 1 == n {
        (0..n).map(|k| sc.close(i - k)).sum::<f64>() / n as f64
    } else {
        let k = 2.0 / (n as f64 + 1.0);
        c * k + sc.sg(0)[i - 1] * (1.0 - k)
    };
    sc.sg(0)[i] = v;
}

fn wma(sc: &mut Ctx) {
    let n = sc.input_int(0, "Length", 20, 1..=5000) as usize;
    sc.subgraph(0, "WMA", Draw::Line, PURPLE, 2);
    if sc.set_defaults() { return; }
    let i = sc.index();
    if i + 1 < n { return; }
    let (mut s, mut w) = (0.0, 0.0);
    for k in 0..n {
        let wt = (n - k) as f64;
        s += sc.close(i - k) * wt;
        w += wt;
    }
    sc.sg(0)[i] = s / w;
}

fn vwap(sc: &mut Ctx) {
    sc.subgraph(0, "VWAP", Draw::Line, PURPLE, 2);
    if sc.set_defaults() { return; }
    let i = sc.index();
    let tp = (sc.high(i) + sc.low(i) + sc.close(i)) / 3.0;
    let v = sc.volume(i);
    let (pv0, v0) = if new_day(sc, i) { (0.0, 0.0) } else { (sc.extra(0, 0)[i - 1], sc.extra(0, 1)[i - 1]) };
    let (pv, vv) = (pv0 + tp * v, v0 + v);
    sc.extra(0, 0)[i] = pv;
    sc.extra(0, 1)[i] = vv;
    sc.sg(0)[i] = if vv == 0.0 { f64::NAN } else { pv / vv };
}

fn bollinger(sc: &mut Ctx) {
    let n = sc.input_int(0, "Length", 20, 2..=5000) as usize;
    let k = sc.input_float(1, "StdDev", 2.0, 0.1..=10.0);
    sc.subgraph(0, "Mid", Draw::Line, ORANGE, 1);
    sc.subgraph(1, "Upper", Draw::Line, BLUE, 1);
    sc.subgraph(2, "Lower", Draw::Line, BLUE, 1);
    if sc.set_defaults() { return; }
    let i = sc.index();
    if i + 1 < n { return; }
    let m = (0..n).map(|j| sc.close(i - j)).sum::<f64>() / n as f64;
    let var = (0..n).map(|j| (sc.close(i - j) - m).powi(2)).sum::<f64>() / n as f64;
    let sd = var.sqrt();
    sc.sg(0)[i] = m;
    sc.sg(1)[i] = m + k * sd;
    sc.sg(2)[i] = m - k * sd;
}

fn rsi(sc: &mut Ctx) {
    let n = sc.input_int(0, "Length", 14, 2..=500) as usize;
    sc.subgraph(0, "RSI", Draw::Line, PURPLE, 2);
    sc.declare(AF_DECL_SEPARATE_PANE);
    if sc.set_defaults() { return; }
    let i = sc.index();
    if i < n { return; }
    let (g, l) = if i == n {
        let (mut g, mut l) = (0.0, 0.0);
        for j in 1..=n {
            let d = sc.close(j) - sc.close(j - 1);
            if d > 0.0 { g += d } else { l -= d }
        }
        (g / n as f64, l / n as f64)
    } else {
        let d = sc.close(i) - sc.close(i - 1);
        let (pg, pl) = (sc.extra(0, 0)[i - 1], sc.extra(0, 1)[i - 1]);
        let (cg, cl) = (d.max(0.0), (-d).max(0.0));
        ((pg * (n as f64 - 1.0) + cg) / n as f64, (pl * (n as f64 - 1.0) + cl) / n as f64)
    };
    sc.extra(0, 0)[i] = g;
    sc.extra(0, 1)[i] = l;
    sc.sg(0)[i] = if l == 0.0 { 100.0 } else { 100.0 - 100.0 / (1.0 + g / l) };
}

fn macd(sc: &mut Ctx) {
    let (f, s, g) = (
        sc.input_int(0, "Fast", 12, 1..=500) as usize,
        sc.input_int(1, "Slow", 26, 2..=1000) as usize,
        sc.input_int(2, "Signal", 9, 1..=500) as usize,
    );
    sc.subgraph(0, "MACD", Draw::Line, BLUE, 2);
    sc.subgraph(1, "Signal", Draw::Line, ORANGE, 1);
    sc.subgraph(2, "Hist", Draw::Histogram, GREEN, 1);
    sc.declare(AF_DECL_SEPARATE_PANE);
    if sc.set_defaults() { return; }
    let i = sc.index();
    let c = sc.close(i);
    for (e, n) in [(0usize, f), (1, s)] {
        if i + 1 < n { continue; }
        let v = if i + 1 == n {
            (0..n).map(|k| sc.close(i - k)).sum::<f64>() / n as f64
        } else {
            let k = 2.0 / (n as f64 + 1.0);
            c * k + sc.extra(0, e)[i - 1] * (1.0 - k)
        };
        sc.extra(0, e)[i] = v;
    }
    if i + 1 < s { return; }
    let m = sc.extra(0, 0)[i] - sc.extra(0, 1)[i];
    sc.sg(0)[i] = m;
    let first = s - 1;
    if i + 1 < first + g { return; }
    let sig = if i + 1 == first + g {
        (0..g).map(|k| sc.sg(0)[i - k]).sum::<f64>() / g as f64
    } else {
        let k = 2.0 / (g as f64 + 1.0);
        m * k + sc.sg(1)[i - 1] * (1.0 - k)
    };
    sc.sg(1)[i] = sig;
    sc.sg(2)[i] = m - sig;
}

fn atr(sc: &mut Ctx) {
    let n = sc.input_int(0, "Length", 14, 1..=500) as usize;
    sc.subgraph(0, "ATR", Draw::Line, ORANGE, 2);
    sc.declare(AF_DECL_SEPARATE_PANE);
    if sc.set_defaults() { return; }
    let i = sc.index();
    let tr = if i == 0 { sc.high(0) - sc.low(0) } else {
        let pc = sc.close(i - 1);
        (sc.high(i) - sc.low(i)).max((sc.high(i) - pc).abs()).max((sc.low(i) - pc).abs())
    };
    sc.extra(0, 0)[i] = tr;
    if i + 1 < n { return; }
    sc.sg(0)[i] = if i + 1 == n {
        (0..n).map(|k| sc.extra(0, 0)[i - k]).sum::<f64>() / n as f64
    } else {
        (sc.sg(0)[i - 1] * (n as f64 - 1.0) + tr) / n as f64
    };
}

fn stochastic(sc: &mut Ctx) {
    let n = sc.input_int(0, "K Length", 14, 1..=500) as usize;
    let d = sc.input_int(1, "D Length", 3, 1..=100) as usize;
    sc.subgraph(0, "%K", Draw::Line, BLUE, 1);
    sc.subgraph(1, "%D", Draw::Line, ORANGE, 1);
    sc.declare(AF_DECL_SEPARATE_PANE);
    if sc.set_defaults() { return; }
    let i = sc.index();
    if i + 1 < n { return; }
    let hh = (0..n).map(|k| sc.high(i - k)).fold(f64::MIN, f64::max);
    let ll = (0..n).map(|k| sc.low(i - k)).fold(f64::MAX, f64::min);
    let k = if hh == ll { 50.0 } else { (sc.close(i) - ll) / (hh - ll) * 100.0 };
    sc.sg(0)[i] = k;
    if i + 1 >= n + d - 1 {
        sc.sg(1)[i] = (0..d).map(|j| sc.sg(0)[i - j]).sum::<f64>() / d as f64;
    }
}

fn volume(sc: &mut Ctx) {
    sc.subgraph(0, "Volume", Draw::Histogram, rgb(120, 130, 150), 2);
    sc.declare(AF_DECL_SEPARATE_PANE);
    if sc.set_defaults() { return; }
    let i = sc.index();
    sc.sg(0)[i] = sc.volume(i);
}

fn pivots(sc: &mut Ctx) {
    sc.subgraph(0, "Pivot", Draw::Line, ORANGE, 1);
    sc.subgraph(1, "R1", Draw::Line, RED, 1);
    sc.subgraph(2, "S1", Draw::Line, GREEN, 1);
    if sc.set_defaults() { return; }
    let i = sc.index();
    let (h, l) = (sc.high(i), sc.low(i));
    if new_day(sc, i) {
        sc.extra(0, 0)[i] = h;
        sc.extra(0, 1)[i] = l;
        if i == 0 { return; }
        let (ph, pl, pc) = (sc.extra(0, 0)[i - 1], sc.extra(0, 1)[i - 1], sc.close(i - 1));
        let p = (ph + pl + pc) / 3.0;
        sc.sg(0)[i] = p;
        sc.sg(1)[i] = 2.0 * p - pl;
        sc.sg(2)[i] = 2.0 * p - ph;
    } else {
        let (dh, dl) = (sc.extra(0, 0)[i - 1].max(h), sc.extra(0, 1)[i - 1].min(l));
        sc.extra(0, 0)[i] = dh;
        sc.extra(0, 1)[i] = dl;
        for s in 0..3 {
            let v = sc.sg(s)[i - 1];
            sc.sg(s)[i] = v;
        }
    }
}

fn cum_delta(sc: &mut Ctx) {
    let reset = sc.input_bool(0, "Reset daily", true);
    sc.subgraph(0, "Cum Delta", Draw::Line, BLUE, 2);
    sc.declare(AF_DECL_SEPARATE_PANE);
    if sc.set_defaults() { return; }
    let i = sc.index();
    let d = sc.ask_volume(i) - sc.bid_volume(i);
    let prev = if i == 0 || (reset && new_day(sc, i)) { 0.0 } else { sc.sg(0)[i - 1] };
    sc.sg(0)[i] = prev + d;
}

fn opening_range(sc: &mut Ctx) {
    let mins = sc.input_int(0, "Minutes", 30, 1..=600) as i64;
    sc.subgraph(0, "OR High", Draw::Line, GREEN, 1);
    sc.subgraph(1, "OR Low", Draw::Line, RED, 1);
    if sc.set_defaults() { return; }
    let i = sc.index();
    let in_range = sc.datetime(i).rem_euclid(NS_DAY) < mins * 60 * 1_000_000_000;
    let (h, l) = (sc.high(i), sc.low(i));
    if new_day(sc, i) {
        sc.sg(0)[i] = h;
        sc.sg(1)[i] = l;
    } else if in_range {
        let (ph, pl) = (sc.sg(0)[i - 1], sc.sg(1)[i - 1]);
        sc.sg(0)[i] = ph.max(h);
        sc.sg(1)[i] = pl.min(l);
    } else {
        let (ph, pl) = (sc.sg(0)[i - 1], sc.sg(1)[i - 1]);
        sc.sg(0)[i] = ph;
        sc.sg(1)[i] = pl;
    }
}


fn liquidity_heatmap(sc: &mut Ctx) {
    sc.input_int(0, "Column ms", 100, 10..=5000);
    sc.input_float(1, "Full-brightness percentile", 98.0, 50.0..=100.0);
    sc.input_float(2, "Contrast", 0.8, 0.3..=2.0);
    sc.input_int(3, "Hide below size", 1, 1..=5000);
    sc.input_int(4, "Side (0 both, 1 bids, 2 asks)", 0, 0..=2);
    sc.input_int(5, "Levels kept per side", 200, 10..=2000);
    sc.declare(AF_DECL_HEATMAP_LAYER);
}

fn volume_by_price(sc: &mut Ctx) {
    sc.input_float(0, "Value Area Percentage", 70.0, 1.0..=100.0);
    sc.input_int(1, "Ticks Per Volume Bar", 1, 1..=1000);
    sc.input_float(2, "Profile Width Percentage", 25.0, 1.0..=100.0);
    sc.input_int(3, "Volume Graph Period (0 visible bars, 1 days)", 0, 0..=1);
}

fn tpo_profile(sc: &mut Ctx) {
    sc.input_int(0, "TPO Period Minutes", 30, 1..=240);
    sc.input_float(1, "Value Area Percentage", 70.0, 1.0..=100.0);
    sc.input_int(2, "Ticks Per TPO (0 auto)", 0, 0..=1000);
    sc.input_int(3, "Display (0 blocks, 1 letters)", 0, 0..=1);
}

fn trade_bubbles(sc: &mut Ctx) {
    sc.input_int(0, "Min size", 1, 1..=10_000);
    sc.declare(AF_DECL_BUBBLE_LAYER);
}

fn wall_tracker(sc: &mut Ctx) {
    sc.input_int(0, "Neighbour window (ticks)", 20, 2..=200);
    sc.input_float(1, "Size vs neighbours (x)", 5.0, 1.5..=50.0);
    sc.input_float(2, "Size percentile", 95.0, 50.0..=100.0);
    sc.input_int(3, "Min age (ms)", 0, 0..=600_000);
    sc.subgraph(0, "Bid wall", Draw::Points, GREEN, 3);
    sc.subgraph(1, "Ask wall", Draw::Points, RED, 3);
    sc.subgraph(2, "Bid size", Draw::Hidden, GREEN, 1);
    sc.subgraph(3, "Ask size", Draw::Hidden, RED, 1);
    sc.subgraph(4, "Bid age ms", Draw::Hidden, GREEN, 1);
    sc.subgraph(5, "Ask age ms", Draw::Hidden, RED, 1);
    if sc.set_defaults() { return; }
    let (i, min_age) = (sc.index(), sc.input(3));
    let Some(h) = sc.heat_bar(i, 5) else { return };
    if h.bid_wall_qty > 0.0 && h.bid_wall_age_ms >= min_age {
        sc.sg(0)[i] = h.bid_wall_px;
        sc.sg(2)[i] = h.bid_wall_qty;
        sc.sg(4)[i] = h.bid_wall_age_ms;
    }
    if h.ask_wall_qty > 0.0 && h.ask_wall_age_ms >= min_age {
        sc.sg(1)[i] = h.ask_wall_px;
        sc.sg(3)[i] = h.ask_wall_qty;
        sc.sg(5)[i] = h.ask_wall_age_ms;
    }
}

fn depth_imbalance(sc: &mut Ctx) {
    let n = sc.input_int(0, "Levels", 5, 1..=100);
    sc.subgraph(0, "Imbalance", Draw::Histogram, BLUE, 2);
    sc.declare(AF_DECL_SEPARATE_PANE);
    if sc.set_defaults() { return; }
    let i = sc.index();
    if let Some(h) = sc.heat_bar(i, n) {
        sc.sg(0)[i] = h.imbalance;
    }
}

fn wall_events(sc: &mut Ctx) {
    let alert = sc.input_bool(0, "Alert on new events", true);
    sc.subgraph(0, "Bullish", Draw::MarkerUp, GREEN, 6);
    sc.subgraph(1, "Bearish", Draw::MarkerDown, RED, 6);
    if sc.set_defaults() { return; }
    let i = sc.index();
    let Some(h) = sc.heat_bar(i, 5) else { return };
    let bull = h.absorbed_bid + h.pulled_ask;
    let bear = h.absorbed_ask + h.pulled_bid;
    if bull > 0 { let l = sc.low(i); sc.sg(0)[i] = l; }
    if bear > 0 { let hi = sc.high(i); sc.sg(1)[i] = hi; }
    if alert && sc.is_last_bar() {
        let total = (bull + bear) as f64;
        if total > sc.persist(0) {
            sc.alert(&format!("wall events on last bar: {bull} bullish, {bear} bearish"), 1);
        }
        sc.set_persist(0, total);
    }
}

export_studies! {
    ("arcticfox.sma", "Simple Moving Average", 1, sma),
    ("arcticfox.ema", "Exponential Moving Average", 1, ema),
    ("arcticfox.wma", "Weighted Moving Average", 1, wma),
    ("arcticfox.vwap", "VWAP (session)", 1, vwap),
    ("arcticfox.bollinger", "Bollinger Bands", 1, bollinger),
    ("arcticfox.rsi", "RSI", 1, rsi),
    ("arcticfox.macd", "MACD", 1, macd),
    ("arcticfox.atr", "Average True Range", 1, atr),
    ("arcticfox.stochastic", "Stochastic", 1, stochastic),
    ("arcticfox.volume", "Volume", 1, volume),
    ("arcticfox.pivots", "Daily Pivot Points", 1, pivots),
    ("arcticfox.cum_delta", "Cumulative Delta", 1, cum_delta),
    ("arcticfox.opening_range", "Opening Range", 1, opening_range),
    ("arcticfox.liquidity_heatmap", "Liquidity Heatmap", 1, liquidity_heatmap),
    ("arcticfox.volume_by_price", "Volume Profile", 1, volume_by_price),
    ("arcticfox.tpo_profile", "TPO Profile Chart", 1, tpo_profile),
    ("arcticfox.trade_bubbles", "Trade Bubbles", 1, trade_bubbles),
    ("arcticfox.wall_tracker", "Wall Tracker", 1, wall_tracker),
    ("arcticfox.depth_imbalance", "Depth Imbalance", 1, depth_imbalance),
    ("arcticfox.wall_events", "Wall Events", 1, wall_events),
}
