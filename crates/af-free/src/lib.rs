mod book;
mod ecb;
mod ex;
pub mod http;
pub mod ib;

use af_core::*;
use book::Book;
use ex::{f, pairs, u, Candle, Chans, Ex, Levels, Msg, Sym, EX};
use futures_util::{SinkExt, StreamExt};
use http::Http;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::time::sleep;
use tokio_tungstenite::tungstenite::Message;

const PAGES: usize = 300;
const EMPTY: [i64; 2] = [10, 900];
const MIN_MS: i64 = 60_000;

pub fn now() -> Nanos {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i64)
}
fn find(sym: &str) -> Option<(usize, &'static Ex, &str)> {
    let (x, id) = sym.rsplit_once('-')?;
    EX.iter().enumerate().find(|e| e.1.id == id).map(|e| (e.0, e.1, x))
}
pub fn is_coin(sym: &str) -> bool {
    find(sym).is_some_and(|e| !e.1.ws.is_empty())
}
pub fn is_free(sym: &str) -> bool {
    find(sym).is_some()
}
pub fn exchanges() -> impl Iterator<Item = (&'static str, &'static str)> {
    EX.iter().map(|e| (e.id, e.name))
}
fn unit(s: &Sym) -> f64 {
    let least = if s.lot >= 1.0 { 1e-3 } else { 1e-4 };
    let mut v = s.lot;
    while v * s.step * 1e3 < least { v *= 10.0; }
    v
}

type List = tokio::sync::Mutex<Option<Arc<Vec<Sym>>>>;
#[derive(Default)]
struct Shared {
    lists: Vec<List>,
    busy: AtomicUsize,
    query: Mutex<String>,
    hints: Mutex<HashMap<String, f64>>,
    notes: Mutex<Vec<String>>,
    ib: Option<UnboundedSender<ib::Cmd>>,
    ib_on: AtomicBool,
    contracts: Arc<Mutex<Vec<ib::Contract>>>,
}
impl Shared {
    fn note(&self, s: String) {
        self.notes.lock().unwrap().push(s);
    }
    fn broker(&self) -> Option<&UnboundedSender<ib::Cmd>> {
        self.ib.as_ref().filter(|_| self.ib_on.load(Relaxed))
    }
    async fn list(&self, k: usize) -> Result<Arc<Vec<Sym>>, String> {
        let mut g = self.lists[k].lock().await;
        if let Some(v) = &*g { return Ok(v.clone()); }
        let (e, mut h, mut v, mut err) = (&EX[k], Http::default(), vec![], None);
        if e.id == "ECB" { v = ecb::syms(); } else if e.ws.is_empty() {
            let (t, r) = tokio::sync::oneshot::channel();
            let Some(ib) = self.broker() else { return Err(OFF.into()) };
            let _ = ib.send(ib::Cmd::List(t));
            r.await.map_err(|_| "no answer".to_string())??;
            v = self.contracts.lock().unwrap().iter().filter(|c| c.of == e.id).map(|c| c.sym.clone()).collect();
            if v.is_empty() { return Err("Interactive Brokers gave no contracts".into()); }
        }
        for (url, body) in e.lists {
            match h.json(url, *body).await { Ok(j) => v.extend((e.syms)(&j)), Err(x) => err = Some(x) }
        }
        if v.is_empty() { return Err(err.unwrap_or("the list of symbols is empty".into())); }
        let v = Arc::new(v);
        if err.is_none() { *g = Some(v.clone()); }
        Ok(v)
    }
    async fn sym(&self, k: usize, x: &str) -> Result<Option<Sym>, String> {
        let s = self.list(k).await?.iter().find(|s| s.name == x).map(|s| self.hinted(s, k));
        if s.is_none() { self.note(format!("{} has no symbol {x}", EX[k].name)); }
        Ok(s)
    }
    fn hinted(&self, s: &Sym, k: usize) -> Sym {
        let t = self.hints.lock().unwrap().get(&format!("{}-{}", s.name, EX[k].id)).copied();
        Sym { step: t.unwrap_or(s.tick).min(s.tick), ..s.clone() }
    }
}

const OFF: &str = "futures of ICE need an account of your own at Interactive Brokers: start TWS or IB Gateway and switch \"ICE Futures\" on in the Connection settings";

