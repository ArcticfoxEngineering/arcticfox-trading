use af_core::store::{civil, days_from_civil};

const M: &[u8; 12] = b"FGHJKMNQUVXZ";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contract<'a> {
    pub root: &'a str,
    pub month: usize,
    pub year: &'a str,
    pub ex: &'a str,
}
fn digits(ex: &str) -> bool {
    matches!(ex, "EUREX" | "CFE")
}
pub fn parse(sym: &str) -> Option<Contract<'_>> {
    let (s, ex) = sym.split_once('-')?;
    if digits(ex) {
        let at = s.len().checked_sub(4).filter(|k| *k > 0 && s.is_char_boundary(*k) && !s.as_bytes()[*k - 1].is_ascii_digit() && s[*k..].bytes().all(|c| c.is_ascii_digit()))?;
        let month = s[at..at + 2].parse::<usize>().ok()?.checked_sub(1).filter(|m| *m < 12)?;
        return Some(Contract { root: &s[..at], month, year: &s[at + 2..], ex });
    }
    let n = s.bytes().rev().take_while(u8::is_ascii_digit).count();
    let at = s.len().checked_sub(n + 1).filter(|k| (1..=2).contains(&n) && *k > 0 && s.is_char_boundary(*k))?;
    Some(Contract { root: &s[..at], month: M.iter().position(|c| *c == s.as_bytes()[at])?, year: &s[at + 1..], ex })
}
impl Contract<'_> {
    fn full(&self, near: i64) -> i64 {
        let y: i64 = self.year.parse().unwrap_or(0);
        if self.year.len() > 1 { return 2000 + y; }
        let q = near / 10 * 10 + y;
        if q > near + 5 { q - 10 } else if q < near - 4 { q + 10 } else { q }
    }
    fn name(&self, n: i64) -> String {
        let y = n.div_euclid(12);
        if digits(self.ex) { return format!("{}{:02}{:02}-{}", self.root, n.rem_euclid(12) + 1, y % 100, self.ex); }
        format!("{}{}{}-{}", self.root, M[n.rem_euclid(12) as usize] as char, if self.year.len() > 1 { format!("{:02}", y % 100) } else { (y % 10).to_string() }, self.ex)
    }
}

