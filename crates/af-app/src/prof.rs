use crate::chart::{Def, InDef, Kind};
use crate::draw::{font, Geo};
use crate::model::{bigv, ink, show, vol, wash, Mark, StudySet, Sub};
use af_chart::bars::Series;
use af_chart::profile::{developing, peaks, row_of, Method, TpoProfile, VolProfile};
use af_chart::time::Session;
use af_core::{store, Nanos};
use af_ui::gfx::lerp;
use af_ui::{rect, Align, Rgb};
use std::ops::Range;

pub const VBP: &str = "arcticfox.volume_by_price";
pub const TPO: &str = "arcticfox.tpo_profile";
pub const ANCHOR: &str = "arcticfox.anchored_profile";
const ANCHORED: [(u32, f64); 9] = [(30, 2.0), (33, 5.0), (38, 1.0), (43, 1.0), (44, 25.0), (54, 1.0), (55, 2.0), (57, 1.0), (58, 2.0)];

pub fn is_vbp(id: &str) -> bool {
    id == VBP || id == ANCHOR
}

const VBP_COLORS: [(u32, u32, u32); 19] = [
    (2, 0xffb020, 0), (3, 0x8b7cff, 0), (4, 0x8b7cff, 0), (5, 0x22d3ee, 0), (6, 0x7d2a45, 0x17614f), (7, 0xd9e4f1, 0x26324a), (8, 0x2c3f58, 0x24486a), (9, 0x3d6c96, 0x5f8fbd), (11, 0x2c3f58, 0x3a3566), (12, 0x9aa8ff, 0),
    (13, 0x3b82b6, 0), (14, 0x3b82b6, 0), (15, 0x2f6a94, 0), (16, 0x2f6a94, 0), (17, 0xff9d4d, 0xff9d4d), (18, 0x2be3a0, 0), (19, 0xff4d73, 0), (20, 0xb23a60, 0x1f9d7e), (21, 0xffb020, 0xffd27a),
];
const TPO_COLORS: [(u32, u32, u32); 22] = [
    (13, 0x2f7f8f, 0x4a4390), (14, 0xffb020, 0), (15, 0xa9bcd4, 0x3a4a61), (16, 0x8b7cff, 0), (17, 0xffb020, 0), (18, 0xff9d4d, 0), (19, 0xc77dff, 0), (20, 0xff4d73, 0), (21, 0x22d3ee, 0), (22, 0x2be3a0, 0xff4d73),
    (23, 0x2be3a0, 0xff4d73), (24, 0xffe066, 0), (25, 0x9d4edd, 0), (26, 0x2be3a0, 0xff4d73), (27, 0x2be3a0, 0xff4d73), (28, 0x2be3a0, 0), (29, 0xff4d73, 0), (30, 0xffe066, 0), (31, 0xd9e4f1, 0), (32, 0xb3364f, 0), (33, 0xb5c04a, 0), (34, 0xd9e4f1, 0xd9e4f1),
];

pub fn def(id: &str) -> Def {
    let (txt, name, cols): (&str, &str, &[(u32, u32, u32)]) = match id {
        VBP => (include_str!("vbp.txt"), "Volume Profile", &VBP_COLORS),
        ANCHOR => (include_str!("vbp.txt"), "Anchored Profile", &VBP_COLORS),
        crate::gex::GEX => (include_str!("gex.txt"), "GEX/DEX Profile", &[]),
        crate::foot::NB => (include_str!("foot.txt"), "Numbers Bars", &crate::foot::COLORS),
        crate::big::BIG => (include_str!("big.txt"), "Big Trades", &[]),
        crate::news::NEWS => (include_str!("news.txt"), "Economic Calendar", &[]),
        crate::regime::REGIME => (include_str!("regime.txt"), "Regime", &[]),
        id if crate::heat::text(id).is_some() => { let t = crate::heat::text(id).unwrap(); (t.0, t.1, &[]) }
        id if crate::built::text(id).is_some() => { let t = crate::built::text(id).unwrap(); (t.0, t.1, &[]) }
        id if crate::opt::text(id).is_some() => { let t = crate::opt::text(id).unwrap(); (t.0, t.1, &[]) }
        _ => (include_str!("tpo.txt"), "TPO Profile Chart", &TPO_COLORS),
    };
    let (mut inputs, mut subs) = (vec![], vec![]);
    for l in txt.lines() {
        let p: Vec<&str> = l.splitn(if l.starts_with("in") { 6 } else { 8 }, '|').collect();
        let no: u32 = p[1].parse().unwrap_or(0);
        if p[0] == "in" {
            let kind = match p[3] { "bool" => Kind::Bool, "color" => Kind::Color, "list" => Kind::List, "time" => Kind::Time, "date" => Kind::Date, "text" => Kind::Text, "chart" => Kind::Chart, _ => Kind::Num };
            inputs.push(InDef { no, slot: 0, name: p[2].into(), kind, def: p[4].parse().unwrap_or(0.0), text: p[4].into(), choices: if p[5].is_empty() { vec![] } else { p[5].split(';').map(String::from).collect() }, min: 0.0, max: 1e12 });
        } else {
            let c = cols.iter().find(|c| c.0 == no);
            let style = af_sdk_sys::DRAW_STYLES.iter().position(|s| *s == p[3]).unwrap_or(if p[3] == "Visible" { crate::chart::VISIBLE } else { 5 });
            let hex = |s: &str| u32::from_str_radix(s, 16).unwrap_or(0);
            let two = !p[7].is_empty();
            subs.push((no, p[2].to_string(), two, Sub { style, color: c.map_or(hex(p[6]), |c| c.1), color2: if two { c.map_or(hex(p[7]), |c| c.2) } else { 0 }, width: p[5].parse().unwrap_or(1.0), line: ["Solid", "Dash", "Dot", "Dash-Dot", "Dash-Dot-Dot"].iter().position(|x| *x == p[4]).unwrap_or(0), ..Sub::default() }));
        }
    }
    if id == ANCHOR { for (no, v) in ANCHORED { inputs.iter_mut().filter(|i: &&mut InDef| i.no == no).for_each(|i| i.def = v); } }
    if let Some((_, _, how)) = crate::built::text(id) {
        use af_sdk_sys::{AF_DECL_BARS, AF_DECL_SEPARATE_PANE};
        if how == "copy" { for no in 1..=24u32 { subs.push((no, if no < 12 { crate::chart::PRICE[no as usize - 1].into() } else { format!("Subgraph {no}") }, no == 1, Sub { style: if no < 5 { 0 } else { 5 }, color: if no == 1 { 0x2be3a0 } else { 0x22d3ee }, color2: if no == 1 { 0xff4d73 } else { 0 }, width: 1.0, in_line: no < 5, in_values: no < 5, ..Sub::default() })); } }
        let flags = match how { "pane" => AF_DECL_SEPARATE_PANE, "bars" => AF_DECL_SEPARATE_PANE | AF_DECL_BARS, "copy" => AF_DECL_BARS, "sheet" => AF_DECL_SEPARATE_PANE, _ => 0 };
        return Def { id: id.into(), name: name.into(), inputs, subs, flags, native: matches!(how, "pane" | "main" | ""), own: false, broken: false };
    }
    Def { id: id.into(), name: name.into(), inputs, subs, flags: if is_vbp(id) || crate::opt::text(id).is_some_and(|t| t.2) { af_sdk_sys::AF_DECL_UNDERNEATH } else if crate::heat::text(id).is_some_and(|t| t.2) || id == crate::opt::SURFACE { af_sdk_sys::AF_DECL_SEPARATE_PANE } else { 0 }, native: true, own: false, broken: false }
}

pub struct In<'a> {
    pub d: &'a Def,
    pub s: &'a StudySet,
}
impl In<'_> {
    pub fn v(&self, no: u32) -> f64 {
        self.d.inputs.iter().position(|i| i.no == no).map_or(0.0, |k| self.s.inputs.get(k).copied().unwrap_or(self.d.inputs[k].def))
    }
    pub fn text(&self, no: u32) -> &str {
        self.d.inputs.iter().position(|i| i.no == no).and_then(|k| self.s.texts.get(&k)).map_or("", String::as_str)
    }
    pub fn yes(&self, no: u32) -> bool {
        self.v(no) != 0.0
    }
    pub fn pick(&self, no: u32) -> usize {
        self.v(no) as usize
    }
    pub fn sg(&self, no: u32) -> Sub {
        let s = self.raw(no);
        Sub { color: ink(s.color), ..s }
    }
    pub fn area(&self, no: u32) -> Sub {
        let s = self.raw(no);
        Sub { color: wash(s.color), color2: if s.color2 == 0 { 0 } else { wash(s.color2) }, ..s }
    }
    pub fn raw(&self, no: u32) -> Sub {
        self.d.subs.iter().position(|s| s.0 == no).and_then(|k| self.s.subs.get(k).cloned()).unwrap_or_default()
    }
}

