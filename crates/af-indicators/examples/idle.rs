use af_chart::study_host::*;
use af_core::Bar;
use af_sdk::sys::*;
use std::ffi::CStr;
use std::hash::{Hash, Hasher};

const DAY: i64 = 86_400;
const N: usize = 1600;

struct World {
    studies: Vec<Vec<f64>>,
    vap: Vec<Vec<AfLevel>>,
    trades: Vec<AfTrade>,
    fills: Vec<AfFill>,
}
impl HostData for World {
    fn study(&self, id: i32, sg: usize) -> Option<&[f64]> {
        (id > 0).then(|| &self.studies[(id as usize * 3 + sg) % self.studies.len()][..])
    }
    fn chart(&self, chart: i32, id: i32, what: i32) -> Option<&[f64]> {
        Some(&self.studies[(chart as usize * 5 + id as usize * 3 + what as usize) % self.studies.len()])
    }
    fn vap(&self, bar: usize) -> &[AfLevel] {
        &self.vap[bar]
    }
    fn quote(&self) -> Option<AfQuote> {
        Some(AfQuote { bid: 5000.0, ask: 5000.25, bid_size: 12.0, ask_size: 30.0, last: 5000.25, last_size: 3.0, time: 0, open: 4990.0, high: 5020.0, low: 4980.0, prev_close: 4985.5, volume: 12_345.0, bid_total: 900.0, ask_total: 1100.0 })
    }
    fn depth(&self, asks: bool) -> &[AfDepth] {
        if asks { &[AfDepth { price: 5000.25, size: 30.0, change: 5.0 }, AfDepth { price: 5000.5, size: 44.0, change: -7.0 }] } else { &[AfDepth { price: 5000.0, size: 12.0, change: 2.0 }, AfDepth { price: 4999.75, size: 51.0, change: 9.0 }] }
    }
    fn trades(&self) -> &[AfTrade] {
        &self.trades
    }
    fn position(&self) -> Option<AfPosition> {
        Some(AfPosition { qty: 2.0, price: 4999.0, open_pl: 125.0, closed_pl: -40.0, working: 1, order_qty: 3.0, account_pl: 85.0 })
    }
    fn fills(&self) -> &[AfFill] {
        &self.fills
    }
    fn order(&self, _o: AfOrder) -> bool {
        true
    }
    fn condition(&self, bar: usize) -> Option<bool> {
        Some(bar % 13 < 4)
    }
    fn charts(&self) -> &[i32] {
        &[1, 2, 3]
    }
    fn name(&self, chart: i32, id: i32, sg: i32) -> Option<&CStr> {
        Some(match (chart, id, sg) { (_, 0, _) => c"ESH7", (_, 1, _) => c"First", (_, _, 0) => c"Line", _ => c"Other" })
    }
}

