use af_core::{Bar, Hist, Nanos};

const SEC: Nanos = 1_000_000_000;
const NAMES: [(Hist, &str); 3] = [(Hist::Ticks, "trades"), (Hist::M1, "minutes"), (Hist::D1, "days")];

#[derive(Clone, Debug, Default, PartialEq)]
struct Spans(Vec<(Nanos, Nanos)>);
impl Spans {
    fn add(&mut self, a: Nanos, b: Nanos) {
        if b <= a { return; }
        let (i, j) = (self.0.partition_point(|s| s.1 < a), self.0.partition_point(|s| s.0 <= b));
        let one = if i < j { (a.min(self.0[i].0), b.max(self.0[j - 1].1)) } else { (a, b) };
        self.0.splice(i..j, [one]);
    }
}

pub const EDITED: usize = 99;

#[derive(Default)]
pub struct Cover {
    v: Vec<(Hist, usize, Spans)>,
    pub changed: bool,
}
impl Cover {
    pub fn add(&mut self, kind: Hist, svc: usize, a: Nanos, b: Nanos) {
        let k = self.v.iter().position(|x| (x.0, x.1) == (kind, svc)).unwrap_or_else(|| { self.v.push((kind, svc, Spans::default())); self.v.len() - 1 });
        let old = self.v[k].2.0.len();
        let (inside, s) = (self.v[k].2.0.iter().any(|s| s.0 <= a && s.1 >= b), &mut self.v[k].2);
        s.add(a, b);
        self.changed |= !inside || s.0.len() != old;
    }
    pub fn clear(&mut self) {
        self.v.clear();
        self.changed = true;
    }
    pub fn asked(&self, svc: usize) -> bool {
        self.v.iter().any(|x| x.1 == svc)
    }
    pub fn touches(&self, kind: Hist, svc: usize, a: Nanos, b: Nanos) -> bool {
        self.v.iter().any(|x| (x.0, x.1) == (kind, svc) && x.2.0.iter().any(|s| s.0 < b && s.1 > a))
    }
    pub fn unedit(&mut self, from: Nanos) {
        for x in self.v.iter_mut().filter(|x| x.1 == EDITED) { x.2.0.retain_mut(|s| { s.1 = s.1.min(from); s.0 < s.1 }); }
        self.changed = true;
    }
    pub fn forget(&mut self, kind: Hist) {
        self.v.retain(|x| x.0 != kind);
        self.changed = true;
    }
    pub fn bars(&mut self, kind: Hist, bars: &[Bar], len: Nanos, pause: Nanos, now: Nanos) {
        let Some(mut a) = bars.first().map(|b| b.ts) else { return };
        for w in bars.windows(2) { if w[1].ts - w[0].ts > pause { self.add(kind, 0, a, w[0].ts + len); a = w[1].ts; } }
        let end = bars[bars.len() - 1].ts;
        self.add(kind, 0, a, if end + len > now { end } else { end + len });
    }
    pub fn missing(&self, kind: Hist, svc: usize, from: Nanos, to: Nanos, join: Nanos, least: Nanos) -> Vec<(Nanos, Nanos)> {
        let mut all = Spans::default();
        for x in self.v.iter().filter(|x| x.0 == kind && (x.1 == 0 || x.1 == svc)) { for s in &x.2.0 { all.add(s.0, s.1); } }
        let (mut at, mut out): (Nanos, Vec<(Nanos, Nanos)>) = (from, vec![]);
        for (a, b) in all.0.into_iter().chain([(to, to)]).filter(|s| s.1 >= from) {
            let a = a.min(to);
            if a - at >= least.max(1) { match out.last_mut() { Some(l) if at - l.1 < join => l.1 = a, _ => out.push((at, a)) } }
            at = at.max(b);
            if at >= to { break; }
        }
        out
    }
    pub fn text(&self) -> String {
        self.v.iter().flat_map(|(k, svc, s)| { let n = NAMES.iter().find(|n| n.0 == *k).unwrap().1; s.0.iter().map(move |(a, b)| format!("{n} {svc} {} {}\n", -(-a).div_euclid(SEC), b.div_euclid(SEC))) }).collect()
    }
    pub fn parse(t: &str) -> Cover {
        let mut c = Cover::default();
        for l in t.lines() {
            let w: Vec<&str> = l.split_whitespace().collect();
            let [n, svc, a, b] = w[..] else { continue };
            if let (Some(k), Ok(svc), Ok(a), Ok(b)) = (NAMES.iter().find(|x| x.1 == n), svc.parse(), a.parse::<i64>(), b.parse::<i64>()) { c.add(k.0, svc, a.saturating_mul(SEC), b.saturating_mul(SEC)); }
        }
        c.changed = false;
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_nobody_answered_for_is_missing() {
        let mut c = Cover::default();
        let m = |c: &Cover, svc, a, b, join| c.missing(Hist::M1, svc, a * SEC, b * SEC, join * SEC, SEC).iter().map(|x| (x.0 / SEC, x.1 / SEC)).collect::<Vec<_>>();
        assert_eq!(m(&c, 1, 0, 100, 0), [(0, 100)]);
        c.add(Hist::Ticks, EDITED, 7 * SEC, 9 * SEC);
        assert_eq!([(0, 7), (8, 20), (9, 12)].map(|(a, b)| c.touches(Hist::Ticks, EDITED, a * SEC, b * SEC)), [false, true, false]);
        c.unedit(8 * SEC);
        assert_eq!([(7, 8), (8, 9)].map(|(a, b)| c.touches(Hist::Ticks, EDITED, a * SEC, b * SEC)), [true, false]);
        for (a, b) in [(10, 20), (40, 50), (60, 70)] { c.add(Hist::M1, 0, a * SEC, b * SEC); }
        c.add(Hist::M1, 1, 0, 5 * SEC);
        c.add(Hist::D1, 0, 0, 100 * SEC);
        assert_eq!(m(&c, 1, 0, 100, 0), [(5, 10), (20, 40), (50, 60), (70, 100)]);
        assert_eq!(m(&c, 2, 0, 100, 0), [(0, 10), (20, 40), (50, 60), (70, 100)]);
        assert_eq!((m(&c, 1, 0, 100, 12), m(&c, 1, 12, 18, 0), m(&c, 1, 45, 65, 0)), (vec![(5, 100)], vec![], vec![(50, 60)]));
        c.add(Hist::M1, 0, 20 * SEC, 60 * SEC);
        assert_eq!(m(&c, 1, 0, 100, 0), [(5, 10), (70, 100)]);
        assert_eq!(c.missing(Hist::M1, 1, 0, 100 * SEC, 0, 8 * SEC), [(70 * SEC, 100 * SEC)]);
        let d = Cover::parse(&format!("{}rubbish\ndays x 1 2\n", c.text()));
        assert_eq!((m(&d, 1, 0, 100, 0), d.text() == c.text(), d.changed, c.changed), (vec![(5, 10), (70, 100)], true, false, true));
    }

    #[test]
    fn records_cover_the_time_up_to_the_next_hole() {
        let b = |t: i64| Bar::tick(t * 60 * SEC, 1, 1, false);
        let mut c = Cover::default();
        c.bars(Hist::M1, &[b(1), b(2), b(5), b(50), b(51)], 60 * SEC, 600 * SEC, 51 * 60 * SEC + 1);
        assert_eq!(c.missing(Hist::M1, 1, 0, 60 * 60 * SEC, 0, 1), [(0, 60 * SEC), (6 * 60 * SEC, 50 * 60 * SEC), (51 * 60 * SEC, 60 * 60 * SEC)]);
        c.changed = false;
        c.bars(Hist::M1, &[b(2), b(3)], 60 * SEC, 600 * SEC, i64::MAX);
        assert!(!c.changed);
    }
}