enum Cmd {
    Sub(String, bool),
    Hist(String, Hist, Nanos, Nanos),
    Lists,
    Learn(String),
}

pub struct Free {
    tx: UnboundedSender<Cmd>,
    rx: Option<UnboundedReceiver<MdEvent>>,
    sh: Arc<Shared>,
}

impl Default for Free {
    fn default() -> Self {
        Free::new()
    }
}
impl Free {
    pub fn new() -> Free {
        let (tx, mut cmds) = unbounded_channel();
        let (out, rx) = unbounded_channel::<MdEvent>();
        let (ib, ib_cmds) = unbounded_channel();
        let sh = Arc::new(Shared { lists: EX.iter().map(|_| List::default()).collect(), ib: Some(ib), ..Default::default() });
        let s = sh.clone();
        std::thread::Builder::new()
            .name("free".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("start the network");
                rt.block_on(async move {
                    let note = s.clone();
                    tokio::spawn(ib::run(ib::PORTS.to_vec(), ib_cmds, ib::Out { known: s.contracts.clone(), note: Box::new(move |t| note.note(t)), ev: out.clone() }));
                    let mut live: HashMap<usize, UnboundedSender<(String, bool)>> = HashMap::new();
                    let mut past: HashMap<usize, UnboundedSender<(String, Hist, Nanos, Nanos)>> = HashMap::new();
                    while let Some(c) = cmds.recv().await {
                        match c {
                            Cmd::Sub(sym, on) => if let Some((k, e, x)) = find(&sym) {
                                if e.ws.is_empty() {
                                    if e.id == "ECB" { for q in ecb::syms() { let _ = out.send(MdEvent::Tick { sym: format!("{}-ECB", q.name), tick: q.tick }); } } else if let Some(ib) = s.broker() { let _ = ib.send(ib::Cmd::Sub(sym, on)); }
                                    continue;
                                }
                                let t = live.entry(k).or_insert_with(|| { let (t, r) = unbounded_channel(); tokio::spawn(stream(k, s.clone(), r, out.clone())); t });
                                let _ = t.send((x.to_string(), on));
                            },
                            Cmd::Hist(sym, kind, from, to) => if let Some((k, e, x)) = find(&sym) {
                                if e.id == "ECB" {
                                    let (s, out, known) = (s.clone(), out.clone(), kind == Hist::D1 && ecb::syms().iter().any(|q| q.name == x));
                                    tokio::spawn(async move {
                                        let to = if to > 0 { to } else { now() };
                                        let r = if known { ecb::bars(from, to).await } else { Ok(vec![]) };
                                        let _ = out.send(match r { Ok(bars) => MdEvent::History { sym, kind, bars, last: true }, Err(e) => { s.note(format!("{sym}: {e}")); MdEvent::Cut { sym, kind, from, to } } });
                                    });
                                    continue;
                                }
                                if e.ws.is_empty() {
                                    if let Some(ib) = s.broker() { let _ = ib.send(ib::Cmd::Hist(sym, kind, from, to)); } else { let _ = out.send(MdEvent::Cut { sym, kind, from, to: if to > 0 { to } else { now() } }); }
                                    continue;
                                }
                                let t = past.entry(k).or_insert_with(|| { let (t, r) = unbounded_channel(); tokio::spawn(history(k, s.clone(), r, out.clone())); t });
                                let _ = t.send((sym, kind, from, to));
                            },
                            Cmd::Learn(sym) => if let Some((k, _, x)) = find(&sym) {
                                let (s, x) = (s.clone(), x.to_string());
                                tokio::spawn(async move { if let Err(e) = s.sym(k, &x).await { s.note(e); } });
                            },
                            Cmd::Lists => for k in 0..EX.len() {
                                if EX[k].id.starts_with("ICE") && s.broker().is_none() || s.lists[k].try_lock().map_or(true, |g| g.is_some()) { continue; }
                                s.busy.fetch_add(1, Relaxed);
                                let s = s.clone();
                                tokio::spawn(async move {
                                    if let Err(e) = s.list(k).await { s.note(format!("{}: {e}", EX[k].name)); }
                                    s.busy.fetch_sub(1, Relaxed);
                                });
                            },
                        }
                    }
                });
            })
            .expect("start the thread of the free services");
        Free { tx, rx: Some(rx), sh }
    }
    pub fn use_broker(&self, on: bool) {
        self.sh.ib_on.store(on, Relaxed);
    }
    pub fn search(&self, text: &str) {
        *self.sh.query.lock().unwrap() = plain(find(&text.to_uppercase()).map_or(text, |f| &text[..f.2.len()]));
        let _ = self.tx.send(Cmd::Lists);
        std::thread::sleep(Duration::from_millis(2));
    }
    pub fn learn(&self, sym: &str) {
        let _ = self.tx.send(Cmd::Learn(sym.into()));
    }
    pub fn listed(&self, id: &str) -> Option<Vec<Found>> {
        let k = EX.iter().position(|e| e.id == id)?;
        let g = self.sh.lists[k].try_lock().ok()?;
        let mut v: Vec<Found> = g.as_ref()?.iter().map(|s| describe(s, &EX[k])).collect();
        v.sort_by(|a, b| a.symbol.cmp(&b.symbol));
        Some(v)
    }
    pub fn found(&self) -> (Vec<Found>, bool) {
        let q = self.sh.query.lock().unwrap().clone();
        let mut v = vec![];
        for (k, e) in EX.iter().enumerate() {
            let Ok(g) = self.sh.lists[k].try_lock() else { continue };
            for s in g.iter().flat_map(|l| l.iter()) {
                let n = plain(&s.name);
                if n.starts_with(&q) || q.len() > 2 && (n.contains(&q) || plain(&s.desc).contains(&q)) { v.push(((!n.starts_with(&q), n.len(), k), describe(s, e))); }
            }
        }
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v.truncate(500);
        (v.into_iter().map(|x| x.1).collect(), self.sh.busy.load(Relaxed) == 0)
    }
    pub fn info(&self, sym: &str) -> Option<Found> {
        let (k, e, x) = find(sym)?;
        let own = self.sh.hints.lock().unwrap().get(sym).copied();
        let g = self.sh.lists[k].try_lock().ok()?;
        g.as_ref()?.iter().find(|s| s.name == x).map(|s| Found { tick_size: own.unwrap_or(s.tick), ..describe(&self.sh.hinted(s, k), e) })
    }
    pub fn tick(&self, sym: &str) -> Option<f64> {
        let (k, _, x) = find(sym)?;
        self.sh.lists[k].try_lock().ok()?.as_ref()?.iter().find(|s| s.name == x).map(|s| s.tick)
    }
    pub fn hint(&self, sym: &str, tick: f64) {
        let mut h = self.sh.hints.lock().unwrap();
        if tick > 0.0 { h.insert(sym.into(), tick); } else { h.remove(sym); }
    }
    pub fn notes(&self) -> Vec<String> {
        std::mem::take(&mut self.sh.notes.lock().unwrap())
    }
}
fn describe(s: &Sym, e: &Ex) -> Found {
    Found { symbol: format!("{}-{}", s.name, e.id), exchange: e.name.into(), description: s.desc.clone(), tick_size: s.tick, point_value: s.size, unit: unit(s) }
}
fn plain(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect()
}

