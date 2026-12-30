use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Sym {
    pub name: String,
    pub desc: String,
    pub tick: f64,
    pub step: f64,
    pub lot: f64,
    pub size: f64,
}
pub type Levels = Vec<(f64, f64)>;
#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Book { sym: String, ts: i64, bids: Levels, asks: Levels },
    Change { sym: String, ts: i64, bids: Levels, asks: Levels, seq: Option<(u64, u64, u64)> },
    Trade { sym: String, ts: i64, px: f64, qty: f64, buy: bool },
    Closed { sym: String, ts: i64, px: f64, qty: f64, buy: bool },
    Say(String),
    Fault(String),
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Candle {
    pub t: i64,
    pub o: f64,
    pub h: f64,
    pub l: f64,
    pub c: f64,
    pub v: f64,
    pub buy: Option<f64>,
    pub n: u32,
}
pub type Chans = HashMap<i64, (String, String)>;
pub type Ask = (String, Option<String>);

pub struct Ex {
    pub id: &'static str,
    pub name: &'static str,
    pub ws: &'static str,
    pub sub: fn(&str, bool) -> Vec<Value>,
    pub ping: (u64, &'static str),
    pub read: fn(&Value, &mut Chans, &mut Vec<Msg>),
    pub lists: &'static [(&'static str, Option<&'static str>)],
    pub syms: fn(&Value) -> Vec<Sym>,
    pub page: i64,
    pub reach: i64,
    pub bars: fn(&str, bool, i64, i64) -> Ask,
    pub candles: fn(&Value) -> Vec<Candle>,
    pub snap: Option<(fn(&str) -> String, &'static str)>,
    pub depth: usize,
}


pub fn f(v: &Value) -> f64 {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0.0)
}
pub fn u(v: &Value) -> u64 {
    v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0)
}
fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn a(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], |a| a)
}
fn ms(v: &Value) -> i64 {
    match v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())) { Some(n) => n * 1_000_000, None => (f(v) * 1e6) as i64 }
}
pub fn iso(v: &Value) -> i64 {
    let t = v.as_str().unwrap_or("");
    let n = |r: std::ops::Range<usize>| t.get(r).and_then(|x| x.parse::<i64>().ok());
    let (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(sec)) = (n(0..4), n(5..7), n(8..10), n(11..13), n(14..16), n(17..19)) else { return 0 };
    let frac: String = t.get(20..).unwrap_or("").chars().take_while(char::is_ascii_digit).chain("000000000".chars()).take(9).collect();
    (af_core::store::days_from_civil(y, mo as u32, d as u32) * 86_400 + h * 3600 + mi * 60 + sec) * 1_000_000_000 + frac.parse::<i64>().unwrap_or(0)
}
fn to_iso(ms: i64) -> String {
    let (y, m, d) = af_core::store::civil(ms.div_euclid(86_400_000));
    let t = ms.rem_euclid(86_400_000) / 1000;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", t / 3600, t / 60 % 60, t % 60)
}
pub fn pairs(v: &Value) -> Levels {
    a(v).iter().map(|l| (f(&l[0]), f(&l[1]))).collect()
}
fn named(v: &Value, p: &str, q: &str) -> Levels {
    a(v).iter().map(|l| (f(&l[p]), f(&l[q]))).collect()
}
fn dec(places: &Value) -> f64 {
    10f64.powi(-(f(places) as i32))
}
fn five(px: f64) -> (f64, f64) {
    let e = px.max(1e-12).log10().floor() as i32;
    (10f64.powi(e - 4), 10f64.powi(-e - 1))
}
fn rows(v: &Value, t: usize, ohlcv: [usize; 5], unit: i64) -> Vec<Candle> {
    let [o, h, l, c, q] = ohlcv;
    a(v).iter().map(|r| Candle { t: f(&r[t]) as i64 * unit, o: f(&r[o]), h: f(&r[h]), l: f(&r[l]), c: f(&r[c]), v: f(&r[q]), buy: None, n: 0 }).collect()
}
fn sym(name: String, desc: String, tick: f64, lot: f64) -> Option<Sym> {
    (!name.is_empty() && tick > 0.0 && lot > 0.0).then_some(Sym { name, desc, tick, step: tick, lot, size: 1.0 })
}


