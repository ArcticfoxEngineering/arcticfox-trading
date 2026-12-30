use crate::t1::put_bars;
use crate::tab::*;
use std::io::Write;

const NONE: f64 = f64::NAN;

fn leg(s: &St, chart: i32, latest: bool) -> Option<[f64; 6]> {
    let i = s.i;
    if chart <= 0 || chart == s.sc.chart_number() && s.sc.chart(0, 0).is_none() { let b = &s.b; return Some([b.o[i], b.h[i], b.l[i], b.c[i], b.v[i], b.nt[i]]); }
    let (chart, near) = if chart == s.sc.chart_number() { (0, 0) } else { (chart, if latest && s.sc.is_last_bar() { 0 } else { 3000 }) };
    let mut v = [NONE; 6];
    for (k, x) in v.iter_mut().enumerate() { *x = s.sc.chart(chart, near + k as i32)?[i]; }
    Some(v)
}
fn series(s: &St, chart: i32, what: i32, latest: bool) -> f64 {
    if chart <= 0 || chart == s.sc.chart_number() { return s.data(what)[s.i]; }
    let near = if latest && s.sc.is_last_bar() { 0 } else { 3000 };
    let of = |w: i32| s.sc.chart(chart, near + w).map_or(NONE, |a| a[s.i]);
    match what { 0..=5 => of(what), 6 => (of(0) + of(1) + of(2) + of(3)) / 4.0, 7 => (of(1) + of(2) + of(3)) / 3.0, 8 => (of(1) + of(2)) / 2.0, 9 => of(6), _ => of(7) }
}
fn same_time(s: &St, chart: i32) -> bool {
    chart <= 0 || chart == s.sc.chart_number() || s.sc.chart(chart, 3018).is_some_and(|t| t[s.i] as i64 == s.b.t[s.i] / 1_000_000_000)
}
fn put_joined(s: &St, v: Option<[f64; 6]>) {
    let put = |k: usize, v: f64| if s.has(k) { s.set(k, v) };
    let Some([o, h, l, c, v, n]) = v else { for k in 0..11 { put(k, NONE); } return };
    let (h, l) = (o.max(h).max(l).max(c), if [o, h, l, c].iter().any(|x| x.is_nan()) { NONE } else { o.min(h).min(l).min(c) });
    for (k, v) in [o, h, l, c, v, n, (o + h + l + c) / 4.0, (h + l + c) / 3.0, (h + l) / 2.0, NONE, NONE].into_iter().enumerate() { put(k, v); }
}
fn put_plain(s: &St, v: Option<[f64; 6]>) {
    let Some([o, h, l, c, v, n]) = v else { return put_joined(s, None) };
    for (k, v) in [o, h, l, c, v, n, (o + h + l + c) / 4.0, (h + l + c) / 3.0, (h + l) / 2.0, NONE, NONE].into_iter().enumerate() { if s.has(k) { s.set(k, v) } }
}
fn total(s: &St, legs: &[(i32, f64)], latest: bool) -> Option<[f64; 6]> {
    let mut t = [0.0; 6];
    for (chart, m) in legs { let v = leg(s, *chart, latest)?; for k in 0..6 { t[k] += v[k] * m; } }
    Some(t)
}
fn every(s: &St, from: f64, f: fn(f64, f64) -> f64) -> Option<[f64; 6]> {
    let mut t = [from; 6];
    for c in s.sc.charts() { if let Some(v) = leg(s, *c, false) { for k in 0..6 { if v[k].is_finite() { t[k] = f(t[k], v[k]); } } } }
    Some(t)
}
fn shown(v: f64, zeros: bool) -> f64 {
    if v == 0.0 && !zeros { NONE } else { v }
}
fn counts(s: &St, k: usize, saturday: bool, sunday: bool) -> bool {
    match (s.b.day[k] as i64 + 4).rem_euclid(7) { 6 => saturday, 0 => sunday, _ => true }
}
fn time_mark(s: &St, k: usize, on: bool, label: bool) {
    (s.o(0)[k], s.o(1)[k]) = if on { (100.0, -100.0) } else { (NONE, NONE) };
    let (c, _, size) = s.sc.look(2);
    if label { s.sc.text_bar(k as i32 + 1, k, s.f(2), &if on { s.text(60) } else { String::new() }, c, size.max(9), 16); }
}
fn coming(s: &St, bars: usize, hit: impl Fn(i64) -> bool) -> Vec<usize> {
    if s.sc.bar_seconds() <= 0 { return vec![]; }
    (0..bars).filter(|k| hit(s.later(*k))).collect()
}
fn clock(sec: i64, seconds: bool) -> String {
    let q = sec.max(0);
    if seconds { format!("{q}") } else if q >= 3600 { format!("{}:{:02}:{:02}", q / 3600, q / 60 % 60, q % 60) } else if q >= 60 { format!("{}:{:02}", q / 60, q % 60) } else { format!("{q:02}") }
}
fn local_now(s: &St) -> i64 {
    s.local(s.i) + (s.sc.now() - s.b.t[s.i]) / 1_000_000_000
}
fn path(s: &St, end: &str) -> Option<std::path::PathBuf> {
    let t = s.text(60);
    let sym: String = s.sc.name(0, 0, -1).unwrap_or_default().chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect();
    let p = if t.trim().is_empty() { std::path::PathBuf::from(format!("{sym}{end}")) } else { t.trim().into() };
    if p.is_absolute() { Some(p) } else { Some(std::path::PathBuf::from(s.sc.name(-1, 5, 0)?).join(p)) }
}
fn may_write(p: &std::path::Path) -> Result<(), String> {
    use std::path::{Component, Prefix};
    if let Some(Component::Prefix(x)) = p.components().next() { if !matches!(x.kind(), Prefix::Disk(_)) { return Err("only files on a drive of this computer".into()); } }
    if !p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["txt", "csv", "tsv", "dat"].iter().any(|x| e.eq_ignore_ascii_case(x))) { return Err("the name has to end with .txt, .csv, .tsv or .dat".into()); }
    let mut b = [0u8; 9];
    match std::fs::File::open(p) {
        Ok(mut f) => { let n = std::io::Read::read(&mut f, &mut b).map_err(|e| e.to_string())?; if n > 0 && &b != b"Date,Time" && &b != b"Date\tTime" { return Err("the file has something else in it".into()); } }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    Ok(())
}
#[cfg(all(test, windows))]
#[test]
fn bars_go_only_into_files_of_bars() {
    let p = |n: &str| std::env::temp_dir().join(format!("af-may-{}-{n}", std::process::id()));
    let (a, b) = (p("a.txt"), p("b.csv"));
    std::fs::write(&a, "my notes").unwrap();
    std::fs::write(&b, "Date,Time,Open\r\n").unwrap();
    assert!(may_write(&a).is_err() && may_write(&b).is_ok() && may_write(&p("new.txt")).is_ok());
    for n in ["C:/x/run.bat", "C:/x/none", r"\\host\share\a.txt", "//host/share/a.txt", r"\\?\C:\a.txt"] { assert!(may_write(n.as_ref()).is_err(), "{n}"); }
    for f in [a, b] { std::fs::remove_file(f).unwrap(); }
}
fn write_bars(s: &St, file: Option<std::path::PathBuf>, head: &str, row: impl Fn(usize) -> String) {
    let (Some(file), true) = (file, s.sc.is_last_bar()) else { return };
    let (i, done) = (s.i, &mut s.x(0)[0]);
    let from = *done as usize;
    if from >= i && from > 0 { return; }
    if let Err(e) = may_write(&file) { s.sc.log(&format!("cannot write {}: {e}", file.display())); *done = i as f64; return; }
    let mut t = if from == 0 { format!("{head}\r\n") } else { String::new() };
    for k in from..i { t += &row(k); t += "\r\n"; }
    let r = if from == 0 { std::fs::write(&file, &t) } else { std::fs::OpenOptions::new().append(true).open(&file).and_then(|mut f| f.write_all(t.as_bytes())) };
    match r {
        Ok(()) => { if from == 0 { s.sc.log(&format!("{} bars written to {}", i, file.display())); } *done = i as f64; }
        Err(e) => { s.sc.log(&format!("cannot write {}: {e}", file.display())); *done = i as f64; }
    }
}
fn bar_text(s: &St, k: usize, sep: char, utc: bool, renko: bool) -> String {
    let b = &s.b;
    let sec = if utc { b.t[k] / 1_000_000_000 } else { s.local(k) };
    let (y, m, d) = date(sec.div_euclid(86_400));
    let q = sec.rem_euclid(86_400);
    let (h, l) = s.sc.brick(k).filter(|_| renko).map_or((b.h[k], b.l[k]), |q| (q.0.max(q.1), q.0.min(q.1)));
    let p = |v: f64| s.price(v);
    [format!("{y}-{m:02}-{d:02}"), format!("{:02}:{:02}:{:02}", q / 3600, q / 60 % 60, q % 60), p(b.o[k]), p(h), p(l), p(b.c[k]), b.v[k].to_string(), b.nt[k].to_string(), b.bv[k].to_string(), b.av[k].to_string()].join(&sep.to_string())
}