impl MarketDataFeed for Free {
    fn subscribe(&mut self, sym: &SymbolId, _: bool) -> Result<(), FeedError> {
        self.tx.send(Cmd::Sub(sym.clone(), true)).map_err(|_| FeedError::NotConnected)
    }
    fn unsubscribe(&mut self, sym: &SymbolId) -> Result<(), FeedError> {
        self.tx.send(Cmd::Sub(sym.clone(), false)).map_err(|_| FeedError::NotConnected)
    }
    fn request_history(&mut self, sym: &SymbolId, kind: Hist, from: Nanos, to: Nanos) -> Result<(), FeedError> {
        self.tx.send(Cmd::Hist(sym.clone(), kind, from, to)).map_err(|_| FeedError::NotConnected)
    }
    fn events(&mut self) -> Option<UnboundedReceiver<MdEvent>> {
        self.rx.take()
    }
}


enum Order {
    Own,
    Wait(Vec<Msg>),
    At(u64),
}
struct Live {
    book: Book,
    tick: f64,
    unit: f64,
    carry: [f64; 2],
    order: Order,
    heard: Nanos,
}
type Whole = (String, Result<(u64, Levels, Levels), String>);

async fn stream(k: usize, sh: Arc<Shared>, mut cmds: UnboundedReceiver<(String, bool)>, out: UnboundedSender<MdEvent>) {
    let e = &EX[k];
    let mut live: HashMap<String, Live> = HashMap::new();
    let mut wait = 1;
    let mut late: Vec<String> = vec![];
    loop {
        while live.is_empty() {
            let c = if late.is_empty() { cmds.recv().await } else { tokio::time::timeout(LATE, cmds.recv()).await.unwrap_or_else(|_| Some((late.remove(0), true))) };
            let Some((x, on)) = c else { return };
            late.retain(|l| *l != x);
            if on { add(k, &sh, &mut live, &x, &mut late, &out).await; }
        }
        let t = tokio::time::Instant::now();
        let end = session(k, &sh, &mut live, &mut late, &mut cmds, &out).await;
        if let Ok(true) = end { return; }
        for l in live.values_mut() {
            l.book.clear();
            send(&mut l.book, 0, true, &out);
            l.order = if e.snap.is_some() { Order::Wait(vec![]) } else { Order::Own };
            let _ = out.send(MdEvent::Gap { sym: l.book.sym.clone(), ts: l.heard });
        }
        match end {
            Ok(_) => {}
            Err(x) => {
                if t.elapsed() > Duration::from_secs(60) { wait = 1; }
                sh.note(format!("{}: {x}; next try in {wait} s", e.name));
                sleep(Duration::from_secs(wait)).await;
                wait = (wait * 2).min(60);
            }
        }
    }
}
const LATE: Duration = Duration::from_secs(20);
async fn add(k: usize, sh: &Shared, live: &mut HashMap<String, Live>, x: &str, late: &mut Vec<String>, out: &UnboundedSender<MdEvent>) -> bool {
    if live.contains_key(x) { return false; }
    match sh.sym(k, x).await {
        Ok(None) => false,
        Ok(Some(s)) => {
            let q = unit(&s);
            let _ = out.send(MdEvent::Tick { sym: format!("{x}-{}", EX[k].id), tick: s.tick });
            live.insert(x.into(), Live { book: Book::new(&format!("{x}-{}", EX[k].id), s.tick, q), tick: s.tick, unit: q, carry: [0.0; 2], order: if EX[k].snap.is_some() { Order::Wait(vec![]) } else { Order::Own }, heard: now() });
            true
        }
        Err(e) => { sh.note(format!("{e}; {x} waits for the list")); late.push(x.into()); false }
    }
}
fn send(b: &mut Book, ts: i64, bid_new: bool, out: &UnboundedSender<MdEvent>) {
    let mut v = vec![];
    b.flush(if ts > 0 { ts } else { now() }, bid_new, &mut v);
    for e in v { let _ = out.send(e); }
}
fn whole(e: &'static Ex, x: &str, wait_ms: u64, to: &UnboundedSender<Whole>) {
    let Some((url, id)) = e.snap else { return };
    let (x, to) = (x.to_string(), to.clone());
    tokio::spawn(async move {
        sleep(Duration::from_millis(wait_ms)).await;
        let r = Http::default().json(&url(&x), None).await.map(|v| { let d = if v["data"].is_object() { &v["data"] } else { &v }; (u(&d[id]), pairs(&d["bids"]), pairs(&d["asks"])) });
        let _ = to.send((x, r));
    });
}

