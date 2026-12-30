use af_core::*;
use std::collections::HashMap;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let secs = a.first().and_then(|s| s.parse().ok()).unwrap_or(20);
    let only = &a[a.len().min(1)..];
    let mut f = af_free::Free::new();
    let mut rx = f.events().unwrap();
    f.search("BTC");
    let t = std::time::Instant::now();
    let v = loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let (v, done) = f.found();
        if done || t.elapsed().as_secs() > 60 { break v; }
    };
    println!("{} symbols with BTC after {:.1} s", v.len(), t.elapsed().as_secs_f32());
    let mut pick: HashMap<String, Found> = HashMap::new();
    for (id, _) in af_free::exchanges().filter(|e| only.is_empty() || only.iter().any(|o| o == e.0)) {
        let want = ["BTCUSD", "BTCUSDT", "BTC-USDT-SWAP", "BTC-USD", "BTC/USD", "BTC-PERPETUAL", "BTC-USDT", "BTC_USDT", "BTCUSD-PERP", "BTC"];
        match want.iter().find_map(|w| v.iter().find(|x| x.symbol == format!("{w}-{id}"))) { Some(x) => { pick.insert(x.symbol.clone(), x.clone()); } None => println!("{id:12} NO SYMBOL; has {:?}", v.iter().filter(|x| x.symbol.ends_with(&format!("-{id}"))).take(4).map(|x| &x.symbol).collect::<Vec<_>>()) }
    }
    #[derive(Default)]
    struct N { trades: u32, buys: u32, vol: f64, depth: u32, book: HashMap<(bool, i64), u32>, bbo: Option<Bbo>, m1: usize, d1: usize, last: (f64, f64), late: Vec<i64>, cross: u32, done: u32 }
    let mut n: HashMap<String, N> = HashMap::new();
    let now = af_free::now();
    for s in pick.keys() {
        f.subscribe(s, true).unwrap();
        f.request_history(s, Hist::M1, now - 60 * 86_400_000_000_000, 0).unwrap();
        f.request_history(s, Hist::D1, now - 730 * 86_400_000_000_000, 0).unwrap();
    }
    let t = std::time::Instant::now();
    while t.elapsed().as_secs() < secs {
        for x in f.notes() { println!("  note: {x}"); }
        while let Ok(e) = rx.try_recv() {
            let now = af_free::now();
            match e {
                MdEvent::Trade(t) => { let x = n.entry(t.sym.clone()).or_default(); let p = &pick[&t.sym]; x.trades += 1; x.buys += (t.aggressor == Side::Buy) as u32; x.vol += t.qty as f64 * p.unit; x.last.0 = t.px as f64 * p.tick_size; x.late.push((now - t.ts) / 1_000_000); }
                MdEvent::Depth(d) => { let x = n.entry(d.sym.clone()).or_default(); x.depth += 1; let k = (d.side == Side::Buy, d.px); if d.qty == 0 { x.book.remove(&k); } else { x.book.insert(k, d.qty); } }
                MdEvent::Bbo(b) => { let x = n.entry(b.sym.clone()).or_default(); x.cross += (b.bid >= b.ask) as u32; x.bbo = Some(b); }
                MdEvent::History { sym, kind, bars, last } => { let x = n.entry(sym.clone()).or_default(); if kind == Hist::M1 { x.m1 += bars.len(); } else { x.d1 += bars.len(); } if let Some(b) = bars.last() { x.last.1 = b.c as f64 * pick[&sym].tick_size; } x.done += last as u32; }
                _ => {}
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    println!("{:26} {:>7} {:>5} {:>9} {:>7} {:>6} {:>11} {:>11} {:>8} {:>5} {:>4} {:>11} {:>6} {:>5}", "symbol", "trades", "buys", "volume", "depth", "levels", "bid", "ask", "tick", "1min", "days", "last bar", "ms", "cross");
    let mut k: Vec<&String> = pick.keys().collect();
    k.sort_by_key(|s| s.rsplit('-').next().unwrap().to_string());
    for s in k {
        let (x, p) = (n.entry(s.clone()).or_default(), &pick[s]);
        x.late.sort();
        let b = x.bbo.as_ref().map_or((0.0, 0.0), |b| (b.bid as f64 * p.tick_size, b.ask as f64 * p.tick_size));
        println!("{s:26} {:>7} {:>5} {:>9.3} {:>7} {:>6} {:>11.2} {:>11.2} {:>8} {:>5} {:>4} {:>11.2} {:>6} {:>5} {}", x.trades, x.buys, x.vol, x.depth, x.book.len(), b.0, b.1, p.tick_size, x.m1, x.d1, x.last.1, x.late.get(x.late.len() / 2).copied().unwrap_or(-1), x.cross, if x.trades > 0 && x.book.len() > 20 && x.m1 > 100 && x.d1 > 10 && b.0 > 0.0 && (x.last.1 / b.0 - 1.0).abs() < 0.02 { "OK" } else { "<--" });
    }
}