studies! {
    diff_bar, "Difference (Bar)", 0, |s, _i| {
        let (chart, id) = (s.int(3), s.sub(3, 0));
        let v = if id > 0 { let mut v = [NONE; 6]; for (k, x) in v.iter_mut().enumerate() { *x = s.sc.chart_study(chart, id, k as i32 + 1).or_else(|| s.sc.chart_study(chart, id, 1)).map_or(NONE, |a| a[s.i]); } Some(v) } else { leg(&s, chart, s.yes(8)) };
        let own = leg(&s, 0, true);
        put_joined(&s, match (own, v) {
            (Some(a), Some(b)) => Some(if s.yes(7) && !same_time(&s, chart) || s.yes(9) && (a[..4].iter().all(|x| *x == 0.0) || b[..4].iter().all(|x| *x == 0.0)) { [0.0; 6] } else { std::array::from_fn(|k| a[k] * s.f(4) + s.f(6) - b[k] * s.f(5)) }),
            _ => None,
        });
    }
    diff_ba, "Difference (Bid and Ask Prices)", 0, |s, i| {
        let chart = s.int(3);
        let q = s.sc.quote().filter(|q| s.sc.is_last_bar() && q.bid > 0.0);
        let (bid, ask) = q.map_or_else(|| {
            let (c, sold) = (s.b.c[i], s.sc.chart(0, 19).is_some_and(|a| a[i] == 1.0));
            if sold { (c, c + s.tick()) } else { (c - s.tick(), c) }
        }, |q| (q.bid, q.ask));
        let v = leg(&s, chart, s.yes(8)).map_or(NONE, |v| v[3]);
        let zero = s.yes(7) && !same_time(&s, chart) || s.yes(9) && (v == 0.0 || s.b.c[i] == 0.0);
        let sold = s.sc.chart(chart, 3019).is_some_and(|a| a[i] == 1.0);
        let (b2, a2) = if sold { (v, v + s.tick()) } else { (v - s.tick(), v) };
        for (k, p, w) in [(0, bid, b2), (1, ask, a2)] { s.set(k, if zero { 0.0 } else { p * s.f(4) + s.f(6) - w * s.f(5) }); }
    }
    diff_line, "Difference (Single Line)", 0, |s, i| {
        let (a, b) = (s.src(0)[i], series(&s, s.int(3), s.int(0), s.yes(1)));
        s.set(0, if s.yes(7) && (a == 0.0 || b == 0.0) { NONE } else { a * s.f(4) + s.f(6) - b * s.f(5) });
    }
    ratio_bar, "Ratio (Bar)", 0, |s, _i| {
        let (a, b) = (leg(&s, 0, true), leg(&s, s.int(3), s.yes(7)));
        put_joined(&s, match (a, b) { (Some(a), Some(b)) => Some(if s.yes(6) && !same_time(&s, s.int(3)) { [0.0; 6] } else { std::array::from_fn(|k| over(a[k] * s.f(4), b[k] * s.f(5))) }), _ => None });
    }
    ratio_line, "Ratio (Single Line)", 0, |s, i| { s.set(0, over(s.src(0)[i] * s.f(4), series(&s, s.int(3), s.int(0), s.yes(6)) * s.f(5))); }
    sum_bar, "Sum (Bar)", 0, |s, _i| { put_joined(&s, total(&s, &[(0, s.f(4)), (s.int(3), s.f(5))], false)); }
    sum_3, "Sum - 3 Chart", 0, |s, _i| { put_joined(&s, total(&s, &[(0, s.f(5)), (s.int(3), s.f(6)), (s.int(4), s.f(7))], false)); }
    sum_all, "Sum All Charts", 0, |s, _i| { put_joined(&s, every(&s, 0.0, |a, b| a + b)); }
    sum_all_bar, "Sum All Charts (Bar)", 0, |s, _i| { put_plain(&s, every(&s, 0.0, |a, b| a + b)); }
    sum_list, "Sum Charts From List", 0, |s, _i| {
        let v: Vec<(i32, f64)> = s.text(60).split(',').filter_map(|t| { let (n, m) = t.split_once('*').unwrap_or((t, "1")); Some((n.trim().parse().ok()?, m.trim().parse().ok().filter(|m| *m != 0.0).unwrap_or(1.0))) }).collect();
        if v.is_empty() { return put_joined(&s, None); }
        let d = if s.f(0) == 0.0 { v.len() as f64 } else { s.f(0) };
        let mut t = [0.0; 6];
        for (chart, m) in &v {
            let Some(x) = leg(&s, *chart, !s.yes(1)) else { continue };
            for k in 0..6 { t[k] += x[k] * if k < 4 { *m } else { 1.0 / m } / d; }
        }
        put_joined(&s, Some(t));
    }
    mul_bar, "Multiply Charts - Bar", 0, |s, _i| { let (a, b) = (leg(&s, 0, true), leg(&s, s.int(3), false)); put_joined(&s, match (a, b) { (Some(a), Some(b)) => Some(std::array::from_fn(|k| a[k] * s.f(4) * b[k] * s.f(5))), _ => None }); }
    mul_all, "Multiply All Charts", 0, |s, _i| { put_plain(&s, every(&s, 1.0, |a, b| a * b)); }
    spread_3, "Spread - 3 Chart", 0, |s, _i| { put_joined(&s, total(&s, &[(0, s.f(5)), (s.int(3), s.f(6)), (s.int(4), -s.f(7))], false)); }
    spread_4, "Spread - 4 Chart", 0, |s, _i| { put_joined(&s, total(&s, &[(0, s.f(3)), (s.int(0), -s.f(4)), (s.int(1), -s.f(5)), (s.int(2), s.f(6))], false)); }
    butterfly, "Spread - Butterfly", 0, |s, _i| { put_joined(&s, total(&s, &[(0, s.f(5)), (s.int(3), -s.f(6)), (s.int(4), s.f(7))], s.yes(2))); }
    combined, "Combination Symbol Chart", 0, |s, _i| {
        let mut v = vec![(0, s.f(1))];
        for k in 0..5 { if s.yes(2 + 3 * k) { v.push((s.int(3 + 3 * k), s.f(4 + 3 * k))); } }
        put_joined(&s, total(&s, &v, s.yes(0)));
    }
    overlay_bar, "Overlay (Bar)", 0, |s, _i| {
        let chart = if s.yes(0) { 0 } else { s.int(3) };
        put_plain(&s, leg(&s, chart, false).map(|v| std::array::from_fn(|k| v[k] * s.f(4))));
        for (k, w) in [(9, 9), (10, 10)] { s.set(k, series(&s, chart, w, false) * s.f(4)); }
    }
    overlay_line, "Overlay (Single Line)", 0, |s, _i| { s.set(0, shown(series(&s, s.int(3), s.int(0), false) * s.f(4), s.yes(5))); }
    overlay_end, "Overlay (Non-Sync)", 0, |s, i| {
        let v: [f64; 6] = std::array::from_fn(|k| s.sc.chart(s.int(3), 1000 + k as i32).map_or(NONE, |a| a[i]) * s.f(4));
        put_plain(&s, if i + s.n(2) >= s.sc.len() { Some(v) } else { None });
        for k in [9, 10] { s.set(k, if i + s.n(2) >= s.sc.len() { s.sc.chart(s.int(3), 997 + k as i32).map_or(NONE, |a| a[i]) * s.f(4) } else { NONE }); }
    }
    overlay_study, "Study Overlay - OHLC", 0, |s, i| {
        let (chart, id, sg) = (s.int(4), s.sub(4, 0), s.sub(4, 1));
        let m = if s.f(3) == 0.0 { 1.0 } else { s.f(3) };
        let of = |k: i32| { let v = s.sc.chart_study(chart, id, if s.yes(7) { k + 1 } else { sg }).map_or(NONE, |a| a[i]); if v == 0.0 && !s.yes(0) { NONE } else { v * m } };
        let v: [f64; 4] = [of(0), of(1), of(2), of(3)];
        put_joined(&s, Some([shown(v[0], s.yes(6)), shown(v[1], s.yes(6)), shown(v[2], s.yes(6)), shown(v[3], s.yes(6)), 0.0, 0.0]));
    }
    ticks_bar, "Bars in Ticks", 0, |s, i| {
        let (b, t) = (&s.b, s.tick());
        let (o, c) = match (s.sc.brick(i), s.sc.bar_type().0) { (Some(q), 10..=13) => q, (Some(q), 17) => (q.0.max(q.1), q.0.min(q.1)), _ => (b.o[i], b.c[i]) };
        put_bars(&s, [o / t, b.h[i] / t, b.l[i] / t, c / t]);
    }
    zero_bars, "Chart Bars with Zero Values", 0, |s, i| { let b = &s.b; put_bars(&s, [b.o[i], b.h[i], b.l[i], b.c[i]]); s.set(10, 0.0); }
    fund_bars, "Mutual Fund Bars", 0, |s, i| { let c = s.b.c[i]; let o = if i > 0 { s.b.c[i - 1] } else { c }; s.sets(&[(0, o), (1, c.max(o)), (2, c.min(o)), (3, c)]); }
    project, "Forward Projection Bars", 1, |s, i| {
        let b = &s.b;
        let n = s.n(0).max(1);
        let kept = !s.yes(1) && i >= n && s.x(0)[i - 1] == 1.0;
        for (k, a) in [&b.o, &b.h, &b.l, &b.c].into_iter().enumerate() { s.set(k, if kept { a[i - n] } else { NONE }); }
        if !s.sc.is_last_bar() { return; }
        s.x(0)[i] = 1.0;
        let n = s.n(0).min(i + 1).min(af_sdk::sys::AF_AHEAD);
        for (k, a) in [b.o, b.h, b.l, b.c].into_iter().enumerate() { s.sc.ahead(k, n).copy_from_slice(&a[i + 1 - n..=i]); }
    }
    daily, "Daily OHLC", 7, |s, i| {
        let b = &s.b;
        let weekday = |d: i64| (d + 4).rem_euclid(7);
        let day = |k: usize| { let d = b.day[k] as i64; if s.yes(13) { d + [1, 0, 0, 0, 0, 0, 2][weekday(d) as usize] } else { d } };
        let new = i == 0 || day(i) != day(i - 1);
        let inside = s.in_session(i);
        let on = !s.yes(7) || inside;
        let now = s.track(0, new, on);
        s.x(5)[i] = if on { b.v[i] } else { 0.0 } + if new { 0.0 } else { s.x(5)[i - 1] };
        let first = if new { NONE } else { s.x(6)[i - 1] };
        s.x(6)[i] = if first.is_nan() && inside { i as f64 } else { first };
        let (saturday, sunday) = (s.yes(4), s.yes(15) && s.yes(0));
        let wanted = |d: i64| match weekday(d) { 6 => saturday, 0 => sunday, _ => true };
        let (back, mut want) = (s.int(2).max(0), day(i));
        if s.yes(0) {
            for _ in 0..back {
                if want < day(0) { break; }
                want -= 1;
                if !sunday && weekday(want) == 0 { want -= 1; }
                if !saturday && weekday(want) == 6 { want -= 1; }
            }
        } else { want -= back as i64; }
        let from = s.x(4)[i] as usize;
        let of = if back == 0 && (!s.yes(0) || wanted(want)) { Some((from, i, now)) } else { s.earlier(0).find(|d| day(d.0) <= want && wanted(day(d.0))) };
        let on = of.is_some() && day(i) > s.sc.last_day() as i64 - s.n(5) as i64 && !(s.yes(9) && !inside);
        let ([mut o, mut h, mut l, mut c], vol) = match of.filter(|_| on) {
            None => ([NONE; 4], NONE),
            Some(d) if s.yes(0) => (d.2, s.x(5)[d.1]),
            Some(d) => { let of = |w: i32| s.chart(1, w).map_or(NONE, |a| a[d.1]); ([of(0), of(1), of(2), of(3)], of(4)) }
        };
        let (hl, oc) = (s.yes(3) && back == 0, s.yes(8));
        if hl { (h, l) = if on && (!s.yes(7) || inside) { (now[1], now[2]) } else { (NONE, NONE) }; }
        if oc { (o, c) = if on { (b.o[i], b.c[i]) } else { (NONE, NONE) }; }
        let hold = on && i > 0 && s.yes(7) && s.yes(12) && !inside;
        if hold { [o, h, l, c] = [0, 1, 2, 3].map(|k| s.o(k)[i - 1]); }
        let r = |v: f64| s.round(v, s.yes(6));
        let (o, h, l, c) = (r(o), r(h), r(l), r(c));
        for (k, v, own) in [(0, o, oc), (1, h, hl), (2, l, hl), (3, c, oc), (4, vol, false), (6, (o + h + l + c) / 4.0, hl || oc), (7, (h + l + c) / 3.0, hl || oc), (8, (h + l) / 2.0, hl)] {
            let v = if s.yes(10) && k != 4 { NONE } else { v };
            let v = if v.is_nan() && s.yes(11) { 0.0 } else { v };
            let start = if s.yes(9) || s.yes(7) && s.yes(12) && k != 4 { s.x(6)[i] } else { from as f64 };
            if on && back == 0 && !own && !(hold && k != 4) && start.is_finite() { s.flat(k, start as usize, v); } else { s.set(k, v); }
        }
        if i == 0 && s.yes(10) { s.sc.set_style(4, 3); }
    }
    daily_point, "Daily OHLC - Single Point", 13, |s, i| {
        let b = &s.b;
        for k in 0..5 { s.set(k, NONE); }
        let new = s.new_day();
        s.track(0, new, !s.yes(7) || s.in_session(i));
        let on = |k: usize| counts(&s, k, s.yes(4), s.yes(10)) && b.day[k] as i64 > s.sc.last_day() as i64 - s.n(5) as i64;
        let value = |k: usize, at: usize| if s.yes(0) { s.x(k)[at] } else { s.chart(1, k as i32).map_or(NONE, |a| a[at]) };
        let half = s.tick() / 2.0;
        let mark = |at: usize| {
            if !on(at) { return; }
            for (k, a) in [b.o, b.h, b.l, b.c].into_iter().enumerate() {
                let v = value(k, at);
                for j in s.x(4)[at] as usize..=at { s.o(k)[j] = if (a[j] - v).abs() < half { v } else { NONE }; }
            }
        };
        if new && i > 0 { mark(i - 1); }
        if s.sc.is_last_bar() { mark(i); }
        for (k, a) in [(1usize, b.h), (2, b.l)] {
            let old = if new { NONE } else { s.x(k + 4)[i - 1] };
            let v = value(k, i);
            let hit = on(i) && (a[i] - v).abs() < half;
            s.x(k + 4)[i] = if hit { i as f64 } else { old };
            if hit && s.yes(8) { s.sc.text(((b.day[i] * 4 + k as i32) & 0xff_ffff) + 1, i, v, &format!("  {}", s.price(v)), s.own(k), 8, 0); }
            if s.yes(9) {
                let rays = |m: usize, v: f64| s.rays(4 + k * 3, m, v, (4, false), false, "");
                if hit && old.is_finite() { rays(old as usize, NONE); }
                if hit { rays(i, v); } else { rays(i, NONE); }
            }
        }
    }
    range_bands, "Daily Range Bands", 5, |s, i| {
        let b = &s.b;
        let new = s.new_day();
        let now = s.track(0, new, true);
        let ([_, mut h, mut l, _], chart) = (now, s.int(0));
        let (first, k) = (s.x(4)[i] as usize, s.int(5).max(0) as usize);
        let at = if k == 0 { Some(first) } else if chart == s.sc.chart_number() { first.checked_sub(k) } else { s.earlier(0).nth(k - 1).map(|d| d.0) };
        let r = at.map_or(NONE, |k| s.csg(0).map_or(0.0, |a| if a[k].is_nan() { 0.0 } else { a[k] })) * if s.f(3) == 0.0 { 1.0 } else { s.f(3) };
        if s.yes(4) { let of = |w: i32| s.sc.chart(chart, w).map_or(NONE, |a| a[i]); (h, l) = (of(1), of(2)); }
        let (today_h, today_l) = (h, l);
        let close = s.earlier(0).next().map(|d| d.2[3]);
        if let (true, Some(c)) = (s.yes(1), close) { h = h.max(c); l = l.min(c); }
        let (u, d) = (l + r, h - r);
        let rest = !new && s.yes(6);
        let met = rest && s.o(0)[i - 1] - s.o(1)[i - 1] <= r;
        let shown = s.int(2) == 0 || s.sc.last_day() - b.day[i] < s.int(2);
        let (u, d) = if rest && !met { (if today_l <= s.o(1)[i - 1] { s.o(1)[i - 1] + r } else { u }, if today_h >= s.o(0)[i - 1] { s.o(0)[i - 1] - r } else { d }) } else { (u, d) };
        s.sets(&if !shown { [(0, NONE), (1, NONE)] } else if met { [(0, s.o(0)[i - 1]), (1, s.o(1)[i - 1])] } else { [(0, u), (1, d)] });
    }
    retrace, "Auto Retracement/Projection", 1, |s, i| {
        let (one, b) = (s.yes(21), &s.b);
        let (hi, lo) = if one { (b.o[i], b.o[i]) } else { (b.h[i], b.l[i]) };
        let id = |k: usize| s.period(s.int(0), s.int(1), k) * 2 + (s.yes(18) && s.sc.evening().is_some() && s.in_session(k)) as i64;
        let new = i == 0 || id(i) != id(i - 1);
        let (h, l) = if new { (hi, lo) } else { (s.o(0)[i - 1].max(hi), s.o(1)[i - 1].min(lo)) };
        s.x(0)[i] = if new { b.o[i] } else { s.x(0)[i - 1] };
        if s.sc.last_day() - b.day[i] >= s.n(22) as i32 { for k in 0..16 { s.set(k, NONE); } return; }
        s.sets(&[(0, h), (1, l)]);
        let last = if one { b.o[i] } else { b.c[i] };
        let up = match s.int(19) { 1 => true, 2 => false, _ => last >= s.x(0)[i] };
        for k in 0..14 {
            let r = s.f(3 + k) * (h - l);
            let v = if s.f(3 + k) == 0.0 { NONE } else if up { h + if s.int(2) == 1 { -r } else { r } } else { l + if s.int(2) == 1 { r } else { -r } };
            s.set(2 + k, s.round(v, s.yes(20)));
        }
    }
    trendlines, "Automatic Trendlines", 0, |s, i| {
        for k in 0..2 { s.o(k)[i] = NONE; }
        if !s.sc.is_last_bar() { return; }
        let hold = s.sc.keep();
        let every = s.f(5).max(0.0);
        let same = !s.sc.is_full_recalc() && hold[0] > 0.0 && (i as f64) < hold[0] + every;
        let end = i.saturating_sub(s.int(1).max(0) as usize);
        let from = end.checked_sub(s.n(0));
        if !same {
            hold[0] = i as f64;
            for (k, a, sign) in [(0usize, s.src(9), 1.0), (1, s.src(8), -1.0)] {
                let ok = |j: usize| a[j].is_finite() && !(k == 0 && s.yes(10) && a[j] == 0.0);
                let p = |j: usize| a[j] * sign;
                (hold[1 + 3 * k], hold[2 + 3 * k], hold[3 + 3 * k]) = (NONE, 0.0, 0.0);
                let Some(m) = from.and_then(|from| (from..=end).rev().filter(|j| ok(*j)).min_by(|x, y| p(*x).total_cmp(&p(*y)))) else { continue };
                let Some(g) = (m + 1..=end).filter(|j| ok(*j)).map(|j| (p(j) - p(m)) / (j - m) as f64).min_by(f64::total_cmp) else { continue };
                (hold[1 + 3 * k], hold[2 + 3 * k], hold[3 + 3 * k]) = (m as f64, a[m], g * sign);
            }
        }
        for k in 0..2usize {
            s.o(k)[..=i].fill(NONE);
            let (m, y, g) = (hold[1 + 3 * k], hold[2 + 3 * k], hold[3 + 3 * k]);
            if m.is_nan() || !s.yes(3 + k) || m as usize > i { s.sc.ahead(k, 0); continue; }
            let m = m as usize;
            for j in m..=i { s.o(k)[j] = y + g * (j - m) as f64; }
            for (j, v) in s.sc.ahead(k, if s.yes(6) { 10 } else { 0 }).iter_mut().enumerate() { *v = y + g * (i + 1 + j - m) as f64; }
        }
    }
    time_line, "Time Line", 0, |s, i| {
        let (at, spare) = (s.int(0) as i64, s.int(5) as i64 * 60);
        let ok = |l: i64| s.int(7) == 0 || (l.div_euclid(86_400) + 3).rem_euclid(7) + 1 == s.int(7) as i64;
        time_mark(&s, i, false, s.yes(1));
        if i > 0 {
            let (a, z) = (s.local(i - 1), s.local(i));
            let t = (z - at).div_euclid(86_400) * 86_400 + at;
            if t > a && t <= z {
                let k = if t == z || s.int(6) == 0 && z - t < t - a { i } else { i - 1 };
                if (s.local(k) - t).abs() <= spare && ok(t) { time_mark(&s, k, true, s.yes(1)); }
            }
        }
        if s.yes(4) && s.sc.is_last_bar() {
            let n = 100;
            let v = coming(&s, n, |l| (l - at).rem_euclid(86_400) < s.sc.bar_seconds() as i64 && ok(l));
            let o = s.sc.ahead(0, n);
            o.fill(NONE);
            for j in &v { o[*j] = 1.0; }
            if s.yes(8) && s.yes(1) { for (m, j) in v.iter().enumerate() { let (c, _, size) = s.sc.look(2); s.sc.text_bar(-1 - m as i32, i + 1 + j, s.f(2), &s.text(60), c, size.max(9), 16); } }
        }
    }
    date_line, "Date-Time Line", 0, |s, i| {
        let at = s.f(0) as i64 * 86_400;
        time_mark(&s, i, false, s.yes(1));
        if at > 0 && i > 0 {
            let (a, z) = (s.local(i - 1), s.local(i));
            if a < at && z >= at {
                let k = if z == at || s.int(6) == 0 && z - at < at - a { i } else { i - 1 };
                let spare = s.int(5) as i64 * 60;
                if (s.local(k) - at).abs() <= spare || z.div_euclid(86_400) == at.div_euclid(86_400) { time_mark(&s, if (s.local(k) - at).abs() <= spare { k } else { i }, true, s.yes(1)); }
            }
        }
        if s.yes(4) && s.sc.is_last_bar() { let v = coming(&s, 100, |l| at > 0 && (0..s.sc.bar_seconds() as i64).contains(&(l - at))); let o = s.sc.ahead(0, 100); o.fill(NONE); for j in &v { o[*j] = 1.0; } }
    }
    highlight, "Time Range Highlight", 0, |s, i| { time_band(&s, s.b.c[i]); }
    highlight_t, "Time Range Highlight - Transparent", 0, |s, _i| { time_band(&s, 1.0); }
    session, "Session Indicator", 0, |s, i| { s.set(0, 1.0); s.tint(0, s.in_session(i)); }
    disorder, "Out of Order Timestamps Detector", 0, |s, i| { s.set(0, (i > 0 && s.b.t[i] < s.b.t[i - 1]) as i32 as f64); }
    wall_clock, "Clock - RealTime", 0, |s, i| {
        s.set(0, NONE);
        if !s.sc.is_last_bar() { return; }
        let _ = i;
        let t = (local_now(&s) + s.int(8) as i64 * 3600).rem_euclid(86_400);
        let (h, m, q) = (t / 3600, t / 60 % 60, t % 60);
        s.label(0, &if s.yes(3) { format!("{}:{m:02}:{q:02} {}", if h >= 13 { h - 12 } else { h }, if h < 12 { "am" } else { "pm" }) } else { format!("{h}:{m:02}:{q:02}") }, s.yes(7), s.yes(4), s.yes(5));
    }
    countdown, "CountDown Timer", 1, |s, i| {
        let b = &s.b;
        s.set(0, 0.0);
        if i > 0 && s.x(0)[i] == 0.0 && !s.sc.is_full_recalc() && s.yes(6) && (s.yes(8) || s.sc.is_last_bar()) { s.sc.alert("Bar has completed", 1); }
        s.x(0)[i] = 1.0;
        if !s.sc.is_last_bar() { return; }
        let (ty, p) = s.sc.bar_type();
        let t = s.tick();
        let per = s.sc.bar_seconds() as i64;
        let (left, text) = match ty {
            0 if per > 0 => {
                let q = (s.sc.now() - b.t[i]) / 1_000_000_000;
                let q = if s.yes(4) { per - q.rem_euclid(per) } else { (per - q).max(0) };
                (q as f64, if s.yes(3) { format!("{q}") } else { clock(q, s.yes(9)) })
            }
            1 | 2 | 14 => { let have = match ty { 1 => b.v[i], 2 => b.nt[i], _ => (b.av[i] - b.bv[i]).abs() }; let q = (p[0] - have).max(0.0); (q, if s.yes(3) { format!("{q:.0}") } else { format!("{q:.0} {}", ["", "Volume", "Trades"].get(ty as usize).copied().unwrap_or("Delta")) }) }
            3..=8 => { let q = (p[0] - (b.h[i] - b.l[i]) / t).round().max(0.0); (q, if s.yes(5) || s.yes(3) { format!("{q:.0}") } else { format!("Range {}", s.price(q * t)) }) }
            10..=13 => { let q = (p[0] - s.sc.brick(i).map_or(0.0, |q| (q.1 - q.0).abs()) / t).round().max(0.0); (q, if s.yes(3) { format!("{q:.0}") } else { format!("Renko {q:.0}T") }) }
            _ => (0.0, String::new()),
        };
        s.set(0, left);
        if s.yes(11) {
            let (c, back, size) = s.sc.look(0);
            let d = af_sdk::sys::AfDraw { id: i32::MAX, kind: af_sdk::sys::AF_TEXT, bar1: i as i32 + 2, bar2: 0, y1: b.c[i], y2: 0.0, color: c, background: if s.yes(7) || back == 0 { u32::MAX } else { back }, width: size.max(8), align: if s.yes(13) { 16 } else { 0 } + if s.yes(12) { 0 } else { 32 }, ..Default::default() };
            s.sc.draw(d, &text);
        } else { s.label(0, &text, s.yes(7), s.yes(12), s.yes(13)); }
    }
    symbol, "Symbol Display", 0, |s, _i| {
        s.set(0, NONE);
        if !s.sc.is_last_bar() { return; }
        let or = |t: Option<String>| t.filter(|t| !t.is_empty());
        let mut t = if s.yes(5) { or(s.sc.name(-1, 2, 0)).unwrap_or("(none)".into()) } else { or(Some(s.text(60))).or(s.sc.name(0, 0, -1)).unwrap_or_default() };
        if let (true, Some(x)) = (s.yes(7), or(s.sc.name(-1, 3, 0))) { t += " "; t += &x; }
        s.label(0, &t, s.yes(3), s.yes(6), false);
    }
    rollover, "Rollover Date Display", 0, |s, _i| { s.set(0, NONE); if s.sc.is_last_bar() { s.label(0, &format!("Rollover: {}", s.sc.name(-1, 4, 0).unwrap_or("not known".into())), s.yes(7), s.yes(4), s.yes(5)); } }
    change, "Bar/Daily Price Change Display", 0, |s, i| {
        s.set(0, NONE);
        if !s.sc.is_last_bar() || i == 0 { return; }
        let d = if s.int(5) == 0 { s.b.c[i] - s.b.c[i - 1] } else {
            s.sc.quote().filter(|q| q.prev_close > 0.0).map_or_else(|| s.b.c[i] - was(s.b.c, s.b.day.partition_point(|d| *d < s.b.day[i])), |q| if q.last > 0.0 { q.last } else { s.b.c[i] } - q.prev_close)
        };
        s.label(0, &if d.is_nan() { String::new() } else { s.price(d) }, s.yes(3), s.yes(4), false);
    }
    sg_label, "Text Display For Study", 0, |s, i| {
        s.set(0, NONE);
        if !s.sc.is_last_bar() { return; }
        let v = s.sg(3).map_or(NONE, |a| back(a, i, s.int(5).max(0) as usize));
        let name = if s.yes(4) { s.sc.name(0, s.int(3), s.sub(3, 0) - 1).map_or(String::new(), |n| format!("{n}: ")) } else { String::new() };
        let pre = s.text(6);
        let val = if s.yes(8) { if v != 0.0 && v.is_finite() { s.text(9) } else { " ".into() } } else { value(&s, v) };
        s.label_in(0, &format!("{}{name}{val}{}", if pre.is_empty() { pre.clone() } else { format!("{pre} ") }, s.text(7)), !s.yes(11), true, s.yes(10), above(&s, v));
    }
    csg_label, "Text Display For Study from Chart", 0, |s, i| {
        s.set(0, NONE);
        if !s.sc.is_last_bar() { return; }
        let v = s.csg(3).map(|a| back(a, i, s.int(5).max(0) as usize)).filter(|v| v.is_finite()).unwrap_or(0.0);
        let name = if s.yes(4) { s.sc.name(s.int(3), s.sub(3, 0), s.sub(3, 1) - 1).map_or(String::new(), |n| format!("{n}: ")) } else { String::new() };
        let pre = s.text(8);
        let val = if s.yes(6) { if v != 0.0 && v.is_finite() { s.text(7) } else { " ".into() } } else { value(&s, v) };
        s.label_in(0, &format!("{}{name}{val}{}", if pre.is_empty() { pre.clone() } else { format!("{pre} ") }, s.text(9)), !s.yes(11), true, true, above(&s, v));
    }
    panel, "Woodies Panel", 0, |s, i| {
        for k in 0..11 { s.set(k, NONE); if i > 0 && k != 4 { s.o(k)[i - 1] = NONE; } }
        if !s.sc.is_last_bar() || i == 0 { return; }
        let (b, m) = (&s.b, i - 1);
        let of = |no: usize, sg: i32| s.sc.study(s.int(no), sg);
        let num = |no: usize, sg: i32, k: usize| of(no, sg).map(|a| a[k]).filter(|v| v.is_finite()).unwrap_or(0.0);
        let (ph, pl, before) = (num(8, 1, i), num(8, 2, i), num(4, 1, m));
        let d = num(4, 1, i) - before;
        let (ty, p) = s.sc.bar_type();
        let far = if (3..=8).contains(&ty) { p[0] * s.tick() } else { p[0] } + s.f(5) * s.tick();
        let (angle, side) = (num(11, 8, i), num(11, 4, i));
        let two = |a: f64, z: f64| format!("{} {}", s.price(a), s.price(z));
        let rows: Vec<(usize, String, &str)> = vec![
            (5, format!("{:.2}", ph - before), "CCIDiff H"), (0, format!("{d:.2}"), "CCIDiff"), (6, format!("{:.2}", pl - before), "CCIDiff L"),
            (7, two(b.h[m], b.h[i]), "High Prev/Cur"), if s.yes(9) { (8, two(b.c[m], b.c[i]), "Last Prev/Cur") } else { (8, s.price(b.c[i]), "Last Price") }, (9, two(b.l[m], b.l[i]), "Low Prev/Cur"),
            (1, s.price(b.l[i] + far), "ProjHigh"), (2, s.price(b.h[i] - far), "ProjLow"), (3, format!("{ph:.1}  {pl:.1}"), "CCI Pred. H/L"), (10, format!("{angle:.1}\u{b0}"), "EMA Angle"),
        ];
        let step = (s.f(0) - s.f(1)) / (rows.len() + 1) as f64;
        for (k, (no, t, name)) in rows.into_iter().enumerate() {
            let (c1, c2, size) = s.sc.look(no);
            let changed = match no { 7 => b.h[i] > b.h[m], 9 => b.l[i] < b.l[m], _ => false };
            let color = if changed && c2 != 0 { c2 } else { c1 };
            s.sc.text(no as i32 + 1, i + 1 + s.int(12).max(0) as usize, s.f(0) - step * (k + 1) as f64, &if s.yes(2) { format!("{t} {name}") } else { t }, color, size.max(8), 16);
        }
        s.sets(&[(0, d), (1, b.l[i] + far), (2, b.h[i] - far), (3, ph), (5, ph - before), (6, pl - before), (7, b.h[i]), (8, b.c[i]), (9, angle)]);
        for (k, v) in [(3, pl), (7, b.h[m]), (8, b.c[m]), (9, b.l[m])] { s.o(k)[m] = v; }
        s.color(4, if side != 0.0 { s.sc.look(4).0 } else { s.sc.look(4).1 });
        s.sc.ahead(4, s.n(3)).fill(1.0);
    }
    divergence, "Divergence Detector", 2, |s, i| {
        let (Some(r), n) = (s.sg(1), s.n(2)) else { return };
        (s.x(0)[i], s.x(1)[i]) = (s.src(0)[i] / s.tick(), r[i] / if s.f(5) == 0.0 { 1.0 } else { s.f(5) });
        let angle = |a: &[f64]| ta::slope(a, i, n).atan().to_degrees();
        let (p, q) = (angle(s.x(0)), angle(s.x(1)));
        let d = p - q;
        let on = d.abs() >= s.f(3) || p * q < 0.0 && d.abs() >= s.f(4);
        s.sets(&[(0, p), (1, q), (2, d), (3, if on && d < 0.0 { s.b.l[i] - s.tick() } else { 0.0 }), (4, if on && d > 0.0 { s.b.h[i] + s.tick() } else { 0.0 })]);
    }
    scale_room, "Custom Scale Control", 0, |s, i| {
        for k in 0..2 { s.o(k)[i] = NONE; }
        if !s.sc.is_last_bar() { return; }
        for k in 0..2 { s.o(k)[..=i].fill(NONE); }
        let (h, l) = (s.b.h[i], s.b.l[i]);
        let r = if h > l { h - l } else { s.f(1) } / (s.f(0) / 100.0).max(0.01);
        s.sets(&[(0, (h + l + r) / 2.0), (1, (h + l - r) / 2.0)]);
    }
    recalc, "Chart Recalculation - Periodic", 0, |s, _i| {
        if !s.sc.is_last_bar() { return; }
        let (now, last) = (s.sc.now() as f64 / 1e9, &mut s.sc.keep()[0]);
        if *last == 0.0 { *last = now; }
        if (now - *last).abs() > s.f(0) { *last = now; s.sc.log("Performing full recalculation of chart"); s.sc.ask(af_sdk::sys::AF_ASK_RECALC, 0.0); }
    }
    write_bar, "Write Bar Data To File", 1, |s, _i| {
        let sep = if s.int(0) == 1 { '\t' } else { ',' };
        let head = ["Date", "Time", "Open", "High", "Low", "Last", "Volume", "NumberOfTrades", "BidVolume", "AskVolume"].join(&sep.to_string());
        write_bars(&s, path(&s, "-BarData.txt"), &head, |k| bar_text(&s, k, sep, s.yes(1), false));
    }
    write_all, "Write Bar and Study Data To File", 1, |s, i| {
        if !s.sc.is_last_bar() { return; }
        let v: Vec<(String, &[f64])> = (1..200).filter_map(|id| Some((id, s.sc.name(0, id, -1)?))).flat_map(|(id, n)| (0..60).filter_map(|k| Some((format!("{n} {}", s.sc.name(0, id, k)?).replace(',', " "), s.sc.study(id, k + 1)?))).collect::<Vec<_>>()).filter(|c| s.yes(2) || c.1[..=i].iter().any(|v| v.is_finite() && *v != 0.0)).collect();
        let head = format!("Date,Time,Open,High,Low,Last,Volume,NumberOfTrades,BidVolume,AskVolume{}", v.iter().map(|c| format!(",{}", c.0)).collect::<String>());
        let renko = s.yes(4) && (10..=13).contains(&s.sc.bar_type().0);
        write_bars(&s, path(&s, "-BarStudyData.csv"), &head, |k| bar_text(&s, k, ',', false, renko) + &v.iter().map(|c| if c.1[k].is_finite() { format!(",{}", c.1[k]) } else { ",".into() }).collect::<String>());
    }
}
fn value(s: &St, v: f64) -> String {
    if v.is_nan() { String::new() } else { s.price(v) }
}
fn above(s: &St, v: f64) -> Option<u32> {
    s.yes(12).then(|| s.f(if v >= s.f(13) { 14 } else { 15 }) as u32)
}
fn time_band(s: &St, v: f64) {
    let (a, z) = if s.yes(3) { s.sc.session() } else { (s.int(0), s.int(1)) };
    let (a, z) = (a as i64, z as i64);
    let on = |t: i64| if a <= z { (a..=z).contains(&t) } else { t >= a || t <= z };
    let of = |t: i64| if on(t) { v } else { 0.0 };
    s.set(0, of(s.b.time[s.i] as i64));
    if s.yes(4) && s.sc.is_last_bar() && s.sc.bar_seconds() > 0 { for (k, v) in s.sc.ahead(0, 200).iter_mut().enumerate() { *v = of(s.later(k).rem_euclid(86_400)); } }
}
