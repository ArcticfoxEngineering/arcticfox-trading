use crate::chart::{Chart, Def, Study, VISIBLE};
use crate::draw::Geo;
use crate::model::{bigv, show, vol, StudySet};
use crate::prof::{def, In};
use af_chart::bars::{Lvl, Series};
use af_ui::{rect, Canvas, Font, Rect, Rgb};

pub const NB: &str = "arcticfox.numbers_bars";
pub const COLORS: [(u32, u32, u32); 3] = [(1, 0x5b6b82, 0), (2, 0xffc83d, 0), (3, 0x3b9dff, 0xff9d4d)];

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Cell {
    bid: f64,
    ask: f64,
    n: f64,
}
impl Cell {
    fn vol(&self) -> f64 {
        self.bid + self.ask
    }
    fn diff(&self) -> f64 {
        self.ask - self.bid
    }
}
#[derive(Default)]
struct Rows {
    lo: i64,
    v: Vec<Cell>,
}
impl Rows {
    fn new(v: &[Lvl], low: i64, high: i64, step: i64) -> Rows {
        let (lo, hi) = (low.div_euclid(step), high.div_euclid(step));
        let mut r = Rows { lo, v: vec![Cell::default(); (hi - lo + 1).clamp(0, 5000) as usize] };
        for l in v { if let Some(c) = usize::try_from(l.px as i64 / step - lo).ok().and_then(|k| r.v.get_mut(k)) { *c = Cell { bid: l.bid as f64, ask: l.ask as f64, n: l.n as f64 }; } }
        r
    }
    fn pair(&self, k: usize) -> Option<f64> {
        Some(self.v.get(k + 1)?.ask - self.v[k].bid)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Peak {
    vol: f64,
    n: f64,
    bid: f64,
    ask: f64,
    plus: f64,
    minus: f64,
    low: f64,
    high: f64,
}
impl Peak {
    const NONE: Peak = Peak { vol: 0.0, n: 0.0, bid: 0.0, ask: 0.0, plus: 0.0, minus: 0.0, low: f64::MAX, high: f64::MIN };
    fn of(r: &Rows) -> Peak {
        let mut p = r.v.iter().fold(Peak::NONE, |p, c| Peak { vol: p.vol.max(c.vol()), n: p.n.max(c.n), bid: p.bid.max(c.bid), ask: p.ask.max(c.ask), plus: p.plus.max(c.diff()), minus: p.minus.max(-c.diff()), ..p });
        for d in (0..r.v.len()).filter_map(|k| r.pair(k)) { (p.low, p.high) = (p.low.min(d), p.high.max(d)); }
        p
    }
    fn join(self, o: Peak) -> Peak {
        Peak { vol: self.vol.max(o.vol), n: self.n.max(o.n), bid: self.bid.max(o.bid), ask: self.ask.max(o.ask), plus: self.plus.max(o.plus), minus: self.minus.max(o.minus), low: self.low.min(o.low), high: self.high.max(o.high) }
    }
}
type Shade = Option<(bool, usize)>;

struct Rule<'a> {
    rows: &'a Rows,
    peak: Peak,
    rising: bool,
    last: i64,
    part: [f64; 3],
    whole: [f64; 3],
    least: f64,
    zero: bool,
}
impl Rule<'_> {
    fn part(&self, v: f64) -> usize {
        self.part.iter().filter(|t| v >= **t).count()
    }
    fn size(&self, v: f64) -> usize {
        self.whole.iter().filter(|t| v >= **t).count()
    }
    fn of(a: f64, b: f64) -> f64 {
        if b > 0.0 { a / b } else if a > 0.0 { f64::INFINITY } else { 0.0 }
    }
    fn met(&self, k: usize) -> [(f64, Option<f64>); 2] {
        let c = self.rows.v[k];
        [(c.bid, self.rows.v.get(k + 1).map(|c| c.ask)), (c.ask, k.checked_sub(1).map(|k| self.rows.v[k].bid))]
    }
    fn times(&self, (own, other): (f64, Option<f64>), text: bool) -> Option<f64> {
        if own < self.least { return None; }
        match other {
            Some(o) if o > 0.0 => Some(own / o),
            _ if self.zero => Some(own),
            Some(_) if text && own > 0.0 => Some(f64::INFINITY),
            _ => None,
        }
    }
    fn ahead(&self, k: usize, text: bool) -> [Option<(f64, f64, f64)>; 2] {
        self.met(k).map(|m| self.times(m, text).filter(|_| m.0 > m.1.unwrap_or(0.0)).map(|t| (t, m.0, m.1.unwrap_or(0.0))))
    }
    fn stronger<T: Copy>(v: [Option<T>; 2], by: impl Fn(T) -> f64) -> Option<(bool, T)> {
        match v { [Some(b), Some(a)] => Some(if by(a) >= by(b) { (true, a) } else { (false, b) }), [Some(b), None] => Some((false, b)), [None, Some(a)] => Some((true, a)), _ => None }
    }
    fn diagonal(&self, method: usize, (t, own, met): (f64, f64, f64)) -> usize {
        match method { 7 => self.part(t), 8 => self.part(own / (own + met)), 9 => self.size(own - met), _ => self.size(own) }
    }
    fn whole(&self, method: usize, k: usize) -> Shade {
        let (c, p) = (self.rows.v[k], &self.peak);
        let (big, up) = (c.bid.max(c.ask), c.ask >= c.bid);
        Some(match method {
            1 => (self.rising, self.part(Self::of(c.vol(), p.vol))),
            2 => (self.rising, self.part(Self::of(c.n, p.n))),
            3 => if c.ask > c.bid { (true, self.part(Self::of(c.ask, p.ask))) } else { (false, self.part(Self::of(c.bid, p.bid))) },
            4 => (up, self.part(Self::of(big, c.vol()))),
            5 => (self.rows.lo + k as i64 > self.last, 3),
            6 => (up, self.part(Self::of(big, c.bid.min(c.ask)))),
            7 | 8 | 9 | 20 => { let (up, m) = Self::stronger(self.ahead(k, false), |m| m.0)?; (up, self.diagonal(method, m)) }
            10 => {
                let v = [self.rows.pair(k), k.checked_sub(1).and_then(|k| self.rows.pair(k))].into_iter().flatten().fold(f64::MIN, f64::max);
                if v == f64::MIN || p.high <= p.low { return None; }
                (v >= 0.0, self.part((v - p.low) / (p.high - p.low)))
            }
            11 => (self.rising, self.size(c.vol())),
            12 => (self.rising, self.size(c.n)),
            13 => (c.ask > c.bid, self.size(big)),
            14 => (up, self.size(c.diff().abs())),
            15 => (up, self.size(big)),
            16 => { let [b, a] = self.met(k).map(|m| self.times(m, false)); let (up, t) = Self::stronger([b, a], |t| t)?; (up, self.part(t)) }
            17 => (up, self.part(if up { Self::of(c.ask, p.ask) } else { Self::of(c.bid, p.bid) })),
            18 => (up, self.size(c.vol())),
            19 => (up, self.part(if c.diff() == 0.0 { 0.0 } else { Self::of(c.diff().abs(), if up { p.plus } else { p.minus }) })),
            _ => return None,
        })
    }
    fn halves(&self, method: usize, k: usize, text: bool, both: bool) -> [Shade; 2] {
        let (c, p) = (self.rows.v[k], &self.peak);
        let v = match method {
            0 => return [None; 2],
            1 | 2 | 5 | 10..=12 => { let w = self.whole(method, k); [w, w] }
            7..=9 | 20 if !both => { let [b, a] = self.ahead(k, text); [b.map(|m| (false, self.diagonal(method, m))), a.map(|m| (true, self.diagonal(method, m)))] }
            15 => [Some((false, self.size(c.bid))), Some((true, self.size(c.ask)))],
            7 | 16 => { let [b, a] = self.met(k).map(|m| self.times(m, text)); [b.map(|t| (false, self.part(t))), a.map(|t| (true, self.part(t)))] }
            17 => [Some((false, self.part(Self::of(c.bid, p.bid)))), Some((true, self.part(Self::of(c.ask, p.ask))))],
            _ => match self.whole(method, k) { Some((false, r)) => [Some((false, r)), None], Some((true, r)) => [None, Some((true, r))], None => [None; 2] },
        };
        if both { [v[0].or(Some((false, 0))), v[1].or(Some((true, 0)))] } else { v }
    }
}
fn limits(t: &str, def: [f64; 3]) -> [f64; 3] {
    let v: Vec<f64> = t.split([',', ' ', ';']).filter_map(|x| x.trim().trim_end_matches('%').parse().ok()).collect();
    if v.len() < 3 { def } else { [v[0], v[1], v[2]] }
}
struct Col {
    no: usize,
    text: usize,
    back: usize,
    method: usize,
    ink: usize,
    colors: u32,
    part: [f64; 3],
    whole: [f64; 3],
}
fn columns(i: &In, pull: bool) -> Vec<Col> {
    (0..3u32).map(|k| {
        let first = if pull { 52 + 4 * k } else { 16 + 12 * k };
        Col { no: k as usize + 1, text: i.pick(first), back: i.pick(first + 1), method: i.pick(first + 2), ink: i.pick(first + 3), colors: 20 + 12 * k, part: limits(i.text(91 + k), [0.25, 0.5, 0.75]), whole: limits(i.text(112 + k), [100.0, 200.0, 300.0]) }
    }).filter(|c| c.text > 0 || c.method > 0).collect()
}
fn shade(i: &In, first: u32, (up, range): (bool, usize)) -> Rgb {
    i.v(first + if up { 3 - range as u32 } else { 4 + range as u32 }) as Rgb
}
fn worth(kind: usize, text: usize, r: &Rows, k: usize) -> [Option<f64>; 2] {
    let c = r.v[k];
    let kind = if kind > 0 { kind } else { match text { 1 | 7 => 5, 3 => 6, 4 => 4, 6 => 7, _ => 1 } };
    match kind { 2 => [Some(c.bid), None], 3 => [Some(c.ask), None], 4 => [Some(c.bid), Some(c.ask)], 5 => [Some(c.diff()), None], 6 => [Some(c.n), None], 7 => [Some((r.lo + k as i64) as f64), None], _ => [Some(c.vol()), None] }
}
fn poc(r: &Rows) -> Option<usize> {
    (0..r.v.len()).filter(|k| r.v[*k].vol() > 0.0).max_by(|a, b| r.v[*a].vol().total_cmp(&r.v[*b].vol()).then(a.cmp(b)))
}

