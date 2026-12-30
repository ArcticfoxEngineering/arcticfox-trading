use crate::news::News;
use af_core::store::{civil, days_from_civil, DAY};
use af_core::Nanos;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const SEC: i64 = 1_000_000_000;
const MIN: i64 = 60 * SEC;
const HOUR: i64 = 60 * MIN;

#[derive(Clone, Default)]
pub struct Doc {
    pub text: Arc<str>,
    pub at: Nanos,
    pub why: String,
    pub busy: bool,
    tried: Nanos,
}
static DOCS: Mutex<BTreeMap<String, Doc>> = Mutex::new(BTreeMap::new());
static DIR: OnceLock<PathBuf> = OnceLock::new();
static HOSTS: Mutex<BTreeMap<String, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());

pub fn start(data: &Path) { let d = data.join("Web"); let _ = std::fs::create_dir_all(&d); let _ = DIR.set(d); }

pub fn get(id: &str, url: &str, body: Option<&str>, age: Nanos, due: Nanos) -> Doc { with(id, url, body, String::new(), age, due) }
pub fn with(id: &str, url: &str, body: Option<&str>, head: String, age: Nanos, due: Nanos) -> Doc {
    let (at, url, body) = (url.split('/').nth(2).unwrap_or("").to_string(), url.to_string(), body.map(String::from));
    let pause = if at.contains("gdeltproject") { 6000 } else { 1200 };
    job(id, &at, age, due, pause, move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
        let mut h = af_free::http::Http::default();
        (h.patience, h.head) = (Some(std::time::Duration::from_secs(90)), head);
        rt.block_on(h.get(&url, body.as_deref())).map(|b| String::from_utf8_lossy(&b).into_owned())
    })
}
pub fn job(id: &str, host: &str, age: Nanos, due: Nanos, pause: u64, work: impl FnOnce() -> Result<String, String> + Send + 'static) -> Doc {
    let Some(dir) = DIR.get() else { return Doc::default() };
    let now = crate::data::now();
    let mut docs = DOCS.lock().unwrap();
    let file = dir.join(id);
    let d = docs.entry(id.into()).or_insert_with(|| {
        let at = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map_or(0, |e| now - e.as_nanos() as i64);
        Doc { text: std::fs::read_to_string(&file).unwrap_or_default().into(), at, ..Default::default() }
    });
    let quick = age < MIN;
    let old = now - d.at >= age && (d.why.is_empty() && d.at >= d.tried || now - d.tried >= if quick { MIN } else { 10 * MIN }) || d.at.max(d.tried) < due;
    if d.busy || !old { return d.clone(); }
    (d.busy, d.tried) = (true, now);
    let (id, r, host) = (id.to_string(), d.clone(), host.to_string());
    let one = HOSTS.lock().unwrap().entry(host.clone()).or_default().clone();
    std::thread::spawn(move || {
        let _one = one.lock().unwrap_or_else(|e| e.into_inner());
        let r = work();
        {
            let mut docs = DOCS.lock().unwrap();
            let d = docs.entry(id).or_default();
            d.busy = false;
            match r {
                Ok(b) => {
                    d.text = b.trim_start_matches('\u{feff}').into();
                    (d.at, d.why) = (crate::data::now(), String::new());
                    if !quick { let _ = crate::model::write_safe(&file, &d.text); }
                }
                Err(e) => d.why = if e.contains(" 429") { format!("{} has too much to do now and is asked again in ten minutes", host) } else { e },
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(pause));
    });
    r
}
pub fn busy() -> bool { DOCS.lock().unwrap().values().any(|d| d.busy) }
pub fn credit(docs: &[&Doc], source: &str) -> String {
    if docs.iter().any(|d| d.busy && d.text.is_empty()) { return format!("Reading... {source}"); }
    let bad = docs.iter().find(|d| !d.why.is_empty());
    match bad { Some(d) if d.at > 0 => format!("Not up to date, last read {}: {}. {source}", crate::news::clock(d.at, af_chart::time::UTC, 0) + " UTC", d.why), Some(d) => format!("{}. {source}", d.why), None => source.into() }
}
pub fn key(name: &str) -> Option<String> {
    let t = std::fs::read_to_string("config.toml").ok()?;
    t.lines().find_map(|l| { let (k, v) = l.split_once('=')?; (k.trim() == name).then(|| v.trim().trim_matches('"').to_string()) }).filter(|k| !k.is_empty() && k.chars().all(|c| c.is_ascii_graphic() && c != '"'))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    pub ts: Nanos,
    pub title: String,
    pub link: String,
    pub text: String,
    pub from: &'static str,
    pub cur: &'static str,
}
const FEEDS: [(&str, &str, &str, &str); 5] = [
    ("fed-press.xml", "https://www.federalreserve.gov/feeds/press_all.xml", "Federal Reserve", "USD"),
    ("fed-speeches.xml", "https://www.federalreserve.gov/feeds/speeches.xml", "Federal Reserve", "USD"),
    ("ecb-press.xml", "https://www.ecb.europa.eu/rss/press.html", "ECB", "EUR"),
    ("bea.xml", "https://apps.bea.gov/rss/rss.xml", "BEA", "USD"),
    ("boj.xml", "https://www.boj.or.jp/en/rss/whatsnew.xml", "Bank of Japan", "JPY"),
];
fn inside<'a>(t: &'a str, tag: &str) -> &'a str {
    let Some(i) = t.find(&format!("<{tag}")) else { return "" };
    let Some(a) = t[i..].find('>') else { return "" };
    let t = &t[i + a + 1..];
    t.find(&format!("</{tag}>")).map_or("", |e| &t[..e])
}
pub fn plain(t: &str) -> String {
    let t = t.replace("<![CDATA[", "").replace("]]>", "");
    let (mut s, mut mark) = (String::new(), false);
    for c in t.chars() { match c { '<' => mark = true, '>' if mark => { mark = false; s.push(' '); } _ if !mark => s.push(c), _ => {} } }
    for (a, b) in [("&ndash;", "-"), ("&mdash;", "-"), ("&nbsp;", " "), ("&#160;", " "), ("&quot;", "\""), ("&#39;", "'"), ("&#039;", "'"), ("&rsquo;", "'"), ("&lsquo;", "'"), ("&ldquo;", "\""), ("&rdquo;", "\""), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")] { s = s.replace(a, b); }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
fn month(t: &str) -> Option<u32> { let t = t.trim().to_lowercase(); MONTHS.iter().position(|m| t.starts_with(m)).map(|k| k as u32 + 1) }
fn rfc(t: &str) -> Option<Nanos> {
    let w: Vec<&str> = t.split_once(',').map_or(t, |x| x.1).split_whitespace().collect();
    let c: Vec<i64> = w.get(3)?.split(':').filter_map(|x| x.parse().ok()).collect();
    let zone = match *w.get(4).unwrap_or(&"GMT") { "EST" => -300, "EDT" => -240, z => z.parse::<i64>().map_or(0, |z| z / 100 * 60 + z % 100) };
    Some((days_from_civil(w.get(2)?.parse().ok()?, month(w.get(1)?)?, w.first()?.parse().ok()?) * 1440 + c.first()? * 60 + c.get(1)? - zone) * MIN + c.get(2).unwrap_or(&0) * SEC)
}
fn feed(t: &str, from: &'static str, cur: &'static str) -> Vec<Head> {
    t.split("<item").skip(1).filter_map(|x| {
        let link = plain(inside(x, "link")).replace("http://", "https://");
        Some(Head { ts: rfc(&plain(inside(x, "pubDate")))?, title: plain(inside(x, "title")), link, text: plain(inside(x, "description")), from, cur })
    }).filter(|h| !h.title.is_empty()).collect()
}
type Heads = (i64, Arc<Vec<Head>>);
static HEADS: Mutex<Option<Heads>> = Mutex::new(None);
pub fn heads(due: Nanos) -> (Arc<Vec<Head>>, Vec<Doc>) {
    let docs: Vec<Doc> = FEEDS.iter().map(|f| get(f.0, f.1, None, 5 * MIN, due)).collect();
    let sum = docs.iter().fold(0i64, |s, d| s.wrapping_mul(31).wrapping_add(d.at));
    let mut h = HEADS.lock().unwrap();
    if h.as_ref().is_none_or(|h| h.0 != sum) {
        let mut v: Vec<Head> = FEEDS.iter().zip(&docs).flat_map(|(f, d)| feed(&d.text, f.2, f.3)).collect();
        v.sort_by_key(|h| -h.ts);
        v.dedup_by(|a, b| a.link == b.link);
        *h = Some((sum, Arc::new(v)));
    }
    (h.as_ref().unwrap().1.clone(), docs)
}
pub fn fresh(all: &[Head], words: &[String], since: Nanos) -> Vec<(Head, String)> {
    static SEEN: Mutex<std::collections::BTreeSet<String>> = Mutex::new(std::collections::BTreeSet::new());
    all.iter().filter(|h| h.ts >= since).filter_map(|h| {
        let t = h.title.to_lowercase();
        let w = words.iter().find(|w| t.contains(&w.to_lowercase()))?;
        SEEN.lock().unwrap().insert(h.link.clone()).then(|| (h.clone(), w.clone()))
    }).collect()
}
static NAMED: Mutex<std::collections::BTreeSet<String>> = Mutex::new(std::collections::BTreeSet::new());
pub fn allow(v: impl Iterator<Item = String>) { let mut n = NAMED.lock().unwrap(); if n.len() > 5000 { n.clear(); } n.extend(v); }
pub fn trusted(url: &str) -> bool {
    if url.starts_with("https://") && NAMED.lock().unwrap().contains(url) { return true; }
    let Some(h) = url.strip_prefix("https://").and_then(|u| u.split('/').next()) else { return false };
    ["federalreserve.gov", "ecb.europa.eu", "bea.gov", "boj.or.jp", "bls.gov", "clevelandfed.org", "cftc.gov", "eia.gov", "newyorkfed.org", "treasury.gov", "mof.go.jp", "worldbank.org", "gdeltproject.org", "sec.gov", "finra.org"].iter().any(|d| h == *d || h.strip_suffix(d).is_some_and(|x| x.ends_with('.')))
}
pub fn related(all: &[Head], n: &News, now: Nanos, most: usize) -> Vec<Head> {
    let words: Vec<String> = n.title.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 3 && !matches!(*w, "final" | "prelim" | "advance" | "core" | "rate" | "index" | "change" | "monthly" | "weekly")).map(String::from).collect();
    let near = |h: &&Head| h.cur == n.cur && h.ts <= now && ((h.ts - n.ts).abs() < 15 * MIN || h.ts > n.ts - 7 * DAY && { let t = h.title.to_lowercase(); words.iter().any(|w| t.contains(w.as_str())) });
    all.iter().filter(near).take(most).cloned().collect()
}

fn utc(city: &str, day: i64, minute: i64) -> Nanos {
    let z = af_chart::time::zone_names().position(|n| n.contains(city)).unwrap_or(af_chart::time::UTC);
    let t = (day * 1440 + minute) * MIN;
    t - af_chart::time::offset(z, t - af_chart::time::offset(z, t) * SEC) * SEC
}
fn fomc(t: &str) -> Vec<i64> {
    let (mut v, mut year, mut m) = (vec![], 0i64, String::new());
    for x in t.split('<') {
        if let Some(i) = x.find(" FOMC Meetings") { if let Some(y) = x.get(i.wrapping_sub(4)..i).and_then(|y| y.parse().ok()) { year = y; } }
        if let Some((_, d)) = x.split_once("fomc-meeting__date").and_then(|x| x.1.split_once('>')) {
            let last: String = d.rsplit('-').next().unwrap_or("").trim().chars().take_while(char::is_ascii_digit).collect();
            if let (Ok(d), Some(mo), true) = (last.parse(), month(m.rsplit('/').next().unwrap_or("")), year > 0) { v.push(days_from_civil(year, mo, d)); }
        } else if let Some((_, t)) = x.strip_prefix("strong>").map(|t| ((), t)) { if month(t).is_some() { m = t.to_string(); } }
    }
    v.sort();
    v.dedup();
    v
}
pub fn fed_days() -> (Vec<i64>, Doc) {
    let d = get("fomc.htm", "https://www.federalreserve.gov/monetarypolicy/fomccalendars.htm", None, 24 * HOUR, 0);
    (fomc(&d.text), d)
}
fn council(t: &str) -> Vec<i64> {
    let mut v: Vec<i64> = t.split("<dt>").skip(1).filter_map(|x| {
        let (d, rest) = x.split_once("</dt>")?;
        let day: Vec<i64> = d.trim().split('/').filter_map(|x| x.parse().ok()).collect();
        let what = rest.split("</dd>").next()?;
        let &[d, m, y] = &day[..] else { return None };
        (what.contains(": monetary policy meeting") && what.contains("(Day 2)")).then(|| days_from_civil(y, m as u32, d as u32))
    }).collect();
    v.sort();
    v
}
pub fn ecb_days() -> (Vec<i64>, Doc) {
    let d = get("ecb-meetings.htm", "https://www.ecb.europa.eu/press/calendars/mgcgc/html/index.en.html", None, 24 * HOUR, 0);
    (council(&d.text), d)
}
pub fn schedule() -> (Vec<News>, Vec<Doc>) {
    let ev = |ts, title: &str, cur: &str, impact| News { ts, title: title.into(), cur: cur.into(), impact, forecast: String::new(), previous: String::new() };
    let ((fed, a), (ecb, b)) = (fed_days(), ecb_days());
    let bea = get("bea-dates.json", "https://apps.bea.gov/API/signup/release_dates.json", None, 24 * HOUR, 0);
    let mut v: Vec<News> = fed.iter().map(|d| ev(utc("New York", *d, 14 * 60), "Fed interest rate decision", "USD", 1)).collect();
    v.extend(ecb.iter().map(|d| ev(utc("Brussels", *d, 14 * 60 + 15), "ECB interest rate decision", "EUR", 1)));
    if let Ok(serde_json::Value::Object(j)) = serde_json::from_str(&bea.text) {
        for (k, x) in &j {
            let impact = match k.as_str() { "Gross Domestic Product" | "Personal Income and Outlays" => 1, "U.S. International Trade in Goods and Services" => 2, _ => 3 };
            for t in x["release_dates"].as_array().into_iter().flatten().filter_map(|t| crate::news::when(t.as_str()?)) { v.push(ev(t, k, "USD", impact)); }
        }
    }
    v.sort_by_key(|n| n.ts);
    (v, vec![a, b, bea])
}

pub const BLS: &str = r#"{"seriesid":["CUSR0000SA0","CUUR0000SA0","CUSR0000SA0L1E","CUUR0000SA0L1E","WPSFD4","WPUFD4","WPSFD49104","WPUFD49104","CES0000000001","LNS14000000","CES0500000003","JTS000000000000000JOL"]}"#;
pub const BLS_NOTE: &str = "Source: U.S. Bureau of Labor Statistics. BLS.gov cannot vouch for the data or analyses derived from these data after the data have been retrieved from BLS.gov.";
pub fn bls(due: Nanos) -> Doc { get("bls.json", "https://api.bls.gov/publicAPI/v1/timeseries/data/", Some(BLS), 8 * HOUR, due) }
pub type Series = Vec<(i64, f64)>;
pub fn series(t: &str) -> HashMap<String, Series> {
    let j: serde_json::Value = serde_json::from_str(t).unwrap_or_default();
    j["Results"]["series"].as_array().into_iter().flatten().filter_map(|s| {
        let mut v: Series = s["data"].as_array()?.iter().filter_map(|d| {
            let m: i64 = d["period"].as_str()?.strip_prefix('M')?.parse().ok().filter(|m| (1..=12).contains(m))?;
            Some((d["year"].as_str()?.parse::<i64>().ok()? * 12 + m - 1, d["value"].as_str()?.replace(',', "").parse().ok()?))
        }).collect();
        v.sort_by_key(|x| -x.0);
        Some((s["seriesID"].as_str()?.to_string(), v))
    }).collect()
}
pub fn at(v: &Series, m: i64) -> Option<f64> { v.iter().find(|x| x.0 == m).map(|x| x.1) }
pub fn change(v: &Series, m: i64, months: i64) -> Option<f64> { let (a, b) = (at(v, m)?, at(v, m - months)?); (b != 0.0).then(|| (a / b - 1.0) * 100.0) }
pub fn pce() -> Option<(HashMap<String, Series>, Doc)> {
    let k = key("bea_key")?;
    let y = civil(crate::data::now().div_euclid(DAY)).0;
    let d = get("bea-pce.json", &format!("https://apps.bea.gov/api/data/?UserID={k}&method=GetData&datasetname=NIPA&TableName=T20804&Frequency=M&Year={},{},{y}&ResultFormat=JSON", y - 2, y - 1), None, 12 * HOUR, 0);
    let j: serde_json::Value = serde_json::from_str(&d.text).unwrap_or_default();
    let mut m: HashMap<String, Series> = HashMap::new();
    for r in j["BEAAPI"]["Results"]["Data"].as_array().into_iter().flatten() {
        let t = |k: &str| r[k].as_str().unwrap_or("");
        if let (Some((y, mo)), Ok(v)) = (t("TimePeriod").split_once('M'), t("DataValue").replace(',', "").parse()) { if let (Ok(y), Ok(mo)) = (y.parse::<i64>(), mo.parse::<i64>()) { m.entry(t("LineDescription").into()).or_default().push((y * 12 + mo - 1, v)); } }
    }
    for v in m.values_mut() { v.sort_by_key(|x| -x.0); }
    Some((m, d))
}
pub struct Rates { pub v: HashMap<String, f64>, pub range: Option<(f64, f64)>, pub day: String, pub doc: Doc }
pub const NYFED_NOTE: &str = "Source: Federal Reserve Bank of New York. The SOFR and the EFFR are subject to the Terms of Use posted at newyorkfed.org; the New York Fed does not endorse this program.";
pub fn rates() -> Rates {
    let doc = get("nyfed.json", "https://markets.newyorkfed.org/api/rates/all/latest.json", None, 3 * HOUR, 0);
    let j: serde_json::Value = serde_json::from_str(&doc.text).unwrap_or_default();
    let mut r = Rates { v: HashMap::new(), range: None, day: String::new(), doc };
    for x in j["refRates"].as_array().into_iter().flatten() {
        let (Some(n), Some(p)) = (x["type"].as_str(), x["percentRate"].as_f64()) else { continue };
        r.v.insert(n.into(), p);
        if let (Some(a), Some(b)) = (x["targetRateFrom"].as_f64(), x["targetRateTo"].as_f64()) { (r.range, r.day) = (Some((a, b)), x["effectiveDate"].as_str().unwrap_or("").into()); }
    }
    r
}
fn part(t: &str) -> Option<f64> {
    let (n, f) = t.split_once('-').unwrap_or((t, ""));
    let f = if f.is_empty() { 0.0 } else { let (a, b) = f.split_once('/')?; a.parse::<f64>().ok()? / b.parse::<f64>().ok()? };
    Some(n.parse::<f64>().ok()? + f)
}
fn range(t: &str) -> Option<(f64, f64)> {
    let t = plain(t);
    let t = &t[t.find("target range for the federal funds rate")?..];
    let end = t.match_indices(" percent").find(|(i, _)| !t[i + 8..].starts_with('a'))?.0;
    let w: Vec<&str> = t[..end].split(' ').collect();
    let &[.., a, "to", b] = &w[..] else { return None };
    Some((part(a)?, part(b)?)).filter(|r| r.0 <= r.1 && r.1 < 30.0)
}
pub fn gas(t: &str) -> Option<(i64, f64, f64)> {
    let l = t.lines().find(|l| l.starts_with("Total ("))?;
    let d: Vec<i64> = l.split(['(', ')']).nth(1)?.split('/').filter_map(|x| x.parse().ok()).collect();
    let num = |l: &str| l.split(':').nth(1)?.trim().split(' ').next()?.replace(',', "").parse::<f64>().ok();
    let &[m, day, y] = &d[..] else { return None };
    Some((days_from_civil(2000 + y, m as u32, day as u32), num(l)?, num(t.lines().find(|l| l.starts_with("Net change"))?)?))
}
pub fn gas_doc(due: Nanos) -> Doc { get("eia-gas.txt", "https://ir.eia.gov/ngs/wngsr.txt", None, 6 * HOUR, due) }
pub fn eia(series: &str, due: Nanos) -> Option<(Vec<(i64, f64)>, Doc)> {
    let k = key("eia_key")?;
    let d = get(&format!("eia-{series}.json"), &format!("https://api.eia.gov/v2/seriesid/{series}?api_key={k}"), None, 6 * HOUR, due);
    Some((eia_series(&d.text), d))
}
pub fn eia_series(text: &str) -> Vec<(i64, f64)> {
    let j: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let mut v: Vec<(i64, f64)> = j["response"]["data"].as_array().into_iter().flatten().filter_map(|x| {
        let p: Vec<i64> = x["period"].as_str()?.split('-').filter_map(|x| x.parse().ok()).collect();
        let &[y, m, day] = &p[..] else { return None };
        Some((days_from_civil(y, m as u32, day as u32), x["value"].as_f64().or_else(|| x["value"].as_str()?.parse().ok())?))
    }).collect();
    v.sort_by_key(|x| -x.0);
    v
}

#[derive(Default)]
pub struct Facts { bls: HashMap<String, Series>, bea: Vec<Head>, gas: Option<(i64, f64, f64)>, fed: Option<(Nanos, (f64, f64))>, oil: Vec<(i64, f64)> }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Src { Bls, Bea, Gas, Fed, Oil }
pub fn source(cur: &str, title: &str) -> Option<Src> {
    if cur != "USD" { return None; }
    Some(match title {
        "CPI m/m" | "CPI y/y" | "Core CPI m/m" | "Core CPI y/y" | "PPI m/m" | "PPI y/y" | "Core PPI m/m" | "Core PPI y/y" | "Non-Farm Employment Change" | "Unemployment Rate" | "Average Hourly Earnings m/m" | "Average Hourly Earnings y/y" | "JOLTS Job Openings" => Src::Bls,
        "Personal Income m/m" | "Personal Spending m/m" | "Trade Balance" | "Advance GDP q/q" | "Prelim GDP q/q" | "Final GDP q/q" => Src::Bea,
        "Natural Gas Storage" => Src::Gas,
        "Federal Funds Rate" => Src::Fed,
        "Crude Oil Inventories" if key("eia_key").is_some() => Src::Oil,
        _ => return None,
    })
}
pub fn source_name(f: Src) -> &'static str { match f { Src::Bls => "BLS", Src::Bea => "BEA", Src::Gas | Src::Oil => "EIA", Src::Fed => "Federal Reserve" } }
static FACTS: Mutex<Option<(i64, Arc<Facts>)>> = Mutex::new(None);
pub fn facts(due: &dyn Fn(Src) -> Nanos) -> Arc<Facts> {
    let press = get("fed-policy.xml", "https://www.federalreserve.gov/feeds/press_monetary.xml", None, 30 * MIN, due(Src::Fed));
    let (b, g) = (bls(due(Src::Bls)), gas_doc(due(Src::Gas)));
    let bea = get(FEEDS[3].0, FEEDS[3].1, None, 5 * MIN, due(Src::Bea));
    let oil = eia("PET.WCESTUS1.W", due(Src::Oil));
    let said = feed(&press.text, "", "").into_iter().find(|h| h.title.contains("FOMC statement") && trusted(&h.link));
    let state = said.as_ref().map(|h| get(&format!("fed-{}", h.link.rsplit('/').next().unwrap_or("")), &h.link, None, i64::MAX, 1));
    let sum = [press.at, b.at, g.at, bea.at, oil.as_ref().map_or(0, |o| o.1.at), state.as_ref().map_or(0, |s| s.at)].iter().fold(0i64, |s, d| s.wrapping_mul(31).wrapping_add(*d));
    let mut f = FACTS.lock().unwrap();
    if f.as_ref().is_none_or(|f| f.0 != sum) {
        *f = Some((sum, Arc::new(Facts { bls: series(&b.text), bea: feed(&bea.text, "BEA", "USD"), gas: gas(&g.text), fed: said.zip(state).and_then(|(h, s)| Some((h.ts, range(&s.text)?))), oil: oil.map_or(vec![], |o| o.0) })));
    }
    f.as_ref().unwrap().1.clone()
}
fn bracket(t: &str, after: &str) -> Option<f64> {
    let t = &t[t.find(after)? + after.len()..];
    let (a, b) = t.split_once('(')?;
    let v: f64 = b.split(' ').next()?.parse().ok()?;
    Some(if a.contains("decreased") { -v } else { v })
}
pub fn result(f: &Facts, cur: &str, title: &str, ts: Nanos) -> Option<(String, f64)> {
    let (y, m, _) = civil(ts.div_euclid(DAY));
    let month = y * 12 + m as i64 - 1;
    let pc = |v: f64| { let v = (v * 10.0).round() / 10.0 + 0.0; Some((format!("{v:.1}%"), v)) };
    let bea = |name: &str| f.bea.iter().find(|h| h.title.contains(name) && !h.title.contains("County") && (h.ts - ts).abs() < 12 * HOUR);
    match source(cur, title)? {
        Src::Bls => { let dm = month - if title == "JOLTS Job Openings" { 2 } else { 1 }; bls_num(f, title, dm).map(|v| (bls_fmt(title, v), v)) }
        Src::Bea => match title {
            "Personal Income m/m" => pc(bracket(&bea("Personal Income and Outlays")?.text, "Personal income")?),
            "Personal Spending m/m" => pc(bracket(&bea("Personal Income and Outlays")?.text, "(PCE)")?),
            "Trade Balance" => {
                let t = &bea("International Trade in Goods and Services")?.text;
                let t = &t[t.find("The deficit")?..];
                let x: f64 = t[t.find(" to $")? + 5..].split(' ').next()?.parse().ok()?;
                Some((format!("-{x:.1}B"), -x))
            }
            _ => {
                let t = &bea("GDP")?.text;
                let (a, b) = t.split_once("at an annual rate of ")?;
                let v: f64 = b.split(' ').next()?.parse().ok()?;
                pc(if a.contains("decreased") { -v } else { v })
            }
        },
        Src::Gas => { let (day, _, d) = f.gas?; let age = ts.div_euclid(DAY) - day; ((3..=9).contains(&age)).then(|| (format!("{d:.0}B"), d)) }
        Src::Oil => { let (a, b) = (f.oil.first()?, f.oil.get(1)?); let d = (a.1 - b.1) / 1000.0; ((3..=9).contains(&(ts.div_euclid(DAY) - a.0))).then(|| (format!("{d:.1}M"), d)) }
        Src::Fed => { let (at, r) = f.fed?; ((at - ts).abs() < 3 * HOUR).then(|| (format!("{:.2}%", r.1), r.1)) }
    }
}
fn bls_id(title: &str) -> Option<&'static str> {
    Some(match title {
        "CPI m/m" => "CUSR0000SA0",
        "CPI y/y" => "CUUR0000SA0",
        "Core CPI m/m" => "CUSR0000SA0L1E",
        "Core CPI y/y" => "CUUR0000SA0L1E",
        "PPI m/m" => "WPSFD4",
        "PPI y/y" => "WPUFD4",
        "Core PPI m/m" => "WPSFD49104",
        "Core PPI y/y" => "WPUFD49104",
        "Average Hourly Earnings m/m" | "Average Hourly Earnings y/y" => "CES0500000003",
        "Non-Farm Employment Change" => "CES0000000001",
        "Unemployment Rate" => "LNS14000000",
        "JOLTS Job Openings" => "JTS000000000000000JOL",
        _ => return None,
    })
}
fn bls_num(f: &Facts, title: &str, dm: i64) -> Option<f64> {
    let g = f.bls.get(bls_id(title)?)?;
    Some(match title {
        "Non-Farm Employment Change" => at(g, dm)? - at(g, dm - 1)?,
        "Unemployment Rate" => at(g, dm)?,
        "JOLTS Job Openings" => at(g, dm)? / 1000.0,
        t if t.ends_with("y/y") => change(g, dm, 12)?,
        _ => change(g, dm, 1)?,
    })
}
fn bls_fmt(title: &str, v: f64) -> String {
    match title {
        "Non-Farm Employment Change" => format!("{v:.0}K"),
        "JOLTS Job Openings" => format!("{v:.2}M"),
        _ => { let v = (v * 10.0).round() / 10.0 + 0.0; format!("{v:.1}%") }
    }
}
const MON: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
fn mon_label(m: i64) -> String { format!("{} {}", MON[m.rem_euclid(12) as usize], m.div_euclid(12)) }
fn qtr_label(q: i64) -> String { format!("Q{} {}", q.rem_euclid(4) + 1, q.div_euclid(4)) }
fn date_label(day: i64) -> String { let (y, m, d) = civil(day); format!("{} {} {}", MON[(m - 1) as usize], d, y) }
fn avg(fmt: impl Fn(f64) -> String, rows: &[(String, Option<(String, f64)>)]) -> Option<(String, f64)> {
    let nums: Vec<f64> = rows.iter().filter_map(|(_, r)| r.as_ref().map(|x| x.1)).collect();
    (!nums.is_empty()).then(|| { let a = nums.iter().sum::<f64>() / nums.len() as f64; (fmt(a), a) })
}
type Past = (Vec<(String, Option<(String, f64)>)>, Option<(String, f64)>, Vec<Doc>);
pub fn past(cur: &str, title: &str, n: usize) -> Past {
    let Some(src) = source(cur, title) else { return (vec![], None, vec![]) };
    match src {
        Src::Bls => { let f = facts(&|_| 0); let (r, a) = bls_past(&f, title, n); (r, a, vec![]) }
        Src::Oil => { let f = facts(&|_| 0); let (r, a) = oil_past(&f.oil, n); (r, a, vec![]) }
        Src::Gas => { let f = facts(&|_| 0); (gas_past(&f), None, vec![]) }
        Src::Bea => bea_past(title, n),
        Src::Fed => (vec![], None, vec![]),
    }
}
fn bls_past(f: &Facts, title: &str, n: usize) -> (Vec<(String, Option<(String, f64)>)>, Option<(String, f64)>) {
    let Some(id) = bls_id(title) else { return (vec![], None) };
    let Some(g) = f.bls.get(id) else { return (vec![], None) };
    let Some(newest) = g.iter().map(|x| x.0).max() else { return (vec![], None) };
    let rows: Vec<_> = (0..n as i64).map(|i| { let dm = newest - i; (mon_label(dm), bls_num(f, title, dm).map(|v| (bls_fmt(title, v), v))) }).collect();
    let a = avg(|v| bls_fmt(title, v), &rows);
    (rows, a)
}
fn oil_past(oil: &[(i64, f64)], n: usize) -> (Vec<(String, Option<(String, f64)>)>, Option<(String, f64)>) {
    let mut rows = vec![];
    for i in 0..n {
        let Some(a) = oil.get(i) else { break };
        let val = oil.get(i + 1).filter(|b| (a.0 - b.0 - 7).abs() <= 1).map(|b| { let d = (a.1 - b.1) / 1000.0; (format!("{d:.1}M"), d) });
        rows.push((date_label(a.0), val));
    }
    let a = avg(|v| format!("{v:.1}M"), &rows);
    (rows, a)
}
fn gas_past(f: &Facts) -> Vec<(String, Option<(String, f64)>)> {
    f.gas.map(|(day, _, d)| vec![(date_label(day), Some((format!("{d:.0}B"), d)))]).unwrap_or_default()
}
pub fn nipa(table: &str, freq: char, back: i64) -> Option<(HashMap<String, Series>, Doc)> {
    let k = key("bea_key")?;
    let y = civil(crate::data::now().div_euclid(DAY)).0;
    let years = (y - back..=y).map(|x| x.to_string()).collect::<Vec<_>>().join(",");
    let d = get(&format!("bea-{table}.json"), &format!("https://apps.bea.gov/api/data/?UserID={k}&method=GetData&datasetname=NIPA&TableName={table}&Frequency={freq}&Year={years}&ResultFormat=JSON"), None, 12 * HOUR, 0);
    let j: serde_json::Value = serde_json::from_str(&d.text).unwrap_or_default();
    let mut m: HashMap<String, Series> = HashMap::new();
    for r in j["BEAAPI"]["Results"]["Data"].as_array().into_iter().flatten() {
        let t = |k: &str| r[k].as_str().unwrap_or("");
        let Ok(v) = t("DataValue").replace(',', "").parse::<f64>() else { continue };
        if let Some((ys, ps)) = t("TimePeriod").split_once(freq) {
            if let (Ok(ys), Ok(ps)) = (ys.parse::<i64>(), ps.parse::<i64>()) {
                let idx = if freq == 'M' { ys * 12 + ps - 1 } else { ys * 4 + ps - 1 };
                m.entry(t("SeriesCode").into()).or_default().push((idx, v));
            }
        }
    }
    for v in m.values_mut() { v.sort_by_key(|x| -x.0); }
    Some((m, d))
}
fn bea_past(title: &str, n: usize) -> Past {
    let mm = |table: &str, code: &str| -> Past {
        let Some((m, d)) = nipa(table, 'M', 3) else { return (vec![], None, vec![]) };
        let Some(g) = m.get(code) else { return (vec![], None, vec![d]) };
        let Some(newest) = g.iter().map(|x| x.0).max() else { return (vec![], None, vec![d]) };
        let rows: Vec<_> = (0..n as i64).map(|i| { let dm = newest - i; (mon_label(dm), change(g, dm, 1).map(|v| { let v = (v * 10.0).round() / 10.0 + 0.0; (format!("{v:.1}%"), v) })) }).collect();
        let a = avg(|v| { let v = (v * 10.0).round() / 10.0 + 0.0; format!("{v:.1}%") }, &rows);
        (rows, a, vec![d])
    };
    match title {
        "Personal Income m/m" => mm("T20600", "A065RC"),
        "Personal Spending m/m" => mm("T20600", "DPCERC"),
        "Advance GDP q/q" | "Prelim GDP q/q" | "Final GDP q/q" => {
            let Some((m, d)) = nipa("T10101", 'Q', 3) else { return (vec![], None, vec![]) };
            let Some(g) = m.get("A191RL") else { return (vec![], None, vec![d]) };
            let rows: Vec<_> = g.iter().take(n).map(|(q, v)| (qtr_label(*q), Some((format!("{v:.1}%"), *v)))).collect();
            let a = avg(|v| format!("{v:.1}%"), &rows);
            (rows, a, vec![d])
        }
        _ => (vec![], None, vec![]),
    }
}
pub fn needs(cur: &str, title: &str) -> Option<&'static str> {
    if cur != "USD" { return None; }
    if title == "Crude Oil Inventories" && key("eia_key").is_none() { return Some("eia_key"); }
    if matches!(source(cur, title), Some(Src::Bea)) && key("bea_key").is_none() { return Some("bea_key"); }
    None
}
pub const USD_RELEASES: [&str; 22] = ["CPI m/m", "CPI y/y", "Core CPI m/m", "Core CPI y/y", "PPI m/m", "PPI y/y", "Core PPI m/m", "Core PPI y/y", "Non-Farm Employment Change", "Unemployment Rate", "Average Hourly Earnings m/m", "Average Hourly Earnings y/y", "JOLTS Job Openings", "Personal Income m/m", "Personal Spending m/m", "Trade Balance", "Advance GDP q/q", "Prelim GDP q/q", "Final GDP q/q", "Natural Gas Storage", "Federal Funds Rate", "Crude Oil Inventories"];
pub fn number(t: &str) -> Option<f64> { t.trim().trim_start_matches('<').trim_end_matches(|c: char| !c.is_ascii_digit()).replace(',', "").parse().ok() }
const TRIES: [i64; 7] = [3, 20, 45, 90, 180, 420, 900];
pub fn due(v: &[News], now: Nanos) -> HashMap<u8, Nanos> {
    let mut m = HashMap::new();
    for n in v.iter().filter(|n| (n.ts..n.ts + 20 * MIN).contains(&now)) {
        if let (Some(s), Some(t)) = (source(&n.cur, &n.title), TRIES.iter().rev().find(|t| n.ts + **t * SEC <= now)) { let d = m.entry(s as u8).or_insert(0); *d = (*d).max(n.ts + t * SEC); }
    }
    m
}
pub fn results(v: &[News], now: Nanos) -> Vec<Option<(String, f64)>> {
    if !v.iter().any(|n| n.ts <= now && source(&n.cur, &n.title).is_some()) { return vec![None; v.len()]; }
    let d = due(v, now);
    let mut f = FACTS.lock().unwrap().as_ref().map(|f| f.1.clone()).unwrap_or_default();
    let open: Vec<u8> = v.iter().filter(|n| n.ts <= now && result(&f, &n.cur, &n.title, n.ts).is_none()).filter_map(|n| source(&n.cur, &n.title)).map(|s| s as u8).collect();
    f = facts(&|s| if open.contains(&(s as u8)) { d.get(&(s as u8)).copied().unwrap_or(0) } else { 0 });
    v.iter().map(|n| if n.ts <= now { result(&f, &n.cur, &n.title, n.ts) } else { None }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(y: i64, m: u32, d: u32, h: i64, min: i64) -> Nanos { (days_from_civil(y, m, d) * 1440 + h * 60 + min) * MIN }
    #[test]
    fn eia_reads_string_or_number_values_and_survives_an_error_body() {
        let v = eia_series(r#"{"response":{"data":[{"period":"2026-12-19","value":"1200"},{"period":"2026-12-12","value":400.5}]}}"#);
        assert_eq!(v, [(days_from_civil(2026, 12, 19), 1200.0), (days_from_civil(2026, 12, 12), 400.5)]);
        assert!(eia_series(r#"{"error":"invalid or missing api_key"}"#).is_empty());
        assert!(eia_series("not json").is_empty());
    }
    #[test]
    fn past_results_walk_the_series_and_mark_a_gap() {
        let base = 2024 * 12;
        let mut cpi: Series = (0..=34i64).filter(|mm| base + mm != 2025 * 12 + 9).map(|mm| (base + mm, 100.0 + mm as f64)).collect();
        cpi.sort_by_key(|x| -x.0);
        let bls = [("CUUR0000SA0".to_string(), cpi)].into_iter().collect();
        let f = Facts { bls, ..Default::default() };
        let (rows, mean) = bls_past(&f, "CPI y/y", 12);
        assert_eq!(rows.len(), 12);
        assert_eq!(rows[0].0, "Nov 2026");
        let none: Vec<&str> = rows.iter().filter(|(_, r)| r.is_none()).map(|(p, _)| p.as_str()).collect();
        assert_eq!(none, ["Oct 2026"]);
        assert_eq!(rows.iter().filter(|(_, r)| r.is_some()).count(), 11);
        assert!(mean.is_some());
    }
    #[test]
    fn oil_history_breaks_on_a_missing_week() {
        let day = |y, m, d| days_from_civil(y, m, d);
        let oil = vec![(day(2026, 12, 26), 400.0), (day(2026, 12, 19), 410.0), (day(2026, 12, 5), 420.0), (day(2026, 11, 28), 430.0)];
        let (rows, _) = oil_past(&oil, 4);
        assert_eq!(rows.len(), 4);
        assert!(rows[0].1.is_some());
        assert!(rows[1].1.is_none());
        assert!(rows[2].1.is_some());
        assert!(rows[3].1.is_none());
    }
    #[test]
    fn feeds_and_meeting_days_are_read() {
        let v = feed("<rss><item name=\"x\"><title>A &amp; B</title><link><![CDATA[http://www.boj.or.jp/a]]></link><description><![CDATA[<p>It rose (0.3 percent)</p>]]></description><pubDate>Wed, 23 Dec 2026 08:30:00 EST</pubDate></item><item><title>No time</title></item></rss>", "BEA", "USD");
        assert_eq!(v, [Head { ts: t(2026, 12, 23, 13, 30), title: "A & B".into(), link: "https://www.boj.or.jp/a".into(), text: "It rose (0.3 percent)".into(), from: "BEA", cur: "USD" }]);
        assert_eq!(rfc("Thu, 24 Dec 2026 08:00:00 +0100"), Some(t(2026, 12, 24, 7, 0)));
        let page = "<a id=\"1\">2027 FOMC Meetings</a><div class=\"fomc-meeting__month x\"><strong>January</strong></div><div class=\"fomc-meeting__date y\">26-27</div><strong>Apr/May</strong><div class=\"fomc-meeting__date\">30-1*</div>";
        assert_eq!(fomc(page), [days_from_civil(2027, 1, 27), days_from_civil(2027, 5, 1)]);
        assert_eq!(council("<dt> \n04/02/2027\n</dt>\n<dd>Governing Council of the ECB: monetary policy meeting in Frankfurt (Day 2), followed</dd><dt>24/02/2027</dt><dd>Governing Council of the ECB: non-monetary policy meeting (Day 2)</dd>"), [days_from_civil(2027, 2, 4)]);
        assert_eq!((utc("New York", days_from_civil(2027, 1, 27), 840), utc("New York", days_from_civil(2027, 6, 16), 840)), (t(2027, 1, 27, 19, 0), t(2027, 6, 16, 18, 0)));
        assert!(trusted("https://www.bea.gov/x") && !trusted("https://bea.gov.example.com/") && !trusted("https://notbea.gov/") && !trusted("file:///c:/x"));
    }
    #[test]
    fn results_come_only_from_their_own_release() {
        let bls = r#"{"Results":{"series":[{"seriesID":"CUSR0000SA0","data":[{"year":"2026","period":"M11","value":"337.196"},{"year":"2026","period":"M10","value":"337.476"}]},{"seriesID":"CES0000000001","data":[{"year":"2026","period":"M11","value":"159209"},{"year":"2026","period":"M10","value":"159215"}]}]}}"#;
        let item = |title: &str, text: &str| Head { ts: t(2026, 12, 23, 13, 30), title: title.into(), link: String::new(), text: text.into(), from: "BEA", cur: "USD" };
        let f = Facts {
            bls: series(bls),
            bea: vec![item("Personal Income and Outlays, November 2026", "Personal income decreased $94.3 billion (0.3 percent at a monthly rate) in November. personal consumption expenditures (PCE) increased $89.2 billion (0.4 percent)."), item("GDP, (Third Estimate)", "Real gross domestic product (GDP) increased at an annual rate of 4.3 percent in"), item("U.S. International Trade in Goods and Services, October", "The deficit increased from $104.5 billion in September (revised) to $120.3 billion in October")],
            gas: gas("EIA\nTotal (12/18/26): 3,655 Bcf \nTotal (12/11/26): 3,756 Bcf \nNet change: -101 Bcf \n"),
            fed: range("<p>raise the target range for the federal funds rate by 1/4 percentage point to 4 to 4-1/4 percent, in support</p>").map(|r| (t(2026, 12, 9, 19, 0), r)),
            oil: vec![],
        };
        let r = |n: &str, ts| result(&f, "USD", n, ts).map(|r| r.0);
        assert_eq!(r("CPI m/m", t(2026, 12, 10, 13, 30)).as_deref(), Some("-0.1%"));
        assert_eq!(r("CPI m/m", t(2027, 1, 13, 13, 30)), None);
        assert_eq!(r("Non-Farm Employment Change", t(2026, 12, 4, 13, 30)).as_deref(), Some("-6K"));
        let ts = t(2026, 12, 23, 13, 30);
        assert_eq!([r("Personal Income m/m", ts), r("Personal Spending m/m", ts), r("Final GDP q/q", ts), r("Trade Balance", ts)].map(Option::unwrap), ["-0.3%", "0.4%", "4.3%", "-120.3B"]);
        assert_eq!(r("Personal Income m/m", ts - 30 * DAY), None);
        assert_eq!(r("Natural Gas Storage", t(2026, 12, 24, 15, 30)).as_deref(), Some("-101B"));
        assert_eq!(r("Natural Gas Storage", t(2026, 12, 31, 15, 30)), None);
        assert_eq!(r("Federal Funds Rate", t(2026, 12, 9, 19, 0)).as_deref(), Some("4.25%"));
        assert_eq!(r("ISM Services PMI", ts), None);
        assert_eq!((number("0.3%"), number("-98B"), number("<0.10%"), number("")), (Some(0.3), Some(-98.0), Some(0.1), None));
    }
    #[test]
    fn sources_are_asked_some_times_after_a_release_and_no_more() {
        let n = News { ts: t(2026, 12, 10, 13, 30), title: "CPI m/m".into(), cur: "USD".into(), impact: 1, forecast: String::new(), previous: String::new() };
        let d = |s: i64| due(std::slice::from_ref(&n), n.ts + s * SEC).get(&(Src::Bls as u8)).map(|d| (d - n.ts) / SEC);
        assert_eq!([d(-5), d(1), d(4), d(50), d(1000), d(1300)], [None, None, Some(3), Some(45), Some(900), None]);
    }
}
