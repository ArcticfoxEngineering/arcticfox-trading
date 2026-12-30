use crate::tab::*;
use af_sdk::sys::{AfDraw, AF_LINE, AF_RECT, AF_TEXT, AF_TRIANGLE};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub bar: usize,
    pub y: f64,
    pub high: bool,
    pub sure: bool,
}
pub fn turns(h: &[f64], l: &[f64], from: usize, to: usize, size: impl Fn(usize) -> f64) -> Vec<Turn> {
    let (mut v, mut hi, mut lo, mut up) = (vec![], from, from, None);
    let top = |bar: usize, sure| Turn { bar, y: h[bar], high: true, sure };
    let bottom = |bar: usize, sure| Turn { bar, y: l[bar], high: false, sure };
    for i in from + 1..=to {
        match up {
            None => {
                if h[i] > h[hi] { hi = i; }
                if l[i] < l[lo] { lo = i; }
                if hi != lo && h[hi] - l[lo] >= size(i) { up = Some(lo < hi); v.push(if lo < hi { bottom(lo, true) } else { top(hi, true) }); }
            }
            Some(true) => if h[i] >= h[hi] { hi = i; } else if h[hi] - l[i] >= size(i) {
                v.push(top(hi, true));
                (up, lo) = (Some(false), (hi + 1..=i).min_by(|a, b| l[*a].total_cmp(&l[*b])).unwrap());
            },
            Some(false) => if l[i] <= l[lo] { lo = i; } else if h[i] - l[lo] >= size(i) {
                v.push(bottom(lo, true));
                (up, hi) = (Some(true), (lo + 1..=i).max_by(|a, b| h[*a].total_cmp(&h[*b])).unwrap());
            },
        }
    }
    match up { Some(true) => v.push(top(hi, false)), Some(false) => v.push(bottom(lo, false)), None => {} }
    v
}

pub struct Pen<'a, 'b, 'c> {
    pub s: &'a St<'b, 'c>,
    pub id: i32,
}
impl Pen<'_, '_, '_> {
    pub fn put(&mut self, d: AfDraw, text: &str) {
        self.id += 1;
        self.s.sc.draw(AfDraw { id: self.id, ..d }, text);
    }
    pub fn line(&mut self, a: (usize, f64), b: (usize, f64), color: u32, width: u32, dash: u32) {
        self.put(AfDraw { kind: AF_LINE, bar1: a.0 as i32, bar2: b.0 as i32, y1: a.1, y2: b.1, color, width, align: dash, ..Default::default() }, "");
    }
    pub fn area(&mut self, p: [(usize, f64); 3], color: u32, clear: u32) {
        self.put(AfDraw { kind: AF_TRIANGLE, bar1: p[0].0 as i32, y1: p[0].1, bar2: p[1].0 as i32, y2: p[1].1, bar3: p[2].0 as i32, y3: p[2].1, color, background: clear, align: 32, ..Default::default() }, "");
    }
    pub fn block(&mut self, a: (usize, f64), b: (usize, f64), color: u32, clear: u32) {
        self.put(AfDraw { kind: AF_RECT, bar1: a.0 as i32, bar2: b.0 as i32, y1: a.1, y2: b.1, color, background: clear, align: 32, ..Default::default() }, "");
    }
    pub fn text(&mut self, at: (usize, f64), t: &str, color: u32, size: u32, align: u32) {
        self.put(AfDraw { kind: AF_TEXT, bar1: at.0 as i32, y1: at.1, color, width: size, align, ..Default::default() }, t);
    }
    pub fn done(self) {
        self.s.sc.draw(AfDraw { id: self.id + 1, ..Default::default() }, "");
    }
}

