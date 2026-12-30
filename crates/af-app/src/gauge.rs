use crate::chart::{Chart, Study, VISIBLE};
use crate::flow::Spot;
use crate::heat::{self, closed, hidden, is, partners, Cx, Engine, Extras, Mark, Own, Shape, SEC};
use crate::model::{big, bigv, show, Sub};
use crate::prof::In;
use af_chart::bars::Period;
use af_chart::heatmap::signals::{Signals, Slot, Sums};
use af_chart::heatmap::tape::{Kind, Profile};
use af_core::Nanos;
use af_ui::gfx::lerp;
use af_ui::{rect, Align, Font, Rect, Rgb, THEME};
use std::collections::BTreeMap;
use std::ops::Range;

enum Item {
    Line(Vec<(f32, f64)>, Sub),
    Bar(f32, f32, f64, f64, Rgb, f32),
    Dot(f32, f64, f32, Rgb),
}
type Words = Vec<(String, Rgb)>;

fn roll<const N: usize>(s: &Sums, r: Range<usize>, back: Nanos, pick: impl Fn(&Slot) -> [f64; N]) -> Vec<(i64, [f64; N])> {
    if r.is_empty() { return vec![]; }
    let w = (back / s.dt()).max(1);
    let mut a = s.v.partition_point(|q| q.n <= s.v[r.start].n - w);
    let (mut b, mut acc, mut out) = (a, [0.0; N], Vec::with_capacity(r.len()));
    for k in r {
        while b <= k { let p = pick(&s.v[b]); for j in 0..N { acc[j] += p[j]; } b += 1; }
        while s.v[a].n <= s.v[k].n - w { let p = pick(&s.v[a]); for j in 0..N { acc[j] -= p[j]; } a += 1; }
        out.push((s.v[k].n, acc));
    }
    out
}
fn ratio(a: f64, b: f64) -> f64 {
    if a + b > 0.0 { (b - a) / (a + b) } else { 0.0 }
}
fn strength(q: &[f64; 10], w: [f64; 4]) -> f64 {
    let p = [ratio(q[0], q[1]), ratio(q[3], q[2]), ratio(q[4], q[5]), { let (b, a) = (q[6] - q[8], q[7] - q[9]); let all = q[6] + q[7] + q[8] + q[9]; if all > 0.0 { (b - a) / all } else { 0.0 } }];
    let sum: f64 = w.iter().sum();
    if sum > 0.0 { p.iter().zip(w).map(|(p, w)| p * w).sum::<f64>() / sum * 100.0 } else { 0.0 }
}
fn parts(q: &Slot) -> [f64; 10] {
    let f = |x: u32| x as f64;
    [f(q.vol[0]), f(q.vol[1]), f(q.hold[0]), f(q.hold[1]), f(q.sweep[0]), f(q.sweep[1]), f(q.add[0]), f(q.add[1]), f(q.pull[0]), f(q.pull[1])]
}
fn weights(i: &In) -> [f64; 4] {
    [11, 12, 13, 14].map(|n| i.v(n).max(0.0))
}

fn place(s: &Study) -> Option<usize> {
    if heat::text(&s.def.id).is_some_and(|t| t.2) || s.def.id == crate::opt::SURFACE { return Some(s.set.region.max(2)); }
    (s.set.region > 1 && !s.def.native).then_some(s.set.region)
}
pub fn regions(ch: &Chart) -> Vec<usize> {
    if ch.set.hide_studies { return vec![]; }
    let mut v: Vec<usize> = ch.studies.iter().filter(|s| !s.set.hide).filter_map(place).collect();
    v.sort_unstable();
    v.dedup();
    v
}

fn plain(cx: &Cx, st: &Study, items: &mut Vec<Item>, words: &mut Words) {
    let (v, ch) = (cx.v, cx.ch);
    let b = &ch.s.bars;
    let n = b.len();
    if n == 0 { return; }
    let len = |k: usize| match ch.s.period { Period::Secs(x) => x * SEC, _ => b.get(k + 1).map_or(v.now, |q| q.ts) - b[k].ts };
    let first = b.partition_point(|q| q.ts < v.left).saturating_sub(2);
    let end = b.partition_point(|q| q.ts <= v.right);
    let x = |k: usize| v.x((b[k].ts + len(k)).min(if k + 1 == n { v.now.max(b[k].ts) } else { i64::MAX }));
    for (k, sb) in st.set.subs.iter().take(st.def.subs.len()).enumerate() {
        let a = st.arr(k);
        if let (true, Some(q)) = (sb.in_line && !matches!(sb.style, 5 | VISIBLE), a.get(..n.min(a.len())).and_then(|a| a.last()).filter(|q| q.is_finite())) { words.push((show(*q, crate::draw::fmt(ch, st)), sb.color)); }
        if matches!(sb.style, 4 | 5 | 18 | 21 | 22 | 53 | VISIBLE) { continue; }
        let sh = sb.shift as i64 + st.inst.as_ref().map_or(0, |z| z.shift(st.def.subs[k].0 as usize - 1)) as i64;
        let at = |i: usize| usize::try_from(i as i64 - sh).ok().and_then(|j| Some((j, *a.get(j)?))).filter(|q| q.1.is_finite());
        let col = |j: usize| st.paint(k, j).unwrap_or_else(|| match sb.auto { 1 if j > 0 => if a[j] >= a[j - 1] { sb.color } else { two(sb, cx) }, 2 => if a[j] >= 0.0 { sb.color } else { two(sb, cx) }, _ => sb.color });
        let wide = |i: usize| (x(i) - v.x(b[i].ts)).max(1.0);
        match sb.style {
            1 | 46 | 47 | 55 | 56 => for i in first..end { if let Some((j, q)) = at(i) { let w = wide(i) * if matches!(sb.style, 1 | 55) { 0.7 } else { 1.0 }; items.push(Item::Bar(x(i) - wide(i) / 2.0 - w / 2.0, w, 0.0, q, col(j), 0.85)); } },
            0 | 3 | 6 | 14..=17 | 26..=28 | 34 | 35 | 74 | 54 | 79 | 88 | 92 | 102 => {
                let mut run: Vec<(f32, f64)> = vec![];
                let mut c = 0;
                for i in first..=end {
                    let q = if i < end { at(i).filter(|q| sb.style != 26 || q.1 != 0.0) } else { None };
                    let Some((j, q)) = q else { if run.len() > 1 { items.push(Item::Line(std::mem::take(&mut run), Sub { color: c, ..sb.clone() })); } run.clear(); continue };
                    let new = col(j);
                    if new != c && run.len() > 0 { let l = *run.last().unwrap(); if run.len() > 1 { items.push(Item::Line(std::mem::take(&mut run), Sub { color: c, ..sb.clone() })); } run = vec![l]; }
                    c = new;
                    run.push((x(i), q));
                }
            }
            _ => for i in first..end { if let Some((j, q)) = at(i).filter(|q| q.1 != 0.0) { items.push(Item::Dot(x(i), q, (sb.width as f32 * 1.3 + 1.0) * v.s, col(j))); } },
        }
    }
}
fn two(b: &Sub, cx: &Cx) -> Rgb {
    if b.color2 != 0 { b.color2 } else { cx.ch.set.gfx.down }
}
fn paint(cx: &mut Cx, items: &[Item], y: &dyn Fn(f64) -> f32) {
    for q in items {
        match q {
            Item::Line(p, b) => { let v: Vec<(f32, f32)> = p.iter().map(|p| (p.0, y(p.1))).collect(); cx.path(&v, b, 0.95); }
            Item::Bar(x, w, a, b, c, o) => { let (a, b) = (y(*a), y(*b)); cx.gl.area(*x, a.min(b), (*w - 1.0).max(1.0), (a - b).abs().max(1.0), *c, *o); }
            Item::Dot(x, v, r, c) => cx.gl.disc(*x, y(*v), *r, 0.0, *c, 1.0),
        }
    }
}
pub fn overlay(cx: &mut Cx) {
    let (ch, tick, v) = (cx.ch, cx.ch.set.tick.max(1e-12), cx.v);
    if ch.set.hide_studies { return; }
    for st in ch.studies.iter().filter(|s| !s.set.hide && !s.def.native && s.set.region == 1) {
        let (mut items, mut words) = (vec![], vec![]);
        plain(cx, st, &mut items, &mut words);
        paint(cx, &items, &|q| v.y(q / tick));
    }
}