async fn session(k: usize, sh: &Shared, live: &mut HashMap<String, Live>, late: &mut Vec<String>, cmds: &mut UnboundedReceiver<(String, bool)>, out: &UnboundedSender<MdEvent>) -> Result<bool, String> {
    let e = &EX[k];
    let url = if e.ws.starts_with("https") { ticket(e.ws).await? } else { e.ws.to_string() };
    let (ws, _) = tokio::time::timeout(Duration::from_secs(20), tokio_tungstenite::connect_async(url.as_str())).await.map_err(|_| "no answer in time".to_string())?.map_err(|x| x.to_string())?;
    let (mut tx, mut rx) = ws.split();
    let (snap_tx, mut snaps) = unbounded_channel::<Whole>();
    for x in live.keys() {
        for m in (e.sub)(x, true) { tx.send(Message::text(m.to_string())).await.map_err(|x| x.to_string())?; }
        whole(e, x, 600, &snap_tx);
    }
    let mut chans = Chans::new();
    let mut beat = tokio::time::interval(Duration::from_secs(if e.ping.0 > 0 { e.ping.0 } else { 20 }));
    beat.tick().await;
    let mut heard = tokio::time::Instant::now();
    let mut msgs = vec![];
    let mut again = tokio::time::interval(LATE);
    again.tick().await;
    for l in live.values_mut() { l.heard = now(); }
    loop {
        tokio::select! {
            m = rx.next() => {
                let m = match m { Some(Ok(m)) => m, Some(Err(x)) => return Err(x.to_string()), None => return Err("the connection was closed".into()) };
                heard = tokio::time::Instant::now();
                for l in live.values_mut() { l.heard = now(); }
                let v: Value = match &m {
                    Message::Text(t) => match serde_json::from_str(t.as_str()) { Ok(v) => v, Err(_) => continue },
                    Message::Binary(b) => match serde_json::from_slice(b) { Ok(v) => v, Err(_) => continue },
                    Message::Close(c) => return Err(c.as_ref().map_or("the connection was closed".into(), |c| format!("closed: {}", c.reason))),
                    _ => continue,
                };
                (e.read)(&v, &mut chans, &mut msgs);
                for m in msgs.drain(..) {
                    match m {
                        Msg::Say(t) => tx.send(Message::text(t)).await.map_err(|x| x.to_string())?,
                        Msg::Fault(t) => sh.note(format!("{}: {t}", e.name)),
                        m => if let Some(x) = take(e, live, m, out) { whole(e, &x, 1000, &snap_tx); },
                    }
                }
            }
            Some((x, r)) = snaps.recv() => {
                let Some(l) = live.get_mut(&x) else { continue };
                if !matches!(l.order, Order::Wait(_)) { continue; }
                let (n, bids, asks) = match r.and_then(|r| if r.0 == 0 { Err(format!("{x}: there was no book in the answer")) } else { Ok(r) }) { Ok(r) => r, Err(t) => { sh.note(t); whole(e, &x, 5000, &snap_tx); continue } };
                let Order::Wait(old) = std::mem::replace(&mut l.order, Order::At(n)) else { continue };
                if old.first().is_some_and(|m| matches!(m, Msg::Change { seq: Some((first, ..)), .. } if *first > n + 1)) { l.order = Order::Wait(old); whole(e, &x, 1000, &snap_tx); continue; }
                l.book.whole(&bids, &asks);
                send(&mut l.book, 0, true, out);
                let mut gap = false;
                for m in old { gap |= take(e, live, m, out).is_some(); }
                if gap { whole(e, &x, 1000, &snap_tx); }
            }
            c = cmds.recv() => {
                let Some((x, on)) = c else { return Ok(true) };
                late.retain(|l| *l != x);
                if on { if !add(k, sh, live, &x, late, out).await { continue; } whole(e, &x, 600, &snap_tx); } else if live.remove(&x).is_none() { continue; }
                if !on && e.id == "BITFINEX" {
                    let v: Vec<i64> = chans.iter().filter(|c| c.1 .1 == x).map(|c| *c.0).collect();
                    for n in v { chans.remove(&n); tx.send(Message::text(format!(r#"{{"event":"unsubscribe","chanId":{n}}}"#))).await.map_err(|x| x.to_string())?; }
                }
                for m in (e.sub)(&x, on) { tx.send(Message::text(m.to_string())).await.map_err(|x| x.to_string())?; }
                if live.is_empty() { let _ = tx.close().await; return Ok(false); }
            }
            _ = again.tick(), if !late.is_empty() => {
                let x = late.remove(0);
                if !add(k, sh, live, &x, late, out).await { continue; }
                whole(e, &x, 600, &snap_tx);
                for m in (e.sub)(&x, true) { tx.send(Message::text(m.to_string())).await.map_err(|x| x.to_string())?; }
            }
            _ = beat.tick() => {
                if heard.elapsed() > Duration::from_secs(75) { return Err("nothing came for a minute".into()); }
                if e.ping.0 > 0 { tx.send(Message::text(e.ping.1)).await.map_err(|x| x.to_string())?; }
            }
        }
    }
}
fn take(e: &Ex, live: &mut HashMap<String, Live>, m: Msg, out: &UnboundedSender<MdEvent>) -> Option<String> {
    match m {
        Msg::Book { sym, ts, bids, asks } => {
            let l = live.get_mut(&sym)?;
            l.book.whole(&bids, &asks);
            send(&mut l.book, ts, true, out);
        }
        Msg::Change { sym, ts, bids, asks, seq } => {
            let l = live.get_mut(&sym)?;
            if let Some((_, last, prev)) = seq {
                match &mut l.order {
                    Order::Wait(v) => { v.push(Msg::Change { sym, ts, bids, asks, seq }); return None; }
                    Order::At(n) if last <= *n => return None,
                    Order::At(n) if prev > *n => { l.order = Order::Wait(vec![Msg::Change { sym: sym.clone(), ts, bids, asks, seq }]); return Some(sym); }
                    o => *o = Order::At(last),
                }
            }
            for (p, q) in &bids { l.book.set(false, *p, *q); }
            for (p, q) in &asks { l.book.set(true, *p, *q); }
            if e.depth > 0 { l.book.trim(e.depth); }
            let top = bids.iter().filter(|b| b.1 > 0.0).map(|b| b.0).fold(0.0, f64::max);
            let new = l.book.best_bid().is_some_and(|b| b == (top / l.tick).round() as i64);
            send(&mut l.book, ts, new, out);
        }
        Msg::Trade { sym, ts, px, qty, buy } => {
            let l = live.get_mut(&sym)?;
            let q = qty / l.unit + l.carry[buy as usize];
            let n = (q + 1e-6).floor();
            l.carry[buy as usize] = (q - n).max(0.0);
            if n >= 1.0 && px > 0.0 { let _ = out.send(MdEvent::Trade(Trade { sym: l.book.sym.clone(), ts: if ts > 0 { ts } else { now() }, px: (px / l.tick).round() as i64, qty: n.min(u32::MAX as f64) as u32, aggressor: if buy { Side::Buy } else { Side::Sell } })); }
        }
        Msg::Closed { sym, ts, px, qty, buy } => {
            let l = live.get_mut(&sym)?;
            let n = (qty / l.unit + 1e-6).floor();
            if n >= 1.0 && px > 0.0 { let _ = out.send(MdEvent::Hidden(Hidden { sym: l.book.sym.clone(), ts: if ts > 0 { ts } else { now() }, px: (px / l.tick).round() as i64, qty: n.min(u32::MAX as f64) as u32, side: if buy { Side::Buy } else { Side::Sell }, kind: Kind::Liquidation })); }
        }
        Msg::Say(_) | Msg::Fault(_) => {}
    }
    None
}
async fn ticket(url: &str) -> Result<String, String> {
    let v = Http::default().json(url, Some("")).await?;
    let (t, at) = (v["data"]["token"].as_str(), v["data"]["instanceServers"][0]["endpoint"].as_str());
    t.zip(at).map(|(t, at)| format!("{at}?token={t}")).ok_or("no ticket for the stream".into())
}


async fn history(k: usize, sh: Arc<Shared>, mut asks: UnboundedReceiver<(String, Hist, Nanos, Nanos)>, out: UnboundedSender<MdEvent>) {
    let mut h = Http::default();
    while let Some((sym, kind, from, to)) = asks.recv().await {
        let x = sym.rsplit_once('-').map_or("", |s| s.0);
        let mut left = (from, if to > 0 { to.min(now()) } else { now() });
        let r = match sh.sym(k, x).await.inspect(|s| if let Some(s) = s { let _ = out.send(MdEvent::Tick { sym: sym.clone(), tick: s.tick }); }) { Ok(Some(s)) => if kind == Hist::Ticks { ticks(&EX[k], &mut h, &s, &sym, &mut left, &out).await } else { bars(&EX[k], &mut h, &s, &sym, kind, &mut left, &out).await }, Ok(None) => { left.1 = left.0; Ok(()) } Err(e) => Err(e) };
        if let Err(e) = r { sh.note(format!("{sym}: {e}")); }
        let _ = out.send(if left.0 < left.1 { MdEvent::Cut { sym, kind, from: left.0, to: left.1 } } else { MdEvent::History { sym, kind, bars: vec![], last: true } });
    }
}
async fn bars(e: &Ex, h: &mut Http, s: &Sym, sym: &str, kind: Hist, left: &mut (Nanos, Nanos), out: &UnboundedSender<MdEvent>) -> Result<(), String> {
    let day = kind == Hist::D1;
    let step = if day { 1440 * MIN_MS } else { MIN_MS };
    let page = if day { e.page.min(90) } else { e.page };
    let mut first = (left.0 / 1_000_000).max(0).div_euclid(step) * step;
    if !day && e.reach > 0 { first = first.max((now() / 1_000_000 - e.reach * step).div_euclid(step) * step); }
    let mut to = -(-left.1 / 1_000_000).div_euclid(step) * step;
    let (mut v, mut seen): (Vec<Candle>, _) = (vec![], to);
    let give = |v: &mut Vec<Candle>, left: &mut (Nanos, Nanos), t: i64| {
        v.sort_by_key(|c| c.t);
        v.dedup_by_key(|c| c.t);
        let b: Vec<Bar> = v.drain(..).map(|c| bar(s, &c)).collect();
        if !b.is_empty() { let _ = out.send(MdEvent::History { sym: sym.into(), kind, bars: b, last: false }); }
        left.1 = t * 1_000_000;
    };
    let mut n = 0;
    while to > first {
        let t = (to - page * step).max(first);
        let (url, body) = (e.bars)(&s.name, day, t, to.min(now() / 1_000_000 + 1));
        let mut c = match h.json(&url, body.as_deref()).await { Ok(j) => {
            let mut c = (e.candles)(&j);
            if e.id == "DERIBIT" && !s.name.contains('_') { for (c, x) in c.iter_mut().zip(j["result"]["cost"].as_array().map_or(&[][..], |a| a)) { c.v = f(x); } }
            c
        } Err(x) => { give(&mut v, left, to); return Err(x); } };
        c.retain(|c| c.t >= t && c.t < to && c.c > 0.0);
        if !c.is_empty() { seen = t; }
        v.append(&mut c);
        (to, n) = (t, n + 1);
        if seen - to >= EMPTY[day as usize] * 1440 * MIN_MS { to = first; }
        if v.len() >= 20_000 || n % 40 == 0 || to <= first { give(&mut v, left, to); }
        sleep(Duration::from_millis(80)).await;
    }
    *left = (left.0, left.0);
    Ok(())
}
fn bar(s: &Sym, c: &Candle) -> Bar {
    let (p, q) = (|x: f64| (x / s.tick).round() as i64, |x: f64| (x / unit(s)).round() as u64);
    let vol = q(c.v);
    let ask = c.buy.map(|b| q(b).min(vol));
    Bar { ts: c.t * 1_000_000, o: p(c.o), h: p(c.h), l: p(c.l), c: p(c.c), vol, bid_vol: ask.map_or(0, |a| vol - a), ask_vol: ask.unwrap_or(0), trades: c.n.max(2), near: [0; 2] }
}
async fn ticks(e: &Ex, h: &mut Http, s: &Sym, sym: &str, left: &mut (Nanos, Nanos), out: &UnboundedSender<MdEvent>) -> Result<(), String> {
    let (ask, end) = *left;
    left.0 = end;
    let base = match e.id { "BINANCE" => "https://api.binance.com/api/v3/aggTrades", "BINANCEF" => "https://fapi.binance.com/fapi/v1/aggTrades", _ => return Ok(()) };
    let from = ask.max(now() - 4 * 3600 * 1_000_000_000).div_euclid(MIN_MS * 1_000_000) * MIN_MS * 1_000_000;
    if from >= end { return Ok(()); }
    let q = unit(s);
    let (mut v, mut next, mut over) = (vec![], None::<u64>, false);
    let rest = Duration::from_millis(if e.id == "BINANCEF" { 550 } else { 60 });
    let mut fault = None;
    for _ in 0..PAGES {
        let url = match next { None => format!("{base}?symbol={}&startTime={}&limit=1000", s.name, from / 1_000_000), Some(n) => format!("{base}?symbol={}&fromId={n}&limit=1000", s.name) };
        let j = match h.json(&url, None).await { Ok(j) => j, Err(x) => { fault = Some(x); break; } };
        let r = j.as_array().map_or(&[][..], |r| r);
        let Some(l) = r.last() else { over = true; break };
        let old = v.len();
        v.extend(r.iter().filter(|t| (f(&t["T"]) as i64) * 1_000_000 < end).map(|t| Bar::tick(f(&t["T"]) as i64 * 1_000_000, (f(&t["p"]) / s.tick).round() as i64, (f(&t["q"]) / q).round().clamp(1.0, u32::MAX as f64) as u32, t["m"] == true)));
        if v.len() - old < r.len() || r.len() < 1000 { over = true; break; }
        next = Some(u(&l["a"]) + 1);
        sleep(rest).await;
    }
    if !over { left.0 = v.last().map_or(from, |b: &Bar| b.ts.div_euclid(MIN_MS * 1_000_000) * MIN_MS * 1_000_000); let at = left.0; v.retain(|b| b.ts < at); }
    if !v.is_empty() { let _ = out.send(MdEvent::History { sym: sym.into(), kind: Hist::Ticks, bars: v, last: false }); }
    fault.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_name_their_exchange() {
        assert!(is_free("BTCUSDT-BINANCE") && is_free("BTC-USD-COINBASE") && is_free("EUR/USD-KRAKEN"));
        assert!(!is_free("ESH7-CME") && !is_free("BTCUSDT"));
        assert_eq!(find("BTC-USD-COINBASE").unwrap().2, "BTC-USD");
    }
    #[test]
    fn a_symbol_tells_the_tick_size_of_the_program_and_that_of_the_exchange() {
        let f = Free::new();
        let (k, ..) = find("BTCUSDT-BINANCE").unwrap();
        *f.sh.lists[k].try_lock().unwrap() = Some(Arc::new(vec![Sym { name: "BTCUSDT".into(), desc: String::new(), tick: 0.1, step: 0.1, lot: 0.001, size: 1.0 }]));
        let of = || (f.info("BTCUSDT-BINANCE").unwrap().tick_size, f.tick("BTCUSDT-BINANCE").unwrap());
        assert_eq!(of(), (0.1, 0.1));
        f.hint("BTCUSDT-BINANCE", 10.0);
        assert_eq!(of(), (10.0, 0.1));
        f.hint("BTCUSDT-BINANCE", 0.0);
        assert_eq!(of(), (0.1, 0.1));
    }
    #[test]
    fn units_are_the_step_of_the_exchange_or_larger() {
        let s = |tick: f64, lot: f64| unit(&Sym { name: "X".into(), desc: String::new(), tick, step: tick, lot, size: 1.0 });
        assert_eq!((s(0.01, 0.00001), s(0.25, 1.0)), (0.00001, 1.0));
        assert!((s(1e-8, 1.0) - 100.0).abs() < 1e-9);
    }
    #[test]
    fn changes_wait_for_the_book_and_a_gap_asks_for_it_again() {
        let e = &EX[0];
        let (out, mut rx) = unbounded_channel();
        let mut live = HashMap::from([("X".to_string(), Live { book: Book::new("X-BINANCE", 1.0, 1.0), tick: 1.0, unit: 1.0, carry: [0.0; 2], order: Order::Wait(vec![]), heard: 0 })]);
        let ch = |a: u64, b: u64, px: f64| Msg::Change { sym: "X".into(), ts: 5, bids: vec![(px, 3.0)], asks: vec![], seq: Some((a, b, a - 1)) };
        assert_eq!(take(e, &mut live, ch(5, 6, 10.0), &out), None);
        assert!(rx.try_recv().is_err());
        live.get_mut("X").unwrap().order = Order::At(6);
        assert_eq!((take(e, &mut live, ch(4, 6, 9.0), &out), take(e, &mut live, ch(7, 8, 11.0), &out)), (None, None));
        assert!(matches!(rx.try_recv(), Ok(MdEvent::Depth(d)) if d.px == 11 && d.qty == 3));
        assert_eq!(take(e, &mut live, ch(12, 13, 12.0), &out), Some("X".into()));
        for _ in 0..3 { take(e, &mut live, Msg::Trade { sym: "X".into(), ts: 9, px: 10.0, qty: 0.4, buy: true }, &out); }
        let n: Vec<u32> = std::iter::from_fn(|| rx.try_recv().ok()).filter_map(|e| if let MdEvent::Trade(t) = e { Some(t.qty) } else { None }).collect();
        assert_eq!(n, [1]);
    }
}
