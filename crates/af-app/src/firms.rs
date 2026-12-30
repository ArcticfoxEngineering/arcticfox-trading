use crate::data::now;
use crate::desk::{text, waits, NO_ADVICE};
use crate::term::{day_text, signed, today, Graph, Line, Req, View};
use crate::web::{self, Doc};
use crate::App;
use crate::bonds::iso;
use af_core::store::{civil, DAY};
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

const HOUR: i64 = 3600 * 1_000_000_000;
const SEC: &str = "Source: U.S. Securities and Exchange Commission, EDGAR.";
// "_" splits letter runs in the file; it is dropped on reading
static LIST: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| include_str!("tickers.txt").replace('_', ""));

struct Firm { ticker: &'static str, cik: u32, name: &'static str }
fn list() -> impl Iterator<Item = (&'static str, u32, &'static str)> { LIST.lines().filter_map(|l| { let mut w = l.split('\t'); Some((w.next()?, w.next()?.parse().ok()?, w.next()?)) }) }
fn by_ticker(t: &str) -> Option<Firm> { list().find(|x| x.0.split(' ').any(|y| y == t)).map(|x| Firm { ticker: x.0.split(' ').next().unwrap_or(""), cik: x.1, name: x.2 }) }
pub fn known(t: &str) -> bool { by_ticker(t).is_some() }
pub fn largest(n: usize) -> Vec<String> { list().take(n).map(|x| x.0.split(' ').next().unwrap_or("").to_string()).collect() }
pub fn name(t: &str) -> String { by_ticker(t).map_or(String::new(), |f| f.name.into()) }
pub fn told(t: &str) -> (Doc, Vec<(i64, String, String)>) {
    let Some(f) = by_ticker(t) else { return Default::default() };
    let (s, d) = subs(f.cik);
    let k = &s.filings.recent;
    let g = |v: &Vec<String>, i: usize| v.get(i).cloned().unwrap_or_default();
    let v = (0..k.form.len()).filter(|i| matches!(k.form[*i].as_str(), "8-K" | "10-K" | "10-Q" | "6-K" | "20-F")).filter_map(|i| Some((iso(&k.filing_date[i])?, i))).filter(|x| x.0 > today() - 60).map(|(day, i)| (day * DAY, format!("{}: {}", f.name, about(&k.form[i], &g(&k.items, i), "")), link(f.cik, &g(&k.accession_number, i), &g(&k.primary_document, i)))).collect();
    (d, v)
}
fn which(r: &Req, title: &str, cmd: &str) -> Result<(Firm, Vec<String>), View> {
    let say = |n: &str| Err(View::say(title, n));
    let Some(first) = r.args.first() else { return say(&format!("Write a ticker or a name behind the command: {cmd} AAPL")) };
    if let Some(f) = by_ticker(first) { return Ok((f, r.args[1..].to_vec())); }
    if let Some(cik) = first.parse::<u32>().ok().filter(|_| first.len() > 3) { let known = list().find(|x| x.1 == cik); return Ok((Firm { ticker: known.map_or("", |x| x.0.split(' ').next().unwrap_or("")), cik, name: known.map_or("", |x| x.2) }, r.args[1..].to_vec())); }
    let t = r.text();
    let hits: Vec<_> = list().filter(|x| x.2.to_uppercase().contains(&t)).take(100).collect();
    if let [x] = hits[..] { return Ok((Firm { ticker: x.0.split(' ').next().unwrap_or(""), cik: x.1, name: x.2 }, vec![])); }
    if hits.is_empty() { return say("No company of this list has this ticker or name. It holds the largest companies that report to the SEC; others are found by their number there, the CIK."); }
    let mut v = View::say(&format!("{title}: {t}"), "Several companies have this in their name. Double-click one.").cols(&[("Ticker", 90), ("Name", 380)]);
    v.rows = hits.iter().map(|x| { let k = x.0.split(' ').next().unwrap_or(""); Line::new(vec![k.into(), x.2.into()]).go(format!("{cmd} {k}")) }).collect();
    Err(v)
}