pub fn dated(sym: &str, desc: &str, today: i64) -> String {
    let Some(c) = parse(sym).filter(|_| !desc.is_empty()) else { return desc.into() };
    let m = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][c.month];
    if desc.rsplit(' ').next().is_some_and(|w| w.starts_with(m)) { return desc.into(); }
    format!("{desc} {m}{:02}", c.full(af_core::store::civil(today).0 as i64) % 100)
}
pub fn product(pattern: &str) -> &str {
    pattern.split(['?', '#']).next().unwrap_or("").trim_end_matches("-CALC")
}
fn months(root: &str) -> (&'static [u8], &'static [u8]) {
    let one = |m: &'static [u8]| (m, m);
    match root {
        "CL" | "MCL" | "QM" | "NG" | "MNG" | "QG" | "RB" | "HO" | "BTC" | "MBT" | "ETH" | "MET" | "BZ" | "BB" | "TTF" | "TTG" | "ZQ" | "SR1" | "ALI" | "6L" | "10Y" | "2YY" | "5YY" | "30Y" | "VX" | "VXM" => one(M),
        "GC" | "MGC" => (b"GJMQVZ", b"GJMQZ"),
        "QO" | "1OZ" | "LE" => one(b"GJMQVZ"),
        "HE" => one(b"GJKMNQVZ"),
        "GF" => one(b"FHJKQUVX"),
        "LBR" | "ZR" => one(b"FHKNUX"),
        "SI" | "SIL" | "HG" | "MHG" | "QI" | "ZC" | "ZW" | "KE" | "XC" | "XW" | "MZC" | "MZW" | "ZO" => one(b"HKNUZ"),
        "PL" => one(b"FJNV"),
        "ZS" | "XK" | "MZS" => one(b"FHKNQUX"),
        "ZM" | "ZL" | "MZM" | "MZL" => one(b"FHKNQUVZ"),
        _ => one(b"HMUZ"),
    }
}
pub const MARKETS: [(&str, &[(&str, &str)]); 10] = [
    ("Stock Indexes", &[("ES", "SPX SPX500 US500 SP500"), ("MES", ""), ("NQ", "NDX NAS100 US100 USTEC"), ("MNQ", ""), ("YM", "DJI US30 DOWI"), ("MYM", ""), ("RTY", "RUT US2000"), ("M2K", ""), ("EMD", ""), ("NKD", "JPN225"), ("NIY", ""), ("MNK", ""), ("NES", ""), ("NNQ", ""), ("NDOW", ""), ("N2K", ""), ("FDAX", "GER40 GER30 DE40 DAX"), ("FDXM", ""), ("FDXS", ""), ("FESX", "EU50 EUSTX50 STOXX50"), ("FSXE", ""), ("FXXP", ""), ("VX", "VIX"), ("VXM", "VOLX")]),
    ("Sectors", &[("XAK", "XLK"), ("XAF", "XLF"), ("XAE", "XLE"), ("XAV", "XLV"), ("XAI", "XLI"), ("XAY", "XLY"), ("XAP", "XLP"), ("XAU", "XLU"), ("XAB", "XLB"), ("XAZ", "XLC")]),
    ("Forex", &[("6E", "EURUSD"), ("M6E", ""), ("E7", ""), ("6B", "GBPUSD"), ("M6B", ""), ("6A", "AUDUSD"), ("M6A", ""), ("6N", "NZDUSD"), ("6J", "JPYUSD"), ("J7", ""), ("MJY", ""), ("6C", "CADUSD"), ("MCD", ""), ("6S", "CHFUSD"), ("MSF", ""), ("6M", "MXNUSD"), ("6L", "BRLUSD USDBRL"), ("RP", ""), ("RY", ""), ("EAD", ""), ("ECD", ""), ("PJY", ""), ("CJY", ""), ("SEK", "SEKUSD"), ("NOK", "NOKUSD"), ("6Z", "ZARUSD"), ("CNH", "")]),
    ("Currency Pairs", &[("USDJPY", ""), ("USDCAD", ""), ("USDCHF", ""), ("AUDCAD", ""), ("AUDCHF", ""), ("AUDJPY", ""), ("AUDNZD", ""), ("CADJPY", ""), ("CADCHF", ""), ("CHFJPY", ""), ("EURAUD", ""), ("EURCAD", ""), ("EURCHF", ""), ("EURGBP", ""), ("EURJPY", ""), ("EURNOK", ""), ("EURNZD", ""), ("EURSEK", ""), ("GBPAUD", ""), ("GBPCAD", ""), ("GBPCHF", ""), ("GBPJPY", ""), ("GBPNZD", ""), ("NZDCAD", ""), ("NZDCHF", ""), ("NZDJPY", ""), ("USDCNH", ""), ("USDNOK", ""), ("USDSEK", ""), ("USDMXN", ""), ("USDZAR", ""), ("ZARJPY", "")]),
    ("Currency Indexes", &[("USDX", "DXY USDOLLAR"), ("USD-X", ""), ("EUR-X", ""), ("GBP-X", ""), ("JPY-X", ""), ("CHF-X", ""), ("CAD-X", ""), ("AUD-X", ""), ("NZD-X", "")]),
    ("Interest Rates", &[("ZT", "2USNOTE"), ("ZF", "5USNOTE"), ("ZN", "10USNOTE"), ("TN", ""), ("ZB", ""), ("UB", ""), ("MTN", ""), ("MWN", ""), ("2YY", ""), ("5YY", ""), ("10Y", ""), ("30Y", ""), ("ZQ", ""), ("SR1", ""), ("SR3", ""), ("FGBL", "BUND"), ("FGBM", "BOBL"), ("FGBS", "SCHATZ"), ("FGBX", "BUXL"), ("FBTP", "BTP"), ("FBTS", ""), ("FOAT", "OAT")]),
    ("Metals", &[("GC", "XAUUSD GOLD"), ("MGC", ""), ("QO", ""), ("1OZ", ""), ("SI", "XAGUSD SILVER"), ("SIL", ""), ("QI", ""), ("HG", "COPPER"), ("MHG", ""), ("PL", "XPTUSD"), ("PA", "XPDUSD"), ("ALI", "")]),
    ("Energy", &[("CL", "USOIL WTI"), ("MCL", ""), ("QM", ""), ("BZ", "UKOIL BRENT"), ("BB", ""), ("NG", "NATGAS NGAS"), ("MNG", ""), ("QG", ""), ("RB", ""), ("HO", ""), ("TTF", ""), ("TTG", "")]),
    ("Agriculture", &[("ZC", "CORNF"), ("MZC", ""), ("XC", ""), ("ZW", "WHEATF"), ("MZW", ""), ("XW", ""), ("KE", ""), ("ZS", "SOYF"), ("MZS", ""), ("XK", ""), ("ZL", ""), ("MZL", ""), ("ZM", ""), ("MZM", ""), ("ZO", ""), ("ZR", ""), ("LE", ""), ("HE", ""), ("GF", ""), ("LBR", "")]),
    ("Crypto", &[("BTC", ""), ("MBT", ""), ("ETH", ""), ("MET", "")]),
];
pub fn alias(name: &str) -> Option<&'static str> {
    MARKETS.iter().flat_map(|m| m.1).find(|p| p.1.split(' ').any(|n| !n.is_empty() && n == name)).map(|p| p.0)
}
fn work_days_before(mut day: i64, n: i64) -> i64 {
    let free = |d: i64| matches!((d + 4).rem_euclid(7), 0 | 6);
    for _ in 0..n { day -= 1; while free(day) { day -= 1; } }
    day
}
fn roll(root: &str, year: i64, month: usize) -> Option<i64> {
    let first = days_from_civil(year, month as u32 + 1, 1);
    let friday = |first: i64| first + (1 - first).rem_euclid(7);
    Some(match root {
        "ES" | "MES" | "NQ" | "MNQ" | "RTY" | "M2K" | "YM" | "MYM" | "6A" | "6B" | "6C" | "6E" | "6J" | "6S" | "6N" | "6M" | "6Z" | "SEK" | "NOK" | "CNH" | "M6E" | "M6B" | "M6A" | "EMD" | "NES" | "NNQ" | "N2K" | "NDOW" | "E7" | "J7" | "MSF" | "MJY" | "MCD" | "RP" | "RY" | "PJY" | "CJY" | "EAD" | "ECD"
        | "FDAX" | "FDXM" | "FDXS" | "FESX" | "FSXE" | "FXXP" | "XAB" | "XAE" | "XAF" | "XAI" | "XAK" | "XAP" | "XAU" | "XAV" | "XAY" | "XAZ" => friday(first) + 14 - 4,
        "CL" | "MCL" | "QM" => { let (y, m, _) = civil(first - 1); work_days_before(work_days_before(days_from_civil(y, m, 25) + 1, 1), 6) }
        "NG" | "MNG" | "QG" => work_days_before(first, 6),
        "RB" | "HO" => work_days_before(first, 5),
        "BTC" | "MBT" | "ETH" | "MET" => { let next = days_from_civil(year + (month as i64 + 1) / 12, (month as u32 + 1) % 12 + 1, 1); friday(next - 7) - 2 }
        "VX" | "VXM" => friday(days_from_civil(year + (month as i64 + 1) / 12, (month as u32 + 1) % 12 + 1, 1)) + 14 - 30 - 5,
        "FGBL" | "FGBM" | "FGBS" | "FGBX" | "FBTP" | "FBTS" | "FOAT" => work_days_before(first + 9, 3),
        "GC" | "MGC" | "SI" | "SIL" | "HG" | "MHG" | "PL" | "PA" | "ZB" | "ZN" | "ZF" | "ZT" | "TN" | "UB" | "ZC" | "ZW" | "KE" | "ZS" | "ZM" | "ZL"
        | "QO" | "1OZ" | "QI" | "MTN" | "MWN" | "XC" | "XW" | "XK" | "MZC" | "MZW" | "MZS" | "MZM" | "MZL" | "ZO" | "ZR" => work_days_before(first, 3),
        _ => return None,
    })
}
fn roll_or_guess(root: &str, n: i64) -> i64 {
    let (y, m) = (n.div_euclid(12), n.rem_euclid(12) as usize);
    roll(root, y, m).unwrap_or_else(|| work_days_before(days_from_civil(y, m as u32 + 1, 1), 3))
}