#[derive(Default)]
pub struct Out {
    pub vbp: Vec<Vp>,
    pub tpo: Vec<Tp>,
    pub gex: crate::gex::Out,
    pub regime: crate::regime::Out,
    pub big: Vec<(usize, af_chart::bars::Take)>,
    pub arr: std::collections::HashMap<u32, Vec<f64>>,
    pub key: (Nanos, i64, u64),
    pub depth: Option<Box<af_chart::heatmap::signals::Signals>>,
    pub again: bool,
    pub note: String,
    pub prices: bool,
    pub rects: Vec<(usize, usize, [f64; 4])>,
    pub lines: Vec<((f32, f64), Option<(f32, f64)>, u32, u32, u32)>,
    pub curve: Vec<(String, Vec<Option<f64>>)>,
    pub state: [bool; 16],
    pub bar: [usize; 16],
    pub fired: Vec<(String, usize)>,
}
pub struct Vp {
    pub bars: Range<usize>,
    pub p: VolProfile,
    pub open: bool,
}
pub struct Tp {
    pub p: TpoProfile,
    pub style: u8,
    pub vol: Option<VolProfile>,
    pub ib: (i64, i64),
}

fn period_key(unit: usize, len: i64, day: i64, since_open: i64) -> i64 {
    let len = len.max(1);
    let (y, m, _) = store::civil(day);
    let mo = y * 12 + m as i64 - 1;
    match unit {
        0 => day * 100_000 + since_open / (len * 60),
        5 => day * 100_000 + since_open / len,
        2 => af_chart::time::week(day).0.div_euclid(len),
        3 => mo.div_euclid(len),
        4 => y.div_euclid(len),
        6 => mo.div_euclid(3).div_euclid(len),
        _ => day.div_euclid(len),
    }
}

fn groups(n: Range<usize>, key: &mut dyn FnMut(usize) -> Option<i64>) -> Vec<Range<usize>> {
    let (mut v, mut cur): (Vec<Range<usize>>, Option<i64>) = (vec![], None);
    for i in n {
        let k = key(i);
        match (k, v.last_mut()) {
            (Some(k), Some(r)) if cur == Some(k) && r.end == i => r.end = i + 1,
            (Some(_), _) => v.push(i..i + 1),
            _ => {}
        }
        cur = k;
    }
    v
}

fn since_open(s: &Session, day: i32, time: i32) -> i64 {
    (time as i64 - s.open()).rem_euclid(86_400) + day as i64 * 0
}

fn custom(i: &In, count: u32, no: u32, t: i32) -> usize {
    (0..i.pick(count).min(5)).find(|k| {
        let (a, b) = (i.v(no + 2 * *k as u32) as i32, i.v(no + 1 + 2 * *k as u32) as i32);
        if a <= b { t >= a && t <= b } else { t >= a || t <= b }
    }).map_or(0, |k| k + 1)
}

pub fn vbp_periods(i: &In, s: &Series, vis: Range<usize>, tpo: &[Tp]) -> Vec<Range<usize>> {
    let n = s.len();
    if n == 0 { return vec![]; }
    let ss = s.opts.sess;
    let (unit, len, back) = (i.pick(34), i.v(35) as i64, i.v(31) as usize);
    let local = |k: usize| s.local(k);
    let t0 = if i.yes(38) { i.v(39) as i32 } else { ss.open() as i32 };
    let start = if i.yes(38) { i.v(37) as i64 * 86_400 + i.v(39) as i64 } else { ss.day_open(i.v(37) as i64) };
    let from = |t: i64| (0..n).position(|k| local(k) >= t).unwrap_or(n)..n;
    let last_day = s.day[n - 1];
    let first_ok = if i.v(4) > 0.0 { let d = i.v(4) as i32; s.day.partition_point(|x| *x <= last_day - d) } else { 0 };
    let eve = i.yes(42);
    let mut key = |k: usize| {
        let t = s.time[k];
        if i.pick(114) > 0 {
            let c = custom(i, 114, 115, t);
            return (c > 0).then(|| s.day[k] as i64 * 10 + c as i64);
        }
        let e = eve && ss.is_evening(t as i64);
        if e && i.yes(66) && s.day[k] != last_day { return None; }
        Some(period_key(unit, len, s.day[k] as i64, since_open(&ss, s.day[k], t)) * 2 + e as i64)
    };
    let one = |v: Vec<Range<usize>>| if v.len() > back { vec![v[v.len() - 1 - back].clone()] } else { vec![] };
    let days = |f: &dyn Fn(usize) -> bool| groups(0..n, &mut |k| f(k).then_some(s.day[k] as i64));
    let between = |t: i32, a: i32, b: i32| if a <= b { t >= a && t <= b } else { t >= a || t <= b };
    let v = match i.pick(33) {
        0 => vec![vis],
        1 | 9 => {
            let c = i.v(36).max(1.0) as usize;
            let mut v: Vec<_> = (0..n.div_ceil(c)).map(|k| n.saturating_sub((k + 1) * c)..n - k * c).collect();
            v.reverse();
            if i.pick(33) == 9 { one(v) } else { v }
        }
        2 => groups(first_ok..n, &mut key),
        3 | 13 | 16 => one(groups(0..n, &mut key)),
        4 => tpo.iter().map(|t| t.p.bars.clone()).collect(),
        5 if i.d.id == ANCHOR && i.v(37) == 0.0 => vec![s.day.partition_point(|d| *d < last_day)..n],
        5 => vec![from(start)],
        6 => days(&|k| between(s.time[k], t0, (ss.open() + 86_399).rem_euclid(86_400) as i32)).pop().into_iter().collect(),
        7 => {
            let r = from(start);
            let mut g = groups(r, &mut key);
            g.truncate(1);
            g
        }
        8 => {
            let e = i.v(40) as i64 * 86_400 + i.v(41) as i64;
            let r = from(start);
            let end = (0..n).position(|k| local(k) > e).unwrap_or(n);
            vec![r.start..end.max(r.start)]
        }
        10 => one(days(&|_| true)),
        11 => one(days(&|k| between(s.time[k], t0, i.v(41) as i32))),
        12 => days(&|k| between(s.time[k], t0, i.v(41) as i32)).into_iter().filter(|r| r.start >= first_ok).collect(),
        15 => {
            let (max, mut v, mut acc) = (i.v(2).max(1.0) as u64, vec![], 0);
            for k in 0..n {
                if acc == 0 || acc >= max { v.push(k..k + 1); acc = 0; } else { v.last_mut().map(|r: &mut Range<usize>| r.end = k + 1); }
                acc += s.bars[k].vol.max(1);
            }
            v
        }
        17 => {
            let d = groups(0..n, &mut |k| Some(s.day[k] as i64 * 2 + !ss.is_evening(s.time[k] as i64) as i64));
            one(d)
        }
        _ => vec![0..n],
    };
    v.into_iter().filter(|r| !r.is_empty()).collect()
}

pub fn anchor(st: &mut crate::chart::Study, s: &Series, bar: usize) {
    let l = s.local(bar);
    for (no, v) in [(37, l.div_euclid(86_400)), (38, 1), (39, l.rem_euclid(86_400))] { if let Some(k) = st.def.inputs.iter().position(|i| i.no == no) { st.set.inputs[k] = v as f64; } }
}

pub fn vbp_calc(i: &In, s: &Series, vis: Range<usize>, tpo: &[Tp]) -> Vec<Vp> {
    let m = METHODS[i.pick(48).min(5)];
    let n = s.len();
    vbp_periods(i, s, vis, tpo)
        .into_iter()
        .filter_map(|r| VolProfile::build(s.levels(r.clone()).iter(), i.v(32).max(1.0) as i64 * s.vap_step.max(1), i.v(56) / 100.0, m, i.yes(8)).map(|p| Vp { open: r.end == n, bars: r, p }))
        .collect()
}

pub fn tpo_calc(i: &In, s: &Series, marks: &[Mark], vol_step: Option<i64>) -> Vec<Tp> {
    let n = s.len();
    if n == 0 { return vec![]; }
    let ss = s.opts.sess;
    let last_day = s.day[n - 1];
    let step = if i.v(1) >= 1.0 { i.v(1) as i64 } else { auto_step(s) };
    let secs = (i.v(5).max(1.0) * if i.pick(110) == 1 { 1.0 } else { 60.0 }) as i64;
    let (unit, len) = (i.pick(3), i.v(2) as i64);
    let split = i.yes(26) && unit == 1 && len <= 1;
    let mut key = |k: usize| {
        let (d, t) = (s.day[k], s.time[k]);
        let e = ss.is_evening(t as i64);
        if e && i.yes(109) && d != last_day { return None; }
        if i.pick(52) > 0 {
            let c = custom(i, 52, 53, t);
            return (c > 0).then(|| d as i64 * 10 + c as i64);
        }
        Some(period_key(unit, len, d as i64, since_open(&ss, d, t)) * 2 + (split && !e) as i64)
    };
    let mut g = groups(0..n, &mut key);
    let at = |no: u32| s.bars.partition_point(|b| b.ts < i.v(no) as i64 * 1_000_000_000);
    match i.pick(4) {
        1 => g = g.pop().into_iter().collect(),
        2 => g = vec![at(35)..n],
        3 => { let a = at(35); g = groups(a..n, &mut key); g.truncate(1); }
        4 => { let a = at(35); g = vec![a..at(36).max(a)]; }
        _ => {}
    }
    for m in marks {
        match m {
            Mark::Split(t) => if let Some(k) = g.iter().position(|r| s.bars[r.start].ts < *t && s.bars[r.end - 1].ts >= *t) {
                let r = g[k].clone();
                let c = s.bars.partition_point(|b| b.ts < *t);
                g.splice(k..k + 1, [r.start..c, c..r.end]);
            },
            Mark::Merge(t) => if let Some(k) = g.iter().position(|r| !r.is_empty() && s.bars[r.start].ts == *t).filter(|k| *k > 0) {
                g[k - 1].end = g[k].end;
                g.remove(k);
            },
            Mark::Style(..) => {}
        }
    }
    g.retain(|r| !r.is_empty());
    g.into_iter()
        .filter_map(|r| {
            let base = if i.yes(6) { ss.open() } else { s.time[r.start] as i64 / secs * secs };
            let d0 = s.day[r.start] as i64;
            let letter = |k: usize| {
                let t = s.time[k] as i64;
                let mut q = (s.day[k] as i64 - d0) * 86_400 + (t - base).rem_euclid(86_400);
                if i.pick(103) == 2 { q = (s.day[k] as i64 - d0) * 86_400 + (t.div_euclid(1800) - base.div_euclid(1800)).rem_euclid(48) * 1800; }
                (q / secs).clamp(0, 60_000) as u16
            };
            let mut p = TpoProfile::build(&s.bars, r.clone(), step, &letter, i.v(13) / 100.0, i.yes(32))?;
            p.evening = ss.is_evening(s.time[r.start] as i64);
            let vol = VolProfile::build(s.levels(r.clone()).iter(), vol_step.unwrap_or(step), i.v(16) / 100.0, Method::Total, true);
            if let (Some(v), true) = (&vol, i.yes(11)) {
                let to = |x: i64| (row_of(x, step) - p.lo).clamp(0, p.count.len() as i64 - 1) as usize;
                (p.vah, p.val) = (to(v.px(v.vah)), to(v.px(v.val)));
            }
            if let (Some(v), true) = (&vol, i.yes(12)) { p.poc = (row_of(v.px(v.poc), step) - p.lo).clamp(0, p.count.len() as i64 - 1) as usize; }
            let style = marks.iter().rev().find_map(|m| match m { Mark::Style(t, k) if *t == p.start => Some(*k), _ => None }).unwrap_or(i.pick(127) as u8);
            Some(Tp { ib: p.balance(i.v(21).max(1.0) as usize), p, style, vol })
        })
        .collect()
}