#[derive(Deserialize)]
struct Raw<'a> { #[serde(borrow)] facts: HashMap<Cow<'a, str>, HashMap<Cow<'a, str>, Concept<'a>>> }
#[derive(Deserialize)]
struct Concept<'a> { #[serde(borrow)] units: HashMap<Cow<'a, str>, Vec<Fact<'a>>> }
#[derive(Deserialize)]
struct Fact<'a> { #[serde(borrow)] start: Option<Cow<'a, str>>, #[serde(borrow)] end: Cow<'a, str>, val: Option<f64>, #[serde(borrow)] filed: Option<Cow<'a, str>> }
#[derive(Clone, Copy, Debug, PartialEq)]
struct Point { from: i64, to: i64, v: f64, filed: i64 }
type Series = Vec<Point>;
const LINES: &[(&str, &[&str])] = &[
    ("Revenue", &["Revenues", "RevenueFromContractWithCustomerExcludingAssessedTax", "SalesRevenueNet", "RevenuesNetOfInterestExpense", "RevenueFromContractWithCustomerIncludingAssessedTax"]),
    ("Cost of sales", &["CostOfRevenue", "CostOfGoodsAndServicesSold", "CostOfGoodsSold"]),
    ("Gross profit", &["GrossProfit"]),
    ("Research", &["ResearchAndDevelopmentExpense"]),
    ("Selling and offices", &["SellingGeneralAndAdministrativeExpense"]),
    ("Operating profit", &["OperatingIncomeLoss"]),
    ("Interest", &["InterestExpense", "InterestExpenseNonoperating", "InterestExpenseDebt", "InterestPaidNet"]),
    ("Profit before tax", &["IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest", "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments"]),
    ("Tax", &["IncomeTaxExpenseBenefit"]),
    ("Net profit", &["NetIncomeLoss", "ProfitLoss"]),
    ("Profit a share", &["EarningsPerShareDiluted", "EarningsPerShareBasicAndDiluted", "EarningsPerShareBasic"]),
    ("Shares, average", &["WeightedAverageNumberOfDilutedSharesOutstanding", "WeightedAverageNumberOfSharesOutstandingBasic"]),
    ("Cash from business", &["NetCashProvidedByUsedInOperatingActivities", "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations"]),
    ("Investment", &["PaymentsToAcquirePropertyPlantAndEquipment", "PaymentsToAcquireProductiveAssets"]),
    ("Wear and tear", &["DepreciationDepletionAndAmortization", "DepreciationAmortizationAndAccretionNet", "DepreciationAndAmortization"]),
    ("Dividends paid", &["PaymentsOfDividends", "PaymentsOfDividendsCommonStock"]),
    ("Own shares bought", &["PaymentsForRepurchaseOfCommonStock"]),
    ("Cash", &["CashAndCashEquivalentsAtCarryingValue", "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents"]),
    ("Current assets", &["AssetsCurrent"]),
    ("All assets", &["Assets"]),
    ("Due within a year", &["LiabilitiesCurrent"]),
    ("All debts and duties", &["Liabilities"]),
    ("Long-term debt", &["LongTermDebt", "LongTermDebtNoncurrent", "LongTermDebtAndCapitalLeaseObligations"]),
    ("Kept profits", &["RetainedEarningsAccumulatedDeficit"]),
    ("Equity", &["StockholdersEquity", "StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest"]),
    ("Dividend a share", &["CommonStockDividendsPerShareDeclared", "CommonStockDividendsPerShareCashPaid"]),
    ("Split", &["StockholdersEquityNoteStockSplitConversionRatio1"]),
    ("Due in year 1", &["LongTermDebtMaturitiesRepaymentsOfPrincipalInNextT_welveMonths", "LongTermDebtMaturitiesRepaymentsOfPrincipalRemainderOfFiscalYear"]),
    ("Due in year 2", &["LongTermDebtMaturitiesRepaymentsOfPrincipalInYearTwo"]),
    ("Due in year 3", &["LongTermDebtMaturitiesRepaymentsOfPrincipalInYearThree"]),
    ("Due in year 4", &["LongTermDebtMaturitiesRepaymentsOfPrincipalInYearFour"]),
    ("Due in year 5", &["LongTermDebtMaturitiesRepaymentsOfPrincipalInYearFive"]),
    ("Due later", &["LongTermDebtMaturitiesRepaymentsOfPrincipalAfterYearFive"]),
    ("Shares", &["EntityCommonStockSharesOutstanding"]),
    ("Free float", &["EntityPublicFloat"]),
];
type Book = HashMap<&'static str, Series>;
fn read(t: &str) -> Option<Book> {
    let raw: Raw = serde_json::from_str(t).ok()?;
    let mut book = Book::new();
    let splits = splits(&raw);
    for (name, tags) in LINES {
        let a_share = matches!(*name, "Profit a share" | "Dividend a share");
        let mut all = BTreeMap::<(i64, i64), Point>::new();
        for tag in *tags {
            let mut own = BTreeMap::<(i64, i64), Point>::new();
            for c in raw.facts.values().filter_map(|m| m.get(&*tag.replace('_', ""))) {
                for f in c.units.values().flatten() {
                    let (Some(to), Some(v)) = (iso(&f.end), f.val) else { continue };
                    let filed = f.filed.as_ref().and_then(|s| iso(s)).unwrap_or(0);
                    let v = if a_share { splits.iter().filter(|s| s.0 > filed).fold(v, |v, s| v / s.1) } else if *name == "Shares, average" { splits.iter().filter(|s| s.0 > filed).fold(v, |v, s| v * s.1) } else { v };
                    let p = Point { from: f.start.as_ref().and_then(|s| iso(s)).unwrap_or(to), to, v, filed };
                    let e = own.entry((p.to, p.from)).or_insert(p);
                    if p.filed >= e.filed { *e = p; }
                }
            }
            for (k, p) in own { all.entry(k).or_insert(p); }
        }
        if !all.is_empty() { book.insert(name, all.into_values().collect()); }
    }
    Some(book)
}
fn splits(raw: &Raw) -> Vec<(i64, f64)> {
    let of = |tag: &str| -> Vec<&Fact> { raw.facts.values().filter_map(|m| m.get(tag)).flat_map(|c| c.units.values().flatten()).collect() };
    let mut told: HashMap<(&str, &str), Vec<(i64, f64)>> = HashMap::new();
    for f in of("EarningsPerShareDiluted") { if let (Some(s), Some(v), Some(d)) = (&f.start, f.val, f.filed.as_ref().and_then(|d| iso(d))) { told.entry((s.as_ref(), f.end.as_ref())).or_default().push((d, v)); } }
    let mut all: Vec<(i64, f64)> = of("StockholdersEquityNoteStockSplitConversionRatio1").iter().filter_map(|f| Some((iso(&f.end)?, f.val.filter(|v| *v > 0.0 && *v != 1.0)?))).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all.retain(|(day, r)| told.values().any(|v| v.iter().any(|a| a.0 < *day && a.1.abs() > 0.2 && v.iter().any(|b| b.0 >= *day && b.0 < day + 800 && (a.1 / b.1 / r - 1.0).abs() < 0.05))));
    let mut out: Vec<(i64, f64)> = vec![];
    for s in all { if !out.iter().any(|o| o.1 == s.1 && s.0 - o.0 < 800) { out.push(s); } }
    out
}
type Kept = HashMap<u32, (i64, Option<Arc<Book>>)>;
static BOOKS: Mutex<Option<Kept>> = Mutex::new(None);
fn book(cik: u32) -> (Option<Arc<Book>>, Doc) {
    let d = web::get(&format!("sec-facts-{cik}.json"), &format!("https://data.sec.gov/api/xbrl/companyfacts/CIK{cik:010}.json"), None, 12 * HOUR, 0);
    if d.text.is_empty() { return (None, d); }
    let mut all = BOOKS.lock().unwrap();
    let e = all.get_or_insert_default().entry(cik).or_insert((0, None));
    if e.0 != d.at || e.1.is_none() && e.0 == 0 { *e = (d.at, read(&d.text).map(Arc::new)); }
    (e.1.clone(), d)
}
fn long(p: &Point) -> i64 { p.to - p.from + 1 }
fn yearly(p: &Point) -> bool { (340..=390).contains(&long(p)) }
fn years(b: &Book, n: &str) -> Series { let mut v: Series = b.get(n).map_or(vec![], |s| s.iter().filter(|p| yearly(p)).copied().collect()); last_of_each(&mut v); v }
fn last_of_each(v: &mut Series) { v.sort_by_key(|p| p.to); let mut out: Series = vec![]; for p in v.drain(..) { match out.last_mut() { Some(o) if p.to - o.to < 60 => { if p.filed >= o.filed { *o = p; } } _ => out.push(p) } } *v = out; }
fn quarters(b: &Book, n: &str) -> Series {
    let Some(s) = b.get(n) else { return vec![] };
    let one = |d: i64| (75..=105).contains(&d);
    let mut v: Series = s.iter().filter(|p| one(long(p))).copied().collect();
    let mut by: BTreeMap<i64, Series> = BTreeMap::new();
    for p in s.iter().filter(|p| p.to > p.from) { by.entry(p.from).or_default().push(*p); }
    for g in by.values_mut() {
        g.sort_by_key(|p| p.to);
        for w in g.windows(2) { if one(w[1].to - w[0].to) && !v.iter().any(|p| (p.to - w[1].to).abs() < 20) { v.push(Point { from: w[0].to + 1, to: w[1].to, v: w[1].v - w[0].v, filed: w[1].filed }); } }
    }
    last_of_each(&mut v);
    v
}
fn on(b: &Book, n: &str, day: i64) -> Option<f64> { b.get(n)?.iter().filter(|p| p.from == p.to && (p.to - day).abs() < 12).max_by_key(|p| p.filed).map(|p| p.v) }
fn last_day(b: &Book) -> i64 { ["Net profit", "All assets", "Equity"].iter().filter_map(|n| b.get(n)?.last()).map(|p| p.to).max().unwrap_or(0) }
fn newest(b: &Book, n: &str) -> Option<Point> { let from = last_day(b) - 460; b.get(n)?.iter().filter(|p| p.from == p.to && p.to > from).max_by_key(|p| (p.to, p.filed)).copied() }
fn near(v: &Series, day: i64) -> Option<f64> { v.iter().find(|p| (p.to - day).abs() < 12).map(|p| p.v) }
fn year_now(b: &Book, n: &str) -> Option<f64> { let day = last_day(b); let q = quarters(b, n); let l = q.len(); (l >= 4 && q[l - 1].to - q[l - 4].to < 300 && q[l - 1].to > day - 60).then(|| q[l - 4..].iter().map(|p| p.v).sum()).or_else(|| years(b, n).last().filter(|p| p.to > day - 300).map(|p| p.v)) }
fn money(x: f64) -> String {
    let a = x.abs();
    let (d, s) = if a >= 1e12 { (1e12, "T") } else if a >= 1e9 { (1e9, "B") } else if a >= 1e6 { (1e6, "M") } else if a >= 1e4 { (1e3, "K") } else { (1.0, "") };
    let y = a / d;
    format!("{}{:.*}{s}", if x < 0.0 { "-" } else { "" }, if y >= 1000.0 || s.is_empty() && y == y.round() { 0 } else if y >= 100.0 { 1 } else { 2 }, y)
}
fn part(a: Option<f64>, b: Option<f64>) -> Option<f64> { let (a, b) = (a?, b?); (b > 0.0).then_some(a / b * 100.0) }
fn grown(new: Option<f64>, old: Option<f64>) -> Option<f64> { let (a, b) = (new?, old?); (b > 0.0).then_some((a / b - 1.0) * 100.0) }
fn pc(x: Option<f64>) -> String { x.map_or(String::new(), |x| format!("{x:.1}%")) }
fn m(x: Option<f64>) -> String { x.map_or(String::new(), money) }
fn no_book(d: &Doc, title: &str) -> View { let mut v = View::say(title, if d.busy || d.text.is_empty() && d.why.is_empty() { text("Reading the reports...") } else if !d.why.is_empty() { web::credit(&[d], SEC) } else { format!("This company reports no numbers in this form. {SEC}") }); waits(&mut v, &[d], 60); v }

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Subs { name: String, tickers: Vec<String>, exchanges: Vec<Option<String>>, sic_description: Option<String>, category: Option<String>, fiscal_year_end: Option<String>, website: Option<String>, phone: Option<String>, state_of_incorporation_description: Option<String>, former_names: Vec<Former>, addresses: HashMap<String, Address>, filings: Filed }
#[derive(Deserialize, Default)]
#[serde(default)]
struct Former { name: String, to: Option<String> }
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Address { city: Option<String>, state_or_country_description: Option<String> }
#[derive(Deserialize, Default)]
#[serde(default)]
struct Filed { recent: Recent }
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Recent { accession_number: Vec<String>, filing_date: Vec<String>, report_date: Vec<String>, form: Vec<String>, items: Vec<String>, primary_document: Vec<String>, primary_doc_description: Vec<String> }
static SUBS: Mutex<Option<HashMap<u32, (i64, Arc<Subs>)>>> = Mutex::new(None);
fn subs(cik: u32) -> (Arc<Subs>, Doc) {
    let d = web::get(&format!("sec-filed-{cik}.json"), &format!("https://data.sec.gov/submissions/CIK{cik:010}.json"), None, HOUR, 0);
    let mut all = SUBS.lock().unwrap();
    let e = all.get_or_insert_default().entry(cik).or_insert((-1, Arc::default()));
    if e.0 != d.at { *e = (d.at, Arc::new(serde_json::from_str(&d.text).unwrap_or_default())); }
    (e.1.clone(), d)
}
fn link(cik: u32, number: &str, doc: &str) -> String { format!("https://www.sec.gov/Archives/edgar/data/{cik}/{}/{doc}", number.replace('-', "")) }
const ITEMS: [(&str, &str); 24] = [
    ("1.01", "important contract"), ("1.02", "contract ended"), ("1.03", "bankruptcy"), ("1.05", "computer attack"), ("2.01", "purchase or sale completed"), ("2.02", "results"), ("2.03", "new debt"), ("2.04", "debt due earlier"), ("2.05", "restructuring"), ("2.06", "write-off"),
    ("3.01", "listing in danger"), ("3.02", "shares sold privately"), ("3.03", "rights of holders changed"), ("4.01", "new auditor"), ("4.02", "old reports are wrong"), ("5.01", "new owner"), ("5.02", "directors or managers change"), ("5.03", "bylaws changed"), ("5.07", "votes of holders"),
    ("7.01", "told to investors"), ("8.01", "other events"), ("9.01", "documents"), ("5.05", "code of ethics"), ("5.08", "nominations"),
];
fn about(form: &str, items: &str, desc: &str) -> String {
    let v: Vec<&str> = items.split(',').filter(|i| *i != "9.01").filter_map(|i| ITEMS.iter().find(|x| x.0 == i).map(|x| x.1)).collect();
    if !v.is_empty() { return v.join(", "); }
    let known = [("10-K", "report of the year"), ("10-Q", "report of the quarter"), ("20-F", "report of the year, foreign"), ("6-K", "news, foreign"), ("DEF 14A", "meeting of holders, pay of managers"), ("4", "trade of an insider"), ("3", "new insider"), ("144", "an insider wants to sell"), ("13F-HR", "stocks a fund holds"), ("S-1", "wants to go public"), ("S-4", "merger with shares"), ("424B4", "price of new shares"), ("SD", "origin of minerals"), ("8-K", "news")];
    let base = form.trim_end_matches("/A");
    let d = known.iter().find(|x| x.0 == base).map(|x| x.1).unwrap_or(if base.contains("13G") || base.contains("13D") { "holder of more than 5%" } else if base.starts_with("424") || base == "FWP" { "new bonds or shares" } else if desc.eq_ignore_ascii_case(form) { "" } else { desc });
    d.to_string()
}