pub fn below(ex: &mut Extras, cx: &mut Cx, region: usize, r: Rect, scale: Rect) -> Vec<(usize, Rect)> {
    let (ch, v, s) = (cx.ch, cx.v, cx.v.s);
    let back = cx.back;
    cx.gl.fill(r, back, 1.0);
    let mut still = false;
    let (mut items, mut names, mut span): (Vec<Item>, Vec<(usize, Words)>, Option<(f64, f64)>) = (vec![], vec![], None);
    for (n, st) in ch.studies.iter().enumerate().filter(|(_, s)| !s.set.hide && place(s) == Some(region)) {
        let name = st.name();
        let mut words = vec![(name.strip_prefix("Heatmap: ").unwrap_or(&name).to_string(), THEME.dim)];
        let i = st.ins();
        match is(&st.def.id) {
            None if st.def.native => {
                let (m, f) = (crate::opt::mesh(&i, &st.out.gex.show, r, s, ch.set.format), cx.num());
                let old = cx.gl.clip(r);
                for (p, c) in &m.areas { cx.gl.poly(p, *c, 0.94); for k in 0..4 { let (a, b) = (p[k], p[(k + 1) % 4]); cx.gl.line(a.0, a.1, b.0, b.1, 1.0, 0x0b1118, 0.35); } }
                for (a, b, c, w) in &m.lines { cx.gl.line(a.0, a.1, b.0, b.1, w * s, *c, 0.95); }
                for (x, y, t, al) in &m.words { let w = cx.gl.text_w(t, f); cx.gl.text(*x as i32 - w * *al as i32 / 2, *y as i32 - f.px * 3 / 5, t, f, pale(THEME.dim)); }
                cx.gl.clip(old);
                still = true;
            }
            None => plain(cx, st, &mut items, &mut words),
            Some("correlation") => {
                let own = ex.own.entry(st.set.id).or_default();
                relate(cx, &i, own);
                span = Some((-1.0, 1.0));
                let b = i.raw(1);
                let p: Vec<(f32, f64)> = own.series.iter().filter(|q| q.1.is_finite() && q.0 >= v.left - 60 * SEC && q.0 <= v.right).map(|q| (v.x(q.0), q.1)).collect();
                words[0].0 += &format!(" with {}", partners("correlation", &i, &ch.set.symbol).join(" "));
                if let Some(q) = own.series.back().filter(|q| q.1.is_finite()) { words.push((format!("{:.2}", q.1), b.color)); }
                items.push(Item::Line(p, b));
            }
            Some(name) if name.starts_with("bm_") => {
                let Some(r) = ex.bm.get(&st.set.id) else { continue };
                if !r.on_price_scale() {
                    for (k, (name, series)) in r.series.iter().enumerate() {
                        let mut b = i.raw(1).clone();
                        b.color = heat::engine_color(&i, k);
                        b.width = 1.5;
                        let from = series.partition_point(|p| p.0 < v.left).saturating_sub(1);
                        let mut shown: Vec<(f32, f64)> = series.range(from..).take_while(|p| p.0 <= v.right).map(|p| (v.x(p.0), p.1)).collect();
                        if let Some(last) = series.back().filter(|p| p.0 < r.now) { shown.push((v.x(r.now.min(v.right)), last.1)); }
                        let each = (shown.len() as f32 / (v.r.w as f32 / 2.0).max(1.0)).ceil().max(1.0) as usize;
                        let p: Vec<(f32, f64)> = shown.chunks(each).filter_map(|c| c.last().copied()).collect();
                        if let Some(last) = series.back() { words.push((format!("{name} {}", big(last.1)), b.color)); }
                        items.push(Item::Line(p, b));
                    }
                }
            }
            Some(name) => {
                let Some(e) = ex.engine(st.set.id) else { continue };
                span = area(cx, name, &i, e, &mut items, &mut words).or(span);
            }
        }
        names.push((n, words));
    }
    let (lo, hi) = span.unwrap_or_else(|| {
        let mut m = (f64::MAX, f64::MIN);
        let mut add = |x: f32, q: f64| if q.is_finite() && x >= r.x as f32 - 40.0 && x <= r.r() as f32 + 1.0 { m = (m.0.min(q), m.1.max(q)); };
        for q in &items { match q { Item::Line(p, _) => p.iter().for_each(|p| add(p.0, p.1)), Item::Bar(x, w, a, b, ..) => { add(x + w, *a); add(x + w, *b); } Item::Dot(x, q, ..) => add(*x, *q) } }
        if m.0 > m.1 { (0.0, 1.0) } else { let d = ((m.1 - m.0) * 0.06).max(m.1.abs() * 1e-6 + 1e-9); (m.0 - d, m.1 + d) }
    });
    let head = cx.px(17.0);
    let g = rect(r.x, r.y + head.min(r.h / 3), r.w, r.h - head.min(r.h / 3) - 3);
    let y = move |q: f64| g.b() as f32 - ((q - lo) / (hi - lo).max(1e-12)) as f32 * g.h as f32;
    let old = cx.gl.clip(r);
    if lo < 0.0 && hi > 0.0 { cx.gl.area(r.x as f32, y(0.0), r.w as f32, 1.0, 0xffffff, 0.16); }
    paint(cx, &items, &y);
    if !ch.set.hide_drawings && !still {
        let geo = crate::draw::Geo { r: g, lo, hi, log: false, inv: false, first: 0, end: 0, x0: 0.0, sp: 0.0, s, back, clock: Some((v.right, v.npp)) };
        for d in ch.drawings.iter().filter(|d| ch.shows(d) && d.region == region) { crate::tools::draw(&mut *cx.gl, ch, &geo, None, d, false); }
    }
    if v.now <= v.right && !still { cx.gl.area(v.x(v.now), r.y as f32, s.max(1.0), r.h as f32, 0xffffff, 0.16); }
    if let Some((mx, _)) = cx.at.filter(|p| p.0 >= r.x && p.0 < r.r() && !still) { cx.gl.area(mx as f32, r.y as f32, 1.0, r.h as f32, 0xffffff, 0.30); }
    let (f, mut places, mut x) = (cx.small(), vec![], r.x + cx.px(6.0));
    for (n, words) in names {
        let x0 = x;
        for (t, c) in words { x += cx.gl.text(x, r.y + cx.px(1.0), &t, f, pale(c)) + cx.px(8.0); }
        places.push((n, rect(x0 - 3, r.y, x - x0 + 3 * head, head)));
        x += cx.px(10.0);
    }
    cx.gl.clip(scale);
    cx.gl.fill(scale, back, 1.0);
    let num = cx.num();
    let wide = (hi - lo).abs();
    let text = |q: f64| if span.is_some() || wide < 20.0 { format!("{q:.*}", if wide <= 2.5 { 2 } else { 0 }) } else { big(q) };
    let near = |q: f64| (y(q) - y(0.0)).abs() < 14.0 * s;
    for q in if still && items.is_empty() || scale.h < cx.px(16.0) { vec![] } else if lo < 0.0 && hi > 0.0 && !near(lo) && !near(hi) { vec![hi, 0.0, lo] } else { vec![hi, lo] } {
        let yy = (y(q) as i32).clamp(scale.y + cx.px(8.0), scale.b() - cx.px(8.0));
        cx.gl.text_in(rect(scale.x + cx.px(8.0), yy - cx.px(8.0), scale.w - cx.px(10.0), cx.px(16.0)), &text(q), num, pale(THEME.dim), Align::Left);
    }
    cx.gl.clip(old);
    places
}
impl Extras {
    pub fn engine(&mut self, id: u32) -> Option<&mut Engine> {
        let k = *self.by.get(&id)?;
        self.engines.get_mut(k)
    }
}