fn end(root: &str, n: i64) -> i64 {
    let (r, month) = (roll_or_guess(root, n), days_from_civil(n.div_euclid(12), n.rem_euclid(12) as u32 + 1, 1));
    if r >= month { r + 4 } else if months(root).0 == M { r + 6 } else { days_from_civil((n + 1).div_euclid(12), (n + 1).rem_euclid(12) as u32 + 1, 1) - 1 }
}
pub fn dates(sym: &str, today: i64) -> Option<(i64, i64)> {
    let c = parse(sym)?;
    let n = c.full(civil(today).0) * 12 + c.month as i64;
    Some((roll(c.root, n.div_euclid(12), c.month)?, end(c.root, n)))
}
pub fn ended(sym: &str, today: i64) -> Option<(i64, i64)> {
    let c = parse(sym)?;
    let n = c.full(civil(today).0) * 12 + c.month as i64;
    let r = roll(c.root, n.div_euclid(12), c.month)?;
    Some((r, end(c.root, n))).filter(|x| x.1 < today)
}
pub fn expired(sym: &str, today: i64) -> Option<String> {
    let c = parse(sym)?;
    roll(c.root, 2026, c.month)?;
    let (y, m, _) = civil(today);
    let now = y * 12 + m as i64 - 1;
    (now - 12..now + 3).rev().find(|n| months(c.root).1.contains(&M[n.rem_euclid(12) as usize]) && end(c.root, *n) < today).map(|n| c.name(n))
}

