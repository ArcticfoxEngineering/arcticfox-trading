use crate::tab::*;

const CODES: [&str; 66] = [
    "", "HMM", "HNM", "UEN", "DEN", "DCC", "PEL", "MST", "EST", "MDS", "EDS", "UAB", "DAB", "SHS", "IHM", "DHA", "UHA", "DHC", "UHC", "TWT_", "TWB", "DBH", "UBH", "TCR", "TBC", "DCL", "UCL", "TIU", "TOU", "TID", "TOD", "UKI",
    "DKI", "TWS", "ABL", "DEL", "DTS", "UTS", "TRB", "DDS", "UDS", "DDD", "UDD", "DGD", "UGD", "DLD", "ULD", "DWL", "UWL", "FTM", "RTM", "DSL", "USL", "DTG", "UTG", "DTL", "UTL", "DGM", "UGM", "ONE", "INE", "DTH", "MAT", "DOJ",
    "UENB", "DENB",
];
struct Candles<'a> {
    o: &'a [f64],
    h: &'a [f64],
    l: &'a [f64],
    c: &'a [f64],
    i: usize,
}
impl Candles<'_> {
    fn at(&self, k: usize) -> [f64; 4] {
        let i = self.i - k;
        [self.o[i], self.h[i], self.l[i], self.c[i]]
    }
    fn white(&self, k: usize) -> bool {
        self.c[self.i - k] > self.o[self.i - k]
    }
    fn black(&self, k: usize) -> bool {
        self.c[self.i - k] < self.o[self.i - k]
    }
    fn body(&self, k: usize) -> f64 {
        (self.c[self.i - k] - self.o[self.i - k]).abs()
    }
    fn range(&self, k: usize) -> f64 {
        self.h[self.i - k] - self.l[self.i - k]
    }
    fn mid(&self, k: usize) -> f64 {
        (self.c[self.i - k] + self.o[self.i - k]) / 2.0
    }
    fn wicks(&self, k: usize) -> (f64, f64) {
        let [o, h, l, c] = self.at(k);
        (h - o.max(c), o.min(c) - l)
    }
    fn strong(&self, k: usize, of: impl Fn(&Self, usize) -> f64) -> bool {
        let n = 5.min(self.i - k);
        of(self, k) > (1..=n).map(|j| of(self, k + j)).sum::<f64>() / n.max(1) as f64
    }
    fn long(&self, k: usize) -> bool {
        self.strong(k, Self::body)
    }
    fn wide(&self, k: usize) -> bool {
        self.strong(k, Self::range)
    }
    fn doji(&self, k: usize) -> bool {
        self.body(k) <= self.range(k) * 0.05
    }
    fn flat_top(&self, k: usize) -> bool {
        self.wicks(k).0 < self.range(k) * 0.07
    }
    fn flat_low(&self, k: usize) -> bool {
        self.wicks(k).1 < self.range(k) * 0.07
    }
    fn near(&self, a: f64, b: f64, part: f64) -> bool {
        (a - b).abs() < self.range(0) * part / 100.0
    }
    fn hammer(&self, k: usize) -> bool {
        let [o, h, l, c] = self.at(k);
        h - o < o - l && h - c < c - l && o != c && self.flat_top(k)
    }
    fn tall_top(&self) -> bool {
        let [o, h, l, c] = self.at(0);
        h - o > o - l && h - c > c - l && !self.long(0) && self.flat_low(0)
    }
    fn engulfs(&self, k: usize, rising: bool, whole: bool) -> bool {
        let ([o, h, l, c], [po, ph, pl, pc]) = (self.at(k), self.at(k + 1));
        (!whole || h > ph && l < pl) && if rising { self.white(k) && self.black(k + 1) && c > po && o < pc } else { self.black(k) && self.white(k + 1) && o > pc && c < po }
    }
    fn within(&self, x: f64, k: usize) -> bool {
        let [o, _, _, c] = self.at(k);
        (o.min(c)..=o.max(c)).contains(&x)
    }
    fn harami(&self, k: usize) -> bool {
        let [o, _, _, c] = self.at(k);
        self.long(k + 1) && !self.doji(k) && !self.long(k) && self.within(o, k + 1) && self.within(c, k + 1)
    }
}
fn matches(kind: usize, b: &Candles, trend: Option<&[f64]>) -> bool {
    let up = |k: usize| trend.is_none_or(|t| t[b.i - k] == 1.0);
    let down = |k: usize| trend.is_none_or(|t| t[b.i - k] == -1.0);
    let ([o, h, l, c], [po, ph, pl, pc], [qo, qh, ql, qc]) = (b.at(0), b.at(1), b.at(2));
    let (white, black, long, doji, near) = (|k| b.white(k), |k| b.black(k), |k| b.long(k), |k| b.doji(k), |x, y, p| b.near(x, y, p));
    let all = |f: &dyn Fn(usize) -> bool| (0..3).all(f);
    let rest = |r: bool| long(4) && (1..4).all(|k| !long(k)) && { let m = |k: usize| b.at(k).iter().sum::<f64>(); if r { m(3) > m(2) && m(2) > m(1) } else { m(3) < m(2) && m(2) < m(1) } };
    let (long_two, legs) = (long(1) && long(2), b.wicks(0));
    let even_legs = (legs.0 - legs.1).abs() < b.range(0) * 0.1;
    let small_legs = legs.0.max(legs.1) <= b.range(1) * 0.25;
    match kind {
        1 => down(0) && b.hammer(0),
        2 => up(0) && b.hammer(0),
        3 => down(0) && b.engulfs(0, true, true),
        4 => up(0) && b.engulfs(0, false, true),
        5 => up(0) && white(1) && long(1) && black(0) && o > ph && c < b.mid(1),
        6 => down(0) && black(1) && long(1) && white(0) && o < pl && c > b.mid(1),
        7 => down(0) && black(2) && long(2) && po < ql && pc < ql && !long(1) && white(0) && long(0) && o < qc && c > qo - b.body(0) / 2.0,
        8 => up(0) && white(2) && long(2) && po > qh && pc > ql && !long(1) && black(0) && long(0) && o > qc && c < b.mid(2),
        9 => down(0) && black(2) && long(2) && ph < qc && doji(1) && white(0) && long(0) && o < qc && c > b.mid(2),
        10 => up(0) && white(2) && long(2) && po > qh && doji(1) && black(0) && long(0) && o > qc,
        11 => down(0) && black(2) && long(2) && po < ql && doji(1) && white(0) && long(0) && o < qc && c > b.mid(2) && ql > ph && l > ph,
        12 => up(0) && white(2) && long(2) && po > qh && doji(1) && black(0) && long(0) && o > qc && c < b.mid(2) && qh < pl && h < pl,
        13 => up(0) && b.tall_top() && legs.0 >= b.body(0) * 3.0,
        14 => down(0) && b.tall_top() && !doji(0) && legs.0 <= b.body(0) * 2.0,
        15 => up(0) && b.harami(0),
        16 => down(0) && b.harami(0),
        17 => up(0) && long(1) && doji(0) && b.within(c, 1) && !(black(1) && (c == po || c == pc)),
        18 => down(0) && long(1) && doji(0) && b.within(c, 1) && c != po && c != pc,
        19 => up(0) && near(h, ph, 7.0) && long(1) && !long(0),
        20 => down(0) && near(l, pl, 7.0) && long(1) && !long(0),
        21 => up(0) && black(0) && long(0) && near(h, o, 7.0),
        22 => down(0) && white(0) && long(0) && near(l, o, 7.0),
        23 => up(0) && white(2) && long(2) && black(1) && black(0) && qc < pc && po <= o && pc >= c && c > qc,
        24 => up(0) && all(&black) && c < pc && pc < qc && b.within(o, 1) && b.within(po, 2),
        25 => up(0) && near(c, pc, 7.0) && white(1) && long(1) && black(0) && long(0),
        26 => down(0) && near(c, pc, 7.0) && black(1) && long(1) && white(0) && long(0),
        27 => white(0) && c > pc && down(1) && b.harami(1),
        28 => white(0) && c > pc && down(1) && b.engulfs(1, true, true),
        29 => black(0) && c < pc && up(1) && b.harami(1),
        30 => black(0) && c < pc && up(1) && b.engulfs(1, false, true),
        31 | 32 => long_pair(b) && if kind == 31 { black(1) && white(0) && po < o } else { white(1) && black(0) && o < po },
        33 => down(0) && all(&white) && b.within(o, 1) && b.within(po, 2) && all(&|k| b.flat_top(k)),
        34 => up(0) && all(&white) && b.within(o, 1) && b.within(po, 2) && b.body(0) < b.body(1) && b.body(1) < b.body(2),
        35 => up(0) && all(&white) && b.within(po, 2) && long(1) && !long(0),
        36 => up(0) && all(&doji) && po > c && po > qc,
        37 => down(0) && all(&doji) && po < c && po < qc,
        38 => black(2) && long(2) && down(1) && b.hammer(1) && pl < l && pl < ql && white(0) && !long(0) && o < po && o < pc,
        39 => up(0) && white(1) && long(1) && doji(0) && c > ph && small_legs,
        40 => down(0) && black(1) && long(1) && doji(0) && c < pl && small_legs,
        41 => up(0) && doji(0) && b.flat_top(0) && b.wide(0),
        42 => down(0) && doji(0) && b.flat_top(0) && b.wide(0),
        43 => up(0) && white(1) && doji(0) && b.flat_low(0) && b.wide(0) && o > ph,
        44 => down(0) && black(1) && doji(0) && b.flat_low(0) && b.wide(0) && pl < h,
        45 => up(0) && doji(0) && b.wide(0) && o.max(c) > ph && even_legs,
        46 => down(0) && doji(0) && b.wide(0) && o.max(c) < pl && even_legs,
        47 => down(0) && white(0) && white(1) && black(2) && ql > ph && near(po, o, 14.0) && near(b.range(0), b.range(1), 14.0),
        48 => up(0) && all(&white) && pl > qh && near(pc, c, 7.0) && near(po, o, 7.0) && h > ph,
        49 => down(0) && black(4) && rest(false) && (1..4).all(|k| b.at(k)[1] < b.at(4)[1] && b.at(k)[2] > b.at(4)[2]) && long(0) && black(0) && near(o, pc, 30.0) && c < b.at(4)[3],
        50 => up(0) && white(4) && rest(true) && (1..4).all(|k| b.at(k)[1] <= b.at(4)[1] && b.at(k)[2] >= b.at(4)[2]) && long(0) && white(0) && c > b.at(4)[3],
        51 => down(0) && near(o, po, 5.0) && white(0) != white(1),
        52 => up(0) && near(o, po, 5.0) && white(0) != white(1),
        53 => down(0) && white(0) && black(1) && black(2) && long_two && ql > ph && pc < o && o < po && ph < c && c < ql,
        54 => up(0) && black(0) && white(1) && white(2) && long_two && qh < pl && po < o && o < pc && qh < c && c < pl,
        55 => down(0) && white(0) && (1..4).all(|k| black(k) && long(k)) && o < pc && c > b.at(3)[0],
        56 => up(0) && black(0) && (1..4).all(|k| white(k) && long(k)) && o > pc && c < b.at(3)[0],
        57 => down(0) && white(0) && black(1) && black(2) && long_two && ql > ph && pc < o && o < po && c > ql,
        58 => up(0) && black(0) && white(1) && white(2) && long_two && qh < pl && po < o && o < pc && c < qh,
        59 => down(0) && black(1) && long(1) && white(0) && near(c, pl, 15.0),
        60 => down(0) && black(1) && long(1) && white(0) && pl > o && c >= pc && c - pc < b.range(0) * 0.15,
        61 => down(0) && black(1) && white(0) && pl - o > b.range(0) * 0.1 && pc < c && c < b.mid(1),
        62 => up(0) && white(0) && o > pc && long(0) && qc > pc && !long(1) && !long(2) && {
            (3..5).find(|k| long(*k) && white(*k)).is_some_and(|x| { let [_, xh, xl, xc] = b.at(x); c > xc && b.at(x - 1)[2] > xh && black(x - 1) && ph <= xh && pl >= xl && (2..x).all(|k| !long(k) && b.at(k)[3] >= b.at(k - 1)[3]) })
        },
        63 => doji(0),
        64 => down(0) && b.engulfs(0, true, false),
        65 => up(0) && b.engulfs(0, false, false),
        _ => false,
    }
}
fn long_pair(b: &Candles) -> bool {
    (0..2).all(|k| b.long(k) && b.flat_top(k) && b.flat_low(k))
}
#[derive(Clone, Copy, Default)]
struct Column {
    dir: i32,
    o: f64,
    h: f64,
    l: f64,
    c: f64,
    v: [f64; 4],
    last: f64,
}
fn put_columns(s: &St, cols: &[Column], size: f64) {
    let i = s.i;
    for k in 0..20 { if s.has(k) { s.o(k)[..=i].fill(f64::NAN); } }
    for (j, x) in cols.iter().rev().enumerate().take(i + 1) {
        for (k, v) in [(0, x.o), (1, x.h), (2, x.l), (3, x.c), (4, x.v[0]), (5, x.v[1]), (6, (x.o + x.h + x.l + x.c) / 4.0), (7, (x.h + x.l + x.c) / 3.0), (8, (x.h + x.l) / 2.0), (9, x.v[2]), (10, x.v[3]), (26, ((x.h - x.l) / size).round() + 1.0), (28, x.last)] { if s.has(k) { s.o(k)[i - j] = v; } }
    }
}
fn columns(v: &mut Vec<Column>, [o, h, l, c]: [f64; 4], size: f64, turn: f64, one: bool) {
    let e = size * 1e-6;
    let (floor, ceil) = (|p: f64| (p / size + 1e-6).floor() * size, |p: f64| (p / size - 1e-6).ceil() * size);
    let Some(x) = v.last_mut() else { return };
    if x.dir == 0 { x.dir = if c > x.c { 1 } else if c < x.c { -1 } else { return }; }
    let side = (o - l) - (h - o);
    let high_first = if side.abs() > e { side > 0.0 } else if o != c { o > c } else { x.dir > 0 };
    for pass in 0..2 {
        let x = v.last_mut().unwrap();
        let along = (x.dir > 0) == high_first;
        if along == (pass == 0) {
            if x.dir > 0 { if h >= x.h + size - e { x.h = floor(h); } } else if l <= x.l - size + e { x.l = ceil(l); }
        }
        if (pass == 0 || along) && if x.dir > 0 { l <= x.h - turn + e } else { h >= x.l + turn - e } {
            let dir = -x.dir;
            x.c = if dir < 0 { x.h } else { x.l };
            let new = one || x.h - x.l >= size - e;
            if new { let (h, l) = (x.h - size, x.l + size); v.push(Column { h, l, ..Default::default() }); }
            let x = v.last_mut().unwrap();
            x.dir = dir;
            let end = if dir < 0 { x.l = ceil(l); x.l } else { x.h = floor(h); x.h };
            if new { x.o = end; }
        }
        if along { break; }
    }
    let x = v.last_mut().unwrap();
    (x.c, x.last) = (c, c);
}

