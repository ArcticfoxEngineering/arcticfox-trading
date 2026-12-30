use af_core::*;
use std::collections::{BTreeMap, HashMap};

pub fn parts(sym: &str) -> Option<Vec<String>> {
    if let Some(c) = sym.strip_suffix("-MULTI").filter(|c| !c.is_empty()) {
        return Some(vec![format!("{c}USDT-BINANCE"), format!("{c}USDT-BINANCEF"), format!("{c}USDT-BYBIT"), format!("{c}-USDT-OKX"), format!("{c}-USD-COINBASE")]);
    }
    if let Some(c) = crate::calc::of(sym) { return Some(c.contracts(crate::data::now().div_euclid(store::DAY))); }
    let v: Vec<String> = sym.split('+').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    (v.len() > 1).then_some(v)
}
pub fn home(sym: &str) -> String {
    if crate::calc::is(sym) { return sym.into(); }
    parts(sym).map_or_else(|| sym.into(), |mut v| v.swap_remove(0))
}
fn market(f: &Found) -> (String, String) {
    const QUOTES: [&str; 12] = ["FDUSD", "USDT", "USDC", "USDE", "TUSD", "USD", "EUR", "GBP", "JPY", "TRY", "BTC", "ETH"];
    const MICROS: [(&str, &str); 11] = [("MES", "ES"), ("MNQ", "NQ"), ("M2K", "RTY"), ("MYM", "YM"), ("MGC", "GC"), ("SIL", "SI"), ("MCL", "CL"), ("M6E", "6E"), ("M6B", "6B"), ("M6A", "6A"), ("MBT", "BTC")];
    if !af_free::is_free(&f.symbol) {
        let Some(c) = crate::futures::parse(&f.symbol) else { return (f.symbol.clone(), "shares".into()) };
        return (MICROS.iter().find(|m| m.0 == c.root).map_or(c.root, |m| m.1).into(), format!("month {}/{}", c.month + 1, c.year));
    }
    let x = f.symbol.rsplit_once('-').map_or("", |x| x.0).to_uppercase();
    let d = f.description.split_whitespace().next().unwrap_or("").to_uppercase();
    let (base, quote) = d.split_once('/').or_else(|| x.split_once(['-', '/', '_'])).filter(|p| !p.0.is_empty() && !p.1.is_empty())
        .or_else(|| QUOTES.iter().find_map(|q| Some((x.strip_suffix(q).filter(|b| !b.is_empty())?, *q)))).unwrap_or((&x, "USD"));
    let quote = quote.split(['-', '/', '_', ':']).next().unwrap_or("");
    let quote = if matches!(quote, "FDUSD" | "USDT" | "USDC" | "USDE" | "TUSD" | "PERPETUAL" | "PERP") { "USD" } else { quote };
    (if base == "XBT" { "BTC" } else { base }.into(), quote.into())
}
pub fn fits(have: &[Found], new: &Found) -> Result<(), String> {
    let s = &new.symbol;
    if parts(s).is_some() { return Err(format!("{s} is a joined symbol already: pick its parts one by one")); }
    if have.iter().any(|h| h.symbol == *s) { return Err(format!("{s} is picked already")); }
    if new.tick_size <= 0.0 { return Err(format!("The tick size of {s} is not known yet: connect to the data feed and search for it again")); }
    let Some(first) = have.first() else { return Ok(()) };
    let (a, b) = (market(first), market(new));
    if a != b { return Err(format!("{s} cannot be joined with {}: one is {} in {}, the other {} in {}", first.symbol, b.0, b.1, a.0, a.1)); }
    let r = first.tick_size.max(new.tick_size) / first.tick_size.min(new.tick_size);
    if (r - r.round()).abs() > 1e-6 * r { return Err(format!("{s} cannot be joined with {}: ticks of {} and {} do not fit into each other", first.symbol, af_ui::ui::num_text(new.tick_size), af_ui::ui::num_text(first.tick_size))); }
    Ok(())
}