fn auto_step(s: &Series) -> i64 {
    let mut m: std::collections::BTreeMap<i32, (i64, i64)> = Default::default();
    for (b, d) in s.bars.iter().zip(&s.day) { let e = m.entry(*d).or_insert((b.h, b.l)); *e = (e.0.max(b.h), e.1.min(b.l)); }
    let mut v: Vec<i64> = m.values().map(|x| x.0 - x.1).collect();
    v.sort_unstable();
    let r = v.get(v.len() / 2).copied().unwrap_or(1).max(1);
    [1, 2, 4, 5, 8, 10, 20, 25, 40, 50, 100, 200, 400, 500, 1000].into_iter().find(|k| r / k <= 60).unwrap_or(2000)
}


fn units(v: f64, large: bool) -> String {
    if large { bigv(v) } else { vol(v) }
}

fn until(price: f64, all: &[(Range<usize>, f64, f64)], k: usize, s: &Series, bars: bool, tick: f64) -> Option<usize> {
    if bars {
        let e = all[k].0.end;
        return s.bars[e..].iter().position(|b| b.l as f64 * tick <= price && b.h as f64 * tick >= price).map(|j| e + j);
    }
    all[k + 1..].iter().find(|x| x.1 <= price && x.2 >= price).map(|x| x.0.start)
}

fn vbp_wide(g: &Geo, i: &In, vp: &Vp, x0: f32, x1: f32, edge: &dyn Fn(f32) -> f32) -> f32 {
    let window = match i.pick(43) { 0 => false, 1 => true, _ => matches!(i.pick(33), 0 | 9 | 14) };
    let wide = if window { g.r.w as f32 } else { x1 - x0 } * i.v(44) as f32 / 100.0;
    let e = vp.bars.end as f32;
    if i.v(103) > 0.0 { wide.max(i.v(103) as f32 * (edge(e) - edge(e - 1.0))) } else { wide }
}
fn vbp_ends(g: &Geo, i: &In, vp: &Vp, edge: &dyn Fn(f32) -> f32) -> (f32, f32) {
    let (l, r) = (g.r.x as f32, g.r.r() as f32);
    let (x0, x1) = if i.pick(33) == 0 { (l, r) } else { (edge(vp.bars.start as f32), edge(vp.bars.end as f32)) };
    if g.clock.is_some() && x1 > l && x0 < r { (x0.max(l), x1.min(r)) } else { (x0, x1) }
}

pub fn vbp(c: &mut impl crate::tools::Paint, g: &Geo, ch: &crate::chart::Chart, st: &crate::chart::Study, edge: &dyn Fn(f32) -> f32) {
    let last = |s: &crate::chart::Study| (s.ins().yes(68) && s.ins().yes(62)).then(|| s.out.vbp.last().filter(|p| p.open).map(|p| { let (a, b) = vbp_ends(g, &s.ins(), p, edge); vbp_wide(g, &s.ins(), p, a, b, edge) })).flatten();
    let shift = if last(st).is_some() { ch.studies.iter().take_while(|s| s.set.id != st.set.id).filter(|s| is_vbp(&s.def.id) && !s.set.hide && s.set.region == st.set.region).filter_map(last).sum() } else { 0.0 };
    vbp_draw(c, g, &st.ins(), &st.out, &ch.s, ch.set.tick, ch.set.format, edge, shift);
}

pub fn vbp_lines(i: &In, s: &Series, tick: f64, v: &[Vp], old: &Out) -> (std::collections::HashMap<u32, Vec<f64>>, (Nanos, i64, u64)) {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    for x in &i.s.inputs { x.to_bits().hash(&mut h); }
    (tick.to_bits(), s.vap_step).hash(&mut h);
    let key = (s.bars.first().map_or(0, |b| b.ts), 0, h.finish());
    let m = METHODS[i.pick(48).min(5)];
    let mut arr: Vec<Vec<f64>> = vec![vec![f64::NAN; s.len()]; 4];
    for vp in v {
        let same = i.yes(72) && old.key == key && old.vbp.iter().any(|o| !o.open && o.bars == vp.bars && o.p.total() == vp.p.total());
        if let (true, Some(q)) = (same, (2..6).map(|n| old.arr.get(&n).and_then(|a| a.get(vp.bars.clone()))).collect::<Option<Vec<_>>>()) {
            for (a, q) in arr.iter_mut().zip(q) { a[vp.bars.clone()].copy_from_slice(q); }
            continue;
        }
        let p = &vp.p;
        let dev = if i.yes(72) { developing(s.levels(vp.bars.clone()), p.step, i.v(56) / 100.0, m, i.yes(8)) } else {
            let (mut pv, mut n) = (0.0, 0.0);
            let l = s.levels(vp.bars.clone());
            (0..vp.bars.len()).map(|k| {
                for x in l.get(k).into_iter().flatten() { pv += x.px as f64 * x.vol() as f64; n += x.vol() as f64; }
                [p.px(p.poc) as f64, p.px(p.vah) as f64, p.px(p.val) as f64, if n > 0.0 { pv / n } else { p.vwap }]
            }).collect()
        };
        for (k, x) in vp.bars.clone().zip(dev) { for (a, x) in arr.iter_mut().zip(x) { a[k] = x * tick; } }
    }
    ((2..6).zip(arr).collect(), key)
}
const METHODS: [Method; 6] = [Method::Total, Method::Bid, Method::Ask, Method::Delta, Method::Diagonal, Method::Trades];

