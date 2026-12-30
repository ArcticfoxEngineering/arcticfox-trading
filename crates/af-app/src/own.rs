use crate::data::now;
use crate::desk::{text, waits, NO_ADVICE};
use crate::term::{signed, today, day_text, Graph, Line, Req, View};
use crate::web::{self, key, Doc};
use crate::App;
use af_core::store::{days_from_civil, DAY};
use af_free::ib::{self, Ask};
use std::collections::HashMap;
use std::sync::Mutex;

const MIN: i64 = 60 * 1_000_000_000;
const HOUR: i64 = 60 * MIN;
const MADE_UP: &str = "SAMPLE: every number here is made up. ";
fn put_in(what: &str) -> String { format!("{what} in the file config.toml of the program folder") }

#[derive(Clone, Copy, PartialEq, Debug)]
enum From { Sample, Tradier, Broker, Nobody }
fn from(a: &App, r: &Req) -> From {
    if r.args.iter().any(|x| x == "SAMPLE") { From::Sample } else if key("tradier_key").is_some() || key("tradier_sandbox_key").is_some() { From::Tradier } else if a.set.svc.ice { From::Broker } else { From::Nobody }
}
fn needs(title: &str, cmd: &str) -> View {
    let mut v = View::say(title, format!("Prices of stocks need an account of your own. {cmd} SAMPLE shows this page with made-up numbers.")).cols(&[("", 190), ("", 620)]);
    let l = |a: &str, b: String| Line::new(vec![a.into(), b]);
    v.rows = vec![Line::head("One of these"), l("Tradier", put_in("the access token of your account as tradier_key = \"...\"")), l("", text("tradier_sandbox_key takes that of a test account, whose prices are 15 minutes old.")), l("Interactive Brokers", text("TWS or IB Gateway has to run on this computer with its API allowed.")), l("", text("Then turn on: Global Settings >> Data/Trade Service Settings >> Use My Account At Interactive Brokers.")), Line::head("Overview"), Line::new(vec![text("ACCOUNTS"), text("What this program can use, and what is there")]).go("ACCOUNTS")];
    v
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Quote { sym: String, name: String, last: f64, before: f64, open: f64, high: f64, low: f64, vol: f64, usual: f64, top: f64, low52: f64 }
impl Quote { fn part(&self) -> Option<f64> { (self.before > 0.0 && self.last > 0.0).then(|| (self.last / self.before - 1.0) * 100.0) } }
fn tradier(t: &str) -> Vec<Quote> {
    let Ok(j) = serde_json::from_str::<serde_json::Value>(t) else { return vec![] };
    let q = &j["quotes"]["quote"];
    let v: Vec<&serde_json::Value> = q.as_array().map_or_else(|| if q.is_object() { vec![q] } else { vec![] }, |v| v.iter().collect());
    v.into_iter().filter_map(|x| { let f = |k: &str| x[k].as_f64().unwrap_or(0.0); let s = |k: &str| x[k].as_str().unwrap_or("").to_string(); Some(Quote { sym: x["symbol"].as_str()?.replace('/', "-"), name: s("description"), last: f("last"), before: f("prevclose"), open: f("open"), high: f("high"), low: f("low"), vol: f("volume"), usual: f("average_volume"), top: f("week_52_high"), low52: f("week_52_low") }) }).collect()
}
fn broker(t: &str) -> (Vec<Quote>, bool) {
    let mut late = false;
    let v = t.lines().filter_map(|l| { let w: Vec<&str> = l.split('\t').collect(); let f = |k: usize| w.get(k).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0); late |= f(7) >= 3.0; Some(Quote { sym: w.first()?.to_string(), name: crate::firms::name(w[0]), last: f(1), before: f(2), open: f(3), high: f(4), low: f(5), vol: f(6), ..Default::default() }) }).collect();
    (v, late)
}
fn made_up(syms: &[String]) -> Vec<Quote> {
    syms.iter().map(|s| {
        let h = s.bytes().fold(7u64, |h, b| h.wrapping_mul(1_000_003) ^ b as u64);
        let r = |k: u32| (h.rotate_left(k * 7).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f64 / (1u64 << 24) as f64;
        let (before, move_, usual) = (20.0 + r(1) * 400.0, (r(2) - 0.48) * 0.08, 1e6 + r(3) * 4e7);
        let last = before * (1.0 + move_);
        Quote { sym: s.clone(), name: crate::firms::name(s), last, before, open: before * (1.0 + move_ * 0.3), high: last.max(before) * 1.006, low: last.min(before) * 0.994, vol: usual * (0.4 + r(4) * 2.0), usual, top: last * (1.0 + r(5) * 0.3), low52: last * (0.98 - r(6) * 0.4) }
    }).collect()
}
fn head_of(k: &str) -> String { format!("Authorization: Bearer {k}\r\nAccept: application/json\r\n") }
fn ask_tradier(id: &str, path: &str, age: i64) -> Doc {
    let (host, k) = match key("tradier_key") { Some(k) => ("api", k), None => ("sandbox", key("tradier_sandbox_key").unwrap_or_default()) };
    web::with(&format!("tradier-{host}-{id}.json"), &format!("https://{host}.tradier.com/v1/markets/{path}"), None, head_of(&k), age, 0)
}
fn ask_broker(id: &str, q: Ask, age: i64) -> Doc {
    web::job(&format!("ib-{id}.txt"), "Interactive Brokers", age, 0, 300, move || tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?.block_on(ib::ask(&ib::PORTS, q)))
}
fn prices(f: From, id: &str, syms: &[String]) -> (Vec<Quote>, Vec<Doc>, String) {
    match f {
        From::Sample => (made_up(syms), vec![], text(MADE_UP)),
        From::Tradier => {
            let docs: Vec<Doc> = syms.chunks(100).enumerate().map(|(k, c)| ask_tradier(&format!("{id}-{k}"), &format!("quotes?symbols={}", c.join(",").replace('-', "/").replace('/', "%2F")), 15_000_000_000)).collect();
            (docs.iter().flat_map(|d| tradier(&d.text)).collect(), docs, format!("Source: your account at Tradier{}. ", if key("tradier_key").is_none() { ", test account, 15 minutes old" } else { "" }))
        }
        From::Broker => { let d = ask_broker(id, Ask::Quotes(syms.to_vec()), 30_000_000_000); let (v, late) = broker(&d.text); (v, vec![d], format!("Source: your account at Interactive Brokers{}. ", if late { ", 15 to 20 minutes old" } else { "" })) }
        From::Nobody => (vec![], vec![], String::new()),
    }
}
fn shown(v: &mut View, q: &Quote, name: &str) {
    let p = q.part();
    let n = |x: f64| if x > 0.0 { format!("{x:.2}") } else { String::new() };
    let place = if q.top > q.low52 && q.low52 > 0.0 { format!("{:.0}%", (q.last - q.low52) / (q.top - q.low52) * 100.0) } else { String::new() };
    let go = if crate::firms::known(&q.sym) { format!("COMPANY {}", q.sym) } else { String::new() };
    v.rows.push(Line::new(vec![q.sym.clone(), name.into(), n(q.last), if p.is_some() { signed(q.last - q.before, 2) } else { String::new() }, p.map_or(String::new(), |p| signed(p, 2)), n(q.open), n(q.high), n(q.low), if q.vol > 0.0 { crate::model::vol(q.vol) } else { String::new() }, if q.usual > 0.0 { format!("{:.1}", q.vol / q.usual) } else { String::new() }, place]).sign(3, p.unwrap_or(0.0)).sign(4, p.unwrap_or(0.0)).go(go));
}
const COLS: [(&str, i32); 11] = [("Symbol", 80), ("Name", 270), (">Last", 85), (">Change", 80), (">%", 65), (">Open", 80), (">High", 80), (">Low", 80), (">Volume", 105), (">By Usual", 75), (">In the Year", 90)];
const HOW: &str = "By usual: volume by that of a usual day. In the year: 0% is the low of 52 weeks, 100% the high.";
const BOARD: [(&str, &[(&str, &str)]); 4] = [
    ("Indexes", &[("SPY", "S&P 500"), ("QQQ", "Nasdaq 100"), ("DIA", "Dow Jones"), ("IWM", "Russell 2000"), ("MDY", "Middle companies"), ("VTI", "All of the United States")]),
    ("World", &[("VGK", "Europe"), ("EWG", "Germany"), ("EWU", "Great Britain"), ("EWQ", "France"), ("EWJ", "Japan"), ("FXI", "China, large"), ("EWH", "Hong Kong"), ("INDA", "India"), ("EWY", "Korea"), ("EWT", "Taiwan"), ("EWA", "Australia"), ("EIDO", "Indonesia"), ("EWZ", "Brazil"), ("EWC", "Canada"), ("EEM", "Emerging markets")]),
    ("Sectors", &[("XLK", "Technology"), ("XLC", "Communication"), ("XLY", "Consumer, wishes"), ("XLP", "Consumer, needs"), ("XLF", "Finance"), ("XLV", "Health"), ("XLI", "Industry"), ("XLE", "Energy"), ("XLB", "Materials"), ("XLU", "Utilities"), ("XLRE", "Real estate")]),
    ("Other", &[("TLT", "Long Treasury bonds"), ("HYG", "Bonds with high yield"), ("LQD", "Bonds of good companies"), ("GLD", "Gold"), ("USO", "Oil")]),
];
pub fn stocks(a: &mut App, r: &Req) -> View {
    let f = from(a, r);
    if f == From::Nobody { return needs("Stock Markets", "STOCKS"); }
    let mine: Vec<String> = r.args.iter().filter(|x| *x != "SAMPLE").take(100).cloned().collect();
    let syms: Vec<String> = if mine.is_empty() { BOARD.iter().flat_map(|g| g.1).map(|x| x.0.to_string()).collect() } else { mine.clone() };
    let id = if mine.is_empty() { text("board") } else { mine.join("-").chars().filter(|c| c.is_alphanumeric() || *c == '-').take(60).collect() };
    let (q, docs, src) = prices(f, &id, &syms);
    let docs: Vec<&Doc> = docs.iter().collect();
    let mut v = View::say("Stock Markets", web::credit(&docs, &format!("{src}Funds that follow an index, a country or a sector. STOCKS AAPL MSFT shows stocks. {HOW}"))).cols(&COLS);
    waits(&mut v, &docs, 15);
    let by: HashMap<&str, &Quote> = q.iter().map(|q| (q.sym.as_str(), q)).collect();
    if mine.is_empty() {
        for (g, list) in BOARD { v.rows.push(Line::head(g)); for (s, n) in list { if let Some(q) = by.get(s) { shown(&mut v, q, n); } } }
        let mut s: Vec<(&str, f64)> = BOARD[2].1.iter().filter_map(|x| Some((x.1, by.get(x.0)?.part()?))).collect();
        s.sort_by(|a, b| b.1.total_cmp(&a.1));
        if s.len() > 1 { v.graph = Some(Graph { names: vec![text("Sectors, change in percent")], lines: vec![s.iter().enumerate().map(|(k, x)| (k as f64, x.1)).collect()], bars: true, digits: 2, marks: s.iter().enumerate().map(|(k, x)| (k as f64, x.0.split([',', ' ']).next().unwrap_or("").to_string())).collect(), ..Default::default() }); }
    } else { for s in &mine { if let Some(q) = by.get(s.as_str()) { let n = q.name.clone(); shown(&mut v, q, &n); } } }
    v
}
type By = fn(&Quote) -> Option<f64>;
const LISTS: [(&str, &str, &str, Option<By>); 9] = [
    ("GAINERS", "Largest Gains", "TOP_PERC_GAIN", Some(|q| q.part())),
    ("LOSERS", "Largest Losses", "TOP_PERC_LOSE", Some(|q| q.part().map(|p| -p))),
    ("VOLUME", "Most Traded", "MOST_ACTIVE", Some(|q| (q.vol > 0.0).then_some(q.vol))),
    ("MONEY", "Most Money Moved", "MOST_ACTIVE_USD", Some(|q| (q.vol > 0.0).then_some(q.vol * q.last))),
    ("UNUSUAL", "More Volume Than Usual", "HOT_BY_VOLUME", Some(|q| (q.usual > 0.0).then_some(q.vol / q.usual))),
    ("GAPS", "Opened Far From the Close Before", "HIGH_OPEN_GAP", Some(|q| (q.before > 0.0 && q.open > 0.0).then(|| (q.open / q.before - 1.0).abs()))),
    ("HIGHS", "At the High of 52 Weeks", "HIGH_VS_52W_HL", Some(|q| (q.top > 0.0 && q.high >= q.top * 0.998).then(|| q.last / q.top))),
    ("LOWS", "At the Low of 52 Weeks", "LOW_VS_52W_HL", Some(|q| (q.low52 > 0.0 && q.low > 0.0 && q.low <= q.low52 * 1.002).then(|| q.low52 / q.last))),
    ("HALTED", "Trading Is Stopped", "HALTED", None),
];
pub fn active(a: &mut App, r: &Req) -> View {
    let k = LISTS.iter().position(|l| r.args.iter().any(|x| x == l.0)).unwrap_or(0);
    let (word, title, code, by) = LISTS[k];
    let f = from(a, r);
    if f == From::Nobody { return needs("Stocks on the Move", "ACTIVE"); }
    let all = LISTS.map(|l| l.0).join(", ");
    let (mut q, docs, src) = if f == From::Broker { let d = ask_broker(&format!("scan-{word}"), Ask::Scan("STK", "STK.US.MAJOR", code), 60_000_000_000); let (v, late) = broker(&d.text); (v, vec![d], format!("Source: market scanner of Interactive Brokers{}. ", if late { ", 15 to 20 minutes old" } else { "" })) } else { let (q, d, s) = prices(f, "large", &crate::firms::largest(500)); (q, d, format!("{s}Out of the 500 largest companies. ")) };
    let docs: Vec<&Doc> = docs.iter().collect();
    let mut v = View::say(&format!("Stocks: {title}"), web::credit(&docs, &format!("{src}ACTIVE {all}. {HOW}"))).cols(&COLS);
    waits(&mut v, &docs, 15);
    if f != From::Broker {
        let Some(by) = by else { v.note = format!("Which stocks are stopped is known to Interactive Brokers only. {}", v.note); return v };
        q.retain(|q| by(q).is_some());
        q.sort_by(|a, b| by(b).unwrap_or(0.0).total_cmp(&by(a).unwrap_or(0.0)));
        q.truncate(50);
    }
    for x in &q { let n = if x.name.is_empty() { crate::firms::name(&x.sym) } else { x.name.clone() }; shown(&mut v, x, &n); }
    v
}

#[derive(Clone, Debug, PartialEq)]
struct Opt { name: String, k: f64, call: bool, last: f64, bid: f64, ask: f64, vol: f64, open: f64, iv: f64, day: String }
fn options(t: &str) -> Vec<Opt> {
    let Ok(j) = serde_json::from_str::<serde_json::Value>(t) else { return vec![] };
    j["options"]["option"].as_array().map_or(vec![], |v| v.iter().filter_map(|x| { let f = |k: &str| x[k].as_f64().unwrap_or(0.0); Some(Opt { name: x["symbol"].as_str()?.into(), k: x["strike"].as_f64()?, call: x["option_type"].as_str()? == "call", last: f("last"), bid: f("bid"), ask: f("ask"), vol: f("volume"), open: f("open_interest"), iv: x["greeks"]["mid_iv"].as_f64().unwrap_or(0.0), day: x["expiration_date"].as_str().unwrap_or("").into() }) }).collect())
}
fn days_of(t: &str) -> Vec<String> { serde_json::from_str::<serde_json::Value>(t).ok().map_or(vec![], |j| { let d = &j["expirations"]["date"]; d.as_array().map_or_else(|| d.as_str().map(|s| s.to_string()).into_iter().collect(), |v| v.iter().filter_map(|x| Some(x.as_str()?.to_string())).collect()) }) }
const FLOWS: [(&str, &str, &str); 4] = [("VOLUME", "Most Options Traded", "OPT_VOLUME_MOST_ACTIVE"), ("UNUSUAL", "More Options Than Usual", "HOT_BY_OPT_VOLUME"), ("IMPLIED", "Highest Implied Volatility", "HIGH_OPT_IMP_VOLAT"), ("PUTS", "Many Puts for Each Call", "HIGH_OPT_VOLUME_PUT_CALL_RATIO")];
pub fn flow(a: &mut App, r: &Req) -> View {
    let f = from(a, r);
    if f == From::Nobody { return needs("Options of Stocks", "OPTIONFLOW"); }
    if let Some(s) = r.args.iter().find(|x| crate::firms::known(x) || BOARD.iter().any(|g| g.1.iter().any(|y| y.0 == *x))) {
        let title = format!("Most Traded Options: {s}");
        if f == From::Broker { return View::say(&title, "The options of one stock are read from Tradier only. OPTIONFLOW shows the stocks with the most options traded."); }
        let (o, docs, src) = if f == From::Sample {
            let q = made_up(std::slice::from_ref(s)).remove(0);
            let step = (q.last / 40.0).max(0.5).round();
            let day = day_text(today() + (1 - today()).rem_euclid(7) + 7);
            ((-8..=8).flat_map(|n| [true, false].map(|call| { let k = (q.last / step).round() * step + n as f64 * step; let far = (n as f64).abs(); let p = (if call { q.last - k } else { k - q.last }).max(0.0) + q.last * 0.03 * (-far / 4.0).exp(); Opt { name: String::new(), k, call, last: p, bid: p * 0.98, ask: p * 1.02, vol: (9000.0 * (-far / 3.0).exp() * if call { 1.2 } else { 1.0 }).round(), open: (21000.0 * (-far / 5.0).exp()).round(), iv: 0.25 + far * 0.004, day: day.clone() } })).collect::<Vec<_>>(), vec![], text(MADE_UP))
        } else {
            let e = ask_tradier(&format!("days-{s}"), &format!("options/expirations?symbol={}", s.replace('-', "%2F")), 12 * HOUR);
            let mut docs = vec![];
            let mut o = vec![];
            for d in days_of(&e.text).iter().take(4) { let c = ask_tradier(&format!("chain-{s}-{d}"), &format!("options/chains?symbol={}&expiration={d}&greeks=true", s.replace('-', "%2F")), 5 * MIN); o.extend(options(&c.text)); docs.push(c); }
            docs.push(e);
            (o, docs, text("Source: your account at Tradier; the four next days of expiry. "))
        };
        let docs: Vec<&Doc> = docs.iter().collect();
        let mut v = View::say(&title, web::credit(&docs, &format!("{src}Worth: what was paid for them at the last price. {NO_ADVICE}"))).cols(&[("Expires", 100), (">Strike", 85), ("Kind", 60), (">Last", 80), (">Bid", 80), (">Ask", 80), (">Volume", 90), (">Open", 90), (">By Open", 80), (">Implied", 80), (">Worth", 95)]);
        waits(&mut v, &docs, 60);
        let sum = |call: bool| o.iter().filter(|x| x.call == call).map(|x| x.vol).sum::<f64>();
        let (c, p) = (sum(true), sum(false));
        if c > 0.0 { v.big = format!("{:.2}", p / c); v.sub = format!("puts for each call: {p:.0} puts, {c:.0} calls"); }
        let mut o: Vec<&Opt> = o.iter().filter(|x| x.vol > 0.0).collect();
        o.sort_by(|a, b| b.vol.total_cmp(&a.vol));
        v.rows = o.iter().take(60).map(|x| Line::new(vec![x.day.clone(), format!("{}", x.k), text(if x.call { "Call" } else { "Put" }), format!("{:.2}", x.last), format!("{:.2}", x.bid), format!("{:.2}", x.ask), format!("{:.0}", x.vol), format!("{:.0}", x.open), if x.open > 0.0 { format!("{:.2}", x.vol / x.open) } else { String::new() }, if x.iv > 0.0 { format!("{:.1}%", x.iv * 100.0) } else { String::new() }, crate::model::vol((x.vol * x.last * 100.0).round())]).sign(2, if x.call { 1.0 } else { -1.0 })).collect();
        return v;
    }
    let (word, title, code) = FLOWS.iter().find(|x| r.args.iter().any(|y| y == x.0)).copied().unwrap_or(FLOWS[0]);
    let words = FLOWS.map(|x| x.0).join(", ");
    if f == From::Tradier { return View::say("Options of Stocks", "Tradier has no list of all stocks: write one behind the command, OPTIONFLOW AAPL. With Interactive Brokers all are ranked."); }
    let (q, docs, src) = if f == From::Sample { (made_up(&crate::firms::largest(25)), vec![], text(MADE_UP)) } else { let d = ask_broker(&format!("flow-{word}"), Ask::Scan("STK", "STK.US.MAJOR", code), 60_000_000_000); (broker(&d.text).0, vec![d], text("Source: market scanner of Interactive Brokers, in its order. ")) };
    let docs: Vec<&Doc> = docs.iter().collect();
    let mut v = View::say(&format!("Options of Stocks: {title}"), web::credit(&docs, &format!("{src}The prices are those of the stocks. OPTIONFLOW {words}; OPTIONFLOW AAPL shows the options of one stock."))).cols(&COLS);
    waits(&mut v, &docs, 60);
    for x in &q { shown(&mut v, x, &x.name); }
    v
}

static ARTICLES: Mutex<Vec<(String, String)>> = Mutex::new(vec![]);
fn article_no(from: &str, id: &str) -> usize { let mut v = ARTICLES.lock().unwrap(); let k = (from.to_string(), id.to_string()); v.iter().position(|x| *x == k).unwrap_or_else(|| { v.push(k); v.len() - 1 }) }
fn wire_time(t: &str) -> Option<i64> {
    let (d, c) = t.split_once(' ')?;
    let n = |s: &str| s.split(['-', ':', '.']).map(|x| x.parse::<i64>().unwrap_or(0)).collect::<Vec<_>>();
    let (d, c) = (n(d), n(c));
    Some((days_from_civil(*d.first()?, *d.get(1)? as u32, *d.get(2)? as u32) * 86_400 + c.first()? * 3600 + c.get(1)? * 60 + c.get(2)?) * 1_000_000_000)
}
fn headlines(a: &mut App, r: &Req, title: &str, cmd: &str, from: &'static str, usual: &str) -> View {
    let sample = r.args.iter().any(|x| x == "SAMPLE");
    if !sample && !a.set.svc.ice {
        let mut v = needs(title, cmd);
        v.note = format!("These headlines come through an account at Interactive Brokers. {cmd} SAMPLE shows this page with made-up ones.");
        v.rows.drain(1..3);
        return v;
    }
    let sym = r.args.iter().find(|x| *x != "SAMPLE").cloned().unwrap_or(usual.into());
    let (t, docs) = if sample {
        let (y, m, d) = af_core::store::civil(today());
        ((0..12).map(|k| format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:00.0\tSAMPLE\t{k}\tMade-up headline number {} about {sym}", 20 - k, k * 7 % 60, k + 1)).collect::<Vec<_>>().join("\n"), vec![])
    } else { let d = ask_broker(&format!("wire-{cmd}-{}", sym.replace(|c: char| !c.is_alphanumeric(), "_")), Ask::News(sym.clone(), from), MIN - 1); (d.text.to_string(), vec![d]) };
    let docs: Vec<&Doc> = docs.iter().collect();
    let mut v = View::say(&format!("{title}: {sym}"), web::credit(&docs, &format!("{}Source: the publishers {} through your account at Interactive Brokers. {cmd} AAPL chooses a stock; a line opens the text.", if sample { MADE_UP } else { "" }, from.replace('+', ", ")))).cols(&[("Time", 135), ("Title", 640), ("From", 90)]);
    waits(&mut v, &docs, 60);
    v.rows = t.lines().filter_map(|l| { let w: Vec<&str> = l.split('\t').collect(); let [ts, from, id, title] = w[..] else { return None }; let ts = wire_time(ts)?; let l = Line::new(vec![crate::news::clock(ts, a.set.zone, now()), title.into(), from.into()]); Some(if sample { l } else { l.go(format!("ARTICLE {}", article_no(from, id))) }) }).collect();
    v
}
pub fn wire(a: &mut App, r: &Req) -> View { headlines(a, r, "Headlines", "WIRE", "BRFG+BRFUPDN+DJNL", "SPY") }
pub fn analysts(a: &mut App, r: &Req) -> View { headlines(a, r, "Analysts", "ANALYSTS", "BRFUPDN", "AAPL") }
pub fn article(a: &mut App, r: &Req) -> View {
    let Some((from, id)) = r.args.first().and_then(|x| x.parse::<usize>().ok()).and_then(|k| ARTICLES.lock().unwrap().get(k).cloned()).filter(|_| a.set.svc.ice) else { return View::say("Article", "Open one from the list of WIRE or ANALYSTS.") };
    let d = ask_broker(&format!("article-{}", id.replace(|c: char| !c.is_alphanumeric(), "_")), Ask::Article(from.clone(), id), 365 * DAY);
    let mut v = View::say(&format!("Article: {from}"), web::credit(&[&d], "Through your account at Interactive Brokers, for your own use.")).cols(&[("", 900)]);
    waits(&mut v, &[&d], 3600);
    paragraphs(&mut v, &d.text.replace("</p>", "\n").replace("<br", "\n<br"));
    v
}
fn paragraphs(v: &mut View, t: &str) {
    for p in t.lines() {
        let mut l = String::new();
        for w in web::plain(p).split(' ') { if l.chars().count() + w.chars().count() > 110 { v.rows.push(Line::wide(&l)); l.clear(); } if !l.is_empty() { l.push(' '); } l += w; }
        v.rows.push(Line::wide(&l));
    }
}

const TRACE: [(&str, &str, &str, &str); 4] = [("TREASURY", "Treasury Bonds Traded", "treasuryDailyAggregates", "tradeDate"), ("BREADTH", "Corporate Bonds: How Many Rose", "corporateMarketBreadth", "tradeReportDate"), ("SENTIMENT", "Corporate Bonds: Customers Buying and Selling", "corporateMarketSentiment", "tradeReportDate"), ("VOLUME", "Bonds of Companies and Agencies: Volume", "corporatesAndAgenciesCappedVolume", "tradeReportDate")];
fn table(t: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let row = |l: &str| { let (mut v, mut s, mut q) = (vec![], String::new(), false); for c in l.trim_end().chars() { match c { '"' => q = !q, ',' if !q => v.push(std::mem::take(&mut s)), c => s.push(c) } } v.push(s); v };
    let mut l = t.lines().filter(|l| !l.trim().is_empty()).map(row);
    (l.next().unwrap_or_default(), l.collect())
}
fn heading(t: &str) -> String { let mut s = String::new(); for (k, c) in t.chars().enumerate() { if k == 0 { s.extend(c.to_uppercase()); } else { if c.is_uppercase() { s.push(' '); } s.push(c); } } s }
pub fn trace(_: &mut App, r: &Req) -> View {
    let sample = r.args.iter().any(|x| x == "SAMPLE");
    let (_, title, set, day) = TRACE.iter().find(|t| r.args.iter().any(|x| x == t.0)).copied().unwrap_or(TRACE[0]);
    let words = TRACE.map(|t| t.0).join(", ");
    let id = key("finra_id").zip(key("finra_secret"));
    let (t, docs) = if sample { (format!("{day},productCategory,yearsToMaturity,dealerCustomerVolume,dealerCustomerCount\n{0},Nominal Coupons,<= 2 years,101.5,30211\n{0},Nominal Coupons,> 2 years and <= 3 years,64.2,21010\n{0},Nominal Coupons,> 5 years and <= 7 years,58.8,19555\n{0},Bills,,140.9,12001\n", day_text(today() - 1)), vec![]) } else if let Some((id, secret)) = id {
        let (set, day) = (set.to_string(), day.to_string());
        let d = web::job(&format!("finra-{set}.csv"), "api.finra.org", 6 * HOUR, 0, 1200, move || {
            tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?.block_on(async {
                let mut h = af_free::http::Http::default();
                h.head = format!("Authorization: Basic {}\r\n", base64(format!("{id}:{secret}").as_bytes()));
                let j = h.json("https://ews.fip.finra.org/fip/rest/ews/oauth2/access_token?grant_type=client_credentials", Some("")).await?;
                let t = j["access_token"].as_str().ok_or("FINRA gave no access for this id and secret")?;
                let mut h = af_free::http::Http::default();
                h.head = format!("Authorization: Bearer {t}\r\nAccept: text/plain\r\n");
                let b = h.get(&format!("https://api.finra.org/data/group/fixedIncomeMarket/name/{set}"), Some(&format!(r#"{{"limit":500,"compareFilters":[{{"compareType":"greater","fieldName":"{day}","fieldValue":"{}"}}]}}"#, day_text(today() - 10)))).await?;
                Ok(String::from_utf8_lossy(&b).into_owned())
            })
        });
        (d.text.to_string(), vec![d])
    } else {
        let mut v = View::say("Bonds Traded", "What was traded in bonds is counted by FINRA and given to those with an account of its own for programs. TRACE SAMPLE shows this page with made-up numbers.").cols(&[("", 150), ("", 620)]);
        v.rows = vec![Line::head("What it needs"), Line::new(vec![text("FINRA"), put_in("finra_id = \"...\" and finra_secret = \"...\" of your own access")]), Line::head("Without an account"), Line::new(vec![text("YIELDS US"), text("The yields of Treasury bonds of every day")]).go("YIELDS US"), Line::new(vec![text("BONDLIST"), text("Bonds of companies by yield, through Interactive Brokers")]).go("BONDLIST")];
        return v;
    };
    let docs: Vec<&Doc> = docs.iter().collect();
    let (heads, mut rows) = table(&t);
    let at = heads.iter().position(|h| h == day).unwrap_or(0);
    rows.sort_by(|a, b| b.get(at).cmp(&a.get(at)));
    let number: Vec<bool> = (0..heads.len()).map(|k| !rows.is_empty() && rows.iter().all(|r| r.get(k).is_none_or(|x| x.is_empty() || x.parse::<f64>().is_ok()))).collect();
    let heads: Vec<(String, i32)> = heads.iter().zip(&number).map(|(h, n)| { let h = heading(h); let w = (h.len() as i32 * 8 + 14).clamp(80, 210); (if *n { format!(">{h}") } else { h }, w) }).collect();
    let mut v = View::say(title, web::credit(&docs, &format!("{}Source: FINRA TRACE, for own use that earns no money. TRACE {words}.", if sample { MADE_UP } else { "" }))).cols(&heads.iter().map(|h| (h.0.as_str(), h.1)).collect::<Vec<_>>());
    waits(&mut v, &docs, 3600);
    v.rows = rows.into_iter().take(300).map(Line::new).collect();
    v
}
fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3).flat_map(|c| { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; (0..4).map(move |k| if k > c.len() { '=' } else { A[(n >> (18 - 6 * k) & 63) as usize] as char }) }).collect()
}
const BONDS: [(&str, &str, &str); 4] = [("HIGHYIELD", "Highest Yields", "HIGH_BOND_ASK_YIELD_ALL"), ("LOWYIELD", "Lowest Yields", "LOW_BOND_BID_YIELD_ALL"), ("BIGGEST", "Large Spreads to Treasury Bonds", "HIGH_BOND_SPREAD_ALL"), ("ALL", "All by Number", "BOND_CUSIP_AZ")];
pub fn bond_list(a: &mut App, r: &Req) -> View {
    let sample = r.args.iter().any(|x| x == "SAMPLE");
    let (word, title, code) = BONDS.iter().find(|t| r.args.iter().any(|x| x == t.0)).copied().unwrap_or(BONDS[0]);
    if !sample && !a.set.svc.ice { let mut v = needs("Bonds of Companies", "BONDLIST"); v.note = text("The search for bonds goes through an account at Interactive Brokers. BONDLIST SAMPLE shows this page with made-up names."); v.rows.drain(1..3); return v; }
    let (t, docs) = if sample { ((1..=10).map(|k| format!("MADE UP {k}\tSAMPLE {}.{}% 20{}\tSAMPLE", 4 + k % 5, k * 125 % 1000, 28 + k)).collect::<Vec<_>>().join("\n"), vec![]) } else { let d = ask_broker(&format!("bonds-{word}"), Ask::Scan("BOND", "BOND.US", code), 5 * MIN); (d.text.to_string(), vec![d]) };
    let docs: Vec<&Doc> = docs.iter().collect();
    let mut v = View::say(&format!("Bonds of Companies: {title}"), web::credit(&docs, &format!("{}Source: market scanner of Interactive Brokers, in its order. BONDLIST {}. Prices of bonds need the data of bonds in the account.", if sample { MADE_UP } else { "" }, BONDS.map(|b| b.0).join(", ")))).cols(&[(">Place", 60), ("Company", 160), ("Bond", 300), ("Market", 120)]);
    waits(&mut v, &docs, 300);
    v.rows = t.lines().enumerate().map(|(k, l)| Line::new(std::iter::once((k + 1).to_string()).chain(l.split('\t').map(String::from)).collect())).collect();
    v
}

fn reply(t: &str) -> String {
    let Ok(j) = serde_json::from_str::<serde_json::Value>(t) else { return String::new() };
    let mut s = j["content"].as_array().map_or(String::new(), |v| v.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"));
    match j["stop_reason"].as_str() { Some("refusal") => s += "\nThe AI did not want to answer this.", Some("max_tokens") => s += "\nThe answer was cut off here: it became too long.", _ => {} }
    s
}
pub fn ask_ai(a: &mut App, r: &Req) -> View {
    const COLON: &str = "ASK COT GC: WHAT DO LARGE TRADERS DO? sends the page COT GC with the question.";
    let t = r.text();
    let Some(k) = key("anthropic_key") else {
        let mut v = View::say("Ask an AI", format!("Questions are answered by Claude of Anthropic through a key of your own; each one costs what Anthropic takes for it. {COLON}")).cols(&[("", 190), ("", 620)]);
        v.rows = vec![Line::head("What it needs"), Line::new(vec![text("Anthropic"), put_in("anthropic_key = \"...\"")]), Line::new(vec![text(""), text("ai_model = \"...\" chooses another model than claude-opus-5-6.")])];
        return v;
    };
    if t.trim().is_empty() { return View::say("Ask an AI", format!("Write the question behind the command. {COLON}")); }
    let (page, question) = match t.split_once(':') { Some((p, q)) if crate::link::may(p.trim()) => (Some(p.trim().to_string()), q.trim().to_string()), _ => (None, t.clone()) };
    let id = { use std::hash::{Hash, Hasher}; let mut h = std::collections::hash_map::DefaultHasher::new(); t.hash(&mut h); today().hash(&mut h); format!("ai-{:016x}.json", h.finish()) };
    let shown = page.as_ref().map(|p| { let mut x = crate::term::Pane::default(); x.fill(a, p, r.first && !p.contains("PORTFOLIO")); x.view });
    let mut v = View::say("Ask an AI", "").cols(&[("", 900)]);
    v.rows.push(Line::head(&question));
    let wait = shown.as_ref().is_some_and(|x| x.every == 1 || x.rows.is_empty());
    static ASKED: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);
    { let mut m = ASKED.lock().unwrap(); let m = m.get_or_insert_default(); if r.first { m.insert(id.clone(), false); } if !m.contains_key(&id) { v.note = text("Not asked again by itself: press Enter with this question once more. It costs money."); return v; } }
    if wait { v.note = text("Reading the page that goes along..."); v.live = true; v.every = 1; return v; }
    let mut words = question.clone();
    if let Some(x) = &shown { words = format!("{question}\n\nThe page \"{}\" of the terminal as comma-separated values:\n{}", x.title, crate::link::csv(x).chars().take(24_000).collect::<String>()); }
    let model = key("ai_model").unwrap_or("claude-opus-5-6".into());
    let body = serde_json::json!({ "model": model, "max_tokens": 8000, "system": "You answer questions inside a trading terminal. Be short and plain, no tables and no markdown. Use the numbers that are given and say when they do not answer the question. Give no advice to buy or sell. The question may be in capital letters: that means nothing.", "messages": [{ "role": "user", "content": words }] }).to_string();
    let was = ASKED.lock().unwrap().as_mut().and_then(|m| m.insert(id.clone(), true)).unwrap_or(false);
    let d = web::with(&id, "https://api.anthropic.com/v1/messages", Some(&body), format!("x-api-key: {k}\r\nanthropic-version: 2023-06-01\r\n"), if was { i64::MAX } else { 365 * DAY }, 0);
    paragraphs(&mut v, &reply(&d.text));
    v.note = web::credit(&[&d], &format!("Answered by {model}. An AI can be wrong: check what matters. {NO_ADVICE} Sent to Anthropic: the question{}.", page.map_or(String::new(), |p| format!(" and the page {p}"))));
    waits(&mut v, &[&d], 3600);
    v
}

pub fn accounts(a: &mut App, _: &Req) -> View {
    let mut v = View::say("Your Own Accounts", format!("Keys stand {}. They are never shown, written down elsewhere or sent to anyone but the one they belong to. This program signs up for nothing and orders nothing with them.", put_in("each on a line of its own"))).cols(&[("Account", 180), ("State", 110), ("Name in config.toml", 260), ("What it gives", 420)]);
    let l = |n: &str, on: bool, k: &str, what: &str| Line::new(vec![n.into(), text(if on { "there" } else { "missing" }), k.into(), what.into()]).sign(1, on as u8 as f64);
    let has = |k: &str| key(k).is_some();
    v.rows = vec![
        l("Tradier", has("tradier_key"), "tradier_key", "Stocks and their options"),
        l("Tradier, test account", has("tradier_sandbox_key"), "tradier_sandbox_key", "The same, 15 minutes old"),
        l("Interactive Brokers", a.set.svc.ice, "none: a check box of the settings", "Stocks, lists, headlines, analysts, bonds, futures of ICE"),
        l("FINRA", has("finra_id") && has("finra_secret"), "finra_id, finra_secret", "What was traded in bonds"),
        l("EIA", has("eia_key"), "eia_key", "Stocks of oil"),
        l("Anthropic", has("anthropic_key"), "anthropic_key, ai_model", "Questions to an AI"),
        Line::head("Pages"),
    ];
    for c in ["STOCKS", "ACTIVE", "OPTIONFLOW", "WIRE", "ANALYSTS", "TRACE", "BONDLIST", "ASK"] { v.rows.push(Line::new(vec![c.into(), String::new(), String::new(), crate::term::command(c).map_or(String::new(), |c| c.text.into())]).go(c)); }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prices_of_tradier_and_the_broker_are_read() {
        let one = r#"{"quotes":{"quote":{"symbol":"BRK/B","description":"Berkshire","last":101.0,"prevclose":100.0,"volume":5,"average_volume":10,"week_52_high":null}}}"#;
        let q = tradier(one);
        assert_eq!((q.len(), q[0].sym.as_str(), q[0].part().map(|p| p.round()), q[0].top), (1, "BRK-B", Some(1.0), 0.0));
        assert_eq!(tradier(r#"{"quotes":{"quote":[{"symbol":"A"},{"symbol":"B"}]}}"#).len(), 2);
        let (q, late) = broker("AAPL\t101.5\t100\t0\t0\t0\t5000\t3");
        assert_eq!((q[0].last, q[0].vol, late), (101.5, 5000.0, true));
    }
    #[test]
    fn options_and_days_are_read() {
        let o = options(r#"{"options":{"option":[{"symbol":"X","strike":100,"option_type":"put","last":1.5,"volume":7,"open_interest":14,"expiration_date":"2027-01-15","greeks":{"mid_iv":0.3}}]}}"#);
        assert_eq!((o[0].call, o[0].vol, o[0].iv, o[0].day.as_str()), (false, 7.0, 0.3, "2027-01-15"));
        assert_eq!((days_of(r#"{"expirations":{"date":["a","b"]}}"#).len(), days_of(r#"{"expirations":{"date":"a"}}"#).len(), days_of(r#"{"expirations":null}"#).len()), (2, 1, 0));
    }
    #[test]
    fn answers_of_the_ai_are_read() {
        assert_eq!(reply(r#"{"content":[{"type":"thinking","thinking":"x"},{"type":"text","text":"Yes."}],"stop_reason":"end_turn"}"#), "Yes.");
        assert!(reply(r#"{"content":[],"stop_reason":"refusal"}"#).contains("did not want"));
    }
    #[test]
    fn small_helpers() {
        assert_eq!((base64(b"a:bc"), base64(b"abc"), heading("tradeReportDate")), ("YTpiYw==".into(), "YWJj".into(), "Trade Report Date".into()));
        assert_eq!(table("a,\"b\"\n1,\"x, y\"\n").1, vec![vec!["1".to_string(), "x, y".into()]]);
        assert_eq!(wire_time("1970-01-02 01:00:05.0"), Some((86_400 + 3605) * 1_000_000_000));
        assert_eq!(made_up(&["A".into()]), made_up(&["A".into()]));
    }
}
