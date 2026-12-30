use crate::ex::Sym;
use af_core::*;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;
use tokio::time::{sleep, timeout, Instant};

pub const PORTS: [u16; 4] = [7496, 4001, 7497, 4002];
const VERSIONS: &str = "v100..187";
const CLIENT: &str = "77";
const PRODUCTS: [(&str, &str, &str, &str); 12] = [
    ("ICEUS", "NYBOT", "DX", "US Dollar Index"), ("ICEUS", "NYBOT", "SB", "Sugar No. 11"), ("ICEUS", "NYBOT", "KC", "Coffee C"), ("ICEUS", "NYBOT", "CC", "Cocoa"),
    ("ICEUS", "NYBOT", "CT", "Cotton No. 2"), ("ICEUS", "NYBOT", "OJ", "Orange Juice"),
    ("ICEEU", "IPE", "COIL", "Brent Crude Oil"), ("ICEEU", "IPE", "GOIL", "Low Sulphur Gasoil"), ("ICEEU", "IPE", "WTI", "WTI Crude Oil"),
    ("ICEEU", "ICEEUSOFT", "C", "London Cocoa"), ("ICEEU", "ICEEUSOFT", "D", "Robusta Coffee"), ("ICEEU", "ICEEUSOFT", "W", "White Sugar"),
];
const SEC: i64 = 1_000_000_000;
const DAY: i64 = 86_400 * SEC;