struct Part {
    sym: String,
    px: f64,
    qty: f64,
    lv: [HashMap<Ticks, (Ticks, u64)>; 2],
    left: [f64; 2],
    mid: Option<f64>,
}
pub struct Multi {
    pub sym: String,
    tick: f64,
    unit: f64,
    want: Vec<String>,
    parts: Vec<Part>,
    sum: [BTreeMap<Ticks, u64>; 2],
    calc: Option<crate::calc::Live>,
}
impl Multi {
    pub fn new(sym: &str, tick: f64, unit: f64) -> Option<Multi> {
        Some(Multi { sym: sym.into(), tick: tick.max(1e-12), unit: unit.max(1e-12), want: parts(sym)?, parts: vec![], sum: Default::default(), calc: crate::calc::Live::new(sym) })
    }
    pub fn missing(&self) -> Vec<String> {
        self.want.iter().filter(|w| !self.parts.iter().any(|p| p.sym == **w)).cloned().collect()
    }
    pub fn add(&mut self, sym: &str, tick: f64, unit: f64) {
        self.parts.push(Part { sym: sym.into(), px: tick / self.tick, qty: unit / self.unit, lv: Default::default(), left: [0.0; 2], mid: None });
    }
    pub fn legs(&self) -> &[String] {
        if self.calc.is_some() { &self.want } else { &[] }
    }
    pub fn seed(&mut self, i: usize, px: f64) {
        if let Some(c) = &mut self.calc { c.seed(i, px); }
    }
    pub fn clear(&mut self) {
        for p in &mut self.parts { (p.lv, p.left, p.mid) = Default::default(); }
        self.sum = Default::default();
        if let Some(c) = &mut self.calc { c.clear(); }
    }
    pub fn take(&mut self, e: &MdEvent) -> Option<MdEvent> {
        let sym = match e { MdEvent::Trade(t) => &t.sym, MdEvent::Depth(d) => &d.sym, MdEvent::Bbo(b) => &b.sym, MdEvent::Hidden(h) => &h.sym, _ => return None };
        let k = self.parts.iter().position(|p| p.sym == *sym)?;
        if let Some(c) = &mut self.calc { return c.take(self.want.iter().position(|w| w == sym)?, self.parts[k].px * self.tick, self.tick, &self.sym, e); }
        let main = self.parts.iter().find(|p| p.sym == self.want[0]).and_then(|p| p.mid);
        let p = &mut self.parts[k];
        let px = |x: Ticks| (x as f64 * p.px).round() as Ticks;
        match e {
            MdEvent::Trade(t) => {
                let left = &mut p.left[(t.aggressor == Side::Buy) as usize];
                let q = t.qty as f64 * p.qty + *left;
                let n = (q + 1e-6).floor();
                *left = (q - n).max(0.0);
                let px = (t.px as f64 * p.px + main.zip(p.mid).map_or(0.0, |(a, b)| a - b)).round() as Ticks;
                (n >= 1.0).then(|| MdEvent::Trade(Trade { sym: self.sym.clone(), px, qty: n.min(u32::MAX as f64) as u32, ..t.clone() }))
            }
            MdEvent::Depth(d) => {
                let (at, side) = (px(d.px), (d.side == Side::Sell) as usize);
                let q = if d.qty == 0 { 0 } else { ((d.qty as f64 * p.qty).round() as u64).max(1) };
                let old = if q == 0 { p.lv[side].remove(&d.px) } else { p.lv[side].insert(d.px, (at, q)) }.map_or(0, |o| o.1);
                let s = self.sum[side].entry(at).or_default();
                *s = (*s + q).saturating_sub(old);
                let all = *s;
                if all == 0 { self.sum[side].remove(&at); }
                Some(MdEvent::Depth(DepthUpdate { sym: self.sym.clone(), px: at, qty: all.min(u32::MAX as u64) as u32, ..d.clone() }))
            }
            MdEvent::Bbo(b) => {
                p.mid = Some((b.bid + b.ask) as f64 / 2.0 * p.px);
                if *sym != self.want[0] { return None; }
                let q = |x: u32| (x as f64 * p.qty).round().min(u32::MAX as f64) as u32;
                Some(MdEvent::Bbo(Bbo { sym: self.sym.clone(), bid: px(b.bid), ask: px(b.ask), bid_qty: q(b.bid_qty), ask_qty: q(b.ask_qty), ..b.clone() }))
            }
            MdEvent::Hidden(h) => Some(MdEvent::Hidden(Hidden { sym: self.sym.clone(), px: px(h.px), qty: ((h.qty as f64 * p.qty).round() as u32).max(1), ..h.clone() })),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn depth(sym: &str, side: Side, px: Ticks, qty: u32) -> MdEvent {
        MdEvent::Depth(DepthUpdate { sym: sym.into(), ts: 1, side, px, qty })
    }

    #[test]
    fn names_of_combined_symbols() {
        assert_eq!(parts("A-BINANCE + B-BYBIT"), Some(vec!["A-BINANCE".into(), "B-BYBIT".into()]));
        assert_eq!((parts("ESH7-CME"), home("ESH7-CME"), home("ESH7-CME+MESH7-CME")), (None, "ESH7-CME".into(), "ESH7-CME".into()));
        assert_eq!((home("BTC-MULTI"), parts("SOL-MULTI").unwrap().len()), ("BTCUSDT-BINANCE".into(), 5));
    }

    #[test]
    fn only_the_same_market_is_joined() {
        let f = |symbol: &str, description: &str, tick_size: f64| Found { symbol: symbol.into(), exchange: String::new(), description: description.into(), tick_size, point_value: 1.0, unit: 1.0 };
        let first = [f("BTCUSDT-BINANCE", "BTC/USDT", 0.01)];
        let why = |n: Found| fits(&first, &n).err().unwrap_or_default();
        for (s, d, t) in [("BTCUSDT-BYBIT", "", 0.1), ("BTC-USDT-SWAP-OKX", "", 0.1), ("BTC-USD-COINBASE", "BTC/USD", 0.01), ("BTC-PERPETUAL-DERIBIT", "BTC/USD perpetual", 0.5)] { assert_eq!(why(f(s, d, t)), "", "{s}"); }
        assert!(why(f("ETHUSDT-BYBIT", "ETH/USDT perpetual", 0.01)).contains("one is ETH in USD, the other BTC in USD"));
        assert!(why(f("BTCEUR-BINANCE", "", 0.01)).contains("BTC in EUR"));
        assert!(why(f("BTCUSDT-BITGET", "", 0.025)).contains("ticks of 0.025 and 0.01"));
        assert!(why(f("BTCUSDT-BYBIT", "", 0.0)).contains("tick size"));
        assert!(why(first[0].clone()).contains("picked already") && why(f("BTC-MULTI", "", 0.01)).contains("joined symbol"));
        let es = [f("ESH7-CME", "", 0.25)];
        assert_eq!(fits(&es, &f("MESH7-CME", "", 0.25)), Ok(()));
        assert!(fits(&es, &f("MESM7-CME", "", 0.25)).is_err() && fits(&es, &f("NQH7-CME", "", 0.25)).is_err() && fits(&es, &first[0]).is_err());
        assert_eq!(fits(&[], &es[0]), Ok(()));
    }

    #[test]
    fn sizes_of_two_markets_add_up() {
        let mut m = Multi::new("A+B", 0.1, 0.01).unwrap();
        m.add("A", 0.1, 0.01);
        assert_eq!(m.missing(), ["B"]);
        m.add("B", 1.0, 0.0001);
        let mut q = |sym: &str, px: Ticks, qty: u32| match m.take(&depth(sym, Side::Buy, px, qty)) { Some(MdEvent::Depth(d)) => (d.px, d.qty), x => panic!("{x:?}") };
        assert_eq!([q("A", 1000, 7), q("B", 100, 500), q("A", 1000, 2), q("B", 99, 20), q("B", 100, 0), q("A", 1000, 0)], [(1000, 7), (1000, 12), (1000, 7), (990, 1), (1000, 2), (1000, 0)]);
        assert!(m.take(&depth("C", Side::Buy, 1, 1)).is_none());
    }

    #[test]
    fn small_trades_wait_until_they_make_a_unit() {
        let mut m = Multi::new("A+B", 0.25, 1.0).unwrap();
        m.add("A", 0.25, 1.0);
        m.add("B", 0.25, 0.1);
        let mut t = |sym: &str, qty: u32| match m.take(&MdEvent::Trade(Trade { sym: sym.into(), ts: 1, px: 400, qty, aggressor: Side::Buy })) { Some(MdEvent::Trade(t)) => t.qty, _ => 0 };
        assert_eq!([t("B", 6), t("B", 6), t("A", 3), t("B", 8), t("B", 30)], [0, 1, 3, 1, 3]);
    }

    #[test]
    fn trades_follow_the_price_of_the_first_market() {
        let mut m = Multi::new("A+B", 0.5, 1.0).unwrap();
        m.add("A", 0.5, 1.0);
        m.add("B", 1.0, 1.0);
        let bbo = |sym: &str, bid: Ticks, ask: Ticks| MdEvent::Bbo(Bbo { sym: sym.into(), ts: 1, bid, ask, bid_qty: 5, ask_qty: 5 });
        assert!(matches!(m.take(&bbo("A", 200, 202)), Some(MdEvent::Bbo(b)) if (b.bid, b.ask) == (200, 202)));
        assert!(m.take(&bbo("B", 103, 105)).is_none());
        assert!(matches!(m.take(&MdEvent::Trade(Trade { sym: "B".into(), ts: 1, px: 105, qty: 2, aggressor: Side::Buy })), Some(MdEvent::Trade(t)) if t.px == 203));
    }
}