pub fn study(ch: &Chart) -> Option<&Study> {
    ch.studies.iter().find(|s| s.def.id == NB && ch.reg(s.set.region) == 1 && !s.set.hide && !ch.set.hide_studies)
}
pub fn plain() -> In<'static> {
    static OWN: std::sync::OnceLock<(Def, StudySet)> = std::sync::OnceLock::new();
    let (d, s) = OWN.get_or_init(|| {
        let mut d = def(NB);
        d.inputs.iter_mut().filter(|i| i.no == 16).for_each(|i| i.def = 4.0);
        let subs = d.subs.iter().map(|s| s.3.clone()).collect();
        (d, StudySet { subs, ..Default::default() })
    });
    In { d, s }
}
pub fn wanted(ch: &Chart) -> Option<In<'_>> {
    study(ch).map(Study::ins).or_else(|| ch.set.zoom_foot.then(plain))
}
fn far(ch: &Chart) -> bool {
    ch.set.zoom_foot && (ch.look.spacing as f64) < ch.set.zoom_foot_px
}
pub fn covers(i: &In, ch: &Chart, bar: usize) -> bool {
    !(i.yes(118) && ch.s.inner.get(bar).is_some_and(|q| q.rough)) && !far(ch) && (!ch.set.zoom_foot || ch.s.vap.get(bar).is_some_and(|v| !v.is_empty()))
}