#[allow(clippy::too_many_arguments)]
fn vbp_draw(c: &mut impl crate::tools::Paint, g: &Geo, i: &In, out: &Out, s: &Series, tick: f64, fmt: usize, edge: &dyn Fn(f32) -> f32, shift: f32) {
    let v = &out.vbp;
    let lines_only = i.pick(30) == 1;
    let with_lines = i.pick(30) == 2;
    let f = font(g, i.v(110).max(6.0) as i32);
    let big_n = i.yes(105);
    let spans: Vec<(Range<usize>, f64, f64)> = v.iter().map(|p| (p.bars.clone(), p.p.lo_px as f64 * tick, p.p.hi_px as f64 * tick)).collect();
    let top_all = v.iter().filter(|p| i.pick(33) == 0 || edge(p.bars.end as f32) > g.r.x as f32 && edge(p.bars.start as f32) < g.r.r() as f32).map(|p| p.p.rows.iter().map(|r| r.vol()).max().unwrap_or(1)).max().unwrap_or(1) as f64;
    let solid = if i.yes(52) { 1.0 - i.v(53) as f32 / 100.0 } else { 0.92 };
    let method = METHODS[i.pick(48).min(5)];
    for (k, vp) in v.iter().enumerate() {
        let p = &vp.p;
        let (x0, x1) = vbp_ends(g, i, vp, edge);
        let ext = |mode: usize, price: f64| match mode { 1 => Some((x0, x1)), 2 => Some((x0, g.r.r() as f32)), 3 => Some((x0, until(price, &spans, k, s, i.pick(7) == 1, tick).map_or(g.r.r() as f32, |b| (edge(b as f32) + edge(b as f32 + 1.0)) / 2.0))), 4 => Some((g.r.x as f32, g.r.r() as f32)), _ => None };
        if x1 < g.r.x as f32 && i.pick(58) < 2 && i.pick(55) < 2 && i.pick(108) < 2 && !i.yes(72) { continue; }
        if x0 > g.r.r() as f32 { continue; }
        let vals = p.values(method);
        let max = if i.yes(109) { top_all } else { vals.iter().fold(1.0, |a: f64, b| a.max(b.abs())) };
        let wide = vbp_wide(g, i, vp, x0, x1, edge);
        let right = i.yes(45);
        let base = if i.yes(68) && vp.open { g.r.r() as f32 - shift - if right { 0.0 } else { wide } } else if right { x1 } else { x0 };
        let y = |r: f64| g.y((p.lo as f64 + r) * p.step as f64 * tick);
        let total = p.total() as f64;
        if !lines_only {
            let pk = if i.pick(64) > 0 { p.peaks(i.v(65) as usize, i.yes(67)) } else { vec![] };
            let (sg_ba, sg_fill, sg_va, sg_eve, sg_vb, sg_pb) = (i.area(6), i.area(8), i.area(9), i.area(11), i.area(20), i.area(21));
            let eve = s.opts.sess.is_evening(s.time[vp.bars.start] as i64);
            let col = i.pick(49);
            let poc_v = p.rows[p.poc].vol().max(1) as f64;
            let mut prev: Option<(f32, f32)> = None;
            for (r, row) in p.rows.iter().enumerate() {
                let (yb, yt) = (y(r as f64 - 0.5), y(r as f64 + 0.5));
                let (yt, yb) = (yt.min(yb), yt.max(yb));
                if yb < g.r.y as f32 || yt > g.r.b() as f32 || vals[r] == 0.0 { continue; }
                let len = (vals[r].abs() / max) as f32 * wide;
                let h = (yb.round() - yt.round()).max(1.0) as i32;
                let gap = i32::from(h >= 4);
                let bar = |a: f32, b: f32| { let (a, b) = if right { (base - b, base - a) } else { (base + a, base + b) }; rect(a.round() as i32, yt.round() as i32, ((b.round() - a.round()) as i32).max(1), h - gap) };
                let in_va = r >= p.val && r <= p.vah;
                let hi_va = i.yes(54) && in_va && (!i.yes(71) || r == p.val || r == p.vah);
                let hi_poc = i.yes(57) && r == p.poc;
                let a = if i.pick(61) == 3 { solid * 0.45 } else { solid };
                if i.pick(61) == 1 {
                    let e = if right { base - len } else { base + len };
                    let ym = (yt + yb) / 2.0;
                    if let Some((px, py)) = prev { c.line(px, py, e, ym, sg_fill.width.max(1.0) as f32 * g.s, sg_fill.color2, 0.95); }
                    prev = Some((e, ym));
                    continue;
                }
                let mut fill = if eve { sg_eve.color2 } else { sg_fill.color2 };
                if hi_va { fill = sg_va.color; }
                if i.yes(73) {
                    let n = i.v(84).clamp(1.0, 10.0);
                    fill = i.v(74 + ((1.0 - row.vol() as f64 / poc_v) * n).min(n - 1.0) as u32) as Rgb;
                }
                let (bid, ask) = (row.bid as f32, row.ask as f32);
                let two = |s: &Sub| (s.color, s.color2);
                let (cb, ca) = if hi_poc { two(&sg_pb) } else if hi_va { two(&sg_vb) } else { two(&sg_ba) };
                match col {
                    1 if method == Method::Total && !i.yes(73) => {
                        let m = len * bid / (bid + ask).max(1.0);
                        c.fill_a(bar(0.0, m), cb, a);
                        c.fill_a(bar(m, len), ca, a);
                    }
                    2 | 5 if !i.yes(73) => {
                        c.fill_a(bar(0.0, len), fill, a * 0.55);
                        let d = if col == 5 { ask - if r > 0 { p.rows[r - 1].bid as f32 } else { 0.0 } } else { ask - bid };
                        let of = if i.yes(111) { wide * i.v(112) as f32 / 100.0 * d.abs() / max as f32 } else { len * d.abs() / (bid + ask).max(1.0) };
                        c.fill_a(bar(0.0, of), if d >= 0.0 { ca } else { cb }, a);
                    }
                    3 | 4 if !i.yes(73) => {
                        let (big, cc) = if ask >= bid { (ask, ca) } else { (bid, cb) };
                        c.fill_a(bar(0.0, len), if col == 3 { cc } else { fill }, if col == 3 { a } else { a * 0.55 });
                        if col == 4 { c.fill_a(bar(0.0, len * big / (bid + ask).max(1.0)), cc, a); }
                    }
                    _ if i.pick(61) == 2 => c.round(bar(0.0, len), 0, None, Some(fill)),
                    _ => c.fill_a(bar(0.0, len), if hi_poc { sg_pb.color } else if vals[r] < 0.0 { cb } else { fill }, a),
                }
                if i.yes(50) && h >= 6 && col > 0 { c.round(bar(0.0, len), 0, None, Some(sg_fill.color)); }
                if pk.iter().any(|q| q.0 == r && (q.1 && i.pick(64) != 3 || !q.1 && i.pick(64) != 2)) && i.pick(64) < 4 {
                    let up = pk.iter().any(|q| q.0 == r && q.1);
                    let price = p.px(r) as f64 * tick;
                    if let Some((a, b)) = ext(i.pick(70) + 1, price) { let q = i.sg(if up { 18 } else { 19 }); c.styled(a, g.y(price), b, g.y(price), q.width as f32 * g.s, q.line as u32, q.color, 0.85); }
                }
                let kind = i.pick(46);
                if kind > 0 && h >= (f.px * 9 / 10) && row.vol() as f64 >= i.v(125) {
                    let (b, a, t) = (row.bid as f64, row.ask as f64, row.vol() as f64);
                    let dg = a - if r > 0 { p.rows[r - 1].bid as f64 } else { 0.0 };
                    let u = |x: f64| units(x, big_n);
                    let txt = match kind {
                        1 => u(t), 2 => if r == p.poc { u(t) } else { String::new() }, 3 => format!("{} x {}", u(b), u(a)), 4 => u(a - b), 5 => u(row.n as f64), 6 => u(b - a), 7 => format!("{}, {}", u(a - b), u(t)),
                        8 => if r == 0 || r + 1 == p.rows.len() { u(t) } else { String::new() }, 9 => format!("{:.0}%", t / poc_v * 100.0), 10 => format!("{:.1}%", t / total * 100.0), 11 => format!("{:.0}%", (a - b) / t.max(1.0) * 100.0),
                        12 => format!("{} ({})", u(t), show(p.px(r) as f64 * tick, fmt)), 13 | 14 => u(dg), 15 => u(b), _ => u(a),
                    };
                    let q = bar(0.0, len);
                    let tc = i.sg(7).color;
                    let (z, al) = if i.yes(60) != right { (rect(q.x + 4, q.y, 400, q.h), Align::Left) } else { (rect(q.r() - 404, q.y, 400, q.h), Align::Right) };
                    c.text_in(z, &txt, f, tc, al);
                }
            }
            if i.yes(63) { let q = i.sg(17); let r = rect(x0 as i32, y(p.rows.len() as f64 - 0.5) as i32, (x1 - x0) as i32, (y(-0.5) - y(p.rows.len() as f64 - 0.5)) as i32); c.styled(r.x as f32, r.y as f32, r.r() as f32, r.y as f32, g.s, q.line as u32, q.color, 0.8); c.styled(r.x as f32, r.b() as f32, r.r() as f32, r.b() as f32, g.s, q.line as u32, q.color, 0.8); }
        }
        let force = usize::from(lines_only || with_lines);
        for (no, mode, price) in [(2, i.pick(58), p.px(p.poc) as f64), (3, i.pick(55), p.px(p.vah) as f64), (4, i.pick(55), p.px(p.val) as f64), (5, i.pick(108), p.vwap)] {
            let q = i.sg(no);
            if q.style == 5 || q.style == 4 { continue; }
            if let (true, Some(a)) = (i.yes(72), out.arr.get(&no)) {
                let mid = |k: usize| (edge(k as f32) + edge(k as f32 + 1.0)) / 2.0;
                let mut prev: Option<(f32, f32)> = None;
                for k in vp.bars.clone().filter(|k| edge(*k as f32 + 2.0) >= g.r.x as f32 && edge(*k as f32 - 1.0) <= g.r.r() as f32) {
                    let at = a.get(k).filter(|v| v.is_finite()).map(|v| (mid(k), g.y(*v)));
                    if let (Some(p), Some(n)) = (prev, at) { c.styled(p.0, p.1, n.0, n.1, q.width.max(1.0) as f32 * g.s, q.line as u32, q.color, 0.95); }
                    prev = at;
                }
            }
            let pr = price * tick;
            if let Some((a, b)) = ext(mode.max(force), pr) {
                c.styled(a, g.y(pr), b, g.y(pr), q.width as f32 * g.s, q.line as u32, q.color, 0.95);
                if q.value_label || q.name_label {
                    let t = format!("{}{}", if q.name_label { ["POC ", "VAH ", "VAL ", "VWAP "][no as usize - 2] } else { "" }, show(pr, fmt));
                    c.text_in(rect(b as i32 - 200, g.y(pr) as i32 - f.px - 4, 196, f.px + 4), &t, f, q.color, Align::Right);
                }
            }
        }
        if i.yes(102) && p.sd.is_finite() {
            for (no, m) in [(12, 0.0), (13, 1.0), (14, -1.0), (15, 2.0), (16, -2.0)] {
                let (q, pr) = (i.sg(no), (p.mean + m * p.sd) * tick);
                c.styled(x0, g.y(pr), x1, g.y(pr), q.width.max(1.0) as f32 * g.s, q.line as u32, q.color, 0.9);
            }
        }
        if i.pick(5) > 0 {
            let names = &i.d.inputs.iter().find(|x| x.no == 94).unwrap().choices;
            let items: Vec<(String, String)> = (94..98).map(|n| i.pick(n)).filter(|n| *n > 0).map(|n| (names[n].clone(), vbp_value(n, vp, s, tick, fmt, i))).collect();
            values_box(c, g, &items, i.pick(5), i.pick(6), x0, y(p.rows.len() as f64), y(-1.0), i.sg(7).color, f);
        }
    }
}