fn binance_read(v: &Value, _: &mut Chans, o: &mut Vec<Msg>) {
    let d = &v["data"];
    match d["e"].as_str() {
        Some("trade") if d["X"].is_null() || d["X"] == "MARKET" => o.push(Msg::Trade { sym: s(&d["s"]), ts: ms(&d["T"]), px: f(&d["p"]), qty: f(&d["q"]), buy: d["m"] == false }),
        Some("depthUpdate") => o.push(Msg::Change { sym: s(&d["s"]), ts: ms(&d["E"]), bids: pairs(&d["b"]), asks: pairs(&d["a"]), seq: Some((u(&d["U"]), u(&d["u"]), d["pu"].as_u64().unwrap_or(u(&d["U"]).wrapping_sub(1)))) }),
        Some("forceOrder") => {
            let x = &d["o"];
            o.push(Msg::Closed { sym: s(&x["s"]), ts: ms(&x["T"]), px: if f(&x["ap"]) > 0.0 { f(&x["ap"]) } else { f(&x["p"]) }, qty: f(&x["q"]), buy: x["S"] == "BUY" });
        }
        _ => if let Some(e) = v["error"]["msg"].as_str() { o.push(Msg::Fault(e.into())); },
    }
}
fn binance_syms(v: &Value) -> Vec<Sym> {
    a(&v["symbols"]).iter().filter(|x| x["status"] == "TRADING").filter_map(|x| {
        let part = |t: &str, k: &str| a(&x["filters"]).iter().find(|q| q["filterType"] == t).map_or(0.0, |q| f(&q[k]));
        let kind = match x["contractType"].as_str() { Some("PERPETUAL") => " perpetual", Some(_) => " future", None => "" };
        sym(s(&x["symbol"]), format!("{}/{}{kind}", s(&x["baseAsset"]), s(&x["quoteAsset"])), part("PRICE_FILTER", "tickSize"), part("LOT_SIZE", "stepSize"))
    }).collect()
}
fn binance_candles(v: &Value) -> Vec<Candle> {
    a(v).iter().map(|r| Candle { t: f(&r[0]) as i64, o: f(&r[1]), h: f(&r[2]), l: f(&r[3]), c: f(&r[4]), v: f(&r[5]), n: f(&r[8]) as u32, buy: Some(f(&r[9])) }).collect()
}
fn binance_sub(x: &str, on: bool) -> Vec<Value> {
    let l = x.to_lowercase();
    vec![json!({"method": if on { "SUBSCRIBE" } else { "UNSUBSCRIBE" }, "params": [format!("{l}@trade"), format!("{l}@depth@100ms")], "id": 1})]
}
fn binancef_sub(x: &str, on: bool) -> Vec<Value> {
    let l = x.to_lowercase();
    vec![json!({"method": if on { "SUBSCRIBE" } else { "UNSUBSCRIBE" }, "params": [format!("{l}@trade"), format!("{l}@depth@100ms"), format!("{l}@forceOrder")], "id": 1})]
}
fn bybit_linear_sub(x: &str, on: bool) -> Vec<Value> {
    vec![json!({"op": if on { "subscribe" } else { "unsubscribe" }, "args": [format!("orderbook.1000.{x}"), format!("publicTrade.{x}"), format!("allLiquidation.{x}")]})]
}
fn bybit_sub(x: &str, on: bool) -> Vec<Value> {
    vec![json!({"op": if on { "subscribe" } else { "unsubscribe" }, "args": [format!("orderbook.1000.{x}"), format!("publicTrade.{x}")]})]
}
fn bybit_read(v: &Value, _: &mut Chans, o: &mut Vec<Msg>) {
    let (d, t) = (&v["data"], v["topic"].as_str().unwrap_or(""));
    if t.starts_with("orderbook.") {
        let (sym, ts, bids, asks) = (s(&d["s"]), ms(if v["cts"].is_null() { &v["ts"] } else { &v["cts"] }), pairs(&d["b"]), pairs(&d["a"]));
        o.push(if v["type"] == "snapshot" { Msg::Book { sym, ts, bids, asks } } else { Msg::Change { sym, ts, bids, asks, seq: None } });
    } else if t.starts_with("publicTrade.") {
        o.extend(a(d).iter().map(|x| Msg::Trade { sym: s(&x["s"]), ts: ms(&x["T"]), px: f(&x["p"]), qty: f(&x["v"]), buy: x["S"] == "Buy" }));
    } else if t.starts_with("allLiquidation.") {
        o.extend(a(d).iter().map(|x| Msg::Closed { sym: s(&x["s"]), ts: ms(&x["T"]), px: f(&x["p"]), qty: f(&x["v"]), buy: x["S"] == "Sell" }));
    } else if v["success"] == false { o.push(Msg::Fault(s(&v["ret_msg"]))); }
}
fn bybit_syms(v: &Value) -> Vec<Sym> {
    a(&v["result"]["list"]).iter().filter(|x| x["status"] == "Trading").filter_map(|x| {
        let l = &x["lotSizeFilter"];
        sym(s(&x["symbol"]), format!("{}/{}{}", s(&x["baseCoin"]), s(&x["quoteCoin"]), if x["contractType"].is_null() { "" } else { " perpetual or future" }), f(&x["priceFilter"]["tickSize"]), if l["qtyStep"].is_null() { f(&l["basePrecision"]) } else { f(&l["qtyStep"]) })
    }).collect()
}
fn bybit_bars(kind: &str, x: &str, day: bool, t0: i64, t1: i64) -> Ask {
    (format!("https://api.bybit.com/v5/market/kline?category={kind}&symbol={x}&interval={}&start={t0}&end={}&limit=1000", if day { "D" } else { "1" }, t1 - 1), None)
}
fn okx_read(v: &Value, _: &mut Chans, o: &mut Vec<Msg>) {
    let sym = s(&v["arg"]["instId"]);
    match v["arg"]["channel"].as_str() {
        Some("books") => for d in a(&v["data"]) {
            let (sym, ts, bids, asks) = (sym.clone(), ms(&d["ts"]), pairs(&d["bids"]), pairs(&d["asks"]));
            o.push(if v["action"] == "snapshot" { Msg::Book { sym, ts, bids, asks } } else { Msg::Change { sym, ts, bids, asks, seq: None } });
        },
        Some("trades" | "trade") if v["action"] != "snapshot" => o.extend(a(&v["data"]).iter().rev().map(|d| { let g = |x: &str, y: &str| f(if d[x].is_null() { &d[y] } else { &d[x] }); Msg::Trade { sym: sym.clone(), ts: ms(&d["ts"]), px: g("px", "price"), qty: g("sz", "size"), buy: d["side"] == "buy" } })),
        Some("liquidation-orders") => for x in a(&v["data"]) { o.extend(a(&x["details"]).iter().map(|d| Msg::Closed { sym: s(&x["instId"]), ts: ms(&d["ts"]), px: f(&d["bkPx"]), qty: f(&d["sz"]), buy: d["side"] == "buy" })); },
        _ => {}
    }
    if v["event"] == "error" { o.push(Msg::Fault(s(&v["msg"]))); }
}