pub fn company(_: &mut App, r: &Req) -> View {
    let (f, _) = match which(r, "Company", "COMPANY") { Ok(x) => x, Err(v) => return v };
    let ((s, d), (b, e)) = (subs(f.cik), book(f.cik));
    let mut v = View::say(&format!("Company: {}", if s.name.is_empty() { f.name } else { &s.name }), web::credit(&[&d, &e], SEC)).cols(&[("", 190), ("", 330), (">", 120)]);
    waits(&mut v, &[&d, &e], 600);
    if s.name.is_empty() { return v; }
    let mut put = |a: &str, b: String| if !b.is_empty() { v.rows.push(Line::new(vec![a.into(), b])) };
    let o = |x: &Option<String>| x.clone().unwrap_or_default();
    put("Ticker", s.tickers.join(", "));
    put("Exchange", s.exchanges.iter().flatten().fold(vec![], |mut v: Vec<String>, x| { if !v.contains(x) { v.push(x.clone()); } v }).join(", "));
    put("Business", o(&s.sic_description));
    put("Size", o(&s.category));
    if let Some(a) = s.addresses.get("business") { put("Seat", [o(&a.city), o(&a.state_or_country_description)].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(", ")); }
    put("Law of", o(&s.state_of_incorporation_description));
    put("Business year ends", s.fiscal_year_end.as_ref().filter(|x| x.len() == 4).map_or(String::new(), |x| format!("{}-{}", &x[..2], &x[2..])));
    put("Phone", o(&s.phone));
    if let Some(n) = s.former_names.first() { put("Name before", format!("{} (until {})", n.name, n.to.as_deref().and_then(|t| t.get(..10)).unwrap_or(""))); }
    let t = if f.ticker.is_empty() { f.cik.to_string() } else { f.ticker.to_string() };
    if let Some(b) = &b {
        v.rows.push(Line::head("Last four quarters"));
        let y = |n: &str| year_now(b, n);
        for n in ["Revenue", "Operating profit", "Net profit", "Cash from business"] { if let Some(x) = y(n) { v.rows.push(Line::new(vec![n.into(), if n == "Revenue" { String::new() } else { pc(part(Some(x), y("Revenue"))) + " of revenue" }, money(x)]).sign(2, x.min(0.0))); } }
        for (n, l) in [("Shares", "Shares"), ("Free float", "Worth in free hands, once a year"), ("Cash", "Cash"), ("Long-term debt", "Long-term debt"), ("Equity", "Equity")] { if let Some(p) = newest(b, n) { v.rows.push(Line::new(vec![l.into(), day_text(p.to), money(p.v)])); } }
        let y = years(b, "Revenue");
        let p = years(b, "Net profit");
        if y.len() > 1 { v.graph = Some(by_year(&[("Revenue", &y), ("Net profit", &p)])); }
    }
    v.rows.push(Line::head("Pages"));
    for (c, n) in [("FINANCIALS", "Reports as numbers"), ("EARNINGS", "Profit by quarter"), ("DIVIDENDS", "Dividends and splits"), ("FILINGS", "Everything that was filed"), ("OWNERS", "Large holders and insiders"), ("SHORT", "Shares sold short"), ("DEBT", "When debts are due"), ("RISK", "Cost of capital and danger of failing")] { v.rows.push(Line::new(vec![c.into(), n.into()]).go(format!("{c} {t}"))); }
    v
}
fn by_year(v: &[(&str, &Series)]) -> Graph {
    let first = v[0].1.first().map_or(0, |p| p.to);
    let marks = v[0].1.iter().map(|p| (p.to as f64, day_text(p.to)[..4].to_string())).collect();
    Graph { names: v.iter().map(|x| format!("{}, billion", x.0)).collect(), lines: v.iter().map(|x| x.1.iter().filter(|p| p.to >= first).map(|p| (p.to as f64, p.v / 1e9)).collect()).collect(), dots: true, digits: 2, marks, ..Default::default() }
}
pub fn financials(_: &mut App, r: &Req) -> View {
    let (f, w) = match which(r, "Financials", "FINANCIALS") { Ok(x) => x, Err(v) => return v };
    let (b, d) = book(f.cik);
    let title = format!("Financials: {}", f.name);
    let Some(b) = b else { return no_book(&d, &title) };
    let quarter = w.iter().any(|x| x.starts_with("QUARTER"));
    let line = |n: &str| if quarter { quarters(&b, n) } else { years(&b, n) };
    let mut days: Vec<i64> = line("Net profit").iter().chain(&line("Revenue")).map(|p| p.to).collect();
    days.sort();
    days.dedup_by(|a, b| *a - *b < 12);
    let days: Vec<i64> = days.into_iter().rev().take(8).collect();
    let heads: Vec<String> = days.iter().map(|d| format!(">{}", &day_text(*d)[..7])).collect();
    let mut cols: Vec<(&str, i32)> = vec![("In dollars", 170)];
    cols.extend(heads.iter().map(|h| (h.as_str(), 80)));
    let mut v = View::say(&title, web::credit(&[&d], &format!("{SEC} As reported; a part a company does not report on its own is empty. FINANCIALS {} QUARTERS shows quarters.", f.ticker))).cols(&cols);
    waits(&mut v, &[&d], 600);
    let mut put = |n: &str, x: Vec<Option<f64>>, percent: bool| {
        if x.iter().all(|x| x.is_none()) { return; }
        let mut l = Line::new(std::iter::once(n.to_string()).chain(x.iter().map(|x| if percent { pc(*x) } else { m(*x) })).collect());
        for (i, x) in x.iter().enumerate() { if x.is_some_and(|x| x < 0.0) { l = l.sign(i + 1, -1.0); } }
        v.rows.push(l);
    };
    let flow = |n: &str| { let s = line(n); days.iter().map(|d| near(&s, *d)).collect::<Vec<_>>() };
    let bal = |n: &str| days.iter().map(|d| on(&b, n, *d)).collect::<Vec<_>>();
    let both = |a: &[Option<f64>], b: &[Option<f64>], f: &dyn Fn(Option<f64>, Option<f64>) -> Option<f64>| a.iter().zip(b).map(|(a, b)| f(*a, *b)).collect::<Vec<_>>();
    let rev = flow("Revenue");
    let before: Vec<Option<f64>> = { let s = line("Revenue"); days.iter().map(|d| near(&s, d - 365)).collect() };
    for n in ["Revenue", "Cost of sales", "Gross profit", "Research", "Selling and offices", "Operating profit", "Interest", "Profit before tax", "Tax", "Net profit"] { put(n, flow(n), false); }
    for n in ["Profit a share"] { let s = flow(n); if s.iter().any(|x| x.is_some()) { put(n, s, false); } }
    put("Growth of revenue", both(&rev, &before, &grown), true);
    put("Net margin", both(&flow("Net profit"), &rev, &part), true);
    put("Operating margin", both(&flow("Operating profit"), &rev, &part), true);
    let (cash, inv) = (flow("Cash from business"), flow("Investment"));
    put("Cash from business", cash.clone(), false);
    put("Investment", inv.clone(), false);
    put("Free cash", both(&cash, &inv, &|a, b| Some(a? - b.unwrap_or(0.0))), false);
    for n in ["Dividends paid", "Own shares bought"] { put(n, flow(n), false); }
    for n in ["Cash", "Current assets", "All assets", "Due within a year", "Long-term debt", "All debts and duties", "Equity"] { put(n, bal(n), false); }
    if !quarter { put("Return on equity", both(&flow("Net profit"), &bal("Equity"), &part), true); }
    let (a, c) = (line("Revenue"), line("Net profit"));
    let cut = |s: Series| { let n = s.len().saturating_sub(16); s[n..].to_vec() };
    let (a, c) = (cut(a), cut(c));
    if a.len() > 1 { v.graph = Some(by_year(&[("Revenue", &a), ("Net profit", &c)])); }
    v
}
pub fn earnings(_: &mut App, r: &Req) -> View {
    let (f, _) = match which(r, "Earnings", "EARNINGS") { Ok(x) => x, Err(v) => return v };
    let ((b, d), (s, e)) = (book(f.cik), subs(f.cik));
    let title = format!("Earnings: {}", f.name);
    let Some(b) = b else { return no_book(&d, &title) };
    let mut v = View::say(&title, web::credit(&[&d, &e], &format!("{SEC} The fourth quarter is the year less the other three, so its profit a share is about right only. There are no forecasts of analysts here."))).cols(&[("Quarter to", 95), ("Results on", 95), (">A Share", 75), (">Year Before", 90), (">Change", 75), (">Revenue", 85), (">Change", 75), (">Net Margin", 90)]);
    waits(&mut v, &[&d, &e], 600);
    let (q, rev, net) = (quarters(&b, "Profit a share"), quarters(&b, "Revenue"), quarters(&b, "Net profit"));
    let k = &s.filings.recent;
    let told: Vec<i64> = (0..k.form.len()).filter(|i| k.form[*i] == "8-K" && k.items.get(*i).is_some_and(|x| x.contains("2.02"))).filter_map(|i| iso(&k.filing_date[i])).collect();
    v.rows = q.iter().rev().take(24).map(|p| {
        let (old, x, y) = (near(&q, p.to - 365), near(&rev, p.to), near(&rev, p.to - 365));
        let (a, g) = (grown(Some(p.v), old), grown(x, y));
        Line::new(vec![day_text(p.to), told.iter().filter(|t| **t > p.to && **t < p.to + 90).min().map_or(String::new(), |t| day_text(*t)), format!("{:.2}", p.v), old.map_or(String::new(), |x| format!("{x:.2}")), a.map_or(String::new(), |x| format!("{}%", signed(x, 1))), m(x), g.map_or(String::new(), |x| format!("{}%", signed(x, 1))), pc(part(near(&net, p.to), x))]).sign(4, a.unwrap_or(0.0)).sign(6, g.unwrap_or(0.0))
    }).collect();
    if let Some(n) = told.iter().map(|t| t + 364).filter(|t| *t >= today()).min() { v.big = day_text(n); v.sub = format!("next results, about: a year after the last ones of this quarter ({})", crate::term::left(n)); }
    let n = q.len().saturating_sub(24);
    v.graph = Some(Graph { names: vec![text("Profit a share by quarter")], lines: vec![q[n..].iter().enumerate().map(|(i, p)| (i as f64, p.v)).collect()], bars: true, digits: 2, marks: q[n..].iter().enumerate().map(|(i, p)| (i as f64, day_text(p.to)[..7].to_string())).collect(), ..Default::default() }).filter(|_| q.len() > 1);
    v
}
pub fn dividends(_: &mut App, r: &Req) -> View {
    let (f, _) = match which(r, "Dividends and Splits", "DIVIDENDS") { Ok(x) => x, Err(v) => return v };
    let (b, d) = book(f.cik);
    let title = format!("Dividends and Splits: {}", f.name);
    let Some(b) = b else { return no_book(&d, &title) };
    let mut v = View::say(&title, web::credit(&[&d], &format!("{SEC} Dividends a share as the reports give them, as if later splits had been then."))).cols(&[("Year to", 100), (">A Share", 85), (">Change", 80), (">Of the Profit", 100), (">Paid", 90), (">Own Shares Bought", 140)]);
    waits(&mut v, &[&d], 600);
    let (y, e, p, o) = (years(&b, "Dividend a share"), years(&b, "Profit a share"), years(&b, "Dividends paid"), years(&b, "Own shares bought"));
    let mut days: Vec<i64> = y.iter().chain(&p).chain(&o).map(|p| p.to).collect();
    days.sort();
    days.dedup_by(|a, b| *a - *b < 12);
    v.rows = days.iter().rev().map(|t| { let x = near(&y, *t); let g = grown(x, near(&y, t - 365)); Line::new(vec![day_text(*t), x.map_or(String::new(), |x| format!("{x:.3}")), g.map_or(String::new(), |g| format!("{}%", signed(g, 1))), pc(part(x, near(&e, *t))), m(near(&p, *t)), m(near(&o, *t))]).sign(2, g.unwrap_or(0.0)) }).collect();
    let q = quarters(&b, "Dividend a share");
    if !q.is_empty() { v.rows.push(Line::head("By quarter")); v.rows.extend(q.iter().rev().take(12).map(|p| Line::new(vec![day_text(p.to), format!("{:.3}", p.v)]))); }
    let mut splits: Vec<(i64, f64)> = b.get("Split").map_or(vec![], |s| s.iter().filter(|p| p.v > 0.0 && p.v != 1.0).map(|p| (p.to, p.v)).collect());
    splits.dedup_by(|a, b| a.1 == b.1 && a.0 - b.0 < 400);
    if !splits.is_empty() { v.rows.push(Line::head("Splits")); v.rows.extend(splits.iter().rev().map(|s| Line::new(vec![day_text(s.0), if s.1 > 1.0 { format!("{} for 1", crate::term::big(s.1)) } else { format!("1 for {}", crate::term::big(1.0 / s.1)) }]))); }
    if y.len() > 1 { v.graph = Some(Graph { names: vec![text("Dividend a share by year")], lines: vec![y.iter().enumerate().map(|(i, p)| (i as f64, p.v)).collect()], bars: true, digits: 2, marks: y.iter().enumerate().map(|(i, p)| (i as f64, day_text(p.to)[..4].to_string())).collect(), ..Default::default() }); }
    if v.rows.is_empty() { v.note = format!("This company reports neither dividends nor purchases of its shares. {}", v.note); }
    v
}
pub fn filings(_: &mut App, r: &Req) -> View {
    let (f, w) = match which(r, "Filings", "FILINGS") { Ok(x) => x, Err(v) => return v };
    let (s, d) = subs(f.cik);
    let want = w.join(" ");
    let mut v = View::say(&format!("Filings: {} {want}", f.name), web::credit(&[&d], &format!("{SEC} A line opens the document in the browser. FILINGS {} 10-K shows one form only, FILINGS {} MANAGERS changes of directors and managers.", f.ticker, f.ticker))).cols(&[("Filed", 95), ("Form", 105), ("About", 400), ("For", 95)]);
    waits(&mut v, &[&d], 300);
    let k = &s.filings.recent;
    let g = |v: &Vec<String>, i: usize| v.get(i).cloned().unwrap_or_default();
    v.rows = (0..k.form.len()).filter(|i| if want == "MANAGERS" { g(&k.items, *i).contains("5.02") } else if want.is_empty() { !matches!(k.form[*i].as_str(), "4" | "144" | "424B2" | "FWP" | "424B3") } else { k.form[*i].starts_with(&want) }).take(400).map(|i| Line::new(vec![g(&k.filing_date, i), k.form[i].clone(), about(&k.form[i], &g(&k.items, i), &g(&k.primary_doc_description, i)), g(&k.report_date, i)]).go(link(f.cik, &g(&k.accession_number, i), &g(&k.primary_document, i)))).collect();
    if v.rows.is_empty() && !k.form.is_empty() { v.note = format!("Nothing of this kind among the last {} filings. {}", k.form.len(), v.note); }
    v
}