fn area(cx: &Cx, name: &str, i: &In, e: &mut Engine, items: &mut Vec<Item>, words: &mut Words) -> Option<(f64, f64)> {
    let v = cx.v;
    let unit = cx.unit();
    let k = e.sum(v.stretch(if name == "cvd" { 2.0 } else { 3.0 }));
    let (sig, s) = (&e.sig, &e.sums[k]);
    let dt = s.dt();
    let r = s.between(v.left, v.right);
    let w = (dt as f64 / v.npp) as f32;
    let (x, end) = (|n: i64| v.x(n * dt), |n: i64| v.x((n + 1) * dt).min(v.x(v.now).max(v.x(n * dt))));
    let back = (i.v(31).max(0.25) * 1e9) as Nanos;
    let line = |b: Sub, p: Vec<(f32, f64)>| Item::Line(p, b);
    let mut last = |b: &Sub, t: String| words.push((t, b.color));
    match name {
        "strength" => {
            let (up, down, w4) = (i.raw(1), i.raw(2), weights(i));
            let p: Vec<(i64, f64)> = roll(s, r, back, parts).into_iter().map(|(n, q)| (n, strength(&q, w4))).collect();
            if let Some(q) = p.last() { last(if q.1 >= 0.0 { &up } else { &down }, format!("{:+.0}", q.1)); }
            if i.pick(15) == 1 {
                for q in p.windows(2) { items.push(line(if q[1].1 >= 0.0 { up.clone() } else { down.clone() }, vec![(end(q[0].0), q[0].1), (end(q[1].0), q[1].1)])); }
            } else { items.extend(p.into_iter().map(|(n, q)| Item::Bar(x(n), w, 0.0, q, if q >= 0.0 { up.color } else { down.color }, 0.35 + 0.6 * (q.abs() / 100.0).min(1.0) as f32))); }
            Some((-100.0, 100.0))
        }
        "imbalance" => {
            let (a, b) = (i.raw(1), i.raw(2));
            let book: Vec<(f32, f64)> = s.v.range(r.clone()).map(|q| (end(q.n), ratio(q.rest[1] as f64, q.rest[0] as f64) * 100.0)).collect();
            let vol: Vec<(f32, f64)> = roll(s, r.clone(), back, |q| [q.vol[0] as f64, q.vol[1] as f64]).into_iter().map(|(n, q)| (end(n), ratio(q[0], q[1]) * 100.0)).collect();
            for (b, p, t) in [(&a, &book, "book"), (&b, &vol, "volume")] { if let Some(q) = p.last() { last(b, format!("{t} {:+.0}%", q.1)); } }
            if a.style == 0 { items.push(line(a, book)); }
            if b.style == 0 { items.push(line(b, vol)); }
            Some((-100.0, 100.0))
        }
        "cvd" => {
            let from = match i.pick(32) { 0 => r.start, 1 => { let t = heat::session(cx.ch).unwrap_or(0); s.v.partition_point(|q| (q.n + 1) * dt <= t) } _ => 0 };
            let a = from.min(r.end);
            let base = if i.pick(32) >= 2 { Default::default() } else { s.before(a) };
            let at = |k: usize| -> [f64; 4] { let t = s.upto(k).minus(&base); t.d.map(|x| x as f64 * unit) };
            let mut p = [vec![], vec![], vec![], vec![]];
            for k in a.max(r.start)..r.end { for (p, y) in p.iter_mut().zip(at(k)) { p.push((end(s.v[k].n), y)); } }
            let sum = if r.end > a { at(r.end - 1) } else { [0.0; 4] };
            for (k, p) in p.into_iter().enumerate() {
                let b = i.raw(k as u32 + 1);
                if b.style != 0 { continue; }
                let t = match k { 0 => String::new(), 1 => format!("< {} ", bigv(sig.set.small as f64)), 2 => String::new(), _ => format!("\u{2265} {} ", bigv(sig.set.large as f64)) };
                last(&b, format!("{t}{}{}", if sum[k] > 0.0 { "+" } else { "" }, big(sum[k])));
                items.push(line(b, p));
            }
            for (no, ice) in [(5, false), (6, true)] {
                let b = i.raw(no);
                if b.style != 0 { continue; }
                let mut sum = 0i64;
                let mut p = vec![];
                for k in a.min(r.end)..r.end {
                    let q = &s.v[k];
                    let x = if ice { q.ice } else { q.stop };
                    sum += x[1] as i64 - x[0] as i64;
                    if k >= r.start { p.push((end(q.n), sum as f64 * unit)); }
                }
                last(&b, format!("{} {}{}", if ice { "icebergs" } else { "stops" }, if sum > 0 { "+" } else { "" }, big(sum as f64 * unit)));
                items.push(line(b, p));
            }
            None
        }
        "liquidity" => {
            let (a, b) = (i.raw(1), i.raw(2));
            if i.pick(33) == 2 {
                for (b, k) in [(a, 0), (b, 1)] {
                    let p: Vec<(f32, f64)> = s.v.range(r.clone()).map(|q| (end(q.n), q.rest[k] as f64 * unit)).collect();
                    if let Some(q) = p.last() { last(&b, big(q.1)); }
                    items.push(line(b, p));
                }
                return None;
            }
            let q = roll(s, r, back, |q| [q.add[0], q.pull[0], q.add[1], q.pull[1]].map(|x| x as f64 * unit));
            if let Some((_, q)) = q.last() { last(&a, format!("{:+}", (q[0] - q[1]).round())); last(&b, format!("{:+}", (q[2] - q[3]).round())); }
            let h = w / 2.0;
            for (n, q) in q {
                if i.pick(33) == 0 {
                    items.push(Item::Bar(x(n), h, 0.0, q[0] - q[1], a.color, 0.85));
                    items.push(Item::Bar(x(n) + h, h, 0.0, q[3] - q[2], b.color, 0.85));
                } else {
                    for (k, c, dx) in [(0, a.color, 0.0), (2, b.color, h)] { items.push(Item::Bar(x(n) + dx, h, 0.0, q[k], c, 0.9)); items.push(Item::Bar(x(n) + dx, h, 0.0, -q[k + 1], c, 0.45)); }
                }
            }
            None
        }
        "stops_icebergs_bars" => {
            let mut m = BTreeMap::<i64, [f64; 4]>::new();
            for d in hidden(&cx.hub.tape, sig, i.pick(7), i.pick(8), v.left - dt, v.right) { m.entry(d.ts.div_euclid(dt)).or_default()[(d.kind == Kind::Iceberg) as usize * 2 + !d.buy as usize] += d.qty as f64 * unit; }
            let c = [1, 2, 3, 4].map(|n| i.raw(n));
            let sum = m.values().fold([0.0; 4], |a, q| std::array::from_fn(|k| a[k] + q[k]));
            for (k, t) in ["stops", "", "icebergs", ""].iter().enumerate() { if i.pick(7) == 0 || (k < 2) == (i.pick(7) == 1) { last(&c[k], format!("{t} {}", big(sum[k])).trim().into()); } }
            for (n, q) in m {
                items.push(Item::Bar(x(n), w, 0.0, q[0], c[0].color, 0.95));
                items.push(Item::Bar(x(n), w, q[0], q[0] + q[2], c[2].color, 0.95));
                items.push(Item::Bar(x(n), w, 0.0, -q[1], c[1].color, 0.95));
                items.push(Item::Bar(x(n), w, -q[1], -q[1] - q[3], c[3].color, 0.95));
            }
            None
        }
        _ => None,
    }
}


