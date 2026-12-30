use crate::tab::*;
use af_sdk::sys::value_area;
use af_sdk::sys::{AfDraw, AfFill, AF_LINE};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

#[derive(Default, Clone)]
struct Grown {
    from: usize,
    end: usize,
    rows: BTreeMap<i64, f64>,
    letter: Option<(i64, i64, i64)>,
}
impl Grown {
    fn add(&mut self, s: &St, k: usize, step: f64, letters: Option<i64>) {
        let row = |p: f64| (p / step + 1e-6).floor() as i64;
        match letters {
            None => {
                let (v, t) = (s.sc.vap(k), s.tick());
                if v.is_empty() { *self.rows.entry(row(s.b.c[k])).or_default() += s.b.v[k]; }
                for l in v { *self.rows.entry(row(l.px as f64 * t)).or_default() += (l.bid + l.ask) as f64; }
            }
            Some(id) => {
                let (lo, hi) = (row(s.b.l[k]), row(s.b.h[k]));
                let old = self.letter.filter(|l| l.0 == id);
                let (lo, hi) = old.map_or((lo, hi), |l| (l.1.min(lo), l.2.max(hi)));
                for r in lo..=hi { if !old.is_some_and(|l| r >= l.1 && r <= l.2) { *self.rows.entry(r).or_default() += 1.0; } }
                self.letter = Some((id, lo, hi));
            }
        }
    }
    fn lines(&self, step: f64, part: f64, pair: bool) -> [f64; 3] {
        let (Some(a), Some(b)) = (self.rows.first_key_value(), self.rows.last_key_value()) else { return [f64::NAN; 3] };
        if b.0 - a.0 > 500_000 { return [f64::NAN; 3]; }
        let mut w = vec![0.0; (b.0 - a.0 + 1) as usize];
        for (r, q) in &self.rows { w[(r - a.0) as usize] = *q; }
        value_area(&w, part, pair).map_or([f64::NAN; 3], |(p, l, h)| [p, h, l].map(|k| (a.0 + k as i64) as f64 * step))
    }
}
thread_local! {
    static GROWN: RefCell<HashMap<usize, Grown>> = RefCell::new(HashMap::new());
}

fn value_lines(s: &St, tpo: bool) {
    let i = s.i;
    let (kind, len) = (s.int(2), s.n(3) as i32);
    let (split, only) = if tpo { (s.yes(11) && kind == 1 && len == 1, s.yes(14)) } else { (s.yes(9), s.yes(10)) };
    let id = |k: usize| {
        let p = match kind { 5 => s.b.day[k] as i64 * 100_000 + s.b.time[k] as i64 / len as i64, 6 => s.period(3, len * 3, k), u => s.period(u, len, k) };
        p * 2 + (split && s.in_session(k)) as i64
    };
    for k in 0..3 { s.set(k, f64::NAN); }
    let out = only && !s.in_session(i);
    let new = i == 0 || id(i) != id(i - 1);
    s.x(0)[i] = if new { i as f64 } else { s.x(0)[i - 1] };
    let from = s.x(0)[i] as usize;
    if out { return; }
    let step = s.tick() * s.n(1) as f64;
    let (part, pair, back) = if tpo { (s.f(7), s.yes(13), s.int(8)) } else { (s.f(6), false, s.int(8)) };
    let letter = |k: usize| tpo.then(|| {
        let m = s.n(5) as i64 * 60;
        let t = s.local(k);
        if s.int(12) == 2 { return t.div_euclid(1800.min(m.max(60))); }
        let open = if split && s.in_session(from) || only { s.sc.session().0 } else { s.sc.evening().unwrap_or(s.sc.session()).0 };
        let late = if (1..=4).contains(&kind) || kind == 7 { (s.b.time[from] - open).rem_euclid(86_400) as i64 } else { 0 };
        (t - s.local(from) + late).div_euclid(m)
    });
    let developing = s.yes(0);
    let last = s.sc.is_last_bar();
    let v = GROWN.with_borrow_mut(|m| {
        if m.len() > 200 { m.clear(); }
        let g = m.entry(s.o(0).as_ptr() as usize).or_default();
        if g.from != from || g.end > i { *g = Grown { from, end: from, ..Default::default() }; }
        while g.end < i { let k = g.end; if !(only && !s.in_session(k)) { g.add(s, k, step, letter(k)); } g.end += 1; }
        if !developing && !last && i + 1 < s.b.t.len() && id(i + 1) == id(i) { return None; }
        let mut now = g.clone();
        now.add(s, i, step, letter(i));
        Some(now.lines(step, part, pair))
    });
    if developing && back == 0 { if let Some(v) = v { for k in 0..3 { s.set(k, v[k]); } } return; }
    let Some(v) = v else { return };
    for k in 0..3 { s.x(k + 1)[from] = v[k]; }
    if tpo && s.yes(10) && !last { return; }
    let mut at = from;
    for _ in 0..back { match at.checked_sub(1) { Some(p) => at = s.x(0)[p] as usize, None => return } }
    for k in 0..3 { let q = s.x(k + 1)[at]; s.o(k)[from..=i].fill(q); }
}

