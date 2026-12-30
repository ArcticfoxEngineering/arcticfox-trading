use af_core::*;

pub const EX: &str = "CALC";
const MONEY: [(&str, &str, f64, f64); 12] = [
    ("EUR", "6E", 0.00005, 1.0), ("JPY", "6J", 0.0000005, 1.0), ("GBP", "6B", 0.0001, 1.0), ("CAD", "6C", 0.00005, 1.0), ("CHF", "6S", 0.00005, 1.0), ("AUD", "6A", 0.00005, 1.0),
    ("NZD", "6N", 0.00005, 1.0), ("SEK", "SEK", 0.000025, 1.0), ("NOK", "NOK", 0.000025, 1.0), ("MXN", "6M", 0.00001, 1.0), ("ZAR", "6Z", 0.000025, 1.0), ("CNH", "CNH", 0.0001, -1.0),
];
const MAJOR: [(&str, f64); 8] = [("USD", 1.0), ("EUR", 1.39376), ("JPY", 0.0110048), ("GBP", 1.45444), ("CAD", 0.820452), ("CHF", 0.933519), ("AUD", 0.706116), ("NZD", 0.583762)];

struct Leg {
    root: &'static str,
    tick: f64,
    e: f64,
    w: f64,
}
pub struct Calc {
    legs: Vec<Leg>,
    scale: f64,
    sum: Option<f64>,
}
pub fn is(sym: &str) -> bool {
    of(sym).is_some()
}
pub fn of(sym: &str) -> Option<Calc> {
    let name = sym.strip_suffix(EX)?.strip_suffix('-')?;
    let mut c = Calc { legs: vec![], scale: 1.0, sum: None };
    if name == "USDX" {
        c.scale = 50.14348112;
        for (m, e) in [("EUR", -0.576), ("JPY", -0.136), ("GBP", -0.119), ("CAD", -0.091), ("SEK", -0.042), ("CHF", -0.036)] { c.put(m, e)?; }
    } else if let Some(m) = name.strip_suffix("-X") {
        MAJOR.iter().find(|x| x.0 == m)?;
        c.sum = Some(if m == "USD" { 0.0 } else { 1.0 });
        for (n, was) in MAJOR { if c.put(n, if n == m { 1.0 } else { -1.0 }).is_some() && n != "USD" { c.legs.last_mut()?.w = 1.0 / was; } }
    } else {
        let (a, b) = name.split_at_checked(3).filter(|p| p.0 != p.1)?;
        c.put(a, 1.0)?;
        c.put(b, -1.0)?;
    }
    Some(c)
}
pub fn tick(sym: &str) -> Option<f64> {
    let root = sym.strip_prefix('@').and_then(|s| s.split_once('-')).map(|s| s.0).or_else(|| crate::futures::parse(sym).map(|c| c.root))?;
    MONEY.iter().find(|m| m.1 == root).map(|m| m.2)
}
impl Calc {
    fn put(&mut self, money: &str, e: f64) -> Option<()> {
        if money == "USD" { return Some(()); }
        let m = MONEY.iter().find(|m| m.0 == money)?;
        self.legs.push(Leg { root: m.1, tick: m.2, e: e * m.3, w: 1.0 });
        Some(())
    }
    pub fn contracts(&self, today: i64) -> Vec<String> {
        self.legs.iter().map(|l| crate::futures::active(l.root, "CME", today)).collect()
    }
    pub fn ticks(&self) -> impl Iterator<Item = f64> + '_ {
        self.legs.iter().map(|l| l.tick)
    }
    fn value(&self, p: impl Iterator<Item = f64>) -> f64 {
        if let Some(usd) = self.sum {
            let (others, own) = self.legs.iter().zip(p).fold((usd, 1.0), |s, (l, p)| if l.e > 0.0 { (s.0, p * l.w) } else { (s.0 + p * l.w, s.1) });
            return 2000.0 - 1000.0 / 7.0 * others / own;
        }
        self.legs.iter().zip(p).fold(self.scale, |v, (l, p)| v * p.powf(l.e))
    }
    pub fn bars(&self, recs: &[Vec<Bar>], tick: f64, len: Nanos) -> Vec<Bar> {
        let n = self.legs.len();
        let (mut at, mut last, mut out) = (vec![0; n], vec![None::<f64>; n], vec![]);
        let px = |v: f64| (v / tick).round() as Ticks;
        while let Some(k) = (0..n).filter_map(|i| recs[i].get(at[i])).map(|r| r.ts.div_euclid(len)).min() {
            let part: Vec<&[Bar]> = (0..n).map(|i| {
                let a = at[i];
                at[i] += recs[i][a..].iter().take_while(|r| r.ts.div_euclid(len) == k).count();
                &recs[i][a..at[i]]
            }).collect();
            if part.iter().flat_map(|p| p.iter()).all(|r| r.trades <= 1) {
                let mut v: Vec<(usize, &Bar)> = part.iter().enumerate().flat_map(|(i, p)| p.iter().map(move |r| (i, r))).collect();
                v.sort_by_key(|x| x.1.ts);
                for (i, r) in v {
                    last[i] = Some(r.c as f64 * self.legs[i].tick);
                    if last.iter().all(Option::is_some) { out.push(Bar::tick(r.ts, px(self.value(last.iter().flatten().copied())), r.vol as u32, (r.bid_vol > 0) == (self.legs[i].e > 0.0))); }
                }
                continue;
            }
            let mut b: Vec<Option<[f64; 4]>> = vec![];
            let (mut vol, mut sold, mut trades) = (0, 0, 0u32);
            for (i, p) in part.iter().enumerate() {
                let t = self.legs[i].tick;
                b.push(match (p.first(), p.last()) {
                    (Some(a), Some(z)) => Some([a.o as f64 * t, p.iter().map(|r| r.h).max().unwrap_or(0) as f64 * t, p.iter().map(|r| r.l).min().unwrap_or(0) as f64 * t, z.c as f64 * t]),
                    _ => last[i].map(|x| [x; 4]),
                });
                for r in *p {
                    vol += r.vol;
                    sold += if self.legs[i].e > 0.0 { r.bid_vol } else { r.ask_vol };
                    trades = trades.saturating_add(r.trades);
                }
                last[i] = b[i].map(|x| x[3]);
            }
            let Some(b) = b.into_iter().collect::<Option<Vec<[f64; 4]>>>() else { continue };
            let (o, c) = (self.value(b.iter().map(|x| x[0])), self.value(b.iter().map(|x| x[3])));
            let (mut h, mut l) = (o.max(c), o.min(c));
            for i in 0..n { for k in [1, 2] {
                let v = self.value(b.iter().enumerate().map(|(j, x)| if i == j { x[k] } else { (x[0] + x[3]) / 2.0 }));
                (h, l) = (h.max(v), l.min(v));
            } }
            out.push(Bar { ts: k * len, o: px(o), h: px(h), l: px(l), c: px(c), vol, bid_vol: sold.min(vol), ask_vol: vol - sold.min(vol), trades: trades.max(2), near: [0; 2] });
        }
        out
    }
}