fn correlate(a: &[f64], b: &[f64], n: usize) -> Vec<f64> {
    let d = |v: &[f64], k: usize| if k == 0 || !(a[k] - a[k - 1] + b[k] - b[k - 1]).is_finite() { 0.0 } else { v[k] - v[k - 1] };
    let mut s = [0.0f64; 5];
    (0..a.len().min(b.len())).map(|k| {
        let mut put = |k: usize, sign: f64| { let (x, y) = (d(a, k), d(b, k)); for (s, q) in s.iter_mut().zip([x, y, x * x, y * y, x * y]) { *s += q * sign; } };
        put(k, 1.0);
        if k >= n { put(k - n, -1.0); }
        let m = (k + 1).min(n) as f64;
        let (vx, vy) = (s[2] - s[0] * s[0] / m, s[3] - s[1] * s[1] / m);
        if k + 1 < n.min(10) || vx <= 1e-12 || vy <= 1e-12 { f64::NAN } else { ((s[4] - s[0] * s[1] / m) / (vx * vy).sqrt()).clamp(-1.0, 1.0) }
    }).collect()
}
fn relate(cx: &Cx, i: &In, own: &mut Own) {
    if !own.due(1000) { return; }
    own.series.clear();
    let Some(h) = partners("correlation", i, &cx.ch.set.symbol).first().and_then(|s| cx.hubs.get(s)) else { return };
    let (a, b) = (&cx.hub.tape.deals, &h.tape.deals);
    let (Some(x), Some(y)) = (a.front(), b.front()) else { return };
    let step = (i.v(86).max(0.25) * 1e9) as Nanos;
    let n = ((i.v(85).max(0.1) * 60e9) as Nanos / step).max(3) as usize;
    let end = cx.v.now.div_euclid(step);
    let start = (x.ts.max(y.ts).div_euclid(step) + 1).max(end - 20_000);
    let (mut j, mut k) = (0, 0);
    let (mut p, mut q, mut t) = (vec![], vec![], vec![]);
    for m in start..=end {
        let at = m * step;
        while a.get(j + 1).is_some_and(|d| d.ts <= at) { j += 1; }
        while b.get(k + 1).is_some_and(|d| d.ts <= at) { k += 1; }
        let fresh = |d: &af_chart::heatmap::tape::Deal| if at - d.ts > (4 * step).max(120 * SEC) { f64::NAN } else { d.px as f64 };
        t.push(at);
        p.push(fresh(&a[j]));
        q.push(fresh(&b[k]));
    }
    own.series = correlate(&p, &q, n).into_iter().zip(t).zip(q).map(|((c, t), q)| (t, c, q)).collect();
}
pub fn partner(cx: &mut Cx, i: &In, own: &mut Own) {
    relate(cx, i, own);
    let v = cx.v;
    let seen: Vec<(Nanos, f64, f64)> = own.series.iter().filter(|q| q.0 >= v.left && q.0 <= v.right && q.2.is_finite()).copied().collect();
    if seen.len() < 5 { return; }
    let own_px: Vec<f64> = seen.iter().filter_map(|q| cx.hub.tape.price_at(q.0).map(|p| p as f64)).collect();
    let fit = |v: &[f64]| { let m = v.iter().sum::<f64>() / v.len().max(1) as f64; (m, (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len().max(1) as f64).sqrt()) };
    let ((m1, d1), (m2, d2)) = (fit(&own_px), fit(&seen.iter().map(|q| q.2).collect::<Vec<_>>()));
    if d2 <= 0.0 || own_px.is_empty() { return; }
    let k = d1 / d2 * if seen.iter().filter(|q| q.1.is_finite()).map(|q| q.1).sum::<f64>() < 0.0 { -1.0 } else { 1.0 };
    let b = i.raw(2);
    let step = seen.windows(2).map(|w| w[1].0 - w[0].0).min().unwrap_or(1);
    for part in seen.chunk_by(|a, b| b.0 - a.0 <= step) { let pts: Vec<(f32, f32)> = part.iter().map(|q| (v.x(q.0), v.y(m1 + (q.2 - m2) * k))).collect(); cx.path(&pts, &b, 0.9); }
}


pub fn table(cx: &mut Cx, corner: usize, title: &str, cols: &[f32], rows: &[Vec<(String, Rgb)>]) {
    let (f, h) = (cx.num(), cx.px(16.0));
    let w: Vec<i32> = cols.iter().map(|c| cx.px(*c)).collect();
    let r = cx.panel(corner, w.iter().sum::<i32>() + cx.px(16.0), rows.len() as i32 * h + cx.px(6.0), title);
    for (n, row) in rows.iter().enumerate() {
        let mut x = r.x + cx.px(8.0);
        for (k, ((t, c), w)) in row.iter().zip(&w).enumerate() {
            cx.gl.text_in(rect(x, r.y + n as i32 * h, *w, h), t, f, *c, if k == 0 { Align::Left } else { Align::Right });
            x += w;
        }
    }
}
const DIM: Rgb = 0x8a9ab4;
const TEXT: Rgb = 0xdbe6f5;

