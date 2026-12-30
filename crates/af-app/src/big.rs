use crate::draw::{font, Geo};
use crate::model::{bigv, show, Sub};
use crate::prof::In;
use af_chart::bars::{Period, Series, Take};
use af_core::Nanos;
use af_ui::gfx::lerp;
use af_ui::{rect, Canvas, THEME};

pub const BIG: &str = "arcticfox.big_trades";

pub fn wants(i: &In, unit: f64) -> (u64, Nanos) {
    (if i.v(1) > 0.0 { (i.v(1) / unit - 1e-9).ceil().max(1.0) as u64 } else { u64::MAX }, (i.v(4).max(0.0) * 1e6) as Nanos)
}

pub fn calc(i: &In, s: &Series, unit: f64) -> Vec<(usize, Take)> {
    let side = i.pick(3);
    let mut v: Vec<(usize, Take)> = s.takes.iter().enumerate().flat_map(|(k, b)| b.iter().map(move |t| (k, *t))).filter(|t| side == 0 || t.1.buy == (side == 1)).collect();
    let mut min = wants(i, unit).0;
    if min == u64::MAX {
        let mut days: Vec<i32> = v.iter().map(|t| s.day[t.0]).collect();
        days.dedup();
        let n = (i.v(2).max(1.0) * days.len() as f64) as usize;
        let mut q: Vec<u64> = v.iter().map(|t| t.1.vol).collect();
        min = if n < q.len() { *q.select_nth_unstable_by(n, |a, b| b.cmp(a)).1 + 1 } else { 0 };
    }
    v.retain(|t| t.1.vol >= min);
    v
}
pub fn values(v: &[(usize, Take)], n: usize, unit: f64) -> std::collections::HashMap<u32, Vec<f64>> {
    let mut a = [vec![0.0; n], vec![0.0; n], vec![0.0; n]];
    for (k, t) in v {
        let x = t.vol as f64 * unit;
        a[!t.buy as usize][*k] += x;
        a[2][*k] += if t.buy { x } else { -x };
    }
    (3..).zip(a).collect()
}

pub struct Bubble {
    pub bar: usize,
    pub ts: Nanos,
    pub price: f64,
    pub span: Option<(f64, f64)>,
    pub size: f64,
    pub look: Sub,
    pub text: String,
    pub hint: Vec<String>,
}
pub struct Style {
    pub least: f32,
    pub most: f32,
    pub alpha: f32,
    pub sizes: usize,
    pub words: usize,
    pub moment: bool,
    pub extend: usize,
}
impl Style {
    pub fn read(i: &In) -> Style {
        let least = i.v(5).clamp(2.0, 400.0) as f32;
        Style { least, most: (i.v(6) as f32).clamp(least, 600.0), alpha: 1.0 - i.v(8).clamp(0.0, 95.0) as f32 / 100.0, sizes: i.pick(7), words: i.pick(9), moment: i.pick(10) == 1, extend: i.pick(13) }
    }
}

fn shown(g: &Geo, bar: usize, ts: Nanos) -> bool {
    if g.clock.is_some() { let x = g.tx(ts); x >= g.r.x as f32 && x < g.r.r() as f32 } else { bar >= g.first && bar < g.end }
}
fn bar_x(s: &Series, g: &Geo, k: usize) -> f32 {
    if g.clock.is_some() { s.bars.get(k).map_or(g.r.r() as f32, |q| g.tx(q.ts)) } else { g.x(k as f32) }
}
fn moment(g: &Geo, s: &Series, k: usize, ts: Nanos) -> f32 {
    let b = &s.bars[k];
    let len = match (s.period, s.bars.get(k + 1)) { (Period::Secs(x), _) if x < 86_400 => x * 1_000_000_000, (_, Some(n)) => n.ts - b.ts, _ => return g.x(k as f32) };
    g.x(k as f32) + (((ts - b.ts) as f64 / len.max(1) as f64).clamp(0.0, 1.0) as f32 - 0.5) * g.sp
}

