use crate::{bonds, firms, folio, link, own, vols};
use crate::data::now;
use crate::dlg::{strip, Dlg};
use crate::model::{show, vol, SymAlert};
use crate::{desk, futures, App};
use af_core::store::{civil, days_from_civil, DAY};
use af_core::{Hist, Nanos};
use af_ui::ui::{col, Col, Hit, Row, Ui};
use af_ui::gfx::lerp;
use af_ui::{rect, sys, Align, Font, Hwnd, Rect};

const SEC: i64 = 1_000_000_000;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Line {
    pub cells: Vec<String>,
    pub go: String,
    pub tone: Vec<(usize, bool)>,
    pub head: bool,
    pub wide: bool,
}
impl Line {
    pub fn wide(t: &str) -> Line { Line { cells: vec![t.into()], wide: true, ..Default::default() } }
    pub fn new(cells: Vec<String>) -> Line { Line { cells, ..Default::default() } }
    pub fn head(t: &str) -> Line { Line { cells: vec![t.into()], head: true, ..Default::default() } }
    pub fn go(mut self, t: impl Into<String>) -> Line { self.go = t.into(); self }
    pub fn sign(mut self, k: usize, v: f64) -> Line { if v != 0.0 && v.is_finite() { self.tone.push((k, v > 0.0)); } self }
}
#[derive(Default)]
pub struct View {
    pub title: String,
    pub note: String,
    pub cols: Vec<Col>,
    pub rows: Vec<Line>,
    pub live: bool,
    pub every: i64,
    pub big: String,
    pub sub: String,
    pub graph: Option<Graph>,
    pub syms: Vec<String>,
}
#[derive(Default)]
pub struct Graph {
    pub names: Vec<String>,
    pub lines: Vec<Vec<(f64, f64)>>,
    pub bars: bool,
    pub dots: bool,
    pub months: bool,
    pub plain: bool,
    pub marks: Vec<(f64, String)>,
    pub digits: usize,
}
impl View {
    pub fn say(title: &str, note: impl Into<String>) -> View { View { title: title.into(), note: note.into(), ..Default::default() } }
    pub fn again(mut self, yes: bool) -> View { self.live = yes; self }
    pub fn cols(mut self, v: &[(&str, i32)]) -> View {
        self.cols = v.iter().map(|(n, w)| match n.strip_prefix('>') { Some(n) => col(n, *w, Align::Right), None => col(n, *w, Align::Left) }).collect();
        self
    }
}

pub struct Req {
    pub sym: String,
    pub args: Vec<String>,
    pub first: bool,
}
impl Req {
    pub fn text(&self) -> String { self.args.join(" ") }
}

pub struct Cmd {
    pub names: &'static str,
    pub sym: bool,
    pub text: &'static str,
    pub example: &'static str,
    pub run: fn(&mut App, &Req) -> View,
}
const fn cmd(names: &'static str, sym: bool, text: &'static str, example: &'static str, run: fn(&mut App, &Req) -> View) -> Cmd { Cmd { names, sym, text, example, run } }
pub const GROUPS: &[(&str, &[Cmd])] = &[
    ("Terminal", &[
        cmd("HOME MENU", false, "Favourites, last commands and all functions", "", home),
        cmd("HELP ?", false, "What a command does and how it is written", "HELP CHART", help),
        cmd("FAV FAVOURITES", false, "Favourites; add or remove a symbol or command", "FAV ADD ES QUOTE", favourites),
        cmd("RECENT HISTORY", false, "Commands entered last", "", recent),
        cmd("PANELS", false, "Number of panels in the display with panels: 1, 2 or 4", "PANELS 4", panels),
        cmd("PICTURE SCREENSHOT", false, "Saves a picture of this window", "", picture),
        cmd("SETTINGS", false, "General Settings of the program", "", settings),
        cmd("NEW", false, "What's New in this version", "", whats_new),
    ]),
    ("Instruments", &[
        cmd("FIND SEARCH", false, "Instruments by name, product or exchange", "FIND GOLD", find),
        cmd("QUOTE", true, "Price, day range and facts of an instrument", "ES QUOTE", quote),
        cmd("TRADES TAPE", true, "Trades as they come, the newest first", "ES TRADES", trades),
        cmd("PRICES DAILY", true, "Daily open, high, low, close and volume of the past", "GC PRICES", prices),
        cmd("CONTRACTS", true, "Contracts of a product with rollover and last day", "CL CONTRACTS", contracts),
        cmd("EXPIRY EXPIRIES", false, "When the front contracts of all products roll over", "EXPIRY", expiry),
    ]),
    ("Charts and Trading", &[
        cmd("CHART GRAPH", true, "Opens a chart: 5M, 30S, 1H, D, W, MO, 100T, 1000V, 8R", "ES CHART 5M", chart),
        cmd("ADD INDICATOR", false, "Adds an indicator to the chart used last", "ADD RSI", add),
        cmd("TEST BACKTEST", false, "Back test of the trading indicators of the chart used last", "TEST", test),
        cmd("ALERT", true, "Alert when a price is reached", "ES ALERT 6900", alert),
        cmd("ALERTS", false, "Alerts that wait and those that were triggered", "", alerts),
    ]),
    ("Economy and News", &[
        cmd("CALENDAR ECO", false, "Releases with forecast, result and previous value", "CALENDAR TODAY", desk::calendar),
        cmd("RELEASE", false, "One release of this week and what belongs to it", "RELEASE CPI", desk::release),
        cmd("NEWS HEADLINES", false, "Announcements of central banks and statistics offices", "NEWS RATES", desk::news),
        cmd("WATCH", false, "Alerts when a word is in the news", "WATCH ADD INFLATION", desk::watch),
        cmd("FED FOMC", false, "Federal Reserve: rates, meetings, announcements", "", desk::fed),
        cmd("ECB", false, "European Central Bank: rates, meetings, announcements", "", desk::ecb),
        cmd("BOJ", false, "Bank of Japan: announcements", "", desk::boj),
        cmd("RATES ODDS", false, "Chances of the next Fed decisions out of futures", "", desk::rates),
        cmd("INFLATION CPI PPI PCE", false, "Consumer and producer prices of the United States", "", desk::inflation),
        cmd("TAYLOR", false, "Policy rate by the Taylor rule", "TAYLOR 0.5 2 4.2", desk::taylor),
    ]),
    ("Markets", &[
        cmd("WORLD BOARD", false, "Futures of the world by group", "", desk::world),
        cmd("ENERGY", false, "Energy futures, refining margin and stocks", "", desk::energy),
        cmd("METALS AGRICULTURE", false, "Metals and agriculture", "", desk::metals),
        cmd("CURRENCIES FX", false, "Currency futures and reference rates of the ECB", "", desk::currencies),
        cmd("MOVERS", false, "Biggest movers of all products", "", desk::movers),
        cmd("COT TRADERS", false, "Positions of large traders by the CFTC", "COT GC", desk::cot),
        cmd("CURVE", true, "Prices of all months of a product", "CL CURVE", desk::curve),
        cmd("FORWARD", false, "Forward exchange rates out of futures", "", desk::forward),
        cmd("FAIR", false, "Fair value of index futures", "FAIR ES 1.3", desk::fair),
        cmd("CORR CORRELATION", false, "Correlation of products", "CORR ES NQ GC 90", desk::correlations),
        cmd("SEASON SEASONAL", true, "Average change of each month over the years", "GC SEASON", desk::season),
        cmd("VOLS", false, "Volatility of several products side by side", "VOLS ES NQ GC", vols::compare),
        cmd("SPREAD", false, "Difference or ratio of two products", "SPREAD GC SI RATIO", desk::spread),
    ]),
    ("Rates and Bonds", &[
        cmd("YIELDS", false, "Government yields of the United States, the euro area and Japan", "YIELDS US", bonds::yields),
        cmd("BREAKEVEN", false, "Inflation that the prices of bonds imply", "", bonds::breakeven),
        cmd("BOND", false, "Bond calculator: price, yield, duration", "BOND 4.5 10 98.25", bonds::bond_page),
        cmd("SWAP", false, "Fair rate and worth of a swap, and rates of later years", "SWAP 5 4.2 10", bonds::swap),
        cmd("CREDIT", false, "Chance of failing that a credit spread implies", "CREDIT 120 40 5", bonds::credit),
    ]),
    ("Options", &[
        cmd("OPTIONS CHAIN", true, "Calls and puts by strike", "ES OPTIONS 30", vols::table),
        cmd("VOLATILITY VOL", true, "How much it moved, and what options expect", "ES VOLATILITY", vols::volatility),
        cmd("SKEW", true, "Volatility by strike and by day of expiry", "ES SKEW 30", vols::skew),
        cmd("CHANCE", true, "Chance that a price is reached", "ES CHANCE 7500", vols::chance),
        cmd("PRICER", true, "Calculator for one option", "ES PRICER C 7500 30 18%", vols::pricer),
        cmd("STRATEGY", true, "Several options together: result, risk, limits", "ES STRATEGY +1C7400 -1C7500 30", vols::strategy),
    ]),
    ("Companies of the United States", &[
        cmd("COMPANY", false, "Business, numbers and pages of a company", "COMPANY AAPL", firms::company),
        cmd("FINANCIALS", false, "Profit, balance and cash by year or quarter", "FINANCIALS AAPL QUARTERS", firms::financials),
        cmd("EARNINGS", false, "Results by quarter and when the next ones come", "EARNINGS AAPL", firms::earnings),
        cmd("DIVIDENDS SPLITS", false, "Dividends, splits and purchases of own shares", "DIVIDENDS AAPL", firms::dividends),
        cmd("FILINGS", false, "Documents a company has filed", "FILINGS AAPL 8-K", firms::filings),
        cmd("OWNERS INSIDERS HOLDERS", false, "Large holders and trades of insiders", "OWNERS AAPL", firms::owners),
        cmd("SHORT", false, "Shares sold short", "SHORT AAPL", firms::short),
        cmd("DEBT", false, "When debts are due and what they weigh", "DEBT AAPL", firms::debt),
        cmd("RISK WACC", false, "Cost of capital and danger of failing", "RISK AAPL 1.2 250", firms::risk),
        cmd("COMPARE", false, "Companies side by side", "COMPARE AAPL MSFT GOOGL", firms::compare),
        cmd("SCREEN", false, "Companies chosen by their numbers", "SCREEN REVENUE>5B GROWTH>20", firms::screen),
        cmd("IPO", false, "Companies that go public", "", firms::ipo),
        cmd("MERGERS", false, "Mergers and offers", "", firms::mergers),
    ]),
    ("Portfolio and Excel", &[
        cmd("PORTFOLIO", false, "What you hold, its worth and profit", "PORTFOLIO ADD ES 2 6900", folio::portfolio),
        cmd("PERFORMANCE", false, "What it would have earned in the past", "PERFORMANCE 250", folio::performance),
        cmd("EXPOSURE", false, "Where the risk is, and the loss of a day", "", folio::exposure),
        cmd("SCENARIO", false, "What happens when markets move", "SCENARIO ES -10 CL 20", folio::scenario),
        cmd("MIX", false, "Other shares of the same holdings with less swing", "", folio::mix),
        cmd("HOLDINGNEWS", false, "News of what you hold", "", folio::news),
        cmd("EXCEL", false, "Prices and pages in Excel and other programs", "EXCEL ON", link::excel),
        cmd("EXPORT", false, "Saves the page in use as a workbook", "", export),
    ]),
    ("With Your Own Accounts", &[
        cmd("ACCOUNTS KEYS", false, "Accounts and keys this program can use", "", own::accounts),
        cmd("STOCKS", false, "Indexes, countries and sectors, or stocks", "STOCKS AAPL MSFT", own::stocks),
        cmd("ACTIVE", false, "Stocks on the move, at highs or lows, halted", "ACTIVE GAINERS", own::active),
        cmd("OPTIONFLOW", false, "Options of stocks that are traded most", "OPTIONFLOW AAPL", own::flow),
        cmd("WIRE", false, "Headlines about a stock", "WIRE AAPL", own::wire),
        cmd("ANALYSTS", false, "What analysts say about a stock", "ANALYSTS AAPL", own::analysts),
        cmd("ARTICLE", false, "Text of a headline", "", own::article),
        cmd("TRACE", false, "Bonds that were traded, by FINRA", "TRACE TREASURY", own::trace),
        cmd("BONDLIST", false, "Bonds of companies by yield", "BONDLIST HIGHYIELD", own::bond_list),
        cmd("ASK", false, "A question to an AI, with a page if you like", "ASK COT GC: WHO IS LONG?", own::ask_ai),
    ]),
    ("World", &[
        cmd("COUNTRY", false, "Growth, prices, jobs and debt of a country", "COUNTRY JAPAN", bonds::country),
        cmd("COUNTRIES", false, "Countries side by side", "COUNTRIES DEBT", bonds::countries),
        cmd("PRESS", false, "News of the whole world by words", "PRESS OIL SUPPLY", bonds::press),
    ]),
];
pub fn command(name: &str) -> Option<&'static Cmd> {
    GROUPS.iter().flat_map(|g| g.1).find(|c| c.names.split(' ').any(|n| n == name))
}
fn first(c: &Cmd) -> &'static str { c.names.split(' ').next().unwrap_or("") }