pub fn lots(cx: &mut Cx, i: &In, e: &mut Engine, own: &mut Own) {
    let (min, side) = (heat::large(cx, i, e, own), i.pick(22));
    let c = [i.raw(2).color, i.raw(1).color];
    let zone = cx.ch.s.opts.sess.zone;
    let rows: Vec<Vec<(String, Rgb)>> = e.sig.hits.iter().rev().filter(|h| h.vol as f64 >= min && (side == 0 || h.buy == (side == 1))).take(i.v(5).clamp(1.0, 40.0) as usize).map(|h| {
        let t = (h.ts.div_euclid(SEC) + af_chart::time::offset(zone, h.ts)).rem_euclid(86_400);
        vec![(format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60), DIM), (cx.price(h.last as f64), TEXT), (bigv(h.vol as f64), c[h.buy as usize])]
    }).collect();
    if !rows.is_empty() { table(cx, i.pick(30), &format!("Large lots from {}", bigv(min)), &[58.0, 66.0, 50.0], &rows); }
}

pub fn pulse(cx: &mut Cx, i: &In, e: &mut Engine) {
    let v = cx.v;
    let back = (i.v(31).max(1.0) * 1e9) as Nanos;
    let slots = &e.sig.slots;
    let sum = |t0: Nanos| { let mut q = Slot::default(); for s in slots.range(slots.partition_point(|s| s.n * 250_000_000 < t0)..) { q.join(s); } q };
    let (q, all) = (sum(v.now - back), sum(v.now - 600 * SEC));
    let ice: [u32; 2] = hidden(&cx.hub.tape, &e.sig, 2, 0, v.now - back, v.now).iter().fold([0; 2], |mut a, d| { a[d.buy as usize] += d.qty; a });
    let long = e.hours() * 3600.0;
    let speed = (q.total() as f64 / (back as f64 / 1e9)) / (all.total() as f64 / long.min(600.0)).max(1e-9);
    let rows = [
        ("Traded", q.vol[0], q.vol[1]), ("Sweeps", q.sweep[0], q.sweep[1]), ("Held", q.hold[1], q.hold[0]), ("Stops", q.stop[0], q.stop[1]), ("Icebergs", ice[0], ice[1]),
        ("Added", q.add[1], q.add[0]), ("Pulled", q.pull[0], q.pull[1]), ("Book", q.rest[1], q.rest[0]),
    ];
    let (up, down) = (i.raw(1).color, i.raw(2).color);
    let (f, h, label, half) = (cx.num(), cx.px(17.0), cx.px(56.0), cx.px(74.0));
    let r = cx.panel(i.pick(30), label + 2 * half + cx.px(20.0), (rows.len() as i32 + 2) * h + cx.px(8.0), &format!("Market pulse, {}", heat::age(back)));
    let (x0, mid) = (r.x + cx.px(8.0), r.x + cx.px(12.0) + label + half);
    let bar = |cx: &mut Cx, y: i32, sell: f64, buy: f64, a: f32| {
        cx.gl.area((mid - half) as f32, y as f32 + 2.0, 2.0 * half as f32, h as f32 - 4.0, 0xffffff, 0.05);
        cx.gl.area(mid as f32 - (sell * half as f64) as f32, y as f32 + 2.0, (sell * half as f64) as f32, h as f32 - 4.0, down, a);
        cx.gl.area(mid as f32, y as f32 + 2.0, (buy * half as f64) as f32, h as f32 - 4.0, up, a);
        cx.gl.area(mid as f32, y as f32 + 1.0, 1.0, h as f32 - 2.0, 0xffffff, 0.35);
    };
    let st = strength(&parts(&q), [40.0, 20.0, 20.0, 20.0]) / 100.0;
    cx.gl.text(x0, r.y + cx.px(1.0), "Strength", f, TEXT);
    bar(cx, r.y, (-st).max(0.0), st.max(0.0), 0.95);
    for (k, (t, sell, buy)) in rows.iter().enumerate() {
        let y = r.y + (k as i32 + 1) * h;
        let (a, b) = (*sell as f64, *buy as f64);
        cx.gl.text(x0, y + cx.px(1.0), t, f, DIM);
        bar(cx, y, a / (a + b).max(1.0), b / (a + b).max(1.0), 0.45);
        cx.gl.text_in(rect(mid - half + 3, y, half, h), &bigv(a), f, TEXT, Align::Left);
        cx.gl.text_in(rect(mid, y, half - 3, h), &bigv(b), f, TEXT, Align::Right);
    }
    let y = r.y + (rows.len() as i32 + 1) * h;
    cx.gl.text(x0, y + cx.px(1.0), "Speed", f, DIM);
    cx.gl.area((mid - half) as f32, y as f32 + 2.0, 2.0 * half as f32, h as f32 - 4.0, 0xffffff, 0.05);
    cx.gl.area((mid - half) as f32, y as f32 + 2.0, ((speed / 4.0).min(1.0) * 2.0 * half as f64) as f32, h as f32 - 4.0, 0xffd166, 0.6);
    cx.gl.text_in(rect(mid - half, y, 2 * half, h), &format!("{speed:.1} x usual"), f, TEXT, Align::Center);
}

pub fn arbitrage(cx: &mut Cx, i: &In) {
    let own = crate::multi::home(&cx.ch.set.symbol);
    let list: Vec<(String, f64, f64)> = std::iter::once(own.clone()).chain(partners("arbitrage", i, &own)).filter_map(|s| { let h = cx.hubs.get(&s)?; Some((s, h.bid()?.0 as f64 * h.tick, h.ask()?.0 as f64 * h.tick)) }).collect();
    let Some(me) = list.first().filter(|l| l.0 == own).map(|l| (l.1 + l.2) / 2.0) else { return };
    let (fmt, up, down) = (cx.ch.set.format, i.raw(1).color, i.raw(2).color);
    let pct = |x: f64| (format!("{:+.3}%", x * 100.0), if x >= 0.0 { up } else { down });
    let mut rows = vec![vec![("Symbol".to_string(), DIM), ("Bid".into(), DIM), ("Ask".into(), DIM), ("From here".into(), DIM)]];
    rows.extend(list.iter().map(|(s, b, a)| vec![(s.clone(), TEXT), (show(*b, fmt), up), (show(*a, fmt), down), pct(((a + b) / 2.0 - me) / me)]));
    if let (Some(buy), Some(sell)) = (list.iter().min_by(|a, b| a.2.total_cmp(&b.2)), list.iter().max_by(|a, b| a.1.total_cmp(&b.1))) {
        let gain = (sell.1 - buy.2) / buy.2;
        let place = |s: &str| s.rsplit('-').next().unwrap_or(s).to_string();
        rows.push(vec![(format!("Buy {}, sell {}", place(&buy.0), place(&sell.0)), DIM), (String::new(), DIM), (pct(gain).0, TEXT), pct(gain - 2.0 * i.v(91).max(0.0) / 100.0)]);
    }
    table(cx, i.pick(30), "Prices of exchanges", &[172.0, 74.0, 74.0, 70.0], &rows);
}

