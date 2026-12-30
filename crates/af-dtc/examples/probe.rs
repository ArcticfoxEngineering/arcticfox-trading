use af_core::{MarketDataFeed, Hist};
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let addr = a.get(1).map_or("127.0.0.1:11099", |s| s.as_str());
    let sym = a.get(2).map_or("ESH7-CME", |s| s.as_str()).to_string();
    let c = af_dtc::DtcClient::connect(addr, "", "", Duration::from_secs(5)).expect("logon");
    println!("logon ok: {}", c.server);
    c.search("ES");
    std::thread::sleep(Duration::from_secs(3));
    let (f, done) = c.found();
    println!("search: {} results (done={done}), first: {:?}", f.len(), f.first());
    let mut feed = c.feed();
    let mut rx = feed.events().unwrap();
    feed.subscribe(&sym, true).unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as i64;
    feed.request_history(&sym, Hist::M1, now - 86_400_000_000_000, now).unwrap();
    let (t0, mut n) = (Instant::now(), std::collections::BTreeMap::<String, usize>::new());
    while t0.elapsed() < Duration::from_secs(20) {
        while let Ok(ev) = rx.try_recv() {
            let k = format!("{ev:?}").split(|c: char| !c.is_alphanumeric()).next().unwrap_or("").to_string();
            let e = n.entry(k.clone()).or_default();
            if *e < 2 { println!("{}", format!("{ev:?}").chars().take(200).collect::<String>()); }
            *e += 1;
        }
        if let Some(d) = c.down() { println!("down: {d}"); break; }
        std::thread::sleep(Duration::from_millis(50));
    }
    println!("event counts: {n:?}");
    c.close();
}