struct Shape(&'static str, [(f64, f64); 4]);
const ANY: (f64, f64) = (0.0, 1e9);
const RETRACE: (f64, f64) = (0.382, 0.886);
const SHAPES: [Shape; 9] = [
    Shape("Gartley", [(0.618, 0.618), RETRACE, (1.13, 1.618), (0.786, 0.786)]),
    Shape("Bat", [(0.382, 0.5), RETRACE, (1.618, 2.618), (0.886, 0.886)]),
    Shape("Alternate Bat", [(0.382, 0.382), RETRACE, (2.0, 3.618), (1.13, 1.13)]),
    Shape("Butterfly", [(0.786, 0.786), RETRACE, (1.618, 2.24), (1.272, 1.272)]),
    Shape("Crab", [(0.382, 0.618), RETRACE, (2.24, 3.618), (1.618, 1.618)]),
    Shape("Deep Crab", [(0.886, 0.886), RETRACE, (2.0, 3.618), (1.618, 1.618)]),
    Shape("Shark", [(0.382, 0.618), (1.13, 1.618), (1.618, 2.24), (0.886, 1.13)]),
    Shape("Cypher", [(0.382, 0.618), (1.272, 1.414), ANY, (0.786, 0.786)]),
    Shape("5-0", [(1.13, 1.618), (1.618, 2.24), (0.5, 0.5), ANY]),
];
const CYPHER: usize = 7;
const DRIVES: usize = 9;
const ABCD: usize = 10;

fn name(kind: usize) -> &'static str {
    match kind { DRIVES => "Three Drives", ABCD => "AB=CD", k => SHAPES[k].0 }
}
fn off(r: f64, (lo, hi): (f64, f64)) -> f64 {
    if r < lo { (lo - r) / lo } else if r > hi { (r - hi) / hi } else { 0.0 }
}
fn ratios(kind: usize, p: [f64; 5]) -> [f64; 4] {
    let [x, a, b, c, d] = p;
    let r = |u: f64, v: f64| over(u.abs(), v.abs());
    if kind == CYPHER { [r(b - a, a - x), (c - x) / (a - x), r(d - c, c - b), (c - d) / (c - x)] } else { [r(b - a, a - x), r(c - b, b - a), r(d - c, c - b), (a - d) / (a - x)] }
}
fn points(v: &[(f64, f64)], tol: f64) -> Option<f64> {
    if v.iter().any(|(d, _)| d.is_nan() || *d > tol) { return None; }
    let w: f64 = v.iter().map(|x| x.1).sum();
    Some(100.0 - 45.0 * v.iter().map(|(d, k)| d / tol * k).sum::<f64>() / w)
}
fn fit(kind: usize, p: [f64; 5], tol: f64) -> Option<f64> {
    let (m, s) = (ratios(kind, p), &SHAPES[kind].1);
    points(&[(off(m[0], s[0]), 2.0), (off(m[1], s[1]), 1.0), (off(m[2], s[2]), 1.0), (off(m[3], s[3]), 3.0)], tol)
}
fn zone(kind: usize, [x, a, b, c]: [f64; 4], tol: f64) -> Option<(f64, f64)> {
    let s = &SHAPES[kind].1;
    let m = ratios(kind, [x, a, b, c, 0.0]);
    if off(m[0], s[0]) > tol || off(m[1], s[1]) > tol { return None; }
    let span = |from: f64, leg: f64, (lo, hi): (f64, f64)| { let (p, q) = (from - leg * lo * (1.0 - tol), from - leg * hi * (1.0 + tol)); (p.min(q), p.max(q)) };
    let one = span(c, c - b, s[2]);
    let two = if kind == CYPHER { span(c, c - x, s[3]) } else { span(a, a - x, s[3]) };
    let z = (one.0.max(two.0), one.1.min(two.1));
    (z.0 < z.1).then_some(z)
}

