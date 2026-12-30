
const M: &[u8; 12] = b"FGHJKMNQUVXZ";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Product {
    pub exchange: String,
    pub code: String,
    pub name: String,
    pub contracts: Vec<(String, String)>,
}
impl Product {
    pub fn new(exchange: &str, code: &str, mut v: Vec<(String, String, String)>) -> Product {
        v.sort();
        v.dedup();
        let name = match v.as_slice() {
            [a, b, ..] => { let n = a.2.chars().zip(b.2.chars()).take_while(|(x, y)| x == y).count(); a.2.chars().take(n).collect::<String>() }
            [a] => a.2.clone(),
            _ => String::new(),
        };
        let name = name.trim_end_matches(|c: char| !c.is_alphanumeric() && c != ')').to_string();
        Product { exchange: exchange.into(), code: code.into(), name: if name.len() < 3 { v.first().map_or(String::new(), |c| c.2.clone()) } else { name }, contracts: v.into_iter().map(|c| (c.0, c.1)).collect() }
    }
}

pub fn to_text(all: &[Product]) -> String {
    all.iter().map(|p| format!("{}|{}|{}|{}\n", p.exchange, p.code, p.name.replace('|', "/"), p.contracts.iter().map(|c| format!("{}:{}", c.0, c.1)).collect::<Vec<_>>().join(","))).collect()
}
pub fn from_text(t: &str) -> Vec<Product> {
    t.lines().filter_map(|l| {
        let p: Vec<&str> = l.split('|').collect();
        let [ex, code, name, c] = p[..] else { return None };
        Some(Product { exchange: ex.into(), code: code.into(), name: name.into(), contracts: c.split(',').filter_map(|c| c.split_once(':')).map(|c| (c.0.into(), c.1.into())).collect() })
    }).collect()
}

fn exchange(s: &str) -> &str {
    match s {
        "XCME" | "CME_MINI" | "GLOBEX" | "CMEMINI" | "GBLX" => "CME",
        "XCBT" | "CBOT_MINI" | "ECBOT" | "CBT" => "CBOT",
        "XNYM" | "NYMEX_MINI" | "NYM" => "NYMEX",
        "XCEC" | "COMEX_MINI" | "CMX" | "CEC" => "COMEX",
        "XEUR" | "EUX" => "EUREX",
        "IFUS" | "NYBOT" => "ICE",
        s => s,
    }
}
fn code(s: &str) -> Option<(usize, u32, bool)> {
    let m = M.iter().position(|c| Some(c) == s.as_bytes().first())?;
    let y = &s[1..];
    (matches!(y.len(), 1 | 2 | 4) && y.bytes().all(|c| c.is_ascii_digit())).then(|| (m, y.parse::<u32>().unwrap() % 100, y.len() > 1))
}

pub fn root(ticker: &str) -> Option<(String, String)> {
    let k = (1..ticker.len()).rev().find(|k| ticker.is_char_boundary(*k) && code(&ticker[*k..]).is_some())?;
    Some((ticker[..k].trim_end_matches(|c: char| !c.is_ascii_alphanumeric()).to_string(), ticker[k..].to_string()))
}
fn split<'a>(rest: &[&'a str], all: &[Product]) -> Option<(&'a str, usize, u32, bool)> {
    let first = *rest.first()?;
    let num = |s: &str| s.parse::<u32>().ok().filter(|_| s.bytes().all(|c| c.is_ascii_digit()));
    match (first, rest.get(1).copied(), rest.get(2).copied()) {
        (a, Some(m), Some(y)) if m.len() <= 2 && num(m).is_some_and(|m| (1..=12).contains(&m)) && num(y).is_some() => Some((a, num(m)? as usize - 1, num(y)? % 100, true)),
        (a, Some(d), _) if matches!(d.len(), 6 | 8) && num(&d[..6]).is_some() => Some((a, num(&d[4..6])?.checked_sub(1)? as usize, num(&d[2..4])?, true)),
        (a, Some(d), _) if code(d).is_some() => code(d).map(|(m, y, two)| (a, m, y, two)),
        (a, None, _) => (1..a.len()).rev().filter(|k| a.is_char_boundary(*k)).find_map(|k| code(&a[k..]).filter(|_| all.iter().any(|p| p.code == a[..k])).map(|(m, y, two)| (&a[..k], m, y, two))),
        _ => None,
    }
}

