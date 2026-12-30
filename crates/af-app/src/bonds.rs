use crate::data::now;
use crate::desk::{text, waits, NO_ADVICE};
use crate::term::{day_text, signed, Graph, Line, Req, View};
use crate::web::{self, Doc};
use crate::App;
use af_core::store::{civil, days_from_civil, DAY};

const HOUR: i64 = 3600 * 1_000_000_000;
pub type Curve = Vec<(f64, f64)>;
type Days = Vec<(i64, Curve)>;

fn years(t: &str) -> Option<f64> {
    let t = t.trim().trim_matches('"').to_uppercase();
    let at = t.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    let n: f64 = t[..at].parse().ok()?;
    match t[at..].trim().chars().next()? { 'M' => Some(n / 12.0), 'Y' => Some(n), _ => None }
}
fn table(t: &str) -> Days {
    let mut lines = t.lines().skip_while(|l| !l.trim_start_matches('"').starts_with("Date"));
    let Some(head) = lines.next() else { return vec![] };
    let at: Vec<Option<f64>> = head.split(',').skip(1).map(years).collect();
    let mut v: Days = lines.filter_map(|l| {
        let mut w = l.split(',');
        let d: Vec<i64> = w.next()?.split('/').filter_map(|x| x.trim().parse().ok()).collect();
        let [a, b, c] = d[..] else { return None };
        let day = if a > 31 { days_from_civil(a, b as u32, c as u32) } else { days_from_civil(c, a as u32, b as u32) };
        let p: Curve = at.iter().zip(w).filter_map(|(y, x)| Some(((*y)?, x.trim().parse().ok()?))).collect();
        (!p.is_empty()).then_some((day, p))
    }).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    v.dedup_by_key(|x| x.0);
    v
}
fn euro(t: &str) -> Days {
    let mut m = std::collections::BTreeMap::<i64, Curve>::new();
    for l in t.lines().filter(|l| l.starts_with("YC.")) {
        let w: Vec<&str> = l.splitn(11, ',').collect();
        let (Some(y), Some(d), Some(x)) = (w[0].rsplit_once("SR_").and_then(|x| years(x.1)), w.get(8).and_then(|d| iso(d)), w.get(9).and_then(|x| x.trim().parse().ok())) else { continue };
        m.entry(d).or_default().push((y, x));
    }
    m.into_iter().rev().map(|(d, mut v)| { v.sort_by(|a, b| a.0.total_cmp(&b.0)); (d, v) }).collect()
}
pub fn iso(t: &str) -> Option<i64> { let d: Vec<i64> = t.split('-').filter_map(|x| x.parse().ok()).collect(); let [y, m, d] = d[..] else { return None }; Some(days_from_civil(y, m as u32, d as u32)) }