pub fn liquidated(cx: &mut Cx, i: &In) {
    let v = closed(cx, i, cx.v.left, cx.v.right);
    let sum = |buy: bool| v.iter().filter(|d| d.0.buy == buy).fold((0, 0.0, 0.0f64), |a, d| (a.0 + 1, a.1 + d.2, a.2.max(d.2)));
    let row = |t: &str, q: (i32, f64, f64), c: Rgb| vec![(t.to_string(), DIM), (q.0.to_string(), TEXT), (format!("${}", big(q.1)), c), (format!("${}", big(q.2)), TEXT)];
    let rows = [vec![(String::new(), DIM), ("Number".into(), DIM), ("Sum".into(), DIM), ("Largest".into(), DIM)], row("Longs closed", sum(false), i.raw(2).color), row("Shorts closed", sum(true), i.raw(1).color)];
    let live = partners("liquidations", i, &cx.ch.set.symbol).iter().filter(|s| cx.hubs.get(*s).is_some_and(|h| h.live)).count();
    table(cx, i.pick(30), &format!("Liquidations in view, {live} exchanges"), &[88.0, 50.0, 62.0, 62.0], &rows);
}

pub fn profit(cx: &mut Cx, i: &In) {
    let sym = cx.ch.trade_symbol();
    let (up, down) = (i.raw(1).color, i.raw(2).color);
    let money = |x: f64| (format!("{x:+.2}"), if x >= 0.0 { up } else { down });
    let p = cx.tr.position(&sym);
    let line = |t: &str, v: (String, Rgb)| vec![(t.to_string(), DIM), v];
    let mut rows = vec![
        line("Position", p.filter(|p| p.net_qty != 0).map_or(("flat".into(), TEXT), |p| (format!("{:+} @ {}", p.net_qty, cx.price(p.avg_px)), if p.net_qty > 0 { up } else { down }))),
        line("Open", money(p.map_or(0.0, |p| p.open_pnl))),
        line("Closed", money(p.map_or(0.0, |p| p.closed_pnl))),
        line("All symbols", money(cx.tr.day_pl())),
        line("Fills", (cx.tr.fills.iter().filter(|f| f.sym == sym).count().to_string(), TEXT)),
    ];
    if let Some(r) = p.filter(|p| p.net_qty != 0).and_then(|p| cx.tr.working(&sym).filter(|o| (o.req.side == af_core::Side::Sell) == (p.net_qty > 0)).filter_map(|o| match o.req.kind { af_core::OrderKind::Stop(s) => Some((s as f64 - p.avg_px) * p.net_qty as f64 * cx.ch.set.tick_value), _ => None }).reduce(f64::min)) { rows.push(line("At the stop", money(r))); }
    table(cx, i.pick(30), "P&L, simulated", &[74.0, 104.0], &rows);
}

pub fn pale(c: Rgb) -> Rgb {
    if THEME.light() && (c == THEME.dim || c == THEME.text) { 0xb4c0d2 } else { c }
}

pub const BUTTONS: [(u32, &str); 8] = [(1, "Buy Market"), (2, "Sell Market"), (3, "Buy Bid"), (4, "Sell Ask"), (7, "Break Even"), (8, "Reverse"), (5, "Flatten"), (6, "Cancel All")];
pub fn execution(cx: &mut Cx, i: &In, id: u32) {
    let (up, down, f) = (i.raw(1).color, i.raw(2).color, cx.small());
    let (w, h, gap) = (cx.px(98.0), cx.px(23.0), cx.px(4.0));
    let r = cx.panel(i.pick(30), 2 * w + gap + cx.px(16.0), 6 * (h + gap) + cx.px(4.0), "Execution, simulated");
    let x = r.x + cx.px(8.0);
    let button = |cx: &mut Cx, b: Rect, t: &str, c: Rgb, on: bool, what: u32| {
        let hot = cx.at.is_some_and(|p| b.has(p.0, p.1));
        cx.gl.fill(b, lerp(0x0b1220, c, if hot { 0.5 } else if on { 0.34 } else { 0.14 }), 1.0);
        cx.gl.frame(b, c, if hot { 1.0 } else { 0.5 });
        cx.gl.text_in(b, t, f, if on || hot { 0xffffff } else { TEXT }, Align::Center);
        cx.spots.push((b, Spot::Press(id, what)));
    };
    let grey = 0x6f82a3;
    let q = cx.px(24.0);
    button(cx, rect(x, r.y, q, h), "-", grey, false, 9);
    cx.gl.text_in(rect(x + q, r.y, w - 2 * q, h), &format!("{}", i.v(93)), f, TEXT, Align::Center);
    button(cx, rect(x + w - q, r.y, q, h), "+", grey, false, 10);
    button(cx, rect(x + w + gap, r.y, w, h), if i.yes(95) { "Brackets On" } else { "Brackets Off" }, 0xffd166, i.yes(95), 11);
    for (k, (what, t)) in BUTTONS.iter().enumerate() {
        let (col, row) = (k as i32 % 2, k as i32 / 2 + 1);
        button(cx, rect(x + col * (w + gap), r.y + row * (h + gap), w, h), t, match what { 1 | 3 => up, 2 | 4 => down, _ => grey }, false, *what);
    }
    let t: Vec<String> = brackets(i.text(94), i.v(93) as u32).iter().map(|b| format!("{} x {}/{}", b.2, b.0, b.1)).collect();
    let t = if i.yes(95) { t.join("   ") } else { "No target and no stop".into() };
    cx.gl.text_in(rect(x, r.y + 5 * (h + gap), 2 * w + gap, h), &t, f, DIM, Align::Center);
}
pub fn brackets(t: &str, qty: u32) -> Vec<(i64, i64, u32)> {
    let v: Vec<(i64, i64, f64)> = t.split(';').filter_map(|p| {
        let p = p.to_lowercase();
        let (a, n) = p.split_once('x').map_or((p.as_str(), 1.0), |(a, n)| (a, n.trim().parse().unwrap_or(1.0)));
        let (x, y) = a.split_once('/')?;
        Some((x.trim().parse().ok()?, y.trim().parse().ok()?, f64::max(n, 0.0)))
    }).collect();
    let sum: f64 = v.iter().map(|b| b.2).sum();
    if sum <= 0.0 { return vec![]; }
    let mut out: Vec<(i64, i64, u32)> = v.iter().map(|b| (b.0, b.1, (qty as f64 * b.2 / sum + 1e-9) as u32)).collect();
    let left = qty - out.iter().map(|b| b.2).sum::<u32>().min(qty);
    for k in 0..left as usize { let n = out.len(); out[k % n].2 += 1; }
    out.retain(|b| b.2 > 0);
    out
}