fn parse(line: &str, is_sym: &dyn Fn(&str) -> bool) -> Option<(&'static Cmd, Option<String>, Vec<String>)> {
    let mut w: Vec<String> = line.split_whitespace().map(|s| s.to_uppercase()).collect();
    let at = w.iter().take(2).position(|x| command(x).is_some())?;
    let c = command(&w.remove(at))?;
    let sym = if at == 1 { Some(w.remove(0)) } else if c.sym && w.first().is_some_and(|x| is_sym(x)) { Some(w.remove(0)) } else { None };
    if let (false, Some(s)) = (c.sym, &sym) { w.insert(0, s.clone()); return Some((c, None, w)); }
    Some((c, sym, w))
}
fn period(t: &str) -> Option<(usize, usize, String, usize)> {
    let hist = |k| Some((0, 0, String::new(), k));
    match t { "D" | "DAY" | "DAILY" => return hist(0), "W" | "WEEK" | "WEEKLY" => return hist(1), "MO" | "MONTH" | "MONTHLY" => return hist(2), _ => {} }
    let at = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    let n: i64 = t[..at].parse().ok().filter(|n| (1..=1_000_000).contains(n))?;
    let bars = |ty, set| Some((1, ty, set, 0));
    match &t[at..] {
        "" | "M" | "MIN" => bars(0, format!("0-{n}-0")),
        "S" | "SEC" => bars(0, format!("0-0-{n}")),
        "H" => bars(0, format!("0-{}-0", n * 60)),
        "V" => bars(1, n.to_string()),
        "T" => bars(2, n.to_string()),
        "R" => bars(3, n.to_string()),
        _ => None,
    }
}
pub fn day_text(day: i64) -> String { let (y, m, d) = civil(day); format!("{y:04}-{m:02}-{d:02}") }
pub fn today() -> i64 { now().div_euclid(DAY) }
pub fn big(v: f64) -> String { af_ui::ui::num_text((v * 1000.0).round() / 1000.0) }
pub fn signed(v: f64, digits: usize) -> String { let v = if v.abs() * 10f64.powi(digits as i32) < 0.5 { 0.0 } else { v }; format!("{}{:.digits$}", if v > 0.0 { "+" } else { "" }, v) }

