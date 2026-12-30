//! Usage data, the client of `POST /api/ingest` (docs/linux-engine.md). Sent by default for every install, with no toggle; disclosed once on first run and always visible in General Settings.
use crate::model::{write_safe, Settings, DRAW_TYPES};
use crate::{cmd, data, orders, App};
use af_core::Nanos;
use af_ui::sys;
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

const FILES: [&str; 2] = ["arcticfox-usage.json", "arcticfox-usage-account.json"];
const EVERY: Duration = Duration::from_secs(60);
const WAIT: Duration = Duration::from_secs(10);
const BATCH: usize = 200;
const MOST: usize = 1000;
const SEC: i64 = 1_000_000_000;

#[derive(Clone, PartialEq, Debug)]
struct Target { host: String, pin: String, token: String, install: String }
enum Msg { To(Option<Target>), Event(Value) }

#[derive(Default)]
pub struct Usage {
    tx: Option<Sender<Msg>>,
    thread: Option<std::thread::JoinHandle<()>>,
    to: Option<Target>,
    session: String,
    n: u64,
    seen: HashSet<(&'static str, String)>,
    beat: Nanos,
    last: Nanos,
    active: Nanos,
}

/// Where usage data goes; None when nothing may be sent.
fn target(s: &Settings) -> Option<Target> {
    let host = s.usage_server.trim();
    let host = host.strip_prefix("https://").unwrap_or(host).trim_end_matches('/');
    let pin: String = s.usage_pin.chars().filter(|c| *c != ':' && !c.is_whitespace()).map(|c| c.to_ascii_lowercase()).collect();
    let good = !host.is_empty() && host.bytes().all(|c| c.is_ascii_alphanumeric() || b".-:[]".contains(&c)) && pin.len() == 64 && pin.bytes().all(|c| c.is_ascii_hexdigit());
    let port = if host.rsplit_once(':').is_some_and(|p| p.1.parse::<u16>().is_ok()) { "" } else { ":443" };
    (s.usage && good).then(|| Target { host: format!("{host}{port}"), pin, token: String::new(), install: s.usage_id.clone() })
}
fn signed(s: &Settings, token: Option<String>) -> Option<Target> {
    token.filter(|_| s.usage).map(|token| Target { host: String::new(), pin: String::new(), token, install: s.usage_id.clone() })
}
pub fn random() -> String {
    let r = || std::hash::RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", r(), r())
}

impl Usage {
    fn put(&mut self, kind: &str, name: &str, seconds: f64) {
        let (Some(tx), Some(_)) = (&self.tx, &self.to) else { return };
        self.n += 1;
        let _ = tx.send(Msg::Event(json!({"id": format!("{}-{}", self.session, self.n), "t": data::now() / 1_000_000, "kind": kind, "name": name, "seconds": seconds})));
    }
    fn once(&mut self, kind: &'static str, name: &str) {
        if self.seen.insert((kind, name.into())) { self.put(kind, name, 0.0); }
    }
    /// For what has one value at a time: sent again when it comes back.
    fn now(&mut self, kind: &'static str, name: &str) {
        self.seen.retain(|s| s.0 != kind || s.1 == name);
        self.once(kind, name);
    }
    /// A command of the menus. Orders and commands with names of the user in them are left out.
    pub fn feature(&mut self, id: u32) {
        if self.to.is_some() && id > 0 && orders::name(id).is_none() && cmd::items().any(|i| i.id == id) { self.once("feature", &cmd::label(id)); }
    }
    fn follow(&mut self, to: Option<Target>, file: &Path, t: Nanos) {
        if to == self.to { return; }
        let begins = self.to.is_none();
        self.to = to.clone();
        if self.tx.is_none() {
            let ((tx, rx), file) = (channel(), file.to_path_buf());
            self.thread = Some(std::thread::spawn(move || run(rx, &file, &sys::region(), |t, b| post(t, b).is_ok())));
            self.tx = Some(tx);
        }
        if let Some(tx) = &self.tx { let _ = tx.send(Msg::To(to)); }
        if !begins { return; }
        (self.session, self.beat, self.last, self.active) = (random(), t, t, 0);
        self.seen.clear();
        self.put("start", "", 0.0);
    }
    fn count(&mut self, t: Nanos) {
        // A PC that slept does not count.
        if sys::in_use() { self.active += (t - self.last).clamp(0, 2 * SEC); }
        self.last = t;
        if (t - self.beat).abs() < 60 * SEC { return; }
        self.beat = t;
        let s = std::mem::take(&mut self.active);
        self.put("beat", "", s as f64 / SEC as f64);
        self.seen.retain(|s| s.0 != "feature");
    }
    pub fn end(&mut self) {
        self.put("end", "", self.active as f64 / SEC as f64);
        (self.to, self.tx) = (None, None);
    }
    /// After the windows are gone. What is not sent by then waits in the file.
    pub fn wait(&mut self) {
        let from = Instant::now();
        while self.thread.as_ref().is_some_and(|t| !t.is_finished()) && from.elapsed() < Duration::from_secs(3) { std::thread::sleep(Duration::from_millis(20)); }
    }
}

impl App {
    /// Once a second: what is in use now.
    pub fn watch_usage(&mut self, t: Nanos) {
        let mut to = [target(&self.set), signed(&self.set, crate::account::session().map(|s| s.token))];
        if self.set.usage_id.is_empty() && to.iter().any(Option::is_some) {
            self.set.usage_id = random();
            for t in to.iter_mut().flatten() { t.install = self.set.usage_id.clone(); }
            self.save_settings();
        }
        for ((u, to), file) in self.usage.iter_mut().zip(to).zip(FILES) {
            u.follow(to, &self.root.join(file), t);
            if u.to.is_none() { continue; }
            u.count(t);
            // Never conn_name: it has the address or the system of the login.
            let feed = self.data.conn.as_ref().map(|c| match c { data::Conn::Rithmic(_) => "Rithmic", data::Conn::Dtc(_) => "DTC", data::Conn::Sim => "Simulated", data::Conn::Free => "Free Exchanges" });
            if let Some(f) = feed { u.now("feed", f); }
            if self.set.usage_rating > 0 { u.now("rating", &self.set.usage_rating.to_string()); }
            for c in self.charts.values().filter(|c| c.ghost.is_none()) {
                u.once("chart", if c.set.flow { "Market Heatmap" } else { DRAW_TYPES.get(c.set.draw).copied().unwrap_or("Other") });
                for s in c.studies.iter().filter(|s| !s.set.hide) { u.once("indicator", if s.def.own { "Own Indicator" } else { &s.def.name }); }
                // Only what a feed has given: the field takes any text.
                for s in c.symbols() { if self.data.svc(&s).is_some() && self.data.hubs.get(&s).is_some_and(|h| h.last.is_some()) { u.once("symbol", &s); } }
            }
        }
    }
}

fn run(rx: Receiver<Msg>, file: &Path, country: &str, mut post: impl FnMut(&Target, &str) -> bool) {
    let (mut to, mut q, mut due, mut end) = (None::<Target>, VecDeque::<Value>::new(), Instant::now(), false);
    let save = |q: &VecDeque<Value>| { let _ = if q.is_empty() { std::fs::remove_file(file) } else { write_safe(file, &json!(q).to_string()) }; };
    loop {
        let mut m = rx.recv_timeout(if q.is_empty() { EVERY } else { due.saturating_duration_since(Instant::now()) });
        loop {
            match m {
                Ok(Msg::To(None)) => { (to, q) = (None, VecDeque::new()); save(&q); }
                Ok(Msg::To(t)) => {
                    if to.is_none() { q = std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(); }
                    (to, due) = (t, Instant::now());
                }
                Ok(Msg::Event(e)) => { q.push_back(e); if q.len() > MOST { q.pop_front(); } }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => { end = true; break; }
            }
            m = rx.recv_timeout(Duration::ZERO);
        }
        if let Some(t) = to.as_ref().filter(|_| !q.is_empty() && (end || Instant::now() >= due)) {
            // First, so that a program that ends while this takes long loses nothing.
            save(&q);
            let n = q.len().min(BATCH);
            let sent = post(t, &json!({"install": t.install, "version": env!("CARGO_PKG_VERSION"), "country": country, "events": q.iter().take(n).collect::<Vec<_>>()}).to_string());
            if sent { q.drain(..n); }
            due = Instant::now() + if sent && !q.is_empty() { Duration::ZERO } else { EVERY };
            save(&q);
            if end && !sent { return; }
        }
        if end && (q.is_empty() || to.is_none()) { return; }
    }
}

/// Ok when the server took the batch, or will never take it.
fn post(t: &Target, body: &str) -> Result<(), Box<dyn std::error::Error>> {
    if !t.token.is_empty() {
        return match crate::account::call("/v1/ingest", &t.token, Some(body), WAIT) { Ok(_) | Err(crate::account::No::Status(400 | 413)) => Ok(()), Err(e) => Err(format!("{e:?}").into()) };
    }
    let tcp = t.host.to_socket_addrs()?.find_map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(2)).ok()).ok_or("no connection")?;
    tcp.set_read_timeout(Some(WAIT))?;
    tcp.set_write_timeout(Some(WAIT))?;
    // The certificate signs itself. Its fingerprint is compared below, before anything is sent.
    let tls = native_tls::TlsConnector::builder().danger_accept_invalid_certs(true).danger_accept_invalid_hostnames(true).use_sni(false).build()?;
    let mut s = tls.connect("arcticfox", tcp)?;
    let der = s.peer_certificate()?.ok_or("no certificate")?.to_der()?;
    if af_chart::study_host::sha256(&der)? != t.pin { return Err("the certificate is not the pinned one".into()); }
    s.write_all(format!("POST /api/ingest HTTP/1.1\r\nHost: {}\r\nUser-Agent: Arcticfox\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", t.host, body.len()).as_bytes())?;
    let mut line = String::new();
    BufReader::new(s.take(4096)).read_line(&mut line)?;
    match line.split(' ').nth(1).and_then(|c| c.parse().ok()) { Some(200..=299 | 400 | 413) => Ok(()), _ => Err(line.into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set() -> Settings {
        Settings { usage: true, usage_server: " https://203.0.113.7:8787/ ".into(), usage_pin: "AB:".repeat(31) + "AB", usage_id: "install-0001".into(), ..Default::default() }
    }
    #[test]
    fn nothing_is_sent_without_a_server_and_its_fingerprint() {
        let t = target(&set()).unwrap();
        assert_eq!((t.host.as_str(), t.pin), ("203.0.113.7:8787", "ab".repeat(32)));
        assert_eq!(target(&Settings { usage_server: "[2001:db8::1]".into(), ..set() }).unwrap().host, "[2001:db8::1]:443");
        assert_eq!(target(&Settings::default()), None);
        for s in [Settings { usage: false, ..set() }, Settings { usage_server: " ".into(), ..set() }, Settings { usage_server: "http://203.0.113.7".into(), ..set() }, Settings { usage_server: "a\r\nX: b".into(), ..set() }, Settings { usage_pin: String::new(), ..set() }, Settings { usage_pin: "zz".repeat(32), ..set() }] { assert_eq!(target(&s), None, "{} {}", s.usage_server, s.usage_pin); }
        let s = Settings { usage_server: String::new(), usage_pin: String::new(), ..set() };
        assert_eq!(signed(&s, Some("t".into())).map(|t| (t.token, t.install)), Some(("t".into(), "install-0001".into())));
        assert_eq!((signed(&s, None), target(&s)), (None, None));
        assert_eq!((target(&Settings { usage: false, ..s.clone() }), signed(&Settings { usage: false, ..s }, Some("t".into()))), (None, None));
    }
    #[test]
    fn orders_and_unknown_commands_are_no_features() {
        let (tx, rx) = channel();
        let mut u = Usage { tx: Some(tx), to: target(&set()), session: "s".into(), ..Default::default() };
        for id in [32785, 32785, orders::MENU, orders::KEYS, 20_001, 0] { u.feature(id); }
        u.now("feed", "Simulated"); u.now("feed", "Simulated"); u.now("feed", "Rithmic"); u.now("feed", "Simulated");
        drop(u);
        let v: Vec<String> = rx.iter().map(|m| match m { Msg::Event(e) => format!("{} {}", e["id"].as_str().unwrap(), e["name"].as_str().unwrap()), _ => String::new() }).collect();
        assert_eq!(v, ["s-1 Connect to Data Feed", "s-2 Simulated", "s-3 Rithmic", "s-4 Simulated"]);
    }
    #[test]
    fn events_wait_in_the_file_and_go_once() {
        let file = std::env::temp_dir().join(format!("af_usage_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let go = |msgs: Vec<Msg>, up: bool| {
            let ((tx, rx), mut got) = (channel(), vec![]);
            for m in msgs { tx.send(m).unwrap(); }
            drop(tx);
            run(rx, &file, "ID", |_, b| { if !up { return false; } let b: Value = serde_json::from_str(b).unwrap(); assert_eq!((&b["install"], &b["country"]), (&json!("install-0001"), &json!("ID"))); got.extend(b["events"].as_array().unwrap().iter().map(|e| e["id"].as_i64().unwrap())); true });
            got
        };
        let to = || Msg::To(target(&set()));
        let events = |r: std::ops::Range<i64>| r.map(|n| Msg::Event(json!({"id": n})));
        assert!(go(std::iter::once(to()).chain(events(0..1100)).collect(), false).is_empty() && file.exists());
        assert_eq!(go(std::iter::once(to()).chain(events(1100..1101)).collect(), true), (101..1101).collect::<Vec<_>>(), "the oldest go first when it is full");
        assert!(!file.exists());
        go(vec![to(), Msg::Event(json!({"id": 1}))], false);
        assert!(go(vec![to(), Msg::To(None)], true).is_empty() && !file.exists(), "switching off forgets what waits");
    }
}
