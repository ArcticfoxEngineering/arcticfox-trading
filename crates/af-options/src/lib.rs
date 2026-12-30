pub mod futures;

use af_chart::options::{field, fill_iv, fill_live, greeks, implied, years, Field, Held};
use af_core::store::{self, civil, days_from_civil, DAY};
use af_core::{zlog, Nanos, Opt, OptTrade};
use af_free::http::{host, Http};
use af_free::now;
use futures::contracts;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

const SEC: Nanos = 1_000_000_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Src {
    Cme(Vec<String>, bool),
    Web(String),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Map {
    Shift(f64),
    Scale(f64),
    Inverse(f64),
}
impl Default for Map {
    fn default() -> Self {
        Map::Shift(0.0)
    }
}
impl Map {
    pub fn new(chart: f64, spot: f64, inverse: bool) -> Map {
        if inverse { return Map::Inverse(chart * spot); }
        if (0.93..1.07).contains(&(chart / spot)) { Map::Shift(chart - spot) } else { Map::Scale(chart / spot) }
    }
    pub fn to(&self, k: f64) -> f64 {
        match self { Map::Shift(d) => k + d, Map::Scale(r) => k * r, Map::Inverse(c) => c / k }
    }
    pub fn back(&self, p: f64) -> f64 {
        match self { Map::Shift(d) => p - d, Map::Scale(r) => p / r, Map::Inverse(c) => c / p }
    }
}

#[derive(Default)]
pub struct Chain {
    pub opts: Vec<Opt>,
    pub spot: Option<f64>,
    pub usual: f64,
    pub at: Nanos,
    pub from: String,
    pub seen: (usize, usize, usize),
}
pub enum Answer {
    Options(String, Result<Chain, String>),
    Trades(String, Vec<OptTrade>),
}
pub struct MapJob {
    pub of: (u32, u32),
    pub v: Vec<Held>,
    pub t: (Nanos, Nanos),
    pub p: (f64, f64),
    pub size: (usize, usize),
    pub spot: f64,
}
pub const TRADES: usize = 200_000;

pub struct Chains {
    pub map: HashMap<String, Chain>,
    pub asked: HashMap<String, Nanos>,
    pub futures: BTreeSet<String>,
    pub trades: HashMap<String, Vec<Order>>,
    pub dir: PathBuf,
    pub lent: HashSet<String>,
    pub jobs: Sender<String>,
    pub done: Receiver<Answer>,
    pub maps: Sender<MapJob>,
    pub drawn: Receiver<((u32, u32), Field)>,
}
impl Chains {
    pub fn new(dir: PathBuf) -> Chains {
        let (jobs, todo) = channel::<String>();
        let (tx, done) = channel::<Answer>();
        let own = dir.clone();
        std::thread::Builder::new()
            .name("options".into())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
                let mut w = Web::default();
                while let Ok(k) = todo.recv() {
                    if let Some((c, hours)) = k.strip_prefix("TRADES:").and_then(|x| x.split_once('|')) {
                        let v = rt.block_on(trades(&mut w, c, hours.parse().unwrap_or(24.0)));
                        if tx.send(Answer::Trades(format!("COIN:{c}"), v)).is_err() { return; }
                        continue;
                    }
                    let r = rt.block_on(async { match k.split_once(':') { Some(("COIN", c)) => coin(&mut w, c).await, Some((_, x)) => occ(&mut w, x, &dir).await, None => Err("unknown source".into()) } });
                    if tx.send(Answer::Options(k, r)).is_err() { return; }
                }
            })
            .expect("start the options thread");
        let (maps, work) = channel::<MapJob>();
        let (out, drawn) = channel();
        std::thread::Builder::new()
            .name("gamma".into())
            .spawn(move || while let Ok(mut j) = work.recv() {
                while let Ok(n) = work.try_recv() { if n.of == j.of { j = n; } else if out.send((n.of, field(&n.v, n.t, n.p, n.size.0, n.size.1, n.spot))).is_err() { return; } }
                if out.send((j.of, field(&j.v, j.t, j.p, j.size.0, j.size.1, j.spot))).is_err() { return; }
            })
            .expect("start the gamma thread");
        Chains { map: HashMap::new(), asked: HashMap::new(), futures: BTreeSet::new(), trades: HashMap::new(), lent: HashSet::new(), dir: own, jobs, done, maps, drawn }
    }
}
impl Chains {
    fn file(&self, name: &str, day: i64) -> PathBuf { self.dated("trades", name, day) }
    fn dated(&self, kind: &str, name: &str, day: i64) -> PathBuf {
        let (y, m, d) = civil(day);
        self.dir.join(format!("{kind}-{name}-{y}-{m:02}-{d:02}.txt.zst"))
    }
    fn other(&self, p: &std::path::Path) -> PathBuf {
        store::lent(self.dir.parent().unwrap_or(&self.dir)).join("Options").join(p.file_name().unwrap_or_default())
    }
    /// Where the options come from. Without Rithmic a chain that afd recorded goes before the other sources.
    pub fn source(&mut self, from: usize, typed: &str, sym: &str, live: bool, t: Nanos) -> Result<Src, String> {
        let today = t.div_euclid(DAY);
        if !live && from <= 1 {
            if let Ok(Src::Cme(v, inverse)) = resolve(from, typed, sym, true, today) {
                if v.iter().any(|f| self.kept(f, t) > 0.0) { return Ok(Src::Cme(v, inverse)); }
            }
        }
        resolve(from, typed, sym, live, today)
    }
    /// The open interest on a future, of Rithmic or of the recorded chain.
    pub fn of(&mut self, r: Option<&af_rithmic::RithmicClient>, f: &str, spot: f64, days: i64, t: Nanos) -> f64 {
        match r { Some(r) => self.cme(r, f, spot, days, t), None => self.kept(f, t) }
    }
    /// Reads the newest chain of the last four days again when its file has changed.
    fn kept(&mut self, f: &str, t: Nanos) -> f64 {
        let today = t.div_euclid(DAY);
        let changed = |p: &PathBuf| Some(std::fs::metadata(p).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as Nanos);
        let file = (0..4).map(|d| self.dated("chain", f, today - d)).find_map(|p| { let q = self.other(&p); changed(&p).map(|t| (t, p, "")).or_else(|| Some((changed(&q)?, q, store::LENT))) });
        let key = format!("FILE:{f}");
        let at = file.as_ref().map_or(0, |x| x.0);
        if self.asked.insert(key, at) != Some(at) {
            self.trades.remove(f);
            self.follow(f, vec![], None);
            match file.and_then(|x| Some((zlog::read(&x.1).ok()?, x.2))).map(|(s, by)| (chain_file(f, &s), by)) {
                Some((mut c, by)) => { if !by.is_empty() { c.from += &format!(", {by}"); } self.map.insert(f.into(), c); }
                None => { self.map.remove(f); }
            }
        }
        self.map.get(f).map_or(0.0, |e| e.opts.iter().map(|o| o.oi).sum())
    }
    pub fn cme(&mut self, r: &af_rithmic::RithmicClient, f: &str, spot: f64, days: i64, t: Nanos) -> f64 {
        let key = format!("{f} {}", t.div_euclid(DAY));
        if self.asked.get(&key).is_none_or(|a| *a < days) { r.ask_options(f, days); self.asked.insert(key, days); }
        let new = r.option_trades(f);
        self.follow(f, new, Some(spot));
        let quotes = format!("QUOTES:{f}");
        if self.asked.get(&quotes).is_none_or(|a| t - a > 30 * SEC) { r.quote_options(f, spot); self.asked.insert(quotes, t); }
        let (mut o, settled, _) = r.options(f);
        let oi: f64 = o.iter().map(|o| o.oi).sum();
        let seen = (o.len(), o.iter().filter(|o| o.oi > 0.0).count(), o.iter().filter(|o| o.price > 0.0).count());
        let e = self.map.entry(f.to_string()).or_default();
        if e.seen != seen || t - e.at >= 5 * SEC {
            if e.seen == seen {
                o.sort_by(|a, b| a.expiry.cmp(&b.expiry).then(a.strike.total_cmp(&b.strike)).then(b.call.cmp(&a.call)));
                for (n, x) in o.iter_mut().zip(&e.opts) { n.iv = x.iv; }
            } else { fill_iv(&mut o, if settled > 0 { settled } else { t }); }
            let quoted = r.options_quoted(f);
            let days = if quoted > settled { fill_live(&mut o, quoted) } else { 0 };
            (e.opts, e.seen, e.at, e.usual) = (o, seen, t, 0.2);
            let day = |x: Nanos| { let (_, m, d) = civil(x.div_euclid(DAY)); format!("{m:02}-{d:02}") };
            let prices = if days == 0 { format!("volatility of the settlement {}", day(settled)) } else if t - quoted < 300 * SEC { format!("volatility live for {days} days") } else { format!("volatility of the last quotes {}", day(quoted)) };
            e.from = format!("Options on {f}, open interest daily of {}, {prices}{}", day(settled), if self.lent.contains(f) { format!(", earlier trades {}", store::LENT) } else { String::new() });
        }
        oi
    }
    fn follow(&mut self, name: &str, new: Vec<OptTrade>, spot: Option<f64>) {
        let today = now().div_euclid(DAY);
        if !self.trades.contains_key(name) {
            let _ = zlog::mend(&self.file(name, today));
            self.lent.remove(name);
            let mut texts = vec![];
            for d in today - 3..=today {
                let p = self.file(name, d);
                let own: Vec<String> = [std::fs::read_to_string(p.with_extension("")).ok(), zlog::read(&p).ok()].into_iter().flatten().filter(|t| !t.is_empty()).collect();
                if !own.is_empty() { texts.extend(own); } else if let Ok(t) = zlog::read(&self.other(&p)) { texts.push(t); self.lent.insert(name.into()); }
            }
            let v = texts.iter().flat_map(|t| t.lines().filter_map(trade_line));
            let mut l = vec![];
            join(&mut l, v);
            self.trades.insert(name.into(), l);
        }
        let Some(spot) = spot.filter(|_| !new.is_empty()) else { return };
        let mut t = String::new();
        let list = self.trades.get_mut(name).unwrap();
        for mut q in new {
            q.spot = spot;
            q.iv = implied(q.price, spot, q.strike, years(q.ts, q.expiry), q.call).unwrap_or(0.0);
            t += &format!("{} {} {} {} {} {} {} {} {:.4} {}\n", q.ts, q.strike, q.expiry, if q.call { "C" } else { "P" }, q.price, q.qty, q.size, if q.buy { "B" } else { "S" }, q.iv, q.spot);
            join(list, [q]);
        }
        if list.len() > TRADES { let n = list.len() - TRADES * 9 / 10; list.drain(..n); }
        let _ = zlog::append(&self.file(name, today), &t);
    }
}
/// The chain at the end of a `chain-*` file of afd (`Rec::chain` in af-engine): the last line of every contract.
fn chain_file(name: &str, s: &str) -> Chain {
    let (mut m, mut at) = (HashMap::new(), 0);
    for l in s.lines() {
        let w: Vec<&str> = l.split(' ').collect();
        let n = |k: usize| w.get(k)?.parse::<f64>().ok();
        let line = || Some((w[0].parse::<Nanos>().ok()?, Opt { strike: n(1)?, expiry: w.get(2)?.parse().ok()?, call: *w.get(3)? == "C", oi: n(4)?, price: n(5)?, vol: n(6)?, quote: n(7)?, size: n(8)?, iv: 0.0 }));
        let Some((ts, o)) = line() else { continue };
        at = at.max(ts);
        m.insert((o.expiry, o.strike.to_bits(), o.call), o);
    }
    let mut opts: Vec<Opt> = m.into_values().collect();
    fill_iv(&mut opts, at);
    fill_live(&mut opts, at);
    let (_, mo, d) = civil(at.div_euclid(DAY));
    Chain { opts, usual: 0.2, at, from: format!("Options on {name}, recorded {mo:02}-{d:02}"), ..Default::default() }
}
fn trade_line(l: &str) -> Option<OptTrade> {
    let w: Vec<&str> = l.split(' ').collect();
    let n = |k: usize| w.get(k)?.parse::<f64>().ok();
    Some(OptTrade { ts: w.first()?.parse().ok()?, strike: n(1)?, expiry: w.get(2)?.parse().ok()?, call: *w.get(3)? == "C", price: n(4)?, qty: n(5)?, size: n(6)?, buy: *w.get(7)? == "B", iv: n(8)?, spot: n(9)? })
}
#[derive(Default)]
struct Web {
    http: HashMap<String, Http>,
    last: HashMap<String, i64>,
}
impl Web {
    async fn json(&mut self, url: &str) -> Result<Value, String> {
        self.http.entry(host(url).into()).or_default().json(url, None).await
    }
    async fn text(&mut self, url: &str) -> Result<String, String> {
        self.http.entry(host(url).into()).or_default().get(url, None).await.map(|b| String::from_utf8_lossy(&b).into_owned())
    }
}
fn num(v: &Value) -> f64 {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0.0)
}