fn list(rows: &mut Vec<Line>, v: &[String]) { rows.extend(v.iter().map(|c| Line::new(vec![c.clone(), String::new()]).go(c.clone()))); }
fn home(a: &mut App, _: &Req) -> View {
    let mut v = View::say("Arcticfox Terminal", "Type a command and press Enter, or double-click a line. The symbol stands before or behind the command.").cols(&[("Command", 170), ("What it does", 430), ("Example", 160)]);
    if !a.set.term_fav.is_empty() { v.rows.push(Line::head("Favourites")); list(&mut v.rows, &a.set.term_fav); }
    if !a.set.term_recent.is_empty() { v.rows.push(Line::head("Last Commands")); let n = a.set.term_recent.len().min(6); list(&mut v.rows, &a.set.term_recent[..n]); }
    for (g, cmds) in GROUPS {
        v.rows.push(Line::head(g));
        v.rows.extend(cmds.iter().filter(|c| first(c) != "HOME").map(|c| Line::new(vec![first(c).into(), c.text.into(), c.example.into()]).go(if matches!(first(c), "PICTURE" | "SETTINGS" | "TEST") || !c.example.is_empty() { format!("HELP {}", first(c)) } else { first(c).into() })));
    }
    v
}
fn help(a: &mut App, r: &Req) -> View {
    let Some(c) = r.args.first().and_then(|n| command(n)) else { return home(a, r) };
    let mut v = View::say(&format!("Help: {}", first(c)), "").cols(&[("", 130), ("", 560)]);
    let mut put = |n: &str, t: String, go: &str| v.rows.push(Line::new(vec![n.into(), t]).go(go));
    put("What it does", c.text.into(), "");
    put("Names", c.names.replace(' ', ", "), "");
    put("Symbol", if c.sym { "Before or behind the command. Without one it takes that of the panel or of the chart used last. ES means the contract most trading is in." } else { "It needs none." }.into(), "");
    put("Example", if c.example.is_empty() { first(c).into() } else { c.example.into() }, if c.example.is_empty() { first(c) } else { c.example });
    v
}
fn favourites(a: &mut App, r: &Req) -> View {
    let t = r.args.get(1..).unwrap_or(&[]).join(" ");
    match r.args.first().map(String::as_str) {
        Some("ADD") if r.first && !t.is_empty() => { if !a.set.term_fav.contains(&t) { a.set.term_fav.push(t); a.save_settings(); } }
        Some("REMOVE" | "DEL") if r.first => { a.set.term_fav.retain(|f| *f != t); a.save_settings(); }
        _ => {}
    }
    let mut v = View::say("Favourites", "FAV ADD ES QUOTE adds one, FAV REMOVE ES QUOTE takes it away. The star does the same with what a panel shows.").cols(&[("Command", 300), ("", 60)]);
    list(&mut v.rows, &a.set.term_fav);
    v
}
fn recent(a: &mut App, _: &Req) -> View {
    let mut v = View::say("Last Commands", "").cols(&[("Command", 300), ("", 60)]);
    list(&mut v.rows, &a.set.term_recent);
    v
}
fn panels(_: &mut App, _: &Req) -> View { View::say("Panels", "PANELS 1, PANELS 2 or PANELS 4, when the display with panels is chosen: Global Settings >> General Settings >> GUI, Terminal Display.") }
fn picture(_: &mut App, _: &Req) -> View { View::say("Picture", "") }
fn export(_: &mut App, _: &Req) -> View { View::say("Export", "Enter EXPORT while a page is in use: it is saved as a workbook in the folder Exports of the data folder.") }
fn settings(a: &mut App, r: &Req) -> View { if r.first { a.cmd(32793); } View::say("Settings", "The settings are open in a window of their own.") }
fn whats_new(a: &mut App, r: &Req) -> View { if r.first { a.cmd(32824); } View::say("What's New", "The list of changes is open in your browser.") }

