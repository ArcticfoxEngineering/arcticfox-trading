use crate::grid::{parse_hms, parse_ymd};
use af_core::store::{civil, DAY};
use af_core::{Nanos, Side};
use std::{io::Write, path::Path};

pub const DIR: &str = "logs";
const CLEARED: &str = "Account cleared";
pub const REPLAY: &str = "Replay ";
const FLAT: &str = "Account flat";

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub ts: Nanos,
    pub what: String,
    pub id: String,
    pub sym: String,
    pub side: Side,
    pub qty: u32,
    pub kind: String,
    pub info: String,
    pub fill: Option<(f64, f64, f64, Nanos)>,
}
impl Entry {
    fn line(&self) -> String {
        let nums = self.fill.map_or(String::new(), |f| format!(" | {} {} {} {}", f.0, f.1, f.2, f.3));
        format!("{} {} {} {} {:?} {} {} {}{nums}", time(self.ts), self.what, self.id, self.sym, self.side, self.qty, self.kind, self.info)
    }
    fn parse(l: &str) -> Option<Entry> {
        let (l, nums) = l.split_once(" | ").unwrap_or((l, ""));
        let (when, rest) = l.split_once("Z ")?;
        let (d, t) = when.split_once('T')?;
        let w: Vec<&str> = rest.split(' ').collect();
        let n = w.iter().position(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()))?;
        let k = n + 1 + w[n + 1..].iter().position(|x| matches!(*x, "Buy" | "Sell"))?;
        let f: Vec<&str> = nums.split(' ').collect();
        let fill = if let [p, tick, value, at] = f[..] { p.parse().ok().zip(tick.parse().ok()).zip(value.parse().ok().zip(at.parse().ok())).map(|((p, t), (v, a))| (p, t, v, a)) } else { None };
        Some(Entry {
            ts: (parse_ymd(d)? as i64 * 86_400 + parse_hms(t)? as i64) * 1_000_000_000, what: w[..n].join(" "), id: w[n].into(), sym: w[n + 1..k].join(" "), side: if w[k] == "Buy" { Side::Buy } else { Side::Sell },
            qty: w.get(k + 1)?.parse().ok()?, kind: w.get(k + 2)?.to_string(), info: w[k + 3..].join(" ").trim().into(), fill,
        })
    }
}
fn time(ts: Nanos) -> String {
    let ((y, m, d), s) = (civil(ts.div_euclid(DAY)), ts.rem_euclid(DAY) / 1_000_000_000);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}
fn file(ts: Nanos) -> String {
    let (y, m, d) = civil(ts.div_euclid(DAY));
    format!("orders-{y:04}{m:02}{d:02}.log")
}
fn append(dir: &Path, ts: Nanos, line: &str) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(file(ts))).and_then(|mut f| f.write_all(format!("{line}\n").as_bytes()));
}
pub fn write(e: &Entry) {
    if !cfg!(test) { append(Path::new(DIR), e.ts, &e.line()); }
}
pub fn flat(ts: Nanos, replay: bool) {
    write(&Entry { ts, what: format!("{}{FLAT}", if replay { REPLAY } else { "" }), id: "0".into(), sym: String::new(), side: Side::Buy, qty: 0, kind: "-".into(), info: String::new(), fill: None });
}
pub fn clear(ts: Nanos) {
    if !cfg!(test) { append(Path::new(DIR), ts, &format!("{} {CLEARED}", time(ts))); }
}
pub fn read(dir: &Path, from: Nanos, to: Nanos) -> (Vec<Entry>, Nanos) {
    let (a, b) = (file(from.max(0)), file(to));
    let mut names: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.starts_with("orders-") && n.ends_with(".log") && *n >= a && *n <= b).collect();
    names.sort();
    let (mut out, mut since) = (vec![], 0);
    for n in names {
        let Ok(t) = std::fs::read(dir.join(n)) else { continue };
        for l in String::from_utf8_lossy(&t).lines() {
            if let Some(t) = l.strip_suffix(CLEARED) { out.clear(); since = Entry::parse(&format!("{t}x 0 x Buy 0 x ")).map_or(since, |e| e.ts); continue; }
            out.extend(Entry::parse(l).filter(|e| e.ts >= from && e.ts <= to));
        }
    }
    (out, since)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pair { pub sym: String, pub long: bool, pub qty: u32, pub t_in: Nanos, pub t_out: Nanos, pub p_in: f64, pub p_out: f64, pub fee: f64, pub pl: f64 }