fn deribit_name(n: &str) -> Option<(&str, Nanos, f64, bool)> {
    let p: Vec<&str> = n.split('-').collect();
    let [u, d, k, t] = p[..] else { return None };
    let m = d.find(|c: char| c.is_ascii_alphabetic())?;
    let mon = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"].iter().position(|x| Some(*x) == d.get(m..m + 3))?;
    let day = days_from_civil(2000 + d.get(m + 3..)?.parse::<i64>().ok()?, mon as u32 + 1, d[..m].parse().ok()?);
    Some((u, day * DAY + 8 * 3600 * SEC, k.replace('d', ".").parse().ok()?, t == "C"))
}
fn compact_name(n: &str) -> Option<(Nanos, f64, bool)> {
    let p: Vec<&str> = n.rsplitn(4, '-').collect();
    let [t, k, d, _] = p[..] else { return None };
    let x = |r: std::ops::Range<usize>| d.get(r)?.parse::<i64>().ok();
    if d.len() != 6 { return None; }
    Some((days_from_civil(2000 + x(0..2)?, x(2..4)? as u32, x(4..6)? as u32) * DAY + 8 * 3600 * SEC, k.parse().ok()?, t == "C"))
}
async fn deribit(w: &mut Web, c: &str) -> Result<(f64, Vec<Opt>), String> {
    let api = "https://www.deribit.com/api/v2/public";
    let old = matches!(c, "BTC" | "ETH");
    let spot = num(&w.json(&format!("{api}/get_index_price?index_name={}_{}", c.to_lowercase(), if old { "usd" } else { "usdc" })).await?["result"]["index_price"]);
    let mut v = vec![];
    for cur in if old { vec![c, "USDC"] } else { vec!["USDC"] } {
        for o in w.json(&format!("{api}/get_book_summary_by_currency?currency={cur}&kind=option")).await?["result"].as_array().into_iter().flatten() {
            let Some((u, expiry, strike, call)) = o["instrument_name"].as_str().and_then(deribit_name) else { continue };
            if u.split('_').next() == Some(c) { v.push(Opt { strike, expiry, call, oi: num(&o["open_interest"]), size: 1.0, quote: 0.0, iv: num(&o["mark_iv"]) / 100.0, price: num(&o["mark_price"]) * if u.contains('_') { 1.0 } else { spot }, vol: num(&o["volume"]) }); }
        }
    }
    Ok((spot, v))
}
async fn binance(w: &mut Web, c: &str) -> Result<(f64, Vec<Opt>), String> {
    let api = "https://eapi.binance.com/eapi/v1";
    let spot = num(&w.json(&format!("{api}/index?underlying={c}USDT")).await?["indexPrice"]);
    let marks = w.json(&format!("{api}/mark")).await?;
    let iv: HashMap<&str, f64> = marks.as_array().into_iter().flatten().filter_map(|m| m["symbol"].as_str().map(|s| (s, num(&m["markIV"])))).filter(|m| m.0.split('-').next() == Some(c)).collect();
    let days: BTreeSet<&str> = iv.keys().filter_map(|s| s.split('-').nth(1)).collect();
    let mut v = vec![];
    for d in days.into_iter().take(14) {
        for o in w.json(&format!("{api}/openInterest?underlyingAsset={c}&expiration={d}")).await?.as_array().into_iter().flatten() {
            let Some((n, (expiry, strike, call))) = o["symbol"].as_str().and_then(|n| Some((n, compact_name(n)?))) else { continue };
            v.push(Opt { strike, expiry, call, oi: if spot > 0.0 { num(&o["sumOpenInterestUsd"]) / spot } else { 0.0 }, size: 1.0, iv: iv.get(n).copied().unwrap_or(0.0), ..Default::default() });
        }
    }
    Ok((spot, v))
}
async fn bybit(w: &mut Web, c: &str) -> Result<(f64, Vec<Opt>), String> {
    let j = w.json(&format!("https://api.bybit.com/v5/market/tickers?category=option&baseCoin={c}")).await?;
    let l = j["result"]["list"].as_array().cloned().unwrap_or_default();
    let v = l.iter().filter_map(|o| {
        let n = o["symbol"].as_str()?.split('-').take(4).collect::<Vec<_>>().join("-");
        let (_, expiry, strike, call) = deribit_name(&n)?;
        Some(Opt { strike, expiry, call, oi: num(&o["openInterest"]), size: 1.0, iv: num(&o["markIv"]), price: num(&o["markPrice"]), vol: num(&o["volume24h"]), ..Default::default() })
    }).collect();
    Ok((l.first().map_or(0.0, |o| num(&o["indexPrice"])), v))
}
async fn okx(w: &mut Web, c: &str) -> Result<(f64, Vec<Opt>), String> {
    let api = "https://www.okx.com/api/v5/public";
    let (a, b) = (w.json(&format!("{api}/opt-summary?instFamily={c}-USD")).await?, w.json(&format!("{api}/open-interest?instType=OPTION&instFamily={c}-USD")).await?);
    let iv: HashMap<&str, f64> = a["data"].as_array().into_iter().flatten().filter_map(|m| Some((m["instId"].as_str()?, num(&m["markVol"])))).collect();
    let day = w.json(&format!("https://www.okx.com/api/v5/market/tickers?instType=OPTION&instFamily={c}-USD")).await.unwrap_or_default();
    let vol: HashMap<&str, f64> = day["data"].as_array().into_iter().flatten().filter_map(|m| Some((m["instId"].as_str()?, num(&m["volCcy24h"])))).collect();
    let v = b["data"].as_array().into_iter().flatten().filter_map(|o| {
        let n = o["instId"].as_str()?;
        let (expiry, strike, call) = compact_name(n)?;
        Some(Opt { strike, expiry, call, oi: num(&o["oiCcy"]), size: 1.0, iv: iv.get(n).copied().unwrap_or(0.0), vol: vol.get(n).copied().unwrap_or(0.0), ..Default::default() })
    }).collect();
    Ok((0.0, v))
}
async fn trades(w: &mut Web, c: &str, hours: f64) -> Vec<OptTrade> {
    let (now_ms, mut v) = (now() / 1_000_000, vec![]);
    let begin = now_ms - (hours.clamp(0.1, 240.0) * 3.6e6) as i64;
    for cur in if matches!(c, "BTC" | "ETH") { vec![c, "USDC"] } else { vec!["USDC"] } {
        let key = format!("deribit {cur} {c}");
        let mut from = w.last.get(&key).copied().unwrap_or(begin);
        for _ in 0..30 {
            let Ok(j) = w.json(&format!("https://www.deribit.com/api/v2/public/get_last_trades_by_currency_and_time?currency={cur}&kind=option&start_timestamp={}&end_timestamp={now_ms}&count=1000&sorting=asc", from + 1)).await else { break };
            let l = j["result"]["trades"].as_array().cloned().unwrap_or_default();
            for t in &l {
                let ts = num(&t["timestamp"]) as i64;
                from = from.max(ts);
                let Some((u, expiry, strike, call)) = t["instrument_name"].as_str().and_then(deribit_name) else { continue };
                if u.split('_').next() != Some(c) { continue; }
                let spot = num(&t["index_price"]);
                v.push(OptTrade { ts: ts * 1_000_000, strike, expiry, call, price: num(&t["price"]) * if u.contains('_') { 1.0 } else { spot }, qty: num(&t["amount"]), size: 1.0, buy: t["direction"] == "buy", iv: num(&t["iv"]) / 100.0, spot });
            }
            if l.len() < 1000 { break; }
        }
        w.last.insert(key, from);
    }
    if let Ok(j) = w.json(&format!("https://api.bybit.com/v5/market/recent-trade?category=option&baseCoin={c}&limit=1000")).await {
        let last = w.last.get(&format!("bybit {c}")).copied().unwrap_or(begin);
        let mut top = last;
        for t in j["result"]["list"].as_array().into_iter().flatten() {
            let ts = num(&t["time"]) as i64;
            if ts <= last { continue; }
            top = top.max(ts);
            let Some(n) = t["symbol"].as_str().map(|s| s.split('-').take(4).collect::<Vec<_>>().join("-")) else { continue };
            let Some((_, expiry, strike, call)) = deribit_name(&n) else { continue };
            v.push(OptTrade { ts: ts * 1_000_000, strike, expiry, call, price: num(&t["price"]), qty: num(&t["size"]), size: 1.0, buy: t["side"] == "Buy", iv: num(&t["iv"]), spot: num(&t["iP"]) });
        }
        w.last.insert(format!("bybit {c}"), top);
    }
    if matches!(c, "BTC" | "ETH") {
        if let Ok(j) = w.json(&format!("https://www.okx.com/api/v5/public/option-trades?instFamily={c}-USD&limit=100")).await {
            let last = w.last.get(&format!("okx {c}")).copied().unwrap_or(begin);
            let (mut top, lot) = (last, if c == "BTC" { 0.01 } else { 0.1 });
            for t in j["data"].as_array().into_iter().flatten() {
                let ts = num(&t["ts"]) as i64;
                if ts <= last { continue; }
                top = top.max(ts);
                let Some((expiry, strike, call)) = t["instId"].as_str().and_then(compact_name) else { continue };
                let spot = num(&t["idxPx"]);
                v.push(OptTrade { ts: ts * 1_000_000, strike, expiry, call, price: num(&t["px"]) * spot, qty: num(&t["sz"]) * lot, size: 1.0, buy: t["side"] == "buy", iv: num(&t["fillVol"]), spot });
            }
            w.last.insert(format!("okx {c}"), top);
        }
    }
    v.sort_by_key(|t| t.ts);
    v
}
async fn coin(w: &mut Web, c: &str) -> Result<Chain, String> {
    let (mut opts, mut spot, mut from) = (vec![], 0.0, vec![]);
    let mut add = |name: &'static str, r: Result<(f64, Vec<Opt>), String>| {
        let Some((s, v)) = r.ok().filter(|r| r.1.iter().any(|o| o.oi > 0.0)) else { return };
        from.push(name);
        opts.extend(v);
        if spot == 0.0 { spot = s; }
    };
    add("Deribit", deribit(w, c).await);
    add("Binance", binance(w, c).await);
    add("Bybit", bybit(w, c).await);
    if matches!(c, "BTC" | "ETH") { add("OKX", okx(w, c).await); }
    opts.retain(|o| o.oi > 0.0 || o.vol > 0.0);
    if opts.is_empty() || spot <= 0.0 { return Err(format!("no exchange lists options on {c}")); }
    Ok(Chain { opts, spot: Some(spot), usual: 0.6, at: now(), from: format!("{c} options of {}, live", from.join(", ")), ..Default::default() })
}