struct Found {
    kind: usize,
    up: bool,
    p: Vec<Turn>,
    score: f64,
    zone: (f64, f64),
}
impl Found {
    fn done(&self) -> bool {
        self.p.len() == match self.kind { DRIVES => 6, ABCD => 4, _ => 5 }
    }
}
fn search(t: &[Turn], tol: f64, on: &dyn Fn(usize) -> bool, out: &mut Vec<Found>) {
    let y = |k: usize| t[k].y;
    let sure = t.len() - t.last().is_some_and(|t| !t.sure) as usize;
    for k in 0..sure {
        let up = !t[k].high;
        if k >= 4 {
            let p = [y(k - 4), y(k - 3), y(k - 2), y(k - 1), y(k)];
            for kind in 0..SHAPES.len() { if on(kind) { if let Some(score) = fit(kind, p, tol) { out.push(Found { kind, up, p: t[k - 4..=k].to_vec(), score, zone: (p[4], p[4]) }); } } }
        }
        if k >= 3 && on(ABCD) {
            let leg = |j: usize| (y(k - 3 + j) - y(k - 2 + j)).abs();
            let (ab, bc, cd) = (leg(0), leg(1), leg(2));
            if let Some(score) = points(&[(off(bc / ab, RETRACE), 1.0), (off(cd / bc, (1.13, 2.618)), 1.0), (off(cd / ab, (1.0, 1.0)), 3.0)], tol) { out.push(Found { kind: ABCD, up, p: t[k - 3..=k].to_vec(), score, zone: (y(k), y(k)) }); }
        }
        if k >= 5 && on(DRIVES) {
            let leg = |j: usize| (y(k - 5 + j) - y(k - 4 + j)).abs();
            let back = (0.618, 0.786);
            let ahead = (1.272, 1.618);
            if let Some(score) = points(&[(off(leg(1) / leg(0), back), 1.0), (off(leg(3) / leg(2), back), 1.0), (off(leg(2) / leg(1), ahead), 1.0), (off(leg(4) / leg(3), ahead), 2.0)], tol) { out.push(Found { kind: DRIVES, up, p: t[k - 5..=k].to_vec(), score, zone: (y(k), y(k)) }); }
        }
    }
    if sure < 4 || sure == t.len() { return; }
    let (q, now) = (&t[sure - 4..sure], t[sure]);
    for kind in 0..SHAPES.len() {
        if !on(kind) { continue; }
        let p = [q[0].y, q[1].y, q[2].y, q[3].y];
        let Some(z) = zone(kind, p, tol) else { continue };
        let up = q[3].high;
        if if up { now.y < z.0 } else { now.y > z.1 } { continue; }
        let m = ratios(kind, [p[0], p[1], p[2], p[3], 0.0]);
        let s = &SHAPES[kind].1;
        let score = points(&[(off(m[0], s[0]), 2.0), (off(m[1], s[1]), 1.0)], tol).unwrap_or(0.0);
        out.push(Found { kind, up, p: q.to_vec(), score, zone: z });
    }
}