fn find(a: &mut App, r: &Req) -> View {
    let t = r.text();
    if t.is_empty() { return View::say("Find", "Write what to look for behind the command: FIND GOLD"); }
    if r.first && a.data.conn.is_some() { a.data.search(&t); }
    let mut v = View::say(&format!("Find: {t}"), "").cols(&[("Symbol", 150), ("Exchange", 80), ("Description", 300), (">Tick Size", 75)]);
    let day = today();
    let pages: Vec<&Cmd> = GROUPS.iter().flat_map(|g| g.1).filter(|c| c.text.to_uppercase().contains(&t) || c.names.split(' ').any(|n| t.split(' ').any(|w| w.len() > 2 && n.starts_with(w)))).take(8).collect();
    v.rows.extend(pages.iter().map(|c| Line::new(vec![first(c).into(), "Page".into(), c.text.into()]).go(if c.sym { format!("HELP {}", first(c)) } else { first(c).into() })));
    crate::news::keep(now());
    for n in crate::news::week().0.iter().filter(|n| n.title.to_uppercase().contains(&t)).take(6) { v.rows.push(Line::new(vec![n.cur.clone(), "Release".into(), n.title.clone()]).go(format!("RELEASE {}", n.title.to_uppercase()))); }
    let low = t.to_lowercase();
    for h in crate::web::heads(0).0.iter().filter(|h| h.title.to_lowercase().contains(&low)).take(8) { v.rows.push(Line::new(vec![h.from.into(), "News".into(), h.title.clone()]).go(h.link.clone())); }
    let mine: Vec<_> = a.set.symbols.iter().filter(|s| futures::product(&s.pattern).starts_with(&t) || s.desc.to_uppercase().contains(&t) || futures::alias(&t).is_some_and(|x| x == futures::product(&s.pattern))).collect();
    for s in mine {
        let sym = futures::contracts(&s.pattern, day).remove(0);
        v.rows.push(Line::new(vec![sym.clone(), sym.rsplit_once('-').map_or("", |x| x.1).into(), s.desc.clone(), af_ui::ui::num_text(s.tick)]).go(format!("{sym} QUOTE")));
    }
    let (found, more) = a.data.found();
    for f in found.into_iter().take(400) {
        if v.rows.iter().any(|l| l.cells[0] == f.symbol) { continue; }
        v.rows.push(Line::new(vec![f.symbol.clone(), f.exchange, f.description, af_ui::ui::num_text(f.tick_size)]).go(format!("{} QUOTE", f.symbol)));
    }
    v.live = more;
    v.note = if a.data.conn.is_none() { "Not connected: only the products of the symbol settings are searched.".into() } else if more { "Searching...".into() } else { format!("{} found", v.rows.len()) };
    v
}
pub fn facts(a: &App, sym: &str) -> (f64, usize, String) {
    let h = a.data.hubs.get(sym);
    let s = a.set.symbol(sym);
    let tick = h.map(|h| h.tick).or(s.map(|s| s.tick)).or_else(|| a.data.info(sym).map(|i| i.tick_size)).filter(|t| *t > 0.0).unwrap_or(0.01);
    (tick, s.map_or(crate::model::format_for(tick), |s| s.format), s.map(|s| s.desc.clone()).or_else(|| h.map(|h| h.desc.clone())).unwrap_or_default())
}
pub fn last(a: &App, sym: &str) -> Option<(f64, Option<(f64, f64)>)> {
    let h = a.data.hubs.get(sym)?;
    let l = h.last.as_ref().map(|t| t.px).or(h.close)?;
    let p = h.prev.filter(|p| *p != 0);
    Some((h.px(l), p.map(|p| (h.px(l) - h.px(p), (l - p) as f64 * 100.0 / (p as f64).abs()))))
}
fn offline(a: &App, sym: &str) -> &'static str { if a.data.svc(sym).is_none() { "No connected service has this symbol: connect with F11." } else { "" } }
fn quote(a: &mut App, r: &Req) -> View {
    let s = &r.sym;
    let (tick, f, desc) = facts(a, s);
    let mut v = View::say(&format!("{s}  {desc}"), offline(a, s)).cols(&[("", 150), (">", 150), ("", 200)]);
    (v.live, v.syms) = (true, vec![s.clone()]);
    let p = |x: f64| show(x, f);
    if let Some(h) = a.data.hubs.get(s) {
        let l = last(a, s);
        v.rows.push(Line::new(vec!["Last".into(), l.map_or("-".into(), |l| p(l.0))]));
        if let Some((_, Some((d, pc)))) = l { v.rows.push(Line::new(vec!["Change".into(), format!("{}{}  {}%", if d > 0.0 { "+" } else { "" }, p(d), signed(pc, 2))]).sign(1, d)); }
        for (n, x) in [("Ask", h.ask()), ("Bid", h.bid())] { v.rows.push(Line::new(vec![n.into(), x.map_or("-".into(), |x| format!("{} x {}", p(h.px(x.0)), vol(x.1 as f64 * h.unit)))])); }
        if h.day.4 > 0 { for (n, x) in [("Open", h.day.1), ("High", h.day.2), ("Low", h.day.3)] { v.rows.push(Line::new(vec![n.into(), p(h.px(x))])); } v.rows.push(Line::new(vec!["Volume".into(), vol(h.day.4 as f64 * h.unit)])); }
        if let Some(x) = h.prev { v.rows.push(Line::new(vec!["Close of the day before".into(), p(h.px(x))])); }
        if h.denied { v.note = "The login has no right to the data of this exchange.".into(); }
    }
    v.rows.push(Line::head("Instrument"));
    v.rows.push(Line::new(vec!["Tick size".into(), af_ui::ui::num_text(tick)]));
    if let Some(x) = a.set.symbol(s) { v.rows.push(Line::new(vec!["Value of a tick".into(), af_ui::ui::num_text(x.tick_value)])); }
    if let Some((roll, end)) = futures::dates(s, today()) { v.rows.push(Line::new(vec!["Rollover".into(), day_text(roll), left(roll)])); v.rows.push(Line::new(vec!["Last day, about".into(), day_text(end), left(end)])); }
    v.rows.push(Line::head("More"));
    for c in ["CHART 5M", "CHART D", "PRICES", "TRADES", "CONTRACTS"] { v.rows.push(Line::new(vec![c.into()]).go(format!("{s} {c}"))); }
    v
}
pub fn left(day: i64) -> String { match day - today() { 0 => "today".into(), 1 => "tomorrow".into(), n if n < 0 => format!("{} days ago", -n), n => format!("in {n} days") } }
fn trades(a: &mut App, r: &Req) -> View {
    let (_, f, _) = facts(a, &r.sym);
    let zone = a.set.zone;
    let mut v = View::say(&format!("Trades: {}", r.sym), offline(a, &r.sym)).cols(&[("Time", 110), (">Price", 100), (">Size", 80), ("Side", 60)]);
    (v.live, v.syms) = (true, vec![r.sym.clone()]);
    if let Some(h) = a.data.hubs.get(&r.sym) {
        v.rows = h.tns.iter().rev().take(500).map(|t| {
            let l = t.ts.div_euclid(SEC) + af_chart::time::offset(zone, t.ts);
            Line::new(vec![format!("{:02}:{:02}:{:02}", l.rem_euclid(86_400) / 3600, l.rem_euclid(3600) / 60, l.rem_euclid(60)), show(h.px(t.px), f), vol(t.qty as f64 * h.unit), if t.sell { "Bid" } else { "Ask" }.into()]).sign(3, if t.sell { -1.0 } else { 1.0 })
        }).collect();
        if v.rows.is_empty() && v.note.is_empty() { v.note = "No trade has come since the symbol was opened.".into(); }
    }
    v
}
fn prices(a: &mut App, r: &Req) -> View {
    let (tick, f, desc) = facts(a, &r.sym);
    if r.first { a.data.ask(&r.sym, tick, Hist::D1, now() - 730 * DAY, i64::MAX, false); }
    let bars = af_core::store::daily_load(std::path::Path::new(&a.set.data_dir), &r.sym, tick);
    let mut v = View::say(&format!("Daily prices: {}  {desc}", r.sym), "").cols(&[("Day", 100), (">Open", 90), (">High", 90), (">Low", 90), (">Close", 90), (">Change", 80), (">%", 65), (">Volume", 100)]);
    v.live = a.data.fetches(|s| s == r.sym);
    v.note = if v.live { "Reading the past...".into() } else if bars.is_empty() { let o = offline(a, &r.sym); if o.is_empty() { "There are no daily prices of this symbol." } else { o }.into() } else { format!("{} days", bars.len()) };
    v.rows = daily(&bars, tick, f);
    v
}
fn daily(bars: &[af_core::Bar], tick: f64, f: usize) -> Vec<Line> {
    let p = |x: i64| show(x as f64 * tick, f);
    (0..bars.len()).rev().take(2600).map(|i| {
        let (b, was) = (&bars[i], if i > 0 { bars[i - 1].c } else { 0 });
        let d = if was != 0 { b.c - was } else { 0 };
        Line::new(vec![day_text(b.ts.div_euclid(DAY)), p(b.o), p(b.h), p(b.l), p(b.c), if was != 0 { p(d) } else { String::new() }, if was != 0 { signed(d as f64 * 100.0 / (was as f64).abs(), 2) } else { String::new() }, vol(b.vol as f64)]).sign(5, d as f64).sign(6, d as f64)
    }).collect()
}
fn contracts(a: &mut App, r: &Req) -> View {
    let Some(c) = futures::parse(&r.sym) else { return View::say(&format!("Contracts: {}", r.sym), "This symbol is not a future.") };
    let (root, day) = (c.root.to_string(), today());
    let (_, f, desc) = facts(a, &r.sym);
    let mut v = View::say(&format!("Contracts: {root}  {desc}"), "Days are worked out from the rules of the exchange. The last day is about right only: check it there before delivery.").cols(&[("Contract", 130), (">Last", 95), (">%", 65), (">Volume", 90), ("Rollover", 100), ("Last Day", 100), ("", 130)]);
    let mut all = futures::contracts(&format!("{root}?#-{}", c.ex), day);
    all.sort_by_key(|s| futures::dates(s, day).map(|d| d.0));
    v.live = true;
    v.rows = all.iter().map(|s| {
        let (l, h, d) = (last(a, s), a.data.hubs.get(s), futures::dates(s, day));
        let pc = l.and_then(|l| l.1).map(|x| x.1);
        Line::new(vec![s.clone(), l.map_or(String::new(), |l| show(l.0, f)), pc.map_or(String::new(), |p| signed(p, 2)), h.filter(|h| h.day.4 > 0).map_or(String::new(), |h| vol(h.day.4 as f64)), d.map_or(String::new(), |d| day_text(d.0)), d.map_or(String::new(), |d| day_text(d.1)), d.map_or(String::new(), |d| if d.1 < day { "ended".into() } else { left(d.0) })]).sign(2, pc.unwrap_or(0.0)).go(format!("{s} QUOTE"))
    }).collect();
    v.syms = all.into_iter().filter(|s| futures::dates(s, day).is_none_or(|d| d.1 >= day)).collect();
    v
}
fn expiry(a: &mut App, r: &Req) -> View {
    let (day, t) = (today(), r.text());
    let mut v = View::say("Rollover and last days", "Days are worked out from the rules of the exchanges. Double-click a line for all contracts of the product.").cols(&[("Contract", 130), ("Description", 280), ("Rollover", 100), ("", 110), ("Last Day", 100), ("Next", 130)]);
    let mut all: Vec<(i64, Line)> = a.set.symbols.iter().filter(|s| s.pattern.contains(['?', '#']) && (t.is_empty() || s.pattern.contains(&t) || s.desc.to_uppercase().contains(&t))).filter_map(|s| {
        let c = futures::contracts(&s.pattern, day).remove(0);
        let (roll, end) = futures::dates(&c, day)?;
        Some((roll, Line::new(vec![c.clone(), s.desc.clone(), day_text(roll), left(roll), day_text(end), futures::next_contract(&c).unwrap_or_default()]).go(format!("{c} CONTRACTS"))))
    }).collect();
    all.sort_by_key(|x| x.0);
    v.rows = all.into_iter().map(|x| x.1).collect();
    v
}
fn chart(a: &mut App, r: &Req) -> View {
    let t = r.args.first().map_or("", String::as_str);
    let p = if t.is_empty() { None } else { let p = period(t); if p.is_none() { return View::say("Chart", format!("{t} is no bar period. These are: 5M, 30S, 1H, D, W, MO, 100T, 1000V, 8R")); } p };
    if r.first {
        let (tick, _, desc) = facts(a, &r.sym);
        let k = a.open_chart(&r.sym, &desc, if a.set.symbol(&r.sym).is_some() { tick } else { 0.0 }, p.as_ref().map_or(1, |p| p.0));
        if let Some((kind, ty, set, hist)) = p { a.set_period(k, kind, ty, &set, hist); }
    }
    View::say(&format!("Chart: {} {t}", r.sym), "The chart is open in the main window.")
}
fn add(a: &mut App, r: &Req) -> View {
    let t = r.text();
    if t.is_empty() { return View::say("Add an indicator", "Write its name behind the command: ADD BOLLINGER"); }
    let Some(k) = a.active() else { return View::say("Add an indicator", "Open a chart first.") };
    let name = a.charts[&k].title();
    let mut hits: Vec<(String, String)> = a.lib.defs.iter().filter(|d| !d.broken).filter_map(|d| { let n = d.name.to_uppercase(); (n.contains(&t) || short(&d.name) == t).then(|| (d.id.clone(), d.name.clone())) }).collect();
    hits.sort_by_key(|h| (h.1.to_uppercase() != t && short(&h.1) != t, h.1.len()));
    let exact: Vec<_> = hits.iter().filter(|h| h.1.to_uppercase() == t).collect();
    let one = if exact.len() == 1 { Some(exact[0].clone()) } else if hits.len() == 1 { Some(hits[0].clone()) } else { None };
    if let (true, Some((id, n))) = (r.first, one) {
        return match a.add_study(k, &id) { Some(_) => View::say("Add an indicator", format!("{n} is on {name} now.")), None => View::say("Add an indicator", format!("{n} could not be added.")) };
    }
    let mut v = View::say(&format!("Indicators: {t}"), if hits.is_empty() { "No indicator has this name.".into() } else { format!("Double-click one to add it to {name}") }).cols(&[("Name", 420), ("", 60)]);
    v.rows = hits.into_iter().map(|h| Line::new(vec![h.1.clone()]).go(format!("ADD {}", h.1.to_uppercase()))).collect();
    v
}
pub fn short(n: &str) -> String { let w: Vec<&str> = n.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect(); if w.len() < 2 { n.to_uppercase() } else { w.iter().filter_map(|w| w.chars().next()).collect::<String>().to_uppercase() } }
fn test(a: &mut App, r: &Req) -> View {
    let Some(k) = a.active() else { return View::say("Back test", "Open a chart with trading indicators first.") };
    if r.first { a.backtest(k, false, r.args.first().is_some_and(|x| x == "TICKS")); }
    View::say(&format!("Back test: {}", a.charts.get(&k).map_or(String::new(), |c| c.title())), "The results open in a window of their own. TEST once more stops it, TEST TICKS goes through the single trades.")
}
fn alert(a: &mut App, r: &Req) -> View {
    let (tick, f, _) = facts(a, &r.sym);
    let Some(p) = r.args.first().and_then(|t| t.replace(',', "").parse::<f64>().ok()).filter(|p| p.is_finite()) else { return View::say("Alert", "Write the price behind the command: ES ALERT 6900") };
    if r.first { a.set.alerts.push(SymAlert { symbol: r.sym.clone(), tick, value: p, field: 3, cmp: 4, sound: 1, comment: "Terminal".into(), ..Default::default() }); a.save_settings(); }
    let mut v = alerts(a, r);
    v.note = format!("{} tells you when it reaches {}.", r.sym, show(p, f));
    v
}
fn alerts(a: &mut App, _: &Req) -> View {
    let mut v = View::say("Alerts", "The Alert Manager (Window menu) changes and removes them.").cols(&[("Symbol", 150), ("Value", 90), ("Condition", 160), (">Price", 100), (">Last", 100), ("Triggered", 160)]);
    v.live = true;
    v.rows = a.set.alerts.iter().map(|x| {
        let f = facts(a, &x.symbol).1;
        Line::new(vec![x.symbol.clone(), crate::model::FIELDS[x.field.min(8)].into(), crate::model::CMPS[x.cmp.min(6)].into(), show(x.value, f), last(a, &x.symbol).map_or(String::new(), |l| show(l.0, f)), x.hit.as_ref().map_or("waits".into(), |h| h.0.clone())]).go(format!("{} QUOTE", x.symbol))
    }).collect();
    v
}

