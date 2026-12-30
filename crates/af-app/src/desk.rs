use crate::data::now;
use crate::model::{show, vol};
use crate::term::{big, day_text, facts, last, signed, today, Graph, Line, Req, View};
use crate::web;
use crate::{futures, news, App};
use af_core::store::{civil, days_from_civil, DAY};
use af_core::{Hist, Nanos};
use std::collections::BTreeMap;

const SEC: i64 = 1_000_000_000;
pub const NO_ADVICE: &str = "Worked out by this program; no advice.";

pub fn waits(v: &mut View, docs: &[&web::Doc], every: i64) { v.live = true; v.every = if docs.iter().any(|d| d.busy) || web::busy() { 1 } else { every }; }
pub fn text(s: &str) -> String { s.into() }
fn page(url: &str, name: &str) -> Line { Line::wide(name).go(url) }

fn headlines(v: &mut View, all: &[web::Head], zone: usize, most: usize) {
    let n = v.cols.len();
    v.rows.extend(all.iter().take(most).map(|h| { let mut l = Line::new(vec![news::clock(h.ts, zone, now()), h.title.clone(), h.from.into()]).go(h.link.clone()); l.cells.truncate(n); l }));
}
pub fn news(a: &mut App, r: &Req) -> View {
    let t = r.text().to_lowercase();
    let (all, docs) = web::heads(0);
    let hit: Vec<web::Head> = all.iter().filter(|h| t.split(' ').all(|w| h.title.to_lowercase().contains(w) || h.from.to_lowercase().contains(w))).cloned().collect();
    let docs: Vec<&web::Doc> = docs.iter().collect();
    let mut v = View::say(&if t.is_empty() { text("Official News") } else { format!("Official News: {t}") }, web::credit(&docs, "Announcements of the Federal Reserve, ECB, BEA and Bank of Japan. A line opens its page. WATCH ADD word gives an alert.")).cols(&[("Time", 110), ("Announcement", 480), ("From", 110)]);
    waits(&mut v, &docs, 60);
    headlines(&mut v, &hit, a.set.zone, 200);
    v
}
pub fn watch(a: &mut App, r: &Req) -> View {
    let t = r.args.get(1..).unwrap_or(&[]).join(" ");
    match r.args.first().map(String::as_str) {
        Some("ADD") if r.first && !t.is_empty() => { if !a.set.term_words.contains(&t) { a.set.term_words.push(t); a.save_settings(); } }
        Some("REMOVE" | "DEL") if r.first => { a.set.term_words.retain(|w| *w != t); a.save_settings(); }
        _ => {}
    }
    let mut v = View::say("News Alerts", "An alert comes when an official announcement has one of these words in its title. WATCH ADD word adds one, WATCH REMOVE word takes it away.").cols(&[("Word", 200), ("Announcements now", 160)]);
    let (all, _) = web::heads(0);
    v.rows = a.set.term_words.iter().map(|w| { let l = w.to_lowercase(); Line::new(vec![w.clone(), all.iter().filter(|h| h.title.to_lowercase().contains(&l)).count().to_string()]).go(format!("NEWS {w}")) }).collect();
    v
}
const COUNTRIES: [(&str, &str); 9] = [("USD", "US USA UNITED STATES AMERICA"), ("EUR", "EU EURO EUROPE GERMANY"), ("JPY", "JP JAPAN"), ("GBP", "UK BRITAIN"), ("CAD", "CANADA"), ("AUD", "AUSTRALIA"), ("NZD", "ZEALAND"), ("CHF", "SWITZERLAND"), ("CNY", "CHINA")];
pub fn calendar(a: &mut App, r: &Req) -> View {
    news::keep(now());
    let cur: Vec<&str> = r.args.iter().filter_map(|w| COUNTRIES.iter().find(|c| c.0 == w || c.1.split(' ').any(|x| x == w)).map(|c| c.0)).collect();
    let (only, all, zone, ahead) = (r.args.iter().any(|w| w == "TODAY"), r.args.iter().any(|w| w == "ALL"), a.set.zone, r.args.iter().any(|w| w == "NEXT"));
    let (mut v, why) = news::week();
    let end = v.last().map_or(now(), |n| n.ts);
    let (plan, docs) = web::schedule();
    let docs: Vec<&web::Doc> = docs.iter().collect();
    v.extend(plan.into_iter().filter(|n| n.ts > end + 3600 * SEC && n.ts < now() + 120 * DAY));
    let local = |t: i64| (t.div_euclid(SEC) + af_chart::time::offset(zone, t)).div_euclid(86_400);
    let here = local(now());
    v.retain(|n| (cur.is_empty() || cur.contains(&n.cur.as_str())) && (!only || local(n.ts) == here) && (all || n.impact != 3) && (!ahead || n.ts > now() - 3600 * SEC));
    let got = web::results(&v, now());
    let note = web::credit(&docs, "Forecasts and previous values of this week: Forex Factory. Results: BLS, BEA, EIA and Federal Reserve, a dash where no official source is read. CALENDAR TODAY, CALENDAR NEXT, CALENDAR US or CALENDAR ALL shows a choice.");
    let mut o = View::say(if only { "Economic Calendar: Today" } else { "Economic Calendar" }, if why.is_empty() { note } else { format!("{why}. {note}") }).cols(&[("Time", 60), ("Cur", 45), ("Release", 280), (">Forecast", 75), (">Result", 75), (">Previous", 75)]);
    waits(&mut o, &docs, 20);
    let (mut day, mut next) = (i64::MIN, false);
    for (n, r) in v.iter().zip(got) {
        let d = local(n.ts);
        if d != day { day = d; o.rows.push(Line::head(&format!("{} {}{}", ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"][d.rem_euclid(7) as usize], day_text(d), if d == here { ", today" } else { "" }))); }
        let clock = news::clock(n.ts, zone, n.ts);
        let coming = n.ts > now() && !next && n.impact != 4;
        next |= coming;
        let what = if coming { let m = (n.ts - now()) / (60 * SEC); if m < 1440 { format!("{}  (next, {})", n.title, if m < 60 { format!("in {m} min") } else { format!("in {} h {:02} min", m / 60, m % 60) }) } else { n.title.clone() } } else { n.title.clone() };
        let shown = r.as_ref().map_or(if n.ts <= now() && n.impact != 4 { text("-") } else { String::new() }, |r| r.0.clone());
        o.rows.push(Line::new(vec![clock, n.cur.clone(), what, n.forecast.clone(), shown, n.previous.clone()]).go(format!("RELEASE {}", n.title.to_uppercase())));
    }
    o
}
fn pick(all: Vec<news::News>, t: &str, now: Nanos) -> Option<news::News> {
    if t.is_empty() { return None; }
    let n = all.into_iter().filter(|n| n.title.to_uppercase().contains(t)).min_by_key(|n| (n.title.to_uppercase() != t, n.cur != "USD", (n.ts - now).abs()))?;
    let other = n.cur != "USD" && n.title.to_uppercase() != t && web::USD_RELEASES.iter().any(|r| r.to_uppercase().contains(t));
    (!other).then_some(n)
}

pub fn release(a: &mut App, r: &Req) -> View {
    let t = r.text();
    let now = now();
    news::keep(now);
    let (all, _) = news::week();
    let this_week = pick(all, &t, now);
    let scheduled = this_week.is_some();
    let Some(n) = this_week.or_else(|| (!t.is_empty()).then(|| web::USD_RELEASES.iter().find(|r| r.to_uppercase().contains(&t)).map(|r| news::News { ts: now, title: (*r).to_string(), cur: "USD".into(), impact: 3, forecast: String::new(), previous: String::new() })).flatten()) else {
        return View::say(if t.is_empty() { "Release" } else { &t }, "No release has this name. CALENDAR lists them.").again(news::busy());
    };
    let got = if scheduled { web::results(std::slice::from_ref(&n), now).remove(0) } else { None };
    let mut v = View::say(&format!("{} {}", n.cur, n.title), "").cols(&[("", 130), ("", 300)]);
    v.live = true;
    let from = web::source(&n.cur, &n.title);
    let vs = got.as_ref().and_then(|g| Some((g.1 - web::number(&n.forecast)?, n.forecast.trim_start_matches(|c: char| !c.is_ascii_alphabetic() && c != '%').to_string())));
    if let Some(g) = &got { v.big = g.0.clone(); v.sub = vs.map_or(String::new(), |(d, u)| if d.abs() < 1e-9 { text("as forecast") } else { format!("{}{u} {} forecast", big(d.abs()), if d > 0.0 { "above" } else { "below" }) }); }
    let or = |s: &str| if s.is_empty() { text("none") } else { s.to_string() };
    let mut put = |a: &str, b: String| v.rows.push(Line::new(vec![a.into(), b]));
    if scheduled {
        put("Time", news::clock(n.ts, a.set.zone, 0));
        put("Forecast", or(&n.forecast));
        put("Previous", or(&n.previous));
        put("Result", got.as_ref().map_or(if n.ts > now { text("not published yet") } else { match from { Some(_) => text("waiting for the number"), None => text("no official source of it is read") } }, |g| g.0.clone()));
        put("Forecast from", text("Forex Factory, weekly file"));
        put("Result from", from.map_or(text("-"), |f| web::source_name(f).into()));
    } else {
        put("This week", text("not scheduled; past results below"));
        put("Result from", from.map_or(text("-"), |f| web::source_name(f).into()));
    }
    let (hist, mean, docs) = web::past(&n.cur, &n.title, 12);
    waits(&mut v, &docs.iter().collect::<Vec<_>>(), 300);
    v.rows.push(Line::head("Past Results"));
    if hist.is_empty() {
        let msg = web::needs(&n.cur, &n.title).map(|k| format!("Needs {k} in config.toml.")).unwrap_or_else(|| if from.is_some() { text("History from the official series is on its way.") } else { text("No official source of it is read.") });
        v.rows.push(Line::new(vec![String::new(), msg]));
    } else {
        for (period, res) in &hist { v.rows.push(Line::new(vec![period.clone(), res.as_ref().map_or(text("-"), |x| x.0.clone())])); }
        if let Some((m, _)) = &mean { let got = hist.iter().filter(|(_, r)| r.is_some()).count(); v.rows.push(Line::new(vec![format!("Average of {got}"), m.clone()])); }
        v.rows.push(Line::new(vec![String::new(), text("Reference periods, not release days. Values as revised today.")]));
    }
    v.rows.push(Line::head("Announcements"));
    let (heads, _) = web::heads(0);
    let rel = web::related(&heads, &n, now, 8);
    v.rows.extend(rel.iter().map(|h| Line::new(vec![news::clock(h.ts, a.set.zone, now), h.title.clone()]).go(h.link.clone())));
    v
}

pub fn fed(a: &mut App, _: &Req) -> View {
    let r = web::rates();
    let (days, d) = web::fed_days();
    let (heads, _) = web::heads(0);
    let mut v = View::say("Federal Reserve", web::credit(&[&r.doc, &d], &format!("Source: Board of Governors of the Federal Reserve System. {}", web::NYFED_NOTE))).cols(&[("", 160), ("", 430)]);
    waits(&mut v, &[&r.doc, &d], 300);
    if let Some((lo, hi)) = r.range { v.big = format!("{lo:.2} - {hi:.2}%"); v.sub = format!("target range on {}", r.day); }
    for (k, n) in [("EFFR", "Effective Fed Funds"), ("SOFR", "SOFR"), ("OBFR", "Overnight Bank Funding"), ("TGCR", "Tri-Party Repo"), ("BGCR", "Broad Collateral Repo")] { if let Some(x) = r.v.get(k) { v.rows.push(Line::new(vec![n.into(), format!("{x:.2}%")])); } }
    v.rows.push(Line::head("Next Meetings End"));
    v.rows.extend(days.iter().filter(|d| **d >= today()).take(6).map(|d| Line::new(vec![day_text(*d), crate::term::left(*d)]).go("RATES")));
    v.rows.push(Line::head("Pages"));
    for (c, t) in [("RATES", "Chances of the next decisions from futures"), ("TAYLOR", "Rate by the Taylor rule"), ("INFLATION", "Consumer and producer prices")] { v.rows.push(Line::new(vec![c.into(), t.into()]).go(c)); }
    v.rows.push(Line::head("Announcements and Speeches"));
    let mine: Vec<web::Head> = heads.iter().filter(|h| h.from == "Federal Reserve").cloned().collect();
    headlines(&mut v, &mine, a.set.zone, 40);
    v
}
pub fn ecb(a: &mut App, _: &Req) -> View {
    let k = web::get("ecb-rates.csv", "https://data-api.ecb.europa.eu/service/data/FM/D.U2.EUR.4F.KR.MRR_FR+MLFR+DFR.LEV?format=csvdata&lastNObservations=1&detail=dataonly", None, 6 * 3600 * SEC, 0);
    let e = web::get("ecb-estr.csv", "https://data-api.ecb.europa.eu/service/data/EST/B.EU000A2X2A25.WT?format=csvdata&lastNObservations=1&detail=dataonly", None, 6 * 3600 * SEC, 0);
    let (days, d) = web::ecb_days();
    let (heads, _) = web::heads(0);
    let value = |t: &str, id: &str| t.lines().find(|l| l.contains(id)).and_then(|l| { let mut w = l.trim().rsplit(','); Some((w.next()?.parse::<f64>().ok()?, w.next()?.to_string())) });
    let mut v = View::say("European Central Bank", web::credit(&[&k, &e, &d], "Source: European Central Bank.")).cols(&[("", 160), ("", 430)]);
    waits(&mut v, &[&k, &e, &d], 300);
    if let Some(x) = value(&k.text, ".DFR.") { v.big = format!("{:.2}%", x.0); v.sub = format!("deposit rate on {}", x.1); }
    for (id, n, t) in [(".MRR_FR.", "Main Refinancing", &k.text), (".MLFR.", "Marginal Lending", &k.text), ("EST.", "Euro Short-Term Rate", &e.text)] { if let Some(x) = value(t, id) { v.rows.push(Line::new(vec![n.into(), format!("{:.3}%  on {}", x.0, x.1)])); } }
    v.rows.push(Line::head("Next Decisions"));
    v.rows.extend(days.iter().filter(|d| **d >= today()).take(6).map(|d| Line::new(vec![day_text(*d), crate::term::left(*d)])));
    v.rows.push(Line::head("Announcements"));
    let mine: Vec<web::Head> = heads.iter().filter(|h| h.from == "ECB").cloned().collect();
    headlines(&mut v, &mine, a.set.zone, 40);
    v
}
pub fn boj(a: &mut App, _: &Req) -> View {
    let (heads, docs) = web::heads(0);
    let mut v = View::say("Bank of Japan", web::credit(&[&docs[4]], "Source: Bank of Japan. A line opens its page.")).cols(&[("", 130), ("", 460)]);
    waits(&mut v, &[&docs[4]], 60);
    let mine: Vec<web::Head> = heads.iter().filter(|h| h.from == "Bank of Japan").cloned().collect();
    headlines(&mut v, &mine, a.set.zone, 60);
    v
}
pub fn price(a: &App, sym: &str) -> Option<f64> { last(a, sym).map(|l| l.0).or_else(|| closes(a, sym).last().map(|c| c.1)) }
pub fn closes(a: &App, sym: &str) -> Vec<(i64, f64)> {
    let tick = facts(a, sym).0;
    af_core::store::daily_load(std::path::Path::new(&a.set.data_dir), sym, tick).iter().map(|b| (b.ts.div_euclid(DAY), b.c as f64 * tick)).collect()
}
pub fn ask(a: &mut App, sym: &str, days: i64) { let t = facts(a, sym).0; if a.data.svc(sym).is_some() { a.data.ask(sym, t, Hist::D1, now() - days * DAY, i64::MAX, false); } }
fn steps(meetings: &[i64], implied: &BTreeMap<i64, f64>, start: f64) -> Vec<(i64, f64, f64)> {
    let month = |d: i64| { let (y, m, _) = civil(d); y * 12 + m as i64 - 1 };
    let mut rate = start;
    let mut v = vec![];
    for d in meetings {
        let m = month(*d);
        let Some(avg) = implied.get(&m) else { break };
        let (_, _, day) = civil(*d);
        let len = days_from_civil((m + 1).div_euclid(12), (m + 1).rem_euclid(12) as u32 + 1, 1) - days_from_civil(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1);
        let after = match implied.get(&(m + 1)).filter(|_| !meetings.iter().any(|x| month(*x) == m + 1)) {
            Some(x) => *x,
            None if len - day as i64 >= 3 => (avg * len as f64 - rate * day as f64) / (len - day as i64) as f64,
            None => break,
        };
        v.push((*d, rate, after));
        rate = after;
    }
    v
}
fn chances(before: &BTreeMap<i64, f64>, step: f64) -> BTreeMap<i64, f64> {
    let (lo, part) = (step.floor() as i64, step - step.floor());
    let mut m = BTreeMap::new();
    for (k, p) in before { for (s, q) in [(lo, 1.0 - part), (lo + 1, part)] { if q > 1e-9 { *m.entry(k + s).or_insert(0.0) += p * q; } } }
    m
}
pub fn rates(a: &mut App, r: &Req) -> View {
    let front = a.symbol_named("ZQ");
    let legs = futures::curve(&front, today());
    let (days, d) = web::fed_days();
    let ny = web::rates();
    let mut v = View::say("Chances of Fed Decisions", web::credit(&[&d, &ny.doc], &format!("Out of 30-Day Fed Funds futures of the CBOT. {NO_ADVICE} {}", web::NYFED_NOTE))).cols(&[("Meeting", 100), (">Cut", 65), (">Hold", 65), (">Raise", 65), (">Rate After", 85), (">Change", 75), ("Most Likely Range", 170)]);
    v.live = true;
    v.syms = legs.iter().take(14).map(|l| l.sym.clone()).collect();
    if r.first { for s in v.syms.clone() { ask(a, &s, 10); } }
    let implied: BTreeMap<i64, f64> = legs.iter().filter_map(|l| { let (y, m, _) = civil(l.from); Some((y * 12 + m as i64 - 1, 100.0 - price(a, &l.sym)?)) }).collect();
    let Some(start) = ny.v.get("EFFR").copied() else { return v };
    v.big = format!("{start:.2}%");
    v.sub = text("effective rate now");
    let next: Vec<i64> = days.into_iter().filter(|d| *d >= today()).collect();
    let all = steps(&next, &implied, start);
    if all.is_empty() { v.note = format!("Prices of the Fed Funds futures (ZQ) are needed: connect to Rithmic with F11. {}", v.note); }
    let mut odds = BTreeMap::from([(0i64, 1.0f64)]);
    v.graph = Some(Graph { names: vec![text("Rate after each meeting")], lines: vec![all.iter().map(|x| (x.0 as f64, x.2)).collect()], ..Default::default() }).filter(|_| all.len() > 1);
    for (d, before, after) in all {
        let step = (after - before) / 0.25;
        odds = chances(&odds, step);
        let (up, down) = (step.clamp(0.0, 1.0), (-step).clamp(0.0, 1.0));
        let best = odds.iter().max_by(|a, b| a.1.total_cmp(b.1)).map(|(k, p)| (*k, *p)).unwrap_or((0, 0.0));
        let range = ny.range.map_or(String::new(), |(lo, hi)| { let m = best.0 as f64 * 0.25; format!("{:.2} - {:.2}  ({:.0}%)", lo + m, hi + m, best.1 * 100.0) });
        v.rows.push(Line::new(vec![day_text(d), format!("{:.0}%", down * 100.0), format!("{:.0}%", (1.0 - up - down) * 100.0), format!("{:.0}%", up * 100.0), format!("{after:.3}"), format!("{} bp", signed((after - start) * 100.0, 1)), range]).sign(5, after - start));
    }
    v
}

const PRICES: [(&str, &str, &str); 4] = [("Consumer Prices (CPI)", "CUSR0000SA0", "CUUR0000SA0"), ("CPI without Food and Energy", "CUSR0000SA0L1E", "CUUR0000SA0L1E"), ("Producer Prices (PPI)", "WPSFD4", "WPUFD4"), ("PPI without Food and Energy", "WPSFD49104", "WPUFD49104")];
fn line_of<'a>(m: &'a std::collections::HashMap<String, web::Series>, core: bool) -> Option<&'a web::Series> {
    m.iter().find(|(n, _)| { let n = n.to_lowercase(); if core { n.contains("pce excluding food and energy") && !n.contains("market") } else { n.contains("personal consumption expenditures") && !n.contains("excluding") } }).map(|x| x.1)
}
pub fn inflation(_: &mut App, _: &Req) -> View {
    let d = web::bls(0);
    let (s, p) = (web::series(&d.text), web::pce());
    let mut v = View::say("Inflation", web::credit(&[&d], web::BLS_NOTE)).cols(&[("Index", 220), ("Month", 75), (">Month %", 80), (">3 Months, Yearly %", 130), (">Year %", 75)]);
    waits(&mut v, &[&d], 600);
    let mut lines: Vec<(String, web::Series, web::Series)> = PRICES.iter().filter_map(|(n, a, u)| Some((n.to_string(), s.get(*a)?.clone(), s.get(*u)?.clone()))).collect();
    if let Some((m, _)) = &p { for (n, core) in [("Personal Consumption (PCE)", false), ("PCE without Food and Energy", true)] { if let Some(x) = line_of(m, core) { lines.push((n.into(), x.clone(), x.clone())); } } }
    let name = |m: i64| format!("{:04}-{:02}", m.div_euclid(12), m.rem_euclid(12) + 1);
    let f = |x: Option<f64>| x.map_or(text("-"), |x| format!("{x:.1}"));
    let mut g = Graph::default();
    for (n, adj, raw) in &lines {
        let Some(m) = adj.first().map(|x| x.0) else { continue };
        let three = web::at(adj, m).zip(web::at(adj, m - 3)).map(|(a, b)| ((a / b).powi(4) - 1.0) * 100.0);
        v.rows.push(Line::new(vec![n.clone(), name(m), f(web::change(adj, m, 1)), f(three), f(web::change(raw, m, 12))]));
        if !n.contains("without") || n.starts_with("CPI") { g.names.push(n.clone()); g.lines.push((0..24).rev().filter_map(|k| Some(((m - k) as f64, web::change(raw, m - k, 12)?))).collect()); }
    }
    g.months = true;
    if let Some((_, u, _)) = lines.first().and_then(|l| Some((0, web::change(&l.2, l.2.first()?.0, 12)?, 0))) { v.big = format!("{u:.1}%"); v.sub = text("consumer prices against a year ago"); }
    if g.lines.iter().any(|l| l.len() > 1) { v.graph = Some(g); }
    if p.is_none() { v.rows.push(Line::wide("PCE needs a free key of the BEA: bea_key = \"...\" in config.toml")); }
    v.rows.push(Line::head("Pages"));
    v.rows.push(page("https://www.clevelandfed.org/indicators-and-data/inflation-nowcasting", "Estimates for this month: Cleveland Fed (browser)"));
    v.rows.push(Line::wide("Rate by the Taylor rule").go("TAYLOR"));
    v
}
fn taylor_rate(neutral: f64, inflation: f64, target: f64, gap: f64, weight: f64) -> f64 { neutral + inflation + 0.5 * (inflation - target) + weight * gap }
pub fn taylor(_: &mut App, r: &Req) -> View {
    let d = web::bls(0);
    let s = web::series(&d.text);
    let ny = web::rates();
    let n: Vec<f64> = r.args.iter().filter_map(|x| x.parse().ok()).collect();
    let (neutral, target, full) = (n.first().copied().unwrap_or(0.5), n.get(1).copied().unwrap_or(2.0), n.get(2).copied().unwrap_or(4.2));
    let year = |v: &web::Series| web::change(v, v.first()?.0, 12);
    let core = web::pce().and_then(|(m, _)| year(line_of(&m, true)?)).map(|x| (x, "PCE without food and energy"));
    let infl = core.or_else(|| Some((year(s.get("CUUR0000SA0L1E")?)?, "CPI without food and energy")));
    let jobs = s.get("LNS14000000").and_then(|v| v.first()).map(|x| x.1);
    let mut v = View::say("Taylor Rule", web::credit(&[&d, &ny.doc], &format!("TAYLOR 0.5 2 4.2 sets the neutral real rate, the inflation target and full employment. {NO_ADVICE} {}", web::BLS_NOTE))).cols(&[("", 270), (">", 90)]);
    waits(&mut v, &[&d, &ny.doc], 600);
    let (Some((infl, name)), Some(jobs)) = (infl, jobs) else { return v };
    let gap = 2.0 * (full - jobs);
    let rule = taylor_rate(neutral, infl, target, gap, 0.5);
    v.big = format!("{rule:.2}%");
    v.sub = text("rate by the rule of 1993");
    let mut put = |n: &str, x: f64| v.rows.push(Line::new(vec![n.into(), format!("{x:.2}%")]));
    put("Rule of 1993", rule);
    put("Rule of 1999, more weight on output", taylor_rate(neutral, infl, target, gap, 1.0));
    if let Some(e) = ny.v.get("EFFR") { put("Effective Fed Funds now", *e); put("Rule of 1993 minus now", rule - e); }
    v.rows.push(Line::head("What Goes In"));
    let mut put = |n: &str, x: f64| v.rows.push(Line::new(vec![n.into(), format!("{x:.2}%")]));
    put(name, infl);
    put("Inflation target", target);
    put("Neutral real rate", neutral);
    put("Unemployment", jobs);
    put("Full employment", full);
    put("Output gap out of these", gap);
    v
}

const COT: [(&str, &str); 46] = [("ES", "13874A"), ("NQ", "209742"), ("YM", "124603"), ("RTY", "239742"), ("EMD", "33874A"), ("NIY", "240743"), ("VX", "1170E1"), ("6E", "099741"), ("6J", "097741"), ("6B", "096742"), ("6A", "232741"), ("6C", "090741"), ("6S", "092741"), ("6N", "112741"), ("6M", "095741"), ("6L", "102741"), ("6Z", "122741"), ("DX", "098662"), ("ZT", "042601"), ("ZF", "044601"), ("ZN", "043602"), ("TN", "043607"), ("ZB", "020601"), ("UB", "020604"), ("ZQ", "045601"), ("SR1", "134742"), ("SR3", "134741"), ("GC", "088691"), ("SI", "084691"), ("HG", "085692"), ("PL", "076651"), ("PA", "075651"), ("CL", "067651"), ("NG", "023651"), ("RB", "111659"), ("HO", "022651"), ("ZC", "002602"), ("ZW", "001602"), ("KE", "001612"), ("ZS", "005602"), ("ZM", "026603"), ("ZL", "007601"), ("LE", "057642"), ("HE", "054642"), ("GF", "061641"), ("BTC", "133741")];
const COT_NOTE: &str = "Source: Commitments of Traders, futures only, U.S. Commodity Futures Trading Commission. Positions at the end of Tuesday as a rule, published on Friday.";
struct Week { day: i64, code: String, oi: f64, large: [f64; 2], trade: [f64; 2], small: [f64; 2] }
fn cot_read(t: &str) -> Vec<Week> {
    let j: Vec<serde_json::Value> = serde_json::from_str(t).unwrap_or_default();
    let mut v: Vec<Week> = j.iter().filter_map(|x| {
        let f = |k: &str| x[k].as_str().and_then(|v| v.parse::<f64>().ok());
        let d = crate::news::when(&format!("{}Z", x["report_date_as_yyyy_mm_dd"].as_str()?.get(..19)?))?.div_euclid(DAY);
        Some(Week { day: d, code: x["cftc_contract_market_code"].as_str()?.trim().into(), oi: f("open_interest_all")?, large: [f("noncomm_positions_long_all")?, f("noncomm_positions_short_all")?], trade: [f("comm_positions_long_all")?, f("comm_positions_short_all")?], small: [f("nonrept_positions_long_all")?, f("nonrept_positions_short_all")?] })
    }).collect();
    v.sort_by_key(|w| w.day);
    v
}
fn cot_url(filter: &str, most: usize) -> String {
    let q = "cftc_contract_market_code,report_date_as_yyyy_mm_dd,open_interest_all,noncomm_positions_long_all,noncomm_positions_short_all,comm_positions_long_all,comm_positions_short_all,nonrept_positions_long_all,nonrept_positions_short_all";
    format!("https://publicreporting.cftc.gov/resource/6dca-aqww.json?$select={q}&$where={}&$order=report_date_as_yyyy_mm_dd%20DESC&$limit={most}", filter.replace(' ', "%20").replace('\'', "%27").replace('>', "%3E"))
}
const WEEKLY: i64 = 6 * 3600 * SEC;
pub fn cot(a: &mut App, r: &Req) -> View {
    let root = r.args.first().map(|w| futures::parse(&a.symbol_named(w)).map_or(w.clone(), |c| c.root.to_string()));
    let net = |p: [f64; 2]| p[0] - p[1];
    if let Some(root) = root {
        let big_one = match root.as_str() { "MES" => "ES", "MNQ" => "NQ", "MYM" => "YM", "M2K" => "RTY", "MGC" => "GC", "SIL" => "SI", "MCL" => "CL", "M6E" => "6E", "MBT" => "BTC", x => x };
        let Some((_, code)) = COT.iter().find(|c| c.0 == big_one) else { return View::say(&format!("Large Traders: {root}"), "The reports read here do not have this product. COT alone lists those they have.") };
        let d = web::get(&format!("cot-{code}.json"), &cot_url(&format!("cftc_contract_market_code='{code}'"), 160), None, WEEKLY, 0);
        let w = cot_read(&d.text);
        let mut v = View::say(&format!("Large Traders: {big_one}"), web::credit(&[&d], COT_NOTE)).cols(&[("Day", 100), (">Large, Net", 95), (">Change", 85), (">Commercial, Net", 115), (">Small, Net", 90), (">Open Interest", 110)]);
        waits(&mut v, &[&d], 3600);
        let n = |x: f64| vol(x.abs()).to_string();
        let s = |x: f64| format!("{}{}", if x < 0.0 { "-" } else { "" }, n(x));
        if let Some(l) = w.last() { v.big = s(net(l.large)); let back: Vec<f64> = w.iter().rev().take(156).map(|w| net(w.large)).collect(); let (lo, hi) = back.iter().fold((f64::MAX, f64::MIN), |m, x| (m.0.min(*x), m.1.max(*x))); v.sub = format!("net contracts of large traders; {:.0} on a scale of 0 to 100 of three years", if hi > lo { (net(l.large) - lo) / (hi - lo) * 100.0 } else { 50.0 }); }
        v.graph = Some(Graph { names: vec![text("Large"), text("Commercial")], lines: vec![w.iter().map(|w| (w.day as f64, net(w.large))).collect(), w.iter().map(|w| (w.day as f64, net(w.trade))).collect()], digits: 0, ..Default::default() }).filter(|g| g.lines[0].len() > 1);
        v.rows = (0..w.len()).rev().map(|k| { let d = if k > 0 { net(w[k].large) - net(w[k - 1].large) } else { 0.0 }; Line::new(vec![day_text(w[k].day), s(net(w[k].large)), s(d), s(net(w[k].trade)), s(net(w[k].small)), n(w[k].oi)]).sign(1, net(w[k].large)).sign(2, d) }).collect();
        return v;
    }
    let codes = COT.map(|c| format!("'{}'", c.1)).join(",");
    let since = day_text((today() - 24).div_euclid(7) * 7);
    let d = web::get("cot.json", &cot_url(&format!("report_date_as_yyyy_mm_dd > '{since}T00:00:00' AND cftc_contract_market_code in({codes})"), 400), None, WEEKLY, 0);
    let w = cot_read(&d.text);
    let mut v = View::say("Large Traders", web::credit(&[&d], &format!("{COT_NOTE} A line opens the past of the product."))).cols(&[("Product", 70), ("Description", 200), (">Large, Net", 95), (">Change", 85), (">% of Open Interest", 130), ("Day", 95)]);
    waits(&mut v, &[&d], 3600);
    for (root, code) in COT {
        let mine: Vec<&Week> = w.iter().filter(|w| w.code == code).collect();
        let Some(l) = mine.last() else { continue };
        let ch = mine.iter().rev().nth(1).map_or(0.0, |p| net(l.large) - net(p.large));
        let desc = a.set.symbols.iter().find(|s| futures::product(&s.pattern) == root).map_or(String::new(), |s| s.desc.clone());
        v.rows.push(Line::new(vec![root.into(), desc, signed(net(l.large), 0), signed(ch, 0), signed(net(l.large) / l.oi.max(1.0) * 100.0, 1), day_text(l.day)]).sign(2, net(l.large)).sign(3, ch).go(format!("COT {root}")));
    }
    v
}

fn board(a: &mut App, title: &str, groups: &[&str], note: &str) -> View {
    let mut v = View::say(title, note).cols(&[("Contract", 120), ("Description", 210), (">Last", 95), (">Change", 85), (">%", 65), (">Volume", 90)]);
    v.live = true;
    for g in groups {
        let Some((_, list)) = futures::MARKETS.iter().find(|m| m.0 == *g) else { continue };
        v.rows.push(Line::head(g));
        for (root, _) in *list {
            if matches!(*root, "MES" | "MNQ" | "MYM" | "M2K" | "NES" | "NNQ" | "NDOW" | "N2K" | "MNK" | "FDXM" | "FDXS" | "FSXE" | "VXM" | "MGC" | "QO" | "1OZ" | "SIL" | "QI" | "MHG" | "MCL" | "QM" | "MNG" | "QG" | "MZC" | "XC" | "MZW" | "XW" | "MZS" | "XK" | "MZL" | "MZM" | "M6E" | "E7" | "M6B" | "M6A" | "J7" | "MJY" | "MCD" | "MSF" | "MTN" | "MWN" | "MBT" | "MET" | "BB") { continue; }
            if let Some(l) = quoted(a, root) { v.syms.push(l.0.clone()); v.rows.push(l.1); }
        }
    }
    if a.data.conn.is_none() { v.note = format!("Not connected: connect with F11. {}", v.note); }
    v
}
fn quoted(a: &mut App, root: &str) -> Option<(String, Line)> {
    a.set.symbols.iter().find(|s| futures::product(&s.pattern) == root)?;
    let s = a.symbol_named(root);
    let (_, f, desc) = facts(a, &s);
    let l = last(a, &s);
    let ch = l.and_then(|l| l.1);
    let w = a.data.hubs.get(&s);
    let line = Line::new(vec![s.clone(), desc, l.map_or(if w.is_some_and(|h| h.denied) { text("no right") } else { String::new() }, |l| show(l.0, f)), ch.map_or(String::new(), |c| show(c.0, f)), ch.map_or(String::new(), |c| signed(c.1, 2)), w.filter(|h| h.day.4 > 0).map_or(String::new(), |h| vol(h.day.4 as f64))]).sign(3, ch.map_or(0.0, |c| c.0)).sign(4, ch.map_or(0.0, |c| c.0)).go(format!("{s} QUOTE"));
    Some((s, line))
}
pub fn world(a: &mut App, _: &Req) -> View { board(a, "World Futures", &["Stock Indexes", "Interest Rates", "Forex", "Energy", "Metals", "Crypto"], "Front contracts. DAX, Euro Stoxx and Bund need the rights of Eurex, VIX those of CFE.") }
pub fn metals(a: &mut App, _: &Req) -> View {
    let mut v = board(a, "Metals and Agriculture", &["Metals", "Agriculture"], "Front contracts.");
    if let (Some(g), Some(s)) = (one(a, "GC"), one(a, "SI")) { v.rows.push(Line::head("Ratios")); v.rows.push(Line::new(vec![text("GC / SI"), text("Ounces of silver for one of gold"), format!("{:.2}", g / s)])); }
    v
}
fn one(a: &App, root: &str) -> Option<f64> { let s = a.symbol_named(root); price(a, &s) }
fn crack(oil: f64, gasoline: f64, diesel: f64) -> f64 { (2.0 * gasoline * 42.0 + diesel * 42.0 - 3.0 * oil) / 3.0 }
const STOCKS: [(&str, &str); 4] = [("PET.WCESTUS1.W", "Crude Oil without Reserve"), ("PET.WGTSTUS1.W", "Gasoline"), ("PET.WDISTUS1.W", "Distillates"), ("PET.WCSSTUS1.W", "Strategic Reserve")];
pub fn energy(a: &mut App, _: &Req) -> View {
    let g = web::gas_doc(0);
    let mut v = board(a, "Energy", &["Energy"], &web::credit(&[&g], "Front contracts. Source of the stocks: U.S. Energy Information Administration."));
    if let (Some(o), Some(r), Some(h)) = (one(a, "CL"), one(a, "RB"), one(a, "HO")) { v.rows.push(Line::head("Margins")); v.rows.push(Line::new(vec![text("3-2-1 Crack"), text("Refining margin, dollars a barrel"), format!("{:.2}", crack(o, r, h))])); }
    v.rows.push(Line::head("Stocks"));
    if let Some((d, total, ch)) = web::gas(&g.text) { v.rows.push(Line::new(vec![day_text(d), text("Natural Gas in Storage, Bcf"), format!("{total:.0}"), signed(ch, 0)]).sign(3, ch)); }
    let mut any = false;
    for (id, n) in STOCKS {
        let Some((x, _)) = web::eia(id, 0) else { break };
        any = true;
        if let [n0, n1, ..] = x[..] { let d = (n0.1 - n1.1) / 1000.0; v.rows.push(Line::new(vec![day_text(n0.0), format!("{n}, million barrels"), format!("{:.1}", n0.1 / 1000.0), signed(d, 1)]).sign(3, d)); }
    }
    if !any { v.rows.push(Line::wide("Oil needs a free key of the EIA: eia_key = \"...\" in config.toml")); }
    v
}
pub fn movers(a: &mut App, _: &Req) -> View {
    let mut v = board(a, "Biggest Movers", &["Stock Indexes", "Sectors", "Forex", "Interest Rates", "Metals", "Energy", "Agriculture", "Crypto"], "Front contracts by change in percent since the last settlement.");
    v.rows.retain(|l| !l.head && l.cells[4].parse::<f64>().is_ok());
    let p = |l: &Line| l.cells[4].parse::<f64>().unwrap_or(0.0);
    v.rows.sort_by(|a, b| p(b).abs().total_cmp(&p(a).abs()));
    if v.rows.is_empty() { v.note = format!("Prices are needed: connect to a data service with F11. {}", v.note); }
    v
}
fn euro(t: &str) -> Vec<(String, BTreeMap<String, f64>)> {
    t.split("<Cube time=\"").skip(1).take(2).map(|d| (d.split('"').next().unwrap_or("").into(), d.split("currency=\"").skip(1).filter_map(|c| Some((c.split('"').next()?.to_string(), c.split_once("rate=\"")?.1.split('"').next()?.parse().ok()?))).collect())).collect()
}
pub fn currencies(a: &mut App, _: &Req) -> View {
    let d = web::get("ecb-fx.xml", "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist-90d.xml", None, 3 * 3600 * SEC, 0);
    let mut v = board(a, "Currencies", &["Forex"], &web::credit(&[&d], "Source of the reference rates: European Central Bank, once a day at about 14:15 in Frankfurt."));
    let days = euro(&d.text);
    if let Some((day, r)) = days.first() {
        v.rows.push(Line::head(&format!("Reference Rates of the ECB, {day}: units for one dollar")));
        let usd = r.get("USD").copied().unwrap_or(1.0);
        let was = days.get(1).map(|d| &d.1);
        let ch = |c: &str, x: f64| was.and_then(|w| { let old = w.get(c).copied().unwrap_or(1.0) / w.get("USD")?; Some((x / old - 1.0) * 100.0) }).unwrap_or(0.0);
        for (c, x) in std::iter::once(("EUR", 1.0)).chain(r.iter().filter(|x| x.0 != "USD").map(|x| (x.0.as_str(), *x.1))) { let y = x / usd; let p = ch(c, y); v.rows.push(Line::new(vec![format!("USD/{c}"), format!("1 euro = {x} {c}"), format!("{y:.4}"), String::new(), signed(p, 2)]).sign(4, p)); }
    }
    v
}

pub fn curve(a: &mut App, r: &Req) -> View {
    let (_, f, desc) = facts(a, &r.sym);
    let legs = futures::curve(&r.sym, today());
    let mut v = View::say(&format!("Contract Curve: {}  {desc}", futures::parse(&r.sym).map_or(r.sym.clone(), |c| c.root.to_string())), "Price of every month, the difference from the first one, and what that is a year. Months without a price are left out.").cols(&[("Contract", 120), (">Price", 95), (">From First", 90), (">% a Year", 80), (">Volume", 90)]);
    if legs.is_empty() { v.note = text("This symbol is not a future."); return v; }
    v.live = true;
    v.syms = legs.iter().map(|l| l.sym.clone()).collect();
    if r.first { for s in v.syms.clone() { ask(a, &s, 10); } }
    let p: Vec<(&futures::Leg, f64)> = legs.iter().filter_map(|l| Some((l, price(a, &l.sym)?))).collect();
    let Some((l0, p0)) = p.first().copied() else { v.note = text("No prices yet: connect with F11."); return v };
    v.rows = p.iter().map(|(l, x)| { let years = (l.from - l0.from) as f64 / 365.25; let y = if years > 0.0 && p0 > 0.0 && *x > 0.0 { ((x / p0).powf(1.0 / years) - 1.0) * 100.0 } else { 0.0 }; Line::new(vec![l.sym.clone(), show(*x, f), show(x - p0, f), if years > 0.0 { signed(y, 2) } else { String::new() }, a.data.hubs.get(&l.sym).filter(|h| h.day.4 > 0).map_or(String::new(), |h| vol(h.day.4 as f64))]).sign(2, x - p0).sign(3, y).go(format!("{} QUOTE", l.sym)) }).collect();
    v.graph = Some(Graph { names: vec![text("Price by month")], lines: vec![p.iter().map(|(l, x)| (l.from as f64, *x)).collect()], dots: true, digits: 2, ..Default::default() }).filter(|_| p.len() > 1);
    v.sub = text(if p.len() < 2 { "" } else if p[p.len() - 1].1 > p0 { "later months cost more" } else { "later months cost less" });
    v
}
pub fn forward(a: &mut App, r: &Req) -> View {
    let mut v = View::say("Forward Rates", "Exchange rates of later months out of the currency futures of the CME, and what they gain a year against the first month: about the difference of the interest rates.").cols(&[("Contract", 120), ("Description", 190), (">Price", 95), (">From First", 90), (">% a Year", 80)]);
    v.live = true;
    for root in ["6E", "6B", "6J", "6S", "6A", "6N", "6C", "6M"] {
        let s = a.symbol_named(root);
        let (_, f, desc) = facts(a, &s);
        let legs: Vec<_> = futures::curve(&s, today()).into_iter().filter(|l| civil(l.from).1 % 3 == 0).take(5).collect();
        for l in &legs { if r.first { ask(a, &l.sym, 10); } v.syms.push(l.sym.clone()); }
        let p: Vec<_> = legs.iter().filter_map(|l| Some((l, price(a, &l.sym)?))).collect();
        let Some((l0, p0)) = p.first().map(|x| (x.0, x.1)) else { continue };
        for (l, x) in &p { let days = (l.from - l0.from) as f64; let y = if days > 0.0 { (x / p0 - 1.0) * 36_500.0 / days } else { 0.0 }; v.rows.push(Line::new(vec![l.sym.clone(), desc.clone(), show(*x, f), show(x - p0, f), if days > 0.0 { signed(y, 2) } else { String::new() }]).sign(4, y).go(format!("{} QUOTE", l.sym))); }
    }
    if v.rows.is_empty() { v.note = format!("No prices yet: connect with F11. {}", v.note); }
    v
}
fn carry(future: f64, rate: f64, dividend: f64, days: f64) -> f64 { future - future / (1.0 + (rate - dividend) / 100.0 * days / 360.0) }
pub fn fair(a: &mut App, r: &Req) -> View {
    let ny = web::rates();
    let root = r.args.first().filter(|w| w.parse::<f64>().is_err()).cloned();
    let div: Option<f64> = r.args.iter().find_map(|x| x.parse().ok());
    let mut v = View::say("Fair Value of Index Futures", web::credit(&[&ny.doc], &format!("Fair premium = interest at the SOFR less dividends up to the last day. The index worked out is the one at which the future would be fair. FAIR ES 1.3 sets the dividends of a year in percent. {NO_ADVICE} {}", web::NYFED_NOTE))).cols(&[("Contract", 110), (">Future", 90), (">Days", 55), (">Dividends %", 95), (">Fair Premium", 105), (">Index, Fair", 95), (">Next Month", 90), (">Fair Next", 90)]);
    v.live = true;
    let Some(sofr) = ny.v.get("SOFR").copied() else { return v };
    v.big = format!("{sofr:.2}%");
    v.sub = format!("SOFR on {}", ny.day);
    for (p, usual) in [("ES", 1.2), ("NQ", 0.7), ("YM", 1.7), ("RTY", 1.3), ("EMD", 1.5)] {
        if root.as_ref().is_some_and(|r| r != p) { continue; }
        let s = a.symbol_named(p);
        let Some((_, end)) = futures::dates(&s, today()) else { continue };
        let next = futures::next_contract(&s);
        v.syms.push(s.clone());
        v.syms.extend(next.clone());
        if r.first { ask(a, &s, 10); if let Some(n) = &next { ask(a, n, 10); } }
        let Some(x) = price(a, &s) else { continue };
        let (y, days) = (div.unwrap_or(usual), (end - today()).max(0) as f64);
        let c = carry(x, sofr, y, days);
        let later = next.as_ref().and_then(|n| Some((price(a, n)?, futures::dates(n, today())?.1 - end)));
        let fairly = later.map(|(_, d)| x * (1.0 + (sofr - y) / 100.0 * d as f64 / 360.0));
        v.rows.push(Line::new(vec![s.clone(), format!("{x:.2}"), format!("{days:.0}"), format!("{y:.2}"), format!("{c:.2}"), format!("{:.2}", x - c), later.map_or(String::new(), |l| format!("{:.2}", l.0)), fairly.map_or(String::new(), |f| format!("{f:.2}"))]).go(format!("{s} QUOTE")));
    }
    if v.rows.is_empty() { v.note = format!("No prices yet: connect with F11. {}", v.note); }
    v
}

fn moves(a: &[(i64, f64)], b: &[(i64, f64)], n: usize) -> Vec<(f64, f64)> {
    let m: BTreeMap<i64, f64> = b.iter().copied().collect();
    let both: Vec<(f64, f64)> = a.iter().filter_map(|(d, x)| Some((*x, *m.get(d)?))).filter(|p| p.0 > 0.0 && p.1 > 0.0).collect();
    let v: Vec<(f64, f64)> = both.windows(2).map(|w| ((w[1].0 / w[0].0).ln(), (w[1].1 / w[0].1).ln())).collect();
    v[v.len().saturating_sub(n)..].to_vec()
}
pub fn correlation(v: &[(f64, f64)]) -> Option<f64> {
    if v.len() < 10 { return None; }
    let n = v.len() as f64;
    let (ma, mb) = (v.iter().map(|x| x.0).sum::<f64>() / n, v.iter().map(|x| x.1).sum::<f64>() / n);
    let (ab, aa, bb) = v.iter().fold((0.0, 0.0, 0.0), |s, x| { let (p, q) = (x.0 - ma, x.1 - mb); (s.0 + p * q, s.1 + p * p, s.2 + q * q) });
    (aa > 0.0 && bb > 0.0).then(|| ab / (aa * bb).sqrt())
}
pub fn correlations(a: &mut App, r: &Req) -> View {
    let days = r.args.iter().find_map(|x| x.parse::<usize>().ok()).unwrap_or(60).clamp(10, 500);
    let mut roots: Vec<String> = r.args.iter().filter(|x| x.parse::<usize>().is_err()).cloned().collect();
    if roots.is_empty() { roots = ["ES", "NQ", "RTY", "ZN", "6E", "6J", "GC", "HG", "CL", "NG"].map(String::from).to_vec(); }
    let mut seen = std::collections::HashSet::new();
    roots.retain(|x| seen.insert(x.clone()));
    roots.truncate(16);
    let syms: Vec<String> = roots.iter().map(|x| a.symbol_named(x)).collect();
    if r.first { for s in &syms { ask(a, s, days as i64 * 2 + 20); } }
    let past: Vec<Vec<(i64, f64)>> = syms.iter().map(|s| closes(a, s)).collect();
    let mut cols: Vec<(String, i32)> = vec![(text("Contract"), 110)];
    cols.extend(roots.iter().map(|x| (format!(">{x}"), 60)));
    let cols: Vec<(&str, i32)> = cols.iter().map(|c| (c.0.as_str(), c.1)).collect();
    let mut v = View::say(&format!("Correlation, {days} days"), "Daily changes together: 1 is always the same way, -1 always the opposite. CORR ES NQ GC 90 chooses products and days.").cols(&cols);
    v.live = syms.iter().any(|s| a.data.fetches(|x| x == s));
    v.rows = (0..syms.len()).map(|i| { let mut l = Line::new(vec![syms[i].clone()]); for j in 0..syms.len() { let c = if i == j { None } else { correlation(&moves(&past[i], &past[j], days)) }; l.cells.push(if i == j { text("1") } else { c.map_or(text("-"), |c| format!("{c:.2}")) }); if let Some(c) = c.filter(|c| c.abs() >= 0.5) { l = l.sign(j + 1, c); } } l.go(format!("{} QUOTE", syms[i])) }).collect();
    v
}
fn seasons(v: &[(i64, f64)]) -> [(f64, f64, usize); 12] {
    let mut ends: BTreeMap<i64, f64> = BTreeMap::new();
    for (d, x) in v { let (y, m, _) = civil(*d); ends.insert(y * 12 + m as i64 - 1, *x); }
    ends.pop_last();
    let mut s = [(0.0, 0.0, 0usize); 12];
    for (m, x) in &ends { if let Some(p) = ends.get(&(m - 1)).filter(|p| **p > 0.0) { let c = (x / p - 1.0) * 100.0; let k = &mut s[m.rem_euclid(12) as usize]; k.0 += c; k.1 += (c > 0.0) as u8 as f64; k.2 += 1; } }
    s.map(|k| if k.2 > 0 { (k.0 / k.2 as f64, k.1 * 100.0 / k.2 as f64, k.2) } else { k })
}
pub fn season(a: &mut App, r: &Req) -> View {
    let s = futures::front(&r.sym).filter(|f| a.data.svc(f).is_some() || !closes(a, f).is_empty()).unwrap_or(r.sym.clone());
    if r.first { ask(a, &s, 365 * 16); }
    let c = closes(a, &s);
    let mut v = View::say(&format!("Average Months: {}", r.sym), "Change from the end of one month to the next, averaged over the years. Where contracts change, their difference is in it.").cols(&[("Month", 100), (">Average %", 90), (">Up", 70), (">Years", 60)]);
    v.live = a.data.fetches(|x| x == s);
    let m = seasons(&c);
    if m.iter().all(|x| x.2 == 0) { v.note = text(if v.live { "Reading the past..." } else { "There are no daily prices of more than a month: connect with F11." }); return v; }
    v.graph = Some(Graph { names: vec![text("Average change in percent, January to December")], lines: vec![m.iter().enumerate().map(|(k, x)| (k as f64, x.0)).collect()], bars: true, plain: true, digits: 1, ..Default::default() });
    v.rows = m.iter().enumerate().map(|(k, x)| Line::new(vec![["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"][k].into(), signed(x.0, 2), format!("{:.0}%", x.1), x.2.to_string()]).sign(1, x.0)).collect();
    v
}
pub fn spread(a: &mut App, r: &Req) -> View {
    let w: Vec<&String> = r.args.iter().filter(|x| *x != "RATIO").collect();
    let ratio = w.len() < r.args.len();
    let [x, y, rest @ ..] = &w[..] else { return View::say("Spread", "Write two products behind the command: SPREAD ZN ZB, SPREAD GC SI RATIO, or with a number for the second: SPREAD CL BZ 1") };
    let k: f64 = rest.first().and_then(|x| x.parse().ok()).unwrap_or(1.0);
    let (sx, sy) = (a.symbol_named(x), a.symbol_named(y));
    if r.first { for s in [&sx, &sy] { ask(a, s, 400); } }
    let (cx, cy) = (closes(a, &sx), closes(a, &sy));
    let m: BTreeMap<i64, f64> = cy.into_iter().collect();
    let v0: Vec<(i64, f64)> = cx.iter().filter_map(|(d, p)| { let q = *m.get(d)? * k; if ratio { (q != 0.0).then(|| (*d, p / q)) } else { Some((*d, p - q)) } }).collect();
    let mut v = View::say(&format!("{} {} {}{}", sx, if ratio { "/" } else { "-" }, if k != 1.0 { format!("{k} x ") } else { String::new() }, sy), "Daily closes on the days both have. The distance is in standard deviations of 60 days.").cols(&[("Day", 100), (">Value", 110), (">Change", 100), (">Distance", 90)]);
    (v.live, v.syms) = (true, vec![sx.clone(), sy.clone()]);
    if v0.is_empty() { v.note = text("No days with prices of both yet: connect with F11."); return v; }
    let digits = if ratio { 3 } else { 4 };
    if let (Some(p), Some(q)) = (price(a, &sx), price(a, &sy)) { v.big = format!("{:.digits$}", if ratio { p / (q * k) } else { p - q * k }); v.sub = text("now"); }
    v.graph = Some(Graph { names: vec![text("Daily closes")], lines: vec![v0.iter().map(|x| (x.0 as f64, x.1)).collect()], digits: 2, ..Default::default() }).filter(|_| v0.len() > 1);
    v.rows = (0..v0.len()).rev().map(|i| {
        let w = &v0[(i + 1).saturating_sub(60)..=i];
        let n = w.len() as f64;
        let mean = w.iter().map(|x| x.1).sum::<f64>() / n;
        let sd = (w.iter().map(|x| (x.1 - mean).powi(2)).sum::<f64>() / n).sqrt();
        let d = if i > 0 { v0[i].1 - v0[i - 1].1 } else { 0.0 };
        Line::new(vec![day_text(v0[i].0), format!("{:.digits$}", v0[i].1), signed(d, digits), if w.len() >= 20 && sd > 0.0 { signed((v0[i].1 - mean) / sd, 1) } else { String::new() }]).sign(2, d)
    }).collect();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-6, "{a} is not {b}"); }
    #[test]
    fn chances_come_out_of_the_futures() {
        let (jan, mar) = (days_from_civil(2027, 1, 27), days_from_civil(2027, 3, 17));
        let m = 2027 * 12;
        let implied = BTreeMap::from([(m, 4.14), (m + 1, 4.19), (m + 2, 4.25), (m + 3, 4.39)]);
        let v = steps(&[jan, mar], &implied, 4.14);
        assert_eq!(v.iter().map(|x| x.0).collect::<Vec<_>>(), [jan, mar]);
        near(v[0].2, 4.19);
        near(v[1].1, 4.19);
        near(v[1].2, 4.39);
        let v = steps(&[mar], &BTreeMap::from([(m + 2, 4.14 + 0.25 * 14.0 / 31.0)]), 4.14);
        near(v[0].2, 4.39);
        let one = chances(&BTreeMap::from([(0, 1.0)]), 0.2);
        near(one[&1], 0.2);
        let two = chances(&one, -0.5);
        near(two[&-1], 0.4);
        near(two.values().sum::<f64>(), 1.0);
    }
    #[test]
    fn rules_and_margins() {
        near(taylor_rate(2.0, 3.0, 2.0, 1.0, 0.5), 6.0);
        near(crack(70.0, 2.0, 2.5), (168.0 + 105.0 - 210.0) / 3.0);
        near(carry(7000.0, 4.0, 1.0, 0.0), 0.0);
        near(carry(1010.0, 4.0, 0.0, 90.0), 10.0);
    }
    #[test]
    fn statistics_of_daily_closes() {
        let a: Vec<(i64, f64)> = (0..40).map(|d| (d, 100.0 + ((d * 7) % 5) as f64)).collect();
        let b: Vec<(i64, f64)> = a.iter().map(|(d, x)| (*d, 10_000.0 / x)).collect();
        near(correlation(&moves(&a, &a, 30)).unwrap(), 1.0);
        near(correlation(&moves(&a, &b, 30)).unwrap(), -1.0);
        assert_eq!((moves(&a, &a, 30).len(), correlation(&[(1.0, 1.0)])), (30, None));
        let d = |y, m, x| (days_from_civil(y, m, 28), x);
        let s = seasons(&[d(2024, 12, 100.0), d(2025, 1, 110.0), d(2025, 12, 100.0), d(2026, 1, 95.0), d(2026, 2, 95.0)]);
        assert_eq!(s[0].2, 2);
        near(s[0].0, 2.5);
        near(s[0].1, 50.0);
        assert_eq!(s[1].2, 0);
    }
    #[test]
    fn positions_and_reference_rates_are_read() {
        let w = cot_read(r#"[{"cftc_contract_market_code":"088691","report_date_as_yyyy_mm_dd":"2026-12-15T00:00:00.000","open_interest_all":"500","noncomm_positions_long_all":"300","noncomm_positions_short_all":"100","comm_positions_long_all":"1","comm_positions_short_all":"2","nonrept_positions_long_all":"3","nonrept_positions_short_all":"4"},{"cftc_contract_market_code":"x"}]"#);
        assert_eq!((w.len(), w[0].day, w[0].large), (1, days_from_civil(2026, 12, 15), [300.0, 100.0]));
        let e = euro(r#"<Cube><Cube time="2026-12-24"><Cube currency="USD" rate="1.1"/><Cube currency="JPY" rate="170.5"/></Cube><Cube time="2026-12-23"><Cube currency="USD" rate="1.0"/></Cube></Cube>"#);
        assert_eq!((e.len(), e[0].0.as_str(), e[0].1["JPY"]), (2, "2026-12-24", 170.5));
        assert!(!cot_url("a > 'b' AND c", 5).contains([' ', '\'', '>']));
    }
}

#[cfg(test)]
mod pick_tests {
    use super::*;

    #[test]
    fn a_part_of_a_name_means_the_american_release() {
        let n = |cur: &str, title: &str| news::News { ts: 0, title: title.into(), cur: cur.into(), impact: 3, forecast: String::new(), previous: String::new() };
        let week = vec![n("JPY", "Tokyo Core CPI y/y"), n("USD", "Unemployment Claims")];
        assert_eq!(pick(week.clone(), "CPI", 0), None);
        assert_eq!(pick(week.clone(), "TOKYO CORE CPI Y/Y", 0).map(|n| n.cur), Some("JPY".into()));
        assert_eq!(pick(week, "CLAIMS", 0).map(|n| n.cur), Some("USD".into()));
    }
}