studies! {
    harmonic, "Auto Harmonic Pattern", 3, |s, i| {
        let b = &s.b;
        s.x(0)[i] = s.tr();
        ta::wilder(s.x(0), s.x(1), i, s.n(4));
        for k in 6..13 { s.set(k, 0.0); }
        if !s.sc.is_last_bar() { return; }
        for k in 6..13 { s.o(k)[..=i].fill(0.0); }
        let (tol, atr, tick) = (s.f(8) / 100.0, s.x(1), s.tick());
        let from = i.saturating_sub(s.n(7));
        let on = |kind: usize| s.yes(13 + kind);
        let mut v: Vec<Found> = vec![];
        for k in 0..s.n(5) {
            let m = s.f(6).powi(k as i32);
            let size = |j: usize| (m * match s.int(0) { 0 => s.f(1) * if atr[j].is_finite() { atr[j] } else { s.x(0)[j] }, 1 => s.f(2) / 100.0 * b.c[j], _ => s.f(3) * tick }).max(2.0 * tick);
            search(&turns(b.h, b.l, from, i, size), tol, &on, &mut v);
        }
        v.retain(|f| f.score >= s.f(9) && s.int(11) != if f.up { 2 } else { 1 } && match s.int(10) { 1 => f.done(), 2 => !f.done(), _ => true });
        v.sort_by(|x, y| (x.done(), x.p.last().map(|t| t.bar), x.up).cmp(&(y.done(), y.p.last().map(|t| t.bar), y.up)).then(y.score.total_cmp(&x.score)).then(x.p[0].bar.cmp(&y.p[0].bar)));
        v.dedup_by_key(|f| (f.done(), f.p.last().unwrap().bar, f.up));
        let done = v.iter().filter(|f| f.done()).count();
        let first = v.len() - done + done.saturating_sub(s.f(12) as usize);
        let mut pen = Pen { s: &s, id: 0 };
        let (look, size) = (|no: usize| { let l = s.sc.look(no); (l.0, l.2.max(1)) }, s.sc.look(5).2.clamp(6, 40));
        let ink = look(5).0;
        for (n, f) in v.iter().enumerate() {
            let last = *f.p.last().unwrap();
            let (x, a) = (f.p[0], f.p[1]);
            let goal = |d: f64| { let (far, leg) = if f.kind == ABCD { (f.p[0].y, f.p[0].y - f.p[1].y) } else if f.kind == DRIVES { (f.p[2].y, f.p[2].y - f.p[1].y) } else { (a.y, a.y - x.y) }; [d + (far - d) * s.f(29), d + (far - d) * s.f(30), d - leg.abs() * s.f(31) * if f.up { 1.0 } else { -1.0 }] };
            if f.done() {
                let g = goal(last.y);
                let sign = if f.up { 1.0 } else { -1.0 };
                for (k, y) in [(if f.up { 6 } else { 7 }, last.y), (8, sign * (f.kind + 1) as f64), (9, f.score), (10, g[0]), (11, g[1]), (12, g[2])] { s.o(k)[last.bar] = y; }
                if n < first { continue; }
            }
            let (color, w) = look(if f.up { 0 } else { 1 });
            let at = |t: &Turn| (t.bar, t.y);
            let q: Vec<(usize, f64)> = f.p.iter().map(at).collect();
            let mid = (i + 6, (f.zone.0 + f.zone.1) / 2.0);
            let all: Vec<(usize, f64)> = if f.done() { q.clone() } else { q.iter().copied().chain([mid]).collect() };
            if s.yes(24) && f.kind < DRIVES { pen.area([all[0], all[1], all[2]], color, 84); pen.area([all[2], all[3], all[4]], color, 84); }
            for k in 1..all.len() { pen.line(all[k - 1], all[k], color, w, (k == all.len() - 1 && !f.done()) as u32); }
            if f.kind != DRIVES && s.yes(25) {
                let five = if f.kind == ABCD { None } else { Some(ratios(f.kind, [all[0].1, all[1].1, all[2].1, all[3].1, all[4].1])) };
                let mark: Vec<(usize, usize, f64)> = match five { Some(m) => vec![(0, 2, m[0]), (1, 3, if f.kind == CYPHER { over((all[3].1 - all[2].1).abs(), (all[2].1 - all[1].1).abs()) } else { m[1] }), (2, 4, m[2]), (0, 4, m[3])], None => vec![(0, 2, over((q[1].1 - q[2].1).abs(), (q[0].1 - q[1].1).abs())), (1, 3, over((q[2].1 - q[3].1).abs(), (q[1].1 - q[2].1).abs()))] };
                for (u, z, r) in mark {
                    pen.line(all[u], all[z], color, 1, 2);
                    pen.text(((all[u].0 + all[z].0) / 2, (all[u].1 + all[z].1) / 2.0), &format!("{r:.3}"), ink, size - 1, 1);
                }
            }
            if s.yes(26) {
                let names: &[&str] = match f.kind { DRIVES => &["", "1", "A", "2", "B", "3"], ABCD => &["A", "B", "C", "D"], _ => &["X", "A", "B", "C", "D"] };
                for (t, l) in f.p.iter().zip(names) { pen.text((t.bar, t.y), l, color, size + 1, 1 | 16 | if t.high { 8 } else { 4 }); }
            }
            let title = format!("{} {} {:.0}%", if f.up { "Bullish" } else { "Bearish" }, name(f.kind), f.score);
            let below = if f.up { 4 } else { 8 };
            if f.done() {
                pen.text((last.bar, last.y), &title, color, size, 1 | 16 | below | if s.yes(26) { 256 * 2 } else { 256 });
                if s.yes(28) {
                    let g = goal(last.y);
                    let hit = |y: f64, high: bool| (last.bar + 1..=i).find(|k| if high { b.h[*k] >= y } else { b.l[*k] <= y });
                    let out = hit(g[2], !f.up).unwrap_or(i + 3);
                    for (k, t) in ["T1", "T2", "Stop"].iter().enumerate() {
                        let end = if k == 2 { out.min(hit(g[1], f.up).unwrap_or(out)) } else { hit(g[k], f.up).unwrap_or(out).min(out) };
                        let (c, w) = look(if k == 2 { 4 } else { 3 });
                        let y = s.round(g[k], true);
                        pen.line((last.bar, y), (end.max(last.bar + 1), y), c, w, 1);
                        pen.text((end.max(last.bar + 1), y), &format!(" {t} {}", s.price(y)), c, size - 1, 0);
                    }
                }
            } else {
                let (c, _) = look(2);
                if s.yes(27) { pen.block((last.bar + 1, f.zone.0), (i + 10, f.zone.1), c, 78); }
                let (y, side) = if f.up { (f.zone.0, 4) } else { (f.zone.1, 8) };
                pen.text((last.bar + 1, y), &format!("{title} forming, {} to {}", s.price(s.round(f.zone.0, true)), s.price(s.round(f.zone.1, true))), c, size, side);
            }
        }
        pen.done();
        let told = s.x(2);
        if told.len() < 2 { return; }
        let newest = v.iter().filter(|f| f.done()).max_by_key(|f| f.p.last().unwrap().bar);
        let inside = v.iter().find(|f| !f.done() && (f.zone.0..=f.zone.1).contains(&b.c[i]));
        let (one, two) = (newest.map_or(0.0, |f| f.p.last().unwrap().bar as f64 + 1.0), inside.map_or(0.0, |f| f.p.last().unwrap().bar as f64 + 1.0));
        if !s.sc.is_full_recalc() {
            if let (Some(f), true) = (newest, one > told[0] && s.int(32) > 0) { s.sc.alert(&format!("{} {} completed at {}", if f.up { "Bullish" } else { "Bearish" }, name(f.kind), s.price(f.p.last().unwrap().y)), s.int(32)); }
            if let (Some(f), true) = (inside, two > told[1] && s.int(33) > 0) { s.sc.alert(&format!("Price is in the reversal zone of a {} {}: {} - {}", if f.up { "bullish" } else { "bearish" }, name(f.kind), s.price(s.round(f.zone.0, true)), s.price(s.round(f.zone.1, true))), s.int(33)); }
        }
        (told[0], told[1]) = (told[0].max(one), told[1].max(two));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn made(p: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let mid: Vec<f64> = p.windows(2).flat_map(|w| (0..10).map(move |k| w[0] + (w[1] - w[0]) * k as f64 / 10.0)).chain([*p.last().unwrap()]).collect();
        (mid.iter().map(|y| y + 0.5).collect(), mid.iter().map(|y| y - 0.5).collect())
    }
    #[test]
    fn turns_of_straight_legs() {
        let (h, l) = made(&[100.0, 200.0, 150.0, 260.0, 240.0]);
        let t = turns(&h, &l, 0, h.len() - 1, |_| 30.0);
        assert_eq!(t.iter().map(|t| (t.bar, t.y, t.high, t.sure)).collect::<Vec<_>>(), [(0, 99.5, false, true), (10, 200.5, true, true), (20, 149.5, false, true), (30, 260.5, true, false)]);
        assert_eq!(turns(&h, &l, 0, h.len() - 1, |_| 15.0).len(), 5);
    }
    #[test]
    fn each_shape_is_found_by_its_own_ratios() {
        for (kind, s) in SHAPES.iter().enumerate() {
            let part = |(a, b): (f64, f64), k: usize| if b > 100.0 { 1.0 } else { a + (b - a) * k as f64 / 10.0 };
            let (x, a) = (1000.0, 2000.0);
            let b = a - (a - x) * part(s.1[0], 5);
            let all = (0..=10).filter_map(|k| {
                let c = if kind == CYPHER { x + (a - x) * part(s.1[1], k) } else { b + (a - b) * part(s.1[1], k) };
                let d = match kind { CYPHER => c - (c - x) * 0.786, 8 => c - (c - b) * 0.5, _ => a - (a - x) * part(s.1[3], 5) };
                let p = [x, a, b, c, d];
                Some((p, fit(kind, p, 0.06)?))
            });
            let (p, score) = all.max_by(|u, v| u.1.total_cmp(&v.1)).unwrap_or_else(|| panic!("{} never fits", s.0));
            assert!(score > 90.0, "{}: {:?} {score}", s.0, ratios(kind, p));
            let z = zone(kind, [p[0], p[1], p[2], p[3]], 0.06).unwrap();
            assert!(z.0 <= p[4] && p[4] <= z.1, "{} {z:?} {p:?}", s.0);
            assert!(fit(kind, p.map(|v| 3000.0 - v), 0.06).is_some(), "{}", s.0);
        }
        assert!(fit(1, [1000.0, 2000.0, 1382.0, 1700.0, 1214.0], 0.05).is_none());
    }
    #[test]
    fn a_pattern_is_found_among_turns_and_before_its_end() {
        let p = [1500.0, 1000.0, 2000.0, 1382.0, 1752.8, 1214.0, 1700.0];
        let (h, l) = made(&p);
        let (mut v, on) = (vec![], |k: usize| k == 0);
        search(&turns(&h, &l, 0, h.len() - 1, |_| 100.0), 0.05, &on, &mut v);
        let f = v.iter().find(|f| f.done()).expect("completed");
        assert_eq!((f.up, f.p.iter().map(|t| t.bar).collect::<Vec<_>>()), (true, vec![10, 20, 30, 40, 50]));
        let (mut v, n) = (vec![], 44);
        search(&turns(&h, &l, 0, n, |_| 100.0), 0.05, &on, &mut v);
        assert!(v.len() == 1 && !v[0].done() && (v[0].zone.0..v[0].zone.1).contains(&1214.0), "{:?}", v.iter().map(|f| f.zone).collect::<Vec<_>>());
    }
}