struct Pen {
    f: Font,
    bold: Font,
    h: i32,
}
pub fn draw(c: &mut Canvas, g: &Geo, i: &In, ch: &Chart, text_px: f32) {
    if far(ch) { return; }
    let (s, tick, fmt) = (&ch.s, ch.set.tick, ch.set.format);
    let (step, cols, more) = (s.vap_step.max(1), columns(i, false), columns(i, true));
    if s.is_empty() || cols.is_empty() && more.is_empty() { return; }
    let row = g.span(tick * step as f64);
    let gap = (i.v(123) as f32 * g.s / 1.25).round().max(0.0);
    let wide = (g.sp - gap).max(1.0);
    let px = if i.pick(83) == 1 { (row * 0.78).clamp(i.v(3) as f32 * g.s, i.v(2).max(i.v(3)) as f32 * g.s) } else { text_px * g.s } as i32;
    let f = Font { face: "Bahnschrift", px: px.max(5), weight: 400 };
    let pen = Pen { f, bold: Font { weight: 700, ..f }, h: c.text_h(f) };
    let readable = row >= pen.h as f32 * 0.62;
    let n = s.len();
    let (first, end) = (g.first, g.end.min(n));
    let rows = |k: usize| { let b = &s.bars[k]; Rows::new(s.vap.get(k).map_or(&[][..], |v| v), b.l, b.h, step) };
    let all = if i.yes(102) { (first..end).map(|k| Peak::of(&rows(k))).fold(Peak::NONE, Peak::join) } else { Peak::NONE };
    let mut day: (i32, Peak) = (i32::MIN, Peak::NONE);
    let extend = i.sg(2);
    if extend.style == VISIBLE { extensions(c, g, i, ch, step, &extend); }
    for k in first..end {
        if !covers(i, ch, k) { continue; }
        let (b, r) = (&s.bars[k], rows(k));
        let mut peak = Peak::of(&r);
        if i.pick(15) == 1 {
            if day.0 != s.day[k] {
                let (a, z) = (s.day.partition_point(|d| *d < s.day[k]), s.day.partition_point(|d| *d <= s.day[k]));
                day = (s.day[k], (a..z).map(|j| Peak::of(&rows(j))).fold(Peak::NONE, Peak::join));
            }
            peak = day.1;
        }
        let x0 = (g.x(k as f32) - wide / 2.0).round();
        let at = Bar { rows: &r, peak, own: if i.yes(102) { all } else { Peak::of(&r) }, rising: b.c >= b.o, open: b.o.div_euclid(step), last: b.c.div_euclid(step), newest: (k + 1 == n).then(|| s.last_side()).flatten() };
        block(c, g, i, &cols, &at, (x0, x0 + wide), tick, step, fmt, &pen, readable, false);
        if i.yes(84) { back_values(c, g, i, s, k, tick, step, &pen, &r); }
        if k + 1 == n && !more.is_empty() && !s.pull.is_empty() {
            let (lo, hi) = (s.pull[0].px as i64, s.pull[s.pull.len() - 1].px as i64);
            let p = Rows::new(&s.pull, lo, hi, step);
            let (gap, sg) = ((4.0 * g.s).round(), i.sg(1));
            let x = x0 + wide + gap + i.v(101) as f32;
            if sg.style == VISIBLE { let (a, z) = (span(g, tick, step, lo.div_euclid(step)), span(g, tick, step, hi.div_euclid(step))); c.fill(rect((x - gap / 2.0) as i32, z.0 as i32, (sg.width as f32 * g.s / 1.25).round().max(1.0) as i32, (a.1 - z.0) as i32), sg.color); }
            let at = Bar { rows: &p, peak: Peak::of(&p), own: Peak::of(&p), rising: b.c >= b.o, open: i64::MIN, last: b.c.div_euclid(step), newest: s.last_side() };
            block(c, g, i, &more, &at, (x, x + wide), tick, step, fmt, &pen, readable, true);
        }
    }
}
fn span(g: &Geo, tick: f64, step: i64, row: i64) -> (f32, f32) {
    let y = |k: f64| g.y((k * step as f64 - 0.5) * tick);
    let (a, b) = (y(row as f64), y(row as f64 + 1.0));
    (a.min(b).round(), a.max(b).round())
}
struct Bar<'a> {
    rows: &'a Rows,
    peak: Peak,
    own: Peak,
    rising: bool,
    open: i64,
    last: i64,
    newest: Option<bool>,
}
#[allow(clippy::too_many_arguments)]
fn block(c: &mut Canvas, g: &Geo, i: &In, cols: &[Col], b: &Bar, (x0, x1): (f32, f32), tick: f64, step: i64, fmt: usize, pen: &Pen, readable: bool, pull: bool) {
    let (r, len) = (b.rows, b.rows.v.len());
    let line = |no: u32| (i.v(no) as f32 * g.s / 1.25).round().max(1.0) as i32;
    let y = |k: usize| span(g, tick, step, r.lo + k as i64);
    let seen = |k: usize| { let (a, z) = y(k); z > g.r.y as f32 && a < g.r.b() as f32 };
    let each = (x1 - x0) / cols.len().max(1) as f32;
    let style = if pull { 0 } else { i.pick(74) };
    let marked = |no: u32, col: usize| !pull && i.pick(no) == col;
    let body = (b.open.min(b.last), b.open.max(b.last));
    let to_row = |v: i64| (v - r.lo).clamp(0, len as i64 - 1) as usize;
    let body_box = |a: f32, z: f32| { let (hi, lo) = (y(to_row(body.1)), y(to_row(body.0))); rect(a as i32, hi.0 as i32, (z - a) as i32, (lo.1 - hi.0) as i32) };
    let tone = i.v(if b.last >= b.open { 77 } else { 78 }) as Rgb;
    for (n, col) in cols.iter().enumerate() {
        let (mut a, z) = ((x0 + each * n as f32).round(), (x0 + each * (n + 1) as f32).round() - if n + 1 < cols.len() { 1.0 } else { 0.0 });
        let boxes = marked(75, col.no) && len > 0;
        if boxes && style == 3 {
            let w = (5.0 * g.s / 1.25).round();
            let q = body_box(a, a + w - 1.0);
            c.fill(q, tone);
            a += w + 1.0;
        }
        if boxes && style == 4 { c.fill(body_box(a, z), tone); }
        let rule = Rule { rows: r, peak: b.peak, rising: b.rising, last: b.last, part: col.part, whole: col.whole, least: i.v(95), zero: i.yes(96) };
        for k in (0..len).filter(|k| seen(*k)) {
            let (ya, yz) = y(k);
            let cell = rect(a as i32, ya as i32, (z - a) as i32, (yz - ya) as i32 - ((yz - ya) > 3.0) as i32);
            let cell = if matches!(col.back, 15 | 16) { rect(x0 as i32, cell.y, (x1 - x0) as i32, cell.h) } else { cell };
            backdrop(c, i, col, &rule, k, cell, &b.own, line(119));
        }
    }
    for (n, col) in cols.iter().enumerate() {
        let (mut a, z) = ((x0 + each * n as f32).round(), (x0 + each * (n + 1) as f32).round() - if n + 1 < cols.len() { 1.0 } else { 0.0 });
        let boxes = marked(75, col.no) && len > 0;
        if boxes && style == 3 { a += (5.0 * g.s / 1.25).round() + 1.0; }
        let cell = |k: usize| { let (ya, yz) = y(k); rect(a as i32, ya as i32, (z - a) as i32, (yz - ya) as i32) };
        let frame = |c: &mut Canvas, k: usize, color: Rgb, w: i32| if seen(k) { for e in 0..w { c.frame(cell(k).inset(e), color); } };
        let on = |no: u32| { let v = i.pick(no); v == 4 || v == col.no };
        if on(71) { if let Some(k) = poc(r) { frame(c, k, i.v(72) as Rgb, line(73)); } }
        for (no, high) in [(65, false), (68, true)] {
            if !on(no) || len == 0 { continue; }
            let ends = !high && i.yes(124);
            let v = |k: usize| worth(i.pick(99), col.text, r, k);
            let use_ = |x: f64| x.is_finite() && !(!high && i.yes(122) && x == 0.0);
            let rows = (0..len).filter(|k| !ends || *k > 0 && *k + 1 < len);
            let best = rows.clone().flat_map(|k| v(k).into_iter().flatten()).filter(|x| use_(*x)).fold(None, |m: Option<f64>, x| Some(m.map_or(x, |m| if high { m.max(x) } else { m.min(x) })));
            let Some(best) = best.filter(|m| high || *m != 0.0) else { continue };
            for k in rows.filter(|k| v(*k).contains(&Some(best))) { frame(c, k, i.v(no + 1) as Rgb, line(no + 2)); }
        }
        if on(126) { for k in (0..len).filter(|k| r.v[*k].bid == r.v[*k].ask && r.v[*k].ask > 0.0) { frame(c, k, i.v(127) as Rgb, line(128)); } }
        let ends = i.sg(3);
        if on(115) && ends.style == VISIBLE && len > 0 && (!pull || i.yes(125)) {
            let w = (ends.width as f32 * g.s / 1.25).round().max(1.0) as i32;
            let both = |k: usize| r.v[k].bid > i.v(7) && r.v[k].ask > i.v(7);
            if both(len - 1) { frame(c, len - 1, ends.color, w); }
            if both(0) { frame(c, 0, ends.color2, w); }
        }
        if boxes && matches!(style, 5 | 6) { let q = body_box(a, z); for e in 0..line(100) { c.frame(q.inset(e), tone); } }
        if boxes && style == 6 {
            let (m, w) = (((a + z) / 2.0) as i32, line(100));
            let (q, top, low) = (body_box(a, z), y(len - 1).0 as i32, y(0).1 as i32);
            c.fill(rect(m - w / 2, top, w, (q.y - top).max(0)), tone);
            c.fill(rect(m - w / 2, q.b(), w, (low - q.b()).max(0)), tone);
        }
        if matches!(style, 1 | 2) {
            for (no, price, color, left) in [(75, b.open, i.v(77) as Rgb, true), (76, b.last, i.v(78) as Rgb, false)] {
                if !marked(no, col.no) || len == 0 { continue; }
                let q = cell(to_row(price));
                if style == 2 { let w = (4.0 * g.s / 1.25) as i32; c.fill(rect(if left { q.x } else { q.r() - w }, q.y, w, q.h), color); continue; }
                let (m, h) = ((q.y + q.h / 2) as f32, (q.h as f32 / 2.0).min(6.0 * g.s));
                let (e, d) = if left { (q.x as f32, h) } else { (q.r() as f32, -h) };
                c.poly(&[(e, m - h), (e + d, m), (e, m + h)], color, 1.0);
            }
        }
        if !readable || col.text == 0 { continue; }
        let rule = Rule { rows: r, peak: b.peak, rising: b.rising, last: b.last, part: col.part, whole: col.whole, least: i.v(95), zero: i.yes(96) };
        for k in (0..len).filter(|k| seen(*k)) { numbers(c, g, i, col, &rule, k, cell(k), b, pen, |p| show((r.lo + p as i64) as f64 * step as f64 * tick, fmt)); }
    }
}
#[allow(clippy::too_many_arguments)]
fn backdrop(c: &mut Canvas, i: &In, col: &Col, rule: &Rule, k: usize, q: Rect, own: &Peak, line: i32) {
    if col.method == 0 { return; }
    let v = rule.rows.v[k];
    let (first, plain) = (col.colors, i.v(117) as Rgb);
    let mut put = |r: Rect, color: Rgb, hollow: bool| if r.w > 0 { if hollow { for e in 0..line { c.frame(r.inset(e), color); } } else { c.fill(r, color); } };
    let part = |x: f64, max: f64, w: i32| if x <= 0.0 || max <= 0.0 { 0 } else { ((x / max).min(1.0) * w as f64).round().max(2.0) as i32 };
    let hollow = matches!(col.back, 2 | 4 | 6 | 8 | 10 | 12 | 14 | 16);
    match col.back {
        1 | 2 => {
            let half = q.w / 2;
            for (n, s) in rule.halves(col.method, k, false, false).into_iter().enumerate() { if let Some(s) = s { put(if n == 0 { rect(q.x, q.y, half, q.h) } else { rect(q.x + half + 1, q.y, q.w - half - 1, q.h) }, shade(i, first, s), hollow); } }
        }
        11..=14 => {
            let (m, half) = (q.x + q.w / 2, q.w / 2);
            let max = if col.back < 13 { [own.bid, own.ask] } else { [own.bid.max(own.ask); 2] };
            for (n, s) in rule.halves(col.method, k, false, true).into_iter().enumerate() {
                let w = part([v.bid, v.ask][n], max[n], half);
                put(if n == 0 { rect(m - w, q.y, w, q.h) } else { rect(m + 1, q.y, w, q.h) }, s.map_or(plain, |s| shade(i, first, s)), hollow);
            }
        }
        back => {
            let color = rule.whole(col.method, k).map_or(plain, |s| shade(i, first, s));
            let w = match back { 0 => q.w, 7..=10 => part(v.diff().abs().max(1e-9), own.plus.max(own.minus), q.w), _ => part(v.vol(), own.vol, q.w) };
            let right = matches!(back, 5 | 6 | 9 | 10);
            put(if right { rect(q.r() - w, q.y, w, q.h) } else { rect(q.x, q.y, w, q.h) }, color, hollow);
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn numbers(c: &mut Canvas, g: &Geo, i: &In, col: &Col, rule: &Rule, k: usize, q: Rect, b: &Bar, pen: &Pen, price: impl Fn(usize) -> String) {
    let v = rule.rows.v[k];
    let (plain, least, bold) = (i.v(64) as Rgb, i.v(94), i.v(81));
    let first = if i.yes(103) { 104 } else { col.colors };
    let num = |x: f64| if i.yes(116) { bigv(x) } else { vol(x) };
    let newest = b.newest.filter(|_| rule.rows.lo + k as i64 == b.last);
    let (fat, lit) = (matches!(i.pick(80), 1 | 3), matches!(i.pick(80), 2 | 3));
    let y = q.y + (q.h - pen.h) / 2;
    let old = c.clip(rect(q.x, q.y, q.w, q.h.max(1)));
    let pad = (2.0 * g.s / 1.25).round() as i32;
    let mut put = |x: i32, w: i32, t: &str, color: Rgb, f: Font, mark: Option<Rgb>| {
        if let Some(m) = mark { c.fill(rect(x - 1, q.y + 1, w + 2, q.h - 3), m); }
        c.quick(x, y, t, f, color);
    };
    let light = |side: bool| i.v(if side { 5 } else { 4 }) as Rgb;
    if matches!(col.text, 4 | 7) {
        let two = if col.text == 4 { [v.bid, v.ask] } else { [rule.rows.pair(k).unwrap_or(0.0), k.checked_sub(1).and_then(|k| rule.rows.pair(k)).unwrap_or(0.0)] };
        let ink = rule.halves(col.ink, k, true, false).map(|s| s.map_or(plain, |s| shade(i, first, s)));
        let sep = ["x", "|", " ", "  ", "   ", "    ", " x "][i.pick(82).min(6)];
        let mid = q.x + q.w / 2;
        let ws = quick_w(sep, pen.f);
        let there = two.map(|x| x.abs() >= least);
        if there[0] && there[1] { put(mid - ws / 2, ws, sep, if v.ask > v.bid { ink[1] } else if v.bid > v.ask { ink[0] } else { plain }, pen.f, None); }
        for (n, x) in two.into_iter().enumerate() {
            if !there[n] { continue; }
            let own = newest == Some(n == 1);
            let f = if bold > 0.0 && x.abs() >= bold || own && fat { pen.bold } else { pen.f };
            let t = num(x);
            let w = quick_w(&t, f);
            put(if n == 0 { mid - ws / 2 - w } else { mid - ws / 2 + ws }, w, &t, ink[n], f, (own && lit).then(|| light(n == 1)));
        }
    } else {
        let x = match col.text { 1 => v.diff(), 3 => v.n, 5 => if v.vol() > 0.0 { (100.0 * v.bid.max(v.ask) / v.vol()).round() * if v.bid > v.ask { -1.0 } else { 1.0 } } else { 0.0 }, _ => v.vol() };
        if col.text != 6 && x.abs() < least { c.set_clip(old); return; }
        let t = match col.text { 6 => price(k), 3 | 5 => format!("{x:.0}"), _ => num(x) };
        let f = if bold > 0.0 && col.text != 6 && x.abs() >= bold || newest.is_some() && fat { pen.bold } else { pen.f };
        let w = quick_w(&t, f);
        let at = match i.pick(79) { 1 => q.x + (q.w - w) / 2, 2 => q.x + pad, _ => q.r() - pad - w };
        let ink = rule.whole(col.ink, k).map_or(plain, |s| shade(i, first, s));
        put(at, w, &t, ink, f, newest.filter(|_| lit).map(light));
    }
    c.set_clip(old);
}
fn quick_w(t: &str, f: Font) -> i32 {
    Canvas::quick_width(t, f)
}
#[allow(clippy::too_many_arguments)]
fn back_values(c: &mut Canvas, g: &Geo, i: &In, s: &Series, k: usize, tick: f64, step: i64, pen: &Pen, r: &Rows) {
    let f = if i.v(89) > 0.0 { Font { px: (i.v(89) as f32 * g.s * 1.1) as i32, ..pen.f } } else { pen.f };
    let (h, x, back) = (c.text_h(f), g.x(k as f32) as i32, s.inner.get(k).copied().unwrap_or_default().back);
    let w = (g.sp * 0.8) as i32;
    for (v, color, top) in [(back.0, i.v(85) as Rgb, true), (back.1, i.v(87) as Rgb, false)] {
        let t = vol(v as f64);
        let e = span(g, tick, step, if top { r.lo + r.v.len() as i64 - 1 } else { r.lo });
        let y = if top { e.0 as i32 - h - 3 } else { e.1 as i32 + 3 };
        if i.yes(90) { c.hline(x - w / 2, x + w / 2, if top { y + h + 1 } else { y - 2 }, color); }
        c.quick(x - quick_w(&t, f) / 2, y, &t, f, color);
    }
}
fn extensions(c: &mut Canvas, g: &Geo, i: &In, ch: &Chart, step: i64, look: &crate::model::Sub) {
    let (s, tick) = (&ch.s, ch.set.tick);
    let n = s.len();
    let first = g.end.min(n).saturating_sub(3000);
    let mut seen: Vec<(i64, i64, usize)> = vec![];
    for k in (first..g.end.min(n)).rev() {
        let b = &s.bars[k];
        let r = Rows::new(s.vap.get(k).map_or(&[][..], |v| v), b.l, b.h, step);
        if let (Some(p), true) = (poc(&r), covers(i, ch, k)) {
            let p = r.lo + p as i64;
            let hit = seen.iter().rev().find(|q| q.0 <= p && p <= q.1).map(|q| q.2);
            let (x0, x1) = (g.x(k as f32) + g.sp / 2.0, hit.map_or(g.r.r() as f32, |j| g.x(j as f32) - g.sp / 2.0));
            if x1 > x0 + 1.0 && x1 > g.r.x as f32 { let (a, z) = span(g, tick, step, p); c.styled(x0, (a + z) / 2.0, x1, (a + z) / 2.0, look.width as f32 * g.s, look.line as u32, look.color, 1.0); }
        }
        seen.push((b.l.div_euclid(step), b.h.div_euclid(step), k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rows(v: &[(i32, i32)]) -> Rows {
        Rows { lo: 0, v: v.iter().rev().map(|(b, a)| Cell { bid: *b as f64, ask: *a as f64, n: (b + a) as f64 }).collect() }
    }
    fn rule(r: &Rows, rising: bool, last: i64, part: [f64; 3], zero: bool, least: f64) -> Rule<'_> {
        Rule { rows: r, peak: Peak::of(r), rising, last, part, whole: [100.0, 200.0, 300.0], least, zero }
    }
    fn seen(r: &Rule, method: usize) -> String {
        (0..r.rows.v.len()).rev().map(|k| r.whole(method, k).map_or("-".into(), |(up, n)| format!("{}{n}", if up { 'U' } else { 'D' }))).collect::<Vec<_>>().join(" ")
    }
    const A: [(i32, i32); 5] = [(0, 1), (0, 2), (1, 1), (8, 4), (20, 9)];
    const B: [(i32, i32); 5] = [(8, 15), (16, 0), (29, 7), (24, 26), (4, 0)];
    const D: [(i32, i32); 6] = [(6, 10), (2, 6), (26, 14), (9, 9), (12, 12), (1, 0)];
    const F: [(i32, i32); 4] = [(0, 2), (8, 4), (19, 17), (28, 5)];
    const G: [(i32, i32); 4] = [(0, 2), (10, 2), (9, 1), (10, 14)];
    const Q: [f64; 3] = [0.25, 0.5, 0.75];

    #[test]
    fn numbers_take_the_place_of_wide_bars() {
        let (lib, mut notes) = crate::chart::Library::load(std::path::Path::new("none"));
        let mut c = Chart::new(1, Default::default(), &lib, &mut notes);
        c.s.vap = vec![vec![Lvl::default()], vec![]];
        let seen = |c: &Chart| wanted(c).map(|i| [0, 1, 2].map(|k| covers(&i, c, k)));
        c.look.spacing = 200.0;
        assert_eq!(seen(&c), None);
        c.set.zoom_foot = true;
        for own in [false, true] {
            if own { c.studies = vec![lib.fresh(NB, 1).unwrap()]; }
            for (px, on) in [(59.9, false), (60.0, true), (200.0, true)] { c.look.spacing = px; assert_eq!(seen(&c), Some([on, false, false]), "{px} {own}"); }
            assert_eq!(wanted(&c).unwrap().pick(16), if own { 2 } else { 4 });
        }
        (c.set.zoom_foot, c.look.spacing) = (false, 1.0);
        assert_eq!(seen(&c), Some([true; 3]));
    }
    #[test]
    fn colours_as_the_original_shows_them() {
        let (a, b, d, f, g) = (rows(&A), rows(&B), rows(&D), rows(&F), rows(&G));
        let on = |r, rising, last| rule(r, rising, last, Q, false, 0.0);
        let (ra, rb, rd, rf, rg) = (on(&a, false, 0), on(&b, false, 0), on(&d, true, 4), on(&f, false, 2), on(&g, false, 0));
        for (r, method, want) in [
            (&ra, 1, "D0 D0 D0 D1 D3"), (&rd, 1, "U1 U0 U3 U1 U2 U0"),
            (&ra, 3, "U0 U0 D0 D1 D3"), (&rb, 3, "U2 D2 D3 U3 D0"), (&rd, 3, "U2 U1 D3 D1 D1 D0"), (&rf, 3, "U0 D1 D2 D3"), (&rg, 3, "U0 D3 D3 U3"),
            (&ra, 4, "U3 U3 U2 D2 D2"), (&rd, 4, "U2 U3 D2 U2 U2 D3"), (&rg, 4, "U3 D3 D3 U2"),
            (&ra, 5, "U3 U3 U3 U3 D3"), (&rf, 5, "U3 D3 D3 D3"),
            (&ra, 6, "U3 U3 U3 D3 D3"),
            (&ra, 7, "- U3 - D3 D3"), (&rb, 7, "- D3 - U3 -"), (&rd, 7, "U3 - D3 - U3 -"), (&rf, 7, "- D3 D3 D3"), (&rg, 7, "- D3 D3 D3"),
            (&ra, 8, "- U2 - D3 D3"), (&rb, 8, "- D2 - U3 -"), (&rf, 8, "- D3 D3 D2"),
            (&ra, 9, "- U0 - D0 D0"),
            (&ra, 10, "U3 U3 U3 D2 D0"), (&rb, 10, "D2 D2 D0 U3 U3"), (&rd, 10, "U3 U3 U3 U3 U3 U3"), (&rf, 10, "D3 D3 D1 D1"), (&rg, 10, "D2 D3 D3 D0"),
            (&ra, 13, "U0 U0 D0 D0 D0"), (&ra, 14, "U0 U0 U0 D0 D0"), (&ra, 18, "U0 U0 U0 D0 D0"),
            (&ra, 16, "- U3 D2 D3 D3"), (&rb, 16, "U3 D3 U1 U3 D0"), (&rd, 16, "U3 U0 D3 U3 U3 D0"), (&rf, 16, "U1 D3 D3 D3"), (&rg, 16, "U0 D3 D3 D3"),
            (&ra, 17, "U0 U0 U0 D1 D3"), (&rb, 17, "U2 D2 D3 U3 D0"), (&rd, 17, "U2 U1 D3 U2 U3 D0"), (&rf, 17, "U0 D1 D2 D3"),
            (&ra, 19, "U2 U3 U0 D1 D3"), (&rb, 19, "U3 D2 D3 U1 D0"), (&rf, 19, "U3 D0 D0 D3"), (&rg, 19, "U2 D3 D3 U3"),
        ] {
            assert_eq!(seen(r, method), want, "method {method}");
        }
        let e = rows(&[(16, 18), (26, 4)]);
        assert_eq!(seen(&on(&e, true, 1), 10), "- -");
    }
    #[test]
    fn times_the_other_side() {
        let q = [1.5, 3.0, 5.0];
        let (a, b, d, f, g) = (rows(&A), rows(&B), rows(&D), rows(&F), rows(&G));
        let on = |r, zero, least| rule(r, true, 0, q, zero, least);
        assert_eq!(seen(&on(&a, false, 0.0), 6), "U3 U3 U0 D1 D1");
        assert_eq!(seen(&on(&b, false, 0.0), 6), "U1 D3 D2 U0 D3");
        assert_eq!(seen(&on(&d, false, 0.0), 7), "U3 - D2 - U3 -");
        assert_eq!(seen(&on(&f, false, 0.0), 7), "- D2 D2 D1");
        assert_eq!(seen(&on(&a, true, 0.0), 7), "U0 U1 - D3 U3");
        assert_eq!(seen(&on(&b, true, 0.0), 7), "D3 D0 D3 U3 -");
        assert_eq!(seen(&on(&d, true, 0.0), 7), "D3 - D2 - U3 -");
        assert_eq!(seen(&on(&g, true, 0.0), 7), "- D3 D2 U3");
        assert_eq!(seen(&on(&a, false, 10.0), 7), "- - - - D3");
        assert_eq!(seen(&on(&g, false, 10.0), 7), "- D3 - D3");
    }
    #[test]
    fn halves_and_highlights() {
        let (b, d, a) = (rows(&B), rows(&D), rows(&A));
        let text = |h: [Shade; 2]| h.map(|s| s.map_or("-".into(), |(up, n)| format!("{}{n}", if up { 'U' } else { 'D' }))).join(" ");
        let (rb, rd, ra) = (rule(&b, false, 0, Q, false, 0.0), rule(&d, true, 4, Q, false, 0.0), rule(&a, false, 0, Q, false, 0.0));
        assert_eq!(text(rb.halves(7, 1, false, false)), "D3 U3");
        assert_eq!(text(ra.halves(7, 0, false, true)), "D3 U0");
        assert_eq!(text(rb.halves(7, 2, false, true)), "D0 U1");
        assert_eq!(text(rd.halves(3, 2, false, false)), "D1 -");
        assert_eq!(text(rd.halves(17, 2, false, false)), "D1 U2");
        assert_eq!(text(rd.halves(1, 2, false, false)), "U1 U1");
        assert_eq!((text(ra.halves(7, 4, true, false)), text(ra.halves(7, 4, false, false))), ("- U3".into(), "- -".into()));
        assert_eq!((poc(&a), poc(&b), poc(&d)), (Some(0), Some(1), Some(3)));
        assert_eq!(limits(".25, .50, .75", [0.0; 3]), Q);
        assert_eq!(limits("150%, 3", [1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]);
    }
}
