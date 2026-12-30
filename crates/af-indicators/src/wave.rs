use crate::auto::{turns, Pen, Turn};
use crate::tab::*;
use af_sdk::sys::{AfDraw, AF_TEXT_FIXED};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Form {
    Impulse,
    Diagonal,
    Zigzag,
    Flat,
    Triangle,
}
use Form::*;
impl Form {
    fn legs(self) -> usize {
        match self { Zigzag | Flat => 3, _ => 5 }
    }
    fn motive(self) -> bool {
        matches!(self, Impulse | Diagonal)
    }
}
#[derive(Clone, Debug)]
struct Wave {
    form: Form,
    p: Vec<Turn>,
}
impl Wave {
    fn leg(&self) -> usize {
        self.p.len() - 1
    }
    fn up(&self) -> bool {
        self.p[1].y > self.p[0].y
    }
}
fn near(r: f64, usual: &[f64], width: f64) -> f64 {
    usual.iter().map(|u| (-((r - u) / width).powi(2) / 2.0).exp()).fold(0.0, f64::max)
}
fn grade(form: Form, p: &[Turn]) -> Option<f64> {
    let n = p.len() - 1;
    let s = if p[1].y > p[0].y { 1.0 } else { -1.0 };
    let v = |k: usize| s * p[k].y;
    let leg = |k: usize| (p[k].y - p[k - 1].y).abs().max(1e-12);
    let time = |k: usize| (p[k].bar - p[k - 1].bar).max(1) as f64;
    let ended = |k: usize| n >= k && p[k].sure;
    let r = |a: usize, b: usize| leg(a) / leg(b);
    let mut g: Vec<(f64, f64)> = vec![];
    match form {
        Impulse | Diagonal => {
            if n >= 2 && v(2) <= v(0) { return None; }
            if ended(2) { g.push((1.0, near(r(2, 1), &[0.5, 0.618, 0.786], 0.12))); }
            if ended(3) {
                if v(3) <= v(1) { return None; }
                g.push((1.4, if form == Impulse { near(r(3, 1), &[1.618, 2.0, 2.618], 0.35) } else { near(r(3, 1), &[0.618, 0.786, 1.0], 0.2) }));
            }
            if n >= 4 {
                if v(4) <= v(2) || form == Impulse && v(4) <= v(1) { return None; }
                if ended(4) {
                    if form == Diagonal && v(4) > v(1) { return None; }
                    g.push((1.0, if form == Impulse { near(r(4, 3), &[0.236, 0.382, 0.5], 0.1) } else { near(r(4, 3), &[0.618, 0.786], 0.15) }));
                    g.push((0.4, if (r(2, 1) - r(4, 3)).abs() > 0.12 { 1.0 } else { 0.4 }));
                }
            }
            if n >= 5 {
                if leg(3) < leg(1) && leg(3) < leg(5) { return None; }
                if form == Diagonal && leg(5) > leg(3) { return None; }
                if ended(5) { g.push((0.9, if v(5) > v(3) { near(r(5, 1), &[0.618, 1.0, 1.618], 0.25) } else { 0.15 })); }
            }
        }
        Zigzag | Flat => {
            let b = if n >= 2 { r(2, 1) } else { 0.6 };
            if form == Zigzag && b > 0.9 || form == Flat && (b > 1.45 || ended(2) && b < 0.85) { return None; }
            if ended(2) { g.push((1.0, if form == Zigzag { near(b, &[0.382, 0.5, 0.618, 0.786], 0.1) } else { near(b, &[1.0, 1.236], 0.12) })); }
            if ended(3) {
                if v(3) < v(1) - if form == Flat { 0.12 * leg(1) } else { 0.0 } { return None; }
                g.push((1.2, near(r(3, 1), &[1.0, 1.272, 1.618], 0.18)));
            }
        }
        Triangle => for k in 2..=n {
            if leg(k) >= leg(k - 1) { return None; }
            if ended(k) { g.push((1.0, near(r(k, k - 1), &[0.618, 0.786], 0.12))); }
        },
    }
    for k in 2..=n { if ended(k) { g.push((0.35, near((time(k) / time(k - 1)).ln(), &[0.0], 1.2))); } }
    let w: f64 = g.iter().map(|x| x.0).sum();
    Some(if w == 0.0 { 0.5 } else { g.iter().map(|x| x.0 * x.1).sum::<f64>() / w })
}
fn gain(form: Form, legs: usize, grade: f64) -> f64 {
    (grade - 0.32) * legs as f64 - match form { Impulse | Zigzag => 0.0, Flat => 0.15, Diagonal | Triangle => 0.5 }
}
fn follows(before: usize, motive: bool) -> f64 {
    match (before, motive) { (0, _) => 0.0, (1, true) => -0.35, (1, false) => 0.35, (_, true) => 0.35, _ => -0.1 }
}
fn count(t: &[Turn]) -> Vec<(f64, Vec<Wave>)> {
    let n = t.len();
    if n < 3 { return vec![]; }
    type Step = (f64, Option<(usize, usize, Wave)>);
    let none: Step = (f64::MIN, None);
    let mut best: Vec<[Step; 3]> = vec![[none.clone(), none.clone(), none.clone()]; n];
    best[0][0].0 = 0.0;
    let mut ends: Vec<Step> = vec![];
    for j in 1..n {
        let (b, k) = (0..3).map(|k| (best[j - 1][k].0, k)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        if b > f64::MIN && j + 1 < n { best[j][0] = (b - 0.12, Some((j - 1, k, Wave { form: Zigzag, p: vec![] }))); }
        for form in [Impulse, Diagonal, Zigzag, Flat, Triangle] {
            let last = j + 1 == n;
            for legs in if last { 1..=form.legs() } else { form.legs()..=form.legs() } {
                let Some(i) = j.checked_sub(legs) else { continue };
                if legs < form.legs() && (matches!(form, Diagonal | Triangle) && legs < 4 || form == Flat && legs < 2) { continue; }
                let p = &t[i..=j];
                let Some(q) = grade(form, p) else { continue };
                let g = gain(form, legs, q) * if legs < form.legs() { 0.8 } else { 1.0 };
                let kind = if form.motive() { 1 } else { 2 };
                for k in 0..3 {
                    let before = best[i][k].0;
                    if before == f64::MIN { continue; }
                    let v = before + g + follows(k, form.motive());
                    let step: Step = (v, Some((i, k, Wave { form, p: p.to_vec() })));
                    if last { ends.push(step); } else if v > best[j][kind].0 { best[j][kind] = step; }
                }
            }
        }
    }
    ends.sort_by(|a, b| b.0.total_cmp(&a.0));
    let key = |s: &Step| s.1.as_ref().map(|(_, _, w)| (w.form.motive(), w.up(), w.leg()));
    let first = ends.first().and_then(key);
    let other = ends.iter().find(|s| key(s) != first).cloned();
    ends.first().cloned().into_iter().chain(other).map(|(v, step)| {
        let (mut waves, mut at) = (vec![], step);
        while let Some((i, k, w)) = at { if !w.p.is_empty() { waves.push(w); } at = best[i][k].1.clone(); }
        waves.reverse();
        (v, waves)
    }).collect()
}
fn label(degree: usize, w: &Wave, k: usize) -> String {
    let t = if w.form.motive() { if degree == 0 { ["i", "ii", "iii", "iv", "v"][k - 1].to_string() } else { k.to_string() } } else { let c = (b'A' + k as u8 - 1) as char; if degree == 0 { c.to_ascii_lowercase() } else { c }.to_string() };
    if degree == 2 { format!("({t})") } else { t }
}
struct Plan {
    name: String,
    up: bool,
    goals: [(f64, f64); 3],
    wrong: f64,
}
fn plan(degree: usize, w: &Wave) -> Plan {
    let (p, n, s) = (&w.p, w.leg(), if w.up() { 1.0 } else { -1.0 });
    let leg = |k: usize| (p[k].y - p[k - 1].y).abs();
    let k = if p[n].sure { n + 1 } else { n };
    if k > w.form.legs() {
        let (a, z) = (p[0].y, p[n].y);
        let next = if w.form.motive() { "A" } else { "1" };
        let name = match degree { 0 => if next == "A" { "a".into() } else { "i".into() }, 1 => next.to_string(), _ => format!("({next})") };
        return Plan { name, up: s < 0.0, goals: [0.382, 0.5, 0.618].map(|r| (r, z - (z - a) * r)), wrong: z };
    }
    let from = p[k - 1].y;
    let d = if k % 2 == 1 { s } else { -s };
    let (base, r, wrong) = match (w.form, k) {
        (_, 1) => (leg(1).max(1e-12), [1.0, 1.618, 2.618], p[0].y),
        (Impulse | Diagonal, 2) => (leg(1), [0.5, 0.618, 0.786], p[0].y),
        (Impulse | Diagonal, 3) => (leg(1), [1.0, 1.618, 2.618], p[0].y),
        (Impulse, 4) => (leg(3), [0.236, 0.382, 0.5], p[1].y),
        (Diagonal, 4) => (leg(3), [0.5, 0.618, 0.786], p[2].y),
        (Impulse, _) => (leg(1), [0.618, 1.0, 1.618], p[1].y),
        (Diagonal, _) => (leg(3), [0.5, 0.618, 0.786], p[2].y),
        (Zigzag, 2) => (leg(1), [0.382, 0.5, 0.618], p[0].y),
        (Flat, 2) => (leg(1), [0.9, 1.0, 1.236], p[0].y - s * 0.45 * leg(1)),
        (Zigzag | Flat, _) => (leg(1), [1.0, 1.272, 1.618], if w.form == Zigzag { p[0].y } else { p[2].y - s * 0.1 * leg(1) }),
        (Triangle, k) => (leg(k - 1), [0.5, 0.618, 0.786], p[k - 2].y),
    };
    Plan { name: label(degree, w, k), up: d > 0.0, goals: r.map(|r| (r, from + d * base * r)), wrong }
}
fn channel(w: &Wave) -> Option<[[(f64, f64); 2]; 2]> {
    let n = w.leg();
    if n < 3 || w.form == Triangle { return None; }
    let at = |k: usize| (w.p[k].bar as f64, w.p[k].y);
    let (a, b) = if n >= 4 { (at(2), at(4)) } else { (at(0), at(2)) };
    let slope = (b.1 - a.1) / (b.0 - a.0).max(1.0);
    let line = |x: f64| a.1 + slope * (x - a.0);
    let far = (1..=n).step_by(2).map(|k| at(k).1 - line(at(k).0)).fold(0.0, |m: f64, d| if d.abs() > m.abs() { d } else { m });
    let (x0, x1) = (at(0).0, at(n).0);
    Some([[(x0, line(x0)), (x1, line(x1))], [(x0, line(x0) + far), (x1, line(x1) + far)]])
}

studies! {
    elliott, "Auto Elliott Wave", 3, |s, i| {
        let b = &s.b;
        s.x(0)[i] = s.tr();
        ta::wilder(s.x(0), s.x(1), i, s.n(2));
        for k in 7..14 { s.set(k, 0.0); }
        if !s.sc.is_last_bar() || i < 20 { return; }
        let (atr, tick, from) = (s.x(1), s.tick(), i.saturating_sub(s.n(6)));
        let range = |j: usize| if atr[j].is_finite() { atr[j] } else { s.x(0)[j] };
        let pace: Vec<f64> = (from..=i).map(|j| {
            if s.int(1) == 1 { return 1.0; }
            let a = j.saturating_sub(49).max(from);
            let m = (a..=j).map(range).sum::<f64>() / (j - a + 1) as f64;
            over(range(j), m).max(0.0).sqrt().clamp(0.8, 1.25)
        }).collect();
        let look = |no: usize| { let l = s.sc.look(no); (l.0, l.2.max(1)) };
        let degree = s.int(7).clamp(0, 2) as usize;
        let counts: Vec<(Vec<Turn>, Vec<(f64, Vec<Wave>)>)> = (0..3).map(|d| {
            if d != degree && !s.yes([8, 10, 11][d]) { return (vec![], vec![]); }
            let t = turns(b.h, b.l, from, i, |j| (s.f(3 + d) * range(j) * pace[j - from]).max(2.0 * tick));
            let t = t[t.len().saturating_sub(260)..].to_vec();
            let c = count(&t);
            (t, c)
        }).collect();
        let mut pen = Pen { s: &s, id: 0 };
        let names = ["Micro", "Minor", "Major"];
        let mut taken: Vec<((usize, bool), u32)> = vec![];
        for (d, (t, c)) in counts.iter().enumerate() {
            if !s.yes([8, 10, 11][d]) { continue; }
            let (color, size) = look(d);
            let old = if d == 0 && s.int(9) > 0 { i.saturating_sub(s.n(9)) } else { 0 };
            if s.yes(15) { for w in t.windows(2).filter(|w| w[1].bar >= old) { pen.line((w[0].bar, w[0].y), (w[1].bar, w[1].y), color, 1 + (d == 2) as u32, (d == 0) as u32 * 2); } }
            let Some((_, waves)) = c.first() else { continue };
            for w in waves {
                for k in 1..=w.leg() {
                    let p = w.p[k];
                    if p.bar < old || !p.sure { continue; }
                    let n = match taken.iter_mut().find(|x| x.0 == (p.bar, p.high)) { Some(x) => { x.1 += 1; x.1 } None => { taken.push(((p.bar, p.high), 0)); 0 } };
                    pen.text((p.bar, p.y), &label(d, w, k), color, size.clamp(6, 40), 1 | if d > 0 { 16 } else { 0 } | if p.high { 8 } else { 4 } | n * 256);
                }
            }
        }
        let (_, c) = &counts[degree];
        let told = s.x(2);
        let Some((v, w)) = c.first().and_then(|(v, waves)| Some((*v, waves.last()?.clone()))) else { return pen.done() };
        let next = plan(degree, &w);
        let other = c.get(1).and_then(|(v, waves)| Some((*v, waves.last()?.clone())));
        let chance = other.as_ref().map_or(1.0, |(u, _)| 1.0 / (1.0 + (-1.1 * (v - u)).exp()));
        let last = b.c[i];
        let leg = if w.p[w.leg()].sure { w.leg() + 1 } else { w.leg() };
        for (k, y) in [(7, if next.up { 1.0 } else { -1.0 }), (8, 100.0 * chance), (9, leg as f64), (10, next.goals[0].1), (11, next.goals[1].1), (12, next.goals[2].1), (13, next.wrong)] { s.set(k, y); }
        if let (Some(l), true) = (channel(&w), s.yes(12)) {
            let (color, width) = look(3);
            let end = (i + 12) as f64;
            for [a, z] in l {
                let slope = (z.1 - a.1) / (z.0 - a.0).max(1.0);
                pen.line((a.0 as usize, a.1), (end as usize, a.1 + slope * (end - a.0)), color, width, 0);
            }
            if s.yes(13) {
                let [a, z] = l[0];
                let slope = (z.1 - a.1) / (z.0 - a.0).max(1.0);
                let side = if w.up() { -1.0 } else { 1.0 };
                let gone = |j: usize| (b.c[j] - (a.1 + slope * (j as f64 - a.0))) * side > 0.1 * range(j);
                let start = w.p[w.leg() - 1].bar + 1;
                if let Some(j) = (start..=i).find(|j| gone(*j)).filter(|_| gone(i)) { pen.text((j, if side > 0.0 { b.h[j] } else { b.l[j] }), "Breakout", look(5).0, 10, 1 | 16 | if side > 0.0 { 8 | 512 } else { 4 | 512 }); }
            }
        }
        let start = w.p[w.leg()];
        if s.yes(16) {
            let (color, width) = look(4);
            let open: Vec<&(f64, f64)> = next.goals.iter().filter(|g| (g.1 - last) * if next.up { 1.0 } else { -1.0 } > 0.0).collect();
            if let Some(g) = open.iter().find(|g| ***g == next.goals[1]).or(open.first()) {
                let (x, y) = (i + 9, s.round(g.1, true));
                pen.line((i, last), (x, y), color, width, 1);
                pen.text((x, y), &next.name, color, 12, 1 | 16 | if next.up { 8 } else { 4 });
            }
            for (r, y) in next.goals.iter().filter(|g| s.int(0) == 1 || **g == next.goals[1]) {
                let y = s.round(*y, true);
                pen.line((start.bar.max(i.saturating_sub(30)), y), (i + 12, y), color, 1, 2);
                pen.text((i + 2, y), &format!("{:.1}%  {}", r * 100.0, s.price(y)), color, 9, 0);
            }
            if s.int(0) == 1 {
                let (p, q) = (w.p[w.leg() - 1], w.p[w.leg()]);
                for r in [0.236, 0.382, 0.5, 0.618, 0.786, 0.886] { let y = s.round(q.y + (p.y - q.y) * r, true); pen.line((p.bar, y), (i + 3, y), look(3).0, 1, 2); pen.text((p.bar, y), &format!("{r:.3}  {}", s.price(y)), look(3).0, 8, 2); }
            }
        }
        if s.yes(14) {
            let (color, width) = look(5);
            let y = s.round(next.wrong, true);
            pen.line((start.bar.max(i.saturating_sub(40)), y), (i + 12, y), color, width, 0);
            pen.text((i + 2, y), &format!("Invalid {}", s.price(y)), color, 9, if y < last { 4 } else { 8 });
        }
        let kind = |w: &Wave| match w.form { Impulse => "impulse", Diagonal => "diagonal", Zigzag => "zigzag", Flat => "flat", Triangle => "triangle" };
        let side = |up: bool| if up { "Bullish" } else { "Bearish" };
        if let (Some((_, o)), true) = (&other, s.yes(17)) {
            let q = plan(degree, o);
            let y = s.round(q.goals[1].1, true);
            pen.line((i, last), (i + 9, y), look(6).0, 1, 2);
            pen.text((i + 9, y), &format!("alt {}", q.name), look(6).0, 9, 1 | if q.up { 8 } else { 4 });
        }
        if s.int(18) < 2 {
            let (color, size) = look(6);
            let line = |head: &str, w: &Wave, p: &Plan, part: f64| format!("{head}: {} {} ({} degree), wave {} {}{}\n   targets {} / {} / {}, invalid {} {}", side(w.up()), kind(w), names[degree].to_lowercase(), p.name, if p.up { "up" } else { "down" }, if s.int(18) == 0 { format!("  {:.0}%", 100.0 * part) } else { String::new() }, s.price(s.round(p.goals[0].1, true)), s.price(s.round(p.goals[1].1, true)), s.price(s.round(p.goals[2].1, true)), if p.wrong < last { "below" } else { "above" }, s.price(s.round(p.wrong, true)));
            let mut t = line("Primary", &w, &next, chance);
            if let (Some((_, o)), 0) = (&other, s.int(18)) { t += &format!("\n{}", line("Alternate", o, &plan(degree, o), 1.0 - chance)); }
            pen.put(AfDraw { kind: AF_TEXT_FIXED, bar1: (s.f(19) / 1.5).round() as i32, y1: s.f(20), color, background: 0x0c131d, width: size.clamp(6, 40), ..Default::default() }, &t);
        }
        pen.done();
        let now = (leg as f64 + if w.form.motive() { 10.0 } else { 20.0 }) * if next.up { 1.0 } else { -1.0 };
        if !s.sc.is_full_recalc() {
            if told[0] != 0.0 && told[0] != now && s.int(21) > 0 { s.sc.alert(&format!("Elliott waves: {} {}, wave {} {}", side(w.up()), kind(&w), next.name, if next.up { "up" } else { "down" }), s.int(21)); }
            if told[1] > 0.0 && told[2] == 0.0 && s.int(22) > 0 && if told[1] < b.o[i] { b.l[i] < told[1] } else { b.h[i] > told[1] } { told[2] = 1.0; s.sc.alert(&format!("Elliott waves: the scenario is invalid beyond {}", s.price(told[1])), s.int(22)); }
        }
        if told[0] != now || told[1] != next.wrong { told[2] = 0.0; }
        (told[0], told[1]) = (now, next.wrong);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn made(p: &[(usize, f64)], end: bool) -> Vec<Turn> {
        p.iter().enumerate().map(|(k, (bar, y))| Turn { bar: *bar, y: *y, high: if k > 0 { *y > p[k - 1].1 } else { *y > p[1].1 }, sure: end || k + 1 < p.len() }).collect()
    }
    const PERFECT: [(usize, f64); 11] = [(0, 100.0), (10, 110.0), (16, 103.8), (34, 120.0), (42, 113.8), (54, 124.0), (62, 114.8), (68, 119.4), (80, 110.0), (90, 120.0), (96, 113.8)];

    #[test]
    fn a_textbook_count() {
        let c = count(&made(&PERFECT, true));
        let w = &c[0].1;
        let seen: Vec<(Form, usize, usize)> = w.iter().map(|w| (w.form, w.p[0].bar, w.leg())).collect();
        assert_eq!(seen, [(Impulse, 0, 5), (Zigzag, 54, 3), (Impulse, 80, 2)], "{:?}", c[0]);
        assert_eq!((1..=5).map(|k| label(1, &w[0], k)).collect::<String>(), "12345");
        assert_eq!((1..=3).map(|k| label(0, &w[1], k)).collect::<String>(), "abc");
        let p = plan(2, &w[2]);
        assert!((p.name.as_str(), p.up, p.wrong) == ("(3)", true, 110.0) && (p.goals[1].1 - (113.8 + 16.18)).abs() < 1e-9, "{} {:?}", p.name, p.goals);
        let down: Vec<(usize, f64)> = PERFECT.iter().map(|(b, y)| (*b, 300.0 - y)).collect();
        assert_eq!(count(&made(&down, true))[0].1.iter().map(|w| (w.form, w.leg())).collect::<Vec<_>>(), [(Impulse, 5), (Zigzag, 3), (Impulse, 2)]);
    }
    #[test]
    fn rules_of_the_impulse() {
        let g = |y: [f64; 6]| grade(Impulse, &made(&y.iter().enumerate().map(|(k, y)| (k * 10, *y)).collect::<Vec<_>>(), true));
        assert!(g([100.0, 110.0, 103.8, 120.0, 113.8, 124.0]).unwrap() > 0.8);
        assert!(g([100.0, 110.0, 99.0, 120.0, 113.8, 124.0]).is_none());
        assert!(g([100.0, 110.0, 103.8, 120.0, 109.0, 124.0]).is_none());
        assert!(g([100.0, 110.0, 105.0, 111.0, 110.5, 124.0]).is_none());
    }
    #[test]
    fn a_running_leg_is_not_judged_by_its_length() {
        let t = made(&[(0, 100.0), (10, 110.0), (16, 103.8), (18, 106.0)], false);
        let c = count(&t);
        let w = c[0].1.last().unwrap();
        assert_eq!((w.leg(), plan(1, w).up), (3, true), "{w:?}");
        let c = channel(&Wave { form: Impulse, p: made(&PERFECT[..6], true) }).unwrap();
        assert!(((c[0][1].1 - c[0][0].1) - (c[1][1].1 - c[1][0].1)).abs() < 1e-9 && c[1][0].1 > c[0][0].1);
    }
}