pub fn knows(line: &str, a: &App) -> bool { parse(line, &|w| a.is_symbol(w)).is_some() }
pub fn act(a: &mut App, line: &str) -> Option<String> {
    let (c, sym, args) = parse(line, &|w| a.is_symbol(w))?;
    if !matches!(first(c), "CHART" | "ALERT" | "TEST") { return None; }
    let sym = if c.sym { sym.map(|s| a.symbol_named(&s)).or_else(|| a.active().map(|k| a.charts[&k].set.symbol.clone()))? } else { String::new() };
    let v = (c.run)(a, &Req { sym, args, first: true });
    Some(if v.note.is_empty() { v.title } else { v.note })
}

pub const LOOKS: [&str; 4] = ["Trail: Every Answer Opens To The Right", "Panels: One, Two Or Four", "Front Page: Sections And Large Figures", "Release Desk: The Next Number And The Day"];

#[derive(Default)]
pub struct Pane {
    pub line: String,
    pub view: View,
    pub sym: String,
    pub at: Nanos,
    pub sel: Option<usize>,
    back: Vec<String>,
}
pub struct TermUi {
    panes: Vec<Pane>,
    on: usize,
    text: String,
    past: usize,
    desk: crate::desks::Desk,
}
impl Pane {
    pub fn fill(&mut self, a: &mut App, line: &str, first: bool) {
        let p = self;
        let known = |w: &str| a.is_symbol(w);
        let (c, sym, args) = parse(line, &known).unwrap_or_else(|| { let t = line.trim().to_uppercase(); if known(&t) { (command("QUOTE").unwrap(), Some(t), vec![]) } else { (command("FIND").unwrap(), None, t.split_whitespace().map(String::from).collect()) } });
        let sym = if !c.sym { String::new() } else { sym.map(|s| a.symbol_named(&s)).or_else(|| Some(p.sym.clone()).filter(|s| !s.is_empty())).or_else(|| a.active().map(|k| a.charts[&k].set.symbol.clone())).unwrap_or_default() };
        p.view = if c.sym && sym.is_empty() { View::say(self::first(c), "Write a symbol before the command: ES ".to_string() + self::first(c)) } else { (c.run)(a, &Req { sym: sym.clone(), args: args.clone(), first }) };
        if !sym.is_empty() { p.sym = sym.clone(); }
        if args.iter().any(|x| x == "SAMPLE") { p.view.title = format!("SAMPLE, made-up numbers: {}", p.view.title); }
        let line = [sym.as_str(), self::first(c), &args.join(" ")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        if first && p.line != line && !p.line.is_empty() { let old = std::mem::take(&mut p.line); p.back.push(old); }
        if first { p.sel = None; }
        (p.line, p.at) = (line, now());
    }
}
impl TermUi {
    pub fn new(a: &mut App) -> TermUi {
        let mut v = a.set.term_panes.clone();
        v.truncate(match a.set.term_look { 0 => MOST, 1 => 4, _ => 1 });
        if v.is_empty() { v.push("HOME".into()); }
        let mut t = TermUi { panes: v.iter().map(|_| Pane::default()).collect(), on: 0, text: String::new(), past: 0, desk: Default::default() };
        for (k, l) in v.iter().enumerate() { t.on = k; t.fill(a, l, false); }
        if a.set.term_look != 0 { t.on = 0; }
        t
    }
    pub fn symbols(&self) -> Vec<String> { self.panes.iter().flat_map(|p| p.view.syms.clone()).chain(self.desk.symbols()).collect() }
    pub fn live(&self) -> bool { !self.desk.parts.is_empty() || self.panes.iter().any(|p| p.view.live) }
    pub fn stale(&mut self) { for p in self.panes.iter_mut().chain(&mut self.desk.parts) { p.at = 0; } }
    fn fill(&mut self, a: &mut App, line: &str, first: bool) { self.panes[self.on].fill(a, line, first); }
    pub fn enter(&mut self, a: &mut App, w: Hwnd, line: &str) {
        self.past = 0;
        if crate::web::trusted(line.trim()) { return sys::shell("open", line.trim(), ""); }
        let l = line.trim().to_uppercase();
        if l.is_empty() { return; }
        let trail = a.set.term_look == 0;
        if trail && l == "HOME" { self.home(a); return a.release(); }
        if let Some(n) = l.strip_prefix("PANELS ").and_then(|n| n.trim().parse::<usize>().ok()).filter(|_| a.set.term_look == 1) { self.count(a, n); } else if command(&l).is_some_and(|c| first(c) == "PICTURE") { a.save_image(w, "Terminal", true); } else if command(&l).is_some_and(|c| first(c) == "EXPORT") { let t = link::export(a, &self.panes[self.on].view); a.say(t); } else {
            if trail { self.open(); }
            self.fill(a, &l, true);
        }
        let l = if l.starts_with("PANELS") { l } else { self.panes[self.on].line.clone() };
        if !matches!(l.as_str(), "HOME" | "RECENT") { a.set.term_recent.retain(|r| *r != l); a.set.term_recent.insert(0, l); a.set.term_recent.truncate(40); }
        self.keep(a);
        a.release();
        a.term_tick();
    }
    fn home(&mut self, a: &mut App) { self.panes.truncate(1); self.on = 0; self.fill(a, "HOME", false); self.keep(a); }
    fn keep(&self, a: &mut App) { a.set.term_panes = self.panes.iter().map(|p| p.line.clone()).collect(); }
    fn open(&mut self) {
        self.panes.truncate(self.on + 1);
        let sym = self.panes[self.on].sym.clone();
        self.panes.push(Pane { sym, ..Default::default() });
        if self.panes.len() > MOST { self.panes.remove(1); }
        self.on = self.panes.len() - 1;
    }
    fn count(&mut self, a: &mut App, n: usize) {
        let n = match n { 0 | 1 => 1, 2 => 2, _ => 4 };
        if n < self.panes.len() { self.panes.swap(0, self.on); self.panes.truncate(n); self.on = 0; }
        let on = self.on;
        while self.panes.len() < n { self.panes.push(Pane::default()); self.on = self.panes.len() - 1; self.fill(a, "HOME", false); }
        self.on = on;
    }
    pub fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        let trail = a.set.term_look == 0;
        let desk = a.set.term_look >= 2;
        if desk { self.panes.truncate(1); self.on = 0; } else { self.desk = Default::default(); }
        if !trail && !matches!(self.panes.len(), 1 | 2 | 4) { let n = self.panes.len(); self.on = n - 1; self.count(a, if n == 3 { 2 } else { 4 }); }
        for k in 0..self.panes.len() {
            let p = &self.panes[k];
            if p.view.live && now() - p.at >= p.view.every.max(1) * SEC { let (on, l) = (self.on, p.line.clone()); self.on = k; self.fill(a, &l, false); self.on = on; }
        }
        let mut r = u.c.bounds().inset(u.px(10));
        let mut bar = r.top(u.px(30));
        r.top(u.px(8));
        let id = u.id("line");
        if u.m.focus == 0 && !u.inp().press { u.focus(id); }
        let (star, n) = (a.set.term_fav.contains(&self.panes[self.on].line), self.panes.len());
        let mark = if star { "\u{2605}" } else { "\u{2606}" };
        let names: Vec<(&str, bool)> = if trail || desk { vec![("Back", false), ("Home", false), (mark, star), ("Picture", false)] } else { vec![("Back", false), ("Home", false), (mark, star), ("Picture", false), ("1", n == 1), ("2", n == 2), ("4", n == 4)] };
        let wide = u.px(if trail || desk { 240 } else { 330 });
        let hit = strip(u, bar.right(wide), &names);
        bar.right(u.px(8));
        let typing = u.m.focus == id;
        let mut close = false;
        if typing {
            for (vk, up) in [(0x26, true), (0x28, false)] {
                if !u.eat(vk) { continue; }
                self.past = if up { (self.past + 1).min(a.set.term_recent.len()) } else { self.past.saturating_sub(1) };
                self.text = if self.past == 0 { String::new() } else { a.set.term_recent[self.past - 1].clone() };
                u.focus_end(id);
            }
            if trail && self.text.is_empty() && u.eat(8) { close = true; }
        }
        let go = typing && u.eat(13);
        u.edit(id, bar, &mut self.text);
        if self.text.is_empty() { let q = rect(bar.x + u.px(8), bar.y, bar.w - u.px(16), bar.h); u.dim(q, if trail { "Ask: gold, calendar today, es chart 5m. Backspace closes a column." } else { "Command or symbol, for example: ES CHART 5M" }); }
        let mut run = if go { Some(std::mem::take(&mut self.text)) } else { None };
        match hit {
            Some(0) if trail => close = true,
            Some(0) => if let Some(l) = self.panes[self.on].back.pop() { self.fill(a, &l, false); u.again(); },
            Some(1) if trail => { self.home(a); a.release(); u.again(); }
            Some(1) => run = Some("HOME".into()),
            Some(2) => { let l = self.panes[self.on].line.clone(); if star { a.set.term_fav.retain(|f| *f != l); } else { a.set.term_fav.push(l); } a.save_settings(); u.again(); }
            Some(3) => run = Some("PICTURE".into()),
            Some(k) => run = Some(format!("PANELS {}", [1, 2, 4][k.min(6) - 4])),
            None => {}
        }
        if close && self.panes.len() > 1 { self.panes.pop(); self.on = self.panes.len() - 1; self.keep(a); a.release(); u.again(); }
        let last = self.text.split_whitespace().last().unwrap_or("").to_uppercase();
        if !last.is_empty() && typing && !self.text.ends_with(' ') {
            let v: Vec<&Cmd> = GROUPS.iter().flat_map(|g| g.1).filter(|c| c.names.split(' ').any(|n| n.starts_with(&last) && n != last)).take(6).collect();
            if !v.is_empty() {
                let names: Vec<(&str, bool)> = v.iter().map(|c| (first(c), false)).collect();
                let q = r.top(u.px(26));
                r.top(u.px(6));
                if let Some(k) = strip(u, q, &names) { let at = self.text.trim_end().len() - last.len().min(self.text.trim_end().len()); self.text.truncate(at); self.text += first(v[k]); self.text.push(' '); u.focus_end(id); u.again(); }
            }
        }
        if let Some(l) = if desk { self.pages(u, a, r) } else if trail { self.trail(u, r) } else { self.panels(u, r) } { run = Some(l); }
        if let Some(l) = run { self.enter(a, u.w, &l); u.again(); }
        true
    }
    fn pages(&mut self, u: &mut Ui, a: &mut App, mut r: Rect) -> Option<String> {
        let look = a.set.term_look;
        let list = crate::desks::pages(look);
        let was = self.desk.page;
        let mut home = false;
        let sym = Some(self.panes[0].sym.clone()).filter(|s| !s.is_empty()).or_else(|| a.active().map(|k| a.charts[&k].set.symbol.clone())).unwrap_or_else(|| a.symbol_named("ES"));
        if look == 3 {
            let w = crate::desks::Desk::rail_width(u, r);
            let q = r.left(w);
            r.left(u.px(12));
            home = self.desk.rail(u, a, q) || self.desk.page != was;
            let q = r.top(u.px(82));
            r.top(u.px(10));
            self.desk.count(u, a, q);
        } else {
            let mut bar = r.top(u.px(40));
            r.top(u.px(10));
            let (t, f) = (u.t, u.bold());
            u.fill(rect(bar.x, bar.b() - u.px(3), bar.w, u.px(3)), t.text);
            bar.bottom(u.px(6));
            let w = (bar.w / list.len() as i32).min(u.px(130));
            for (i, p) in list.iter().enumerate() {
                let q = bar.left(w);
                let q = rect(q.x, q.y, q.w - u.px(4), q.h);
                let on = i == was && self.panes[0].line == "HOME";
                let c = crate::desks::section(i, t.accent, t.accent2, t.warn, t.up, t.down);
                u.fill(q, if on { c } else if u.over(q) { t.hover } else { t.raised });
                u.fill(rect(q.x, q.b() - u.px(3), q.w, u.px(3)), c);
                u.c.text_in(q, p.name, f, if on { crate::lead::over(c) } else { t.text }, Align::Center);
                if u.clicked(q) { self.desk.page = i; home = true; }
            }
        }
        if home && self.panes[0].line != "HOME" { self.panes[0].fill(a, "HOME", true); self.keep(a); u.again(); }
        if home { u.again(); }
        if self.panes[0].line == "HOME" { return self.desk.paint(u, a, look, &sym, r); }
        let id = u.id("answer");
        let p = &mut self.panes[0];
        draw(u, &p.view, r, &mut p.sel, id, false).pick(&p.view)
    }
    fn trail(&mut self, u: &mut Ui, mut r: Rect) -> Option<String> {
        let gap = u.px(6);
        let mut run = None;
        let want: Vec<i32> = self.panes.iter().map(|p| { let v = &p.view; let w = if v.cols.is_empty() { 300 } else { v.cols.iter().map(|c| c.w).sum::<i32>() + 26 }; u.px(w.clamp(if v.graph.is_some() { 420 } else { 240 }, 1200)) }).collect();
        let n = want.len();
        let fit = |w: i32| { let (mut k, mut sum) = (n - 1, want[n - 1]); while k > 0 && sum + gap + want[k - 1] * 7 / 10 <= w { k -= 1; sum += gap + want[k]; } k };
        let mut from = fit(r.w);
        if from > 0 {
            let names: Vec<String> = self.panes[..from].iter().map(|p| p.view.title.chars().take(28).collect()).collect();
            let q = r.top(u.px(26));
            r.top(u.px(6));
            let v: Vec<(&str, bool)> = names.iter().map(|s| (s.as_str(), false)).collect();
            if let Some(k) = strip(u, q, &v) { self.panes.truncate(k + 1); self.on = k; u.again(); return None; }
            from = fit(r.w);
        }
        let sum: i32 = want[from..].iter().sum::<i32>() + gap * (n - from - 1) as i32;
        let mut x = r.x;
        let plain = u.t;
        for k in from..n {
            let w = if k == n - 1 { r.r() - x } else if sum > r.w { (want[k] as i64 * r.w as i64 / sum as i64) as i32 } else { want[k] };
            let q = rect(x, r.y, w, r.h);
            x += w + gap;
            let deep = (n - 1 - k).min(3) as f32 * 0.09;
            for c in [&mut u.t.panel, &mut u.t.field, &mut u.t.raised] { *c = lerp(*c, plain.accent2, deep); }
            let panel = u.t.panel;
            u.c.fill(q, panel);
            if k == self.on { let a = u.t.accent; u.c.fill(rect(q.x, q.y, q.w, u.px(2)), a); }
            if u.inp().press && u.over(q) && self.on != k { self.on = k; u.again(); }
            let id = u.id("column") ^ (k as u64 + 1);
            let p = &mut self.panes[k];
            let hit = draw(u, &p.view, q.inset(u.px(8)), &mut p.sel, id, false);
            if let Some(i) = hit.dbl.or(hit.click.filter(|i| !acts(&p.view.rows[*i].go))) { let l = p.view.rows[i].go.clone(); if !l.is_empty() && (hit.dbl.is_none() || acts(&l)) { self.on = k; run = Some(l); } }
            u.t = plain;
        }
        run
    }
    fn panels(&mut self, u: &mut Ui, r: Rect) -> Option<String> {
        let (gap, n) = (u.px(8), self.panes.len());
        let mut run = None;
        for k in 0..n {
            let (w, h) = (if n > 1 { (r.w - gap) / 2 } else { r.w }, if n > 2 { (r.h - gap) / 2 } else { r.h });
            let q = rect(r.x + (k as i32 % 2) * (w + gap), r.y + (k as i32 / 2) * (h + gap), w, h);
            if u.inp().press && u.over(q) && self.on != k { self.on = k; u.again(); }
            let id = u.id("pane") ^ (k as u64 + 1);
            let p = &mut self.panes[k];
            if let Some(i) = draw(u, &p.view, q, &mut p.sel, id, n > 1 && self.on == k).dbl { if !p.view.rows[i].go.is_empty() { self.on = k; run = Some(p.view.rows[i].go.clone()); } }
        }
        run
    }
}
const MOST: usize = 12;
fn acts(line: &str) -> bool { line.starts_with("https:") || line.split(' ').take(2).any(|w| matches!(w, "CHART" | "ADD" | "TEST" | "ALERT" | "SETTINGS" | "NEW" | "PICTURE" | "EXPORT")) }