pub fn find(text: &str, all: &[Product]) -> Option<String> {
    let t = text.trim().to_uppercase();
    let name = |p: &Product, c: &str| format!("{c}-{}", p.exchange);
    for p in all { for (_, c) in &p.contracts { if t.strip_prefix(c.as_str()).and_then(|r| r.strip_prefix(['-', '.', ':', '/', ' ', '@'])) == Some(p.exchange.as_str()) || t.strip_prefix(p.exchange.as_str()).and_then(|r| r.strip_prefix(['-', '.', ':', '/', ' '])) == Some(c.as_str()) { return Some(name(p, c)); } } }
    let words: Vec<&str> = t.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|w| !w.is_empty()).collect();
    let ex: Vec<&str> = words.iter().map(|w| exchange(w)).filter(|w| all.iter().any(|p| p.exchange == *w)).collect();
    let rest: Vec<&str> = words.iter().copied().filter(|w| !ex.contains(&exchange(w))).collect();
    let fits = |p: &&Product| ex.is_empty() || ex.contains(&p.exchange.as_str());
    let first = *rest.first()?;
    if let Some(p) = all.iter().filter(fits).find(|p| p.contracts.iter().any(|c| c.1 == first)) { return Some(name(p, first)); }
    let num = |s: &str| s.parse::<u32>().ok().filter(|_| s.bytes().all(|c| c.is_ascii_digit()));
    if let Some((root, month, year, two)) = split(&rest, all) {
        return all.iter().filter(fits).filter(|p| p.code == root).find_map(|p| {
            let c = p.contracts.iter().find(|(exp, c)| {
                let own = c.strip_prefix(root).and_then(code);
                own.is_some_and(|o| o.0 == month && if two && o.2 { o.1 == year } else if two { let y = exp.get(2..4).and_then(num).unwrap_or(0); y == year || y + 1 == year && month == 0 } else { o.1 % 10 == year % 10 })
            })?;
            Some(name(p, &c.1))
        });
    }
    let root = first.strip_suffix('1').unwrap_or(first);
    all.iter().filter(fits).find(|p| p.code == first || p.code == root).and_then(|p| p.contracts.first().map(|c| name(p, &c.1)))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Naming {
    pub between: String,
    pub digits: usize,
}
pub fn naming(all: &[Product]) -> Naming {
    let one = all.iter().flat_map(|p| p.contracts.iter().map(move |c| (p, &c.1))).find_map(|(p, c)| {
        let r = c.strip_prefix(p.code.as_str())?;
        let at = r.find(|x: char| x.is_ascii_alphanumeric())?;
        code(&r[at..]).map(|_| Naming { between: r[..at].into(), digits: r.len() - at - 1 })
    });
    one.unwrap_or(Naming { between: String::new(), digits: 1 })
}
pub fn build(text: &str, known: &[(String, String)], n: &Naming) -> Option<String> {
    build_in(text, known, n, 1970 + std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 31_556_952) as u32)
}
fn build_in(text: &str, known: &[(String, String)], n: &Naming, now: u32) -> Option<String> {
    let t = text.trim().to_uppercase();
    let words: Vec<&str> = t.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|w| !w.is_empty()).collect();
    let all: Vec<Product> = known.iter().map(|k| Product { exchange: k.1.clone(), code: k.0.clone(), ..Default::default() }).collect();
    let ex = words.iter().map(|w| exchange(w)).find(|w| all.iter().any(|p| p.exchange == *w));
    let rest: Vec<&str> = words.iter().copied().filter(|w| ex != Some(exchange(w))).collect();
    let (root, month, year, two) = split(&rest, &all)?;
    let year = if two { year } else { (now - 1..now + 9).find(|y| y % 10 == year % 10)? % 100 };
    let p = all.iter().find(|p| p.code == root && ex.is_none_or(|e| e == p.exchange))?;
    let y = match n.digits { 1 => (year % 10).to_string(), 4 => (2000 + year).to_string(), _ => format!("{:02}", year % 100) };
    Some(format!("{root}{}{}{y}-{}", n.between, M[month] as char, p.exchange))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Product> {
        let c = |v: &[(&str, &str, &str)]| v.iter().map(|x| (x.0.to_string(), x.1.to_string(), x.2.to_string())).collect::<Vec<_>>();
        vec![
            Product::new("CME", "ES", c(&[("20270618", "ESM7", "E-Mini S&P 500 Jun27"), ("20270319", "ESH7", "E-Mini S&P 500 Mar27")])),
            Product::new("CME", "6E", c(&[("202703", "6EH7", "Euro FX Mar27")])),
            Product::new("NYMEX", "CL", c(&[("20270120", "CLG7", "Crude Oil Feb27"), ("20261221", "CLF7", "Crude Oil Jan27")])),
            Product::new("EUREX", "FDAX", c(&[("20270319", "FDAX.H7", "DAX Mar27")])),
        ]
    }
    #[test]
    fn a_product_is_named_by_what_its_contracts_share() {
        let v = all();
        assert_eq!((v[0].name.as_str(), v[0].contracts[0].1.as_str(), v[1].name.as_str()), ("E-Mini S&P 500", "ESH7", "Euro FX Mar27"));
        assert_eq!(from_text(&to_text(&v)), v);
        assert_eq!((root("ESH7"), root("6E.H27"), root("ES")), (Some(("ES".into(), "H7".into())), Some(("6E".into(), "H27".into())), None));
    }
    #[test]
    fn a_contract_is_found_however_it_is_written() {
        let v = all();
        for t in ["ESH7-CME", "esh7.cme", "ESH7:CME", "CME:ESH7", "CME.ESH7", "/ESH7:XCME", "/ESH27:XCME", "CME_MINI:ESH2027", "ESH7", "ESH27", "ES 03-27", "ES 03-27 Globex", "ES-202703", "ES H7", "@ESH7"] { assert_eq!(find(t, &v).as_deref(), Some("ESH7-CME"), "{t}"); }
        for (t, w) in [("6e.h7", "6EH7-CME"), ("ES 06-27", "ESM7-CME"), ("CLF27", "CLF7-NYMEX"), ("CL 01-27", "CLF7-NYMEX"), ("FDAX.H7-EUREX", "FDAX.H7-EUREX"), ("EUREX:FDAX.H7", "FDAX.H7-EUREX"), ("ES1!", "ESH7-CME"), ("CL", "CLF7-NYMEX")] { assert_eq!(find(t, &v).as_deref(), Some(w), "{t}"); }
        let known = [("ES", "CME"), ("GC", "COMEX")].map(|k| (k.0.to_string(), k.1.to_string()));
        let n = naming(&v);
        assert_eq!((n.clone(), naming(&v[3..])), (Naming { between: String::new(), digits: 1 }, Naming { between: ".".into(), digits: 1 }));
        for (t, w) in [("GCG27.COMEX", "GCG7-COMEX"), ("COMEX:GCG7", "GCG7-COMEX"), ("GC 02-27", "GCG7-COMEX"), ("/ESM27:XCME", "ESM7-CME")] { assert_eq!(build_in(t, &known, &n, 2026).as_deref(), Some(w), "{t}"); }
        assert_eq!(build_in("GCG7", &known, &Naming { between: ".".into(), digits: 2 }, 2026).as_deref(), Some("GC.G27-COMEX"));
        assert_eq!((build_in("BTCUSDT-BINANCE", &known, &n, 2026), build_in("GCG7-CME", &known, &n, 2026)), (None, None));
        for t in ["", "ESU7", "ES 09-27", "NQH7", "BTCUSDT-BINANCE", "ESH7-NYMEX"] { assert_eq!(find(t, &v), None, "{t}"); }
    }
}