fn trips(f: &[AfFill], point: f64) -> (Vec<(i64, f64)>, Vec<(i64, f64, f64, f64)>) {
    let (mut qty, mut avg, mut closed, mut own) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut done, mut at) = (vec![], vec![]);
    for x in f {
        let mut left = x.qty;
        if qty * left < 0.0 {
            let n = left.abs().min(qty.abs()) * qty.signum();
            let won = (x.price - avg) * n * point;
            (closed, own, qty, left) = (closed + won, own + won, qty - n, left + n);
            if qty.abs() < 1e-9 { done.push((x.time, own)); (qty, avg, own) = (0.0, 0.0, 0.0); }
        }
        if left.abs() > 1e-9 { avg = (avg * qty.abs() + x.price * left.abs()) / (qty.abs() + left.abs()); qty += left; }
        at.push((x.time, qty, avg, closed));
    }
    (done, at)
}
fn account(s: &St, what: usize) {
    if !s.sc.is_last_bar() { return; }
    let (f, b, o) = (s.sc.fills(), &s.b, s.o(0));
    let mut f: Vec<AfFill> = f.to_vec();
    f.sort_by_key(|x| x.time);
    let (done, at) = trips(&f, s.sc.point_value());
    let daily = what == 1 || matches!(what, 2..=4 | 7..=9) && s.yes(3);
    let (mut a, mut d) = (0, 0);
    let (mut start, mut q, mut seen) = (0.0, [0.0f64; 6], 0.0);
    let mut state = (0i64, 0.0, 0.0, 0.0);
    for k in 0..=s.i {
        let end = b.t.get(k + 1).copied().unwrap_or(i64::MAX);
        if daily && k > 0 && b.day[k] != b.day[k - 1] { (start, q, seen) = (state.3, [0.0; 6], 0.0); }
        while a < at.len() && at[a].0 < end { state = at[a]; if state.0 >= b.t[0] { seen += f[a].qty.abs(); } a += 1; }
        while d < done.len() && done[d].0 < end {
            let w = done[d].1;
            if w > 0.0 { q[0] += 1.0; } else if w < 0.0 { q[1] += 1.0; }
            q[2] += w;
            (q[3], q[4]) = (q[3].max(q[2]), q[4].min(q[2]));
            q[5] += 1.0;
            d += 1;
        }
        o[k] = match what { 0 => state.3, 1 => state.3 - start, 2 => q[1], 3 => q[2] - q[3], 4 => q[2] - q[4], 5 => if state.1 == 0.0 { f64::NAN } else { state.2 }, 6 => state.1, 7 => seen, 8 => q[5], _ => q[0] };
        if matches!(what, 3 | 4) && k > 0 && !(daily && b.day[k] != b.day[k - 1]) { o[k] = if what == 3 { o[k].min(o[k - 1]) } else { o[k].max(o[k - 1]) }; }
    }
}