pub fn bubbles(c: &mut impl crate::tools::Paint, g: &Geo, s: &Series, tick: f64, y: &Style, v: &[Bubble], mouse: Option<(i32, i32)>) {
    let f = font(g, 11);
    let seen = |b: &&Bubble| shown(g, b.bar, b.ts);
    let top = v.iter().filter(|b| y.sizes == 0 || seen(b)).map(|b| b.size).fold(0.0, f64::max);
    if top <= 0.0 { return; }
    let mut list: Vec<&Bubble> = v.iter().filter(|b| seen(b) || y.extend > 0 && b.bar < g.first).collect();
    list.sort_by(|a, b| b.size.total_cmp(&a.size));
    let mut under: Option<(f32, &Bubble, f32, f32)> = None;
    let mut said: Vec<af_ui::Rect> = vec![];
    for (rank, b) in list.into_iter().enumerate() {
        let (x, py) = (if g.clock.is_some() { g.tx(b.ts) } else if y.moment { moment(g, s, b.bar, b.ts) } else { g.x(b.bar as f32) }, g.y(b.price));
        let r = (if y.sizes == 2 { y.most } else { (y.most * (b.size / top).sqrt() as f32).max(y.least) }) * g.s / 2.0;
        let col = b.look.color;
        if y.extend > 0 {
            let p = b.price / tick;
            let back = (y.extend == 1).then(|| s.bars[b.bar + 1..].iter().position(|q| q.l as f64 <= p && q.h as f64 >= p)).flatten();
            let e = back.map_or(g.r.r() as f32, |k| bar_x(s, g, b.bar + 1 + k));
            if e > g.r.x as f32 && e > x { c.styled(x, py, e, py, g.s.max(1.0), b.look.line as u32, col, 0.7); }
        }
        if !seen(&b) || py < g.r.y as f32 - r || py > g.r.b() as f32 + r { continue; }
        if let Some((lo, hi)) = b.span.filter(|q| q.0 < q.1) { c.line(x, g.y(hi), x, g.y(lo), 2.0 * g.s, col, 0.9); }
        c.circle(x, py, r, 0.0, col, y.alpha);
        c.circle(x, py, r, (b.look.width as f32 * g.s).max(1.0), lerp(col, 0xffffff, 0.25), 0.95);
        if y.words > 0 && !b.text.is_empty() {
            let w = c.text_w(&b.text, f);
            let fits = (w as f32) < r * 1.8 && f.px as f32 * 1.1 < r * 1.8;
            let q = rect(if fits { x as i32 - w / 2 } else { (x + r) as i32 + 3 }, py as i32 - f.px * 3 / 5, w, f.px + 2);
            let free = !said.iter().any(|p| q.x < p.r() && p.x < q.r() && q.y < p.b() && p.y < q.b());
            if free && (fits || y.words == 2 || y.words == 3 && rank < 14) { c.text(q.x, q.y, &b.text, f, if fits { 0xffffff } else { lerp(col, 0xffffff, 0.35) }); said.push(q); }
        }
        if let Some((mx, my)) = mouse { let d = ((mx as f32 - x).powi(2) + (my as f32 - py).powi(2)).sqrt(); if d <= r.max(5.0 * g.s) { under = Some((r, b, x, py)); } }
    }
    let Some((r, b, x, py)) = under.filter(|u| !u.1.hint.is_empty()) else { return };
    let w = b.hint.iter().map(|t| c.text_w(t, f)).max().unwrap_or(0) + (16.0 * g.s) as i32;
    let row = f.px + (5.0 * g.s) as i32;
    let h = row * b.hint.len() as i32 + (8.0 * g.s) as i32;
    let left = if x as i32 + r as i32 + 8 + w < g.r.r() { x as i32 + r as i32 + 8 } else { x as i32 - r as i32 - 8 - w };
    let q = rect(left, (py as i32 - h / 2).clamp(g.r.y, (g.r.b() - h).max(g.r.y)), w, h);
    c.round(q, (5.0 * g.s) as i32, Some(THEME.raised), Some(b.look.color));
    for (n, t) in b.hint.iter().enumerate() { c.text(q.x + (8.0 * g.s) as i32, q.y + (4.0 * g.s) as i32 + n as i32 * row, t, f, if n == 0 { THEME.text } else { THEME.dim }); }
}