fn occ_rows(t: &str) -> Vec<Opt> {
    let mut v = vec![];
    for l in t.lines() {
        let c: Vec<&str> = l.split('\t').map(str::trim).filter(|x| !x.is_empty()).collect();
        let n = |i: usize| c.get(i).and_then(|x| x.parse::<f64>().ok());
        let (Some(y), Some(m), Some(d), Some(k), Some(dec), Some(calls), Some(puts)) = (n(1), n(2), n(3), n(4), n(5), n(7), n(8)) else { continue };
        let expiry = store::new_york_close(days_from_civil(y as i64, m as u32, d as u32)) * SEC;
        for (call, oi) in [(true, calls), (false, puts)] { if oi > 0.0 { v.push(Opt { strike: k + dec / 1000.0, expiry, call, oi, size: 100.0, ..Default::default() }); } }
    }
    v
}
async fn occ(w: &mut Web, name: &str, dir: &std::path::Path) -> Result<Chain, String> {
    let file = dir.join(format!("{name}.txt.zst"));
    let fresh = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e.as_secs() < 6 * 3600);
    let t = match zlog::read(&file).ok().filter(|_| fresh) {
        Some(t) => t,
        None => {
            let t = w.text(&format!("https://marketdata.theocc.com/series-search?symbolType=U&symbol={name}")).await?;
            let _ = zlog::write(&file, &t);
            t
        }
    };
    let mut opts = occ_rows(&t);
    if opts.is_empty() { return Err(format!("the Options Clearing Corporation has no options on {name}")); }
    if name == "DJX" { for o in &mut opts { (o.strike, o.size) = (o.strike * 100.0, o.size / 100.0); } }
    let from = format!("{name} options, open interest daily of the OCC, volatility estimated");
    Ok(Chain { opts, at: now(), from, ..Default::default() })
}


