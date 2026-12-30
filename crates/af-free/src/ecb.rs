use crate::ex::Sym;
use crate::http::Http;
use af_core::*;
use std::collections::HashMap;

const TICK: f64 = 0.001;
const DAY: i64 = 86_400_000_000_000;

pub fn syms() -> Vec<Sym> {
    vec![Sym { name: "USDX".into(), desc: "US Dollar Index, daily, from reference rates of the ECB".into(), tick: TICK, step: TICK, lot: 1.0, size: 1.0 }]
}
fn mark<'a>(t: &'a str, name: &str) -> Option<&'a str> {
    t.split_once(name)?.1.strip_prefix("=\"")?.split('"').next()
}
fn index(xml: &str) -> Vec<(i64, f64)> {
    let mut v: Vec<(i64, f64)> = xml.split("<Cube time").skip(1).filter_map(|t| {
        let d: Vec<i64> = t.strip_prefix("=\"")?.split('"').next()?.split('-').filter_map(|x| x.parse().ok()).collect();
        let &[y, m, d] = &d[..] else { return None };
        let r: HashMap<&str, f64> = t.split("<Cube currency").skip(1).filter_map(|c| Some((c.strip_prefix("=\"")?.split('"').next()?, mark(c, "rate")?.parse().ok()?))).collect();
        let usd = *r.get("USD").filter(|x| **x > 0.0)?;
        let per = |c: &str| r.get(c).filter(|x| **x > 0.0).map(|v| v / usd);
        Some((store::days_from_civil(y, m as u32, d as u32), 50.14348112 * usd.powf(-0.576) * per("JPY")?.powf(0.136) * per("GBP")?.powf(0.119) * per("CAD")?.powf(0.091) * per("SEK")?.powf(0.042) * per("CHF")?.powf(0.036)))
    }).collect();
    v.sort_by_key(|x| x.0);
    v
}
pub async fn bars(from: Nanos, to: Nanos) -> Result<Vec<Bar>, String> {
    let short = crate::now() - from < 85 * DAY;
    let b = Http::default().get(&format!("https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist{}.xml", if short { "-90d" } else { "" }), None).await?;
    let v = index(&String::from_utf8_lossy(&b));
    if v.is_empty() { return Err("the European Central Bank sent no rates".into()); }
    Ok(v.into_iter().map(|(d, x)| (d * DAY, (x / TICK).round() as i64)).filter(|b| b.0 >= from && b.0 < to).map(|(ts, p)| Bar { ts, o: p, h: p, l: p, c: p, vol: 0, bid_vol: 0, ask_vol: 0, trades: 2, near: [0; 2] }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_index_is_the_published_formula() {
        let day = |d: &str, usd: &str, jpy: &str| format!(r#"<Cube time="{d}"><Cube currency="USD" rate="{usd}"/><Cube currency="JPY" rate="{jpy}"/><Cube currency="GBP" rate="1"/><Cube currency="CAD" rate="1"/><Cube currency="SEK" rate="1"/><Cube currency="CHF" rate="1"/></Cube>"#);
        let v = index(&format!(r#"<x><Cube>{}{}<Cube time="2026-12-22"><Cube currency="USD" rate="1.1"/></Cube></Cube></x>"#, day("2026-12-24", "1.0", "100"), day("2026-12-23", "1.0", "1")));
        assert_eq!(v.iter().map(|x| x.0).collect::<Vec<_>>(), [store::days_from_civil(2026, 12, 23), store::days_from_civil(2026, 12, 24)]);
        assert!((v[0].1 - 50.14348112).abs() < 1e-9 && (v[1].1 - 50.14348112 * 100f64.powf(0.136)).abs() < 1e-9);
        assert!(index("nothing").is_empty());
    }
    #[test]
    #[ignore = "asks the bank"]
    fn the_bank_answers() {
        let v = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(bars(0, i64::MAX)).unwrap();
        println!("{} days, first {:?}, last {:?}", v.len(), v.first().map(|b| (store::civil(b.ts / DAY), b.c)), v.last().map(|b| (store::civil(b.ts / DAY), b.c)));
        assert!(v.len() > 6000);
    }
}