pub fn vbp_value(n: usize, v: &Vp, s: &Series, tick: f64, fmt: usize, i: &In) -> String {
    let p = &v.p;
    let (up, dn) = (p.sum(p.poc + 1..p.rows.len()), p.sum(0..p.poc));
    let d = |r: af_chart::profile::VRow| r.ask as f64 - r.bid as f64;
    let all = p.sum(0..p.rows.len());
    let last = (row_of(s.bars[v.bars.end - 1].c, p.step) - p.lo).clamp(0, p.rows.len() as i64 - 1) as usize;
    let below = p.sum(0..last).vol() as f64;
    let t = p.total() as f64;
    let at = |k: usize| { crate::draw::date_time(s.local(k)) };
    let px = |x: f64| show(x * tick, fmt);
    match n {
        1 => bigv(t),
        2 => format!("{:.0}", d(all)),
        3 => px(p.px(p.poc) as f64),
        4 => px(p.vwap),
        5 => px(p.px(p.vah) as f64),
        6 => px(p.px(p.val) as f64),
        7 => bigv(up.vol() as f64),
        8 => bigv(dn.vol() as f64),
        9 => bigv(t - below),
        10 => bigv(below),
        11 => format!("{:.0}", d(up)),
        12 => format!("{:.0}", d(dn)),
        13 => format!("{:.2}", (up.vol() as f64 - dn.vol() as f64) / t.max(1.0) * 100.0),
        14 => px(p.hi_px as f64),
        15 => px(p.lo_px as f64),
        16 => at(v.bars.start),
        17 => at(v.bars.end - 1),
        18 => { let m = (s.bars[v.bars.end - 1].ts - s.bars[v.bars.start].ts) / 60_000_000_000; format!("{}h {:02}m", m / 60, m % 60) }
        19 => i.d.name.clone(),
        20 => i.s.id.to_string(),
        21 => px((p.hi_px - p.lo_px) as f64),
        22 => vol(p.rows[p.poc].vol() as f64),
        23 => format!("{}x{}", bigv(all.bid as f64), bigv(all.ask as f64)),
        _ => String::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn values_box(c: &mut impl crate::tools::Paint, g: &Geo, items: &[(String, String)], mode: usize, pos: usize, x: f32, top: f32, bot: f32, col: Rgb, f: af_ui::Font) {
    if items.is_empty() { return; }
    let labels = mode <= 2;
    let v: Vec<String> = items.iter().map(|(a, b)| if labels { format!("{a}: {b}") } else { b.clone() }).collect();
    let v = if mode == 1 || mode == 3 { vec![v.join("   ")] } else { v };
    let h = f.px + 5;
    let y = match pos { 0 => top as i32 - h * v.len() as i32 - 4, 1 => bot as i32 + 4, _ => g.r.b() - h * v.len() as i32 - 4 };
    for (k, t) in v.iter().enumerate() { c.text(x as i32 + 2, y + k as i32 * h, t, f, col); }
}

pub struct Cols {
    pub x: Vec<(f32, f32)>,
    pub letter: f32,
}
pub fn tpo_cols(i: &In, t: &[Tp], g: &Geo, off: i32, shift: f32, vol: bool) -> Cols {
    let letter = g.sp.clamp(2.0, 40.0);
    let width = |p: &Tp| (tpo_letters(i, p, vol) * letter).max(46.0 * g.s);
    let mut x = vec![(0.0, 0.0); t.len()];
    let mut r = g.r.r() as f32 - letter * 2.0 + shift;
    for k in (0..t.len()).rev() {
        let w = width(&t[k]);
        if (t.len() - 1 - k) as i32 >= off { r -= w; x[k] = (r, w); } else { x[k] = (f32::MAX / 4.0, w); }
    }
    Cols { x, letter }
}

fn tpo_letters(i: &In, p: &Tp, vol: bool) -> f32 {
    let m = p.p.count.iter().copied().max().unwrap_or(1) as f32;
    let own = p.p.subs.len() as f32;
    let w = match p.style { 1 => own, 2 => own + m + 1.0, _ => m };
    w + if vol { (w * i.v(25) as f32 / 100.0).max(i.v(45) as f32) } else { 0.0 } + 2.5
}
pub fn tpo_cols_time(i: &In, t: &[Tp], g: &Geo, vol: bool, edge: &dyn Fn(f32) -> f32) -> Cols {
    let (l, r) = (g.r.x as f32 + 16.0 * g.s, g.r.r() as f32);
    let ends: Vec<(f32, f32)> = t.iter().map(|p| (edge(p.p.bars.start as f32), edge(p.p.bars.end as f32))).map(|(a, b)| if b > l && a < r { (a.max(l), b.min(r)) } else { (a, b) }).collect();
    let best = t.iter().zip(&ends).filter(|(_, e)| e.1 > l && e.0 < r).max_by(|a, b| (a.1.1 - a.1.0).total_cmp(&(b.1.1 - b.1.0)));
    let letter = best.map_or(2.0, |(p, e)| (e.1 - e.0) / tpo_letters(i, p, vol)).clamp(2.0, 14.0 * g.s);
    Cols { x: t.iter().zip(&ends).map(|(p, e)| (e.0, (tpo_letters(i, p, vol) * letter).min(e.1 - e.0))).collect(), letter }
}

const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXabcdefghijklmnopqrstuvwx";

#[allow(clippy::too_many_arguments)]
pub fn tpo_draw<P: crate::tools::Paint>(c: &mut P, g: &Geo, i: &In, t: &[Tp], cols: &Cols, s: &Series, tick: f64, fmt: usize, vol: Option<&In>) {
    let seq: Vec<char> = i.s.texts.get(&(i.d.inputs.len() - 1)).map(String::as_str).filter(|x| !x.is_empty()).unwrap_or(LETTERS).chars().collect();
    let (body, va, poc) = (i.sg(13), i.sg(15), i.sg(14));
    let step_px = |p: &TpoProfile| g.span(p.step as f64 * tick);
    let spans: Vec<(f64, f64)> = t.iter().map(|p| (p.p.px(0) as f64 * tick, p.p.px(p.p.count.len() - 1) as f64 * tick)).collect();
    for (k, tp) in t.iter().enumerate() {
        let (x0, w) = cols.x[k];
        let p = &tp.p;
        let y = |row: i64| g.y(row as f64 * p.step as f64 * tick);
        let x_end = |mode: usize, price: f64| match mode {
            1 => Some(x0 + w - cols.letter),
            2 | 4 => Some(g.r.r() as f32),
            3 => Some((k + 1..t.len()).find(|j| spans[*j].0 <= price && spans[*j].1 >= price).map_or(g.r.r() as f32, |j| cols.x[j].0)),
            _ => None,
        };
        if x0 > g.r.r() as f32 { continue; }
        let seen = x0 + w > g.r.x as f32;
        if !seen && [14, 15, 46, 49].iter().all(|n| i.pick(*n) < 2) { continue; }
        let h = step_px(p);
        let grp = (1.0 / h.max(0.01)).ceil().max(1.0) as i64;
        let lw = cols.letter;
        let letters = i.pick(19) == 1 && h >= 5.0 * g.s && lw >= 4.0 * g.s;
        let fs = if i.v(20) > 0.0 { (i.v(20) as f32 * 1.25 * g.s).min(h * 1.15) } else { h * 1.1 }.min(lw * 1.7) as i32;
        let f = af_ui::Font { face: "Consolas", px: fs.max(6), weight: 600 };
        let nsub = p.subs.len();
        let color = |n: usize, inside: bool, row: i64| -> Rgb {
            let pal = |j: usize| i.v(81 + (j % 18) as u32) as Rgb;
            let base = match i.pick(17) { 1 => pal(p.subs[n].letter as usize), 2 => pal(k), 3 => pal(((s.day[p.bars.start] as i64 + 3).rem_euclid(7)) as usize), 4 if p.evening => body.color2, _ => body.color };
            if i.yes(125) {
                let v = tp.vol.as_ref().map_or(0.0, |v| { let q = row_of(row * p.step, v.step) - v.lo; v.rows.get(q.max(0) as usize).map_or(0.0, |r| r.vol() as f64) / v.rows[v.poc].vol().max(1) as f64 });
                let n = i.v(126).max(1.0);
                return lerp(body.color, 0xff4d73, ((v * n).ceil() / n) as f32);
            }
            let q = if i.yes(10) && inside && i.pick(17) == 0 { va.color } else { base };
            if i.yes(18) { lerp(lerp(q, g.back, 0.65), q, (n as f32 + 1.0) / nsub as f32) } else { q }
        };
        let show_std = tp.style != 1;
        let show_own = tp.style != 0;
        let std_left = i.yes(124);
        let maxc = p.count.iter().copied().max().unwrap_or(1) as f32;
        let own_x = if show_std && std_left { x0 + (maxc + 1.0) * lw } else { x0 };
        let std_x = if show_own && show_std && !std_left { x0 + (nsub as f32 + 1.0) * lw } else { x0 };
        let pocs = p.lo + p.poc as i64;
        if seen {
            let cell = |c: &mut P, x: f32, row: i64, n: usize, hl: Option<Rgb>| {
                let inside = row >= p.lo + p.val as i64 && row <= p.lo + p.vah as i64;
                let cc = hl.unwrap_or_else(|| if i.yes(48) && row == pocs && letters { poc.color } else { color(n, inside, row) });
                let yc = y(row);
                if letters {
                    let ch = seq.get(p.subs[n].letter as usize % seq.len()).copied().unwrap_or('?').to_string();
                    let q = rect(x as i32, (yc - h / 2.0) as i32, lw as i32 + 1, h.ceil() as i32);
                    if i.yes(121) { c.fill_a(q, cc, 1.0); }
                    if !i.yes(27) && inside && i.yes(10) { c.fill_a(q, va.color2, 1.0); }
                    c.text_in(q, &ch, f, if i.yes(121) { g.back } else { cc }, Align::Center);
                } else if i.pick(19) == 2 {
                    c.fill_a(rect(x as i32, yc as i32, lw.ceil() as i32, 1.max(h as i32 / 3)), cc, 1.0);
                } else {
                    let edge = |r: i64| g.y((r as f64 - 0.5) * p.step as f64 * tick).round() as i32;
                    let (e0, e1) = (edge(row + grp).min(edge(row)), edge(row + grp).max(edge(row)));
                    let hh = (e1 - e0).max(1);
                    let gx = if lw >= 5.0 { 1 } else { 0 };
                    c.fill_a(rect(x as i32, e0, (lw as i32 - gx).max(1), if hh >= 4 { hh - 1 } else { hh }), cc, 1.0);
                }
            };
            let mut row = p.lo;
            let hi = p.lo + p.count.len() as i64;
            while row < hi {
                let top = (row + grp).min(hi);
                let yc = y(row);
                if yc >= g.r.y as f32 - h && yc <= g.r.b() as f32 + h {
                    let mut col = 0;
                    for (n, sb) in p.subs.iter().enumerate() {
                        if sb.hi < row || sb.lo >= top { continue; }
                        let hl = if i.yes(28) && sb.open == row { Some(i.sg(24).color) } else if i.yes(112) && sb.close == row { Some(i.sg(33).color) } else if i.yes(33) && (sb.hi + sb.lo) / 2 == row { Some(i.sg(30).color) } else { None };
                        if show_std { cell(c, std_x + col as f32 * lw, row, n, hl); }
                        if show_own { cell(c, own_x + n as f32 * lw, row, n, hl); }
                        col += 1;
                    }
                }
                row = top;
            }
            let wide = maxc * lw;
            if i.yes(48) && show_std && !letters { c.fill_a(rect(std_x as i32, y(pocs) as i32, (p.count[p.poc] as f32 * lw) as i32, (1.5 * g.s).max(1.0) as i32), poc.color, 1.0); }
            let bar = |c: &mut P, x: f32, lo: i64, hi: i64, w: f32, cc: Rgb| c.fill_a(rect(x as i32, (y(hi) - h / 2.0) as i32, (w * g.s).max(1.0) as i32, ((y(lo) - y(hi)).abs() + h).max(2.0) as i32), cc, 1.0);
            if i.v(21) > 0.0 { bar(c, x0 - 5.0 * g.s, tp.ib.1, tp.ib.0, 2.5, i.sg(21).color); }
            let range = |a: Nanos, b: Nanos| { let v = &s.bars[p.bars.clone()]; v.iter().filter(|x| x.ts >= a && x.ts < b).fold((i64::MAX, i64::MIN), |m, x| (m.0.min(row_of(x.l, p.step)), m.1.max(row_of(x.h, p.step)))) };
            let end = s.bars[p.bars.end - 1].ts + 60_000_000_000;
            if i.yes(42) { let r = range(p.start, p.start + i.v(43) as i64 * 60_000_000_000); if r.0 <= r.1 { bar(c, x0 - 9.0 * g.s, r.0, r.1, 2.5, i.sg(25).color); } }
            if i.yes(122) { let r = range(end - i.v(123) as i64 * 60_000_000_000, end); if r.0 <= r.1 { bar(c, x0 - 13.0 * g.s, r.0, r.1, 2.5, i.sg(35).color); } }
            let ibr = (tp.ib.0 - tp.ib.1) as f64;
            for (no, sg) in [(30, 22), (31, 23), (101, 26), (102, 27)] {
                let (pc, q) = (i.v(no) / 100.0, i.sg(sg));
                if pc <= 0.0 { continue; }
                let (u, d) = (g.y((tp.ib.0 as f64 + ibr * pc) * p.step as f64 * tick), g.y((tp.ib.1 as f64 - ibr * pc) * p.step as f64 * tick));
                if i.pick(108) & 1 == 1 {
                    c.styled(x0, u, x0 + w - lw, u, (q.width * 0.6).max(1.0) as f32 * g.s, q.line as u32, q.color, 0.85);
                    c.styled(x0, d, x0 + w - lw, d, (q.width * 0.6).max(1.0) as f32 * g.s, q.line as u32, q.color2, 0.85);
                }
                if i.pick(108) >= 2 {
                    c.fill_a(rect((x0 - 5.0 * g.s) as i32, u as i32, (1.5 * g.s) as i32, (y(tp.ib.0) - u) as i32), q.color, 1.0);
                    c.fill_a(rect((x0 - 5.0 * g.s) as i32, y(tp.ib.1) as i32, (1.5 * g.s) as i32, (d - y(tp.ib.1)) as i32), q.color2, 1.0);
                }
            }
            let mark = |c: &mut P, px: i64, cc: Rgb| c.fill_a(rect(std_x as i32, g.y(px as f64 * tick) as i32, (lw.max(6.0 * g.s)) as i32, (2.0 * g.s) as i32), cc, 1.0);
            let st = p.stats(i.v(21) as usize, i.yes(47), i.pick(44) == 1);
            if i.yes(29) { mark(c, st.midpoint as i64, i.sg(19).color); }
            if i.yes(9) { mark(c, p.open, i.sg(18).color); }
            if i.yes(111) { mark(c, p.last, i.sg(32).color); }
            let lr = row_of(p.last, p.step);
            let at = std_x + p.count.get((lr - p.lo).max(0) as usize).map_or(0.0, |n| *n as f32) * lw + 3.0 * g.s;
            let (ly, z) = (g.y(p.last as f64 * tick), 5.0 * g.s);
            c.poly(&[(at, ly), (at + z * 1.4, ly - z), (at + z * 1.4, ly + z)], i.sg(20).color, 1.0);
            if i.yes(8) { c.text(x0 as i32, y(p.lo) as i32 + (h as i32) + 3, &format!("{}", st.total), font(g, 11), body.color); }
            if let (Some(vi), Some(v)) = (vol, &tp.vol) {
                let vx = x0 + if tp.style == 0 { wide } else if tp.style == 1 { nsub as f32 * lw } else { (nsub as f32 + maxc + 1.0) * lw } + lw * 1.5 + 6.0 * g.s;
                let vw = (x0 + w - lw - vx).max(4.0);
                let max = v.rows.iter().map(|r| r.vol()).max().unwrap_or(1).max(1) as f32;
                let (fc, vc, ba) = (vi.sg(8).color2, vi.sg(9).color, vi.sg(6));
                for (r, x) in v.rows.iter().enumerate() {
                    let (a, b) = (g.y((v.px(r) as f64 + v.step as f64 / 2.0) * tick), g.y((v.px(r) as f64 - v.step as f64 / 2.0) * tick));
                    if b < g.r.y as f32 || a > g.r.b() as f32 { continue; }
                    let q = rect(vx as i32, a.round() as i32, ((x.vol() as f32 / max * vw) as i32).max(1), ((b.round() - a.round()) as i32).max(1));
                    if vi.pick(49) == 1 {
                        let m = (q.w as f32 * x.bid as f32 / x.vol().max(1) as f32) as i32;
                        c.fill_a(rect(q.x, q.y, m, q.h), ba.color, 1.0);
                        c.fill_a(rect(q.x + m, q.y, q.w - m, q.h), ba.color2, 1.0);
                    } else {
                        c.fill_a(q, if r >= v.val && r <= v.vah { vc } else { fc }, 1.0);
                    }
                }
                if vi.pick(64) > 0 {
                    let (n, ends) = if i.yes(119) { (i.v(106), i.yes(107)) } else { (vi.v(65), vi.yes(67)) };
                    for (r, up) in v.peaks(n as usize, ends) {
                        if vi.pick(64) == 4 || !up && vi.pick(64) == 2 || up && vi.pick(64) == 3 { continue; }
                        let price = v.px(r) as f64 * tick;
                        if let Some(e) = x_end(vi.pick(70) + 1, price) { let q = vi.sg(if up { 18 } else { 19 }); c.styled(if vi.pick(70) == 3 { g.r.x as f32 } else { vx }, g.y(price), e, g.y(price), q.width as f32 * g.s, q.line as u32, q.color, 0.85); }
                    }
                }
                let yp = g.y(v.px(v.poc) as f64 * tick) as i32;
                c.fill_a(rect(vx as i32, yp, vw as i32, 1), vi.sg(2).color, 1.0);
            }
            if i.pick(113) > 0 && (!i.yes(120) || k + 1 == t.len()) {
                let names = &i.d.inputs.iter().find(|x| x.no == 115).unwrap().choices;
                let items: Vec<(String, String)> = (115..119).map(|n| i.pick(n)).filter(|n| *n > 0).map(|n| (names[n].clone(), tpo_value(n, tp, s, tick, fmt, i))).collect();
                values_box(c, g, &items, i.pick(113), i.pick(114), x0, y(hi), y(p.lo - 1), body.color, font(g, 11));
            }
        }
        let start = std_x + maxc * lw;
        let line = |c: &mut P, mode: usize, row: i64, sg: u32, second: bool| {
            let price = row as f64 * p.step as f64 * tick;
            if let Some(e) = x_end(mode, price) { let q = i.sg(sg); c.styled(start.min(e), g.y(price), e, g.y(price), (q.width * 0.6).max(1.0) as f32 * g.s, q.line as u32, if second { q.color2 } else { q.color }, 0.9); }
        };
        for r in [p.vah, p.val] { line(c, i.pick(14), p.lo + r as i64, 16, false); }
        line(c, i.pick(15), pocs, 17, false);
        if i.pick(46) > 0 { for (r, n) in p.count.iter().enumerate() { if *n == 1 && r > 0 && r + 1 < p.count.len() { line(c, i.pick(46), p.lo + r as i64, 31, false); } } }
        if i.pick(49) > 0 {
            let near = i.v(50) as i64;
            let ends = |t: &TpoProfile| (t.lo + t.count.len() as i64 - 1, t.lo);
            let (hi, lo) = ends(p);
            let same = |top: bool| i.pick(51) != 2 && *p.count.get(if top { p.count.len() - 1 } else { 0 }).unwrap_or(&0) > 1;
            let prior = |top: bool| i.pick(51) != 1 && k > 0 && { let (a, b) = ends(&t[k - 1].p); (if top { a - hi } else { b - lo }).abs() <= near };
            if same(true) || prior(true) { line(c, i.pick(49), hi, 34, false); }
            if same(false) || prior(false) { line(c, i.pick(49), lo, 34, true); }
        }
        if i.pick(104) > 0 {
            let w: Vec<f64> = p.count.iter().map(|x| *x as f64).collect();
            for (r, up) in peaks(&w, i.v(106) as usize, i.yes(107)) {
                if up && i.pick(104) != 3 || !up && i.pick(104) != 2 { line(c, i.pick(105) + 1, p.lo + r as i64, if up { 28 } else { 29 }, false); }
            }
        }
    }
}

pub fn tpo_value(n: usize, t: &Tp, s: &Series, tick: f64, fmt: usize, i: &In) -> String {
    let p = &t.p;
    let st = p.stats(i.v(21) as usize, i.yes(47), i.pick(44) == 1);
    let px = |x: f64| show(x * tick, fmt);
    let q = |r: usize| px(p.px(r) as f64);
    let v = t.vol.as_ref();
    let vol = |f: &dyn Fn(&VolProfile) -> f64| v.map_or(String::new(), |v| px(f(v)));
    let side = |poc: i64| v.map_or(String::new(), |v| { let k = (row_of(poc, v.step) - v.lo).clamp(0, v.rows.len() as i64 - 1) as usize; format!("{} / {}", bigv(v.sum(k + 1..v.rows.len()).vol() as f64), bigv(v.sum(0..k).vol() as f64)) });
    let or = { let e = p.start + i.v(43) as i64 * 60_000_000_000; s.bars[p.bars.clone()].iter().filter(|b| b.ts < e).fold((i64::MIN, i64::MAX), |m, b| (m.0.max(b.h), m.1.min(b.l))) };
    let ibr = (st.ib_hi - st.ib_lo) as f64;
    let ex = i.v(30) / 100.0;
    let (ab, tot) = ((st.above + st.below).max(1) as f64, st.total as f64);
    match n {
        1 => crate::draw::date_time(s.local(p.bars.start)),
        2 => px(p.open as f64),
        3 => px(p.last as f64),
        4 => px(or.0 as f64),
        5 => px(or.1 as f64),
        6 => px(st.ib_hi as f64),
        7 => px(st.ib_lo as f64),
        8 => format!("{}", (st.ib_hi - st.ib_lo) / p.step),
        9 => format!("{:.0}%", i.v(30)),
        10 => px(st.ib_hi as f64 + ibr * ex),
        11 => px(st.ib_lo as f64 - ibr * ex),
        12 => format!("{:.0}%", i.v(13)),
        13 => format!("{}", st.total),
        14 => px(st.midpoint),
        15 => q(p.poc),
        16 => q(p.vah),
        17 => q(p.val),
        18 => format!("{} / {}", st.above, st.below),
        19 => format!("{:.2}% / {:.2}%", st.above as f64 / ab * 100.0, st.below as f64 / ab * 100.0),
        20 => v.map_or(String::new(), |v| format!("{}", v.total())),
        21 => vol(&|v| v.px(v.poc) as f64),
        22 => vol(&|v| v.px(v.vah) as f64),
        23 => vol(&|v| v.px(v.val) as f64),
        24 => v.map_or(String::new(), |v| side(v.px(v.poc))),
        25 => format!("{:.2}", tot / p.count.len() as f64),
        26 => px(st.avg_range),
        27 => format!("{}", st.rotation),
        28 => px((p.px(p.vah) - p.px(p.val)) as f64),
        29 => vol(&|v| (v.px(v.vah) - v.px(v.val)) as f64),
        30 => q(p.count.len() - 1),
        31 => px(st.pct[3]),
        32 => px(st.pct[2]),
        33 => px(st.mean),
        34 => px(st.median),
        35 => px(st.mode),
        36 => px(st.pct[1]),
        37 => px(st.pct[0]),
        38 => q(0),
        39 => px((p.px(p.count.len() - 1) - p.px(0)) as f64),
        40 => px(st.sd),
        41 => format!("{:.4}", st.sd / st.mean),
        42 => px(st.sd / tot.sqrt()),
        43 => side(p.px(p.poc)),
        _ => String::new(),
    }
}

pub fn tpo_at(cols: &Cols, x: f32) -> Option<usize> {
    cols.x.iter().position(|c| x >= c.0 - 14.0 && x < c.0 + c.1 - 14.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_chart::bars::{Opts, Period};
    use af_core::Bar;

    fn set(d: &Def) -> StudySet {
        StudySet { inputs: d.inputs.iter().map(|i| i.def).collect(), subs: d.subs.iter().map(|s| s.3.clone()).collect(), ..Default::default() }
    }
    fn put(d: &Def, s: &mut StudySet, no: u32, v: f64) {
        s.inputs[d.inputs.iter().position(|i| i.no == no).unwrap()] = v;
    }
    fn series() -> Series {
        let mut s = Series::new(Period::Secs(60), Opts::default());
        for d in 0..3i64 { for m in 0..100i64 { s.push(&Bar::tick((d * 86_400 + m * 60) * 1_000_000_000, 1000 + d * 50 + m % 20, 10, m % 2 == 0)); } }
        s
    }

    #[test]
    fn definitions_are_complete() {
        let (v, t) = (def(VBP), def(TPO));
        assert_eq!((v.inputs.len(), v.subs.len(), t.inputs.len(), t.subs.len()), (88, 19, 104, 30));
        let (vs, ts) = (set(&v), set(&t));
        let (vi, ti) = (In { d: &v, s: &vs }, In { d: &t, s: &ts });
        assert_eq!((vi.v(56), vi.v(32), vi.pick(49), vi.yes(8), vi.v(44)), (70.0, 2.0, 1, true, 70.0));
        assert_eq!((ti.v(5), ti.v(13), ti.v(21), ti.yes(48), ti.v(30), ti.pick(108)), (30.0, 70.0, 2.0, true, 50.0, 1));
        assert!(v.inputs.iter().filter(|i| i.kind == Kind::List).all(|i| (i.def as usize) < i.choices.len() && i.choices.len() > 1));
    }

    #[test]
    fn every_volume_period_type_gives_sensible_profiles() {
        let (d, s) = (def(VBP), series());
        let mut st = set(&d);
        let run = |st: &StudySet| vbp_periods(&In { d: &d, s: st }, &s, 10..50, &[]);
        assert_eq!(run(&st), [10..50]);
        put(&d, &mut st, 33, 2.0);
        assert_eq!(run(&st), [0..100, 100..200, 200..300]);
        put(&d, &mut st, 4, 2.0);
        assert_eq!(run(&st), [100..200, 200..300]);
        put(&d, &mut st, 34, 0.0);
        put(&d, &mut st, 35, 30.0);
        assert_eq!(run(&st)[..4], [100..130, 130..160, 160..190, 190..200]);
        put(&d, &mut st, 33, 1.0);
        assert_eq!(run(&st), [0..50, 50..100, 100..150, 150..200, 200..250, 250..300]);
        put(&d, &mut st, 33, 9.0);
        put(&d, &mut st, 31, 1.0);
        assert_eq!(run(&st), [200..250]);
        put(&d, &mut st, 31, 0.0);
        put(&d, &mut st, 33, 12.0);
        put(&d, &mut st, 38, 1.0);
        put(&d, &mut st, 39, 600.0);
        put(&d, &mut st, 41, 1199.0);
        assert_eq!(run(&st), [110..120, 210..220]);
        put(&d, &mut st, 33, 15.0);
        put(&d, &mut st, 2, 1000.0);
        assert_eq!(run(&st), [0..100, 100..200, 200..300]);
        for k in 0..18 {
            put(&d, &mut st, 33, k as f64);
            assert!(run(&st).iter().all(|r| r.end <= 300 && r.start < r.end), "type {k}");
        }
    }

    #[test]
    fn tpo_days_letters_splits_and_merges() {
        let (d, s) = (def(TPO), series());
        let mut st = set(&d);
        put(&d, &mut st, 1, 2.0);
        let run = |st: &StudySet| tpo_calc(&In { d: &d, s: st }, &s, &st.marks, None).iter().map(|t| (t.p.bars.clone(), t.p.subs.len())).collect::<Vec<_>>();
        assert_eq!(run(&st), [(0..100, 4), (100..200, 4), (200..300, 4)]);
        st.marks = vec![Mark::Merge(86_400 * 1_000_000_000), Mark::Split((2 * 86_400 + 1800) * 1_000_000_000)];
        assert_eq!(run(&st).into_iter().map(|x| x.0).collect::<Vec<_>>(), [0..200, 200..230, 230..300]);
    }

    #[test]
    fn developing_lines_end_at_the_profile_and_are_used_again() {
        let (d, mut s) = (def(VBP), series());
        let mut st = set(&d);
        put(&d, &mut st, 33, 2.0);
        put(&d, &mut st, 72, 1.0);
        let run = |st: &StudySet, s: &Series, old: &Out| { let i = In { d: &d, s: st }; let vbp = vbp_calc(&i, s, 0..0, &[]); let (arr, key) = vbp_lines(&i, s, 0.25, &vbp, old); Out { vbp, arr, key, ..Default::default() } };
        let a = run(&st, &s, &Out::default());
        for v in &a.vbp {
            let e = v.bars.end - 1;
            assert_eq!([2, 3, 4].map(|n| a.arr[&n][e]), [v.p.poc, v.p.vah, v.p.val].map(|r| v.p.px(r) as f64 * 0.25));
            assert!((a.arr[&5][e] - v.p.vwap * 0.25).abs() < 1e-9);
        }
        assert_eq!([2, 3, 4, 5].map(|n| a.arr[&n][0]), [250.0; 4]);
        s.push(&Bar::tick((2 * 86_400 + 100 * 60) * 1_000_000_000, 1100, 10, true));
        let (b, c) = (run(&st, &s, &a), run(&st, &s, &Out::default()));
        for n in 2..6 { assert_eq!(b.arr[&n], c.arr[&n]); }
        put(&d, &mut st, 72, 0.0);
        let f = run(&st, &s, &b);
        assert_eq!(f.arr[&2][0], f.arr[&2][99]);
    }

    #[test]
    fn profiles_on_the_heatmap_stay_in_the_window() {
        let (d, s) = (def(TPO), series());
        let st = set(&d);
        let i = In { d: &d, s: &st };
        let t = tpo_calc(&i, &s, &[], None);
        let g = Geo { r: rect(100, 0, 500, 300), lo: 0.0, hi: 1.0, log: false, inv: false, first: 0, end: 0, x0: 0.0, sp: 0.0, s: 1.0, back: 0, clock: Some((0, 1.0)) };
        let c = tpo_cols_time(&i, &t, &g, false, &|k| 400.0 + (k - 200.0) * 5.0);
        assert!(c.x[0].0 + c.x[0].1 < 100.0);
        assert_eq!((c.x[1].0, c.x[2].0), (116.0, 400.0));
        assert!(c.x[1].0 + c.x[1].1 <= 400.0 && c.x[2].0 + c.x[2].1 <= 600.0 && (2.0..=14.0).contains(&c.letter));
        let (vd, mut vs) = (def(VBP), set(&def(VBP)));
        put(&vd, &mut vs, 33, 2.0);
        let vi = In { d: &vd, s: &vs };
        let v = vbp_calc(&vi, &s, 0..0, &[]);
        assert_eq!(vbp_ends(&g, &vi, &v[1], &|k| 400.0 + (k - 200.0) * 5.0), (100.0, 400.0));
    }

    #[test]
    #[ignore]
    fn the_same_profiles_as_sierra() {
        let text = std::fs::read_to_string(std::env::var("AF_LINES").unwrap()).unwrap();
        let mut l = text.lines().map(|l| l.split(',').map(str::trim).collect::<Vec<_>>());
        let head = l.next().unwrap();
        let col = |n: &str| head.iter().position(|h| *h == n).unwrap();
        let cols = ["TPO POC", "TPO VAH", "TPO VAL", "Vol POC", "Vol Value Area High", "Vol Value Area Low"].map(col);
        let time = |r: &[&str]| { let d: Vec<i64> = r[0].split('/').map(|x| x.parse().unwrap()).collect(); let t: Vec<f64> = r[1].split(':').map(|x| x.parse().unwrap()).collect(); af_core::store::days_from_civil(d[0], d[1] as u32, d[2] as u32) * 86_400 + (t[0] * 3600.0 + t[1] * 60.0 + t[2]) as i64 };
        let rows: Vec<(i64, Vec<&str>)> = l.map(|r| (time(&r), r)).collect();
        let (from, to) = (rows[0].0 * 1_000_000_000, (rows.last().unwrap().0 + 60) * 1_000_000_000);
        let mut s = Series::new(Period::Secs(60), Opts { sess: af_chart::time::Session { start: 76_500, end: 76_499, ..Default::default() }, ..Default::default() });
        af_dtc::scid::each(std::path::Path::new(&std::env::var("AF_SCID").unwrap()), 0.25, from, &mut |b| if b.ts < to { s.push(&b); }).unwrap();
        let (dt, dv) = (def(TPO), def(VBP));
        let (mut st, mut sv) = (set(&dt), set(&dv));
        put(&dv, &mut sv, 33, 2.0);
        put(&dv, &mut sv, 32, 1.0);
        put(&dt, &mut st, 1, 1.0);
        let tpo = tpo_calc(&In { d: &dt, s: &st }, &s, &[], None);
        let vol = vbp_calc(&In { d: &dv, s: &sv }, &s, 0..s.len(), &[]);
        println!("{} bars there, {} here; {} and {} profiles", rows.len(), s.len(), tpo.len(), vol.len());
        let mut wrong = 0;
        for (n, p) in tpo.iter().enumerate() {
            let last = p.p.bars.end - 1;
            let ts = s.bars[last].ts / 1_000_000_000;
            let Some(r) = rows.iter().find(|r| r.0 == ts) else { println!("no bar at {ts}"); wrong += 1; continue };
            let want = cols.map(|c| r.1[c].parse::<f64>().unwrap());
            let v = &vol[n].p;
            let at = |x: (i64, i64), k: usize| (x.0 + k as i64) * x.1; let (a, b) = ((p.p.lo, p.p.step), (v.lo, v.step));
            let have = [at(a, p.p.poc), at(a, p.p.vah), at(a, p.p.val), at(b, v.poc), at(b, v.vah), at(b, v.val)].map(|t| t as f64 * 0.25);
            if want != have { wrong += 1; }
            if let Ok(f) = std::env::var("AF_ROWS") { use std::io::Write; writeln!(std::fs::OpenOptions::new().create(true).append(true).open(f).unwrap(), "{}|{}|{}|{:?}|{:?}|{:?}", r.1[0], p.p.lo, v.lo, want, p.p.count, v.rows.iter().map(|r| r.vol()).collect::<Vec<_>>()).unwrap(); }
            println!("{} {} {have:?} {want:?} {}", r.1[0], r.1[1], if want == have { "" } else { "DIFFERENT" });
        }
        println!("{wrong} of {} differ", tpo.len());
    }
    #[test]
    fn every_setting_of_the_drawn_indicators_is_read() {
        let pairs: [(&str, &[&str]); 9] = [
            (include_str!("news.txt"), &[include_str!("news.rs")]),
            (include_str!("regime.txt"), &[include_str!("regime.rs")]),
            (include_str!("built.txt"), &[include_str!("built.rs")]),
            (include_str!("foot.txt"), &[include_str!("foot.rs"), include_str!("prof.rs")]),
            (include_str!("opt.txt"), &[include_str!("opt.rs"), include_str!("gex.rs")]),
            (include_str!("vbp.txt"), &[include_str!("prof.rs"), include_str!("panel.rs")]),
            (include_str!("tpo.txt"), &[include_str!("prof.rs")]),
            (include_str!("gex.txt"), &[include_str!("gex.rs"), include_str!("prof.rs")]),
            (include_str!("big.txt"), &[include_str!("big.rs"), include_str!("prof.rs")]),
        ];
        for (text, code) in pairs {
            let code = code.concat();
            let mut seen = std::collections::BTreeSet::new();
            let words: Vec<&str> = code.split(|c: char| !c.is_ascii_digit()).filter(|w| !w.is_empty()).collect();
            seen.extend(words.iter().filter_map(|w| w.parse::<u32>().ok()));
            for l in code.split("..").collect::<Vec<_>>().windows(2) {
                let a: String = l[0].chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
                let b: String = l[1].trim_start_matches('=').chars().take_while(|c| c.is_ascii_digit()).collect();
                if let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.parse::<u32>()) { seen.extend(a..=b); }
            }
            let name = if text.contains("POC Color") { "vbp" } else if text.contains("Letter/Block") { "tpo" } else { "" };
            for n in text.lines().filter(|l| l.starts_with("in|") || l.starts_with("sg|")).filter_map(|l| l.split('|').nth(1)?.parse::<u32>().ok()) {
                if !seen.contains(&n) && !text.contains("arcticfox.spreadsheet_study") { panic!("setting {n} of {name} is not read"); }
            }
        }
    }
}