pub enum Cmd {
    List(oneshot::Sender<Result<(), String>>),
    Sub(String, bool),
    Hist(String, Hist, Nanos, Nanos),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Contract {
    pub of: &'static str,
    exchange: &'static str,
    id: String,
    pub sym: Sym,
}
pub struct Out {
    pub known: Arc<std::sync::Mutex<Vec<Contract>>>,
    pub note: Box<dyn Fn(String) + Send + Sync>,
    pub ev: UnboundedSender<MdEvent>,
}

fn frame(f: &[&str]) -> Vec<u8> {
    let n: usize = f.iter().map(|x| x.len() + 1).sum();
    let mut b = (n as u32).to_be_bytes().to_vec();
    for x in f { b.extend(x.as_bytes()); b.push(0); }
    b
}
struct Con {
    s: TcpStream,
    buf: Vec<u8>,
    version: i32,
}
impl Con {
    async fn open(ports: &[u16], client: &str) -> Result<Con, String> {
        for p in ports {
            let Ok(Ok(s)) = timeout(Duration::from_secs(3), TcpStream::connect(("127.0.0.1", *p))).await else { continue };
            let mut c = Con { s, buf: vec![], version: 0 };
            let mut hello = b"API\0".to_vec();
            hello.extend((VERSIONS.len() as u32).to_be_bytes());
            hello.extend(VERSIONS.as_bytes());
            let first = async { c.s.write_all(&hello).await.map_err(|e| e.to_string())?; c.read().await };
            let v = timeout(Duration::from_secs(10), first).await.map_err(|_| format!("TWS on port {p} does not answer: allow the API in its settings (ActiveX and Socket Clients)"))??;
            c.version = v.first().and_then(|v| v.parse().ok()).ok_or("the program on the port of TWS speaks another language")?;
            c.send(&["71", "2", client, ""]).await?;
            return Ok(c);
        }
        Err(format!("neither TWS nor IB Gateway of Interactive Brokers is running on this computer with its API allowed (ports {})", ports.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(", ")))
    }
    async fn send(&mut self, f: &[&str]) -> Result<(), String> {
        self.s.write_all(&frame(f)).await.map_err(|e| e.to_string())
    }
    async fn read(&mut self) -> Result<Vec<String>, String> {
        loop {
            if self.buf.len() >= 4 {
                let n = u32::from_be_bytes(self.buf[..4].try_into().unwrap()) as usize;
                if n > 16 << 20 { return Err("a message of TWS is too long".into()); }
                if self.buf.len() >= 4 + n {
                    let t = String::from_utf8_lossy(&self.buf[4..4 + n]).into_owned();
                    self.buf.drain(..4 + n);
                    return Ok(t.strip_suffix('\0').unwrap_or(&t).split('\0').map(String::from).collect());
                }
            }
            if self.s.read_buf(&mut self.buf).await.map_err(|e| e.to_string())? == 0 { return Err("TWS has closed the connection".into()); }
        }
    }
}

fn contract(m: &[String], version: i32, p: &(&'static str, &'static str, &'static str, &'static str)) -> Option<Contract> {
    let mut i = if version < 164 { 5 } else { 4 };
    let last = m.get(i)?.get(..8)?.to_string();
    i += if version >= 182 { 2 } else { 1 };
    let (local, id, tick) = (m.get(i + 4)?.replace(' ', ""), m.get(i + 7)?.clone(), m.get(i + 8)?.parse::<f64>().ok()?);
    let size = m.get(i + if (110..164).contains(&version) { 10 } else { 9 })?.parse::<f64>().unwrap_or(1.0);
    if !(tick > 0.0) || local.is_empty() || local.contains('-') { return None; }
    let desc = format!("{} {}-{}-{}", p.3, &last[..4], &last[4..6], &last[6..]);
    Some(Contract { of: p.0, exchange: p.1, id, sym: Sym { name: local, desc, tick, step: tick, lot: 1.0, size: if size > 0.0 { size } else { 1.0 } } })
}
fn bars(m: &[String], tick: f64) -> Vec<Bar> {
    let f = |s: &String| s.parse::<f64>().unwrap_or(0.0);
    let p = |s: &String| (f(s) / tick).round() as i64;
    m.get(5..).unwrap_or(&[]).chunks_exact(8).filter_map(|r| {
        let ts = if r[0].len() == 8 { store::days_from_civil(r[0][..4].parse().ok()?, r[0][4..6].parse().ok()?, r[0][6..].parse().ok()?) * DAY } else { r[0].parse::<i64>().ok()? * SEC };
        (f(&r[4]) > 0.0).then(|| Bar { ts, o: p(&r[1]), h: p(&r[2]), l: p(&r[3]), c: p(&r[4]), vol: f(&r[5]).max(0.0) as u64, bid_vol: 0, ask_vol: 0, trades: (f(&r[7]) as u32).max(2), near: [0; 2] })
    }).collect()
}

#[derive(Default)]
struct Live {
    sym: String,
    tick: f64,
    px: [i64; 3],
    qty: [u32; 3],
    vol: f64,
    at: Nanos,
    side: Sides,
    kind: u8,
    depth: bool,
    book: [Vec<(i64, u32)>; 2],
}
impl Live {
    fn tick(&mut self, no: u32, px: Option<f64>, size: Option<f64>, now: Nanos) -> Option<MdEvent> {
        let price = match no { 1 | 66 => Some(0), 2 | 67 => Some(1), 4 | 68 => Some(2), _ => None };
        let sized = match no { 0 | 69 => Some(0), 3 | 70 => Some(1), 5 | 71 => Some(2), _ => price };
        if let (Some(k), Some(p)) = (price, px) { self.px[k] = if p > 0.0 { (p / self.tick).round() as i64 } else { 0 }; }
        if let (Some(k), Some(q)) = (sized, size.filter(|q| *q > 0.0 || price.is_none())) { self.qty[k] = q as u32; }
        if matches!(no, 8 | 74) {
            let v = size?;
            let new = v - self.vol;
            let first = self.vol == 0.0;
            self.vol = v;
            if first || new <= 0.0 || self.px[2] == 0 { return None; }
            let sell = self.side.sold(self.px[2], None, self.px[0], self.px[1]);
            return Some(MdEvent::Trade(Trade { sym: self.sym.clone(), ts: if self.at > 0 { self.at } else { now }, px: self.px[2], qty: new.min(u32::MAX as f64) as u32, aggressor: if sell { Side::Sell } else { Side::Buy } }));
        }
        let k = price.or(sized)?;
        (k < 2 && self.px[0] > 0 && self.px[1] > 0).then(|| MdEvent::Bbo(Bbo { sym: self.sym.clone(), ts: now, bid: self.px[0], bid_qty: self.qty[0], ask: self.px[1], ask_qty: self.qty[1] }))
    }
    fn level(&mut self, at: usize, what: u32, bid: bool, px: f64, qty: f64, now: Nanos) -> Vec<MdEvent> {
        let b = &mut self.book[!bid as usize];
        let old = b.clone();
        let new = ((px / self.tick).round() as i64, qty.clamp(0.0, u32::MAX as f64) as u32);
        match what { 0 if at <= b.len() => b.insert(at, new), 1 if at < b.len() => b[at] = new, 2 if at < b.len() => { b.remove(at); } _ => return vec![] }
        b.truncate(DEPTH);
        let side = if bid { Side::Buy } else { Side::Sell };
        let up = |px: i64, qty: u32| MdEvent::Depth(DepthUpdate { sym: self.sym.clone(), ts: now, side, px, qty });
        let gone = old.iter().filter(|o| !b.iter().any(|n| n.0 == o.0)).map(|o| up(o.0, 0));
        gone.chain(b.iter().filter(|n| !old.contains(n)).map(|n| up(n.0, n.1))).collect()
    }
}
const DEPTH: usize = 10;

struct Past {
    sym: String,
    kind: Hist,
    from: Nanos,
    to: Nanos,
}
fn piece(p: &Past) -> i64 {
    let most = if p.kind == Hist::D1 { 365 * DAY } else { 5 * DAY };
    (p.to - p.from).clamp(DAY, most)
}

pub async fn run(ports: Vec<u16>, mut cmds: UnboundedReceiver<Cmd>, out: Out) {
    let mut subs: Vec<String> = vec![];
    let mut first = None;
    let mut wait = 5;
    loop {
        if subs.is_empty() && first.is_none() { match cmds.recv().await { Some(c) => first = Some(c), None => return } }
        let t = Instant::now();
        let end = match Con::open(&ports, CLIENT).await { Ok(c) => session(c, first.take(), &mut subs, &mut cmds, &out).await, Err(e) => Err(e) };
        let Err(e) = end else { return };
        for s in &subs { let _ = out.ev.send(MdEvent::Gap { sym: s.clone(), ts: crate::now() }); }
        let mut left: Vec<Cmd> = first.take().into_iter().collect();
        while let Ok(c) = cmds.try_recv() { left.push(c); }
        for c in left { refuse(c, &e, &mut subs, &out); }
        (out.note)(format!("ICE | {e}{}", if subs.is_empty() { String::new() } else { format!("; next try in {wait} s") }));
        if subs.is_empty() { continue; }
        if t.elapsed() > Duration::from_secs(60) { wait = 5; }
        let until = Instant::now() + Duration::from_secs(wait);
        while let Ok(c) = tokio::time::timeout_at(until, cmds.recv()).await { match c { Some(c) => refuse(c, &e, &mut subs, &out), None => return } }
        wait = (wait * 2).min(120);
    }
}
fn refuse(c: Cmd, e: &str, subs: &mut Vec<String>, out: &Out) {
    match c {
        Cmd::List(t) => { let _ = t.send(Err(e.into())); }
        Cmd::Sub(s, on) => { subs.retain(|x| *x != s); if on { subs.push(s); } }
        Cmd::Hist(sym, kind, from, to) => { let _ = out.ev.send(MdEvent::Cut { sym, kind, from, to: if to > 0 { to } else { crate::now() } }); }
    }
}

async fn session(mut c: Con, first: Option<Cmd>, subs: &mut Vec<String>, cmds: &mut UnboundedReceiver<Cmd>, out: &Out) -> Result<(), String> {
    let mut no = 1000u32;
    let mut live: HashMap<u32, Live> = HashMap::new();
    let mut asked: HashMap<u32, usize> = HashMap::new();
    let mut lists: Vec<oneshot::Sender<Result<(), String>>> = vec![];
    let mut past: VecDeque<Past> = VecDeque::new();
    let mut running: Option<(u32, Instant)> = None;
    let mut got: Vec<Contract> = vec![];
    let mut late = false;
    let mut todo: VecDeque<Cmd> = first.into_iter().collect();
    c.send(&["59", "1", "3"]).await?;
    todo.extend(subs.iter().map(|s| Cmd::Sub(s.clone(), true)));
    let ask_all = |no: &mut u32, asked: &mut HashMap<u32, usize>| PRODUCTS.iter().enumerate().map(|(k, p)| { *no += 1; asked.insert(*no, k); (no.to_string(), p) }).collect::<Vec<_>>();
    for (id, p) in ask_all(&mut no, &mut asked) { ask_contracts(&mut c, &id, p).await?; }
    let find = |s: &str| { let (n, x) = s.rsplit_once('-')?; out.known.lock().unwrap().iter().find(|k| k.of == x && k.sym.name == n).cloned() };
    loop {
        while asked.is_empty() && !todo.is_empty() {
            match todo.pop_front().unwrap() {
                Cmd::List(t) => { let _ = t.send(Ok(())); }
                Cmd::Sub(s, true) => {
                    if !subs.contains(&s) { subs.push(s.clone()); }
                    let Some(k) = find(&s) else { (out.note)(format!("ICE | Interactive Brokers has no contract {s}")); subs.retain(|x| *x != s); continue };
                    if live.values().any(|l| l.sym == s) { continue; }
                    no += 1;
                    let _ = out.ev.send(MdEvent::Tick { sym: s.clone(), tick: k.sym.tick });
                    c.send(&["1", "11", &no.to_string(), &k.id, "", "FUT", "", "0", "", "", k.exchange, "", "USD", "", "", "0", "", "0", "0", ""]).await?;
                    live.insert(no, Live { sym: s, tick: k.sym.tick, ..Default::default() });
                }
                Cmd::Sub(s, false) => {
                    subs.retain(|x| *x != s);
                    if let Some(id) = live.iter().find(|l| l.1.sym == s).map(|l| *l.0) {
                        c.send(&["2", "1", &id.to_string()]).await?;
                        if live[&id].depth { c.send(&["11", "1", &id.to_string(), "0"]).await?; }
                        live.remove(&id);
                    }
                }
                Cmd::Hist(sym, kind, from, to) => {
                    let to = if to > 0 { to.min(crate::now()) } else { crate::now() };
                    if kind == Hist::Ticks || find(&sym).is_none() || from >= to { let _ = out.ev.send(MdEvent::History { sym, kind, bars: vec![], last: true }); } else { past.push_back(Past { sym, kind, from: from.max(0), to }); }
                }
            }
        }
        if let (None, Some(p)) = (&running, past.front()) {
            if let Some(k) = find(&p.sym) {
                no += 1;
                running = Some((no, Instant::now()));
                let len = piece(p);
                let (y, m, d) = store::civil(p.to.div_euclid(DAY));
                let t = p.to.rem_euclid(DAY) / SEC;
                let end = format!("{y:04}{m:02}{d:02}-{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60);
                let days = -(-len).div_euclid(DAY);
                let span = if days >= 365 { "1 Y".into() } else { format!("{days} D") };
                c.send(&["20", &no.to_string(), &k.id, "", "FUT", "", "0", "", "", k.exchange, "", "USD", "", "", "0", &end, if p.kind == Hist::D1 { "1 day" } else { "1 min" }, &span, "0", "TRADES", "2", "0", ""]).await?;
            } else { past.pop_front(); }
        }
        let m = tokio::select! {
            m = c.read() => m,
            x = cmds.recv() => { match x { Some(Cmd::List(t)) if !asked.is_empty() => lists.push(t), Some(x) => todo.push_back(x), None => return Ok(()) } continue }
            _ = sleep(Duration::from_secs(5)) => {
                if running.is_some_and(|r| r.1.elapsed() > Duration::from_secs(90)) { running = None; if let Some(p) = past.pop_front() { let _ = out.ev.send(MdEvent::Cut { sym: p.sym, kind: p.kind, from: p.from, to: p.to }); } }
                continue
            }
        }?;
        let g = |i: usize| m.get(i).map_or("", |s| s.as_str());
        let id = |i: usize| g(i).parse::<u32>().unwrap_or(0);
        let num = |i: usize| g(i).parse::<f64>().ok();
        match g(0) {
            "10" => { let i = if c.version < 164 { 2 } else { 1 }; if let Some(k) = asked.get(&id(i)) { got.extend(contract(&m, c.version, &PRODUCTS[*k])); } }
            "52" => { asked.remove(&id(2)); done(&asked, &mut got, &mut lists, out); }
            "1" => if let Some(l) = live.get_mut(&id(2)) { if let Some(e) = l.tick(id(3), num(4), num(5), crate::now()) { let _ = out.ev.send(e); } },
            "2" => if let Some(l) = live.get_mut(&id(2)) { if let Some(e) = l.tick(id(3), None, num(4), crate::now()) { let _ = out.ev.send(e); } },
            "46" => if let (Some(l), true) = (live.get_mut(&id(2)), matches!(id(3), 45 | 88)) { l.at = g(4).parse::<i64>().unwrap_or(0) * SEC; },
            "58" => if let Some(l) = live.get_mut(&id(2)) {
                l.kind = id(3) as u8;
                if l.kind >= 3 && !std::mem::replace(&mut late, true) { (out.note)("ICE | Prices of this account are 15 to 20 minutes old. Live ones need the market data of ICE Futures in the account at Interactive Brokers.".into()); }
                if l.kind == 1 && !l.depth {
                    l.depth = true;
                    let (n, s) = (id(2).to_string(), l.sym.clone());
                    if let Some(k) = find(&s) {
                        let mut f = vec!["10", "5", &n, &k.id, "", "FUT", "", "0", "", "", k.exchange];
                        if c.version >= 149 { f.push(""); }
                        f.extend(["USD", "", "", "10"]);
                        if c.version >= 146 { f.push("0"); }
                        f.push("");
                        c.send(&f).await?;
                    }
                }
            },
            "12" | "13" => if let Some(l) = live.get_mut(&id(2)) {
                let o = (g(0) == "13") as usize;
                for e in l.level(id(3) as usize, id(4 + o), g(5 + o) == "1", num(6 + o).unwrap_or(0.0), num(7 + o).unwrap_or(0.0), crate::now()) { let _ = out.ev.send(e); }
            },
            "17" => if running.is_some_and(|r| r.0 == id(1)) {
                running = None;
                if let Some(p) = past.front_mut() {
                    let tick = find(&p.sym).map_or(1.0, |k| k.sym.tick);
                    let from = (p.to - piece(p)).max(p.from);
                    let mut v = bars(&m, tick);
                    v.retain(|b| b.ts >= p.from && b.ts < p.to);
                    let end = v.is_empty() || from <= p.from;
                    let _ = out.ev.send(MdEvent::History { sym: p.sym.clone(), kind: p.kind, bars: v, last: end });
                    if end { past.pop_front(); } else { p.to = from; }
                }
            },
            "4" => {
                let (n, code, text) = (id(2), id(3), g(4));
                if asked.remove(&n).is_some() {
                    if code != 200 { (out.note)(format!("ICE | {text} ({code})")); }
                    done(&asked, &mut got, &mut lists, out);
                } else if running.is_some_and(|r| r.0 == n) {
                    running = None;
                    if let Some(p) = past.pop_front() {
                        if text.contains("no data") { let _ = out.ev.send(MdEvent::History { sym: p.sym, kind: p.kind, bars: vec![], last: true }); } else {
                            (out.note)(format!("ICE | History of {}: {text} ({code})", p.sym));
                            let _ = out.ev.send(MdEvent::Cut { sym: p.sym, kind: p.kind, from: p.from, to: p.to });
                        }
                    }
                } else if !(2100..2200).contains(&code) && code != 10_167 { (out.note)(format!("ICE | {}{text} ({code})", live.get(&n).map_or(String::new(), |l| format!("{}: ", l.sym)))); }
            }
            _ => {}
        }
    }
}
async fn ask_contracts(c: &mut Con, id: &str, p: &(&str, &str, &str, &str)) -> Result<(), String> {
    let mut f = vec!["9", "8", id, "0", p.2, "FUT", "", "0", "", "", p.1, "", "", "", "", "0", "", ""];
    if c.version >= 176 { f.push(""); }
    c.send(&f).await
}
fn done(asked: &HashMap<u32, usize>, got: &mut Vec<Contract>, lists: &mut Vec<oneshot::Sender<Result<(), String>>>, out: &Out) {
    if !asked.is_empty() { return; }
    if !got.is_empty() { *out.known.lock().unwrap() = std::mem::take(got); }
    for t in lists.drain(..) { let _ = t.send(Ok(())); }
}

#[derive(Clone, Debug)]
pub enum Ask {
    Quotes(Vec<String>),
    Scan(&'static str, &'static str, &'static str),
    News(String, &'static str),
    Article(String, String),
}
pub async fn ask(ports: &[u16], q: Ask) -> Result<String, String> {
    let mut c = Con::open(ports, "78").await?;
    timeout(Duration::from_secs(40), async {
        c.send(&["59", "1", "3"]).await?;
        match q {
            Ask::Quotes(v) => quotes(&mut c, v.into_iter().map(|s| (String::from("0"), s)).collect()).await,
            Ask::Scan(kind, place, code) => {
                let mut f = vec!["22"];
                if c.version < 143 { f.push("4"); }
                f.extend(["1", "50", kind, place, code]);
                f.extend([""; 13]);
                f.extend(["0", "", "", "ALL"]);
                if c.version >= 143 { f.push(""); }
                f.push("");
                c.send(&f).await?;
                let m = until(&mut c, "20", 2).await?;
                c.send(&["23", "1", "1"]).await?;
                let rows: Vec<&[String]> = m.get(4..).unwrap_or(&[]).chunks_exact(16).collect();
                if kind == "BOND" { return Ok(rows.iter().map(|r| format!("{}\t{}\t{}", r[2], r[9], r[10])).collect::<Vec<_>>().join("\n")); }
                quotes(&mut c, rows.iter().map(|r| (r[1].clone(), r[2].clone())).collect()).await
            }
            Ask::News(sym, from) => {
                let mut f = vec!["9", "8", "1", "0", &sym, "STK", "", "0", "", "", "SMART", "", "USD", "", "", "0", "", ""];
                if c.version >= 176 { f.push(""); }
                c.send(&f).await?;
                let (place, at) = if c.version < 164 { (2, 13) } else if c.version >= 182 { (1, 13) } else { (1, 12) };
                let m = until(&mut c, "10", place).await?;
                let id = m.get(at).cloned().unwrap_or_default();
                let mut f = vec!["86", "1", &id, from, "", "", "50"];
                if c.version >= 141 { f.push(""); }
                c.send(&f).await?;
                let mut v: Vec<String> = vec![];
                loop {
                    let m = c.read().await?;
                    let g = |i: usize| m.get(i).map_or("", |s| s.as_str());
                    match (g(0), g(1)) {
                        ("86", "1") => { let t = g(5); let t = if t.starts_with('{') { t.split_once('}').map_or(t, |x| x.1) } else { t }; v.push([g(2), g(3), g(4), t].map(|x| x.replace(['\t', '\n', '\r'], " ")).join("\t")); }
                        ("87", "1") => return Ok(v.join("\n")),
                        ("4", _) => failed(&m, "1")?,
                        _ => {}
                    }
                }
            }
            Ask::Article(from, id) => {
                let mut f = vec!["84", "1", from.as_str(), id.as_str()];
                if c.version >= 141 { f.push(""); }
                c.send(&f).await?;
                let m = until(&mut c, "83", 1).await?;
                if m.get(2).is_none_or(|k| k != "0") { return Err("this article is not a text".into()); }
                Ok(m.get(3).cloned().unwrap_or_default())
            }
        }
    }).await.map_err(|_| "No answer from TWS in time".to_string())?
}
fn failed(m: &[String], id: &str) -> Result<(), String> { if m.get(2).is_some_and(|x| x == id) { Err(format!("Interactive Brokers: {} ({})", m.get(4).map_or("", |s| s), m.get(3).map_or("", |s| s))) } else { Ok(()) } }
async fn until(c: &mut Con, kind: &str, at: usize) -> Result<Vec<String>, String> {
    loop {
        let m = c.read().await?;
        if m[0] == kind && m.get(at).is_some_and(|x| x == "1") { return Ok(m); }
        if m[0] == "4" { failed(&m, "1")?; }
    }
}
async fn quotes(c: &mut Con, v: Vec<(String, String)>) -> Result<String, String> {
    let mut got: Vec<[f64; 7]> = vec![[0.0; 7]; v.len()];
    let mut open: std::collections::HashSet<usize> = (0..v.len()).collect();
    for (k, (id, sym)) in v.iter().enumerate() { c.send(&["1", "11", &(k + 100).to_string(), id, sym, "STK", "", "0", "", "", "SMART", "", "USD", "", "", "0", "", "1", "0", ""]).await?; }
    let end = Instant::now() + Duration::from_secs(20);
    let mut why = String::new();
    while !open.is_empty() {
        let Ok(m) = tokio::time::timeout_at(end, c.read()).await else { break };
        let m = m?;
        let g = |i: usize| m.get(i).map_or("", |s| s.as_str());
        let Some(k) = g(2).parse::<usize>().ok().and_then(|n| n.checked_sub(100)).filter(|k| *k < v.len()) else { continue };
        let place = |no: &str| Some(match no { "4" | "68" => 0, "9" | "75" => 1, "14" | "76" => 2, "6" | "72" => 3, "7" | "73" => 4, "8" | "74" => 5, _ => return None });
        match g(0) {
            "1" | "2" => if let (Some(p), Ok(x)) = (place(g(3)), g(4).parse::<f64>()) { if x > 0.0 { got[k][p] = x; } },
            "58" => got[k][6] = g(3).parse().unwrap_or(0.0),
            "57" => { open.remove(&k); }
            "4" if g(3) != "10167" => { why = format!("Interactive Brokers: {} ({})", g(4), g(3)); open.remove(&k); }
            _ => {}
        }
    }
    let t: Vec<String> = v.iter().zip(&got).filter(|x| x.1[0] > 0.0 || x.1[1] > 0.0).map(|(s, x)| format!("{}\t{}", s.1, x.map(|x| x.to_string()).join("\t"))).collect();
    if t.is_empty() && !why.is_empty() { Err(why) } else { Ok(t.join("\n")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc::unbounded_channel;

    #[test]
    fn single_questions_are_answered() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = l.local_addr().unwrap().port();
            tokio::spawn(async move {
                loop {
                    let (s, _) = l.accept().await.unwrap();
                    let mut c = Con { s, buf: vec![], version: 0 };
                    while c.buf.len() < 4 { c.s.read_buf(&mut c.buf).await.unwrap(); }
                    c.buf.drain(..4);
                    c.read().await.unwrap();
                    c.send(&["187", ""]).await.unwrap();
                    while let Ok(m) = c.read().await {
                        match m[0].as_str() {
                            "22" => {
                                assert_eq!((m[1].as_str(), m[5].as_str(), m[19].as_str(), m[22].as_str(), m.len()), ("1", "MOST_ACTIVE", "0", "ALL", 25));
                                let mut f = vec!["20", "3", "1", "2"];
                                f.extend(["0", "11", "AAA", "STK", "", "0", "", "SMART", "USD", "AAA", "NMS", "NMS", "", "", "", ""]);
                                f.extend(["1", "22", "BBB", "STK", "", "0", "", "SMART", "USD", "BBB", "NMS", "NMS", "", "", "", ""]);
                                c.send(&f).await.unwrap();
                            }
                            "1" => {
                                assert_eq!((m[5].as_str(), m[17].as_str(), m.len()), ("STK", "1", 20));
                                if m[3] == "22" { c.send(&["4", "2", &m[2], "200", "No security definition", ""]).await.unwrap(); continue; }
                                for f in [&["58", "1", "#", "3"][..], &["1", "6", "#", "68", "101.5", "1", "0"], &["1", "6", "#", "75", "100", "0", "0"], &["2", "6", "#", "74", "5000"], &["57", "1", "#"]] { let f: Vec<&str> = f.iter().map(|x| if *x == "#" { m[2].as_str() } else { x }).collect(); c.send(&f).await.unwrap(); }
                            }
                            "9" => c.send(&["10", "1", "AAA", "STK", "", "", "0", "", "SMART", "USD", "AAA", "NMS", "NMS", "77", "0.01"]).await.unwrap(),
                            "86" => { assert_eq!((m[2].as_str(), m[3].as_str()), ("77", "BRFG+DJNL")); c.send(&["86", "1", "2026-12-24 14:30:00.0", "BRFG", "BRFG$04fb", "{A:1:L:en}Up it goes"]).await.unwrap(); c.send(&["87", "1", "0"]).await.unwrap(); }
                            "84" => c.send(&["83", "1", "0", "<p>Text</p>"]).await.unwrap(),
                            x => assert!(matches!(x, "71" | "59" | "23"), "{m:?}"),
                        }
                    }
                }
            });
            assert_eq!(ask(&[port], Ask::Scan("STK", "STK.US.MAJOR", "MOST_ACTIVE")).await.unwrap(), "AAA\t101.5\t100\t0\t0\t0\t5000\t3");
            assert_eq!(ask(&[port], Ask::News("AAA".into(), "BRFG+DJNL")).await.unwrap(), "2026-12-24 14:30:00.0\tBRFG\tBRFG$04fb\tUp it goes");
            assert_eq!(ask(&[port], Ask::Article("BRFG".into(), "BRFG$04fb".into())).await.unwrap(), "<p>Text</p>");
        });
    }

    async fn tws(l: tokio::net::TcpListener) {
        let (s, _) = l.accept().await.unwrap();
        let mut c = Con { s, buf: vec![], version: 0 };
        while c.buf.len() < 4 { c.s.read_buf(&mut c.buf).await.unwrap(); }
        assert_eq!(c.buf.drain(..4).collect::<Vec<_>>(), b"API\0");
        assert_eq!(c.read().await.unwrap(), [VERSIONS]);
        c.send(&["187", "20261228 09:00:00 JST"]).await.unwrap();
        while let Ok(m) = c.read().await {
            match m[0].as_str() {
                "9" if m[4] == "DX" => {
                    assert_eq!((m[5].as_str(), m[10].as_str(), m.len()), ("FUT", "NYBOT", 19));
                    c.send(&["10", &m[2], "DX", "FUT", "20270315 16:59:00 GB", "20270315", "0", "", "NYBOT", "USD", "DXH7", "DX", "DX", "555", "0.005", "1000", "ACTIVETIM", "NYBOT", "1", "0", "US Dollar Index"]).await.unwrap();
                    c.send(&["52", "1", &m[2]]).await.unwrap();
                }
                "9" => c.send(&["4", "2", &m[2], "200", "No security definition has been found for the request", ""]).await.unwrap(),
                "1" => {
                    assert_eq!((m[3].as_str(), m[10].as_str()), ("555", "NYBOT"));
                    for f in [&["58", "1", "#", "3"][..], &["1", "6", "#", "66", "98.000", "4", "0"], &["1", "6", "#", "67", "98.010", "5", "0"], &["1", "6", "#", "68", "98.010", "1", "0"], &["2", "6", "#", "74", "100"], &["2", "6", "#", "74", "103"]] {
                        let f: Vec<&str> = f.iter().map(|x| if *x == "#" { m[2].as_str() } else { x }).collect();
                        c.send(&f).await.unwrap();
                    }
                }
                "20" => {
                    assert_eq!((m[2].as_str(), m[16].as_str(), m[19].as_str(), m[20].as_str()), ("555", "1 min", "TRADES", "2"));
                    c.send(&["17", &m[1], "", "", "1", "1798000000", "98", "98.02", "97.99", "98.01", "12", "98", "3"]).await.unwrap();
                }
                x => assert!(matches!(x, "71" | "59" | "2"), "{m:?}"),
            }
        }
    }
    #[test]
    fn contracts_prices_and_history_through_the_broker() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = l.local_addr().unwrap().port();
            let server = tokio::spawn(tws(l));
            let (tx, rx) = unbounded_channel();
            let (ev, mut evs) = unbounded_channel();
            let known = Arc::new(std::sync::Mutex::new(vec![]));
            tokio::spawn(run(vec![port], rx, Out { known: known.clone(), note: Box::new(|_| ()), ev }));
            let (t, r) = oneshot::channel();
            tx.send(Cmd::List(t)).ok().unwrap();
            timeout(Duration::from_secs(10), r).await.unwrap().unwrap().unwrap();
            let k = known.lock().unwrap().clone();
            assert_eq!((k.len(), k[0].sym.name.as_str(), k[0].sym.tick, k[0].sym.size, k[0].sym.desc.as_str()), (1, "DXH7", 0.005, 1000.0, "US Dollar Index 2027-03-15"));
            tx.send(Cmd::Sub("DXH7-ICEUS".into(), true)).ok().unwrap();
            let at = 1_798_000_000 * SEC;
            tx.send(Cmd::Hist("DXH7-ICEUS".into(), Hist::M1, at - 60 * SEC, at + 60 * SEC)).ok().unwrap();
            let (mut trade, mut bbo, mut hist) = (None, None, None);
            while trade.is_none() || bbo.is_none() || hist.is_none() {
                match timeout(Duration::from_secs(10), evs.recv()).await.unwrap().unwrap() { MdEvent::Trade(t) => trade = Some(t), MdEvent::Bbo(b) => bbo = Some(b), MdEvent::History { bars, last, .. } => hist = Some((bars, last)), _ => {} }
            }
            let (t, b, (h, last)) = (trade.unwrap(), bbo.unwrap(), hist.unwrap());
            assert_eq!((t.px, t.qty, t.aggressor), (19_602, 3, Side::Buy));
            assert_eq!((b.bid, b.bid_qty, b.ask, b.ask_qty), (19_600, 4, 19_602, 5));
            assert_eq!((h.len(), h[0].ts, h[0].o, h[0].h, h[0].l, h[0].c, h[0].vol, last), (1, at, 19_600, 19_604, 19_598, 19_602, 12, true));
            assert!(!server.is_finished());
        });
    }
    #[test]
    fn the_book_goes_by_places() {
        let mut l = Live { sym: "X".into(), tick: 1.0, ..Default::default() };
        let q = |v: Vec<MdEvent>| v.into_iter().map(|e| match e { MdEvent::Depth(d) => (d.px, d.qty), _ => unreachable!() }).collect::<Vec<_>>();
        assert_eq!(q(l.level(0, 0, true, 10.0, 5.0, 1)), [(10, 5)]);
        assert_eq!(q(l.level(0, 0, true, 11.0, 2.0, 1)), [(11, 2)]);
        assert_eq!(q(l.level(1, 1, true, 10.0, 7.0, 1)), [(10, 7)]);
        assert_eq!(q(l.level(0, 2, true, 0.0, 0.0, 1)), [(11, 0)]);
        assert!(l.level(5, 1, true, 1.0, 1.0, 1).is_empty());
    }
}