const COINS: [&str; 13] = ["BTC", "ETH", "SOL", "XRP", "DOGE", "BNB", "HYPE", "TRX", "AVAX", "XAU", "XAG", "WBTC", "XBT"];
const PRODUCTS: [(&[&str], &str, &str, &str); 15] = [
    (&["SP500", "SPX", "SPX500", "US500", "ES"], "ES", "CME", "SPX"),
    (&["NDX", "NAS100", "US100", "USTEC", "XYZ100", "NQ"], "NQ", "CME", "NDX"),
    (&["US2000", "RUT", "RUSSELL", "RTY"], "RTY", "CME", "RUT"),
    (&["US30", "DJI", "YM"], "YM", "CBOT", "DJX"),
    (&["XAU", "PAXG", "XAUT", "GOLD", "GC"], "GC", "COMEX", ""),
    (&["XAG", "SILVER", "SI"], "SI", "COMEX", ""),
    (&["XCU", "COPPER", "HG"], "HG", "COMEX", ""),
    (&["WTI", "USOIL", "CRUDE", "CL", "OIL"], "CL", "NYMEX", ""),
    (&["NATGAS", "NG"], "NG", "NYMEX", ""),
    (&["EUR", "6E"], "6E", "CME", ""),
    (&["GBP", "6B"], "6B", "CME", ""),
    (&["AUD", "6A"], "6A", "CME", ""),
    (&["JPY", "6J"], "6J", "CME", ""),
    (&["CAD", "6C"], "6C", "CME", ""),
    (&["CHF", "6S"], "6S", "CME", ""),
];
const STOCKS: [&str; 64] = [
    "AAPL", "MSFT", "NVDA", "TSLA", "AMZN", "GOOGL", "GOOG", "META", "AMD", "NFLX", "COIN", "MSTR", "HOOD", "PLTR", "INTC", "MU", "AVGO", "ORCL", "CRCL", "GME", "BABA", "TSM", "SPY", "QQQ", "IWM", "GLD", "SLV", "TLT", "USO", "UNG", "SMH", "SOXL",
    "TQQQ", "DIA", "EEM", "XLE", "XLF", "HYG", "VXX", "UVXY", "RIVN", "LLY", "COST", "WMT", "DIS", "BA", "JPM", "BAC", "KO", "PEP", "MCD", "NKE", "UBER", "SNOW", "SMCI", "ARM", "DELL", "CRWV", "SNDK", "MARA", "RIOT", "PYPL", "SHOP", "VIX",
];
fn future(s: &str) -> Option<(&str, &str, &str)> {
    let (r, ex) = s.split_once('-').filter(|x| matches!(x.1, "CME" | "CBOT" | "NYMEX" | "COMEX"))?;
    let n = r.bytes().rev().take_while(u8::is_ascii_digit).count();
    let at = r.len().checked_sub(n + 1).filter(|k| n > 0 && *k > 0)?;
    Some((&r[..at], &r[at..], ex))
}
fn pair(sym: &str) -> (String, String, bool) {
    let free = af_free::is_coin(sym);
    let name = if free { sym.rsplit_once('-').map_or(sym, |x| x.0) } else { sym };
    let (share, name) = name.split_once(':').map_or((false, name), |x| (true, x.1));
    let p: Vec<&str> = name.split(['/', '-', '_']).collect();
    if p.len() > 1 {
        let small = p[0].len() > 2 && p[0].ends_with('x');
        return (p[0].trim_end_matches('x').to_uppercase(), p[1].to_uppercase(), share || small);
    }
    let n = name.to_uppercase();
    for q in ["USDT", "USDC", "FDUSD", "USD", "EUR", "GBP", "JPY", "CAD", "CHF", "AUD", "BTC", "ETH"] { if let Some(b) = n.strip_suffix(q).filter(|b| b.len() > 1) { return (b.into(), q.into(), share); } }
    (n, "USD".into(), share || !free)
}
pub fn base(sym: &str) -> (String, String) {
    if let Some((r, ..)) = future(sym) { return (match r { "MBT" => "BTC", "MET" => "ETH", r => r }.into(), "USD".into()); }
    let (b, q, _) = pair(sym);
    (match b.as_str() { "XBT" | "WBTC" => "BTC".into(), "WETH" => "ETH".into(), _ => b }, q)
}
pub fn resolve(from: usize, typed: &str, sym: &str, rithmic: bool, today: i64) -> Result<Src, String> {
    let t = typed.trim().to_uppercase();
    let whole = if t.is_empty() { sym.to_uppercase() } else { t.clone() };
    let near = |root: &str, ex: &str| contracts(&format!("{root}?#-{ex}"), today).into_iter().take(3).collect::<Vec<_>>();
    if let Some((r, m, ex)) = future(&whole) {
        let root = match r { "MES" => "ES", "MNQ" => "NQ", "M2K" => "RTY", "MYM" => "YM", "MGC" => "GC", "MCL" => "CL", "SIL" => "SI", "M6E" => "6E", "M6B" => "6B", "M6A" => "6A", "MBT" => "BTC", "MET" => "ETH", r => r };
        if from != 1 && matches!(root, "BTC" | "ETH") { return Ok(Src::Web(format!("COIN:{root}"))); }
        if from <= 1 && rithmic {
            let own = format!("{root}{m}-{ex}");
            let next = near(root, ex).into_iter().find(|x| *x != own);
            return Ok(Src::Cme(std::iter::once(own).chain(next).collect(), false));
        }
        return PRODUCTS.iter().find(|p| p.1 == root && !p.3.is_empty() && from != 1).map(|p| Src::Web(format!("OCC:{}", p.3))).ok_or("Options on this future need the Rithmic connection".into());
    }
    let (base, quote, share) = if t.is_empty() { pair(sym) } else { (t.clone(), "USD".into(), !COINS.contains(&t.as_str())) };
    let dollars = |q: &str| q.starts_with("USD") || q == "FDUSD";
    let (key, inverse) = if dollars(&base) && !dollars(&quote) { (quote.as_str(), true) } else { (base.as_str(), false) };
    let product = PRODUCTS.iter().find(|p| p.0.contains(&key)).filter(|_| inverse || dollars(&quote));
    let coin = match base.as_str() { "WBTC" | "XBT" => Some("BTC"), "WETH" | "STETH" => Some("ETH"), "PAXG" | "XAUT" | "GOLD" => Some("XAU"), "SILVER" => Some("XAG"), b => COINS.iter().find(|c| **c == b).copied() };
    let metal = matches!(coin, Some("XAU" | "XAG"));
    let cme = product.filter(|_| rithmic).map(|p| Src::Cme(near(p.1, p.2), inverse));
    let index = product.map(|p| p.3).filter(|x| !x.is_empty());
    let stock = index.or((product.is_none() && !inverse && (share || STOCKS.contains(&base.as_str()))).then_some(base.as_str())).map(|x| Src::Web(format!("OCC:{x}")));
    let coin = coin.map(|c| Src::Web(format!("COIN:{c}")));
    match from {
        0 if !t.is_empty() && index == Some(t.as_str()) => stock.or(cme),
        0 if metal => cme.or(coin),
        0 => coin.or(cme).or(stock),
        1 => cme,
        2 => coin.or(Some(Src::Web(format!("COIN:{base}")))),
        _ => stock.or(Some(Src::Web(format!("OCC:{base}")))),
    }
    .ok_or(if product.is_some() { format!("Options on {base} need the Rithmic connection") } else { format!("No exchange lists options on {base}. Enter another underlying in the settings, for example BTC: its levels then keep their distance in percent") })
}
pub fn index_legs(sym: &str, index: &str, today: i64) -> Option<[(String, f64); 2]> {
    let (r, m, ex) = future(sym)?;
    let root = PRODUCTS.iter().find(|p| p.3 == index).map(|p| p.1).filter(|p| *p == r || matches!((r, *p), ("MES", "ES") | ("MNQ", "NQ") | ("M2K", "RTY") | ("MYM", "YM")))?;
    let leg = |s: String| Some((futures::rollover_day(&s, today)? + 4 - today, s)).map(|(d, s)| (s, d as f64));
    let own = leg(format!("{root}{m}-{ex}"))?;
    let next = leg(futures::next_contract(&own.0)?)?;
    (own.1 >= 0.0 && next.1 > own.1).then_some([own, next])
}
pub fn index_part(near: (f64, f64), next: (f64, f64)) -> Option<f64> {
    let a_day = (next.0 / near.0).ln() / (next.1 - near.1);
    (-0.03..0.12).contains(&(a_day * 365.0)).then(|| (-a_day * near.1).exp())
}