const fn own(id: &'static str, name: &'static str) -> Ex {
    Ex { id, name, ws: "", sub: |_, _| vec![], ping: (0, ""), read: |_, _, _| {}, lists: &[], syms: |_| vec![], page: 1, reach: 0, bars: |_, _, _, _| (String::new(), None), candles: |_| vec![], snap: None, depth: 0 }
}
pub static EX: [Ex; 21] = [
    own("ICEUS", "ICE Futures US (own account at Interactive Brokers)"),
    own("ICEEU", "ICE Futures Europe (own account at Interactive Brokers)"),
    own("ECB", "European Central Bank (daily)"),
    Ex {
        id: "BINANCE", name: "Binance", ws: "wss://stream.binance.com:9443/stream", sub: binance_sub, ping: (0, ""), read: binance_read,
        lists: &[("https://api.binance.com/api/v3/exchangeInfo?permissions=SPOT&showPermissionSets=false", None)], syms: binance_syms, page: 1000, reach: 0,
        bars: |x, day, t0, t1| (format!("https://api.binance.com/api/v3/klines?symbol={x}&interval={}&startTime={t0}&endTime={}&limit=1000", if day { "1d" } else { "1m" }, t1 - 1), None),
        candles: binance_candles, snap: Some((|x| format!("https://api.binance.com/api/v3/depth?symbol={x}&limit=5000"), "lastUpdateId")), depth: 0,
    },
    Ex {
        id: "BINANCEF", name: "Binance Futures", ws: "wss://fstream.binance.com/stream", sub: binancef_sub, ping: (0, ""), read: binance_read,
        lists: &[("https://fapi.binance.com/fapi/v1/exchangeInfo", None)], syms: binance_syms, page: 1000, reach: 0,
        bars: |x, day, t0, t1| (format!("https://fapi.binance.com/fapi/v1/klines?symbol={x}&interval={}&startTime={t0}&endTime={}&limit=1000", if day { "1d" } else { "1m" }, t1 - 1), None),
        candles: binance_candles, snap: Some((|x| format!("https://fapi.binance.com/fapi/v1/depth?symbol={x}&limit=1000"), "lastUpdateId")), depth: 0,
    },
    Ex {
        id: "BYBIT", name: "Bybit Futures", ws: "wss://stream.bybit.com/v5/public/linear", sub: bybit_linear_sub, ping: (18, r#"{"op":"ping"}"#), read: bybit_read,
        lists: &[("https://api.bybit.com/v5/market/instruments-info?category=linear&limit=1000", None)], syms: bybit_syms, page: 1000, reach: 0,
        bars: |x, day, t0, t1| bybit_bars("linear", x, day, t0, t1), candles: |v| rows(&v["result"]["list"], 0, [1, 2, 3, 4, 5], 1), snap: None, depth: 0,
    },
    Ex {
        id: "BYBITS", name: "Bybit Spot", ws: "wss://stream.bybit.com/v5/public/spot", sub: bybit_sub, ping: (18, r#"{"op":"ping"}"#), read: bybit_read,
        lists: &[("https://api.bybit.com/v5/market/instruments-info?category=spot", None)], syms: bybit_syms, page: 1000, reach: 0,
        bars: |x, day, t0, t1| bybit_bars("spot", x, day, t0, t1), candles: |v| rows(&v["result"]["list"], 0, [1, 2, 3, 4, 5], 1), snap: None, depth: 0,
    },
    Ex {
        id: "OKX", name: "OKX", ws: "wss://ws.okx.com:8443/ws/v5/public",
        sub: |x, on| std::iter::once(json!({"op": if on { "subscribe" } else { "unsubscribe" }, "args": [{"channel": "books", "instId": x}, {"channel": "trades", "instId": x}]})).chain((on && x.ends_with("-SWAP")).then(|| json!({"op": "subscribe", "args": [{"channel": "liquidation-orders", "instType": "SWAP"}]}))).collect(), ping: (25, "ping"), read: okx_read,
        lists: &[("https://www.okx.com/api/v5/public/instruments?instType=SPOT", None), ("https://www.okx.com/api/v5/public/instruments?instType=SWAP", None), ("https://www.okx.com/api/v5/public/instruments?instType=FUTURES", None)],
        syms: |v| a(&v["data"]).iter().filter(|x| x["state"] == "live").filter_map(|x| { let swap = x["instType"] != "SPOT"; sym(s(&x["instId"]), if swap { format!("{} contracts of {} {}", s(&x["instFamily"]), s(&x["ctVal"]), s(&x["ctValCcy"])) } else { format!("{}/{}", s(&x["baseCcy"]), s(&x["quoteCcy"])) }, f(&x["tickSz"]), f(&x["lotSz"])).map(|q| Sym { size: if swap && s(&x["instId"]).starts_with(&s(&x["ctValCcy"])) { f(&x["ctVal"]).max(1e-12) } else { 1.0 }, ..q }) }).collect(),
        page: 100, reach: 0, bars: |x, day, t0, t1| (format!("https://www.okx.com/api/v5/market/history-candles?instId={x}&bar={}&before={}&after={t1}&limit=100", if day { "1Dutc" } else { "1m" }, t0 - 1), None),
        candles: |v| rows(&v["data"], 0, [1, 2, 3, 4, 5], 1), snap: None, depth: 0,
    },
    Ex {
        id: "COINBASE", name: "Coinbase", ws: "wss://ws-feed.exchange.coinbase.com",
        sub: |x, on| vec![json!({"type": if on { "subscribe" } else { "unsubscribe" }, "product_ids": [x], "channels": ["level2_batch", "matches", "heartbeat"]})], ping: (0, ""),
        read: |v, _, o| {
            let x = s(&v["product_id"]);
            match v["type"].as_str() {
                Some("snapshot") => o.push(Msg::Book { sym: x, ts: iso(&v["time"]), bids: pairs(&v["bids"]), asks: pairs(&v["asks"]) }),
                Some("l2update") => { let side = |k: &str| a(&v["changes"]).iter().filter(|c| c[0] == k).map(|c| (f(&c[1]), f(&c[2]))).collect(); o.push(Msg::Change { sym: x, ts: iso(&v["time"]), bids: side("buy"), asks: side("sell"), seq: None }); }
                Some("match") => o.push(Msg::Trade { sym: x, ts: iso(&v["time"]), px: f(&v["price"]), qty: f(&v["size"]), buy: v["side"] == "sell" }),
                Some("error") => o.push(Msg::Fault(format!("{} {}", s(&v["message"]), s(&v["reason"])))),
                _ => {}
            }
        },
        lists: &[("https://api.exchange.coinbase.com/products", None)],
        syms: |v| a(v).iter().filter(|x| x["status"] == "online").filter_map(|x| sym(s(&x["id"]), s(&x["display_name"]), f(&x["quote_increment"]), f(&x["base_increment"]))).collect(),
        page: 300, reach: 0, bars: |x, day, t0, t1| (format!("https://api.exchange.coinbase.com/products/{x}/candles?granularity={}&start={}&end={}", if day { 86_400 } else { 60 }, to_iso(t0), to_iso((t1 - 60_000).max(t0 + 1000))), None),
        candles: |v| rows(v, 0, [3, 2, 1, 4, 5], 1000), snap: None, depth: 0,
    },
    Ex {
        id: "KRAKEN", name: "Kraken", ws: "wss://ws.kraken.com/v2",
        sub: |x, on| { let m = if on { "subscribe" } else { "unsubscribe" }; vec![json!({"method": m, "params": {"channel": "book", "symbol": [x], "depth": 1000}}), json!({"method": m, "params": {"channel": "trade", "symbol": [x], "snapshot": false}})] }, ping: (30, r#"{"method":"ping"}"#),
        read: |v, _, o| {
            match v["channel"].as_str() {
                Some("book") => for d in a(&v["data"]) {
                    let (sym, ts, bids, asks) = (s(&d["symbol"]), iso(&d["timestamp"]), named(&d["bids"], "price", "qty"), named(&d["asks"], "price", "qty"));
                    o.push(if v["type"] == "snapshot" { Msg::Book { sym, ts, bids, asks } } else { Msg::Change { sym, ts, bids, asks, seq: None } });
                },
                Some("trade") => o.extend(a(&v["data"]).iter().map(|d| Msg::Trade { sym: s(&d["symbol"]), ts: iso(&d["timestamp"]), px: f(&d["price"]), qty: f(&d["qty"]), buy: d["side"] == "buy" })),
                _ => if v["success"] == false { o.push(Msg::Fault(s(&v["error"]))); },
            }
        },
        lists: &[("https://api.kraken.com/0/public/AssetPairs", None)],
        syms: |v| v["result"].as_object().into_iter().flatten().filter(|(_, x)| x["status"] == "online").filter_map(|(_, x)| { let n = s(&x["wsname"]).replace("XBT", "BTC").replace("XDG", "DOGE"); sym(n.clone(), n, f(&x["tick_size"]), dec(&x["lot_decimals"])) }).collect(),
        page: 720, reach: 719, bars: |x, day, t0, _| (format!("https://api.kraken.com/0/public/OHLC?pair={}&interval={}&since={}", x.replace('/', "").replace("DOGE", "XDG"), if day { 1440 } else { 1 }, t0 / 1000 - 1), None),
        candles: |v| v["result"].as_object().into_iter().flatten().filter(|(k, _)| *k != "last").flat_map(|(_, x)| a(x).iter().zip(rows(x, 0, [1, 2, 3, 4, 6], 1000)).map(|(r, c)| Candle { n: f(&r[7]) as u32, ..c }).collect::<Vec<_>>()).collect(), snap: None, depth: 1000,
    },
    Ex {
        id: "BITSTAMP", name: "Bitstamp", ws: "wss://ws.bitstamp.net",
        sub: |x, on| ["order_book", "live_trades"].iter().map(|c| json!({"event": if on { "bts:subscribe" } else { "bts:unsubscribe" }, "data": {"channel": format!("{c}_{}", x.to_lowercase())}})).collect(), ping: (30, r#"{"event":"bts:heartbeat"}"#),
        read: |v, _, o| {
            let (c, d) = (v["channel"].as_str().unwrap_or(""), &v["data"]);
            let us = |x: &Value| u(x) as i64 * 1000;
            if let (Some(x), true) = (c.strip_prefix("order_book_"), v["event"] == "data") { o.push(Msg::Book { sym: x.to_uppercase(), ts: us(&d["microtimestamp"]), bids: pairs(&d["bids"]), asks: pairs(&d["asks"]) }); }
            if let (Some(x), true) = (c.strip_prefix("live_trades_"), v["event"] == "trade") { o.push(Msg::Trade { sym: x.to_uppercase(), ts: us(&d["microtimestamp"]), px: f(&d["price"]), qty: f(&d["amount"]), buy: d["type"] == 0 }); }
        },
        lists: &[("https://www.bitstamp.net/api/v2/trading-pairs-info/", None)],
        syms: |v| a(v).iter().filter(|x| x["trading"] == "Enabled").filter_map(|x| sym(s(&x["url_symbol"]).to_uppercase(), s(&x["description"]), dec(&x["counter_decimals"]), dec(&x["base_decimals"]))).collect(),
        page: 1000, reach: 0, bars: |x, day, t0, _| (format!("https://www.bitstamp.net/api/v2/ohlc/{}/?step={}&limit=1000&start={}", x.to_lowercase(), if day { 86_400 } else { 60 }, t0 / 1000), None),
        candles: |v| a(&v["data"]["ohlc"]).iter().map(|x| Candle { t: f(&x["timestamp"]) as i64 * 1000, o: f(&x["open"]), h: f(&x["high"]), l: f(&x["low"]), c: f(&x["close"]), v: f(&x["volume"]), buy: None, n: 0 }).collect(), snap: None, depth: 0,
    },
    Ex {
        id: "BITFINEX", name: "Bitfinex", ws: "wss://api-pub.bitfinex.com/ws/2",
        sub: |x, on| if on { vec![json!({"event": "subscribe", "channel": "book", "symbol": format!("t{x}"), "prec": "P0", "freq": "F0", "len": "250"}), json!({"event": "subscribe", "channel": "trades", "symbol": format!("t{x}")})] } else { vec![] }, ping: (15, r#"{"event":"ping","cid":1}"#),
        read: |v, st, o| {
            if v["event"] == "subscribed" { st.insert(u(&v["chanId"]) as i64, (s(&v["channel"]), s(&v["symbol"])[1..].to_string())); }
            if v["event"] == "error" { o.push(Msg::Fault(s(&v["msg"]))); }
            let Some((kind, x)) = v[0].as_i64().and_then(|c| st.get(&c)).cloned() else { return };
            let d = &v[1];
            let side = |r: &[Value], bid: bool| -> Levels { r.iter().filter(|r| (f(&r[2]) > 0.0) == bid).map(|r| (f(&r[0]), if f(&r[1]) > 0.0 { f(&r[2]).abs() } else { 0.0 })).collect() };
            if kind == "book" && d[0].is_array() { o.push(Msg::Book { sym: x, ts: 0, bids: side(a(d), true), asks: side(a(d), false) }); } else if kind == "book" && d.is_array() { let r = std::slice::from_ref(d); o.push(Msg::Change { sym: x, ts: 0, bids: side(r, true), asks: side(r, false), seq: None }); } else if d == "te" { let t = &v[2]; o.push(Msg::Trade { sym: x, ts: ms(&t[1]), px: f(&t[3]), qty: f(&t[2]).abs(), buy: f(&t[2]) > 0.0 }); }
        },
        lists: &[("https://api-pub.bitfinex.com/v2/tickers?symbols=ALL", None)],
        syms: |v| a(v).iter().filter(|x| f(&x[7]) > 0.0).filter_map(|x| { let n = x[0].as_str()?.strip_prefix('t')?.to_string(); let (t, l) = five(f(&x[7])); sym(n.clone(), n.replace("F0:USTF0", "/USDT perpetual"), t, l) }).collect(),
        page: 5000, reach: 0, bars: |x, day, t0, t1| (format!("https://api-pub.bitfinex.com/v2/candles/trade:{}:t{x}/hist?start={t0}&end={}&limit=5000&sort=1", if day { "1D" } else { "1m" }, t1 - 1), None),
        candles: |v| rows(v, 0, [1, 3, 4, 2, 5], 1), snap: None, depth: 0,
    },
    Ex {
        id: "DERIBIT", name: "Deribit", ws: "wss://www.deribit.com/ws/api/v2",
        sub: |x, on| vec![json!({"jsonrpc": "2.0", "id": 1, "method": if on { "public/subscribe" } else { "public/unsubscribe" }, "params": {"channels": [format!("book.{x}.100ms"), format!("trades.{x}.100ms")]}})], ping: (25, r#"{"jsonrpc":"2.0","id":2,"method":"public/test","params":{}}"#),
        read: |v, _, o| {
            let (c, d) = (v["params"]["channel"].as_str().unwrap_or(""), &v["params"]["data"]);
            if c.starts_with("book.") {
                let side = |k: &str| -> Levels { a(&d[k]).iter().map(|l| (f(&l[1]), if l[0] == "delete" { 0.0 } else { f(&l[2]) })).collect() };
                let (sym, ts, bids, asks) = (s(&d["instrument_name"]), ms(&d["timestamp"]), side("bids"), side("asks"));
                o.push(if d["type"] == "snapshot" { Msg::Book { sym, ts, bids, asks } } else { Msg::Change { sym, ts, bids, asks, seq: None } });
            } else if c.starts_with("trades.") { o.extend(a(d).iter().map(|t| Msg::Trade { sym: s(&t["instrument_name"]), ts: ms(&t["timestamp"]), px: f(&t["price"]), qty: f(&t["amount"]), buy: t["direction"] == "buy" })); }
            if let Some(e) = v["error"]["message"].as_str() { o.push(Msg::Fault(e.into())); }
        },
        lists: &[("https://www.deribit.com/api/v2/public/get_instruments?currency=any&kind=future", None), ("https://www.deribit.com/api/v2/public/get_instruments?currency=any&kind=spot", None)],
        syms: |v| a(&v["result"]).iter().filter(|x| x["is_active"] == true).filter_map(|x| sym(s(&x["instrument_name"]), format!("{}/{} {}", s(&x["base_currency"]), s(&x["quote_currency"]), s(&x["settlement_period"])), f(&x["tick_size"]), f(if x["contract_size"].is_null() { &x["min_trade_amount"] } else { &x["contract_size"] }))).collect(),
        page: 5000, reach: 0, bars: |x, day, t0, t1| (format!("https://www.deribit.com/api/v2/public/get_tradingview_chart_data?instrument_name={x}&start_timestamp={t0}&end_timestamp={}&resolution={}", t1 - 1, if day { "1D" } else { "1" }), None),
        candles: |v| { let r = &v["result"]; let g = |k: &str, i: usize| f(&r[k][i]); (0..a(&r["ticks"]).len()).map(|i| Candle { t: g("ticks", i) as i64, o: g("open", i), h: g("high", i), l: g("low", i), c: g("close", i), v: g("volume", i), buy: None, n: 0 }).collect() }, snap: None, depth: 0,
    },
    Ex {
        id: "KUCOIN", name: "KuCoin", ws: "https://api.kucoin.com/api/v1/bullet-public",
        sub: |x, on| ["/spotMarket/level2Depth50:", "/market/match:"].iter().map(|t| json!({"id": "1", "type": if on { "subscribe" } else { "unsubscribe" }, "topic": format!("{t}{x}"), "response": false})).collect(), ping: (17, r#"{"id":"2","type":"ping"}"#),
        read: |v, _, o| {
            let (Some((t, x)), d) = (v["topic"].as_str().and_then(|t| t.split_once(':')), &v["data"]) else { return };
            if t == "/spotMarket/level2Depth50" { o.push(Msg::Book { sym: x.into(), ts: ms(&d["timestamp"]), bids: pairs(&d["bids"]), asks: pairs(&d["asks"]) }); } else if t == "/market/match" { o.push(Msg::Trade { sym: x.into(), ts: u(&d["time"]) as i64, px: f(&d["price"]), qty: f(&d["size"]), buy: d["side"] == "buy" }); }
        },
        lists: &[("https://api.kucoin.com/api/v2/symbols", None)],
        syms: |v| a(&v["data"]).iter().filter(|x| x["enableTrading"] == true).filter_map(|x| sym(s(&x["symbol"]), format!("{}/{}", s(&x["baseCurrency"]), s(&x["quoteCurrency"])), f(&x["priceIncrement"]), f(&x["baseIncrement"]))).collect(),
        page: 1500, reach: 0, bars: |x, day, t0, t1| (format!("https://api.kucoin.com/api/v1/market/candles?type={}&symbol={x}&startAt={}&endAt={}", if day { "1day" } else { "1min" }, t0 / 1000, t1 / 1000), None),
        candles: |v| rows(&v["data"], 0, [1, 3, 4, 2, 5], 1000), snap: None, depth: 0,
    },
    Ex {
        id: "GATE", name: "Gate", ws: "wss://api.gateio.ws/ws/v4/",
        sub: |x, on| { let e = if on { "subscribe" } else { "unsubscribe" }; let t = crate::now() / 1_000_000_000; vec![json!({"time": t, "channel": "spot.order_book", "event": e, "payload": [x, "100", "100ms"]}), json!({"time": t, "channel": "spot.trades", "event": e, "payload": [x]})] }, ping: (18, r#"{"time":1,"channel":"spot.ping"}"#),
        read: |v, _, o| {
            let r = &v["result"];
            if v["event"] == "update" {
                if v["channel"] == "spot.order_book" { o.push(Msg::Book { sym: s(&r["s"]), ts: ms(&r["t"]), bids: pairs(&r["bids"]), asks: pairs(&r["asks"]) }); }
                if v["channel"] == "spot.trades" { o.push(Msg::Trade { sym: s(&r["currency_pair"]), ts: ms(&r["create_time_ms"]), px: f(&r["price"]), qty: f(&r["amount"]), buy: r["side"] == "buy" }); }
            }
            if let Some(e) = v["error"]["message"].as_str() { o.push(Msg::Fault(e.into())); }
        },
        lists: &[("https://api.gateio.ws/api/v4/spot/currency_pairs", None)],
        syms: |v| a(v).iter().filter(|x| x["trade_status"] == "tradable").filter_map(|x| sym(s(&x["id"]), format!("{}/{}", s(&x["base"]), s(&x["quote"])), dec(&x["precision"]), dec(&x["amount_precision"]))).collect(),
        page: 900, reach: 9900, bars: |x, day, t0, t1| (format!("https://api.gateio.ws/api/v4/spot/candlesticks?currency_pair={x}&interval={}&from={}&to={}", if day { "1d" } else { "1m" }, t0 / 1000, t1 / 1000 - 1), None),
        candles: |v| rows(v, 0, [5, 3, 4, 2, 6], 1000), snap: None, depth: 0,
    },
    Ex {
        id: "BITGET", name: "Bitget Futures", ws: "wss://ws.bitget.com/v2/ws/public",
        sub: |x, on| vec![json!({"op": if on { "subscribe" } else { "unsubscribe" }, "args": [{"instType": "USDT-FUTURES", "channel": "books", "instId": x}, {"instType": "USDT-FUTURES", "channel": "trade", "instId": x}]})], ping: (25, "ping"), read: okx_read,
        lists: &[("https://api.bitget.com/api/v2/mix/market/contracts?productType=USDT-FUTURES", None)],
        syms: |v| a(&v["data"]).iter().filter(|x| x["symbolStatus"] == "normal").filter_map(|x| sym(s(&x["symbol"]), format!("{}/{} perpetual", s(&x["baseCoin"]), s(&x["quoteCoin"])), dec(&x["pricePlace"]) * f(&x["priceEndStep"]).max(1.0), f(&x["sizeMultiplier"]))).collect(),
        page: 200, reach: 0, bars: |x, day, t0, t1| (format!("https://api.bitget.com/api/v2/mix/market/history-candles?symbol={x}&productType=USDT-FUTURES&granularity={}&startTime={t0}&endTime={t1}&limit=200", if day { "1Dutc" } else { "1m" }), None),
        candles: |v| rows(&v["data"], 0, [1, 2, 3, 4, 5], 1), snap: None, depth: 0,
    },
    Ex {
        id: "MEXC", name: "MEXC Futures", ws: "wss://contract.mexc.com/edge",
        sub: |x, on| ["deal", "depth"].iter().map(|c| json!({"method": format!("{}.{c}", if on { "sub" } else { "unsub" }), "param": {"symbol": x}})).collect(), ping: (15, r#"{"method":"ping"}"#),
        read: |v, _, o| {
            let (x, d) = (s(&v["symbol"]), &v["data"]);
            match v["channel"].as_str() {
                Some("push.depth") => { let n = u(&d["version"]); o.push(Msg::Change { sym: x, ts: ms(&v["ts"]), bids: pairs(&d["bids"]), asks: pairs(&d["asks"]), seq: Some((n, n, n.wrapping_sub(1))) }); }
                Some("push.deal") => for d in if d.is_array() { a(d) } else { std::slice::from_ref(d) } { o.push(Msg::Trade { sym: x.clone(), ts: ms(&d["t"]), px: f(&d["p"]), qty: f(&d["v"]), buy: d["T"] == 1 }); },
                Some("rs.error") => o.push(Msg::Fault(s(d))),
                _ => {}
            }
        },
        lists: &[("https://contract.mexc.com/api/v1/contract/detail", None)],
        syms: |v| a(&v["data"]).iter().filter(|x| x["state"] == 0).filter_map(|x| sym(s(&x["symbol"]), format!("{}, contracts of {} {}", s(&x["displayNameEn"]), x["contractSize"], s(&x["baseCoin"])), f(&x["priceUnit"]), f(&x["volUnit"]).max(1.0))).collect(),
        page: 1900, reach: 0, bars: |x, day, t0, t1| (format!("https://contract.mexc.com/api/v1/contract/kline/{x}?interval={}&start={}&end={}", if day { "Day1" } else { "Min1" }, t0 / 1000, t1 / 1000 - 1), None),
        candles: |v| { let d = &v["data"]; let g = |k: &str, i: usize| f(&d[k][i]); (0..a(&d["time"]).len()).map(|i| Candle { t: g("time", i) as i64 * 1000, o: g("open", i), h: g("high", i), l: g("low", i), c: g("close", i), v: g("vol", i), buy: None, n: 0 }).collect() },
        snap: Some((|x| format!("https://contract.mexc.com/api/v1/contract/depth/{x}"), "version")), depth: 0,
    },
    Ex {
        id: "CRYPTOCOM", name: "Crypto.com", ws: "wss://stream.crypto.com/exchange/v1/market",
        sub: |x, on| vec![json!({"id": 1, "method": if on { "subscribe" } else { "unsubscribe" }, "params": {"channels": [format!("book.{x}.50"), format!("trade.{x}")]}})], ping: (0, ""),
        read: |v, _, o| {
            if v["method"] == "public/heartbeat" { return o.push(Msg::Say(json!({"id": v["id"], "method": "public/respond-heartbeat"}).to_string())); }
            let r = &v["result"];
            let x = s(&r["instrument_name"]);
            if r["channel"] == "book" { for d in a(&r["data"]) { o.push(Msg::Book { sym: x.clone(), ts: ms(&d["t"]), bids: pairs(&d["bids"]), asks: pairs(&d["asks"]) }); } }
            if r["channel"] == "trade" && v["id"] == -1 { o.extend(a(&r["data"]).iter().rev().map(|d| Msg::Trade { sym: x.clone(), ts: ms(&d["t"]), px: f(&d["p"]), qty: f(&d["q"]), buy: d["s"] == "BUY" })); }
            if v["code"].as_i64().is_some_and(|c| c != 0) { o.push(Msg::Fault(s(&v["message"]))); }
        },
        lists: &[("https://api.crypto.com/exchange/v1/public/get-instruments", None)],
        syms: |v| a(&v["result"]["data"]).iter().filter(|x| x["tradable"] == true).filter_map(|x| sym(s(&x["symbol"]), format!("{} {}", s(&x["display_name"]), s(&x["inst_type"]).to_lowercase().replace('_', " ")), f(&x["price_tick_size"]), f(&x["qty_tick_size"]))).collect(),
        page: 300, reach: 0, bars: |x, day, t0, t1| (format!("https://api.crypto.com/exchange/v1/public/get-candlestick?instrument_name={x}&timeframe={}&count=300&start_ts={}&end_ts={t1}", if day { "1D" } else { "1m" }, t0 - 1), None),
        candles: |v| a(&v["result"]["data"]).iter().map(|x| Candle { t: f(&x["t"]) as i64, o: f(&x["o"]), h: f(&x["h"]), l: f(&x["l"]), c: f(&x["c"]), v: f(&x["v"]), buy: None, n: 0 }).collect(), snap: None, depth: 0,
    },
    Ex {
        id: "HYPERLIQUID", name: "Hyperliquid", ws: "wss://api.hyperliquid.xyz/ws",
        sub: |x, on| ["l2Book", "trades"].iter().map(|c| json!({"method": if on { "subscribe" } else { "unsubscribe" }, "subscription": {"type": c, "coin": x}})).collect(), ping: (40, r#"{"method":"ping"}"#),
        read: |v, _, o| {
            let d = &v["data"];
            match v["channel"].as_str() {
                Some("l2Book") => o.push(Msg::Book { sym: s(&d["coin"]), ts: ms(&d["time"]), bids: named(&d["levels"][0], "px", "sz"), asks: named(&d["levels"][1], "px", "sz") }),
                Some("trades") => o.extend(a(d).iter().map(|t| Msg::Trade { sym: s(&t["coin"]), ts: ms(&t["time"]), px: f(&t["px"]), qty: f(&t["sz"]), buy: t["side"] == "B" })),
                Some("error") => o.push(Msg::Fault(s(d))),
                _ => {}
            }
        },
        lists: &[("https://api.hyperliquid.xyz/info", Some(r#"{"type":"metaAndAssetCtxs"}"#)), ("https://api.hyperliquid.xyz/info", Some(r#"{"type":"metaAndAssetCtxs","dex":"xyz"}"#))],
        syms: |v| a(&v[0]["universe"]).iter().zip(a(&v[1])).filter(|(x, c)| x["isDelisted"] != true && f(&c["markPx"]) > 0.0).filter_map(|(x, c)| {
            let (places, px) = (f(&x["szDecimals"]) as i32, f(&c["markPx"]));
            sym(s(&x["name"]), format!("{} perpetual", s(&x["name"]).replace("xyz:", "")), five(px).0.max(10f64.powi(places - 6)).min(1.0), 10f64.powi(-places))
        }).collect(),
        page: 4000, reach: 0, bars: |x, day, t0, t1| ("https://api.hyperliquid.xyz/info".into(), Some(json!({"type": "candleSnapshot", "req": {"coin": x, "interval": if day { "1d" } else { "1m" }, "startTime": t0, "endTime": t1 - 1}}).to_string())),
        candles: |v| a(v).iter().map(|x| Candle { t: f(&x["t"]) as i64, o: f(&x["o"]), h: f(&x["h"]), l: f(&x["l"]), c: f(&x["c"]), v: f(&x["v"]), buy: None, n: f(&x["n"]) as u32 }).collect(), snap: None, depth: 0,
    },
    Ex {
        id: "DYDX", name: "dYdX", ws: "wss://indexer.dydx.trade/v4/ws",
        sub: |x, on| ["v4_orderbook", "v4_trades"].iter().map(|c| json!({"type": if on { "subscribe" } else { "unsubscribe" }, "channel": c, "id": x})).collect(), ping: (0, ""),
        read: |v, _, o| {
            let (x, c) = (s(&v["id"]), &v["contents"]);
            match (v["type"].as_str(), v["channel"].as_str()) {
                (Some("subscribed"), Some("v4_orderbook")) => o.push(Msg::Book { sym: x, ts: 0, bids: named(&c["bids"], "price", "size"), asks: named(&c["asks"], "price", "size") }),
                (Some("channel_data"), Some("v4_orderbook")) => o.push(Msg::Change { sym: x, ts: 0, bids: pairs(&c["bids"]), asks: pairs(&c["asks"]), seq: None }),
                (Some("channel_data"), Some("v4_trades")) => o.extend(a(&c["trades"]).iter().map(|t| Msg::Trade { sym: x.clone(), ts: iso(&t["createdAt"]), px: f(&t["price"]), qty: f(&t["size"]), buy: t["side"] == "BUY" })),
                (Some("error"), _) => o.push(Msg::Fault(s(&v["message"]))),
                _ => {}
            }
        },
        lists: &[("https://indexer.dydx.trade/v4/perpetualMarkets", None)],
        syms: |v| v["markets"].as_object().into_iter().flatten().filter(|(_, x)| x["status"] == "ACTIVE").filter_map(|(k, x)| sym(k.clone(), format!("{k} perpetual"), f(&x["tickSize"]), f(&x["stepSize"]))).collect(),
        page: 1000, reach: 0, bars: |x, day, t0, t1| (format!("https://indexer.dydx.trade/v4/candles/perpetualMarkets/{x}?resolution={}&fromISO={}&toISO={}&limit=1000", if day { "1DAY" } else { "1MIN" }, to_iso(t0), to_iso(t1)), None),
        candles: |v| a(&v["candles"]).iter().map(|x| Candle { t: iso(&x["startedAt"]) / 1_000_000, o: f(&x["open"]), h: f(&x["high"]), l: f(&x["low"]), c: f(&x["close"]), v: f(&x["baseTokenVolume"]), buy: None, n: f(&x["trades"]) as u32 }).collect(), snap: None, depth: 0,
    },
    Ex {
        id: "WHITEBIT", name: "WhiteBIT", ws: "wss://api.whitebit.com/ws",
        sub: |x, on| if on { vec![json!({"id": 1, "method": "depth_subscribe", "params": [x, 100, "0", true]}), json!({"id": 2, "method": "trades_subscribe", "params": [x]})] } else { vec![] }, ping: (30, r#"{"id":0,"method":"ping","params":[]}"#),
        read: |v, st, o| {
            let p = &v["params"];
            match v["method"].as_str() {
                Some("depth_update") => {
                    let (sym, bids, asks) = (s(&p[2]), pairs(&p[1]["bids"]), pairs(&p[1]["asks"]));
                    o.push(if p[0] == true { Msg::Book { sym, ts: 0, bids, asks } } else { Msg::Change { sym, ts: 0, bids, asks, seq: None } });
                }
                Some("trades_update") => { let x = s(&p[0]); if a(&p[1]).len() > 20 { return; } o.extend(a(&p[1]).iter().rev().map(|t| Msg::Trade { sym: x.clone(), ts: (f(&t["time"]) * 1e9) as i64, px: f(&t["price"]), qty: f(&t["amount"]), buy: t["type"] == "buy" })); }
                _ => {}
            }
            let _ = st;
            if let Some(e) = v["error"]["message"].as_str() { o.push(Msg::Fault(e.into())); }
        },
        lists: &[("https://whitebit.com/api/v4/public/markets", None)],
        syms: |v| a(v).iter().filter(|x| x["tradesEnabled"] == true).filter_map(|x| sym(s(&x["name"]), format!("{}/{}", s(&x["stock"]), s(&x["money"])), dec(&x["moneyPrec"]), dec(&x["stockPrec"]))).collect(),
        page: 1440, reach: 0, bars: |x, day, t0, t1| (format!("https://whitebit.com/api/v1/public/kline?market={x}&interval={}&start={}&end={}&limit=1440", if day { "1d" } else { "1m" }, t0 / 1000, t1 / 1000 - 1), None),
        candles: |v| rows(&v["result"], 0, [1, 3, 4, 2, 5], 1000), snap: None, depth: 100,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn read(id: &str, t: &str) -> Vec<Msg> {
        let e = EX.iter().find(|e| e.id == id).unwrap();
        let (mut st, mut o) = (Chans::new(), vec![]);
        for l in t.lines() { (e.read)(&serde_json::from_str(l).unwrap(), &mut st, &mut o); }
        o
    }
    #[test]
    fn times_and_steps() {
        assert_eq!(iso(&json!("2026-12-22T06:28:49.123456Z")), 1_797_920_929_123_456_000);
        assert_eq!((iso(&json!("1970-01-02T00:00:00Z")), iso(&json!(null))), (86_400_000_000_000, 0));
        assert_eq!(to_iso(1_797_920_929_000), "2026-12-22T06:28:49Z");
        assert_eq!((five(44_967.0).0, five(2_512.3).0.to_string()), (1.0, "0.1".into()));
    }
    #[test]
    fn ids_are_unique_and_plain() {
        for (i, e) in EX.iter().enumerate() { assert!(e.id.bytes().all(|b| b.is_ascii_uppercase()) && !EX[..i].iter().any(|x| x.id == e.id)); }
    }
    #[test]
    fn messages_of_the_two_book_styles() {
        assert_eq!(read("BINANCE", r#"{"stream":"btcusdt@depth","data":{"e":"depthUpdate","E":5,"s":"BTCUSDT","U":7,"u":9,"b":[["1.5","2"]],"a":[]}}"#), [Msg::Change { sym: "BTCUSDT".into(), ts: 5_000_000, bids: vec![(1.5, 2.0)], asks: vec![], seq: Some((7, 9, 6)) }]);
        assert_eq!(read("BINANCEF", r#"{"data":{"e":"depthUpdate","E":5,"s":"BTCUSDT","U":7,"u":9,"pu":3,"b":[],"a":[]}}"#), [Msg::Change { sym: "BTCUSDT".into(), ts: 5_000_000, bids: vec![], asks: vec![], seq: Some((7, 9, 3)) }]);
        let v = read("BITFINEX", "{\"event\":\"subscribed\",\"channel\":\"book\",\"chanId\":12,\"symbol\":\"tBTCUSD\"}\n[12,[[100,2,1.5],[101,1,-2]]]\n[12,[100,0,1]]\n[12,\"hb\"]\n[13,[1,1,1]]");
        assert_eq!(v, [Msg::Book { sym: "BTCUSD".into(), ts: 0, bids: vec![(100.0, 1.5)], asks: vec![(101.0, 2.0)] }, Msg::Change { sym: "BTCUSD".into(), ts: 0, bids: vec![(100.0, 0.0)], asks: vec![], seq: None }]);
    }
    #[test]
    fn closed_positions_have_the_side_of_the_closing_order() {
        let c = |sym: &str, ts, px, qty, buy| [Msg::Closed { sym: sym.into(), ts, px, qty, buy }];
        assert_eq!(read("BINANCEF", r#"{"stream":"btcusdt@forceOrder","data":{"e":"forceOrder","E":9,"o":{"s":"BTCUSDT","S":"SELL","o":"LIMIT","f":"IOC","q":"0.014","p":"9910","ap":"9912","X":"FILLED","l":"0.014","z":"0.014","T":5}}}"#), c("BTCUSDT", 5_000_000, 9912.0, 0.014, false));
        assert_eq!(read("BYBIT", r#"{"topic":"allLiquidation.BTCUSDT","type":"snapshot","ts":6,"data":[{"T":5,"s":"BTCUSDT","S":"Buy","v":"0.2","p":"45000"}]}"#), c("BTCUSDT", 5_000_000, 45_000.0, 0.2, false));
        assert_eq!(read("OKX", r#"{"arg":{"channel":"liquidation-orders","instType":"SWAP"},"data":[{"details":[{"bkLoss":"0","bkPx":"45001","posSide":"short","side":"buy","sz":"13","ts":"5"}],"instId":"BTC-USDT-SWAP","instType":"SWAP"}]}"#), c("BTC-USDT-SWAP", 5_000_000, 45_001.0, 13.0, true));
    }
    #[test]
    fn the_side_of_a_trade_is_the_one_that_did_not_wait() {
        let buy = |id: &str, t: &str| match &read(id, t)[..] { [Msg::Trade { buy, .. }] => *buy, x => panic!("{x:?}") };
        assert!(!buy("BINANCE", r#"{"data":{"e":"trade","T":1,"s":"X","p":"1","q":"1","m":true}}"#));
        assert!(buy("COINBASE", r#"{"type":"match","product_id":"BTC-USD","side":"sell","price":"1","size":"1","time":"2026-12-22T06:28:49Z"}"#));
        assert!(buy("KRAKEN", r#"{"channel":"trade","type":"update","data":[{"symbol":"BTC/USD","side":"buy","price":1,"qty":1,"timestamp":"2026-12-22T06:28:49Z"}]}"#));
        assert!(!buy("OKX", r#"{"arg":{"channel":"trades","instId":"BTC-USDT"},"data":[{"px":"1","sz":"1","side":"sell","ts":"5"}]}"#));
    }
}
