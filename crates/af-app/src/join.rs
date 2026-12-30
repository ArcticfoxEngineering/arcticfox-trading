use crate::futures::Leg;
use af_core::{Bar, Nanos, Ticks};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub sym: String,
    pub from: Nanos,
    pub to: Nanos,
    pub shift: Ticks,
}
pub fn parts(legs: &[Leg], front: Option<&str>, volume: bool, adjust: bool, open: &dyn Fn(i64) -> Nanos, day: &dyn Fn(Nanos) -> i64, look: &mut dyn FnMut(&str, Nanos, Nanos) -> Vec<Bar>) -> Vec<Part> {
    let mut cuts: Vec<(Nanos, Ticks)> = vec![];
    for w in legs.windows(2) {
        let (mut d, mut old) = (w[1].from, w[0].sym.as_str());
        if volume {
            let mut sum = |s: &str| { let mut m = BTreeMap::<i64, u64>::new(); for b in look(s, open(d - 25), open(d + 15)) { *m.entry(day(b.ts)).or_default() += b.vol; } m };
            let (a, b) = (sum(&w[0].sym), sum(&w[1].sym));
            match front.filter(|_| a.is_empty() && !b.is_empty()) {
                Some(f) => { let a = sum(f); if let Some((k, _)) = b.iter().find(|(k, v)| a.get(k).is_some_and(|q| *v >= q)) { (d, old) = (*k, f); } }
                None => if let Some((k, _)) = b.iter().find(|(k, v)| a.get(k).is_some_and(|q| *v > q)) { d = *k; },
            }
        }
        let t = open(d);
        let gap = if !adjust { 0 } else {
            let mut last = |s: &str| look(s, open(d - 6), t).last().map(|b| b.c);
            let mut both = last(old).zip(last(&w[1].sym));
            if both.is_none() { let mut first = |s: &str| look(s, t, open(d + 6)).first().map(|b| b.c); both = first(old).zip(first(&w[1].sym)); }
            let step = |v: Vec<Bar>| v.windows(2).filter(|w| day(w[1].ts) > day(w[0].ts)).map(|w| w[1].o - w[0].c).max_by_key(|x| x.abs()).unwrap_or(0);
            both.map_or_else(|| front.map_or(0, |f| step(look(f, open(d - 1), open(d + 8)))), |(a, b)| b - a)
        };
        cuts.push((t, gap));
    }
    let mut v: Vec<Part> = vec![];
    let mut shift = 0;
    for (k, l) in legs.iter().enumerate().rev() {
        if k + 1 < legs.len() { shift += cuts[k].1; }
        v.push(Part { sym: l.sym.clone(), from: if k > 0 { cuts[k - 1].0 } else { open(l.from) }, to: cuts.get(k).map_or(i64::MAX, |c| c.0), shift });
    }
    v.reverse();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    const D: Nanos = 86_400_000_000_000;

    #[test]
    fn contracts_are_joined_by_date_or_by_volume() {
        let legs = [("A", 0, 100), ("B", 100, 200), ("C", 200, i64::MAX)].map(|(s, from, to)| Leg { sym: s.into(), from, to });
        let mut look = |s: &str, a: Nanos, b: Nanos| -> Vec<Bar> {
            (a.max(0) / D..b.min(400 * D) / D).map(|d| {
                let (px, vol) = match s { "A" => (1000 + d, if d < 97 { 50 } else { 10 }), "B" => (1010 + d, if d < 97 { 10 } else if d < 204 { 50 } else { 10 }), _ => (1015 + d, if d < 204 { 20 } else { 60 }) };
                Bar { vol, ..Bar::tick(d * D, px, 1, false) }
            }).collect()
        };
        let (open, day) = (|d: i64| d * D, |t: Nanos| t.div_euclid(D));
        let mut run = |volume, adjust| parts(&legs, None, volume, adjust, &open, &day, &mut look).into_iter().map(|p| (p.sym, p.from / D, if p.to == i64::MAX { -1 } else { p.to / D }, p.shift)).collect::<Vec<_>>();
        let w = |v: [(&str, i64, i64, i64); 3]| v.map(|x| (x.0.to_string(), x.1, x.2, x.3)).to_vec();
        assert_eq!(run(false, false), w([("A", 0, 100, 0), ("B", 100, 200, 0), ("C", 200, -1, 0)]));
        assert_eq!(run(true, false), w([("A", 0, 97, 0), ("B", 97, 204, 0), ("C", 204, -1, 0)]));
        assert_eq!(run(false, true), w([("A", 0, 100, 15), ("B", 100, 200, 5), ("C", 200, -1, 0)]));
        let mut look = |s: &str, a: Nanos, b: Nanos| -> Vec<Bar> { if s == "F" { (a / D..b / D).map(|d| Bar::tick(d * D, 1000 + d + if d >= 103 { 40 } else { 0 }, 1, false)).collect() } else { vec![] } };
        let v = parts(&legs, Some("F"), false, true, &open, &day, &mut look);
        assert_eq!(v.iter().map(|p| p.shift).collect::<Vec<_>>(), [42, 1, 0]);
        let mut look = |s: &str, a: Nanos, b: Nanos| -> Vec<Bar> { if s == "F" || s == "C" { (a / D..b / D).map(|d| { let c = s == "C" || d >= 205; Bar { vol: if c == (d >= 198) { 50 } else { 20 }, ..Bar::tick(d * D, 1000 + if c { 5 } else { 0 }, 1, false) } }).collect() } else { vec![] } };
        let v = parts(&legs, Some("F"), true, true, &open, &day, &mut look);
        assert_eq!((v[2].from / D, v[1].shift), (198, 5));
    }
}