pub fn wrap(u: &mut Ui, t: &str, f: Font, w: i32, most: usize) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for word in t.split_whitespace() {
        match v.last_mut() { Some(l) => { let s = format!("{l} {word}"); if u.c.text_w(&s, f) <= w { *l = s; } else { v.push(word.into()); } } None => v.push(word.into()) }
    }
    if v.len() > most { v.truncate(most); if let Some(l) = v.last_mut() { l.push_str("..."); } }
    v
}
fn draw(u: &mut Ui, v: &View, mut q: Rect, sel: &mut Option<usize>, id: u64, mark: bool) -> Hit {
    let head = q.top(u.px(22));
    let (f, c) = (u.bold(), if mark { u.t.accent } else { u.t.text });
    u.c.text_in(head, &v.title, f, c, Align::Left);
    body(u, v, q, sel, id)
}
pub trait Pick { fn pick(self, v: &View) -> Option<String>; }
impl Pick for Hit {
    fn pick(self, v: &View) -> Option<String> {
        let go = |i: usize| v.rows.get(i).map(|l| l.go.clone()).filter(|l| !l.is_empty());
        self.dbl.and_then(go).filter(|l| acts(l)).or_else(|| self.click.and_then(go).filter(|l| !acts(l)))
    }
}
pub fn part(u: &mut Ui, v: &View, q: Rect, sel: &mut Option<usize>, id: u64) -> Hit {
    if v.rows.is_empty() && v.graph.is_none() { let w = View { note: v.note.clone(), big: v.big.clone(), sub: v.sub.clone(), graph: None, ..Default::default() }; return body(u, &w, q, sel, id); }
    if let Some(g) = v.graph.as_ref().filter(|_| q.h < u.px(250)) {
        let mut q = q;
        if !v.big.is_empty() { let (f, d, t) = (Font { face: "Segoe UI Semibold", px: u.px(24), weight: 600 }, u.small(), u.t); let z = q.top(u.px(32)); let w = u.c.text_w(&v.big, f) + u.px(10); u.c.text_in(z, &v.big, f, t.text, Align::Left); u.c.text_in(rect(z.x + w, z.y, z.w - w, z.h), &v.sub, d, t.dim, Align::Left); }
        graph(u, g, q);
        return Hit::default();
    }
    let room = ((q.w - u.px(14)) as f32 / u.s) as i32;
    let cols = fit(&v.cols, room);
    if cols == v.cols { return body(u, v, q, sel, id); }
    let w = View { note: v.note.clone(), big: v.big.clone(), sub: v.sub.clone(), rows: v.rows.iter().map(|l| { let mut l = l.clone(); if !l.head && !l.wide { l.cells.truncate(cols.len()); l.tone.retain(|t| t.0 < cols.len()); } l }).collect(), cols, ..Default::default() };
    if let Some(g) = &v.graph {
        let mut q = q;
        let z = q.top((q.h * 2 / 5).min(u.px(300)));
        graph(u, g, z);
        q.top(u.px(6));
        return body(u, &w, q, sel, id);
    }
    body(u, &w, q, sel, id)
}
fn fit(v: &[Col], room: i32) -> Vec<Col> {
    let mut v = v.to_vec();
    loop {
        let sum: i32 = v.iter().map(|c| c.w).sum();
        if sum <= room || v.len() < 2 { return v; }
        if let Some(c) = v.iter_mut().filter(|c| c.al == Align::Left).max_by_key(|c| c.w) { let least = (c.w / 2).max(110).min(c.w); if c.w - (sum - room) >= least { c.w -= sum - room; return v; } }
        v.pop();
    }
}
pub fn body(u: &mut Ui, v: &View, mut q: Rect, sel: &mut Option<usize>, id: u64) -> Hit {
    let small = u.small();
    let (dim, text) = (u.t.dim, u.t.text);
    if !v.note.is_empty() && !v.cols.is_empty() {
        let lines = wrap(u, &v.note, small, q.w, if q.h > u.px(300) { 5 } else { 2 });
        let h = u.px(15);
        let mut z = q.bottom(h * lines.len() as i32 + u.px(4));
        z.top(u.px(4));
        for l in lines { let r = z.top(h); u.c.text_in(r, &l, small, dim, Align::Left); }
    }
    if !v.big.is_empty() || !v.sub.is_empty() {
        let z = q.top(u.px(if v.big.is_empty() { 20 } else { 42 }));
        let f = Font { face: "Segoe UI Semibold", px: u.px(30), weight: 600 };
        let w = if v.big.is_empty() { 0 } else { u.c.text_w(&v.big, f) + u.px(12) };
        u.c.text_in(z, &v.big, f, text, Align::Left);
        let f = u.font();
        for (k, l) in wrap(u, &v.sub, f, z.w - w, 2).into_iter().enumerate() { let y = z.y + u.px(if v.big.is_empty() { 0 } else { 12 }) + k as i32 * u.px(17); u.c.text(z.x + w, y, &l, f, dim); }
    }
    if let Some(g) = &v.graph { let h = (q.h * 2 / 5).clamp(0, u.px(300)); if h > u.px(80) { let z = q.top(h); graph(u, g, z); q.top(u.px(6)); } }
    if v.cols.is_empty() { let f = u.font(); for l in wrap(u, &v.note, f, q.w, 20) { let r = q.top(u.px(19)); u.c.text_in(r, &l, f, text, Align::Left); } return Hit::default(); }
    let part = ((q.w - u.px(14)) as f32 / u.px(v.cols.iter().map(|c| c.w).sum::<i32>()).max(1) as f32).clamp(0.6, 1.5);
    let cols: Vec<Col> = v.cols.iter().map(|c| Col { name: c.name.clone(), w: (c.w as f32 * part) as i32, al: c.al }).collect();
    let (rows, up, down, acc) = (&v.rows, u.t.up, u.t.down, u.t.accent);
    u.table(id ^ af_ui::ui::hash(&v.title), q, &cols, rows.len(), sel, &mut |i| { let l = &rows[i]; Row { cells: l.cells.clone(), fg: l.head.then_some(acc), span: l.head || l.wide, tint: l.tone.iter().map(|t| (t.0, if t.1 { up } else { down })).collect(), ..Default::default() } })
}
pub fn graph(u: &mut Ui, g: &Graph, r: Rect) {
    let t = u.t;
    let f = u.small();
    u.c.fill(r, t.field);
    let mut q = r.inset(u.px(6));
    let names = q.top(u.px(16));
    let foot = q.bottom(u.px(15));
    let digits = |v: f64| if g.digits == 0 { vol(v.abs()) } else { format!("{:.*}", g.digits, v.abs()) };
    let label = |v: f64| format!("{}{}", if v < 0.0 { "-" } else { "" }, digits(v));
    let all = || g.lines.iter().flatten().filter(|p| p.1.is_finite());
    let (mut lo, mut hi) = all().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
    let (x0, x1) = all().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
    if lo > hi { return; }
    if g.bars { (lo, hi) = (lo.min(0.0), hi.max(0.0)); }
    let room = ((hi - lo) * 0.06).max(1e-9);
    (lo, hi) = (lo - room, hi + room);
    let axis = [lo, hi].iter().map(|v| u.c.text_w(&label(*v), f)).max().unwrap_or(0) + u.px(8);
    q.right(axis);
    let step = if g.bars { q.w as f64 / (x1 - x0 + 1.0) } else { 0.0 };
    let px = |x: f64| q.x as f64 + if g.bars { (x - x0 + 0.5) * step } else if x1 > x0 { (x - x0) / (x1 - x0) * q.w as f64 } else { q.w as f64 / 2.0 };
    let py = |v: f64| q.y as f64 + (hi - v) / (hi - lo) * q.h as f64;
    let thin = u.px(1).max(1) as f32;
    for k in 0..4 { let v = lo + (hi - lo) * (k as f64 + 0.5) / 4.0; let y = py(v) as i32; u.c.fill(rect(q.x, y, q.w, 1), t.line); u.c.text(q.r() + u.px(6), y - f.px / 2 - u.px(1), &label(v), f, t.dim); }
    if lo < 0.0 && hi > 0.0 { let y = py(0.0) as i32; u.c.fill(rect(q.x, y, q.w, thin as i32), t.dim); }
    let looks = [t.accent, t.accent2, t.warn, t.text];
    let mut x = names.x;
    for (k, n) in g.names.iter().enumerate() {
        let c = looks[k % 4];
        if g.names.len() > 1 { u.c.fill(rect(x, names.y + names.h / 2 - thin as i32, u.px(12), thin as i32 * 2), c); x += u.px(16); }
        x += u.c.text(x, names.y, n, f, t.dim) + u.px(14);
        let l: Vec<(f32, f32)> = g.lines[k].iter().filter(|p| p.1.is_finite()).map(|p| (px(p.0) as f32, py(p.1) as f32)).collect();
        if g.bars { for (i, p) in l.iter().enumerate() { let z = py(0.0) as i32; let w = (step * 0.7) as i32; let (a, b) = (z.min(p.1 as i32), z.max(p.1 as i32)); u.c.fill(rect(p.0 as i32 - w / 2, a, w, (b - a).max(1)), if g.lines[k][i].1 < 0.0 { t.down } else { t.up }); } continue; }
        for w in l.windows(2) { u.c.line(w[0].0, w[0].1, w[1].0, w[1].1, 1.6 * thin, c, 1.0); }
        if g.dots { let d = u.px(3); for p in &l { u.c.fill(rect(p.0 as i32 - d, p.1 as i32 - d, d * 2, d * 2), c); } }
    }
    if !g.marks.is_empty() {
        let mut free = q.x;
        for (x, n) in g.marks.iter().filter(|m| m.0 >= x0 - 1e-9 && m.0 <= x1 + 1e-9) {
            let (w, at) = (u.c.text_w(n, f), px(*x) as i32);
            let l = (at - w / 2).clamp(q.x, (q.r() - w).max(q.x));
            if l < free { continue; }
            u.c.fill(rect(at, q.b(), 1, u.px(3)), t.dim);
            u.c.text(l, foot.y, n, f, t.dim);
            free = l + w + u.px(8);
        }
    } else if !g.plain {
        let name = |x: f64| if g.months { let m = x as i64; format!("{:04}-{:02}", m.div_euclid(12), m.rem_euclid(12) + 1) } else { day_text(x as i64) };
        u.c.text_in(rect(q.x, foot.y, q.w, foot.h), &name(x0), f, t.dim, Align::Left);
        u.c.text_in(rect(q.x, foot.y, q.w, foot.h), &name(x1), f, t.dim, Align::Right);
    }
}