#[derive(Clone, Copy)]
pub struct How<'a> { pub lifo: bool, pub filter: bool, pub start: Nanos, pub fee: &'a dyn Fn(&str) -> f64 }

pub fn pairs(v: &[Entry], how: &How) -> Vec<Pair> {
    let mut open: std::collections::HashMap<(bool, &str), Vec<(i32, u32, f64, Nanos)>> = Default::default();
    let mut old: std::collections::HashMap<(bool, &str), i32> = Default::default();
    let mut out = vec![];
    for e in v {
        let (replay, what) = e.what.strip_prefix(REPLAY).map_or((false, e.what.as_str()), |w| (true, w));
        if what == FLAT { open.retain(|k, _| k.0 != replay); old.retain(|k, _| k.0 != replay); }
        if what != "Fill" { continue; }
        let Some((px, tick, value, at)) = e.fill else { continue };
        let at = if at > 0 { at } else { e.ts };
        let (dir, mut left) = (e.side.sign(), e.qty);
        let was = old.entry((replay, &e.sym)).or_default();
        if e.ts < how.start { *was += dir * left as i32; continue; }
        if how.filter && *was != 0 {
            let n = *was + dir * left as i32;
            if n != 0 && n.signum() == was.signum() { *was = n; continue; }
            (*was, left) = (0, n.unsigned_abs());
        }
        let lots = open.entry((replay, &e.sym)).or_default();
        while left > 0 && lots.first().is_some_and(|l| l.0 != dir) {
            let k = if how.lifo { lots.len() - 1 } else { 0 };
            let l = &mut lots[k];
            let q = l.1.min(left);
            let fee = (how.fee)(&e.sym) * 2.0 * q as f64;
            let pl = (px - l.2) * -dir as f64 / tick.max(1e-12) * value * q as f64 - fee;
            out.push(Pair { sym: e.sym.clone(), long: l.0 > 0, qty: q, t_in: l.3, t_out: at, p_in: l.2, p_out: px, fee, pl });
            (l.1, left) = (l.1 - q, left - q);
            if l.1 == 0 { lots.remove(k); }
        }
        if left > 0 { lots.push((dir, left, px, at)); }
    }
    out
}