studies! {
    patterns, "CandleStick Patterns Finder", 2, |s, i| {
        let b = &s.b;
        for k in 0..8 { s.set(k, 0.0); }
        s.x(1)[i] = (b.h[i] + b.l[i]) / 2.0;
        if i < 5 { return; }
        let per = (hh(b.h, i - 1, s.n(8)) - ll(b.l, i - 1, s.n(8))) * s.f(9);
        let slope = over(ta::slope(s.x(1), i - 1, s.n(11)), per);
        let trend = if slope > 1.0 { 1.0 } else if slope < -1.0 { -1.0 } else { 0.0 };
        s.x(0)[i] = trend;
        s.sets(&[(6, if trend > 0.0 { b.l[i] } else { 0.0 }), (7, if trend < 0.0 { b.h[i] } else { 0.0 })]);
        let v = Candles { o: b.o, h: b.h, l: b.l, c: b.c, i };
        let mut t = vec![];
        for k in 0..6 {
            let p = s.int(k).max(0) as usize;
            if p == 0 || p >= CODES.len() || !matches(p, &v, s.yes(10).then_some(&*s.x(0))) { continue; }
            s.set(k, p as f64);
            t.push(if s.yes(6) { format!("{p:02}") } else { CODES[p].trim_end_matches('_').to_string() });
        }
        if !s.yes(12) || t.is_empty() && s.sc.is_full_recalc() { return; }
        let (gap, (c, back, size), over) = ((b.h[i] - b.l[i]) * s.f(7) / 100.0, s.sc.look(0), s.yes(13));
        let d = af_sdk::sys::AfDraw { id: i as i32 + 1, kind: af_sdk::sys::AF_TEXT, bar1: i as i32, bar2: 0, y1: if over { b.h[i] + gap } else { b.l[i] - gap }, y2: 0.0, color: c, background: if back == 0 { u32::MAX } else { back }, width: size.max(8), align: 16 + if over { 9 } else { 5 }, ..Default::default() };
        s.sc.draw(d, &t.join("\n"));
    }
    pnf, "Point & Figure Chart", 0, |s, i| {
        if !s.sc.is_last_bar() { for k in 0..11 { s.o(k)[i] = f64::NAN; } return; }
        let (b, tick) = (&s.b, s.tick());
        let size = &mut s.sc.keep()[0];
        if s.sc.is_full_recalc() || *size == 0.0 { *size = ((if s.yes(5) { b.c[i] * s.f(6) / 100.0 } else { s.f(0) * tick }) / tick).round().max(1.0) * tick; }
        let size = *size;
        let closes = s.yes(8);
        let mut v: Vec<Column> = vec![];
        for k in 0..if s.yes(4) || closes { i.max(1) } else { i + 1 } {
            let bar = if closes { [b.c[k]; 4] } else { [b.o[k], b.h[k], b.l[k], b.c[k]] };
            if k == 0 || s.yes(3) && b.day[k] != b.day[k - 1] {
                let p = (b.c[k] / size).round() * size;
                v.push(Column { o: if k == 0 { b.o[0] } else { bar[0] }, h: p, l: p, c: b.c[k], last: b.c[k], ..Default::default() });
            }
            if k == 0 { continue; }
            columns(&mut v, bar, size, s.f(1) * size, s.yes(2));
            let x = v.last_mut().unwrap();
            if x.dir != 0 { for (x, y) in x.v.iter_mut().zip([b.v[k], b.nt[k], b.bv[k], b.av[k]]) { *x += y; } }
        }
        put_columns(&s, &v, size);
    }
    renko, "Renko Chart (unsupported)", 0, |s, i| {
        if !s.sc.is_last_bar() { for k in 0..11 { s.o(k)[i] = f64::NAN; } return; }
        let b = &s.b;
        let size = if s.f(0) > 0.0 { s.f(0) } else { 4.0 * s.tick() };
        let c = b.c[0];
        let mut v = vec![Column { o: c, h: c, l: c, c, ..Default::default() }];
        let (mut sum, e) = ([0.0; 4], s.tick() * 1e-3);
        'bars: for k in 0..if s.yes(2) { i } else { i + 1 } {
            let own = [b.v[k], b.nt[k], b.bv[k], b.av[k]];
            for (x, y) in sum.iter_mut().zip(own) { *x += y; }
            let (high, low) = if s.yes(1) { (b.h[k], b.l[k]) } else { (b.c[k], b.c[k]) };
            let last = v[v.len() - 1];
            let dir = if high >= last.h + size - e { 1 } else if low <= last.l - size + e { -1 } else { continue };
            for n in 0.. {
                let Column { h, l, .. } = v[v.len() - 1];
                if if dir > 0 { high < h + size - e } else { low > l - size + e } { break; }
                if n == 500 { break 'bars; }
                let x = v.last_mut().unwrap();
                for j in 0..4 { x.v[j] = sum[j] - own[j]; }
                sum = own;
                let end = ((if dir > 0 { h + size } else { l - size }) / size).round() * size;
                v.push(if dir > 0 { Column { dir, o: h, h: end, l: h, c: end, ..Default::default() } } else { Column { dir, o: l, h: l, l: end, c: end, ..Default::default() } });
            }
        }
        v.last_mut().unwrap().v = sum;
        put_columns(&s, &v, size);
    }
}
#[cfg(test)]
fn found(kind: usize, end: &[[f64; 4]], trend: Option<f64>) -> bool {
    let v: Vec<[f64; 4]> = std::iter::repeat_n([100.0, 103.0, 99.0, 102.0], 6).chain(end.iter().copied()).collect();
    let a = [0, 1, 2, 3].map(|k| v.iter().map(|x| x[k]).collect::<Vec<_>>());
    let t = trend.map(|t| vec![t; v.len()]);
    matches(kind, &Candles { o: &a[0], h: &a[1], l: &a[2], c: &a[3], i: v.len() - 1 }, t.as_deref())
}
#[test]
fn well_known_patterns() {
    let hammer = [[101.0, 102.05, 94.0, 102.0]];
    assert!(found(1, &hammer, Some(-1.0)) && !found(1, &hammer, Some(1.0)) && found(2, &hammer, Some(1.0)) && !found(2, &hammer, Some(0.0)));
    let engulf = [[104.0, 105.0, 96.0, 97.0], [95.0, 107.0, 94.0, 106.0]];
    assert!(found(3, &engulf, None) && found(64, &engulf, None) && !found(4, &engulf, None));
    let dark = [[96.0, 104.0, 95.0, 103.0], [105.0, 106.0, 93.0, 94.0]];
    assert!(found(4, &dark, None) && found(5, &dark, Some(1.0)) && !found(3, &dark, None));
    let morning = [[106.0, 106.5, 95.0, 95.5], [94.0, 94.6, 93.0, 94.5], [95.0, 104.0, 94.5, 103.0]];
    assert!(found(7, &morning, Some(-1.0)) && !found(8, &morning, None));
    let soldiers = [[99.0, 105.2, 98.0, 105.0], [103.0, 109.2, 102.0, 109.0], [107.0, 113.2, 106.0, 113.0]];
    assert!(found(33, &soldiers, None) && !found(24, &soldiers, None));
    assert!(found(63, &[[100.0, 104.0, 96.0, 100.1]], None) && !found(63, &hammer, None));
}
#[test]
fn columns_turn_after_the_reversal() {
    let start = Column { o: 100.0, h: 100.0, l: 100.0, c: 100.0, ..Default::default() };
    let run = |bars: &[[f64; 4]], one: bool| { let mut v = vec![start]; for b in bars { columns(&mut v, *b, 1.0, 3.0, one); } v };
    let v = run(&[[100.0, 105.4, 100.0, 105.2], [105.0, 105.2, 102.5, 103.0]], true);
    assert_eq!((v.len(), v[0].dir, v[0].h, v[0].c), (1, 1, 105.0, 103.0));
    let v = run(&[[100.0, 105.4, 100.0, 105.2], [105.0, 105.2, 101.5, 102.0]], true);
    assert_eq!((v.len(), v[0].c, v[1].dir, v[1].h, v[1].l, v[1].o, v[1].c), (2, 105.0, -1, 104.0, 102.0, 102.0, 102.0));
    let turn = [[100.0, 100.5, 100.0, 100.5], [100.0, 100.0, 97.0, 97.0]];
    assert_eq!((run(&turn, false).len(), run(&turn, true).len()), (1, 2));
}