fn treasury(kind: &str) -> (Days, Vec<Doc>) {
    let year = civil(now().div_euclid(DAY)).0;
    let url = |y: i64| format!("https://home.treasury.gov/resource-center/data-chart-center/interest-rates/daily-treasury-rates.csv/{y}/all?type={kind}&field_tdr_date_value={y}&_format=csv");
    let docs: Vec<Doc> = [(year, 4 * HOUR), (year - 1, 60 * 24 * HOUR)].iter().map(|(y, age)| web::get(&format!("ust-{kind}-{y}.csv"), &url(*y), None, *age, 0)).collect();
    let mut v = table(&docs[0].text);
    v.extend(table(&docs[1].text));
    (v, docs)
}
struct Land { code: &'static str, name: &'static str, note: &'static str }
const LANDS: [Land; 3] = [
    Land { code: "US", name: "United States", note: "Source: U.S. Department of the Treasury, par yields at the close of the day." },
    Land { code: "EU", name: "Euro Area", note: "Source: European Central Bank, spot rates of euro area governments with rating AAA." },
    Land { code: "JP", name: "Japan", note: "Source: Ministry of Finance Japan, constant maturity, compounded twice a year." },
];
fn land(t: &str) -> Option<usize> { match t { "US" | "USA" | "USD" => Some(0), "EU" | "EUR" | "EURO" | "ECB" | "DE" => Some(1), "JP" | "JAPAN" | "JPY" => Some(2), _ => None } }
fn days(k: usize) -> (Days, Vec<Doc>) {
    match k {
        0 => treasury("daily_treasury_yield_curve"),
        1 => { let d = web::get("ecb-yc.csv", "https://data-api.ecb.europa.eu/service/data/YC/B.U2.EUR.4F.G_N_A.SV_C_YM.SR_3M+SR_6M+SR_1Y+SR_2Y+SR_3Y+SR_5Y+SR_7Y+SR_10Y+SR_15Y+SR_20Y+SR_30Y?lastNObservations=270&format=csvdata&detail=dataonly", None, 4 * HOUR, 0); (euro(&d.text), vec![d]) }
        _ => {
            let root = "https://www.mof.go.jp/english/policy/jgbs/reference/interest_rate/";
            let (a, b) = (web::get("mof-now.csv", &format!("{root}jgbcme.csv"), None, 4 * HOUR, 0), web::get("mof-all.csv", &format!("{root}historical/jgbcme_all.csv"), None, 14 * 24 * HOUR, 0));
            let mut v = table(&a.text);
            let from = b.text.len().saturating_sub(40_000);
            let head = b.text.lines().find(|l| l.starts_with("Date")).unwrap_or("Date");
            let tail = b.text.get(from..).or(b.text.get(from + 1..)).unwrap_or("");
            let first = v.last().map_or(i64::MAX, |x| x.0);
            v.extend(table(&format!("{head}\n{}", tail.split_once('\n').map_or(tail, |x| x.1))).into_iter().filter(|x| x.0 < first));
            (v, vec![a, b])
        }
    }
}
fn rate(c: &Curve, y: f64) -> Option<f64> {
    let k = c.iter().position(|p| p.0 >= y);
    match k { Some(0) => Some(c[0].1), None => c.last().map(|p| p.1), Some(k) => { let (a, b) = (c[k - 1], c[k]); Some(a.1 + (b.1 - a.1) * (y - a.0) / (b.0 - a.0)) } }
}
fn before(v: &Days, n: i64) -> Option<&(i64, Curve)> { let d = v.first()?.0; v.iter().find(|x| x.0 <= d - n) }
fn span(y: f64) -> String { let (n, w) = if y < 0.99 { (y * 12.0, "month") } else { (y, "year") }; let n = crate::term::big(n); format!("{n} {w}{}", if n == "1" { "" } else { "s" }) }
fn wide(c: &Curve) -> Vec<(f64, f64)> { c.iter().map(|p| (p.0.sqrt(), p.1)).collect() }
fn marks(v: &[f64]) -> Vec<(f64, String)> { v.iter().map(|y| (y.sqrt(), if *y < 0.99 { format!("{:.0}M", y * 12.0) } else { format!("{y}Y") })).collect() }
const MARKS: [f64; 9] = [0.25, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 20.0, 30.0];

pub fn yields(a: &mut App, r: &Req) -> View {
    if let Some(k) = r.args.iter().find_map(|w| land(w)) { return one_land(k); }
    if let Some(y) = r.args.iter().find_map(|w| w.parse::<f64>().ok().or_else(|| years(w))).filter(|y| *y > 0.0 && *y <= 40.0) { return past(y); }
    let _ = a;
    let all: Vec<(Days, Vec<Doc>)> = (0..3).map(days).collect();
    let docs: Vec<&Doc> = all.iter().flat_map(|x| &x.1).collect();
    let mut v = View::say("Government Yields", web::credit(&docs, "Sources: U.S. Department of the Treasury, European Central Bank (AAA), Ministry of Finance Japan. Once a day. YIELDS US shows one curve, YIELDS 10 a maturity over the last year.")).cols(&[("Maturity", 100), (">US %", 70), (">Day bp", 70), (">Euro %", 70), (">Day bp", 70), (">Japan %", 70), (">Day bp", 70), (">US - Euro", 80)]);
    waits(&mut v, &docs, 600);
    let at = |k: usize, d: usize, y: f64| all[k].0.get(d).filter(|x| x.1.first().is_some_and(|p| p.0 <= y + 0.01) && x.1.last().is_some_and(|p| p.0 >= y - 0.01)).and_then(|x| rate(&x.1, y));
    for y in [0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0, 30.0, 40.0] {
        let mut l = Line::new(vec![span(y)]).go(format!("YIELDS {y}"));
        for k in 0..3 {
            let (x, d) = (at(k, 0, y), at(k, 0, y).zip(at(k, 1, y)).map(|(a, b)| (a - b) * 100.0));
            l.cells.push(x.map_or(String::new(), |x| format!("{x:.2}")));
            l.cells.push(d.map_or(String::new(), |d| signed(d, 1)));
            l = l.sign(2 + 2 * k, d.unwrap_or(0.0));
        }
        l.cells.push(at(0, 0, y).zip(at(1, 0, y)).map_or(String::new(), |(a, b)| signed(a - b, 2)));
        if l.cells[1..].iter().any(|c| !c.is_empty()) { v.rows.push(l); }
    }
    v.rows.push(Line::head("Curves"));
    for (k, l) in LANDS.iter().enumerate() { if let Some(d) = all[k].0.first() { v.rows.push(Line::new(vec![l.name.into(), day_text(d.0)]).go(format!("YIELDS {}", l.code))); } }
    v.graph = Some(Graph { names: LANDS.iter().map(|l| l.name.into()).collect(), lines: all.iter().map(|x| x.0.first().map_or(vec![], |d| wide(&d.1))).collect(), digits: 2, marks: marks(&MARKS), ..Default::default() }).filter(|g| g.lines.iter().any(|l| l.len() > 1));
    if let Some(x) = at(0, 0, 10.0) { v.big = format!("{x:.2}%"); v.sub = text("10 years, United States"); }
    v
}
fn one_land(k: usize) -> View {
    let (v0, docs) = days(k);
    let l = &LANDS[k];
    let docs: Vec<&Doc> = docs.iter().collect();
    let mut v = View::say(&format!("Yield Curve: {}", l.name), web::credit(&docs, l.note)).cols(&[("Maturity", 100), (">Yield %", 80), (">Day bp", 75), (">Week bp", 75), (">Month bp", 75), (">Year bp", 75)]);
    waits(&mut v, &docs, 600);
    let Some((day, c)) = v0.first() else { return v };
    let old: Vec<Option<&(i64, Curve)>> = [1, 7, 30, 365].iter().map(|n| before(&v0, *n)).collect();
    let row = |name: String, f: &dyn Fn(&Curve) -> Option<f64>, go: String| {
        let x = f(c);
        let mut l = Line::new(vec![name, x.map_or(String::new(), |x| format!("{x:.2}"))]).go(go);
        for (i, o) in old.iter().enumerate() { let d = x.zip(o.and_then(|o| f(&o.1))).map(|(a, b)| (a - b) * 100.0); l.cells.push(d.map_or(String::new(), |d| signed(d, 0))); l = l.sign(2 + i, d.unwrap_or(0.0)); }
        l
    };
    v.rows = c.iter().map(|p| row(span(p.0), &|c| c.iter().find(|q| q.0 == p.0).map(|q| q.1), format!("YIELDS {}", crate::term::big(p.0)))).collect();
    v.rows.push(Line::head("Steepness, in percent"));
    for (n, a, b) in [("10 years - 2 years", 2.0, 10.0), ("10 years - 3 months", 0.25, 10.0), ("30 years - 5 years", 5.0, 30.0)] {
        if c[0].0 <= a { v.rows.push(row(n.into(), &|c| Some(rate(c, b)? - rate(c, a)?), String::new())); }
    }
    let mut g = Graph { digits: 2, marks: marks(&MARKS), ..Default::default() };
    for (n, d) in [(day_text(*day), v0.first()), (text("a month before"), before(&v0, 30)), (text("a year before"), before(&v0, 365))] { if let Some(d) = d { g.names.push(n); g.lines.push(wide(&d.1)); } }
    v.graph = Some(g);
    if let (Some(x), Some(y)) = (rate(c, 10.0), rate(c, 2.0)) { v.big = format!("{x:.2}%"); v.sub = format!("10 years on {}, {}", day_text(*day), if x < y { "less than 2 years pay: the curve is inverted" } else { "more than 2 years pay" }); }
    v
}
fn past(y: f64) -> View {
    let all: Vec<(Days, Vec<Doc>)> = (0..3).map(days).collect();
    let docs: Vec<&Doc> = all.iter().flat_map(|x| &x.1).collect();
    let mut v = View::say(&format!("Yields of {}", span(y)), web::credit(&docs, "Sources: U.S. Department of the Treasury, European Central Bank (AAA), Ministry of Finance Japan.")).cols(&[("Day", 100), (">US %", 80), (">Euro %", 80), (">Japan %", 80), (">US - Euro", 85), (">US - Japan", 85)]);
    waits(&mut v, &docs, 600);
    let from = now().div_euclid(DAY) - 366;
    let line = |k: usize| -> Vec<(f64, f64)> { all[k].0.iter().rev().filter(|d| d.0 >= from && d.1.first().is_some_and(|p| p.0 <= y + 0.01) && d.1.last().is_some_and(|p| p.0 >= y - 0.01)).filter_map(|d| Some((d.0 as f64, rate(&d.1, y)?))).collect() };
    let lines: Vec<_> = (0..3).map(line).collect();
    let mut all_days: Vec<i64> = lines.iter().flatten().map(|p| p.0 as i64).collect();
    all_days.sort();
    all_days.dedup();
    let at = |k: usize, d: i64| lines[k].binary_search_by(|p| (p.0 as i64).cmp(&d)).ok().map(|i| lines[k][i].1);
    let f = |x: Option<f64>| x.map_or(String::new(), |x| format!("{x:.2}"));
    v.rows = all_days.iter().rev().map(|d| { let x = [0, 1, 2].map(|k| at(k, *d)); let s = |k: usize| x[0].zip(x[k]).map(|(a, b)| a - b); Line::new(vec![day_text(*d), f(x[0]), f(x[1]), f(x[2]), f(s(1)), f(s(2))]) }).collect();
    v.graph = Some(Graph { names: LANDS.iter().map(|l| l.name.into()).collect(), lines, digits: 2, ..Default::default() }).filter(|_| !all_days.is_empty());
    v
}
pub fn ten() -> (Option<f64>, Doc) { let (v, mut d) = treasury("daily_treasury_yield_curve"); (v.first().and_then(|x| rate(&x.1, 10.0)), d.swap_remove(0)) }
fn between(x: f64, b: f64, y: f64, c: f64) -> f64 { (((1.0 + y / 100.0).powf(c) / (1.0 + x / 100.0).powf(b)).powf(1.0 / (c - b)) - 1.0) * 100.0 }
pub fn breakeven(_: &mut App, _: &Req) -> View {
    let ((n, a), (r, b)) = (treasury("daily_treasury_yield_curve"), treasury("daily_treasury_real_yield_curve"));
    let docs: Vec<&Doc> = a.iter().chain(&b).collect();
    let mut v = View::say("Implied Inflation", web::credit(&docs, "What inflation has to be a year for a bond that is protected against it to pay as much as one that is not. Worked out from the par yields of the U.S. Department of the Treasury.")).cols(&[("Years", 150), (">Nominal %", 85), (">Real %", 75), (">Inflation %", 90), (">Day bp", 75), (">Month bp", 80), (">Year bp", 75)]);
    waits(&mut v, &docs, 600);
    let both: Vec<(i64, &Curve, &Curve)> = n.iter().filter_map(|x| Some((x.0, &x.1, &r.iter().find(|y| y.0 == x.0)?.1))).collect();
    let Some(first) = both.first() else { return v };
    let old = [1, 30, 365].map(|d| both.iter().find(|x| x.0 <= first.0 - d));
    let row = |name: String, show: [Option<f64>; 2], f: &dyn Fn(&(i64, &Curve, &Curve)) -> Option<f64>| {
        let x = f(first);
        let p = |x: Option<f64>| x.map_or(String::new(), |x| format!("{x:.2}"));
        let mut l = Line::new(vec![name, p(show[0]), p(show[1]), p(x)]);
        for (i, o) in old.iter().enumerate() { let d = x.zip(o.and_then(f)).map(|(a, b)| (a - b) * 100.0); l.cells.push(d.map_or(String::new(), |d| signed(d, 0))); l = l.sign(4 + i, d.unwrap_or(0.0)); }
        l
    };
    let be = |x: &(i64, &Curve, &Curve), y: f64| Some(rate(x.1, y)? - rate(x.2, y)?);
    let later = |x: &(i64, &Curve, &Curve)| Some(between(be(x, 5.0)?, 5.0, be(x, 10.0)?, 10.0));
    v.rows = first.2.iter().map(|p| row(span(p.0), [rate(first.1, p.0), Some(p.1)], &|x| be(x, p.0))).collect();
    v.rows.push(row(text("5 years from 5 on"), [None; 2], &later));
    let from = first.0 - 366;
    let line = |f: &dyn Fn(&(i64, &Curve, &Curve)) -> Option<f64>| both.iter().rev().filter(|x| x.0 >= from).filter_map(|x| Some((x.0 as f64, f(x)?))).collect::<Vec<_>>();
    v.graph = Some(Graph { names: vec![text("5 years"), text("10 years"), text("5 years from 5 on")], lines: vec![line(&|x| be(x, 5.0)), line(&|x| be(x, 10.0)), line(&later)], digits: 2, ..Default::default() });
    if let Some(x) = be(first, 10.0) { v.big = format!("{x:.2}%"); v.sub = format!("a year over 10 years, on {}", day_text(first.0)); }
    v.rows.push(Line::wide("Inflation as it was measured").go("INFLATION"));
    v
}

fn bond(coupon: f64, years: f64, y: f64) -> (f64, f64, f64) {
    let n = (years * 2.0).ceil().max(1.0) as usize;
    let w = years * 2.0 - (n - 1) as f64;
    let q = 1.0 + y / 200.0;
    let (mut p, mut d, mut c) = (0.0, 0.0, 0.0);
    for k in 0..n {
        let t = w + k as f64;
        let x = (coupon / 2.0 + if k + 1 == n { 100.0 } else { 0.0 }) * q.powf(-t);
        p += x;
        d += x * t / 2.0;
        c += x * t * (t + 1.0) / 4.0;
    }
    (p - coupon / 2.0 * (1.0 - w), d / p, c / p / q / q)
}
fn yield_of(coupon: f64, years: f64, price: f64) -> f64 {
    let (mut lo, mut hi) = (-20.0, 200.0);
    for _ in 0..80 { let m = (lo + hi) / 2.0; if bond(coupon, years, m).0 > price { lo = m } else { hi = m } }
    (lo + hi) / 2.0
}
fn numbers(r: &Req) -> Vec<f64> { r.args.iter().filter(|w| !w.ends_with('%')).filter_map(|w| w.replace(',', "").parse().ok()).filter(|x: &f64| x.is_finite()).collect() }
fn percent(r: &Req) -> Option<f64> { r.args.iter().find_map(|w| w.strip_suffix('%')?.parse().ok()).filter(|x: &f64| x.is_finite()) }
pub fn bond_page(_: &mut App, r: &Req) -> View {
    let n = numbers(r);
    let (coupon, years) = (n.first().copied().unwrap_or(4.5).clamp(0.0, 50.0), n.get(1).copied().unwrap_or(10.0).clamp(0.05, 100.0));
    let mut v = View::say("Bond Calculator", format!("BOND 4.5 10 98.25 is a coupon of 4.5 percent, 10 years and a price of 98.25; BOND 4.5 10 4.8% gives the yield in place of the price. Coupons are paid twice a year, the price is without what has run up of the next one. {NO_ADVICE}")).cols(&[("", 230), (">", 120), ("", 330)]);
    let (us, docs) = days(0);
    let docs: Vec<&Doc> = docs.iter().collect();
    waits(&mut v, &docs, 600);
    let usual = us.first().and_then(|d| rate(&d.1, years));
    let (price, y) = match (percent(r), n.get(2)) { (Some(y), _) => { let y = y.clamp(-10.0, 150.0); (bond(coupon, years, y).0, y) } (None, Some(p)) => { let p = p.clamp(1.0, 1000.0); (p, yield_of(coupon, years, p)) } _ => { let y = usual.unwrap_or(coupon); (bond(coupon, years, y).0, y) } };
    let (_, dur, conv) = bond(coupon, years, y);
    let part = 1.0 - ((years * 2.0) - ((years * 2.0).ceil().max(1.0) - 1.0));
    let run = coupon / 2.0 * part;
    let modified = dur / (1.0 + y / 200.0);
    let whole = price + run;
    let mut put = |a: &str, b: String, c: &str| v.rows.push(Line::new(vec![a.into(), b, c.into()]));
    put("Price", format!("{price:.4}"), "for 100 at the end");
    put("Yield", format!("{y:.4}%"), "a year, compounded twice");
    put("Run-up interest", format!("{run:.4}"), "paid to the seller on top of the price");
    put("Current yield", format!("{:.3}%", coupon / price * 100.0), "coupon by price");
    put("Duration", format!("{dur:.3}"), "years until the money is back, by its weight");
    put("Modified duration", format!("{modified:.3}"), "percent the price falls when yields rise by one percent");
    put("Convexity", format!("{conv:.2}"), "how much that changes");
    put("Value of 0.01 percent", format!("{:.4}", whole * modified / 10_000.0), "for 100; for a million it is 10,000 times as much");
    if let Some(u) = usual { put("Above the Treasury curve", format!("{:.0} bp", (y - u) * 100.0), &format!("{u:.2}% for {}", span(years))); }
    v.rows.push(Line::head("When yields change"));
    for d in [-200.0, -100.0, -50.0, -25.0, 25.0, 50.0, 100.0, 200.0] { let p = bond(coupon, years, y + d / 100.0).0; v.rows.push(Line::new(vec![format!("{} bp", signed(d, 0)), format!("{p:.3}"), format!("{}%", signed((p / price - 1.0) * 100.0, 2))]).sign(2, p - price)); }
    v.big = format!("{price:.3}");
    v.sub = format!("{coupon}% for {} at a yield of {y:.3}%", span(years));
    v.graph = Some(Graph { names: vec![text("Price by yield")], lines: vec![(-20..=20).map(|k| { let x = y + k as f64 * 0.2; (x, bond(coupon, years, x).0) }).collect()], digits: 1, marks: (-2..=2).map(|k| { let x = y + k as f64 * 2.0; (x, format!("{x:.1}%")) }).collect(), ..Default::default() });
    v
}
fn discounts(c: &Curve, halves: usize) -> Vec<f64> {
    let mut v = vec![1.0];
    let mut sum = 0.0;
    for k in 1..=halves {
        let q = rate(c, k as f64 / 2.0).unwrap_or(0.0) / 200.0;
        let d = (1.0 - q * sum) / (1.0 + q);
        sum += d;
        v.push(d);
    }
    v
}
fn from_spot(c: &Curve, halves: usize) -> Vec<f64> { (0..=halves).map(|k| { let t = k as f64 / 2.0; (-rate(c, t).unwrap_or(0.0) / 100.0 * t).exp() }).collect() }
fn discount(k: usize, c: &Curve, halves: usize) -> Vec<f64> { if k == 1 { from_spot(c, halves) } else { discounts(c, halves) } }
fn swap_rate(d: &[f64]) -> f64 { let sum: f64 = d[1..].iter().sum::<f64>() / 2.0; (1.0 - d[d.len() - 1]) / sum * 100.0 }
pub fn swap(_: &mut App, r: &Req) -> View {
    let k = r.args.iter().find_map(|w| land(w)).unwrap_or(0);
    let n = numbers(r);
    let years = n.first().copied().unwrap_or(5.0).clamp(0.5, 30.0);
    let (v0, docs) = days(k);
    let docs: Vec<&Doc> = docs.iter().collect();
    let mut v = View::say(&format!("Swap and Future Rates: {}", LANDS[k].name), web::credit(&docs, &format!("An estimate out of the government curve: swaps between banks differ by some hundredths of a percent. SWAP 5 4.2 10 US is 5 years, a fixed rate of 4.2 percent paid on 10 million. {NO_ADVICE} {}", LANDS[k].note))).cols(&[("Years", 150), (">Swap Rate %", 105), (">Rate from Then, 1 Year %", 175), (">Worth Now of 1", 115)]);
    waits(&mut v, &docs, 600);
    let Some((day, c)) = v0.first() else { return v };
    let d = discount(k, c, 62);
    let halves = (years * 2.0).round().max(1.0) as usize;
    let par = swap_rate(&d[..=halves]);
    let then = |h: usize| (d[h] / d[h + 2] - 1.0) * 100.0;
    for y in [1usize, 2, 3, 4, 5, 7, 10, 15, 20, 30] { v.rows.push(Line::new(vec![span(y as f64), format!("{:.3}", swap_rate(&d[..=y * 2])), format!("{:.3}", then(y * 2)), format!("{:.4}", d[y * 2])]).go(format!("SWAP {y} {}", LANDS[k].code))); }
    let fixed = n.get(1).copied().unwrap_or(par).clamp(-20.0, 100.0);
    let size = n.get(2).copied().unwrap_or(10.0).clamp(0.001, 1e6) * 1e6;
    let sum: f64 = d[1..=halves].iter().sum::<f64>() / 2.0;
    let worth = (par - fixed) / 100.0 * sum * size;
    v.rows.push(Line::head(&format!("Swap over {}: {fixed:.3}% paid on {} million", span(years), crate::term::big(size / 1e6))));
    v.rows.push(Line::new(vec![text("Worth to who pays it"), crate::model::vol(worth.round())]).sign(1, worth));
    v.rows.push(Line::new(vec![text("Value of 0.01 percent"), crate::model::vol((sum * size / 10_000.0).round())]));
    v.big = format!("{par:.3}%");
    v.sub = format!("fair fixed rate over {}, curve of {}", span(years), day_text(*day));
    v.graph = Some(Graph { names: vec![text("Swap rate"), text("One-year rate from then on")], lines: vec![(1..=30).map(|y| (y as f64, swap_rate(&d[..=y * 2]))).collect(), (0..=30).map(|y| (y as f64, then(y * 2))).collect()], digits: 2, marks: [1, 5, 10, 15, 20, 25, 30].map(|y| (y as f64, format!("{y}Y"))).into(), ..Default::default() });
    v
}
fn failure(spread: f64, lost: f64) -> f64 { spread / 100.0 / lost.max(0.01) }
pub fn credit(_: &mut App, r: &Req) -> View {
    let n = numbers(r);
    let (spread, back, years) = (n.first().copied().unwrap_or(100.0).clamp(0.0, 10_000.0), n.get(1).copied().unwrap_or(40.0).clamp(0.0, 95.0), n.get(2).copied().unwrap_or(5.0).clamp(0.5, 30.0));
    let (us, docs) = days(0);
    let docs: Vec<&Doc> = docs.iter().collect();
    let mut v = View::say("Credit Default Swap", web::credit(&docs, &format!("CREDIT 120 40 5 is a spread of 120 hundredths of a percent, 40 percent of the money saved after a failure, and 5 years. The chance of failing is the same every year, which is a simplification. {NO_ADVICE} Discounted with the curve of the U.S. Department of the Treasury."))).cols(&[("Years", 200), (">Chance of Failing %", 140), (">Still Standing %", 130)]);
    waits(&mut v, &docs, 600);
    let h = failure(spread / 100.0, 1.0 - back / 100.0);
    let fail = |y: f64| (1.0 - (-h * y).exp()) * 100.0;
    v.rows = [1.0, 2.0, 3.0, 5.0, 7.0, 10.0].iter().map(|y| Line::new(vec![span(*y), format!("{:.2}", fail(*y)), format!("{:.2}", 100.0 - fail(*y))])).collect();
    if let Some((_, c)) = us.first() {
        let halves = (years * 2.0).round() as usize;
        let sum: f64 = discounts(c, halves).iter().enumerate().skip(1).map(|(k, d)| d * (-h * k as f64 / 2.0).exp() / 2.0).sum();
        v.rows.push(Line::head(&format!("Protection of 10 million over {}", span(years))));
        for (n, x) in [("Paid at once with a coupon of 1%", (spread - 100.0) / 10_000.0 * sum * 1e7), ("Paid at once with a coupon of 5%", (spread - 500.0) / 10_000.0 * sum * 1e7), ("Value of 0.01 percent", sum * 1e7 / 10_000.0)] { v.rows.push(Line::new(vec![n.into(), crate::model::vol(x.round())])); }
    }
    v.big = format!("{:.1}%", fail(years));
    v.sub = format!("chance of failing within {}", span(years));
    v.graph = Some(Graph { names: vec![text("Chance of failing by years")], lines: vec![(0..=40).map(|k| { let y = k as f64 / 4.0; (y, fail(y)) }).collect()], digits: 1, marks: [0, 2, 4, 6, 8, 10].map(|y| (y as f64, format!("{y}Y"))).into(), ..Default::default() });
    v
}

const FACTS: [(&str, &str, f64, usize); 10] = [
    ("NY.GDP.MKTP.KD.ZG", "Growth %", 1.0, 1), ("FP.CPI.TOTL.ZG", "Inflation %", 1.0, 1), ("SL.UEM.TOTL.ZS", "Unemployment %", 1.0, 1), ("GC.DOD.TOTL.GD.ZS", "Government debt, % of output", 1.0, 1),
    ("BN.CAB.XOKA.GD.ZS", "Current account, % of output", 1.0, 1), ("NY.GDP.MKTP.CD", "Output, billion dollars", 1e9, 0), ("NY.GDP.PCAP.CD", "Output a head, dollars", 1.0, 0), ("NE.EXP.GNFS.ZS", "Exports, % of output", 1.0, 1),
    ("SP.POP.TOTL", "People, million", 1e6, 1), ("FR.INR.RINR", "Real interest rate %", 1.0, 1),
];
const PLACES: [(&str, &str, &str); 24] = [
    ("US", "United States", "USA AMERICA"), ("CN", "China", "CHINA"), ("JP", "Japan", "JAPAN"), ("DE", "Germany", "GERMANY"), ("IN", "India", "INDIA"), ("GB", "United Kingdom", "UK BRITAIN"), ("FR", "France", "FRANCE"), ("IT", "Italy", "ITALY"),
    ("CA", "Canada", "CANADA"), ("BR", "Brazil", "BRAZIL"), ("KR", "South Korea", "KOREA"), ("MX", "Mexico", "MEXICO"), ("AU", "Australia", "AUSTRALIA"), ("ES", "Spain", "SPAIN"), ("ID", "Indonesia", "INDONESIA"), ("TR", "Turkey", "TURKEY"),
    ("NL", "Netherlands", "NETHERLANDS HOLLAND"), ("SA", "Saudi Arabia", "SAUDI"), ("CH", "Switzerland", "SWITZERLAND"), ("PL", "Poland", "POLAND"), ("SE", "Sweden", "SWEDEN"), ("SG", "Singapore", "SINGAPORE"), ("ZA", "South Africa", "AFRICA"), ("NZ", "New Zealand", "ZEALAND"),
];
const BANK: &str = "Source: World Bank, World Development Indicators (CC BY 4.0), once a year. ";
fn bank(t: &str) -> Vec<(String, String, i64, f64)> {
    let Ok(j) = serde_json::from_str::<serde_json::Value>(t) else { return vec![] };
    j.get(1).and_then(|x| x.as_array()).map_or(vec![], |v| v.iter().filter_map(|x| Some((x["indicator"]["id"].as_str()?.into(), x["country"]["id"].as_str()?.into(), x["date"].as_str()?.parse().ok()?, x["value"].as_f64()?))).collect())
}
fn amount(x: f64, k: usize) -> String { let f = &FACTS[k]; if f.3 == 0 { crate::model::vol((x / f.2).round()) } else { format!("{:.*}", f.3, x / f.2) } }
pub fn country(_: &mut App, r: &Req) -> View {
    let t = r.text();
    let Some(p) = PLACES.iter().find(|p| p.0 == t || p.1.to_uppercase() == t || p.2.split(' ').any(|w| w == t)).or(t.is_empty().then_some(&PLACES[0])) else { return View::say("Country", format!("These are known: {}", PLACES.map(|p| p.0).join(", "))) };
    let ids = FACTS.map(|f| f.0).join(";");
    let year = civil(now().div_euclid(DAY)).0;
    let d = web::get(&format!("wb-{}.json", p.0), &format!("https://api.worldbank.org/v2/country/{}/indicator/{ids}?source=2&format=json&per_page=2000&date={}:{year}", p.0, year - 25), None, 72 * HOUR, 0);
    let b = bank(&d.text);
    let e = matches!(p.0, "DE" | "FR" | "IT" | "ES" | "NL").then(|| web::get("ecb-hicp.csv", "https://data-api.ecb.europa.eu/service/data/HICP/M.U2+DE+FR+IT+ES+NL.N.000000.4D0.ANR?lastNObservations=13&format=csvdata", None, 12 * HOUR, 0));
    let mut docs = vec![&d];
    docs.extend(&e);
    let mut v = View::say(&format!("Country: {}", p.1), web::credit(&docs, &format!("{BANK}{}", if e.is_some() { "Monthly inflation: Eurostat through the European Central Bank." } else { "" }))).cols(&[("", 230), (">Newest", 95), (">Year", 60), (">Before", 95), (">5 Years Ago", 100), (">10 Years Ago", 105)]);
    waits(&mut v, &docs, 3600);
    let line = |id: &str| { let mut l: Vec<(i64, f64)> = b.iter().filter(|x| x.0 == id).map(|x| (x.2, x.3)).collect(); l.sort_by_key(|x| -x.0); l };
    for (k, f) in FACTS.iter().enumerate() {
        let l = line(f.0);
        let Some(x) = l.first() else { continue };
        let at = |n: i64| l.iter().find(|y| y.0 == x.0 - n).map_or(String::new(), |y| amount(y.1, k));
        v.rows.push(Line::new(vec![f.1.into(), amount(x.1, k), x.0.to_string(), at(1), at(5), at(10)]).go(format!("COUNTRIES {}", ["GROWTH", "INFLATION", "UNEMPLOYMENT", "DEBT", "ACCOUNT", "OUTPUT", "HEAD", "EXPORTS", "PEOPLE", "REAL"][k])));
    }
    if let Some(e) = &e {
        let mut m: Vec<(&str, f64)> = e.text.lines().filter(|l| l.starts_with(&format!("HICP.M.{}.", p.0))).filter_map(|l| { let w: Vec<&str> = l.splitn(10, ',').collect(); Some((*w.get(7)?, w.get(8)?.parse().ok()?)) }).collect();
        m.sort_by(|a, b| b.0.cmp(a.0));
        if let Some(x) = m.first() { v.rows.insert(0, Line::new(vec![format!("Inflation in {}, %", x.0), format!("{:.1}", x.1), String::new(), m.get(1).map_or(String::new(), |y| format!("{:.1}", y.1))])); }
    }
    let g = |id: &str| { let mut l: Vec<(f64, f64)> = line(id).iter().map(|x| (x.0 as f64, x.1)).collect(); l.reverse(); l };
    v.graph = Some(Graph { names: vec![text("Growth %"), text("Inflation %"), text("Unemployment %")], lines: vec![g(FACTS[0].0), g(FACTS[1].0), g(FACTS[2].0)], digits: 1, marks: (0..=5).map(|k| { let y = year - 25 + k * 5; (y as f64, y.to_string()) }).collect(), ..Default::default() }).filter(|_| !b.is_empty());
    if p.0 == "US" { v.rows.push(Line::head("Every month")); v.rows.push(Line::wide("Prices of the United States").go("INFLATION")); }
    v.rows.push(Line::wide("All countries").go("COUNTRIES"));
    v
}
pub fn countries(_: &mut App, r: &Req) -> View {
    let words = ["GROWTH GDP", "INFLATION PRICES", "UNEMPLOYMENT JOBS", "DEBT", "ACCOUNT", "OUTPUT SIZE", "HEAD", "EXPORTS", "PEOPLE", "REAL"];
    let one = r.args.iter().find_map(|w| words.iter().position(|x| x.split(' ').any(|y| y == w)));
    let all = PLACES.map(|p| p.0).join(";");
    let need: Vec<usize> = one.map_or(vec![0, 1, 2, 3, 4, 5], |k| vec![k]);
    let year = civil(now().div_euclid(DAY)).0;
    let docs: Vec<Doc> = need.iter().map(|k| web::get(&format!("wb-years-{k}.json"), &format!("https://api.worldbank.org/v2/country/{all}/indicator/{}?format=json&per_page=1000&date={}:{year}", FACTS[*k].0, year - 8), None, 72 * HOUR, 0)).collect();
    let refs: Vec<&Doc> = docs.iter().collect();
    let data: Vec<Vec<_>> = docs.iter().map(|d| bank(&d.text)).collect();
    let note = web::credit(&refs, &format!("{BANK}COUNTRIES DEBT compares one number over the years: GROWTH, INFLATION, UNEMPLOYMENT, DEBT, ACCOUNT, OUTPUT, HEAD, EXPORTS, PEOPLE, REAL. Double-click a country for all its numbers."));
    let mut v;
    if let Some(k) = one {
        let mut rows: Vec<(f64, Line, String)> = PLACES.iter().filter_map(|p| {
            let mut l: Vec<(i64, f64)> = data[0].iter().filter(|x| x.1 == p.0).map(|x| (x.2, x.3)).collect();
            l.sort_by_key(|x| -x.0);
            let x = *l.first()?;
            let mut c = vec![p.1.to_string(), amount(x.1, k), x.0.to_string()];
            c.extend((1..6).map(|n| l.iter().find(|y| y.0 == x.0 - n).map_or(String::new(), |y| amount(y.1, k))));
            Some((x.1, Line::new(c).go(format!("COUNTRY {}", p.0)), p.0.into()))
        }).collect();
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        v = View::say(&format!("Countries: {}", FACTS[k].1), note).cols(&[("Country", 150), (">Newest", 95), (">Year", 60), (">1 Before", 85), (">2 Before", 85), (">3 Before", 85), (">4 Before", 85), (">5 Before", 85)]);
        v.graph = Some(Graph { names: vec![FACTS[k].1.into()], lines: vec![rows.iter().enumerate().map(|(i, x)| (i as f64, x.0 / FACTS[k].2)).collect()], bars: true, digits: FACTS[k].3, marks: rows.iter().enumerate().map(|(i, x)| (i as f64, x.2.clone())).collect(), ..Default::default() }).filter(|_| !rows.is_empty());
        v.rows = rows.into_iter().map(|x| x.1).collect();
    } else {
        let newest = |k: usize, c: &str| data[k].iter().filter(|x| x.1 == c).max_by_key(|x| x.2);
        v = View::say("Countries", note).cols(&[("Country", 150), (">Growth %", 85), (">Inflation %", 95), (">Unemployed %", 105), (">Debt %", 75), (">Account %", 85), (">Output, bn $", 100)]);
        v.rows = PLACES.iter().map(|p| { let mut l = Line::new(std::iter::once(p.1.to_string()).chain((0..6).map(|k| newest(k, p.0).map_or(String::new(), |x| amount(x.3, k)))).collect()).go(format!("COUNTRY {}", p.0)); for k in [0, 4] { if let Some(x) = newest(k, p.0) { l = l.sign(k + 1, x.3); } } l }).filter(|l| l.cells[1..].iter().any(|c| !c.is_empty())).collect();
    }
    waits(&mut v, &refs, 3600);
    v
}

pub fn papers(id: &str, q: &str) -> (Doc, Vec<Story>) {
    let d = web::get(&format!("gdelt-{}.json", id.chars().take(60).collect::<String>()), &format!("https://api.gdeltproject.org/api/v2/doc/doc?query={q}%20sourcelang:english&mode=artlist&format=json&maxrecords=75&sort=datedesc&timespan=3d"), None, HOUR / 4, 0);
    let list = stories(&d.text);
    web::allow(list.iter().map(|x| x.2.clone()));
    (d, list)
}
pub fn press(a: &mut App, r: &Req) -> View {
    let t = r.text().to_lowercase();
    let words: String = t.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace() || *c == '-').collect();
    let mut v = View::say("World News", "Source: The GDELT Project, www.gdeltproject.org. PRESS OIL SUPPLY finds news of the last days with these words in any newspaper; a line opens its page in the browser.");
    if words.trim().len() < 3 { v.note = format!("Write what to look for behind the command. {}", v.note); return v; }
    let q = words.split_whitespace().collect::<Vec<_>>().join("%20");
    let (d, list) = papers(&words.split_whitespace().collect::<Vec<_>>().join("-"), &q);
    v.title = format!("World News: {t}");
    v.note = web::credit(&[&d], &v.note);
    if !d.text.is_empty() && list.is_empty() && !d.busy { v.note = format!("Nothing was found. {}", v.note); }
    v = v.cols(&[("Time", 110), ("Title", 520), ("Newspaper", 150), ("Country", 110)]);
    waits(&mut v, &[&d], 120);
    v.rows = list.into_iter().map(|(ts, title, link, from, land)| Line::new(vec![crate::news::clock(ts, a.set.zone, now()), title, from, land]).go(link)).collect();
    v
}
type Story = (i64, String, String, String, String);
fn stories(t: &str) -> Vec<Story> {
    let Ok(j) = serde_json::from_str::<serde_json::Value>(t) else { return vec![] };
    let mut seen = std::collections::HashSet::new();
    j["articles"].as_array().map_or(vec![], |v| v.iter().filter_map(|x| {
        let s = |k: &str| x[k].as_str().unwrap_or("").to_string();
        let d = s("seendate");
        let n = |a: usize, b: usize| d.get(a..b).and_then(|x| x.parse::<i64>().ok());
        let ts = (days_from_civil(n(0, 4)?, n(4, 6)? as u32, n(6, 8)? as u32) * 86_400 + n(9, 11)? * 3600 + n(11, 13)? * 60) * 1_000_000_000;
        let title = web::plain(&s("title"));
        (seen.insert(title.clone()) && s("url").starts_with("https://")).then(|| (ts, title, s("url"), s("domain"), s("sourcecountry")))
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curves_are_read_from_all_three_publishers() {
        let us = table("Date,\"1 Mo\",\"1.5 Month\",\"2 Yr\",\"10 Yr\"\n12/23/2026,4.35,4.42,4.86,5.03\n12/24/2026,4.35,,4.85,5.04\n");
        assert_eq!((us.len(), us[0].0, us[0].1.len()), (2, days_from_civil(2026, 12, 24), 3));
        assert_eq!(rate(&us[0].1, 6.0), Some(4.945));
        let jp = table("Interest Rate,,(Unit : %)\nDate,1Y,40Y\n2026/12/1,1.678,4.035\n,,\n\"  If you cannot\",,\n");
        assert_eq!(jp, vec![(days_from_civil(2026, 12, 1), vec![(1.0, 1.678), (40.0, 4.035)])]);
        let eu = euro("KEY,FREQ\nYC.B.U2.EUR.4F.G_N_A.SV_C_YM.SR_10Y,B,U2,EUR,4F,G_N_A,SV_C_YM,SR_10Y,2026-12-23,3.2953,A\nYC.B.U2.EUR.4F.G_N_A.SV_C_YM.SR_3M,B,U2,EUR,4F,G_N_A,SV_C_YM,SR_3M,2026-12-23,2.1,A\n");
        assert_eq!(eu, vec![(days_from_civil(2026, 12, 23), vec![(0.25, 2.1), (10.0, 3.2953)])]);
    }
    #[test]
    fn a_bond_at_par_yields_its_coupon() {
        assert!((bond(5.0, 10.0, 5.0).0 - 100.0).abs() < 1e-9);
        assert!((bond(5.0, 10.0, 6.0).0 - 92.5613).abs() < 1e-3);
        assert!((yield_of(5.0, 10.0, 92.5613) - 6.0).abs() < 1e-4);
        let (p, d, _) = bond(5.0, 10.0, 6.0);
        let by_step = (bond(5.0, 10.0, 5.99).0 - bond(5.0, 10.0, 6.01).0) / p / 0.02 * 100.0;
        assert!((d / 1.03 - by_step).abs() < 1e-3);
    }
    #[test]
    fn a_flat_curve_gives_itself_back() {
        let c = vec![(0.25, 4.0), (30.0, 4.0)];
        let d = discounts(&c, 62);
        assert!((swap_rate(&d[..=20]) - 4.0).abs() < 1e-9);
        assert!((d[20] - 1.02f64.powi(-20)).abs() < 1e-12);
        assert!((between(2.0, 5.0, 3.0, 10.0) - 4.0098).abs() < 1e-3);
        assert!((failure(1.2, 0.6) - 0.02).abs() < 1e-12);
    }
    #[test]
    fn answers_of_the_world_bank_and_of_gdelt_are_read() {
        assert_eq!(bank(r#"[{"page":1},[{"indicator":{"id":"A"},"country":{"id":"DE"},"date":"2025","value":0.2},{"indicator":{"id":"A"},"country":{"id":"DE"},"date":"2024","value":null}]]"#), vec![("A".into(), "DE".into(), 2025, 0.2)]);
        let s = stories(r#"{"articles":[{"url":"https://a.b/c","title":"Oil &amp; gas","seendate":"20261226T101500Z","domain":"a.b","sourcecountry":"Japan"},{"url":"https://d/","title":"Oil &amp; gas","seendate":"20261226T101500Z"}]}"#);
        assert_eq!((s.len(), s[0].1.as_str(), s[0].0), (1, "Oil & gas", (days_from_civil(2026, 12, 26) * 86_400 + 10 * 3600 + 900) * 1_000_000_000));
    }
}