pub fn keep_day(line: &str) {
    if !cfg!(test) { let _ = std::fs::create_dir_all(DIR).and_then(|_| std::fs::write(Path::new(DIR).join("day.txt"), line)); }
}
pub fn kept_day(day: u32) -> f64 {
    if cfg!(test) { 0.0 } else { std::fs::read_to_string(Path::new(DIR).join("day.txt")).map_or(0.0, |t| day_value(&t, day)) }
}
fn day_value(t: &str, day: u32) -> f64 {
    t.trim().split_once(' ').filter(|x| x.0.parse() == Ok(day)).and_then(|x| x.1.parse().ok()).filter(|v: &f64| v.is_finite()).unwrap_or(0.0)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stat { pub name: String, pub n: usize, pub wins: usize, pub win: f64, pub loss: f64, pub best: f64, pub worst: f64 }
impl Stat {
    pub fn net(&self) -> f64 { self.win + self.loss }
    pub fn cells(&self) -> Vec<String> {
        let n = self.n.max(1) as f64;
        let pf = if self.loss < 0.0 { format!("{:.2}", self.win / -self.loss) } else { String::new() };
        vec![self.name.clone(), self.n.to_string(), format!("{:.1}", self.wins as f64 * 100.0 / n), format!("{:.2}", self.net()), format!("{:.2}", self.net() / n), format!("{:.2}", self.win), format!("{:.2}", self.loss), pf, format!("{:.2}", self.best), format!("{:.2}", self.worst)]
    }
}
pub fn stats(p: &[Pair]) -> Vec<Stat> {
    let mut m: std::collections::BTreeMap<(u8, String), Stat> = Default::default();
    for x in p {
        let day = { let (y, mo, d) = civil(x.t_out.div_euclid(DAY)); format!("{y:04}-{mo:02}-{d:02}") };
        for k in [(0, "All".to_string()), (1, x.sym.clone()), (2, day)] {
            let s = m.entry(k.clone()).or_insert_with(|| Stat { name: k.1.clone(), ..Default::default() });
            s.n += 1;
            if x.pl > 0.0 { (s.wins, s.win) = (s.wins + 1, s.win + x.pl); } else { s.loss += x.pl; }
            (s.best, s.worst) = (s.best.max(x.pl), s.worst.min(x.pl));
        }
    }
    m.into_values().collect()
}
pub fn utc(ts: Nanos) -> String { time(ts).replace(['T', 'Z'], " ").trim().into() }

pub fn stamp() -> String {
    let t = af_ui::sys::local_time();
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t[0], t[1], t[2], t[3], t[4], t[5])
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEC: i64 = 1_000_000_000;

    #[test]
    fn lines_are_read_back() {
        let e = Entry { ts: 1_798_002_815 * SEC, what: "Fill".into(), id: "12".into(), sym: "BTCUSDT-BINANCE + X".into(), side: Side::Sell, qty: 3, kind: "StpLmt".into(), info: "110'16.5".into(), fill: Some((110.515625, 0.015625, 15.625, 1_798_002_815_123_456_789)) };
        assert_eq!(Entry::parse(&e.line()), Some(e));
        let q = Entry::parse("2026-12-22T05:13:35Z Order rejected 2 NQ Buy 1 Mkt There is no market price for this symbol yet").unwrap();
        assert_eq!((q.what.as_str(), q.id.as_str(), q.sym.as_str(), q.qty, q.info.as_str(), q.fill), ("Order rejected", "2", "NQ", 1, "There is no market price for this symbol yet", None));
        assert_eq!(time(q.ts), "2026-12-22T05:13:35Z");
        assert_eq!(Entry::parse("2026-12-22T05:13:35Z Order canceled 4 ES Sell 1 Stp").map(|e| e.info), Some(String::new()));
        for l in ["", "2026-12-21T11:30:13Z fill tag=af-1 px=19999 qty=1", "2026-12-21T11:48:13Z study alert x: wall events on last bar: 1 bullish"] { assert_eq!(Entry::parse(l), None, "{l}"); }
    }
    fn fill(day: i64, sym: &str, side: Side, qty: u32, px: f64) -> Entry {
        Entry { ts: day * DAY, what: "Fill".into(), id: "1".into(), sym: sym.into(), side, qty, kind: "Mkt".into(), info: String::new(), fill: Some((px, 0.25, 12.5, day * DAY)) }
    }
    #[test]
    fn fills_pair_first_in_first_out_and_statistics_add_up() {
        let v = [fill(1, "ES", Side::Buy, 1, 100.0), fill(1, "ES", Side::Buy, 2, 101.0), fill(2, "ES", Side::Sell, 2, 102.0), fill(2, "ES", Side::Sell, 2, 100.0), fill(2, "NQ", Side::Sell, 1, 50.0), fill(3, "NQ", Side::Buy, 1, 51.0)];
        let free = |_: &str| 0.0;
        let how = How { lifo: false, filter: true, start: 0, fee: &free };
        let p = pairs(&v, &how);
        let q = pairs(&v[..3], &How { lifo: true, fee: &|_| 2.0, ..how });
        assert_eq!(q.iter().map(|x| (x.qty, x.p_in, x.fee, x.pl)).collect::<Vec<_>>(), vec![(2, 101.0, 8.0, 92.0)]);
        let late = How { start: 2 * DAY, ..how };
        assert_eq!(pairs(&v[..4], &late), vec![]);
        let more = [&v[..4], &[fill(3, "ES", Side::Buy, 1, 99.0)]].concat();
        assert_eq!(pairs(&more, &late).iter().map(|x| (x.long, x.qty, x.pl)).collect::<Vec<_>>(), vec![(false, 1, 50.0)]);
        assert_eq!(pairs(&more, &How { filter: false, ..late }).iter().map(|x| x.p_in).collect::<Vec<_>>(), vec![102.0]);
        assert_eq!((day_value("20261223 -12.50\n", 20261223), day_value("20261222 5", 20261223), day_value("", 1)), (-12.5, 0.0, 0.0));
        assert_eq!(p.iter().map(|x| (x.qty, x.pl)).collect::<Vec<_>>(), vec![(1, 100.0), (1, 50.0), (1, -50.0), (1, -50.0)]);
        assert!(!p[3].long && p[3].sym == "NQ");
        let s = stats(&p);
        let all = &s[0];
        assert_eq!((all.name.as_str(), all.n, all.wins, all.net(), all.best, all.worst), ("All", 4, 2, 50.0, 100.0, -50.0));
        assert_eq!(s.len(), 1 + 2 + 2);
        assert_eq!(all.cells()[7], "1.50");
        let then = |day, side| Entry { ts: 9 * DAY, ..fill(day, "ES", side, 1, 1.0) };
        let p = &pairs(&[then(1, Side::Buy), then(2, Side::Sell)], &how)[0];
        assert_eq!((p.t_in, p.t_out), (DAY, 2 * DAY));
        assert!(pairs(&[Entry { fill: None, ..fill(1, "ES", Side::Buy, 1, 1.0) }], &how).is_empty());
    }
    #[test]
    fn lots_from_before_a_flat_start_do_not_pair() {
        let none = |_: &str| 0.0;
        let how = How { lifo: false, filter: true, start: 0, fee: &none };
        let mark = |day: i64, what: &str| Entry { ts: day * DAY, what: what.into(), id: "0".into(), sym: String::new(), side: Side::Buy, qty: 0, kind: "-".into(), info: String::new(), fill: None };
        assert_eq!(Entry::parse(&mark(2, "Replay Account flat").line()), Some(mark(2, "Replay Account flat")));
        let v = [fill(1, "ES", Side::Buy, 1, 100.0), mark(2, FLAT), fill(3, "ES", Side::Sell, 1, 110.0), fill(4, "ES", Side::Buy, 1, 109.0)];
        let q = |v: &[Entry], how: &How| pairs(v, how).iter().map(|p| (p.long, p.p_in, p.p_out)).collect::<Vec<_>>();
        assert_eq!(q(&v, &how), vec![(false, 110.0, 109.0)]);
        assert_eq!(q(&v, &How { start: 3 * DAY, ..how }), vec![(false, 110.0, 109.0)]);
        let v = [fill(1, "ES", Side::Buy, 1, 100.0), Entry { what: "Replay Fill".into(), ..fill(2, "ES", Side::Sell, 1, 90.0) }, mark(2, "Replay Account flat"), fill(3, "ES", Side::Sell, 1, 110.0)];
        assert_eq!(q(&v, &how), vec![(true, 100.0, 110.0)]);
    }
    #[test]
    fn days_are_read_and_what_was_cleared_is_left_out() {
        let dir = std::env::temp_dir().join(format!("af-log-{}", std::process::id()));
        let e = |day: i64, id: &str| Entry { ts: day * DAY + 5 * SEC, what: "Fill".into(), id: id.into(), sym: "ES".into(), side: Side::Buy, qty: 1, kind: "Mkt".into(), info: String::new(), fill: None };
        for x in [e(100, "1"), e(101, "2"), e(103, "3")] { append(&dir, x.ts, &x.line()); }
        let ids = |a: i64, b: i64| read(&dir, a, b).0.into_iter().map(|e| e.id).collect::<Vec<_>>().join(" ");
        assert_eq!((ids(i64::MIN, i64::MAX).as_str(), ids(101 * DAY, 102 * DAY).as_str()), ("1 2 3", "2"));
        append(&dir, 104 * DAY, &format!("{} {CLEARED}", time(104 * DAY)));
        append(&dir, 105 * DAY, &e(105, "4").line());
        let r = read(&dir, 0, i64::MAX);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((r.0.len(), r.1), (1, 104 * DAY));
    }
}