pub fn rollover_day(sym: &str, today: i64) -> Option<i64> {
    let c = parse(sym)?;
    roll(c.root, c.full(civil(today).0), c.month)
}
pub fn first_day(sym: &str, today: i64) -> i64 {
    parse(sym).filter(|c| c.year.len() == 1).map_or(0, |c| days_from_civil(c.full(civil(today).0) - 8, 1, 1))
}
pub fn next_contract(sym: &str) -> Option<String> {
    let c = parse(sym)?;
    let now = c.full(2026) * 12 + c.month as i64;
    let next = (now + 1..now + 13).find(|i| months(c.root).1.contains(&M[(i % 12) as usize]))?;
    Some(c.name(next))
}
pub fn active(root: &str, ex: &str, today: i64) -> String {
    let c = Contract { root, month: 0, year: "0", ex };
    let (y, m, _) = civil(today);
    let now = y * 12 + m as i64 - 1;
    let n = (now - 1..now + 24).find(|n| months(root).1.contains(&M[n.rem_euclid(12) as usize]) && roll_or_guess(root, *n) > today).unwrap_or(now);
    c.name(n)
}
pub fn better(sym: &str, today: i64) -> Option<String> {
    let c = parse(sym)?;
    roll(c.root, 2026, c.month)?;
    let a = active(c.root, c.ex, today);
    (parse(&a)?.month != c.month || c.full(civil(today).0) % 10 != a.split('-').next()?.bytes().last()? as i64 - b'0' as i64).then_some(a)
}
pub fn contracts(pattern: &str, today: i64) -> Vec<String> {
    let (Some((root, _)), Some((_, ex))) = (pattern.split_once(['?', '#']), pattern.split_once('-')) else { return vec![pattern.into()] };
    let c = Contract { root, month: 0, year: "0", ex };
    let (y, m, _) = civil(today);
    let now = y * 12 + m as i64 - 1;
    let v: Vec<i64> = (now..now + 24).filter(|n| months(root).0.contains(&M[n.rem_euclid(12) as usize])).collect();
    let first = active(root, ex, today);
    let at = v.iter().position(|n| c.name(*n) == first).unwrap_or(0);
    let old = v[..at].iter().filter(|n| roll_or_guess(root, **n) + 4 >= today || !months(root).0.eq(b"HMUZ"));
    let mut v: Vec<String> = v[at..].iter().take(8).chain(old).map(|n| c.name(*n)).collect();
    if let Some(e) = expired(&first, today).filter(|e| !v.contains(e)) { v.push(e); }
    v
}

pub fn curve(sym: &str, today: i64) -> Vec<Leg> {
    let Some(c) = parse(sym) else { return vec![] };
    let (y, m, _) = civil(today);
    let now = y * 12 + m as i64 - 1;
    let v = (now..now + 60).filter(|n| months(c.root).0.contains(&M[n.rem_euclid(12) as usize]) && roll_or_guess(c.root, *n) + 4 >= today).take(24);
    v.map(|n| { let d = days_from_civil(n.div_euclid(12), n.rem_euclid(12) as u32 + 1, 1); Leg { sym: c.name(n), from: d, to: d } }).collect()
}

