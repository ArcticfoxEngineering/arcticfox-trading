use af_core::feed::MarketDataFeed;
use af_core::types::*;
use af_dtc::DtcClient;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

fn read_nul(s: &mut std::net::TcpStream) -> serde_json::Value {
    let mut b = vec![];
    loop {
        let mut c = [0u8; 1];
        s.read_exact(&mut c).unwrap();
        if c[0] == 0 { return serde_json::from_slice(&b).unwrap(); }
        b.push(c[0]);
    }
}
fn write(s: &mut std::net::TcpStream, v: serde_json::Value) {
    let mut b = v.to_string().into_bytes();
    b.push(0);
    s.write_all(&b).unwrap();
}

#[test]
fn handshake_data_history_and_search() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    let srv = std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut er = [0u8; 16];
        s.read_exact(&mut er).unwrap();
        assert_eq!(u16::from_le_bytes([er[2], er[3]]), 6);
        assert_eq!(i32::from_le_bytes([er[8], er[9], er[10], er[11]]), 2, "asks for JSON");
        let mut r = vec![];
        r.extend_from_slice(&16u16.to_le_bytes());
        r.extend_from_slice(&7u16.to_le_bytes());
        r.extend_from_slice(&8i32.to_le_bytes());
        r.extend_from_slice(&2i32.to_le_bytes());
        r.extend_from_slice(b"DTC\0");
        s.write_all(&r).unwrap();
        let logon = read_nul(&mut s);
        assert_eq!(logon["Type"], 1);
        assert_eq!(logon["Username"], "u");
        write(&mut s, serde_json::json!({"Type": 2, "Result": 1, "ServerName": "TestSrv"}));
        let mut books = 0;
        loop {
            let m = read_nul(&mut s);
            match m["Type"].as_i64().unwrap() {
                506 => {
                    write(&mut s, serde_json::json!({"Type": 507, "RequestID": m["RequestID"], "Symbol": "ES", "MinPriceIncrement": 0.25, "IsFinalMessage": 1}));
                }
                101 => {
                    write(&mut s, serde_json::json!({"Type": 107, "SymbolID": m["SymbolID"], "AtBidOrAsk": 2, "Price": 5000.25, "Volume": 3.0, "DateTime": 1.7e9}));
                    write(&mut s, serde_json::json!({"Type": 108, "SymbolID": m["SymbolID"], "BidPrice": 5000.0, "BidQuantity": 10.0, "AskPrice": 5000.25, "AskQuantity": 12.0, "DateTime": 1700000000}));
                    write(&mut s, serde_json::json!({"Type": 106, "SymbolID": m["SymbolID"], "Side": 1, "Price": 4999.75, "Quantity": 40.0, "UpdateType": 1, "DateTime": 1.7e9}));
                    write(&mut s, serde_json::json!({"Type": 106, "SymbolID": m["SymbolID"], "Side": 1, "Price": 4999.75, "Quantity": 0.0, "UpdateType": 2, "DateTime": 1.7e9}));
                    write(&mut s, serde_json::json!({"Type": 122, "SymbolID": m["SymbolID"], "Side": 2, "Price": 5000.25, "Quantity": 7, "Level": 1, "IsFirstMessageInBatch": 1, "IsLastMessageInBatch": 0, "DateTime": 0}));
                    write(&mut s, serde_json::json!({"Type": 140, "SymbolID": m["SymbolID"], "Side": 2, "Price": 5000.25, "Quantity": 9, "UpdateType": 1, "DateTime": 1700000000500i64}));
                }
                102 => {
                    assert_eq!(m["RequestAction"], if books == 0 { 1 } else { 3 });
                    books += 1;
                    let (side, px, qty) = if books == 1 { (0, 0.0, 0) } else { (1, 4999.0, 55) };
                    write(&mut s, serde_json::json!({"Type": 122, "SymbolID": m["SymbolID"], "Side": side, "Price": px, "Quantity": qty, "Level": 1, "IsFirstMessageInBatch": 1, "IsLastMessageInBatch": 1, "DateTime": 0}));
                }
                800 => {
                    let id = m["RequestID"].clone();
                    write(&mut s, serde_json::json!({"Type": 801, "RequestID": id, "NoRecordsToReturn": 0}));
                    write(&mut s, serde_json::json!({"Type": 803, "RequestID": id, "StartDateTime": 1700000000, "OpenPrice": 5000.0, "HighPrice": 5001.0, "LowPrice": 4999.0, "LastPrice": 5000.5, "Volume": 100.0, "NumTrades": 7, "BidVolume": 40.0, "AskVolume": 60.0, "IsFinalRecord": 0}));
                    write(&mut s, serde_json::json!({"Type": 803, "RequestID": id, "StartDateTime": 1700000060, "OpenPrice": 5000.5, "HighPrice": 5002.0, "LowPrice": 5000.0, "LastPrice": 5001.0, "Volume": 50.0, "NumTrades": 3, "BidVolume": 20.0, "AskVolume": 30.0, "IsFinalRecord": 1}));
                }
                508 => {
                    write(&mut s, serde_json::json!({"Type": 507, "RequestID": m["RequestID"], "Symbol": "ESZ26.CME", "Exchange": "CME", "Description": "E-mini S&P", "MinPriceIncrement": 0.25, "CurrencyValuePerIncrement": 12.5, "IsFinalMessage": 1}));
                }
                _ => {}
            }
        }
    });
    let c = DtcClient::connect(&addr, "u", "p", Duration::from_secs(3)).unwrap();
    assert_eq!(c.server, "TestSrv");
    let mut f = c.feed();
    let mut rx = f.events().unwrap();
    f.subscribe(&"ES".to_string(), true).unwrap();
    f.request_history(&"ES".to_string(), Hist::M1, 1_700_000_000_000_000_000, 0).unwrap();
    let mut got = vec![];
    let end = std::time::Instant::now() + Duration::from_secs(4);
    while std::time::Instant::now() < end && !got.iter().any(|e| matches!(e, MdEvent::Depth(d) if d.qty == 55)) {
        while let Ok(e) = rx.try_recv() { got.push(e); }
        std::thread::sleep(Duration::from_millis(10));
    }
    let trade = got.iter().find_map(|e| if let MdEvent::Trade(t) = e { Some(t.clone()) } else { None }).expect("trade");
    assert_eq!((trade.px, trade.qty, trade.aggressor), (20001, 3, Side::Buy));
    let bbo = got.iter().find_map(|e| if let MdEvent::Bbo(t) = e { Some(t.clone()) } else { None }).expect("bbo");
    assert_eq!((bbo.bid, bbo.ask, bbo.bid_qty), (20000, 20001, 10));
    let depth: Vec<_> = got.iter().filter_map(|e| if let MdEvent::Depth(d) = e { Some(d.clone()) } else { None }).collect();
    assert_eq!((depth[0].px, depth[0].qty, depth[0].side), (19999, 40, Side::Buy));
    assert_eq!(depth[1].qty, 0, "delete level is qty 0");
    assert!(depth[2].ts > 1_700_000_000_000_000_000 && depth[2].qty == 7);
    assert_eq!((depth[3].ts, depth[3].qty, depth[3].side), (1_700_000_000_500_000_000, 9, Side::Sell));
    assert!(depth.last().is_some_and(|d| (d.px, d.qty) == (19996, 55)) && depth.iter().all(|d| d.px > 0), "the book that came at the second time");
    let bars = got.iter().find_map(|e| if let MdEvent::History { bars: b, .. } = e { Some(b.clone()) } else { None }).expect("history");
    assert_eq!(bars.len(), 2);
    assert_eq!((bars[0].o, bars[0].h, bars[0].vol, bars[0].ask_vol), (20000, 20004, 100, 60));
    c.search("ES");
    let t0 = std::time::Instant::now();
    loop {
        let (r, done) = c.found();
        if done { assert_eq!(r[0].symbol, "ESZ26.CME"); assert_eq!(r[0].point_value, 50.0); break; }
        assert!(t0.elapsed() < Duration::from_secs(3), "search timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
    c.close();
    drop(srv);
}

#[test]
fn refused_logon_is_an_error_not_a_hang() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut er = [0u8; 16];
        s.read_exact(&mut er).unwrap();
        let mut r = vec![];
        r.extend_from_slice(&16u16.to_le_bytes());
        r.extend_from_slice(&7u16.to_le_bytes());
        r.extend_from_slice(&8i32.to_le_bytes());
        r.extend_from_slice(&2i32.to_le_bytes());
        r.extend_from_slice(b"DTC\0");
        s.write_all(&r).unwrap();
        read_nul(&mut s);
        write(&mut s, serde_json::json!({"Type": 2, "Result": 2, "ResultText": "bad password"}));
    });
    let e = DtcClient::connect(&addr, "u", "x", Duration::from_secs(2)).err().unwrap();
    assert!(e.contains("bad password"), "{e}");
}