#[derive(Debug, PartialEq)]
struct Hit { day: String, form: String, names: Vec<String>, link: String, place: String, of: u32 }
fn hits(t: &str) -> Vec<Hit> {
    let Ok(j) = serde_json::from_str::<serde_json::Value>(t) else { return vec![] };
    let mut seen = std::collections::HashSet::new();
    j["hits"]["hits"].as_array().map_or(vec![], |v| v.iter().filter_map(|h| {
        let (s, id) = (&h["_source"], h["_id"].as_str()?);
        let (number, doc) = id.split_once(':')?;
        if !seen.insert(number.to_string()) { return None; }
        let l = |k: &str| s[k].as_array().map_or(vec![], |v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>());
        let cik: u32 = l("ciks").last()?.parse().ok()?;
        let doc = match s["xsl"].as_str() { Some(x) => format!("{x}/{doc}"), None => doc.into() };
        Some(Hit { day: s["file_date"].as_str()?.into(), form: s["form"].as_str().unwrap_or("").into(), names: l("display_names").iter().map(|n| n.split("  (CIK").next().unwrap_or(n).trim().to_string()).collect(), link: link(cik, number, &doc), place: l("biz_locations").first().cloned().unwrap_or_default(), of: l("ciks").first().and_then(|c| c.parse().ok()).unwrap_or(0) })
    }).collect())
}
fn search(id: &str, forms: &str, cik: Option<u32>, days: i64) -> Doc {
    let t = today();
    web::get(&format!("sec-find-{id}.json"), &format!("https://efts.sec.gov/LATEST/search-index?q=&forms={}{}&startdt={}&enddt={}", forms.replace(' ', "%20"), cik.map_or(String::new(), |c| format!("&ciks={c:010}")), day_text(t - days), day_text(t)), None, 2 * HOUR, 0)
}
pub fn owners(_: &mut App, r: &Req) -> View {
    let (f, _) = match which(r, "Owners and Insiders", "OWNERS") { Ok(x) => x, Err(v) => return v };
    let (a, b) = (search(&format!("big-{}", f.cik), "SCHEDULE 13G,SCHEDULE 13D,SCHEDULE 13G/A,SCHEDULE 13D/A", Some(f.cik), 800), search(&format!("ins-{}", f.cik), "3,4,5,144", Some(f.cik), 400));
    let mut v = View::say(&format!("Owners and Insiders: {}", f.name), web::credit(&[&a, &b], &format!("{SEC} Holders of more than 5 percent and people inside the company have to tell. How many shares stands in the document: a line opens it in the browser, as the SEC gives documents to programs only with a name to write to."))).cols(&[("Filed", 95), ("Form", 130), ("Who", 330), ("About", 210)]);
    waits(&mut v, &[&a, &b], 600);
    let own = f.name.to_uppercase();
    let put = |h: &Hit| { let who: Vec<&String> = h.names.iter().filter(|n| { let n = n.to_uppercase(); !n.starts_with(own.trim_end_matches('.')) && !own.starts_with(n.split("  (").next().unwrap_or(&n)) }).collect(); Line::new(vec![h.day.clone(), h.form.clone(), who.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "), about(&h.form, "", "")]).go(h.link.clone()) };
    let (big, ins) = (hits(&a.text), hits(&b.text));
    let (big, held): (Vec<Hit>, Vec<Hit>) = big.into_iter().partition(|h| h.of == f.cik);
    if !big.is_empty() { v.rows.push(Line::head("Holders of more than 5 percent")); v.rows.extend(big.iter().take(30).map(put)); }
    if !held.is_empty() { v.rows.push(Line::head("It holds more than 5 percent of")); v.rows.extend(held.iter().take(30).map(put)); }
    if !ins.is_empty() { v.rows.push(Line::head("Insiders")); v.rows.extend(ins.iter().map(put)); }
    v
}
fn news_of(id: &str, title: &str, forms: &str, what: &[(&str, &str)], days: i64) -> View {
    let d = search(id, forms, None, days);
    let mut v = View::say(title, web::credit(&[&d], &format!("{SEC} The last {days} days, at most a hundred. A line opens the document in the browser."))).cols(&[("Filed", 95), ("Form", 90), ("Company", 340), ("What", 200), ("Seat", 150)]);
    waits(&mut v, &[&d], 600);
    v.rows = hits(&d.text).into_iter().map(|h| { let b = h.form.trim_end_matches("/A"); let w = what.iter().find(|x| b.starts_with(x.0)).map_or("", |x| x.1); Line::new(vec![h.day, h.form.clone(), h.names.join(", "), if h.form.ends_with("/A") { format!("{w}, changed") } else { w.into() }, h.place]).go(h.link) }).collect();
    v
}
pub fn ipo(_: &mut App, _: &Req) -> View { news_of("ipo", "Companies Going Public", "424B4,S-1,F-1,S-1/A,F-1/A", &[("424B4", "price is set"), ("S-1", "wants to go public"), ("F-1", "wants to go public, foreign")], 21) }
pub fn mergers(_: &mut App, _: &Req) -> View { news_of("mergers", "Mergers and Offers", "DEFM14A,PREM14A,SC TO-T,S-4,F-4,SC 14D9", &[("DEFM14A", "holders vote on a merger"), ("PREM14A", "merger, draft for the vote"), ("SC TO-T", "offer to holders"), ("S-4", "merger with shares"), ("F-4", "merger with shares, foreign"), ("SC 14D9", "answer to an offer")], 45) }

pub fn short(_: &mut App, r: &Req) -> View {
    let (f, _) = match which(r, "Shares Sold Short", "SHORT") { Ok(x) => x, Err(v) => return v };
    if f.ticker.is_empty() { return View::say("Shares Sold Short", "This company has no ticker."); }
    let from = day_text(today() - 800);
    let d = web::get(&format!("finra-short-{}.csv", f.ticker), "https://api.finra.org/data/group/otcMarket/name/consolidatedShortInterest", Some(&format!(r#"{{"limit":100,"compareFilters":[{{"compareType":"equal","fieldName":"symbolCode","fieldValue":"{}"}},{{"compareType":"greater","fieldName":"settlementDate","fieldValue":"{from}"}}]}}"#, f.ticker.replace('-', "/"))), 24 * HOUR, 0);
    let (b, e) = book(f.cik);
    let mut v = View::say(&format!("Shares Sold Short: {}", f.name), web::credit(&[&d, &e], "Source: FINRA, equity short interest, twice a month; for own use that earns no money. Days to cover: shares sold short by the shares traded on a day. Shares of the company: SEC.")).cols(&[("Counted On", 100), (">Sold Short", 105), (">Change", 80), (">Of All Shares", 110), (">Traded a Day", 105), (">Days to Cover", 110)]);
    waits(&mut v, &[&d, &e], 600);
    let all = b.as_ref().and_then(|b| newest(b, "Shares")).map(|p| p.v);
    let mut l = shorts(&d.text);
    l.sort_by_key(|x| -x.0);
    v.rows = l.iter().map(|x| { let g = grown(Some(x.1), Some(x.2)); Line::new(vec![day_text(x.0), money(x.1), g.map_or(String::new(), |g| format!("{}%", signed(g, 1))), part(Some(x.1), all).map_or(String::new(), |p| format!("{p:.2}%")), money(x.3), format!("{:.2}", x.4)]).sign(2, -g.unwrap_or(0.0)) }).collect();
    if let Some(x) = l.first() { v.big = money(x.1); v.sub = format!("shares sold short on {}{}", day_text(x.0), part(Some(x.1), all).map_or(String::new(), |p| format!(", {p:.2}% of all"))); }
    l.reverse();
    v.graph = Some(Graph { names: vec![text("Sold short, million shares")], lines: vec![l.iter().map(|x| (x.0 as f64, x.1 / 1e6)).collect()], digits: 1, dots: true, ..Default::default() }).filter(|_| l.len() > 1);
    v
}
fn shorts(t: &str) -> Vec<(i64, f64, f64, f64, f64)> {
    let mut lines = t.lines().map(|l| l.trim().trim_matches('"').split(',').map(|c| c.trim_matches('"').to_string()).collect::<Vec<_>>());
    let Some(n) = lines.next().map(|h| h.len()) else { return vec![] };
    lines.filter_map(|c| { let g = |k: usize| c.get(c.len().checked_sub(n - k)?).map(String::as_str); let x = |k| g(k)?.parse::<f64>().ok(); Some((iso(g(13)?)?, x(5)?, x(6).unwrap_or(0.0), x(8).unwrap_or(0.0), x(9).unwrap_or(0.0))) }).collect()
}
pub fn debt(_: &mut App, r: &Req) -> View {
    let (f, _) = match which(r, "Debt", "DEBT") { Ok(x) => x, Err(v) => return v };
    let (b, d) = book(f.cik);
    let title = format!("Debt: {}", f.name);
    let Some(b) = b else { return no_book(&d, &title) };
    let mut v = View::say(&title, web::credit(&[&d], &format!("{SEC} Long-term debt as the last report that lists it says."))).cols(&[("", 230), (">", 110), (">Of All", 80)]);
    waits(&mut v, &[&d], 600);
    let due: Vec<(&str, Point)> = ["Due in year 1", "Due in year 2", "Due in year 3", "Due in year 4", "Due in year 5", "Due later"].iter().filter_map(|n| Some((*n, newest(&b, n)?))).collect();
    let day = due.iter().map(|x| x.1.to).max().unwrap_or(0);
    let due: Vec<_> = due.into_iter().filter(|x| day - x.1.to < 12).collect();
    let sum: f64 = due.iter().map(|x| x.1.v).sum();
    if !due.is_empty() { v.rows.push(Line::head(&format!("Counted from {}", day_text(day)))); }
    v.rows.extend(due.iter().map(|(n, p)| Line::new(vec![(*n).into(), money(p.v), pc(part(Some(p.v), Some(sum)))])));
    if !due.is_empty() { v.rows.push(Line::new(vec![text("Together"), money(sum)])); v.big = money(sum); v.sub = format!("to pay back, {} of it within a year", pc(part(Some(due[0].1.v), Some(sum)))); }
    v.rows.push(Line::head("Against what it earns"));
    let y = |n: &str| year_now(&b, n);
    let total = newest(&b, "Long-term debt").map(|p| p.v);
    let earn = y("Operating profit").map(|e| e + y("Wear and tear").unwrap_or(0.0));
    for (n, x) in [("Long-term debt", m(total)), ("Cash", m(newest(&b, "Cash").map(|p| p.v))), ("Profit before interest, tax and wear", m(earn)), ("Debt in years of that profit", total.zip(earn.filter(|e| *e > 0.0)).map_or(String::new(), |(a, b)| format!("{:.2}", a / b))), ("Interest of a year", m(y("Interest"))), ("Interest is earned, times", y("Operating profit").zip(y("Interest").filter(|i| *i > 0.0)).map_or(String::new(), |(a, b)| format!("{:.1}", a / b))), ("Debt by equity", total.zip(newest(&b, "Equity").filter(|e| e.v > 0.0)).map_or(String::new(), |(a, b)| format!("{:.2}", a / b.v)))] { if !x.is_empty() { v.rows.push(Line::new(vec![n.into(), x])); } }
    v.graph = Some(Graph { names: vec![text("Due by year, billion")], lines: vec![due.iter().enumerate().map(|(i, x)| (i as f64, x.1.v / 1e9)).collect()], bars: true, digits: 2, marks: due.iter().enumerate().map(|(i, x)| (i as f64, x.0.trim_start_matches("Due ").to_string())).collect(), ..Default::default() }).filter(|_| due.len() > 1);
    v
}
fn safety(work: f64, kept: f64, earned: f64, equity: f64, debts: f64, assets: f64) -> f64 { 6.56 * work / assets + 3.26 * kept / assets + 6.72 * earned / assets + 1.05 * equity / debts }
fn capital_cost(equity: f64, debt: f64, own: f64, lent: f64, tax: f64) -> f64 { let all = equity + debt; own * equity / all + lent * (1.0 - tax) * debt / all }
pub fn risk(_: &mut App, r: &Req) -> View {
    let (f, w) = match which(r, "Company Risk", "RISK") { Ok(x) => x, Err(v) => return v };
    let (b, d) = book(f.cik);
    let title = format!("Company Risk: {}", f.name);
    let Some(b) = b else { return no_book(&d, &title) };
    let n: Vec<f64> = w.iter().filter_map(|x| x.parse().ok()).filter(|x: &f64| x.is_finite()).collect();
    let (beta, px, premium) = (n.first().copied().unwrap_or(1.0).clamp(-5.0, 10.0), n.get(1).copied().filter(|p| *p > 0.0), n.get(2).copied().unwrap_or(5.0).clamp(0.0, 20.0));
    let (free, e) = crate::bonds::ten();
    let mut v = View::say(&title, web::credit(&[&d, &e], &format!("RISK {0} 1.2 250 5 sets how much the share moves with the market (beta), its price and what shares earn above bonds in percent. Without a price the equity of the books is taken. {NO_ADVICE} {SEC} Yield of 10 years: U.S. Department of the Treasury.", f.ticker))).cols(&[("", 270), (">", 110), ("", 330)]);
    waits(&mut v, &[&d, &e], 600);
    let y = |n: &str| year_now(&b, n);
    let l = |n: &str| newest(&b, n).map(|p| p.v);
    let mut put = |a: &str, x: String, c: &str| if !x.is_empty() { v.rows.push(Line::new(vec![a.into(), x, c.into()])) };
    let (assets, debts) = (l("All assets"), l("All debts and duties").or_else(|| Some(l("All assets")? - l("Equity")?)));
    let z = (|| Some(safety(l("Current assets")? - l("Due within a year")?, l("Kept profits")?, y("Operating profit")?, l("Equity")?, debts?, assets?)))();
    if let Some(z) = z { put("Safety by Altman", format!("{z:.2}"), if z < 1.1 { "danger of failing within two years" } else if z < 2.6 { "in between" } else { "safe" }); } else { put("Safety by Altman", text("-"), "needs current assets and operating profit; banks do not report them"); }
    let cover = y("Operating profit").zip(y("Interest").filter(|i| *i > 0.0)).map(|(a, b)| a / b);
    put("Interest is earned, times", cover.map_or(String::new(), |c| format!("{c:.1}")), cover.map_or("", |c| if c < 1.5 { "hardly" } else if c < 5.0 { "enough" } else { "easily" }));
    put("Debts by assets", pc(part(debts, assets)), "");
    put("Current assets by what is due", l("Current assets").zip(l("Due within a year")).map_or(String::new(), |(a, b)| format!("{:.2}", a / b)), "within a year");
    let known = l("Long-term debt");
    let debt = known.unwrap_or(0.0);
    let equity = px.zip(l("Shares")).map(|(p, s)| p * s).or(l("Equity"));
    if let (Some(free), Some(eq)) = (free, equity.filter(|e| *e > 0.0)) {
        let own = free + beta * premium;
        let lent = y("Interest").filter(|_| debt > 0.0).map_or(free + 1.0, |i| (i / debt * 100.0).clamp(0.5, 20.0));
        let tax = part(y("Tax"), y("Profit before tax")).map_or(0.21, |t| (t / 100.0).clamp(0.0, 0.5));
        let c = capital_cost(eq, debt, own, lent, tax);
        put("Yield of 10 years", format!("{free:.2}%"), "without risk");
        put("Cost of equity", format!("{own:.2}%"), &format!("{free:.2} + {beta} x {premium}"));
        if debt > 0.0 { put("Cost of debt", format!("{lent:.2}%"), if y("Interest").is_some() { "interest by long-term debt, before tax" } else { "yield of 10 years and 1 percent: interest is not reported" }); }
        put("Tax", pc(Some(tax * 100.0)), "of the profit");
        put("Equity", money(eq), if px.is_some() { "at the price that was typed" } else { "of the books: type a price for what the market pays" });
        put("Debt", known.map_or("-".into(), money), if known.is_some() { "" } else { "not reported as one number, so there is no cost of capital" });
        if known.is_some() { put("Cost of capital", format!("{c:.2}%"), "both by their weight; what it earns should be more"); }
        put("Earned on capital", y("Operating profit").filter(|_| known.is_some()).map_or(String::new(), |o| format!("{:.2}%", o * (1.0 - tax) / (l("Equity").unwrap_or(0.0) + debt).max(1.0) * 100.0)), "operating profit after tax by equity of the books and debt");
        v.big = format!("{c:.2}%");
        v.sub = text(if known.is_some() { "cost of capital a year" } else { "cost of equity a year" });
    }
    v
}

#[derive(Clone, Default)]
struct Row { name: String, revenue: Option<f64>, before: Option<f64>, profit: Option<f64>, cash: Option<f64>, assets: Option<f64>, equity: Option<f64> }
const BY: [(&str, &str, bool, fn(&Row) -> Option<f64>); 9] = [
    ("REVENUE", "Revenue", false, |r| r.revenue), ("GROWTH", "Growth", true, |r| grown(r.revenue, r.before)), ("PROFIT", "Net Profit", false, |r| r.profit), ("MARGIN", "Net Margin", true, |r| part(r.profit, r.revenue)), ("CASH", "Cash Earned", false, |r| r.cash),
    ("ASSETS", "Assets", false, |r| r.assets), ("EQUITY", "Equity", false, |r| r.equity), ("ROE", "On Equity", true, |r| part(r.profit, r.equity)), ("LEVERAGE", "Assets by Equity", true, |r| part(r.assets, r.equity).map(|x| x / 100.0)),
];
fn rule(t: &str) -> Option<(usize, bool, f64)> {
    let at = t.find(['>', '<'])?;
    let k = BY.iter().position(|b| b.0 == &t[..at])?;
    let n = t[at + 1..].trim_start_matches('=').trim_end_matches('%');
    let (n, by) = match n.chars().last()? { 'T' => (&n[..n.len() - 1], 1e12), 'B' => (&n[..n.len() - 1], 1e9), 'M' => (&n[..n.len() - 1], 1e6), 'K' => (&n[..n.len() - 1], 1e3), _ => (n, 1.0) };
    Some((k, &t[at..at + 1] == ">", n.parse::<f64>().ok()? * by))
}
type Rows = (i64, Arc<HashMap<u32, Row>>);
static ALL: Mutex<Option<Rows>> = Mutex::new(None);
fn everyone() -> (Arc<HashMap<u32, Row>>, Vec<Doc>, i64) {
    let (y, mo, _) = civil(today());
    let y = if mo > 3 { y - 1 } else { y - 2 };
    let ask = |tag: &str, per: String| web::get(&format!("sec-all-{tag}-{per}.json"), &format!("https://data.sec.gov/api/xbrl/frames/us-gaap/{tag}/USD/{per}.json"), None, 72 * HOUR, 0);
    type Put = fn(&mut Row, f64);
    let first: [&str; 3] = ["Revenues", "RevenueFromContractWithCustomerExcludingAssessedTax", "RevenuesNetOfInterestExpense"];
    let mut plan: Vec<(Doc, Put)> = vec![];
    for t in first { plan.push((ask(t, format!("CY{y}")), |r, v| r.revenue = r.revenue.or(Some(v)))); plan.push((ask(t, format!("CY{}", y - 1)), |r, v| r.before = r.before.or(Some(v)))); }
    plan.push((ask("NetIncomeLoss", format!("CY{y}")), |r, v| r.profit = Some(v)));
    plan.push((ask("NetCashProvidedByUsedInOperatingActivities", format!("CY{y}")), |r, v| r.cash = Some(v)));
    plan.push((ask("Assets", format!("CY{y}Q4I")), |r, v| r.assets = Some(v)));
    plan.push((ask("StockholdersEquity", format!("CY{y}Q4I")), |r, v| r.equity = Some(v)));
    let stamp = plan.iter().map(|p| if p.0.text.is_empty() { 0 } else { p.0.at / 1000 }).fold(0i64, |a, b| a.wrapping_mul(31).wrapping_add(b));
    let mut all = ALL.lock().unwrap();
    if all.as_ref().is_none_or(|a| a.0 != stamp) {
        #[derive(Deserialize)]
        struct Frame<'a> { #[serde(borrow)] data: Vec<One<'a>> }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct One<'a> { cik: u32, #[serde(borrow)] entity_name: Cow<'a, str>, val: f64 }
        let mut m: HashMap<u32, Row> = HashMap::new();
        for (d, put) in &plan { if let Ok(f) = serde_json::from_str::<Frame>(&d.text) { for x in f.data { let r = m.entry(x.cik).or_default(); if r.name.is_empty() { r.name = x.entity_name.into(); } put(r, x.val); } } }
        *all = Some((stamp, Arc::new(m)));
    }
    (all.as_ref().unwrap().1.clone(), plan.into_iter().map(|p| p.0).collect(), y)
}
pub fn screen(_: &mut App, r: &Req) -> View {
    let (all, docs, year) = everyone();
    let docs: Vec<&Doc> = docs.iter().collect();
    let t = r.text().replace(" >", ">").replace("> ", ">").replace(" <", "<").replace("< ", "<");
    let rules: Vec<_> = t.split(' ').filter_map(rule).collect();
    let by = rules.first().map(|x| x.0).or_else(|| t.split(' ').find_map(|w| BY.iter().position(|b| b.0 == w))).unwrap_or(0);
    let mut cols = vec![("Ticker", 75), ("Company", 260)];
    let heads: Vec<String> = BY.iter().map(|b| format!(">{}", b.1)).collect();
    cols.extend(heads.iter().map(|h| (h.as_str(), 92)));
    let mut v = View::say("Company Search", web::credit(&docs, &format!("{SEC} Reports of the year {year}, with the mistakes some companies make in them. SCREEN REVENUE>5B GROWTH>20 MARGIN>15 chooses by {}; the first one sorts. Percent are written without a sign.", BY.map(|b| b.0).join(", ")))).cols(&cols);
    waits(&mut v, &docs, 3600);
    let mut hit: Vec<(f64, u32, &Row)> = all.iter().filter(|(_, x)| rules.iter().all(|(k, more, n)| BY[*k].3(x).is_some_and(|y| if *more { y > *n } else { y < *n }))).filter_map(|(c, x)| Some((BY[by].3(x)?, *c, x))).collect();
    let up = rules.first().is_some_and(|x| !x.1);
    hit.sort_by(|a, b| if up { a.0.total_cmp(&b.0) } else { b.0.total_cmp(&a.0) });
    let tick: HashMap<u32, &str> = list().map(|x| (x.1, x.0.split(' ').next().unwrap_or(""))).collect();
    v.big = hit.len().to_string();
    v.sub = format!("companies of {}", all.len());
    v.rows = hit.iter().take(300).map(|(_, c, x)| { let k = tick.get(c).copied().unwrap_or(""); let mut l = Line::new([k.to_string(), x.name.clone()].into_iter().chain(BY.iter().map(|b| b.3(x).map_or(String::new(), |y| if b.0 == "LEVERAGE" { format!("{y:.1}") } else if b.2 { format!("{y:.1}%") } else { money(y) }))).collect()).go(format!("COMPANY {}", if k.is_empty() { c.to_string() } else { k.into() })); for (i, b) in BY.iter().enumerate() { if b.3(x).is_some_and(|y| y < 0.0) { l = l.sign(i + 2, -1.0); } } l }).collect();
    v
}
pub fn compare(_: &mut App, r: &Req) -> View {
    let firms: Vec<Firm> = r.args.iter().filter_map(|a| by_ticker(a)).take(7).collect();
    if firms.is_empty() { return View::say("Companies Compared", "Write the tickers behind the command: COMPARE AAPL MSFT GOOGL"); }
    let got: Vec<(Option<Arc<Book>>, Doc)> = firms.iter().map(|f| book(f.cik)).collect();
    let docs: Vec<&Doc> = got.iter().map(|g| &g.1).collect();
    let heads: Vec<String> = firms.iter().map(|f| format!(">{}", f.ticker)).collect();
    let mut cols = vec![("Last four quarters", 200)];
    cols.extend(heads.iter().map(|h| (h.as_str(), 95)));
    let mut v = View::say("Companies Compared", web::credit(&docs, &format!("{SEC} Prices of shares are not part of these data."))).cols(&cols);
    waits(&mut v, &docs, 600);
    type Get = fn(&Book) -> Option<f64>;
    let old = |b: &Book, n: &str| { let q = quarters(b, n); let l = q.len(); (l >= 8).then(|| q[l - 8..l - 4].iter().map(|p| p.v).sum::<f64>()) };
    fn y(b: &Book, n: &str) -> Option<f64> { year_now(b, n) }
    fn l(b: &Book, n: &str) -> Option<f64> { newest(b, n).map(|p| p.v) }
    let rows: [(&str, bool, Get); 13] = [
        ("Revenue", false, |b| y(b, "Revenue")), ("Gross margin", true, |b| part(y(b, "Gross profit").or_else(|| Some(y(b, "Revenue")? - y(b, "Cost of sales")?)), y(b, "Revenue"))), ("Operating margin", true, |b| part(y(b, "Operating profit"), y(b, "Revenue"))), ("Net profit", false, |b| y(b, "Net profit")), ("Net margin", true, |b| part(y(b, "Net profit"), y(b, "Revenue"))),
        ("Profit a share", false, |b| y(b, "Profit a share")), ("Free cash", false, |b| Some(y(b, "Cash from business")? - y(b, "Investment").unwrap_or(0.0))), ("Research by revenue", true, |b| part(y(b, "Research"), y(b, "Revenue"))), ("Return on equity", true, |b| part(y(b, "Net profit"), l(b, "Equity"))), ("Return on assets", true, |b| part(y(b, "Net profit"), l(b, "All assets"))),
        ("Cash", false, |b| l(b, "Cash")), ("Long-term debt", false, |b| l(b, "Long-term debt")), ("Shares", false, |b| l(b, "Shares")),
    ];
    let mut line = |n: &str, percent: bool, f: &dyn Fn(&Book) -> Option<f64>| {
        let x: Vec<Option<f64>> = got.iter().map(|g| g.0.as_ref().and_then(|b| f(b))).collect();
        v.rows.push(Line::new(std::iter::once(n.to_string()).chain(x.iter().map(|x| if percent { pc(*x) } else { m(*x) })).collect()));
    };
    line("Growth of revenue", true, &|b| grown(year_now(b, "Revenue"), old(b, "Revenue")));
    for (n, p, f) in rows { line(n, p, &f); }
    let g: Vec<(String, Vec<(f64, f64)>)> = firms.iter().zip(&got).filter_map(|(f, g)| { let q = quarters(g.0.as_ref()?, "Revenue"); let n = q.len().saturating_sub(20); let first = q.get(n)?.v; (first > 0.0).then(|| (f.ticker.to_string(), q[n..].iter().map(|p| (p.to as f64, p.v / first * 100.0)).collect())) }).take(4).collect();
    if !g.is_empty() { v.sub = text("Revenue by quarter, the first one is 100"); let (names, lines) = g.into_iter().unzip(); v.graph = Some(Graph { names, lines, digits: 0, ..Default::default() }); }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(t: &str) -> i64 { iso(t).unwrap() }
    #[test]
    fn quarters_come_out_of_what_was_reported_since_the_beginning_of_the_year() {
        let t = r#"{"cik":1,"facts":{"us-gaap":{"NetIncomeLoss":{"label":"a \"b\"","units":{"USD":[
            {"start":"2025-01-01","end":"2025-03-31","val":10,"filed":"2025-05-01"},{"start":"2025-01-01","end":"2025-06-30","val":25,"filed":"2025-08-01"},
            {"start":"2025-01-01","end":"2025-09-30","val":45,"filed":"2025-11-01"},{"start":"2025-01-01","end":"2025-12-31","val":70,"filed":"2026-02-01"},
            {"start":"2025-01-01","end":"2025-12-31","val":71,"filed":"2027-02-01"}]}},"Assets":{"units":{"USD":[{"end":"2025-12-31","val":500,"filed":"2026-02-01"}]}}}}}"#;
        let b = read(t).unwrap();
        assert_eq!(quarters(&b, "Net profit").iter().map(|p| p.v).collect::<Vec<_>>(), [10.0, 15.0, 20.0, 26.0]);
        assert_eq!((years(&b, "Net profit").len(), years(&b, "Net profit")[0].v, year_now(&b, "Net profit")), (1, 71.0, Some(71.0)));
        assert_eq!((on(&b, "All assets", d("2025-12-31")), newest(&b, "All assets").unwrap().v), (Some(500.0), 500.0));
    }
    #[test]
    fn a_split_shows_in_what_was_told_again() {
        let t = r#"{"facts":{"us-gaap":{"EarningsPerShareDiluted":{"units":{"USD/shares":[
            {"start":"2018-01-01","end":"2018-12-31","val":8,"filed":"2019-02-01"},{"start":"2019-01-01","end":"2019-12-31","val":12,"filed":"2020-02-01"},{"start":"2019-01-01","end":"2019-12-31","val":3,"filed":"2021-02-01"}]}},
            "StockholdersEquityNoteStockSplitConversionRatio1":{"units":{"pure":[{"end":"2020-08-28","val":4},{"end":"2020-09-30","val":4},{"end":"2017-05-01","val":2}]}}}}}"#;
        assert_eq!(years(&read(t).unwrap(), "Profit a share").iter().map(|p| p.v).collect::<Vec<_>>(), [2.0, 3.0]);
    }
    #[test]
    fn money_and_rules_are_read_and_written() {
        assert_eq!([478_834_000_000.0, -9_991_000_000.0, 8.98, 12.0, 1_500_000.0].map(money), ["478.8B", "-9.99B", "8.98", "12", "1.50M"]);
        assert_eq!((rule("REVENUE>5B"), rule("MARGIN<=12.5%"), rule("X>1"), rule("GROWTH")), (Some((0, true, 5e9)), Some((3, false, 12.5)), None, None));
    }
    #[test]
    fn the_list_knows_large_companies() {
        assert!(list().count() > 1500);
        assert_eq!((by_ticker("AAPL").unwrap().cik, by_ticker("MSFT").unwrap().cik, by_ticker("NOSUCH").is_none()), (320193, 789019, true));
    }
    #[test]
    fn short_interest_and_filings_are_read() {
        let t = "\"accountingYearMonthNumber\",\"symbolCode\",\"issueName\",\"issuerServicesGroupExchangeCode\",\"marketClassCode\",\"currentShortPositionQuantity\",\"previousShortPositionQuantity\",\"stockSplitFlag\",\"averageDailyVolumeQuantity\",\"daysToCoverQuantity\",\"revisionFlag\",\"changePercent\",\"changePreviousNumber\",\"settlementDate\"\n\"20261215\",\"X\",\"X, Inc. Stock\",\"R\",\"NNM\",\"149\",\"164\",,\"36\",\"4.10\",,\"-9.29\",\"-15\",\"2026-12-15\"\n";
        assert_eq!(shorts(t), vec![(d("2026-12-15"), 149.0, 164.0, 36.0, 4.1)]);
        let h = hits(r#"{"hits":{"hits":[{"_id":"0001-26-000009:a.xml","_source":{"ciks":["0000000009","0000320193"],"display_names":["Doe Jane  (CIK 0000000009)","Apple Inc.  (AAPL)  (CIK 0000320193)"],"xsl":"xslF345X05","form":"4","file_date":"2026-12-23","biz_locations":["Cupertino, CA"]}}]}}"#);
        assert_eq!((h[0].link.as_str(), h[0].names[0].as_str()), ("https://www.sec.gov/Archives/edgar/data/320193/000126000009/xslF345X05/a.xml", "Doe Jane"));
        assert_eq!(about("8-K", "2.02,9.01", "8-K"), "results");
    }
    #[test]
    fn safety_and_cost_of_capital() {
        assert!((safety(10.0, 20.0, 10.0, 50.0, 50.0, 100.0) - 3.03).abs() < 1e-9);
        assert!((capital_cost(80.0, 20.0, 10.0, 5.0, 0.2) - 8.8).abs() < 1e-9);
    }
}