#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sign {
    pub t: Nanos,
    pub p: i32,
    pub up: bool,
    pub kind: usize,
    pub after: Option<f64>,
}
const KINDS: [&str; 4] = ["Absorption", "Exhaustion", "Momentum", "Book flip"];
fn find(s: &Sums, sig: &Signals, on: [bool; 4], later: Nanos) -> Vec<Sign> {
    const BACK: usize = 24;
    let v: Vec<&Slot> = s.v.iter().filter(|q| q.open != 0).collect();
    let dt = s.dt();
    let mut out: Vec<Sign> = vec![];
    let put = |out: &mut Vec<Sign>, t: Nanos, p: i32, up: bool, kind: usize| if !out.iter().rev().take(12).any(|o| o.kind == kind && o.up == up && t - o.t < 6 * dt) { out.push(Sign { t, p, up, kind, after: None }); };
    if on[0] {
        let mut q: Vec<u32> = sig.stands.iter().map(|x| x.vol).collect();
        if !q.is_empty() {
            let hours = v.first().zip(v.last()).map_or(1.0, |(a, b)| (b.n - a.n + 1) as f64 * dt as f64 / 3.6e12);
            let k = ((hours * 12.0) as usize).min(q.len() - 1);
            let min = *q.select_nth_unstable_by(k, |a, b| b.cmp(a)).1;
            for x in sig.stands.iter().filter(|x| x.vol >= min.max(2)) { put(&mut out, x.seen, x.px, x.bid, 0); }
        }
    }
    let lean = |q: &Slot| ratio(q.rest[1] as f64, q.rest[0] as f64);
    for k in BACK..v.len() {
        let (q, old) = (v[k], &v[k - BACK..k]);
        if q.n - old[0].n > 4 * BACK as i64 { continue; }
        let t = (q.n + 1) * dt;
        let mean = |f: &dyn Fn(&Slot) -> f64| old.iter().map(|q| f(q)).sum::<f64>() / BACK as f64;
        let vol = mean(&|q| q.total() as f64);
        if on[1] {
            if q.high > old.iter().map(|o| o.high).max().unwrap() && (q.vol[1] as f64) < 0.4 * mean(&|q| q.vol[1] as f64) { put(&mut out, t, q.high, false, 1); }
            if q.low < old.iter().map(|o| o.low).min().unwrap() && (q.vol[0] as f64) < 0.4 * mean(&|q| q.vol[0] as f64) { put(&mut out, t, q.low, true, 1); }
        }
        if on[2] && q.total() as f64 > 2.0 * vol {
            let (d, w, b) = (ratio(q.vol[0] as f64, q.vol[1] as f64), ratio(q.sweep[0] as f64, q.sweep[1] as f64), lean(q));
            if d.abs() > 0.5 && w * d.signum() > 0.5 && b * d.signum() > 0.1 { put(&mut out, t, q.close, d > 0.0, 2); }
        }
        if on[3] {
            let was = old[BACK - 6..].iter().map(|q| lean(q)).sum::<f64>() / 6.0;
            let is = (lean(q) + lean(old[BACK - 1])) / 2.0;
            if was.abs() > 0.25 && is * was.signum() < -0.25 { put(&mut out, t, q.close, is > 0.0, 3); }
        }
    }
    out.sort_by_key(|o| o.t);
    let close = |t: Nanos| v.get(v.partition_point(|q| (q.n + 1) * dt <= t).checked_sub(1)?).map(|q| q.close);
    let end = v.last().map_or(0, |q| (q.n + 1) * dt);
    for o in &mut out { if o.t + later <= end { if let (Some(a), Some(b)) = (close(o.t), close(o.t + later)) { o.after = Some((b - a) as f64 * if o.up { 1.0 } else { -1.0 }); } } }
    out
}
pub fn signals(cx: &mut Cx, i: &In, e: &mut Engine, own: &mut Own, out: &mut Vec<(String, String, usize)>) {
    let v = cx.v;
    if own.due(1000) { let k = e.sum((i.v(31).clamp(0.25, 3600.0) * 4.0) as i64); own.signs = find(&e.sums[k], &e.sig, [78, 79, 80, 81].map(|n| i.yes(n)), (i.v(83).max(1.0) * 1e9) as Nanos); }
    let look = [i.raw(2), i.raw(1)];
    let far = 16.0 * v.s as f64 / v.ppt;
    let m: Vec<Mark> = own.signs.iter().filter(|q| q.t >= v.left && q.t <= v.right).map(|q| Mark { t: q.t, p: q.p as f64 + if q.up { -far } else { far }, q: 1.0, look: look[q.up as usize].clone(), shape: if q.up { Shape::Up } else { Shape::Down }, text: KINDS[q.kind][..1].into(), end: None }).collect();
    heat::marks(cx, m, 15.0, true);
    let new = own.signs.last().map(|q| (q.t, format!("{} {} at {}", KINDS[q.kind], if q.up { "up" } else { "down" }, cx.price(q.p as f64))));
    own.tell(i, v.now, new, out);
}
pub fn record(cx: &mut Cx, i: &In, own: &Own) {
    let mut rows = vec![vec![(String::new(), DIM), ("Number".to_string(), DIM), ("Right".into(), DIM), ("Ticks".into(), DIM)]];
    for (k, t) in KINDS.iter().enumerate() {
        let v: Vec<f64> = own.signs.iter().filter(|s| s.kind == k).filter_map(|s| s.after).collect();
        if v.is_empty() { continue; }
        let (n, avg) = (v.len() as f64, v.iter().sum::<f64>() / v.len() as f64);
        rows.push(vec![(t.to_string(), TEXT), (v.len().to_string(), TEXT), (format!("{:.0}%", v.iter().filter(|x| **x > 0.0).count() as f64 / n * 100.0), TEXT), (format!("{avg:+.1}"), if avg >= 0.0 { i.raw(1).color } else { i.raw(2).color })]);
    }
    table(cx, i.pick(30), &format!("{} s after the signals, without costs", i.v(83)), &[84.0, 50.0, 46.0, 48.0], &rows);
}