studies! {
    alert_bar, "Color Bar Based On Alert Condition", 4, |s, i| {
        let o = s.o(0);
        s.sets(&[(0, f64::NAN), (1, f64::NAN), (2, was(s.o(2), i).max(0.0))]);
        let last = s.b.t.len();
        if i + s.n(1) < last { return; }
        let on = s.sc.condition(i) == Some(true);
        let base = match s.int(3) { 0 => 1.0, 1 => s.src(5)[i], _ => s.f(13) };
        let far = if s.int(7) == 1 { s.f(4) * s.tick() } else { base * s.f(4) / 100.0 };
        o[i] = if on { base + far } else if s.yes(2) { -1.0 } else if s.yes(11) { 0.0 } else { f64::NAN };
        s.o(2)[i] += on as i32 as f64;
        match s.int(9) {
            1 => s.rays(0, i, if on { o[i] } else { f64::NAN }, (1, false), false, ""),
            2 => if on { let (c, _, w) = s.sc.look(1); s.sc.line(i as i32 + 1, (i, o[i]), (i + 1, o[i]), c, w, true); },
            _ => {}
        }
    }
    alert_back, "Color Background Based On Alert Condition", 0, |s, i| {
        s.sets(&[(0, f64::NAN), (1, f64::NAN)]);
        if i + s.n(1) < s.b.t.len() || s.sc.condition(i) != Some(true) { return; }
        if s.yes(0) {
            let (color, _, width) = s.sc.look(0);
            s.sc.draw(AfDraw { id: i as i32 + 1, kind: AF_LINE, bar1: i as i32, bar2: i as i32, y1: -1e12, y2: 1e12, color, width, ..Default::default() }, "");
        } else { s.set(0, 1.0); }
    }
    vol_lines, "Volume Value Area Lines", 4, |s, _i| { value_lines(&s, false); }
    tpo_lines, "TPO Value Area Lines", 4, |s, _i| { value_lines(&s, true); }
    vol_paint, "Volume Distribution Paint Bar Study", 0, |s, i| {
        for k in 0..11 { s.set(k, f64::NAN); }
        let (v, t, b) = (s.sc.vap(i), s.tick(), &s.b);
        if (b.h[i] - b.l[i]) / t + 0.5 < s.f(0) - 1.0 || v.is_empty() { return; }
        let q = |l: &af_sdk::sys::AfLevel| (l.bid + l.ask) as f64;
        let all: f64 = v.iter().map(q).sum();
        if all <= 0.0 { return; }
        let at = |part: f64| {
            let (mut sum, want) = (0.0, (all as f32 * (part as f32 * 0.01)).floor() as f64);
            if want < 1.0 { return f64::NAN; }
            v.iter().find(|l| { sum += q(l); sum >= want }).map_or(b.h[i], |l| l.px as f64 * t)
        };
        let (upper, lower) = (at(s.f(2)), at(s.f(1)));
        let with = |p: f64, x: f64| if p.is_nan() { p } else { x };
        let mean = v.iter().map(|l| l.px as f64 * t * q(l)).sum::<f64>() / all;
        let top = v.iter().map(q).fold(0.0, f64::max);
        let mode = v.iter().find(|l| q(l) == top).map_or(b.c[i], |l| l.px as f64 * t);
        s.sets(&[(0, b.c[i]), (1, b.h[i]), (2, b.l[i]), (3, with(upper, b.h[i])), (4, upper), (5, lower), (6, with(lower, b.l[i])), (7, mean + t / 2.0), (8, mean - t / 2.0), (9, mode + t / 2.0), (10, mode - t / 2.0)]);
    }
    pl_closed, "Trading: Closed Profit/Loss", 0, |s, _i| { account(&s, 0); }
    pl_day, "Trading: Daily Profit/Loss", 0, |s, _i| { account(&s, 1); }
    pl_lost, "Trading: Losing Trades", 0, |s, _i| { account(&s, 2); }
    pl_down, "Trading: Maximum Drawdown", 0, |s, _i| { account(&s, 3); }
    pl_up, "Trading: Maximum Runup", 0, |s, _i| { account(&s, 4); }
    pl_price, "Trading: Position Average Price", 0, |s, _i| { account(&s, 5); }
    pl_pos, "Trading: Position Quantity", 0, |s, _i| { account(&s, 6); }
    pl_filled, "Trading: Total Quantity Filled", 0, |s, _i| { account(&s, 7); }
    pl_trades, "Trading: Total Trades", 0, |s, _i| { account(&s, 8); }
    pl_won, "Trading: Winning Trades", 0, |s, _i| { account(&s, 9); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trades_go_from_flat_to_flat() {
        let f = |time, price, qty| AfFill { time, price, qty };
        let (done, at) = trips(&[f(1, 10.0, 2.0), f(2, 12.0, -1.0), f(3, 9.0, -3.0), f(4, 8.0, 2.0)], 5.0);
        assert_eq!(done, [(3, 5.0), (4, 10.0)]);
        assert_eq!(at, [(1, 2.0, 10.0, 0.0), (2, 1.0, 10.0, 10.0), (3, -2.0, 9.0, 5.0), (4, 0.0, 0.0, 15.0)]);
    }
}