impl App {
    pub fn is_symbol(&self, w: &str) -> bool {
        w.contains('-') || futures::alias(w).is_some() || self.set.symbols.iter().any(|p| futures::product(&p.pattern) == w)
    }
    fn news_words(&mut self) {
        static LAST: std::sync::Mutex<(i64, i64)> = std::sync::Mutex::new((0, 0));
        let t = now();
        if self.set.term_words.is_empty() { return; }
        let since = { let mut l = LAST.lock().unwrap(); if t - l.0 < SEC { return; } if l.1 == 0 { l.1 = t; } l.0 = t; l.1 };
        let (all, _) = crate::web::heads(0);
        for (h, w) in crate::web::fresh(&all, &self.set.term_words, since) { self.alarm(h.from.into(), format!("{}  ({w})", h.title), 1); }
    }
    pub fn open_term(&mut self) {
        if let Some(w) = self.dlgs.iter().find(|d| matches!(d.1 .0, Dlg::Term(_))).map(|d| *d.0) { return sys::front(w); }
        let t = TermUi::new(self);
        self.open_dlg(Dlg::Term(Box::new(t)));
        self.term_tick();
    }
    pub fn term_tick(&mut self) {
        let mut need = self.link_tick();
        for (w, (d, _)) in &self.dlgs { if let Dlg::Term(t) = d { need.extend(t.symbols()); if t.live() { sys::redraw(*w); } } }
        self.news_words();
        for s in need {
            if self.data.hubs.contains_key(&s) || self.data.svc(&s).is_none() { continue; }
            if af_free::is_free(&s) { self.data.join(&s, &self.set); continue; }
            let Some(t) = self.data.own_tick(&s, &self.set) else { continue };
            self.data.quote(&s, t);
            self.data.ask(&s, t, Hist::D1, now() - 10 * DAY, i64::MAX, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_line_may_have_its_words_in_any_order() {
        let sym = |w: &str| w == "ES" || w.contains('-');
        let p = |l: &str| parse(l, &sym).map(|(c, s, a)| (first(c), s.unwrap_or_default(), a.join(" ")));
        let is = |a: &str, b: &str, c: &str| Some((command(a).map(first).unwrap(), b.to_string(), c.to_string()));
        assert_eq!(p("es chart 5m"), is("CHART", "ES", "5M"));
        assert_eq!(p("graph ES 5m"), is("CHART", "ES", "5M"));
        assert_eq!(p("CHART 5M"), is("CHART", "", "5M"));
        assert_eq!(p("find e-mini gold"), is("FIND", "", "E-MINI GOLD"));
        assert_eq!(p("HELP CHART"), is("HELP", "", "CHART"));
        assert_eq!(p("FAV ADD ES QUOTE"), is("FAV", "", "ADD ES QUOTE"));
        assert_eq!((p("gold"), p("")), (None, None));
        assert_eq!(p("calendar today"), is("CALENDAR", "", "TODAY"));
        assert_eq!(p("cot gc"), is("COT", "", "GC"));
        let mut names: Vec<&str> = GROUPS.iter().flat_map(|g| g.1).flat_map(|c| c.names.split(' ')).collect();
        let n = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n);
        assert!(acts("ES CHART 5M") && acts("https://www.bea.gov/") && !acts("GC SEASON"));
    }
    #[test]
    fn names_of_commands_are_used_once_and_examples_work() {
        let mut v: Vec<&str> = GROUPS.iter().flat_map(|g| g.1).flat_map(|c| c.names.split(' ')).collect();
        let n = v.len();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), n);
        for c in GROUPS.iter().flat_map(|g| g.1).filter(|c| !c.example.is_empty()) { assert_eq!(parse(c.example, &|w| w == "ES").map(|p| first(p.0)), Some(first(c))); }
    }
    #[test]
    fn bar_periods_are_read() {
        assert_eq!(period("1H"), Some((1, 0, "0-60-0".into(), 0)));
        assert_eq!(period("W"), Some((0, 0, String::new(), 1)));
        assert_eq!(period("100T"), Some((1, 2, "100".into(), 0)));
        assert_eq!((period("X"), period("0M"), period("5Q")), (None, None, None));
        for t in ["5M", "30S", "1000V", "8R"] { let (_, ty, set, _) = period(t).unwrap(); assert!(af_chart::Period::parse(ty, &set).is_some(), "{t}"); }
        assert_eq!((short("Relative Strength Index").as_str(), short("MACD").as_str()), ("RSI", "MACD"));
    }
    #[test]
    fn daily_prices_stand_newest_first_with_their_change() {
        let b = |d: i64, c: i64| af_core::Bar { ts: d * DAY, o: c, h: c, l: c, c, vol: 5, bid_vol: 0, ask_vol: 0, trades: 1, near: [0; 2] };
        let v = daily(&[b(days_from_civil(2026, 12, 23), 400), b(days_from_civil(2026, 12, 24), 396)], 0.25, crate::model::format_for(0.25));
        assert_eq!((v[0].cells[0].as_str(), v[0].cells[4].as_str(), v[0].cells[6].as_str()), ("2026-12-24", "99.00", "-1.00"));
        assert_eq!((v[0].tone.clone(), v[1].cells[5].as_str()), (vec![(5, false), (6, false)], ""));
    }
}