pub struct Order {
    pub t: OptTrade,
    pub size: [f64; 3],
    pub bull: bool,
}
pub fn join(o: &mut Vec<Order>, v: impl IntoIterator<Item = OptTrade>) {
    for t in v {
        let d = if t.spot > 0.0 { greeks(t.spot, t.strike, years(t.ts, t.expiry), if t.iv > 0.0 { t.iv } else { 0.3 }, t.call).0.abs() } else { 0.0 };
        let s = [t.price * t.qty * t.size, t.qty, d * t.qty * t.size * t.spot];
        let same = |q: &Order| t.ts - q.t.ts <= 5_000_000 && (q.t.strike, q.t.expiry, q.t.call, q.t.buy) == (t.strike, t.expiry, t.call, t.buy);
        if let Some(q) = o.iter_mut().rev().take(12).find(|q| same(q)) {
            let n = q.t.qty + t.qty;
            (q.t.price, q.t.qty) = ((q.t.price * q.t.qty + t.price * t.qty) / n.max(1e-12), n);
            for k in 0..3 { q.size[k] += s[k]; }
        } else {
            o.push(Order { size: s, bull: t.call == t.buy, t });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recorded_chain_is_used_without_rithmic() {
        let data = std::env::temp_dir().join(format!("af_chain_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let d = data.join("Options");
        let t = days_from_civil(2026, 12, 29) * DAY + 15 * 3600 * SEC;
        let mut c = Chains::new(d.clone());
        assert_eq!(c.source(0, "", "ESH7-CME", false, t), Ok(Src::Web("OCC:SPX".into())));
        let e = t + 5 * DAY;
        let p = c.dated("chain", "ESH7-CME", t.div_euclid(DAY) - 1);
        zlog::append(&p, &format!("{t} 7500 {e} C 10 40 0 0 50\n{t} 7500 {e} P 5 40 0 0 50\n")).unwrap();
        zlog::append(&p, &format!("{} 7500 {e} C 12 40 3 41 50\ncut", t + SEC)).unwrap();
        assert!(matches!(c.source(0, "", "ESH7-CME", false, t), Ok(Src::Cme(v, _)) if v[0] == "ESH7-CME"));
        assert_eq!(c.source(0, "", "ESH7-CME", true, t), resolve(0, "", "ESH7-CME", true, t.div_euclid(DAY)));
        assert_eq!(c.of(None, "ESH7-CME", 7500.0, 5, t), 17.0);
        let o = &c.map["ESH7-CME"].opts;
        assert_eq!((o.len(), o[0].call, o[0].vol, o[0].size, o.iter().all(|o| o.iv > 0.0)), (2, true, 3.0, 50.0, true));
        assert!(!c.map["ESH7-CME"].from.contains(store::LENT));
        std::thread::sleep(std::time::Duration::from_millis(40));
        let q = c.other(&c.dated("chain", "ESH7-CME", t.div_euclid(DAY)));
        zlog::append(&q, &format!("{t} 7500 {e} C 90 40 0 0 50\n")).unwrap();
        assert_eq!(c.of(None, "ESH7-CME", 7500.0, 5, t), 90.0);
        assert!(c.map["ESH7-CME"].from.contains(store::LENT) && q.starts_with(data.join(store::LENT)));
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn option_names_and_files_are_read() {
        let d = |y, m, d| days_from_civil(y, m, d) * DAY;
        assert_eq!(deribit_name("BTC-29JAN27-15000-P"), Some(("BTC", d(2027, 1, 29) + 8 * 3600 * SEC, 15000.0, false)));
        assert_eq!(deribit_name("XRP_USDC-5MAR27-2d2-C"), Some(("XRP_USDC", d(2027, 3, 5) + 8 * 3600 * SEC, 2.2, true)));
        assert_eq!(deribit_name("BTC-PERPETUAL"), None);
        assert_eq!(compact_name("BTC-USD-261225-36000-P"), Some((d(2026, 12, 25) + 8 * 3600 * SEC, 36000.0, false)));
        assert!(compact_name("BTC-26122-36000-P").is_none());
        let v = occ_rows("ProductSymbol\tyear\tMonth\nSPXW  \t\t2026\t12\t21\t2800\t000\tC P \t7\t5\t0\n4SPX  \t\t2026\t12\t21\t4698\t500\tC   \t0\t3\t0\n");
        assert_eq!(v.iter().map(|o| (o.strike, o.call, o.oi, o.expiry)).collect::<Vec<_>>(), [(2800.0, true, 7.0, d(2026, 12, 21) + 21 * 3600 * SEC), (2800.0, false, 5.0, d(2026, 12, 21) + 21 * 3600 * SEC), (4698.5, false, 3.0, d(2026, 12, 21) + 21 * 3600 * SEC)]);
    }

    #[test]
    fn an_index_lies_below_its_future_by_the_interest() {
        let day = days_from_civil(2026, 12, 22);
        assert_eq!(index_legs("MNQH7-CME", "NDX", day), Some([("NQH7-CME".into(), 87.0), ("NQM7-CME".into(), 178.0)]));
        assert_eq!((index_legs("ESH7-CME", "NDX", day), index_legs("BTCUSDT-BINANCE", "NDX", day)), (None, None));
        let p = index_part((25_000.0, 87.0), (25_000.0 * 0.0091f64.exp(), 178.0)).unwrap();
        assert!((p - (-0.0087f64).exp()).abs() < 1e-9);
        assert_eq!(index_part((25_000.0, 87.0), (30_000.0, 178.0)), None);
    }
    #[test]
    fn every_kind_of_pair_finds_its_options() {
        let day = days_from_civil(2026, 12, 22);
        let r = |sym: &str, rithmic: bool| resolve(0, "", sym, rithmic, day);
        let web = |x: &str| Ok(Src::Web(x.into()));
        assert_eq!(r("ESH7-CME", true), Ok(Src::Cme(vec!["ESH7-CME".into(), "ESM7-CME".into()], false)));
        assert_eq!(r("MNQH7-CME", true), Ok(Src::Cme(vec!["NQH7-CME".into(), "NQM7-CME".into()], false)));
        assert_eq!((r("MESH7-CME", false), r("SP500-HYPERLIQUID", false)), (web("OCC:SPX"), web("OCC:SPX")));
        for (s, c) in [("BTCUSDT-BINANCE", "BTC"), ("XBT/USD-KRAKEN", "BTC"), ("MBTZ6-CME", "BTC"), ("ETH-USD-COINBASE", "ETH"), ("DOGEUSDT-BYBIT", "DOGE"), ("BNB_USDT-GATE", "BNB"), ("HYPE-HYPERLIQUID", "HYPE"), ("AVAX-USDT-SWAP-OKX", "AVAX")] { assert_eq!(r(s, true), web(&format!("COIN:{c}")), "{s}"); }
        assert_eq!(r("EUR/USD-KRAKEN", true), Ok(Src::Cme(vec!["6EH7-CME".into(), "6EM7-CME".into(), "6EU7-CME".into()], false)));
        assert!(matches!(r("USD/JPY-KRAKEN", true), Ok(Src::Cme(v, true)) if v[0] == "6JH7-CME"));
        assert!(matches!(r("PAXGUSDT-BINANCE", true), Ok(Src::Cme(v, false)) if v.contains(&"GCG7-COMEX".into())));
        assert_eq!((r("XAUUSDT-BINANCEF", false), r("xyz:GOLD-HYPERLIQUID", false)), (web("COIN:XAU"), web("COIN:XAU")));
        for s in ["xyz:TSLA-HYPERLIQUID", "TSLAx/USD-KRAKEN", "TSLAUSDT-BINANCEF", "TSLA"] { assert_eq!(r(s, true), web("OCC:TSLA"), "{s}"); }
        assert!(r("ADAUSDT-BINANCE", true).unwrap_err().contains("No exchange lists options on ADA"));
        assert_eq!((resolve(0, "spx", "ESH7-CME", true, day), resolve(0, "", "ESH7-CME", true, day) == web("OCC:SPX")), (web("OCC:SPX"), false));
        assert_eq!((resolve(0, "btc", "ADAUSDT-BINANCE", true, day), resolve(3, "spy", "ESH7-CME", true, day)), (web("COIN:BTC"), web("OCC:SPY")));
    }

    #[test]
    fn levels_move_to_the_prices_of_the_chart() {
        assert_eq!(Map::new(7450.0, 7400.0, false).to(7500.0), 7550.0);
        assert!((Map::new(0.5, 50_000.0, false).to(55_000.0) - 0.55).abs() < 1e-12);
        let m = Map::new(158.0, 0.0063, true);
        assert!((m.to(0.0063) - 158.0).abs() < 1e-9 && m.to(0.0064) < 158.0);
    }
}
