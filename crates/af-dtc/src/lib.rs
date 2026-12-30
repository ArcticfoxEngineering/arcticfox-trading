pub mod scid;

use af_core::feed::{FeedError, MarketDataFeed};
use af_core::types::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

const VERSION: i32 = 8;
const T_LOGON_REQ: i64 = 1;
const T_LOGON_RESP: i64 = 2;
const T_HEARTBEAT: i64 = 3;
const T_MD_REQ: i64 = 101;
const T_DEPTH_REQ: i64 = 102;
const T_DEPTH_UPDATE: i64 = 106;
const T_TRADE: i64 = 107;
const T_BID_ASK: i64 = 108;
const T_TRADE_COMPACT: i64 = 112;
const T_BID_ASK_COMPACT: i64 = 117;
const T_DEPTH_SNAP: i64 = 122;
const T_DEPTH_UPDATE_MS: i64 = 140;
const T_DEPTH_UPDATE_NO_TIME: i64 = 141;
const T_SECDEF_REQ: i64 = 506;
const T_SECDEF_RESP: i64 = 507;
const T_SYMBOL_SEARCH: i64 = 508;
const T_SECDEF_REJECT: i64 = 509;
const EXACT_ID: i64 = 1_000_001;
const T_HIST_REQ: i64 = 800;
const T_HIST_HEADER: i64 = 801;
const T_HIST_REJECT: i64 = 802;
const T_HIST_RECORD: i64 = 803;

pub use af_core::types::Found;

enum Cmd {
    Subscribe { sym: String, depth: bool },
    Unsubscribe(String),
    History { sym: String, kind: Hist, from: Nanos },
    Search(String),
    Stop,
}

#[derive(Default)]
struct Shared {
    found: Mutex<Vec<Found>>,
    search_done: AtomicBool,
    md: Mutex<Option<UnboundedSender<MdEvent>>>,
    down: Mutex<Option<String>>,
}

#[derive(Clone)]
pub struct DtcClient {
    tx: Sender<Cmd>,
    sh: Arc<Shared>,
    pub server: String,
}

fn send(s: &mut TcpStream, v: Value) -> std::io::Result<()> {
    let mut b = v.to_string().into_bytes();
    b.push(0);
    s.write_all(&b)
}

fn read_msg(s: &mut TcpStream, buf: &mut Vec<u8>) -> std::io::Result<Option<Value>> {
    loop {
        if let Some(p) = buf.iter().position(|&b| b == 0) {
            let line: Vec<u8> = buf.drain(..=p).collect();
            let v = serde_json::from_slice(&line[..line.len() - 1]).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            return Ok(Some(v));
        }
        let mut chunk = [0u8; 16384];
        match s.read(&mut chunk) {
            Ok(0) => return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "server closed the connection")),
            Ok(_) if buf.len() > 64 << 20 => return Err(std::io::Error::other("a message of the server has no end")),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Ok(None),
            Err(e) => return Err(e),
        }
    }
}

