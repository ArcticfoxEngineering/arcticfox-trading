pub use af_options::futures::*;

pub fn session(sym: &str, ts: i64) -> i64 {
    let sec = ts.div_euclid(1_000_000_000);
    (sec + shift(sym, ts)).div_euclid(86_400)
}
pub fn session_start(sym: &str, day: i64) -> i64 {
    let ts = day * af_core::store::DAY;
    ts - shift(sym, ts) * 1_000_000_000
}
fn shift(sym: &str, ts: i64) -> i64 {
    static ZONE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let cme = crate::calc::is(sym) || parse(sym).is_some_and(|c| matches!(c.ex, "CME" | "CBOT" | "NYMEX" | "COMEX"));
    if !cme { return 0; }
    let z = *ZONE.get_or_init(|| af_chart::time::zone_names().position(|n| n.starts_with("Chicago")).unwrap_or(0));
    af_chart::time::offset(z, ts) + 7 * 3600
}

#[cfg(test)]
mod tests {
    use super::*;
    const D: fn(i64, u32, u32) -> i64 = af_core::store::days_from_civil;

    #[test]
    fn a_trading_day_begins_in_the_evening() {
        let (d, h) = (D(2026, 12, 24), 3_600_000_000_000i64);
        let at = |day: i64, hour: i64| day * 24 * h + hour * h;
        assert_eq!([22, 23].map(|x| session("ESH7-CME", at(d - 1, x))), [d - 1, d]);
        assert_eq!((session_start("ESH7-CME", d), session("BTC-USD-COINBASE", at(d - 1, 23))), (at(d - 1, 23), d - 1));
        let s = D(2026, 7, 8);
        assert_eq!((session("ESU6-CME", at(s - 1, 22)), session_start("ESU6-CME", s)), (s, at(s - 1, 22)));
    }
    #[test]
    fn a_pattern_fits_the_digits_of_eurex() {
        assert!(crate::model::pattern_fits("FDAX####-EUREX", "FDAX0327-EUREX"));
    }
}