fn main() {
    let mut a = std::env::args().skip(1);
    let dir = a.next().unwrap_or_else(|| "target/release".into());
    let only = a.next().unwrap_or_default().to_lowercase();
    let mut h = StudyHost::default();
    h.load(&std::path::Path::new(&dir).join("arcticfox_indicators_64.dll"), None, true).unwrap();
    let mut seed = 7u64;
    let mut r = move |m: u64| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) % m };
    let (mut bars, mut day, mut time, mut vap, mut p) = (vec![], vec![], vec![], vec![], 20_000i64);
    let mut t = 20_486 * DAY;
    while bars.len() < N {
        let (wd, tod) = ((t / DAY + 4) % 7, t % DAY);
        if !(wd == 6 && tod >= 7200 || wd == 5 && tod >= 79_200 || wd == 0 && tod < 64_800 || r(12) == 0) {
            let o = p + r(5) as i64 - 2;
            let c = o + r(31) as i64 - 15;
            let (hi, lo) = (o.max(c) + r(9) as i64, o.min(c) - r(9) as i64);
            let bids = if r(15) == 0 { 1 } else { 40 };
            let v: Vec<AfLevel> = (lo..=hi).map(|px| AfLevel { px: px as i32, bid: r(bids) as u32, ask: r(40) as u32, trades: 1 + r(9) as u32 }).collect();
            let (bid, ask, n) = v.iter().fold((0, 0, 0), |s, l| (s.0 + l.bid as u64, s.1 + l.ask as u64, s.2 + l.trades));
            bars.push(Bar { ts: t * 1_000_000_000, o, h: hi, l: lo, c, vol: bid + ask, bid_vol: bid, ask_vol: ask, trades: n, near: [0; 2] });
            day.push((t / DAY) as i32);
            time.push((t % DAY) as i32);
            vap.push(v);
            p = c;
        }
        t += 900;
    }
    let studies = (0..23).map(|k| { let mut x = 0.0; bars.iter().map(|b| { x += r(21) as f64 - 10.0; if r(9) == 0 { 0.0 } else if k % 2 == 0 { x } else { b.c as f64 * 0.25 + x } }).collect() }).collect();
    let ts = |k: usize| bars[k].ts;
    let trades = (0..200).map(|k| AfTrade { time: ts(N - 1) + k * 1_000_000, price: 5000.0 + (k % 7) as f64 * 0.25, qty: 1.0 + (k % 5) as f64, bid: 5000.0, ask: 5000.25, bid_size: 10.0 + (k % 3) as f64, ask_size: 20.0, bid_total: 900.0 + k as f64, ask_total: 1100.0 - k as f64, side: if k % 3 == 0 { -1 } else { 1 } }).collect();
    let fills = vec![AfFill { time: ts(N - 900) + 1, price: 4999.0, qty: 1.0 }, AfFill { time: ts(N - 500) + 1, price: 5003.0, qty: -1.0 }, AfFill { time: ts(N - 40) + 1, price: 4999.0, qty: 2.0 }];
    let world = World { studies, vap, trades, fills };
    let run = |info: &StudyInfo, set: &[(usize, f64)], text: Option<usize>| {
        let mut s = StudyInstance::new(info);
        for (k, v) in set { s.set_input(*k, *v); }
        if let Some(k) = text { s.set_text(k, "2, 3*0.5"); }
        s.calc_with(&CalcIn { bars: &bars, day: &day, time: &time, tick: 0.25, unit: 1.0, point: 50.0, secs: 900, chart: 9, session: [34_200, 58_500, 64_800, 34_199], bar_type: (0, [900.0, 0.0, 0.0, 0.0]), now: bars[N - 1].ts + 100_000_000_000, data: Some(&world), ..Default::default() }, true);
        let mut z = std::collections::hash_map::DefaultHasher::new();
        for k in 0..s.subgraphs().len() { for v in s.output(k) { v.to_bits().hash(&mut z); } s.colors(k).hash(&mut z); s.look(k).hash(&mut z); s.shift(k).hash(&mut z); }
        for d in s.draws() { (d.id, d.kind, d.bar, d.y.0.to_bits(), d.y.1.to_bits(), d.color, d.background, d.width, d.align, &d.text).hash(&mut z); }
        (s.take_alerts().len(), s.failed.clone(), take_log()).hash(&mut z);
        let subs = s.subgraphs();
        let two: Vec<usize> = (0..subs.len()).filter(|k| subs[*k].color2 == 0 && s.colors(*k).contains(&1)).collect();
        (z.finish(), s.failed.clone(), two)
    };
    let (mut total, mut idle) = (0, 0);
    for info in h.all().filter(|i| i.id.starts_with("arcticfox.t_") && i.name.to_lowercase().contains(&only)) {
        let ins = StudyInstance::new(info).inputs();
        let other = |k: usize| -> Vec<f64> {
            let d = &ins[k];
            match d.kind {
                AF_INPUT_BOOL => vec![1.0 - d.value],
                AF_INPUT_LIST => (0..d.choices.len().min(14)).map(|v| v as f64).filter(|v| *v != d.value).collect(),
                AF_INPUT_TIME => vec![36_000.0, 52_200.0, 70_000.0],
                AF_INPUT_DATE => vec![day[N / 2] as f64, day[N - 200] as f64],
                AF_INPUT_COLOR => vec![0x123456 as f64],
                AF_INPUT_FLOAT => vec![d.value * 1.7 + 0.31, d.value * 0.4, d.value + 40.0, -d.value - 1.0],
                AF_INPUT_STUDY | AF_INPUT_SUBGRAPH | AF_INPUT_CHART => vec![d.value + 1.0, d.value + 3.0],
                _ => vec![d.value + 3.0, (d.value * 0.5).round(), d.value + 1.0, 2.0, d.value + 40.0],
            }
        };
        let mut bases: Vec<Vec<(usize, f64)>> = vec![vec![]];
        for (k, d) in ins.iter().enumerate().filter(|(_, d)| !d.name.is_empty()) {
            if d.kind == AF_INPUT_BOOL || d.kind == AF_INPUT_LIST && d.choices.len() < 11 { bases.extend(other(k).into_iter().map(|v| vec![(k, v)])); }
            if d.kind == AF_INPUT_INT && d.max - d.min < 6.0 { bases.extend((d.min as i32..=d.max as i32).map(|v| vec![(k, v as f64)])); }
        }
        let times: Vec<usize> = (0..ins.len()).filter(|k| ins[*k].kind == AF_INPUT_TIME).collect();
        if !times.is_empty() { for v in [[64_800.0, 34_200.0, 50_000.0], [34_200.0, 50_000.0, 64_800.0]] { bases.push(times.iter().zip(v.iter().cycle()).map(|(k, v)| (*k, *v)).collect()); } }
        let plain: Vec<u64> = bases.iter().map(|b| run(info, b, None).0).collect();
        for (k, d) in ins.iter().enumerate().filter(|(_, d)| !d.name.is_empty()) {
            total += 1;
            let works = bases.iter().zip(&plain).filter(|(b, _)| b.len() > 1 || b.iter().all(|x| x.0 != k)).any(|(b, was)| {
                if d.kind == AF_INPUT_TEXT { return run(info, b, Some(k)).0 != *was; }
                other(k).into_iter().any(|v| run(info, &[&b[..], &[(k, v)]].concat(), None).0 != *was)
            });
            if !works { idle += 1; println!("{} | In:{} {}", info.name, k + 1, d.name); }
        }
        let (_, e, two) = run(info, &[], None);
        if let Some(e) = e { println!("{} FAILED: {e}", info.name); }
        if !two.is_empty() { println!("{} SECOND COLOUR not declared: subgraphs {two:?}", info.name); }
    }
    println!("{idle} of {total} settings change nothing here");
}