#[allow(clippy::too_many_arguments)]
pub fn draw(c: &mut impl crate::tools::Paint, g: &Geo, i: &In, v: &[(usize, Take)], s: &Series, tick: f64, fmt: usize, zone: usize, mouse: Option<(i32, i32)>) {
    let f = font(g, 11);
    if !s.is_empty() && s.takes.iter().all(Vec::is_empty) {
        c.text(g.r.x + (8.0 * g.s) as i32, g.r.b() - f.px * 2, "Big Trades: the data of this chart holds no single trades yet, only bars of a minute", f, THEME.warn);
        return;
    }
    let looks = [i.sg(1), i.sg(2)];
    let p = |x: f64| show(x * tick, fmt);
    let list: Vec<Bubble> = v.iter().filter(|t| looks[!t.1.buy as usize].style != 5).map(|(k, t)| {
        let l = t.ts.div_euclid(1_000_000_000) + af_chart::time::offset(zone, t.ts);
        let at = if i.pick(11) == 1 { t.px as f64 } else { t.avg };
        let seen = shown(g, *k, t.ts);
        Bubble {
            bar: *k, ts: t.ts, price: at * tick, span: i.yes(12).then_some((t.lo as f64 * tick, t.hi as f64 * tick)), size: t.vol as f64, look: looks[!t.buy as usize].clone(), text: if seen { bigv(t.vol as f64) } else { String::new() },
            hint: if !seen { vec![] } else { vec![
                format!("{} {}  at  {}", if t.buy { "Buy" } else { "Sell" }, bigv(t.vol as f64), if t.lo == t.hi { p(t.px as f64) } else { format!("{} - {}", p(if t.buy { t.lo } else { t.hi } as f64), p(if t.buy { t.hi } else { t.lo } as f64)) }),
                format!("{}.{:03}   {} trade{}", crate::draw::date_time(l), t.ts.rem_euclid(1_000_000_000) / 1_000_000, t.trades, if t.trades == 1 { "" } else { "s" }),
            ] },
        }
    }).collect();
    bubbles(c, g, s, tick, &Style::read(i), &list, mouse);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::StudySet;
    use af_chart::Opts;
    use af_core::Bar;

    fn series(takes: u64) -> Series {
        let mut s = Series::new(Period::Secs(60), Opts { takes: Some(takes), ..Default::default() });
        for d in 0..2i64 { for k in 0..600i64 { s.push(&Bar::tick((d * 86_400 + k * 10) * 1_000_000_000, 1000 + k % 7, (k % 100 + 1) as u32, k % 2 == 0)); } }
        s
    }
    fn study(set: &[(u32, f64)]) -> (crate::chart::Def, StudySet) {
        let d = crate::prof::def(BIG);
        let mut s = StudySet { inputs: d.inputs.iter().map(|i| i.def).collect(), subs: d.subs.iter().map(|s| s.3.clone()).collect(), ..Default::default() };
        for (no, v) in set { s.inputs[d.inputs.iter().position(|i| i.no == *no).unwrap()] = *v; }
        (d, s)
    }

    #[test]
    fn large_orders_are_chosen_by_volume_or_by_number() {
        let s = series(u64::MAX);
        let n = |set: &[(u32, f64)]| { let (d, q) = study(set); calc(&In { d: &d, s: &q }, &s, 1.0) };
        let v = n(&[(2, 12.0)]);
        assert_eq!((v.len(), v.iter().map(|t| t.1.vol).min()), (24, Some(99)));
        assert!(v.windows(2).all(|w| w[0].1.ts < w[1].1.ts));
        let v = n(&[(1, 91.0)]);
        assert_eq!((v.len(), v.iter().map(|t| t.1.vol).min()), (120, Some(91)));
        assert!(n(&[(1, 91.0), (3, 1.0)]).iter().all(|t| t.1.buy));
        let a = values(&n(&[(1, 91.0)]), s.len(), 0.5);
        let sum = |k: u32| a[&k].iter().sum::<f64>();
        assert_eq!((sum(3) + sum(4), sum(5)), (120.0 * 95.5 * 0.5, sum(3) - sum(4)));
    }
    #[test]
    fn the_smallest_volume_is_given_in_shown_units() {
        let (d, q) = study(&[(1, 0.5), (4, 20.0)]);
        assert_eq!(wants(&In { d: &d, s: &q }, 0.001), (500, 20_000_000));
        let (d, q) = study(&[]);
        assert_eq!(wants(&In { d: &d, s: &q }, 0.001), (u64::MAX, 0));
    }
    #[test]
    fn bubbles_are_drawn_where_the_orders_were() {
        let s = series(u64::MAX);
        let (d, q) = study(&[(1, 100.0), (5, 20.0), (6, 20.0)]);
        let i = In { d: &d, s: &q };
        let v = calc(&i, &s, 1.0);
        let mut c = Canvas::new(400, 200);
        let g = Geo { r: rect(0, 0, 400, 200), lo: 995.0, hi: 1012.0, log: false, inv: false, first: 0, end: 40, x0: 5.0, sp: 10.0, s: 1.0, back: 0, clock: None };
        draw(&mut c, &g, &i, &v, &s, 1.0, 0, 0, Some((400, 200)));
        let t = v[0].1;
        let (x, y) = (moment(&g, &s, v[0].0, t.ts) as usize, g.y(t.avg) as usize);
        assert!(c.pixels()[y * 400 + x] & 0xffffff != 0 && c.pixels()[(y + 30) * 400 + x] & 0xffffff == 0);
    }
}