pub fn front(sym: &str) -> Option<String> {
    parse(sym).map(|c| format!("@{}-{}", c.root, c.ex))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Leg {
    pub sym: String,
    pub from: i64,
    pub to: i64,
}
pub fn chain(sym: &str, from: i64, today: i64, yearly: bool) -> Vec<Leg> {
    let Some(c) = parse(sym) else { return vec![Leg { sym: sym.into(), from, to: i64::MAX }] };
    let last = c.full(civil(today).0) * 12 + c.month as i64;
    let (mut v, mut n, mut to) = (vec![], last, i64::MAX);
    loop {
        let old = if yearly { n - 12 } else { (n - 12..n).rev().find(|k| months(c.root).1.contains(&M[k.rem_euclid(12) as usize])).unwrap() };
        let start = roll_or_guess(c.root, old);
        if n == last && start > today { return vec![Leg { sym: sym.into(), from, to }]; }
        v.push(Leg { sym: if n == last { sym.into() } else { c.name(n) }, from: start.max(from), to });
        if start <= from || v.len() >= 400 { break; }
        (n, to) = (old, start);
    }
    v.reverse();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    const D: fn(i64, u32, u32) -> i64 = days_from_civil;

    #[test]
    fn a_description_tells_the_month() {
        let d = 20_811;
        assert_eq!(dated("ESH7-CME", "E-mini S&P 500", d), "E-mini S&P 500 Mar27");
        assert_eq!(dated("ESH7-CME", "E-mini S&P 500 Mar27", d), "E-mini S&P 500 Mar27");
        assert_eq!((dated("BTC-USD-COINBASE", "Bitcoin", d), dated("ESH7-CME", "", d)), ("Bitcoin".into(), String::new()));
    }
    #[test]
    fn eurex_writes_the_month_in_digits() {
        let c = parse("FDAX0327-EUREX").unwrap();
        assert_eq!((c.root, c.month, c.year), ("FDAX", 2, "27"));
        assert_eq!((parse("FDAX1327-EUREX"), parse("0327-EUREX"), product("FDAX####-EUREX")), (None, None, "FDAX"));
        assert_eq!((parse("VX010627-CFE"), contracts("VX####-CFE", days_from_civil(2026, 12, 24))[0].as_str()), (None, "VX0127-CFE"));
        let day = days_from_civil(2026, 12, 24);
        assert_eq!(contracts("FDAX####-EUREX", day)[..2], ["FDAX0327-EUREX", "FDAX0627-EUREX"]);
        assert_eq!((next_contract("FDAX1227-EUREX").as_deref(), better("FDXM0627-EUREX", day).as_deref()), (Some("FDAX0328-EUREX"), Some("FDXM0327-EUREX")));
    }
    #[test]
    fn names_are_read() {
        assert_eq!(parse("ESH7-CME"), Some(Contract { root: "ES", month: 2, year: "7", ex: "CME" }));
        assert_eq!(parse("6EM27-CME").map(|c| (c.root, c.month, c.full(2026))), Some(("6E", 5, 2027)));
        assert!(parse("BTCUSDT-BINANCE").is_none() && parse("H7-CME").is_none() && parse("ES-CME").is_none());
        assert_eq!((parse("ESZ0-CME").unwrap().full(2026), parse("ESZ9-CME").unwrap().full(2026), parse("ESZ1-CME").unwrap().full(2026)), (2030, 2029, 2031));
    }
    #[test]
    fn contracts_follow_each_other() {
        let n = |s: &str| next_contract(s).unwrap_or_default();
        assert_eq!((n("ESH7-CME"), n("ESZ26-CME"), n("CLZ6-NYMEX"), n("ESZ9-CME"), n("GCQ6-COMEX"), n("EURUSD")), ("ESM7-CME".into(), "ESH27-CME".into(), "CLF7-NYMEX".into(), "ESH0-CME".into(), "GCZ6-COMEX".into(), String::new()));
    }
    #[test]
    fn a_curve_has_every_month_ahead() {
        let v = curve("CLH7-NYMEX", D(2026, 12, 22));
        assert_eq!((v.len(), v[0].sym.as_str(), v[0].from, v[1].sym.as_str()), (24, "CLG7-NYMEX", D(2027, 2, 1), "CLH7-NYMEX"));
        assert_eq!(curve("ESH7-CME", D(2026, 12, 22))[0].sym, "ESH7-CME");
        assert!(curve("BTCUSDT-BINANCE", 0).is_empty());
        assert_eq!((front("ESH7-CME").as_deref(), front("@ES-CME"), front("BTCUSDT-BINANCE")), (Some("@ES-CME"), None, None));
    }
    #[test]
    fn trading_moves_on_before_a_contract_ends() {
        let t = D(2026, 12, 22);
        assert_eq!((rollover_day("ESZ6-CME", t), rollover_day("ESH7-CME", t)), (Some(D(2026, 12, 14)), Some(D(2027, 3, 15))));
        assert_eq!((rollover_day("CLG7-NYMEX", t), rollover_day("GCG7-COMEX", t), rollover_day("BTCZ6-CME", t)), (Some(D(2027, 1, 15)), Some(D(2027, 1, 27)), Some(D(2026, 12, 23))));
        assert_eq!(rollover_day("XXH7-CME", t), None);
        assert_eq!((first_day("ESH7-CME", t), first_day("ESH27-CME", t), first_day("BTCUSDT-BINANCE", t)), (D(2019, 1, 1), 0, 0));
    }
    #[test]
    fn the_most_traded_contract_comes_first() {
        let t = D(2026, 12, 22);
        assert_eq!(contracts("ES?#-CME", t)[..3], ["ESH7-CME", "ESM7-CME", "ESU7-CME"]);
        let g = contracts("GC?#-COMEX", t);
        assert_eq!((g[0].as_str(), &g[g.len() - 2..]), ("GCG7-COMEX", &["GCZ6-COMEX".to_string(), "GCQ6-COMEX".into()][..]));
        assert_eq!(contracts("ES?#-CME", t).last().unwrap(), "ESZ6-CME");
        assert_eq!((expired("ESH27-CME", t).as_deref(), expired("CLG7-NYMEX", D(2026, 12, 24)).as_deref(), expired("XXH7-CME", t)), (Some("ESZ26-CME"), Some("CLF7-NYMEX"), None));
        assert_eq!((ended("ESZ6-CME", t), ended("ESH7-CME", t), ended("GCZ6-COMEX", t)), (Some((D(2026, 12, 14), D(2026, 12, 18))), None, None));
        assert_eq!((active("CL", "NYMEX", t), active("GC", "COMEX", D(2026, 8, 28)), active("ES", "CME", D(2026, 12, 13)), active("ES", "CME", D(2026, 12, 14))), ("CLG7-NYMEX".into(), "GCZ6-COMEX".into(), "ESZ6-CME".into(), "ESH7-CME".into()));
        assert_eq!((better("GCZ6-COMEX", t), better("GCG7-COMEX", t), better("ESM7-CME", t), better("BTCUSDT-BINANCE", t)), (Some("GCG7-COMEX".into()), None, Some("ESH7-CME".into()), None));
    }
    #[test]
    fn a_chain_reaches_back_without_gaps() {
        let t = D(2026, 12, 22);
        let v = chain("ESH7-CME", D(2000, 1, 1), t, false);
        assert_eq!((v.len(), v[v.len() - 1].clone(), v[v.len() - 2].clone()), (109, Leg { sym: "ESH7-CME".into(), from: D(2026, 12, 14), to: i64::MAX }, Leg { sym: "ESZ6-CME".into(), from: D(2026, 9, 14), to: D(2026, 12, 14) }));
        assert!(v.windows(2).all(|w| w[0].to == w[1].from && w[0].from < w[0].to) && v[0].from == D(2000, 1, 1) && v[0].sym == "ESH0-CME");
        assert_eq!(chain("ESM7-CME", 5, t, false), [Leg { sym: "ESM7-CME".into(), from: 5, to: i64::MAX }]);
        assert_eq!(chain("GCG7-COMEX", D(2026, 7, 1), t, false).iter().map(|l| l.sym.as_str()).collect::<Vec<_>>(), ["GCQ6-COMEX", "GCZ6-COMEX", "GCG7-COMEX"]);
        assert_eq!(chain("BTCUSDT-BINANCE", 5, t, false), [Leg { sym: "BTCUSDT-BINANCE".into(), from: 5, to: i64::MAX }]);
        assert_eq!(chain("ESH27-CME", D(2026, 10, 1), t, false)[0].sym, "ESZ26-CME");
        let y = chain("ESH7-CME", D(2024, 1, 1), t, true);
        assert_eq!((y.len(), y[0].sym.as_str(), y[2].from), (4, "ESH4-CME", D(2025, 3, 17)));
    }
}