fn kinds(i: &In) -> Vec<usize> {
    [(0, 50), (1, 51), (2, 52), (3, 53), (4, 54)].into_iter().filter(|k| i.yes(k.1)).flat_map(|k| match k.0 { 0 => vec![0, 1], 1 => vec![2, 3], 2 => vec![4], 3 => vec![5], _ => vec![6, 7] }).collect()
}
pub fn wide(ch: &Chart) -> f32 {
    if ch.set.hide_studies { return 0.0; }
    ch.studies.iter().filter(|s| !s.set.hide && is(&s.def.id) == Some("dom")).map(|s| { let i = s.ins(); kinds(&i).len() as f32 * i.v(55).clamp(20.0, 200.0) as f32 }).sum()
}
pub fn dom(ex: &mut Extras, cx: &mut Cx, r: Rect, rows: (i32, i32), cell: &dyn Fn(i32) -> (f32, f32)) {
    let ch = cx.ch;
    let (v, group) = (cx.v, cx.v.group);
    let mut x = r.x;
    for st in ch.studies.iter().filter(|s| !s.set.hide && is(&s.def.id) == Some("dom")) {
        let i = st.ins();
        let own = ex.own.entry(st.set.id).or_default();
        let from = match i.pick(32) { 0 => v.left, 1 => heat::session(ch).unwrap_or(v.left), 2 => 0, _ => v.now - (i.v(56).max(0.1) * 60e9) as Nanos };
        if own.prof.as_ref().is_none_or(|p| p.group != group) { own.prof = Some(Profile::new(group)); }
        own.prof.as_mut().unwrap().run(&cx.hub.tape, from, if i.pick(32) == 0 { v.right } else { v.now + SEC });
        if own.due(400) { own.book = cx.hub.tape.book_at(v.now - (i.v(57).max(1.0) * 1e9) as Nanos); }
        let join = |m: &mut dyn Iterator<Item = (i32, u32)>| { let mut o = BTreeMap::<i32, f64>::new(); for (p, q) in m { let g = p.div_euclid(group); if g >= rows.0 && g <= rows.1 { *o.entry(g).or_default() += q as f64; } } o };
        let now = [&cx.hub.bids, &cx.hub.asks].map(|b| join(&mut b.iter().map(|(p, q)| (*p as i32, *q))));
        let old = [0, 1].map(|k| join(&mut own.book[k].iter().map(|(p, q)| (*p, *q))));
        let change = |k: usize| { let mut o = now[k].clone(); for (g, q) in &old[k] { *o.entry(*g).or_default() -= q; } o.retain(|_, q| *q != 0.0); o };
        let traded = &own.prof.as_ref().unwrap().rows;
        let part = |f: &dyn Fn(&[u64; 2]) -> f64| traded.range(rows.0..=rows.1).map(|(g, q)| (*g, f(q))).collect::<BTreeMap<i32, f64>>();
        let (up, down) = (i.raw(1).color, i.raw(2).color);
        let w = cx.px(i.v(55).clamp(20.0, 200.0) as f32);
        for k in kinds(&i) {
            let (title, data, c): (&str, BTreeMap<i32, f64>, [Rgb; 2]) = match k {
                0 => ("Bids", now[0].clone(), [up; 2]),
                1 => ("Asks", now[1].clone(), [down; 2]),
                2 => ("Sold", part(&|q| q[0] as f64), [down; 2]),
                3 => ("Bought", part(&|q| q[1] as f64), [up; 2]),
                4 => ("Delta", part(&|q| q[1] as f64 - q[0] as f64), [up, down]),
                5 => ("Volume", part(&|q| (q[0] + q[1]) as f64), [0x4f7cff; 2]),
                6 => ("Bids +/-", change(0), [up, down]),
                _ => ("Asks +/-", change(1), [up, down]),
            };
            let b = rect(x, r.y, w, r.h);
            x += w;
            let was = cx.gl.clip(b);
            let back = cx.back;
            cx.gl.fill(b, back, 1.0);
            cx.gl.area(b.x as f32, b.y as f32, 1.0, b.h as f32, 0xffffff, 0.10);
            let top = data.values().fold(1.0f64, |m, q| m.max(q.abs()));
            for (g, q) in &data {
                let (y, h) = cell(*g);
                let c = c[(*q < 0.0) as usize];
                cx.gl.area(b.x as f32 + 1.0, y, (q.abs() / top) as f32 * (w - 3) as f32, (h - 1.0).max(1.0), c, 0.42);
                if h >= 8.5 * v.s && *q != 0.0 {
                    let f = Font { face: "Bahnschrift", px: ((h * 0.82) as i32).clamp(cx.px(8.0), cx.px(12.0)), weight: 400 };
                    cx.gl.text_in(rect(b.x + 2, y as i32, w - cx.px(5.0), h as i32), &format!("{}{}", if matches!(k, 4 | 6 | 7) && *q > 0.0 { "+" } else { "" }, bigv(*q)), f, TEXT, Align::Right);
                }
            }
            let head = rect(b.x, b.y, w, cx.px(17.0));
            let f = cx.small();
            cx.gl.fill(head, THEME.panel, 1.0);
            cx.gl.text_in(rect(head.x + cx.px(4.0), head.y, w - cx.px(6.0), head.h), title, f, THEME.dim, Align::Left);
            cx.gl.clip(was);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_chart::heatmap::signals::Setup;
    use af_chart::heatmap::tape::{Deal, Tape};
    use std::time::Duration;

    fn engine(v: &[(i64, i32, u32, bool)]) -> Engine {
        let mut t = Tape::default();
        for (ms, px, qty, buy) in v { t.deal(Deal { ts: ms * 1_000_000, px: *px, qty: *qty, buy: *buy }); }
        let mut e = Engine { sig: Signals::new(Setup::default(), 0, &t), sums: vec![] };
        assert!(e.sig.run(&t, 1_000_000 * SEC, Duration::from_secs(5)));
        e
    }

    #[test]
    fn sums_over_the_last_seconds() {
        let mut e = engine(&[(0, 100, 1, true), (1000, 100, 2, true), (2000, 100, 4, false), (9000, 100, 8, true)]);
        let k = e.sum(4);
        let s = &e.sums[k];
        assert_eq!(roll(s, 0..s.v.len(), 2 * SEC, |q| [q.vol[0] as f64, q.vol[1] as f64]), [(0, [0.0, 1.0]), (1, [0.0, 3.0]), (2, [4.0, 2.0]), (9, [0.0, 8.0])]);
        assert_eq!(roll(s, 2..3, 2 * SEC, |q| [q.total() as f64]), [(2, [6.0])]);
        assert!(roll(s, 1..1, SEC, |_| [0.0]).is_empty());
    }

    #[test]
    fn strength_lies_between_both_sides() {
        let w = [40.0, 20.0, 20.0, 20.0];
        assert_eq!(strength(&[0.0; 10], w), 0.0);
        assert_eq!(strength(&[0.0, 5.0, 3.0, 0.0, 0.0, 2.0, 9.0, 0.0, 0.0, 0.0], w), 100.0);
        assert_eq!(strength(&[5.0, 0.0, 0.0, 0.0, 0.0, 0.0, 9.0, 0.0, 0.0, 0.0], w), -20.0);
    }

    #[test]
    fn prices_that_move_together_correlate() {
        let a: Vec<f64> = (0..60).map(|k| ((k * k) % 17) as f64).collect();
        let (b, c): (Vec<f64>, Vec<f64>) = (a.iter().map(|x| 5.0 + 3.0 * x).collect(), a.iter().map(|x| -x).collect());
        let (p, q) = (correlate(&a, &b, 20), correlate(&a, &c, 20));
        assert!(p[2].is_nan() && (p[59] - 1.0).abs() < 1e-9 && (q[59] + 1.0).abs() < 1e-9);
        assert!(correlate(&[1.0; 30], &a[..30], 10)[29].is_nan());
        let mut d = b.clone();
        for x in &mut d[..30] { *x -= 5000.0; }
        d[29] = f64::NAN;
        assert!((correlate(&a, &d, 40)[59] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn brackets_share_the_quantity() {
        assert_eq!(brackets("8/6", 3), [(8, 6, 3)]);
        assert_eq!(brackets("8/6; 16/6 x 2; 30/8", 5), [(8, 6, 2), (16, 6, 2), (30, 8, 1)]);
        assert_eq!(brackets("8/6; 16/6", 1), [(8, 6, 1)]);
        assert!(brackets("", 4).is_empty() && brackets("8", 4).is_empty());
    }

    #[test]
    fn a_new_high_without_buyers_is_exhaustion() {
        let mut v: Vec<(i64, i32, u32, bool)> = (0..30).map(|k| (k * 5000, 100 + (k % 3) as i32, 40, k % 2 == 0)).collect();
        v.push((150_000, 104, 2, true));
        v.extend((31..50).map(|k| (k * 5000, 104 - (k - 30) as i32, 30, false)));
        let mut e = engine(&v);
        let k = e.sum(20);
        let s = find(&e.sums[k], &e.sig, [false, true, false, false], 30 * SEC);
        assert_eq!(s.iter().map(|s| (s.p, s.up, s.kind, s.after)).collect::<Vec<_>>(), [(104, false, 1, Some(6.0))]);
        assert!(find(&e.sums[k], &e.sig, [false; 4], 30 * SEC).is_empty());
    }
}