impl DtcClient {
    pub fn connect(addr: &str, user: &str, pass: &str, timeout: Duration) -> Result<DtcClient, String> {
        let sa = addr.to_socket_addrs().map_err(|e| format!("address {addr}: {e}"))?.next().ok_or("no address")?;
        let mut s = TcpStream::connect_timeout(&sa, timeout).map_err(|e| format!("connect {addr}: {e}"))?;
        s.set_nodelay(true).ok();
        s.set_read_timeout(Some(timeout)).ok();
        let mut er = Vec::with_capacity(16);
        er.extend_from_slice(&16u16.to_le_bytes());
        er.extend_from_slice(&6u16.to_le_bytes());
        er.extend_from_slice(&VERSION.to_le_bytes());
        er.extend_from_slice(&2i32.to_le_bytes());
        er.extend_from_slice(b"DTC\0");
        s.write_all(&er).map_err(|e| e.to_string())?;
        let mut resp = [0u8; 16];
        s.read_exact(&mut resp).map_err(|e| format!("no encoding response: {e}"))?;
        if u16::from_le_bytes([resp[2], resp[3]]) != 7 || i32::from_le_bytes([resp[8], resp[9], resp[10], resp[11]]) != 2 {
            return Err("server did not accept JSON encoding".into());
        }
        send(&mut s, json!({"Type": T_LOGON_REQ, "ProtocolVersion": VERSION, "Username": user, "Password": pass,
            "HeartbeatIntervalInSeconds": 10, "ClientName": "Arcticfox Trading"})).map_err(|e| e.to_string())?;
        let mut buf = vec![];
        let server;
        loop {
            match read_msg(&mut s, &mut buf).map_err(|e| format!("logon: {e}"))? {
                Some(m) if m["Type"] == T_LOGON_RESP => {
                    if m["Result"] != 1 {
                        return Err(format!("logon refused: {}", m["ResultText"].as_str().unwrap_or("")));
                    }
                    server = m["ServerName"].as_str().unwrap_or("DTC server").to_string();
                    break;
                }
                Some(_) => {}
                None => return Err("logon timed out".into()),
            }
        }
        s.set_read_timeout(Some(Duration::from_millis(20))).ok();
        let (tx, rx) = channel();
        let sh = Arc::new(Shared::default());
        let sh2 = sh.clone();
        std::thread::spawn(move || {
            if let Err(e) = run(s, buf, rx, &sh2) {
                *sh2.down.lock().unwrap() = Some(e);
            }
        });
        Ok(DtcClient { tx, sh, server })
    }
    pub fn search(&self, text: &str) {
        self.sh.found.lock().unwrap().clear();
        self.sh.search_done.store(false, Ordering::Release);
        let _ = self.tx.send(Cmd::Search(text.to_string()));
    }
    pub fn found(&self) -> (Vec<Found>, bool) {
        (self.sh.found.lock().unwrap().clone(), self.sh.search_done.load(Ordering::Acquire))
    }
    pub fn down(&self) -> Option<String> {
        self.sh.down.lock().unwrap().clone()
    }
    pub fn feed(&self) -> DtcFeed {
        let (tx, rx) = unbounded_channel();
        *self.sh.md.lock().unwrap() = Some(tx);
        DtcFeed { c: self.clone(), rx: Some(rx) }
    }
    pub fn close(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
}

pub struct DtcFeed {
    c: DtcClient,
    rx: Option<UnboundedReceiver<MdEvent>>,
}
impl MarketDataFeed for DtcFeed {
    fn subscribe(&mut self, sym: &SymbolId, depth: bool) -> Result<(), FeedError> {
        self.c.tx.send(Cmd::Subscribe { sym: sym.clone(), depth }).map_err(|_| FeedError::NotConnected)
    }
    fn unsubscribe(&mut self, sym: &SymbolId) -> Result<(), FeedError> {
        self.c.tx.send(Cmd::Unsubscribe(sym.clone())).map_err(|_| FeedError::NotConnected)
    }
    fn request_history(&mut self, sym: &SymbolId, kind: Hist, from: Nanos, _to: Nanos) -> Result<(), FeedError> {
        self.c.tx.send(Cmd::History { sym: sym.clone(), kind, from }).map_err(|_| FeedError::NotConnected)
    }
    fn events(&mut self) -> Option<UnboundedReceiver<MdEvent>> {
        self.rx.take()
    }
}

struct Sym {
    name: String,
    tick: Option<f64>,
    depth: bool,
    want_hist: Vec<(Hist, Nanos)>,
    asked_md: bool,
    again: (Option<Instant>, u8),
    sides: Sides,
    bid: Ticks,
    ask: Ticks,
}

fn px(p: f64, tick: f64) -> Ticks {
    (p / tick).round() as Ticks
}
fn secs_to_ns(s: f64) -> Nanos {
    (s * 1e9) as Nanos
}

#[allow(clippy::too_many_arguments)]
fn ask_hist(s: &mut TcpStream, sh: &Shared, hist: &mut HashMap<i32, (u32, Hist, Vec<Bar>)>, next_id: &mut u32, id: u32, x: &Sym, kind: Hist, from: Nanos) -> std::io::Result<()> {
    let tick = x.tick.unwrap_or(1.0);
    if let (Some(path), Some(tx)) = (scid::find(&x.name), sh.md.lock().unwrap().clone()) {
        let sym = x.name.clone();
        std::thread::spawn(move || {
            let _ = tx.send(match scid::load(&path, tick, kind, from) { Ok(bars) => MdEvent::History { sym, kind, bars, last: true }, Err(_) => MdEvent::Cut { sym, kind, from, to: Nanos::MAX } });
        });
        return Ok(());
    }
    let rid = *next_id;
    *next_id += 1;
    hist.insert(rid as i32, (id, kind, vec![]));
    let secs = match kind { Hist::Ticks => 0, Hist::M1 => 60, Hist::D1 => 86_400 };
    send(s, json!({"Type": T_HIST_REQ, "RequestID": rid, "Symbol": x.name, "RecordInterval": secs,
        "StartDateTime": from / 1_000_000_000, "EndDateTime": 0, "MaxDaysToReturn": 0, "UseZLibCompression": 0}))
}

fn run(mut s: TcpStream, mut buf: Vec<u8>, rx: Receiver<Cmd>, sh: &Shared) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    let mut syms: HashMap<u32, Sym> = HashMap::new();
    let mut hist: HashMap<i32, (u32, Hist, Vec<Bar>)> = HashMap::new();
    let mut next_id = 1u32;
    let mut last_hb = Instant::now();
    let emit = |ev: MdEvent| {
        if let Some(t) = sh.md.lock().unwrap().as_ref() {
            let _ = t.send(ev);
        }
    };
    loop {
        while let Ok(c) = rx.try_recv() {
            match c {
                Cmd::Stop => return Ok(()),
                Cmd::Subscribe { sym, depth } if syms.values().any(|x| x.name == sym) => {
                    let (id, x) = syms.iter_mut().find(|(_, x)| x.name == sym).unwrap();
                    x.depth |= depth;
                    if depth && x.asked_md { for on in [2, 1] { send(&mut s, json!({"Type": T_DEPTH_REQ, "RequestAction": on, "SymbolID": id, "Symbol": x.name, "NumLevels": 100})).map_err(io)?; } }
                }
                Cmd::Subscribe { sym, depth } => {
                    let id = next_id;
                    next_id += 1;
                    syms.insert(id, Sym { name: sym.clone(), tick: None, depth, want_hist: vec![], asked_md: false, again: (None, 0), sides: Sides::default(), bid: 0, ask: 0 });
                    send(&mut s, json!({"Type": T_SECDEF_REQ, "RequestID": id, "Symbol": sym})).map_err(io)?;
                }
                Cmd::Unsubscribe(sym) => {
                    for (id, x) in syms.iter().filter(|(_, x)| x.name == sym && x.asked_md) {
                        send(&mut s, json!({"Type": T_MD_REQ, "RequestAction": 2, "SymbolID": id, "Symbol": x.name})).map_err(io)?;
                        if x.depth { send(&mut s, json!({"Type": T_DEPTH_REQ, "RequestAction": 2, "SymbolID": id, "Symbol": x.name})).map_err(io)?; }
                    }
                    syms.retain(|_, x| x.name != sym);
                }
                Cmd::History { sym, kind, from } => match syms.iter_mut().find(|(_, x)| x.name == sym) {
                    Some((id, x)) if x.tick.is_some() => ask_hist(&mut s, sh, &mut hist, &mut next_id, *id, x, kind, from).map_err(io)?,
                    Some((_, x)) => x.want_hist.push((kind, from)),
                    None => emit(MdEvent::Cut { sym, kind, from, to: Nanos::MAX }),
                },
                Cmd::Search(t) => {
                    send(&mut s, json!({"Type": T_SYMBOL_SEARCH, "RequestID": 1_000_000, "SearchText": t, "Exchange": "", "SecurityType": 0, "SearchType": 0})).map_err(io)?;
                    send(&mut s, json!({"Type": T_SECDEF_REQ, "RequestID": EXACT_ID, "Symbol": t.trim().to_uppercase()})).map_err(io)?;
                }
            }
        }
        if last_hb.elapsed() > Duration::from_secs(8) {
            send(&mut s, json!({"Type": T_HEARTBEAT})).map_err(io)?;
            last_hb = Instant::now();
        }
        for (id, x) in syms.iter_mut().filter(|(_, x)| x.again.0.is_some_and(|t| t <= Instant::now())) {
            x.again.0 = None;
            send(&mut s, json!({"Type": T_DEPTH_REQ, "RequestAction": 3, "SymbolID": id, "Symbol": x.name, "NumLevels": 100})).map_err(io)?;
        }
        let Some(m) = read_msg(&mut s, &mut buf).map_err(io)? else { continue };
        let ty = m["Type"].as_i64().unwrap_or(0);
        let sid = m["SymbolID"].as_u64().unwrap_or(0) as u32;
        let tick_of = |syms: &HashMap<u32, Sym>| syms.get(&sid).and_then(|x| x.tick);
        match ty {
            T_SECDEF_RESP => {
                let rid = m["RequestID"].as_i64().unwrap_or(0);
                let tick = m["MinPriceIncrement"].as_f64().unwrap_or(0.0);
                if rid == 1_000_000 || rid == EXACT_ID {
                    sh.found.lock().unwrap().push(Found {
                        symbol: m["Symbol"].as_str().unwrap_or("").into(),
                        exchange: m["Exchange"].as_str().unwrap_or("").into(),
                        description: m["Description"].as_str().unwrap_or("").into(),
                        tick_size: tick,
                        point_value: m["CurrencyValuePerIncrement"].as_f64().unwrap_or(0.0) / if tick > 0.0 { tick } else { 1.0 },
                        unit: 1.0,
                    });
                    if rid == EXACT_ID || m["IsFinalMessage"].as_u64() == Some(1) {
                        sh.search_done.store(true, Ordering::Release);
                    }
                } else if let Some(x) = syms.get_mut(&(rid as u32)) {
                    if tick > 0.0 && !x.asked_md {
                        x.tick = Some(tick);
                        emit(MdEvent::Tick { sym: x.name.clone(), tick });
                        x.asked_md = true;
                        let id = rid as u32;
                        send(&mut s, json!({"Type": T_MD_REQ, "RequestAction": 1, "SymbolID": id, "Symbol": x.name})).map_err(io)?;
                        if x.depth {
                            send(&mut s, json!({"Type": T_DEPTH_REQ, "RequestAction": 1, "SymbolID": id, "Symbol": x.name, "NumLevels": 100})).map_err(io)?;
                        }
                        for (kind, from) in std::mem::take(&mut x.want_hist) {
                            ask_hist(&mut s, sh, &mut hist, &mut next_id, id, x, kind, from).map_err(io)?;
                        }
                    }
                }
            }
            T_SECDEF_REJECT if m["RequestID"].as_i64() == Some(EXACT_ID) => sh.search_done.store(true, Ordering::Release),
            T_SECDEF_REJECT => if let Some(x) = syms.get_mut(&(m["RequestID"].as_i64().unwrap_or(0) as u32)) {
                for (kind, from) in std::mem::take(&mut x.want_hist) { emit(MdEvent::Cut { sym: x.name.clone(), kind, from, to: Nanos::MAX }); }
            },
            T_HIST_REJECT => if let Some((id, kind, _)) = hist.remove(&(m["RequestID"].as_i64().unwrap_or(0) as i32)) {
                if let Some(x) = syms.get(&id) { emit(MdEvent::Cut { sym: x.name.clone(), kind, from: 0, to: Nanos::MAX }); }
            },
            T_TRADE | T_TRADE_COMPACT => {
                if let (Some(t), Some(x)) = (tick_of(&syms), syms.get_mut(&sid)) {
                    let sell = x.sides.sold(px(m["Price"].as_f64().unwrap_or(0.0), t), match m["AtBidOrAsk"].as_i64() { Some(1) => Some(true), Some(2) => Some(false), _ => None }, x.bid, x.ask);
                    emit(MdEvent::Trade(Trade {
                        sym: x.name.clone(),
                        ts: secs_to_ns(m["DateTime"].as_f64().unwrap_or(0.0)),
                        px: px(m["Price"].as_f64().unwrap_or(0.0), t),
                        qty: m["Volume"].as_f64().unwrap_or(0.0) as u32,
                        aggressor: if sell { Side::Sell } else { Side::Buy },
                    }));
                }
            }
            T_BID_ASK | T_BID_ASK_COMPACT => {
                if let (Some(t), Some(x)) = (tick_of(&syms), syms.get_mut(&sid)) {
                    let [b, a] = ["BidPrice", "AskPrice"].map(|k| m[k].as_f64().filter(|p| *p != 0.0 && p.abs() < 1e12).map(|p| px(p, t)));
                    let (Some(b), Some(a)) = (b, a) else { continue };
                    (x.bid, x.ask) = (b, a);
                    emit(MdEvent::Bbo(Bbo {
                        sym: x.name.clone(),
                        ts: secs_to_ns(m["DateTime"].as_f64().unwrap_or(0.0)),
                        bid: b,
                        bid_qty: m["BidQuantity"].as_f64().unwrap_or(0.0) as u32,
                        ask: a,
                        ask_qty: m["AskQuantity"].as_f64().unwrap_or(0.0) as u32,
                    }));
                }
            }
            T_DEPTH_SNAP if m["Side"] == 0 => if let Some(x) = syms.get_mut(&sid) {
                if m["IsFirstMessageInBatch"] != 1 { emit(MdEvent::DepthSnapshotEnd(x.name.clone())); }
                if x.again.1 < 5 { x.again = (Some(Instant::now() + Duration::from_secs(2 << x.again.1)), x.again.1 + 1); }
            },
            T_DEPTH_UPDATE | T_DEPTH_SNAP | T_DEPTH_UPDATE_MS | T_DEPTH_UPDATE_NO_TIME => {
                if let (Some(t), Some(x)) = (tick_of(&syms), syms.get(&sid)) {
                    let delete = ty != T_DEPTH_SNAP && m["UpdateType"] == 2;
                    let at = m["DateTime"].as_f64().unwrap_or(0.0) / if ty == T_DEPTH_UPDATE_MS { 1e3 } else { 1.0 };
                    emit(MdEvent::Depth(DepthUpdate {
                        sym: x.name.clone(),
                        ts: if at > 0.0 { secs_to_ns(at) } else { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as Nanos) },
                        side: if m["Side"] == 1 { Side::Buy } else { Side::Sell },
                        px: px(m["Price"].as_f64().unwrap_or(0.0), t),
                        qty: if delete { 0 } else { m["Quantity"].as_f64().unwrap_or(0.0) as u32 },
                    }));
                    if ty == T_DEPTH_SNAP && m["IsLastMessageInBatch"] == 1 {
                        emit(MdEvent::DepthSnapshotEnd(x.name.clone()));
                    }
                }
            }
            T_HIST_HEADER => {
                if m["NoRecordsToReturn"] == 1 {
                    if let Some((id, kind, _)) = hist.remove(&(m["RequestID"].as_i64().unwrap_or(0) as i32)) {
                        if let Some(x) = syms.get(&id) { emit(MdEvent::History { sym: x.name.clone(), kind, bars: vec![], last: true }); }
                    }
                }
            }
            T_HIST_RECORD => {
                let rid = m["RequestID"].as_i64().unwrap_or(0) as i32;
                if let Some((id, _, v)) = hist.get_mut(&rid) {
                    if let Some(t) = syms.get(id).and_then(|x| x.tick) {
                        v.push(Bar {
                            ts: m["StartDateTime"].as_i64().unwrap_or(0) * 1_000_000_000,
                            o: px(m["OpenPrice"].as_f64().unwrap_or(0.0), t),
                            h: px(m["HighPrice"].as_f64().unwrap_or(0.0), t),
                            l: px(m["LowPrice"].as_f64().unwrap_or(0.0), t),
                            c: px(m["LastPrice"].as_f64().unwrap_or(0.0), t),
                            vol: m["Volume"].as_f64().unwrap_or(0.0) as u64,
                            bid_vol: m["BidVolume"].as_f64().unwrap_or(0.0) as u64,
                            ask_vol: m["AskVolume"].as_f64().unwrap_or(0.0) as u64,
                            trades: m["NumTrades"].as_u64().unwrap_or(0) as u32, near: [0; 2],
                        });
                    }
                    if m["IsFinalRecord"] == 1 {
                        let (id, kind, bars) = hist.remove(&rid).unwrap();
                        if let Some(x) = syms.get(&id) { emit(MdEvent::History { sym: x.name.clone(), kind, bars, last: true }); }
                    }
                }
            }
            _ => {}
        }
    }
}