pub struct Live {
    c: Calc,
    now: Vec<(Option<f64>, Option<(f64, f64)>)>,
    traded: Vec<bool>,
}
impl Live {
    pub fn new(sym: &str) -> Option<Live> {
        of(sym).map(|c| Live { now: vec![(None, None); c.legs.len()], traded: vec![false; c.legs.len()], c })
    }
    pub fn clear(&mut self) {
        self.now.fill((None, None));
        self.traded.fill(false);
    }
    pub fn seed(&mut self, i: usize, px: f64) {
        self.now[i].0.get_or_insert(px);
    }
    pub fn take(&mut self, i: usize, own: f64, tick: f64, sym: &str, e: &MdEvent) -> Option<MdEvent> {
        let px = |v: f64| (v / tick).round() as Ticks;
        let up = self.c.legs[i].e > 0.0;
        match e {
            MdEvent::Trade(t) => {
                self.now[i].0 = Some(t.px as f64 * own);
                self.traded[i] = true;
                let p: Vec<f64> = self.now.iter().map(|n| n.0).collect::<Option<_>>()?;
                Some(MdEvent::Trade(Trade { sym: sym.into(), px: px(self.c.value(p.into_iter())), aggressor: if up { t.aggressor } else { t.aggressor.opposite() }, ..t.clone() }))
            }
            MdEvent::Bbo(b) if b.bid > 0 && b.ask > 0 => {
                let (bid, ask) = (b.bid as f64 * own, b.ask as f64 * own);
                self.now[i].1 = Some((bid, ask));
                if !self.traded[i] && ask - bid <= bid * 0.002 { self.now[i].0 = Some((bid + ask) / 2.0); }
                let p: Vec<(f64, f64)> = self.now.iter().map(|n| n.1).collect::<Option<_>>()?;
                let side = |sell: bool| px(self.c.value(self.c.legs.iter().zip(&p).map(|(l, p)| if (l.e > 0.0) == sell { p.1 } else { p.0 })));
                Some(MdEvent::Bbo(Bbo { sym: sym.into(), bid: side(false), ask: side(true), ..b.clone() }))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_and_indexes_follow_their_formulas() {
        let v = |s: &str, p: &[f64]| of(s).unwrap().value(p.iter().copied());
        assert!((v("USDJPY-CALC", &[0.0064]) - 156.25).abs() < 1e-9);
        assert!((v("EURJPY-CALC", &[1.05, 0.0064]) - 164.0625).abs() < 1e-9);
        assert!((v("USDCNH-CALC", &[7.3]) - 7.3).abs() < 1e-9);
        assert!((v("USDX-CALC", &[1.1, 1.0 / 110.0, 1.3, 1.0 / 1.3, 0.1, 1.0]) - 50.14348112 * 1.1f64.powf(-0.576) * 110f64.powf(0.136) * 1.3f64.powf(-0.119) * 1.3f64.powf(0.091) * 10f64.powf(0.042)).abs() < 1e-6);
        for (m, _) in MAJOR {
            let c = of(&format!("{m}-X-CALC")).unwrap();
            let p: Vec<f64> = c.legs.iter().map(|l| { let m = MONEY.iter().find(|x| x.1 == l.root).unwrap().0; MAJOR.iter().find(|x| x.0 == m).unwrap().1 }).collect();
            assert!((c.value(p.into_iter()) - 1000.0).abs() < 1e-9, "{m}");
        }
        let p = |eur: f64| [1.39376 * eur, 0.0110048, 1.45444, 0.820452, 0.933519, 0.706116, 0.583762];
        assert!((v("USD-X-CALC", &p(0.5)) - (1000.0 + 500.0 / 7.0)).abs() < 1e-9 && v("EUR-X-CALC", &p(0.5)).abs() < 1e-9);
        for s in ["USDJPY", "USDUSD-CALC", "ABCUSD-CALC", "TRY-X-CALC", "ESH7-CME", "-CALC", "éUSD-CALC"] { assert!(!is(s), "{s}"); }
        assert_eq!((tick("@6J-CME"), tick("6EH7-CME"), tick("ESH7-CME")), (Some(0.0000005), Some(0.00005), None));
    }

    #[test]
    fn history_and_live_data_of_the_parts_become_the_whole() {
        let m = 60_000_000_000;
        let bar = |k: i64, o, h, l, c| Bar { ts: k * m, o, h, l, c, vol: 10, bid_vol: 4, ask_vol: 6, trades: 5, near: [0; 2] };
        let c = of("USDJPY-CALC").unwrap();
        let v = c.bars(&[vec![bar(1, 12800, 12850, 12790, 12810)]], 0.005, m);
        let p = |t: f64| (1.0 / (t * 0.0000005) / 0.005).round() as i64;
        assert_eq!((v[0].o, v[0].h, v[0].l, v[0].c, v[0].bid_vol, v[0].ask_vol), (p(12800.0), p(12790.0), p(12850.0), p(12810.0), 6, 4));
        let c = of("EURJPY-CALC").unwrap();
        let v = c.bars(&[vec![bar(1, 21000, 21000, 21000, 21000), bar(3, 21000, 21020, 21000, 21010)], vec![bar(2, 12800, 12800, 12800, 12800)]], 0.005, m);
        let q = |e: f64| (e * 0.00005 / 0.0064 / 0.005).round() as i64;
        assert_eq!(v.iter().map(|b| (b.ts / m, b.o, b.c)).collect::<Vec<_>>(), [(2, q(21000.0), q(21000.0)), (3, q(21000.0), q(21010.0))]);
        assert_eq!((v[1].h, v[1].l), (q(21020.0), q(21000.0)));
        let v = c.bars(&[vec![Bar::tick(5, 21000, 2, false)], vec![Bar::tick(3, 12800, 1, false), Bar::tick(9, 12800, 1, false)]], 0.005, m);
        assert_eq!(v.iter().map(|b| (b.ts, b.vol, b.bid_vol)).collect::<Vec<_>>(), [(5, 2, 0), (9, 1, 1)]);
        let mut l = Live::new("EURJPY-CALC").unwrap();
        let bbo = |bid, ask| MdEvent::Bbo(Bbo { sym: "x".into(), ts: 1, bid, ask, bid_qty: 1, ask_qty: 1 });
        assert!(l.take(0, 0.00005, 0.005, "E", &bbo(21000, 21002)).is_none());
        let Some(MdEvent::Bbo(b)) = l.take(1, 0.0000005, 0.005, "E", &bbo(12800, 12801)) else { panic!() };
        assert!(b.bid == (1.05f64 / (12801.0 * 0.0000005) / 0.005).round() as i64 && b.ask == q(21002.0) && b.bid < b.ask, "{b:?}");
        let mut w = Live::new("EURJPY-CALC").unwrap();
        w.seed(1, 0.0064);
        w.take(1, 0.0000005, 0.005, "E", &bbo(12600, 13400));
        let e = MdEvent::Trade(Trade { sym: "x".into(), ts: 2, px: 21000, qty: 1, aggressor: Side::Buy });
        assert!(matches!(w.take(0, 0.00005, 0.005, "E", &e), Some(MdEvent::Trade(t)) if t.px == q(21000.0)));
        let t = MdEvent::Trade(Trade { sym: "x".into(), ts: 2, px: 12800, qty: 3, aggressor: Side::Buy });
        assert!(matches!(l.take(1, 0.0000005, 0.005, "E", &t), Some(MdEvent::Trade(t)) if t.px == q(21001.0) && t.aggressor == Side::Sell && t.qty == 3));
    }
}
