use crate::cover::Cover;
use crate::futures::Leg;
use crate::model::{Settings, STORE_SECS};
use crate::multi::{self, Multi};
use af_chart::bars::{Opts, Period, Series};
use af_chart::heatmap::tape::{Deal, Tape, GAP_NS};
use af_chart::heatmap::{walls::WallParams, HeatmapStore};
use af_core::aft::{AftReader, AftWriter};
use af_core::store::{self, TickFile, DAY};
use af_core::*;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

pub const MIN: Nanos = 60_000_000_000;
const HOUR: Nanos = 60 * MIN;

pub fn now() -> Nanos {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i64)
}


pub enum Job {
    Load { key: u32, gen: u64, sym: String, tick: f64, period: Period, opts: Opts, from: Nanos, to: Nanos, daily: bool, read: Reading, legs: Vec<Leg>, join: (bool, bool), ask: Option<(usize, Nanos)> },
    Curve { key: u32, gen: u64, sym: String, tick: f64, legs: Vec<Leg>, ask: Option<usize> },
    Curves { key: u32, id: u32, tick: f64, legs: Vec<Leg>, back: Vec<usize>, ask: Option<usize> },
    Append { sym: String, tick: f64, recs: Vec<Bar> },
    Merge { sym: String, tick: f64, kind: Hist, bars: Vec<Bar> },
    Depth { sym: String, tick: f64, evs: Vec<MdEvent> },
    Delete { sym: String, tick: f64, from: Nanos, to: Nanos, days: bool },
    Edit { sym: String, tick: f64, from: Nanos, to: Nanos, bars: Vec<Bar> },
    Day { sym: String, tick: f64, day: i64 },
    Unedit { sym: String, from: Nanos },
    Need { sym: String, tick: f64, svc: usize, from: Nanos },
    Cover { sym: String, kind: Hist, svc: usize, from: Nanos, to: Nanos },
    Import { sym: String, tick: f64, unit: f64, path: PathBuf, join: bool },
    Export { sym: String, tick: f64, unit: f64, path: PathBuf, open: Option<String> },
    Adjust { sym: String, tick: f64, from: Nanos, to: Nanos, mul: f64, add: f64, vol: f64, shift: Nanos, days: bool },
    Heat { sym: String, tick: f64, from: Nanos, walls: bool },
    FixSides { sym: String, tick: f64 },
    Gaps { sym: String, tick: f64, from: Nanos, svc: usize },
    Rows { sym: String, tick: f64, from: Nanos, max: usize },
    Dir(PathBuf),
    Flush(bool),
}
pub enum Done {
    Loaded { key: u32, gen: u64, series: Box<Series>, first: Option<Nanos>, last: Option<Nanos>, need: Vec<(String, Nanos, Nanos)> },
    Changed(String, String),
    Rows(String, Vec<Bar>),
    Gaps(String, Vec<(Nanos, Nanos)>),
    Short(String, Vec<(Nanos, Nanos)>),
    Day(String, (i64, Ticks, Ticks, Ticks, u64, u32)),
    Need(f64, Vec<(String, Nanos, Nanos)>),
    Heat(String, f64, Option<Box<HeatmapStore>>, Box<Tape>, Vec<i64>),
    Note(String),
    Curves(u32, u32, Vec<(String, Vec<Option<f64>>)>, Vec<(String, Nanos, Nanos)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub price: f64,
    pub volume: f64,
    pub skip: Vec<i64>,
    pub sundays: bool,
    pub weekend: bool,
    pub live: bool,
}
impl Default for Reading {
    fn default() -> Self {
        Reading { price: 1.0, volume: 1.0, skip: vec![], sundays: false, weekend: true, live: false }
    }
}
impl Reading {
    fn plain(&self) -> bool {
        self.price == 1.0 && self.volume == 1.0 && self.skip.is_empty()
    }
    pub fn take(&self, b: &Bar) -> Bar {
        let (p, v) = (|x: Ticks| if self.price == 1.0 { x } else { (x as f64 * self.price).round() as i64 }, |x: u64| if self.volume == 1.0 { x } else { (x as f64 * self.volume).round() as u64 });
        Bar { o: p(b.o), h: p(b.h), l: p(b.l), c: p(b.c), vol: v(b.vol), bid_vol: v(b.bid_vol), ask_vol: v(b.ask_vol), ..b.clone() }
    }
}

struct Worker {
    dir: PathBuf,
    files: HashMap<String, TickFile>,
    depth: HashMap<String, (i64, AftWriter)>,
    cov: HashMap<String, Cover>,
    saved: Nanos,
    tap: Option<Vec<Bar>>,
}
const ALL: &str = "#all ";
const PAUSE: [Nanos; 2] = [5 * DAY, 10 * DAY];

pub fn tape(dir: &str, c: &crate::chart::Chart) -> Vec<Bar> {
    let mut w = Worker { dir: dir.into(), files: HashMap::new(), depth: HashMap::new(), cov: HashMap::new(), saved: 0, tap: Some(vec![]) };
    let legs = if c.set.cont == 6 { vec![] } else { c.legs.clone() };
    let _ = w.run(Job::Load { key: 0, gen: 0, sym: crate::multi::home(&c.set.symbol), tick: c.set.tick, period: c.s.period, opts: c.s.opts, from: c.s.bars.first().map_or(0, |b| b.ts), to: i64::MAX, daily: false, read: c.reading(), legs, join: c.join(), ask: None }, &channel().0);
    w.tap.unwrap_or_default()
}

fn depth_file(dir: &Path, sym: &str, day: i64) -> Option<(AftReader, bool)> {
    let open = |dir: &Path| AftReader::open(&store::depth_path(dir, sym, day * DAY)).ok().filter(|r| r.raw_len() > 0);
    open(dir).map(|r| (r, false)).or_else(|| Some((open(&store::lent(dir))?, true)))
}
fn add_days(v: &mut Vec<Deal>, more: Vec<Deal>) -> Vec<i64> {
    let have: HashSet<i64> = v.iter().map(|d| d.ts.div_euclid(DAY)).collect();
    let more: Vec<Deal> = more.into_iter().filter(|d| !have.contains(&d.ts.div_euclid(DAY))).collect();
    let mut days: Vec<i64> = more.iter().map(|d| d.ts.div_euclid(DAY)).collect();
    days.dedup();
    if !more.is_empty() { v.extend(more); v.sort_by_key(|d| d.ts); }
    days
}

impl Worker {
    fn put(tap: &mut Option<Vec<Bar>>, s: &mut Series, b: &Bar) {
        if let Some(v) = tap.as_mut().filter(|v| v.len() < 4_000_000) { v.push(b.clone()); }
        s.push(b);
    }
    fn cover(&mut self, sym: &str) -> &mut Cover {
        if !self.cov.contains_key(sym) {
            let c = std::fs::read_to_string(store::cover_path(&self.dir, sym)).map(|t| Cover::parse(&t)).unwrap_or_default();
            self.cov.insert(sym.into(), c);
        }
        self.cov.get_mut(sym).unwrap()
    }
    fn missing(&mut self, sym: &str, daily: bool, svc: usize, from: Nanos, to: Nanos) -> Vec<(String, Nanos, Nanos)> {
        let (now, c) = (now(), self.cover(sym));
        let v = if daily {
            let mut v = c.missing(Hist::D1, svc, from, to.min(now - 2 * DAY), 30 * DAY, DAY);
            if to > now - 3 * DAY { match v.last_mut() { Some(l) if l.1 > now - 4 * DAY => l.1 = now, _ => v.push(((now - 4 * DAY).max(from), now)) } }
            v
        } else {
            let mut v = c.missing(Hist::M1, svc, from, to.min(now), 6 * HOUR, 2 * MIN);
            v.retain(|x| x.0 < now - 5 * MIN);
            v
        };
        v.into_iter().map(|(a, b)| (sym.to_string(), a, b)).collect()
    }
    fn file(&mut self, sym: &str, tick: f64) -> std::io::Result<&mut TickFile> {
        if !self.files.contains_key(sym) {
            let f = TickFile::open(&self.dir, sym, tick)?;
            self.files.insert(sym.into(), f);
        }
        let f = self.files.get_mut(sym).unwrap();
        f.fit(tick)?;
        Ok(f)
    }

    fn today(&mut self, s: &mut Series, sym: &str, tick: f64, to: Nanos, read: &Reading) -> std::io::Result<()> {
        let from = now().div_euclid(DAY) * DAY;
        if !read.live || to <= from || s.bars.is_empty() || !store::intraday_path(&self.dir, sym).exists() || read.skip.contains(&(from / DAY)) { return Ok(()); }
        if store::daily_load(&self.dir, sym, tick).last().is_some_and(|b| b.ts >= from) { return Ok(()); }
        self.file(sym, tick)?.read(from, to, &mut |r| { s.push(&read.take(r)); })
    }
    fn records(&mut self, days: &mut Option<HashMap<String, Vec<Bar>>>, sym: &str, tick: f64, from: Nanos, to: Nanos) -> Vec<Bar> {
        if let Some(d) = days { return d.entry(sym.into()).or_insert_with(|| store::daily_load(&self.dir, sym, tick)).iter().filter(|r| r.ts >= from && r.ts < to).cloned().collect(); }
        let mut v = vec![];
        if store::intraday_path(&self.dir, sym).exists() { if let Ok(f) = self.file(sym, tick) { let _ = f.read(from, to, &mut |r| v.push(r.clone())); } }
        v
    }
    fn run(&mut self, j: Job, tx: &Sender<Done>) -> std::io::Result<()> {
        match j {
            Job::Load { key, gen, sym, tick, period, opts, from, to, daily, read, ask, .. } if crate::calc::is(&sym) => {
                let c = crate::calc::of(&sym).unwrap();
                let today = now().div_euclid(DAY);
                let parts = c.contracts(today);
                let mut days: Option<HashMap<String, Vec<Bar>>> = daily.then(HashMap::new);
                let (mut need, mut recs, mut new) = (vec![], vec![], vec![]);
                for (p, t) in parts.iter().zip(c.ticks()) {
                    let front = crate::futures::front(p).filter(|f| ask.is_some_and(|a| a.0 == 1) || if daily { store::daily_path(&self.dir, f) } else { store::intraday_path(&self.dir, f) }.exists());
                    let cut = front.as_ref().and_then(|_| crate::futures::chain(p, 0, today, false).pop()).map_or(from, |l| l.from * DAY).max(from);
                    let mut v = front.as_ref().map_or(vec![], |f| self.records(&mut days, f, t, from, cut));
                    v.append(&mut self.records(&mut days, p, t, cut, to));
                    recs.push(v);
                    if let Some((svc, want)) = ask {
                        need.extend(self.missing(p, daily, svc, want.max(cut), to));
                        if let Some(f) = front.filter(|_| want < cut) { need.extend(self.missing(&f, daily, svc, want, cut.min(to))); }
                    }
                    if daily && read.live { new.push(self.records(&mut None, p, t, today * DAY, to)); }
                }
                let sess = opts.sess;
                let day = |t: Nanos| if daily { t.div_euclid(DAY) } else { sess.day(t.div_euclid(1_000_000_000) + af_chart::time::offset(sess.zone, t)) };
                let v: Vec<Bar> = c.bars(&recs, tick, if daily { DAY } else { MIN }).iter().filter(|b| read.skip.is_empty() || !read.skip.contains(&day(b.ts))).map(|b| read.take(b)).collect();
                let ends = (v.first().map(|b| b.ts), v.last().map(|b| b.ts));
                let mut s = if daily {
                    let mut s = Series::from_days(period, &v, read.sundays, read.weekend);
                    if ends.1.is_some_and(|t| t < today * DAY) && !read.skip.contains(&today) { for b in c.bars(&new, tick, MIN) { s.push(&read.take(&b)); } }
                    s
                } else {
                    let mut s = Series::new(period, opts);
                    for b in &v { Worker::put(&mut self.tap, &mut s, b); }
                    s
                };
                s.trim();
                let _ = tx.send(Done::Loaded { key, gen, series: Box::new(s), first: ends.0, last: ends.1, need });
            }
            Job::Load { key, gen, sym, tick, period, opts, from, to, daily, read, legs, join, ask } if !legs.is_empty() => {
                let (sess, zone) = (opts.sess, opts.sess.zone);
                let sec = 1_000_000_000;
                let open = |d: i64| if daily { d * DAY } else { let l = sess.day_open(d); (l - af_chart::time::offset(zone, l * sec)) * sec };
                let day = |t: Nanos| if daily { t.div_euclid(DAY) } else { sess.day(t.div_euclid(sec) + af_chart::time::offset(zone, t)) };
                let mut days: Option<HashMap<String, Vec<Bar>>> = daily.then(HashMap::new);
                let gone = crate::futures::ended(&sym, now().div_euclid(DAY)).map(|e| open(e.0));
                let old = gone.unwrap_or(open(legs[legs.len() - 1].from));
                let front = crate::futures::front(&sym).filter(|f| ask.is_some_and(|a| a.0 == 1) || if daily { store::daily_path(&self.dir, f) } else { store::intraday_path(&self.dir, f) }.exists());
                let mut need: Vec<(String, Nanos, Nanos)> = front.iter().zip(ask).flat_map(|(f, (svc, _))| self.missing(f, daily, svc, from.max(0).max(open(legs[0].from)), old)).collect();
                let wait = !need.is_empty();
                let since = front.as_ref().and_then(|f| if daily { self.records(&mut days, f, tick, 0, i64::MAX).first().map(|b| b.ts) } else { self.file(f, tick).ok()?.first() }).unwrap_or(i64::MAX);
                let parts = {
                    let mut look = |s: &str, a, b| self.records(&mut days, s, tick, a, b);
                    crate::join::parts(&legs, front.as_deref(), join.0, join.1, &open, &day, &mut look)
                };
                let mut v: Vec<Bar> = vec![];
                let mut s = Series::new(period, opts);
                let mut own = (None, None);
                let edge = if join.0 { 26 } else { 7 };
                for (n, (p, l)) in parts.iter().zip(&legs).enumerate() {
                    let mine = n + 1 == legs.len();
                    let (a, b) = (p.from.max(from), p.to.min(to));
                    let mut recs = self.records(&mut days, &p.sym, tick, a, b);
                    if let (Some(f), b, true) = (&front, if mine { gone.unwrap_or(0).min(b) } else { b }, !mine || gone.is_some_and(|g| g > since)) {
                        let b = b.max(a);
                        let have = recs.first().map_or(b, |r| r.ts.min(b));
                        if b > since && (recs.is_empty() || have > a + 5 * DAY) { let mut w = self.records(&mut days, f, tick, a, have); w.append(&mut recs); recs = w; }
                    }
                    let change = |b: &Bar| { let q = |x: Ticks| x + p.shift; read.take(&Bar { o: q(b.o), h: q(b.h), l: q(b.l), c: q(b.c), ..b.clone() }) };
                    let kept = recs.iter().filter(|b| read.skip.is_empty() || !read.skip.contains(&day(b.ts)));
                    if daily { v.extend(kept.map(change)); } else { for r in kept { Worker::put(&mut self.tap, &mut s, &change(r)); } }
                    let have = if let Some(d) = days.as_ref().map(|d| &d[&p.sym]) { (d.first().map(|b| b.ts), d.last().map(|b| b.ts)) } else if store::intraday_path(&self.dir, &p.sym).exists() { let f = self.file(&p.sym, tick)?; (f.first(), f.last()) } else { (None, None) };
                    if mine { own = have; }
                    if !mine && (wait || p.from >= since && !join.0 && !join.1) { continue; }
                    let (a, b) = if mine { (0, i64::MAX) } else { ((l.from - edge) * DAY, (l.to + if join.0 { 15 } else { 2 }) * DAY) };
                    if let Some((svc, want)) = ask { need.extend(self.missing(&p.sym, daily, svc, if mine { want } else { a }, b)); }
                }
                need.reverse();
                if daily { v.sort_by_key(|b| b.ts); v.dedup_by_key(|b| b.ts); s = Series::from_days(period, &v, read.sundays, read.weekend); self.today(&mut s, &sym, tick, to, &read)?; }
                s.trim();
                let _ = tx.send(Done::Loaded { key, gen, series: Box::new(s), first: own.0, last: own.1, need });
            }
            Job::Load { key, gen, sym, tick, period, opts, from, to, daily, read, ask, .. } => {
                let mut need = ask.map_or(vec![], |(svc, want)| self.missing(&sym, daily, svc, want, to));
                need.reverse();
                let (mut series, first, last) = if daily {
                    let v: Vec<Bar> = store::daily_load(&self.dir, &sym, tick).iter().filter(|b| b.ts >= from && b.ts < to && !read.skip.contains(&b.ts.div_euclid(DAY))).map(|b| read.take(b)).collect();
                    let (a, b) = (v.first().map(|b| b.ts), v.last().map(|b| b.ts));
                    let mut s = Series::from_days(period, &v, read.sundays, read.weekend);
                    self.today(&mut s, &sym, tick, to, &read)?;
                    (s, a, b)
                } else {
                    let mut tap = self.tap.take();
                    let f = self.file(&sym, tick)?;
                    let mut s = Series::new(period, opts);
                    let (plain, sess) = (read.plain(), opts.sess);
                    let mut clock = af_chart::time::Clock::new(sess.zone);
                    f.read(from, to, &mut |r| {
                        if plain { Worker::put(&mut tap, &mut s, r); return; }
                        if read.skip.is_empty() || !read.skip.contains(&sess.day(r.ts.div_euclid(1_000_000_000) + clock.off(r.ts))) { Worker::put(&mut tap, &mut s, &read.take(r)); }
                    })?;
                    let ends = (f.first(), f.last());
                    self.tap = tap;
                    (s, ends.0, ends.1)
                };
                series.trim();
                let _ = tx.send(Done::Loaded { key, gen, series: Box::new(series), first, last, need });
            }
            Job::Curve { key, gen, sym, tick, legs, ask } => {
                let (mut v, mut need) = (vec![], vec![]);
                for l in &legs {
                    if let Some(b) = store::daily_load(&self.dir, &l.sym, tick).last().filter(|b| b.ts > now() - 10 * DAY) { v.push(Bar { ts: l.from * DAY, ..b.clone() }); }
                    if let Some(svc) = ask { need.extend(self.missing(&l.sym, true, svc, now() - 5 * DAY, now())); }
                }
                let _ = (sym, tx.send(Done::Loaded { key, gen, series: Box::new(Series::from_daily(Period::Secs(86_400), &v)), first: None, last: None, need }));
            }
            Job::Curves { key, id, tick, legs, back, ask } => {
                let today = now().div_euclid(DAY);
                let far = back.iter().copied().max().unwrap_or(0) as i64;
                let (mut v, mut need) = (vec![], vec![]);
                for l in &legs {
                    let d = store::daily_load(&self.dir, &l.sym, tick);
                    let at = |n: usize| {
                        let (mut t, mut n) = (today, n);
                        while n > 0 { t -= 1; if !matches!((t + 4).rem_euclid(7), 0 | 6) { n -= 1; } }
                        let k = d.partition_point(|b| b.ts.div_euclid(DAY) <= t).checked_sub(1)?;
                        (t - d[k].ts.div_euclid(DAY) <= 4).then(|| d[k].c as f64 * tick)
                    };
                    v.push((crate::built::month(l.from), back.iter().map(|b| if *b == 0 { None } else { at(*b) }).collect()));
                    if let Some(svc) = ask { need.extend(self.missing(&l.sym, true, svc, now() - (far * 3 / 2 + 6) * DAY, now())); }
                }
                let _ = tx.send(Done::Curves(key, id, v, need));
            }
            Job::Append { sym, tick, recs } => {
                let f = self.file(&sym, tick)?;
                for r in recs { f.push(r)?; }
            }
            Job::Merge { sym, tick, kind: Hist::D1, bars } => {
                store::daily_merge(&self.dir, &sym, tick, &bars)?;
                self.cover(&sym).bars(Hist::D1, &bars, DAY, PAUSE[1], now());
                let _ = tx.send(Done::Changed(sym, String::new()));
            }
            Job::Merge { sym, tick, kind, mut bars } => {
                let c = self.cover(&sym);
                bars.retain(|b| !c.touches(Hist::Ticks, crate::cover::EDITED, b.ts, b.ts + if kind == Hist::M1 { MIN } else { 1 }));
                let (Some(a), Some(b)) = (bars.first().map(|b| b.ts), bars.last().map(|b| b.ts)) else { return Ok(()) };
                let f = self.file(&sym, tick)?;
                if kind == Hist::Ticks {
                    let from = a.div_euclid(MIN) * MIN;
                    let mut kept = vec![];
                    f.read(from, b + 1, &mut |r| kept.push(r.clone()))?;
                    let c = self.cover(&sym);
                    kept.retain(|r| c.touches(Hist::Ticks, crate::cover::EDITED, r.ts, r.ts + 1));
                    if !kept.is_empty() { bars.append(&mut kept); bars.sort_by_key(|r| r.ts); }
                    self.file(&sym, tick)?.replace(from, b + 1, &bars)?;
                } else {
                    let mut old: Vec<Bar> = vec![];
                    f.read(a, b + MIN, &mut |r| old.push(r.clone()))?;
                    let c = self.cover(&sym);
                    let live = |t: Nanos| c.missing(Hist::Ticks, 0, t, t + MIN, 0, 1).iter().map(|x| x.1 - x.0).sum::<Nanos>() < MIN;
                    let short = short_minutes(&old, &bars, now() - MIN, live);
                    if !short.is_empty() { let _ = tx.send(Done::Short(sym.clone(), short)); }
                    let new = merge_minutes(&old, &bars);
                    let same = new == old;
                    if !same { self.file(&sym, tick)?.replace(a, b + MIN, &new)?; }
                    if same { self.cover(&sym).bars(kind, &bars, MIN, PAUSE[0], now()); return Ok(()); }
                }
                let c = self.cover(&sym);
                c.bars(Hist::M1, &bars, if kind == Hist::M1 { MIN } else { 1 }, PAUSE[0], now());
                if kind == Hist::Ticks { c.bars(kind, &bars, 1, HOUR, now()); }
                let _ = tx.send(Done::Changed(sym, String::new()));
            }
            Job::Depth { sym, tick, evs } => {
                for e in evs {
                    let ts = match &e { MdEvent::Depth(d) => d.ts, MdEvent::Trade(t) => t.ts, MdEvent::Hidden(h) => h.ts, _ => continue };
                    let day = ts.div_euclid(DAY);
                    if self.depth.get(&sym).is_none_or(|w| w.0 != day) {
                        let p = store::depth_path(&self.dir, &sym, ts);
                        std::fs::create_dir_all(p.parent().unwrap())?;
                        self.depth.insert(sym.clone(), (day, AftWriter::open(&p, &sym, tick).map_err(std::io::Error::other)?));
                    }
                    self.depth.get_mut(&sym).unwrap().1.write(&e).map_err(std::io::Error::other)?;
                }
            }
            Job::Need { sym, tick, svc, from } => { let v = self.missing(&sym, false, svc, from, i64::MAX); let _ = tx.send(Done::Need(tick, v)); }
            Job::Delete { sym, tick, from, to, days: true } => {
                let v: Vec<Bar> = store::daily_load(&self.dir, &sym, tick).into_iter().filter(|b| b.ts < from || b.ts >= to).collect();
                store::daily_save(&self.dir, &sym, tick, &v)?;
                self.cover(&sym).forget(Hist::D1);
                let _ = tx.send(Done::Changed(sym, "Deleted daily data".into()));
            }
            Job::Delete { sym, tick, from, to, .. } => {
                self.file(&sym, tick)?.replace(from, to, &[])?;
                if from == i64::MIN { self.cover(&sym).clear(); }
                let _ = tx.send(Done::Changed(sym, "Deleted data".into()));
            }
            Job::Edit { sym, tick, from, to, mut bars } => {
                let f = self.file(&sym, tick)?;
                f.replace(from, to, &[])?;
                bars.sort_by_key(|b| b.ts);
                let ends = bars.first().zip(bars.last()).map(|(a, b)| (a.ts, b.ts + 1));
                if let Some((a, b)) = ends { f.read(a, b, &mut |r| bars.push(r.clone()))?; bars.sort_by_key(|r| r.ts); f.replace(a, b, &bars)?; }
                let (a, b) = ends.map_or((from, to), |e| (from.min(e.0), to.max(e.1)));
                self.cover(&sym).add(Hist::Ticks, crate::cover::EDITED, a, b);
                let _ = tx.send(Done::Changed(sym, String::new()));
            }
            Job::Day { sym, tick, day } => {
                let mut d: Option<(i64, Ticks, Ticks, Ticks, u64, u32)> = None;
                self.file(&sym, tick)?.read(crate::futures::session_start(&sym, day), crate::futures::session_start(&sym, day + 1), &mut |r| {
                    let x = d.get_or_insert((day, r.o, r.h, r.l, 0, 0));
                    (x.2, x.3, x.4, x.5) = (x.2.max(r.h), x.3.min(r.l), x.4 + r.vol, x.5 + r.trades);
                })?;
                if let Some(d) = d { let _ = tx.send(Done::Day(sym, d)); }
            }
            Job::Unedit { sym, from } => self.cover(&sym).unedit(from),
            Job::Cover { sym, kind, svc, from, to } => self.cover(&sym).add(kind, svc, from, to),
            Job::Import { sym, tick, unit, path, join } => {
                let mut v = vec![];
                let mut days = if path.extension().is_some_and(|e| ["dly", "afd", "txt", "csv"].iter().any(|x| e.eq_ignore_ascii_case(x))) { store::daily_parse(&std::fs::read_to_string(&path)?, tick) } else { vec![] };
                if !days.is_empty() {
                    if join { let have: HashSet<Nanos> = store::daily_load(&self.dir, &sym, tick).iter().map(|b| b.ts).collect(); days.retain(|b| !have.contains(&b.ts)); }
                    let n = days.len();
                    store::daily_merge(&self.dir, &sym, tick, &days)?;
                    self.cover(&sym).bars(Hist::D1, &days, DAY, PAUSE[1], now());
                    let _ = tx.send(Done::Changed(sym, format!("Imported {n} days from {}", path.display())));
                    return Ok(());
                }
                match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
                    "aft" => { let mut f = TickFile::open_path(&path)?; f.view(tick); f.read(i64::MIN, i64::MAX, &mut |r| v.push(r.clone()))? }
                    "scid" => af_dtc::scid::each(&path, tick, i64::MIN / 2, &mut |r| v.push(r))?,
                    _ => v = parse_text(&std::fs::read_to_string(&path)?, tick, unit),
                }
                v.sort_by_key(|b| b.ts);
                let f = self.file(&sym, tick)?;
                let parts = match (join, f.first(), f.last()) {
                    (true, Some(a), Some(b)) => vec![v[..v.partition_point(|r| r.ts < a)].to_vec(), v[v.partition_point(|r| r.ts <= b)..].to_vec()],
                    _ => vec![v],
                };
                for v in &parts { if let (Some(a), Some(b)) = (v.first().map(|b| b.ts), v.last().map(|b| b.ts)) { f.replace(a, b + 1, v)?; } }
                let n: usize = parts.iter().map(Vec::len).sum();
                for v in &parts { self.cover(&sym).bars(Hist::M1, v, 1, PAUSE[0], now()); }
                let _ = tx.send(Done::Changed(sym, format!("Imported {n} records from {}", path.display())));
            }
            Job::Export { sym, tick, unit, path, open } => {
                let f = self.file(&sym, tick)?;
                let mut o = std::io::BufWriter::new(std::fs::File::create(&path)?);
                use std::io::Write;
                writeln!(o, "Date, Time, Open, High, Low, Last, Volume, NumberOfTrades, BidVolume, AskVolume")?;
                let (mut n, mut err) = (0u64, None);
                f.read(i64::MIN, i64::MAX, &mut |r| {
                    n += 1;
                    if let Err(e) = writeln!(o, "{}", text_row(r, tick, unit)) { err = Some(e); }
                })?;
                o.flush()?;
                if let Some(e) = err { return Err(e); }
                if let Some(ed) = open { let _ = std::process::Command::new(ed).arg(&path).spawn(); }
                let _ = tx.send(Done::Note(format!("Exported {n} records of {sym} to {}", path.display())));
            }
            Job::Heat { sym, tick, from, walls } => {
                let flushed = self.depth.get_mut(&sym).map_or(Ok(()), |w| w.1.flush().map_err(std::io::Error::other));
                let (mut h, mut tape, hour) = (walls.then(|| Box::new(Hub::heat())), Tape::default(), now() - HOUR);
                let mut book: Option<HashMap<(bool, Ticks), DepthUpdate>> = Some(HashMap::new());
                let (mut one, mut last, mut deals, mut raw) = (vec![], from, vec![], af_core::Levels::default());
                let put = |one: &mut Vec<DepthUpdate>, last: &mut Nanos, tape: &mut Tape, h: &mut Option<Box<HeatmapStore>>| {
                    let Some(ts) = one.first().map(|d| d.ts) else { return };
                    if ts - *last > GAP_NS && one.len() >= 10 { tape.clear_book(*last); }
                    *last = ts;
                    for d in one.drain(..) { let e = MdEvent::Depth(d); tape.on_event(&e); if let Some(h) = h.as_mut().filter(|_| ts >= hour) { h.on_event(&e); } }
                };
                let mut lent = vec![];
                for day in from.div_euclid(DAY)..=now().div_euclid(DAY) {
                    let Some((r, other)) = depth_file(&self.dir, &sym, day) else { continue };
                    if other { lent.push(day); }
                    let by = r.tick_size / tick;
                    for mut e in r {
                        if (by - 1.0).abs() > 1e-6 { raw.fit(&mut e, by); }
                        match e {
                            MdEvent::Depth(d) if d.ts < from => if let Some(b) = &mut book { if d.qty == 0 { b.remove(&(d.side == Side::Buy, d.px)); } else { b.insert((d.side == Side::Buy, d.px), d); } },
                            MdEvent::Depth(d) => {
                                for (_, d) in book.take().into_iter().flatten() { tape.on_event(&MdEvent::Depth(DepthUpdate { ts: from, ..d })); }
                                if one.first().is_some_and(|o: &DepthUpdate| o.ts != d.ts) { put(&mut one, &mut last, &mut tape, &mut h); }
                                one.push(d);
                            }
                            MdEvent::Trade(t) if t.ts >= from => {
                                deals.push(Deal { ts: t.ts, px: t.px as i32, qty: t.qty, buy: t.aggressor == Side::Buy });
                                if let Some(h) = h.as_mut().filter(|_| t.ts >= hour) { h.on_event(&MdEvent::Trade(t)); }
                            }
                            MdEvent::Hidden(_) => tape.on_event(&e),
                            _ => {}
                        }
                    }
                }
                put(&mut one, &mut last, &mut tape, &mut h);
                let until = if multi::parts(&sym).is_some() { deals.first().map_or(i64::MAX, |d| d.ts) } else { i64::MAX };
                let mut all = vec![];
                let read = self.file(&multi::home(&sym), tick).and_then(|f| f.read(from, until, &mut |r| if r.trades <= 1 { all.push(Deal { ts: r.ts, px: r.c as i32, qty: r.vol as u32, buy: r.ask_vol > 0 }) }));
                if until < i64::MAX { all.append(&mut deals); }
                let (mut v, more) = if all.len() >= deals.len() { (all, deals) } else { (deals, all) };
                add_days(&mut v, more);
                let other = store::intraday_path(&store::lent(&self.dir), &multi::home(&sym));
                if let Some(mut f) = Some(other).filter(|p| p.exists()).and_then(|p| TickFile::open_path(&p).ok()) {
                    let mut more = vec![];
                    f.view(tick);
                    let _ = f.read(from, until, &mut |r| if r.trades <= 1 { more.push(Deal { ts: r.ts, px: r.c as i32, qty: r.vol as u32, buy: r.ask_vol > 0 }) });
                    lent.extend(add_days(&mut v, more));
                }
                for d in v { tape.deal(d); }
                let _ = tx.send(Done::Heat(sym, tick, h, Box::new(tape), lent));
                flushed?;
                read?;
            }
            Job::Adjust { sym, tick, from, to, mul, add, vol, shift, days } => {
                let mut v = vec![];
                let p = |x: i64| ((x as f64 * tick * mul + add) / tick).round() as i64;
                let q = |x: u64| (x as f64 * vol).round() as u64;
                let new = |r: &Bar| Bar { o: p(r.o), h: p(r.h), l: p(r.l), c: p(r.c), vol: q(r.vol), bid_vol: q(r.bid_vol), ask_vol: q(r.ask_vol), ts: r.ts + shift, ..r.clone() };
                if days {
                    let mut n = 0;
                    let mut v: Vec<Bar> = store::daily_load(&self.dir, &sym, tick).iter().map(|r| if r.ts >= from && r.ts < to { n += 1; new(r) } else { r.clone() }).collect();
                    v.sort_by_key(|r| r.ts);
                    store::daily_save(&self.dir, &sym, tick, &v)?;
                    let _ = tx.send(Done::Changed(sym, format!("Adjusted {n} days")));
                    return Ok(());
                }
                let f = self.file(&sym, tick)?;
                f.read(from, to, &mut |r| v.push(new(r)))?;
                f.replace(from, to, &[])?;
                if let (Some(a), Some(b)) = (v.first().map(|r| r.ts), v.last().map(|r| r.ts)) {
                    f.read(a, b + 1, &mut |r| v.push(r.clone()))?;
                    v.sort_by_key(|r| r.ts);
                    f.replace(a, b + 1, &v)?;
                }
                self.cover(&sym).add(Hist::Ticks, crate::cover::EDITED, from.min(from.saturating_add(shift)), to.max(to.saturating_add(shift)));
                let _ = tx.send(Done::Changed(sym, format!("Adjusted {} records", v.len())));
            }
            Job::FixSides { sym, tick } => {
                let f = self.file(&sym, tick)?;
                let (mut v, mut n, mut last, mut up) = (vec![], 0, None, true);
                f.read(i64::MIN, i64::MAX, &mut |r| {
                    let mut r = r.clone();
                    if let Some(l) = last { if r.c != l { up = r.c > l; } }
                    last = Some(r.c);
                    if r.bid_vol + r.ask_vol == 0 && r.vol > 0 {
                        if up { r.ask_vol = r.vol } else { r.bid_vol = r.vol }
                        n += 1;
                    }
                    v.push(r);
                })?;
                if n > 0 { f.replace(i64::MIN, i64::MAX, &v)?; }
                let _ = tx.send(Done::Changed(sym, format!("Corrected bid/ask volume of {n} records")));
            }
            Job::Gaps { sym, tick, from, svc } => {
                let mut v = vec![];
                self.file(&sym, tick)?.read(from.div_euclid(HOUR) * HOUR, now() - MIN, &mut |r| add_gap(&mut v, r))?;
                let c = self.cover(&sym);
                let mut v: Vec<_> = v.into_iter().flat_map(|(a, b)| c.missing(Hist::Ticks, svc, a, b.min(now()), HOUR, 3_000_000_000)).collect();
                v.extend(short_holes(c, svc, from, now() - 5 * MIN));
                if !v.is_empty() { let _ = tx.send(Done::Gaps(sym, v)); }
            }
            Job::Rows { sym, tick, from, max } => {
                let f = self.file(&sym, tick)?;
                let mut v = vec![];
                f.read(from, i64::MAX, &mut |r| if v.len() < max || v.last().is_some_and(|l: &Bar| l.ts == r.ts) { v.push(r.clone()) })?;
                let _ = tx.send(Done::Rows(sym, v));
            }
            Job::Dir(d) => {
                self.save_cover(true);
                self.files.clear();
                self.depth.clear();
                self.cov.clear();
                self.dir = d;
            }
            Job::Flush(all) => {
                for f in self.files.values_mut() { f.flush()?; }
                for w in self.depth.values_mut() { w.1.flush().map_err(std::io::Error::other)?; }
                self.save_cover(all);
            }
        }
        Ok(())
    }
    fn save_cover(&mut self, all: bool) {
        if !all && now() - self.saved < MIN { return; }
        self.saved = now();
        for (sym, c) in self.cov.iter_mut().filter(|c| c.1.changed) { if store::write_whole(&store::cover_path(&self.dir, sym), c.text().as_bytes()).is_ok() { c.changed = false; } }
    }
}

fn short_holes(c: &Cover, svc: usize, from: Nanos, to: Nanos) -> Vec<(Nanos, Nanos)> {
    let mut v = c.missing(Hist::Ticks, svc, from, to, 0, 3_000_000_000);
    v.retain(|x| x.1 - x.0 < 2 * MIN && x.0 > from && x.1 < to);
    v
}

fn add_gap(v: &mut Vec<(Nanos, Nanos)>, r: &Bar) {
    if r.trades < 2 || r.ts % MIN != 0 { return; }
    let h = r.ts.div_euclid(HOUR) * HOUR;
    match v.last_mut() {
        Some(l) if h < l.1 => {}
        Some(l) if h == l.1 => l.1 += HOUR,
        _ => v.push((h, h + HOUR)),
    }
}

fn short_minutes(old: &[Bar], bars: &[Bar], to: Nanos, live: impl Fn(Nanos) -> bool) -> Vec<(Nanos, Nanos)> {
    let mut have: HashMap<Nanos, (u64, bool)> = HashMap::new();
    for r in old { let e = have.entry(r.ts.div_euclid(MIN) * MIN).or_default(); e.0 += r.vol; e.1 |= r.trades > 1; }
    let mut v: Vec<(Nanos, Nanos)> = vec![];
    for b in bars.iter().filter(|b| b.ts + MIN <= to && have.get(&b.ts).is_some_and(|h| h.0 < b.vol && !h.1 || h.1 && live(b.ts))) {
        match v.last_mut() { Some(l) if l.1 == b.ts => l.1 += MIN, _ => v.push((b.ts, b.ts + MIN)) }
    }
    v
}

fn merge_minutes(old: &[Bar], bars: &[Bar]) -> Vec<Bar> {
    let mut have: BTreeMap<Nanos, (u64, usize, usize)> = BTreeMap::new();
    for (i, r) in old.iter().enumerate() {
        let e = have.entry(r.ts.div_euclid(MIN)).or_insert((0, i, i));
        e.0 += r.vol;
        e.2 = i + 1;
    }
    let mut out: BTreeMap<Nanos, Vec<Bar>> = have.iter().map(|(k, v)| (*k, old[v.1..v.2].to_vec())).collect();
    for b in bars {
        let k = b.ts.div_euclid(MIN);
        let keep = have.get(&k).is_some_and(|h| h.0 * 10 >= b.vol * 9);
        if !keep { out.insert(k, vec![b.clone()]); }
    }
    out.into_values().flatten().collect()
}

pub fn text_row(r: &Bar, tick: f64, unit: f64) -> String {
    let q = |v: u64| if unit == 1.0 { v.to_string() } else { af_ui::ui::num_text(v as f64 * unit) };
    let (y, m, d) = store::civil(r.ts.div_euclid(DAY));
    let s = r.ts.rem_euclid(DAY) / 1000;
    let p = |t: i64| af_ui::ui::num_text(t as f64 * tick);
    format!("{y}/{m}/{d}, {:02}:{:02}:{:02}.{:06}, {}, {}, {}, {}, {}, {}, {}, {}", s / 3_600_000_000, s / 60_000_000 % 60, s / 1_000_000 % 60, s % 1_000_000, p(r.o), p(r.h), p(r.l), p(r.c), q(r.vol), r.trades, q(r.bid_vol), q(r.ask_vol))
}
pub fn parse_text(t: &str, tick: f64, unit: f64) -> Vec<Bar> {
    t.lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split(if l.contains(';') { ';' } else { ',' }).map(str::trim).collect();
            let mut d = c.first()?.split(['/', '-']).map(|x| x.parse::<i64>().ok());
            let day = store::days_from_civil(d.next()??, d.next()?? as u32, d.next()?? as u32);
            let mut h = c.get(1)?.split(':');
            let (hh, mm, ss): (i64, i64, f64) = (h.next()?.parse().ok()?, h.next()?.parse().ok()?, h.next().map_or(Some(0.0), |s| s.parse().ok())?);
            let n = |i: usize| c.get(i).and_then(|x| x.parse::<f64>().ok());
            let p = |i: usize| n(i).map(|v| (v / tick).round() as i64);
            let q = |i: usize| (n(i).unwrap_or(0.0) / unit).round() as u64;
            let vol = q(6);
            Some(Bar { ts: day * DAY + (hh * 3600 + mm * 60) * 1_000_000_000 + (ss * 1e6).round() as i64 * 1000, o: p(2)?, h: p(3)?, l: p(4)?, c: p(5)?, vol, trades: n(7).unwrap_or(1.0) as u32, bid_vol: q(8), ask_vol: q(9), near: [0; 2] })
        })
        .collect()
}


#[derive(Clone, Debug)]
pub struct Tns {
    pub ts: Nanos,
    pub px: Ticks,
    pub qty: u32,
    pub sell: bool,
    pub bid: Ticks,
    pub ask: Ticks,
    pub size: (u32, u32),
    pub all: (u32, u32),
}

#[derive(Default)]
struct Pulls(BTreeMap<(bool, Ticks), (u32, bool)>);
impl Pulls {
    fn trade(&mut self, ask: bool, px: Ticks, qty: u32, size: u32) {
        let m = self.0.entry((ask, px)).or_default();
        *m = (if m.1 { m.0 } else { size }.saturating_sub(qty), true);
    }
    fn depth(&mut self, ask: bool, px: Ticks, qty: u32) {
        self.0.entry((ask, px)).or_insert((qty, false)).1 = false;
    }
    fn change(&self, ask: bool, px: Ticks, size: u32) -> i64 {
        self.0.get(&(ask, px)).map_or(0, |m| size as i64 - m.0 as i64)
    }
}

pub struct Hub {
    pub sym: String,
    pub tick: f64,
    pub own: f64,
    raw: af_core::Levels,
    pub unit: f64,
    pub point: f64,
    pub desc: String,
    pub bids: BTreeMap<Ticks, u32>,
    pub asks: BTreeMap<Ticks, u32>,
    pub singles: af_chart::heatmap::orders::Book,
    pub bm: Option<crate::bm::Log>,
    pub bm_want: std::cell::Cell<bool>,
    pub followed: bool,
    pub ordered: bool,
    pub bbo: Option<Bbo>,
    pub last: Option<Trade>,
    pub tns: VecDeque<Tns>,
    pub counted: Nanos,
    pub fresh: Nanos,
    pub heat: Option<HeatmapStore>,
    pub heat_want: std::cell::Cell<bool>,
    pub tape: Tape,
    base: Option<[BTreeMap<Ticks, u32>; 2]>,
    base_want: std::cell::Cell<bool>,
    pulls: Option<Pulls>,
    pulls_want: std::cell::Cell<bool>,
    skew: Option<Nanos>,
    pub day: (i64, Ticks, Ticks, Ticks, u64, u32),
    pub prev: Option<Ticks>,
    pub close: Option<Ticks>,
    pub live: bool,
    pub aside: bool,
    thin: bool,
    pub heated: f64,
    pub reading: bool,
    pub lent: Vec<i64>,
    pub cold: bool,
    pub spared: bool,
    pub answered: bool,
    pub denied: bool,
    new: Vec<Bar>,
    rec: Vec<MdEvent>,
    recording: bool,
    part: Option<Bar>,
    span: Option<(Nanos, Nanos)>,
    lost: Option<(Nanos, bool)>,
    compared: Nanos,
    whole: i64,
    pub seeded: bool,
    before: (u64, u32),
}
pub struct Past { dir: PathBuf, sym: String, tick: f64, day: i64, pub lent: Vec<i64>, r: Option<(std::iter::Peekable<AftReader>, f64, af_core::Levels)> }
impl Past {
    pub fn new(dir: &Path, sym: &str, tick: f64, from: Nanos, at: Nanos, hub: &mut Hub) -> Past {
        let mut p = Past { dir: dir.into(), sym: sym.into(), tick, day: from.div_euclid(DAY), lent: vec![], r: None };
        let mut book = HashMap::new();
        while let Some(e) = p.next(from) { if let MdEvent::Depth(d) = e { if d.qty == 0 { book.remove(&(d.side == Side::Buy, d.px)); } else { book.insert((d.side == Side::Buy, d.px), d); } } }
        for d in book.into_values() { hub.booked(&MdEvent::Depth(DepthUpdate { ts: from, ..d })); }
        while let Some(e) = p.next(at) { hub.booked(&e); }
        p
    }
    pub fn next(&mut self, to: Nanos) -> Option<MdEvent> {
        loop {
            if self.r.is_none() {
                if self.day > to.div_euclid(DAY) { return None; }
                match depth_file(&self.dir, &self.sym, self.day) {
                    Some((r, other)) => { if other { self.lent.push(self.day); } let by = r.tick_size / self.tick; self.r = Some((r.peekable(), by, Default::default())); }
                    None => { self.day += 1; continue; }
                }
            }
            let (r, by, raw) = self.r.as_mut()?;
            let ts = match r.peek() { None => { self.r = None; self.day += 1; continue; } Some(MdEvent::Depth(d)) => d.ts, Some(MdEvent::Hidden(h)) => h.ts, _ => { r.next(); continue; } };
            if ts > to { return None; }
            let mut e = r.next()?;
            if (*by - 1.0).abs() > 1e-6 { raw.fit(&mut e, *by); }
            return Some(e);
        }
    }
}
impl Hub {
    pub fn booked(&mut self, e: &MdEvent) {
        self.tape.on_event(e);
        let MdEvent::Depth(d) = e else { return };
        let m = if d.side == Side::Buy { &mut self.bids } else { &mut self.asks };
        if d.qty == 0 { m.remove(&d.px); } else { m.insert(d.px, d.qty); }
        if let (Some((b, n)), Some((a, k))) = (self.bids.last_key_value(), self.asks.first_key_value()) { if b < a { self.bbo = Some(Bbo { sym: self.sym.clone(), ts: d.ts, bid: *b, bid_qty: *n, ask: *a, ask_qty: *k }); } }
    }
    pub fn replayed(&mut self, r: &Bar) {
        let d = crate::futures::session(&self.sym, r.ts);
        if d != self.day.0 { self.day = (d, r.o, r.h, r.l, 0, 0); }
        (self.day.2, self.day.3) = (self.day.2.max(r.h), self.day.3.min(r.l));
        self.day.4 += r.vol;
        self.day.5 += r.trades;
        let sell = r.bid_vol > 0;
        if self.bids.is_empty() { self.bbo = Some(Bbo { sym: self.sym.clone(), ts: r.ts, bid: r.c, bid_qty: 0, ask: r.c + 1, ask_qty: 0 }); }
        self.last = Some(Trade { sym: self.sym.clone(), ts: r.ts, px: r.c, qty: r.vol as u32, aggressor: if sell { Side::Sell } else { Side::Buy } });
        if r.trades > 1 { return; }
        self.tape.deal(Deal { ts: r.ts, px: r.c as i32, qty: r.vol as u32, buy: !sell });
        self.tns.push_back(Tns { ts: r.ts, px: r.c, qty: r.vol as u32, sell, bid: r.c, ask: r.c + 1, size: (0, 0), all: (0, 0) });
        if self.tns.len() > 100_000 { self.tns.pop_front(); }
    }
    pub fn new(sym: &str, tick: f64, desc: &str) -> Hub {
        Hub {
            sym: sym.into(), tick, own: tick, raw: Default::default(), unit: 1.0, point: 1.0, desc: desc.into(), bids: BTreeMap::new(), asks: BTreeMap::new(), singles: Default::default(), bm: None, bm_want: Default::default(), followed: false, ordered: false, bbo: None, last: None, tns: VecDeque::new(), counted: 0, fresh: 0,
            heat: None, heat_want: Default::default(), tape: Tape::default(), base: None, base_want: Default::default(), pulls: None, pulls_want: Default::default(), seeded: false, before: (0, 0), skew: None, day: (0, 0, 0, 0, 0, 0), prev: None, close: None, live: false, aside: false, thin: false, heated: 0.0, reading: false, lent: vec![], spared: false, cold: false, answered: false, denied: false, new: vec![], rec: vec![], recording: false, part: None, span: None, lost: None, compared: 0, whole: 0,
        }
    }
    fn heat() -> HeatmapStore {
        let mut h = HeatmapStore::new(250, 14_400, WallParams::default());
        h.max_levels = 40;
        h
    }
    fn end_recording(&mut self) {
        if !std::mem::take(&mut self.recording) { return self.rec.clear(); }
        let [bids, asks] = self.book();
        let gone: Vec<(Side, Ticks)> = bids.keys().map(|p| (Side::Buy, *p)).chain(asks.keys().map(|p| (Side::Sell, *p))).collect();
        let ts = self.clock();
        for (side, px) in gone { self.rec.push(MdEvent::Depth(DepthUpdate { sym: self.sym.clone(), ts, side, px, qty: 0 })); }
    }
    fn book(&self) -> [&BTreeMap<Ticks, u32>; 2] {
        if self.own == self.tick { [&self.bids, &self.asks] } else { [&self.raw.0[0], &self.raw.0[1]] }
    }
    pub fn change(&self, asks: bool, px: Ticks) -> i64 {
        self.base_want.set(true);
        let size = |m: &BTreeMap<Ticks, u32>| m.get(&px).copied().unwrap_or(0) as i64;
        self.base.as_ref().map_or(0, |b| size(if asks { &self.asks } else { &self.bids }) - size(&b[asks as usize]))
    }
    pub fn pulled(&self, ask: bool, px: Ticks, size: u32) -> i64 {
        self.pulls_want.set(true);
        self.pulls.as_ref().map_or(0, |p| p.change(ask, px, size))
    }
    pub fn clock(&self) -> Nanos {
        if self.live { now() + self.skew.unwrap_or(0) } else { self.tape.end().max(self.last.as_ref().map_or(0, |l| l.ts)) }
    }
    pub fn px(&self, t: Ticks) -> f64 {
        t as f64 * self.tick
    }
    pub fn step(&self) -> i32 {
        let gcd = |mut a: i64, mut b: i64| { while b != 0 { (a, b) = (b, a % b); } a };
        self.bids.keys().rev().take(30).chain(self.asks.keys().take(30)).fold(0, |g, p| gcd(g, p.abs())).clamp(1, 1_000_000) as i32
    }
    pub fn bid(&self) -> Option<(Ticks, u32)> {
        self.bbo.as_ref().map(|b| (b.bid, b.bid_qty))
    }
    pub fn ask(&self) -> Option<(Ticks, u32)> {
        self.bbo.as_ref().map(|b| (b.ask, b.ask_qty))
    }
}

pub enum Conn {
    Rithmic(af_rithmic::RithmicClient),
    Dtc(af_dtc::DtcClient),
    Sim,
    Free,
}

pub struct Data {
    pub conn: Option<Conn>,
    pub conn_name: String,
    feed: Option<Box<dyn MarketDataFeed>>,
    rx: Option<UnboundedReceiver<MdEvent>>,
    login: Option<Receiver<Result<Conn, String>>>,
    free: Option<(af_free::Free, UnboundedReceiver<MdEvent>)>,
    pub hubs: HashMap<String, Hub>,
    multis: Vec<Multi>,
    sent: HashMap<String, f64>,
    mixed: VecDeque<MdEvent>,
    jobs: Sender<Job>,
    worker: Option<std::thread::JoinHandle<()>>,
    done: Receiver<Done>,
    pub msgs: u64,
    behind: u32,
    pub loading: Vec<(String, Hist)>,
    queue: VecDeque<Ask>,
    runs: Vec<Ask>,
    guests: HashSet<String>,
    asked: HashSet<String>,
    follows: std::collections::BTreeSet<String>,
    fresh: HashMap<String, (i64, Nanos)>,
    pub credit: HashMap<String, bool>,
    gapped: HashSet<String>,
    beat: (Nanos, i64, Nanos, u32, f64),
    flush: Nanos,
    told: usize,
    listing: bool,
    whole: i64,
    tried: bool,
    list: PathBuf,
    known: Vec<(String, String)>,
    got: HashMap<(String, Hist), (usize, Nanos, Nanos)>,
}

#[derive(Clone)]
struct Ask {
    sym: String,
    tick: f64,
    kind: Hist,
    from: Nanos,
    to: Nanos,
    at: Nanos,
    tries: i64,
}

fn running(sym: &str, tick: f64, kind: Hist, to: Nanos, now: Nanos) -> Option<Ask> {
    let from = to.div_euclid(MIN) * MIN;
    (kind == Hist::M1 && af_free::is_free(sym) && to != from && now - to < 10 * MIN).then(|| Ask { sym: sym.into(), tick, kind, from, to: from + MIN, at: from + MIN + 10_000_000_000, tries: 0 })
}

#[derive(Default)]
pub struct News {
    pub trades: Vec<(String, Vec<Bar>)>,
    pub touched: std::collections::HashSet<String>,
    pub events: Vec<MdEvent>,
    pub done: Vec<Done>,
    pub notes: Vec<String>,
    pub heat: Vec<String>,
    pub connected: bool,
    pub lost: bool,
    pub forced: bool,
    pub denied: bool,
}

impl Data {
    pub fn new(dir: &Path) -> Data {
        let (jobs, jr) = channel::<Job>();
        let (dt, done) = channel();
        let (dir, list) = (dir.to_path_buf(), dir.join("rithmic-symbols.txt"));
        let worker = std::thread::Builder::new()
            .name("data".into())
            .spawn(move || {
                let mut w = Worker { dir, files: HashMap::new(), depth: HashMap::new(), cov: HashMap::new(), saved: 0, tap: None };
                while let Ok(j) = jr.recv() {
                    if let Err(e) = w.run(j, &dt) { let _ = dt.send(Done::Note(format!("Data file error: {e}"))); }
                }
                let _ = w.run(Job::Flush(true), &dt);
            })
            .expect("start the data thread");
        Data { conn: None, conn_name: String::new(), feed: None, rx: None, login: None, free: None, hubs: HashMap::new(), multis: vec![], sent: HashMap::new(), mixed: VecDeque::new(), jobs, worker: Some(worker), done, msgs: 0, behind: 0, loading: vec![], queue: VecDeque::new(), runs: vec![], guests: HashSet::new(), asked: HashSet::new(), follows: Default::default(), fresh: HashMap::new(), credit: HashMap::new(), gapped: HashSet::new(), beat: Default::default(), flush: 0, told: 0, listing: false, whole: 0, tried: false, list, known: vec![], got: HashMap::new() }
    }
    pub fn wait(&mut self) {
        self.jobs = channel().0;
        if let Some(w) = self.worker.take() { let _ = w.join(); }
    }
    pub fn job(&self, j: Job) {
        let _ = self.jobs.send(j);
    }
    pub fn fresh(&self) -> (Option<i64>, f64) {
        let quiet = (now() - self.beat.0) / 1_000_000;
        if self.beat.0 == 0 { (None, 0.0) } else if quiet > 5_000 { (Some(quiet), 0.0) } else { (Some(self.beat.1), self.beat.4) }
    }
    pub fn busy(&self) -> bool {
        self.login.is_some()
    }

    pub fn connect(&mut self, s: &Settings, pass: String) -> Result<(), String> {
        if self.conn.is_some() || self.login.is_some() { return Ok(()); }
        let (tx, rx) = channel();
        let v = s.svc.clone();
        match v.service {
            1 => {
                if v.rithmic_user.trim().is_empty() || pass.is_empty() {
                    return Err("Enter the Rithmic username and password in Global Settings > Data/Trade Service Settings.".into());
                }
                let login = config::Rithmic { user: v.rithmic_user.trim().into(), password: pass.into(), system: v.rithmic_system.clone(), uri: String::new(), app_name: "Arcticfox".into(), app_version: env!("CARGO_PKG_VERSION").into() };
                self.conn_name = format!("Rithmic Trading ({}, {})", v.rithmic_system, v.rithmic_gateway);
                std::thread::spawn(move || {
                    let _ = tx.send(af_rithmic::RithmicClient::connect_server(&login, &v.rithmic_gateway, Duration::from_secs(45)).map(Conn::Rithmic));
                });
            }
            2 => {
                let addr = format!("{}:{}", v.dtc_host.trim(), v.dtc_port as u16);
                self.conn_name = format!("DTC Service ({addr})");
                std::thread::spawn(move || {
                    let _ = tx.send(af_dtc::DtcClient::connect(&addr, &v.dtc_user, &pass, Duration::from_secs(8)).map(Conn::Dtc));
                });
            }
            3 => {
                self.conn_name = "Simulated Data".into();
                let _ = tx.send(Ok(Conn::Sim));
            }
            4 => {
                self.conn_name = "Free Exchanges".into();
                let _ = tx.send(Ok(Conn::Free));
            }
            _ => return Err("No data service is selected. Choose one in Global Settings > Data/Trade Service Settings.".into()),
        }
        self.login = Some(rx);
        Ok(())
    }

    pub fn queued(&self, daily: Option<bool>) -> usize {
        self.queue.iter().filter(|a| daily.is_none_or(|d| d == (a.kind == Hist::D1))).count()
    }
    pub fn cancel(&mut self, daily: Option<bool>) -> usize {
        let n = self.queued(daily);
        self.queue.retain(|a| daily.is_some_and(|d| d != (a.kind == Hist::D1)));
        n
    }
    pub fn disconnect(&mut self) {
        self.free = None;
        self.end();
    }
    fn end(&mut self) {
        let free = self.free.is_some();
        let stays = |s: &str| free && multi::parts(s).unwrap_or_else(|| vec![s.to_string()]).iter().all(|p| af_free::is_free(p));
        match self.conn.take() {
            Some(Conn::Rithmic(c)) => c.close(),
            Some(Conn::Dtc(c)) => c.close(),
            _ => {}
        }
        self.login = None;
        self.feed = None;
        self.rx = None;
        self.loading.retain(|l| stays(&l.0));
        self.queue.retain(|a| stays(&a.sym));
        self.runs.retain(|a| stays(&a.sym));
        for m in self.multis.iter_mut().filter(|m| !stays(&m.sym)) { m.clear(); }
        self.mixed.clear();
        self.guests.retain(|s| stays(s));
        self.asked.retain(|s| stays(s));
        self.follows.clear();
        self.sent.retain(|s, _| stays(s));
        self.fresh.retain(|s, _| stays(s));
        self.gapped.retain(|s| stays(s));
        self.got.retain(|k, _| stays(&k.0));
        self.covered();
        for h in self.hubs.values_mut().filter(|h| !stays(&h.sym)) {
            h.end_recording();
            h.live = false;
            h.bbo = None;
            h.bids.clear();
            h.asks.clear();
            h.raw = Default::default();
            h.pulls = None;
            h.tape.clear_book(now() + h.skew.take().unwrap_or(0));
            h.bm = None;
            if let Some(s) = h.span.take() { h.lost.get_or_insert((s.1, false)); }
        }
        for s in self.hubs.keys().cloned().collect::<Vec<_>>() { self.store(&s, true); }
        self.job(Job::Flush(true));
    }
    pub fn adopt(&mut self, sym: &str, tick: f64, s: Option<Box<HeatmapStore>>, old: Tape, lent: Vec<i64>) {
        let Some(h) = self.hubs.get_mut(sym) else { return };
        h.reading = false;
        if h.tick != tick { return; }
        h.lent = lent;
        h.tape.prepend(old);
        let Some(mut s) = s.filter(|s| h.heat.as_ref().is_none_or(|o| s.cols.len() > o.cols.len())) else { return };
        let t = now();
        for (side, old, new) in [(Side::Buy, s.bids().clone(), &h.bids), (Side::Sell, s.asks().clone(), &h.asks)] {
            for (px, qty) in new.iter().map(|x| (*x.0, *x.1)).chain(old.keys().filter(|p| !new.contains_key(p)).map(|p| (*p, 0))) { s.on_event(&MdEvent::Depth(DepthUpdate { sym: sym.into(), ts: t, side, px, qty })); }
        }
        h.heat = Some(*s);
    }

    fn feed(&mut self, sym: &str) -> Option<&mut dyn MarketDataFeed> {
        if multi::parts(sym).is_some() { return None; }
        if af_free::is_free(sym) { return self.free.as_mut().map(|f| &mut f.0 as &mut dyn MarketDataFeed); }
        match &mut self.feed { Some(f) => Some(f.as_mut()), None => None }
    }
    pub fn info(&self, sym: &str) -> Option<Found> {
        self.free.as_ref()?.0.info(&multi::home(sym))
    }
    pub fn products(&self) -> (Vec<String>, std::sync::Arc<Vec<af_rithmic::Product>>) {
        match &self.conn { Some(Conn::Rithmic(c)) => c.products(), _ => Default::default() }
    }
    pub fn resolve(&self, sym: &str) -> Option<String> {
        if crate::calc::is(sym) { return Some(sym.into()); }
        let made = format!("{sym}-{}", crate::calc::EX);
        if crate::calc::is(&made) && !matches!(self.conn, Some(Conn::Dtc(_))) { return Some(made); }
        if let Some(v) = multi::parts(sym) { return (!sym.ends_with("-MULTI")).then(|| v.into_iter().map(|p| self.resolve(&p).unwrap_or(p)).collect::<Vec<_>>().join("+")); }
        match &self.conn { Some(Conn::Rithmic(c)) if !af_free::is_free(sym) => c.resolve(sym, &self.known), _ => None }
    }
    pub fn listed(&self) -> bool {
        matches!(&self.conn, Some(Conn::Rithmic(c)) if c.listed())
    }
    pub fn ask_products(&mut self, one: Option<(&str, &str)>) {
        if let Some(Conn::Rithmic(c)) = &self.conn { match one { Some((code, ex)) => c.ask_product(code, ex), None => { c.list_all(); (self.listing, self.told) = (true, 0); } } }
    }
    pub fn tick_of(&self, sym: &str) -> Option<f64> {
        let Some(Conn::Rithmic(c)) = &self.conn else { return None };
        let t = c.tick(sym);
        if t.is_none() { c.ask_tick(sym); }
        t
    }
    pub fn own_tick(&self, sym: &str, s: &Settings) -> Option<f64> {
        if af_free::is_free(sym) { return self.free.as_ref()?.0.tick(sym); }
        s.symbol(sym).map(|x| x.tick).or_else(|| self.tick_of(sym))
    }
    pub fn has_free(&self) -> bool {
        self.free.is_some()
    }
    fn hint(&self, sym: &str, tick: f64) {
        if af_free::is_free(sym) { if let Some(f) = &self.free { f.0.hint(sym, tick); } } else if let Some(Conn::Rithmic(c)) = &self.conn { c.hint(sym, tick); }
    }
    pub fn retick(&mut self, sym: &str, tick: f64) {
        let Some(was) = self.hubs.get(sym).map(|h| h.tick).filter(|t| tick > 0.0 && (t / tick - 1.0).abs() > 1e-9) else { return };
        self.multis.retain(|m| m.sym != sym && !multi::parts(&m.sym).is_some_and(|p| p.iter().any(|p| p == sym)));
        if let Some(h) = self.hubs.get_mut(sym).filter(|h| multi::parts(sym).is_none() && tick >= h.own * (1.0 - 1e-9)) {
            let p = |x: &mut Ticks| *x = (*x as f64 * was / tick).round() as Ticks;
            let book = h.book().map(Clone::clone);
            (h.tick, h.raw, h.bids, h.asks) = (tick, Default::default(), Default::default(), Default::default());
            let made = h.tape.made + 1;
            (h.heat, h.tape, h.base, h.pulls, h.heated) = (None, Tape::default(), None, None, 0.0);
            h.tape.made = made;
            let ts = h.clock();
            for (side, m) in [Side::Buy, Side::Sell].into_iter().zip(book) { for (px, qty) in m {
                let mut e = MdEvent::Depth(DepthUpdate { sym: sym.into(), ts, side, px, qty });
                if h.own != h.tick { h.raw.fit(&mut e, h.own / h.tick); }
                h.tape.on_event(&e);
                if let MdEvent::Depth(d) = e { if side == Side::Buy { &mut h.bids } else { &mut h.asks }.insert(d.px, d.qty); }
            } }
            if let Some(b) = &mut h.bbo { let mut e = MdEvent::Bbo(b.clone()); e.scale(was / tick); if let MdEvent::Bbo(n) = e { *b = n; } }
            if let Some(l) = &mut h.last { p(&mut l.px); }
            for t in &mut h.tns { for x in [&mut t.px, &mut t.bid, &mut t.ask] { p(x); } }
            for x in [&mut h.day.1, &mut h.day.2, &mut h.day.3].into_iter().chain(&mut h.prev).chain(&mut h.close) { p(x); }
            for a in self.queue.iter_mut().filter(|a| a.sym == sym) { a.tick = tick; }
            return self.hint(sym, tick);
        }
        self.hubs.get_mut(sym).unwrap().end_recording();
        self.store(sym, true);
        let old = self.hubs.remove(sym).unwrap();
        self.follows.remove(sym);
        if old.live { if let Some(f) = self.feed(sym) { let _ = f.unsubscribe(&sym.to_string()); } }
        for a in self.queue.iter_mut().filter(|a| a.sym == sym) { a.tick = tick; }
        let h = self.open(sym, tick, &old.desc);
        let p = |x: Option<Ticks>| x.map(|x| (x as f64 * was / tick).round() as Ticks);
        (h.unit, h.prev, h.close) = (old.unit, p(old.prev), p(old.close));
    }
    pub fn open(&mut self, sym: &str, tick: f64, desc: &str) -> &mut Hub {
        self.hint(sym, tick);
        let point = self.info(sym).map_or(1.0, |i| i.point_value);
        if self.hubs.get(sym).is_some_and(|h| h.thin) {
            let h = self.hubs.get_mut(sym).unwrap();
            h.thin = false;
            if std::mem::take(&mut h.live) { if let Some(f) = self.feed(sym) { let _ = f.unsubscribe(&sym.to_string()); } }
        }
        let live = multi::parts(sym).is_some() && (self.conn.is_some() || self.free.is_some()) || self.hubs.get(sym).is_some_and(|h| h.live) || self.feed(sym).is_some_and(|f| f.subscribe(&sym.to_string(), true).is_ok());
        let own = self.sent.get(sym).copied();
        let h = self.hubs.entry(sym.into()).or_insert_with(|| Hub::new(sym, tick, desc));
        (h.live, h.point) = (live, point);
        if let Some(t) = own { h.own = t; }
        h
    }
    pub fn join(&mut self, sym: &str, s: &Settings) -> bool {
        if self.hubs.contains_key(sym) || self.svc(sym).is_none() { return false; }
        let known = if af_free::is_free(sym) { self.info(sym).map(|i| (i.tick_size, i.unit, i.point_value)) } else { s.symbol(sym).map(|x| x.tick).or_else(|| self.tick_of(sym)).map(|t| (t, 1.0, 1.0)) };
        let Some((tick, unit, point)) = known else {
            if self.asked.insert(sym.into()) { if let Some(f) = &self.free { f.0.learn(sym); } }
            return false;
        };
        let h = self.open(sym, tick, "");
        (h.unit, h.point, h.aside) = (unit, point, true);

        true
    }
    pub fn follow(&mut self, want: std::collections::BTreeSet<String>) {
        let Some(Conn::Rithmic(c)) = &self.conn else { return };
        for (s, h) in &mut self.hubs {
            h.followed = want.contains(s);
            h.ordered &= h.followed;
        }
        if want == self.follows { return; }
        for s in self.follows.difference(&want) { c.watch_orders(s, false); if let Some(h) = self.hubs.get_mut(s) { h.singles.clear(); h.bm = None; } }
        for s in want.difference(&self.follows) { c.watch_orders(s, true); }
        self.follows = want;
    }
    pub fn quote(&mut self, sym: &str, tick: f64) {
        if self.hubs.contains_key(sym) || multi::parts(sym).is_some() { self.open(sym, tick, ""); return; }
        self.hint(sym, tick);
        let mut h = Hub::new(sym, tick, "");
        (h.thin, h.aside, h.point) = (true, true, self.info(sym).map_or(1.0, |i| i.point_value));
        h.live = self.feed(sym).is_some_and(|f| f.subscribe(&sym.to_string(), false).is_ok());
        self.hubs.insert(sym.into(), h);
    }
    pub fn keep(&mut self, used: &dyn Fn(&str) -> bool) {
        let gone: Vec<String> = self.hubs.keys().filter(|k| !used(k)).cloned().collect();
        self.multis.retain(|m| used(&m.sym));
        for k in gone {
            self.hubs.get_mut(&k).unwrap().end_recording();
            self.store(&k, true);
            self.follows.remove(&k);
            self.hint(&k, 0.0);
            if self.busy_with(&k) { self.guests.insert(k.clone()); } else if let Some(f) = self.feed(&k) { let _ = f.unsubscribe(&k); }
            self.hubs.remove(&k);
        }
    }

    pub fn svc(&self, sym: &str) -> Option<usize> {
        if af_free::is_free(&multi::home(sym)) { return self.free.as_ref().map(|_| 4); }
        if crate::calc::is(sym) { return None; }
        self.conn.as_ref().and_then(|c| match c { Conn::Rithmic(_) => Some(1), Conn::Dtc(_) => Some(2), Conn::Sim => Some(3), Conn::Free => None })
    }
    pub fn ask(&mut self, sym: &str, tick: f64, kind: Hist, from: Nanos, to: Nanos, first: bool) {
        let from = if kind == Hist::D1 { from } else { from.div_euclid(MIN) * MIN };
        let to = to.min(now());
        if self.svc(sym).is_none() || from >= to || self.runs.iter().chain(&self.queue).any(|a| a.sym == sym && a.kind == kind && a.from <= from && a.to + 10 * MIN >= to) { return; }
        if kind == Hist::D1 && to > now() - DAY && !first && self.fresh.get(sym).is_some_and(|f| f.0 == now().div_euclid(DAY) && f.1 <= from) { return; }
        let a = Ask { sym: sym.into(), tick, kind, from, to, at: 0, tries: 0 };
        if first { self.queue.push_front(a) } else { self.queue.push_back(a) }
    }
    pub fn forget(&mut self, sym: &str) {
        self.store(sym, true);
        if let Some(h) = self.hubs.get_mut(sym) { (h.span, h.lost) = (None, None); }
        for r in self.runs.iter_mut().filter(|r| r.sym == sym) { r.to = r.from; }
        self.gapped.remove(sym);
        self.fresh.remove(sym);
    }
    pub fn rithmic(&mut self, dir: &Path, sym: &str) -> bool {
        if let Some(x) = self.credit.get(sym) { return *x; }
        let x = std::fs::read_to_string(store::cover_path(dir, sym)).is_ok_and(|t| Cover::parse(&t).asked(1));
        self.credit.insert(sym.into(), x);
        x
    }
    pub fn trades(&mut self, sym: &str, tick: f64, s: &Settings) {
        let Some(svc) = self.svc(sym).filter(|_| s.store_unit == 0 && s.days_ticks > 0.0) else { return };
        if self.gapped.insert(sym.into()) { self.job(Job::Gaps { sym: sym.into(), tick, from: now() - (s.days_ticks * 24.0) as i64 * HOUR, svc }); }
    }
    pub fn today(&mut self, sym: &str, tick: f64) {
        if let Some(svc) = self.svc(sym) { self.job(Job::Need { sym: sym.into(), tick, svc, from: now().div_euclid(DAY) * DAY }); }
    }
    pub fn waiting(&self) -> usize {
        self.queue.iter().filter(|a| a.at <= now()).count() + self.runs.len()
    }
    pub fn fetches(&self, of: impl Fn(&str) -> bool) -> bool {
        self.runs.iter().chain(&self.queue).any(|a| of(&a.sym))
    }
    fn busy_with(&self, sym: &str) -> bool {
        self.fetches(|s| s == sym)
    }
    fn next_asks(&mut self) {
        let mut k = 0;
        while self.runs.len() < 4 && k < self.queue.len() {
            if self.queue[k].at > now() || self.runs.iter().any(|r| r.sym == self.queue[k].sym && r.kind == self.queue[k].kind) { k += 1; continue; }
            let Some(mut a) = self.queue.remove(k) else { return };
            self.hint(&a.sym, a.tick);
            let known = self.hubs.contains_key(&a.sym) || self.guests.contains(&a.sym);
            if !self.feed(&a.sym).is_some_and(|f| (known || f.subscribe(&a.sym, false).is_ok()) && f.request_history(&a.sym, a.kind, a.from, a.to).is_ok()) { continue; }
            if !known { self.guests.insert(a.sym.clone()); }
            a.at = now();
            self.loading.push((a.sym.clone(), a.kind));
            self.runs.push(a);
        }
    }
    fn end_ask(&mut self, k: usize, left: Option<(Nanos, Nanos)>) {
        let a = self.runs.remove(k);
        if let Some(i) = self.loading.iter().position(|l| l.0 == a.sym && l.1 == a.kind) { self.loading.remove(i); }
        if let Some(svc) = self.svc(&a.sym) {
            let end = a.to.min(if a.kind == Hist::D1 { now() - 2 * DAY } else { now() - MIN });
            let (x, y) = left.map_or((end, end), |l| (l.0.clamp(a.from, a.to), l.1.clamp(a.from, a.to)));
            for (from, to) in [(a.from, x.min(end)), (y, end)] { if from < to { self.job(Job::Cover { sym: a.sym.clone(), kind: a.kind, svc, from, to }); } }
            if svc == 4 && x < y {
                let tries = if (x, y) == (a.from, a.to) { a.tries + 1 } else { 0 };
                if tries < 4 { self.queue.push_back(Ask { from: x, to: y, at: now() + (2 + tries * 20) * 1_000_000_000, tries, ..a.clone() }); }
            }
            if left.is_none() && a.kind == Hist::D1 && a.to > now() - DAY { self.fresh.insert(a.sym.clone(), (now().div_euclid(DAY), a.from)); }
        }
        if self.guests.contains(&a.sym) && !self.busy_with(&a.sym) {
            self.guests.remove(&a.sym);
            if !self.hubs.contains_key(&a.sym) { if let Some(f) = self.feed(&a.sym) { let _ = f.unsubscribe(&a.sym); } }
        }
    }
    fn compare(&mut self) {
        let to = now().div_euclid(MIN) * MIN - MIN;
        let v: Vec<_> = self.hubs.values().filter(|h| h.span.is_some_and(|s| s.0 < to) && h.compared + 10 * MIN <= to && matches!(self.svc(&h.sym), Some(2)) && multi::parts(&h.sym).is_none()).map(|h| (h.sym.clone(), h.tick, h.compared.max(to - DAY))).collect();
        for (sym, tick, from) in v {
            if self.fetches(|s| s == sym) { continue; }
            self.ask(&sym, tick, Hist::M1, from, to, false);
            if let Some(h) = self.hubs.get_mut(&sym) { h.compared = to; }
        }
    }
    fn covered(&self) {
        for h in self.hubs.values().filter(|h| multi::parts(&h.sym).is_none()) {
            let Some((from, to)) = h.span else { continue };
            for kind in [Hist::M1, Hist::Ticks] { self.job(Job::Cover { sym: h.sym.clone(), kind, svc: 0, from, to }); }
        }
    }

    pub fn free_list(&self, id: &str) -> Option<Vec<Found>> {
        self.free.as_ref()?.0.listed(id)
    }
    pub fn search(&self, t: &str) {
        match &self.conn {
            Some(Conn::Rithmic(c)) => c.search(crate::futures::parse(t).and_then(|_| t.split_once('-')).map_or(t, |x| x.0)),
            Some(Conn::Dtc(c)) => c.search(t),
            _ => {}
        }
        if let Some(f) = &self.free { f.0.search(t); }
    }
    pub fn found(&self) -> (Vec<Found>, bool) {
        let (mut v, mut done) = match &self.conn { Some(Conn::Rithmic(c)) => c.found(), Some(Conn::Dtc(c)) => c.found(), _ => (vec![], true) };
        if let Some((w, d)) = self.free.as_ref().map(|f| f.0.found()) { v.extend(w); done &= d; }
        (v, done)
    }

    fn store(&mut self, sym: &str, all: bool) {
        let Some(h) = self.hubs.get_mut(sym) else { return };
        if all { h.new.extend(h.part.take()); }
        if multi::parts(sym).is_some() { h.new.clear(); }
        if !h.new.is_empty() { let _ = self.jobs.send(Job::Append { sym: sym.into(), tick: h.own, recs: std::mem::take(&mut h.new) }); }
        if !h.rec.is_empty() { let _ = self.jobs.send(Job::Depth { sym: sym.into(), tick: h.own, evs: std::mem::take(&mut h.rec) }); }
    }
    pub fn sync(&mut self, sym: &str) {
        self.store(sym, true);
    }

    fn mix(&mut self, s: &Settings) {
        let worth = |d: &Data, x: &str, h: &Hub| if af_free::is_free(x) { h.unit * d.info(x).map_or(h.point, |i| i.point_value) } else { s.symbol(x).filter(|q| q.tick > 0.0).map_or(1.0, |q| q.tick_value / q.tick) };
        for (sym, h) in &self.hubs {
            if self.multis.iter().any(|m| m.sym == *sym) { continue; }
            let home = multi::home(sym);
            let one = if af_free::is_free(&home) { h.unit } else { h.unit * s.symbol(&home).filter(|q| q.tick > 0.0).map_or(1.0, |q| q.tick_value / q.tick) };
            if let Some(m) = Multi::new(sym, h.tick, one) { self.multis.push(m); break; }
        }
        let mut v = std::mem::take(&mut self.multis);
        for m in &mut v {
            let known: Vec<(usize, f64)> = m.legs().iter().enumerate().filter_map(|(i, p)| { let h = self.hubs.get(p)?; Some((i, h.last.as_ref().map(|t| t.px).or(h.close)? as f64 * h.tick)) }).collect();
            for (i, px) in known { m.seed(i, px); }
            for p in m.missing() {
                let Some(h) = self.hubs.get(&p) else { continue };
                m.add(&p, h.tick, worth(self, &p, h));
                if let Some(b) = &h.bbo { self.mixed.extend(m.take(&MdEvent::Bbo(b.clone()))); }
                let ts = now() + h.skew.unwrap_or(0);
                for (side, book) in [(Side::Buy, &h.bids), (Side::Sell, &h.asks)] { for (px, qty) in book { self.mixed.extend(m.take(&MdEvent::Depth(DepthUpdate { sym: p.clone(), ts, side, px: *px, qty: *qty }))); } }
            }
        }
        self.multis = v;
    }
    pub fn poll(&mut self, s: &Settings) -> News {
        let mut n = News::default();
        if let Some(r) = self.login.as_ref().and_then(|r| r.try_recv().ok()) {
            self.login = None;
            match r {
                Ok(c) => {
                    self.feed = match &c {
                        Conn::Rithmic(c) => Some(Box::new(c.feed())),
                        Conn::Dtc(c) => Some(Box::new(c.feed())),
                        Conn::Sim => Some(match crate::play::Play::new() { Some(p) => Box::new(p) as Box<dyn MarketDataFeed>, None => Box::new(Sim::new()) }),
                        Conn::Free => None,
                    };
                    self.rx = self.feed.as_mut().and_then(|f| f.events());
                    if (s.svc.free || matches!(c, Conn::Free)) && self.free.is_none() { let mut f = af_free::Free::new(); let r = f.events().unwrap(); self.free = Some((f, r)); }
                    if let Some(f) = &self.free { f.0.use_broker(s.svc.ice); }
                    if let Conn::Rithmic(c) = &c { if !c.via.is_empty() { self.conn_name = format!("Rithmic Trading ({}, {})", s.svc.rithmic_system, c.via); } }
                    crate::play::watch();
                    self.conn = Some(c);
                    self.known = s.symbols.iter().filter_map(|x| Some((x.pattern.split_once(['?', '#'])?.0.to_string(), x.pattern.rsplit_once('-')?.1.to_string()))).collect();
                    if let Some(Conn::Rithmic(c)) = &self.conn {
                        self.list.set_file_name(format!("rithmic-symbols-{:016x}.txt", af_ui::ui::hash(&format!("{}|{}", s.svc.rithmic_system, s.svc.rithmic_user))));
                        let t = std::fs::read_to_string(&self.list).unwrap_or_default();
                        c.set_products(af_rithmic::symbols::from_text(&t));
                        self.tried = false;
                        (self.listing, self.whole) = (false, t.lines().next().and_then(|l| l.strip_prefix(ALL)).and_then(|d| d.parse().ok()).unwrap_or(0));
                        let fresh = std::fs::metadata(&self.list).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() < 43_200);
                        let (_, own) = c.products();
                        c.survey(self.known.iter().filter(|k| !fresh || !own.iter().any(|p| p.code == k.0 && p.exchange == k.1)).cloned().collect());
                    }
                    self.told = 0;
                    for h in self.hubs.values() { self.hint(&h.sym, h.tick); }
                    for k in self.hubs.values().filter(|h| !h.live).map(|h| h.sym.clone()).collect::<Vec<_>>() { let deep = !self.hubs[&k].thin; let ok = multi::parts(&k).is_some() || self.feed(&k).is_some_and(|f| f.subscribe(&k, deep).is_ok()); self.hubs.get_mut(&k).unwrap().live = ok; }
                    n.connected = true;
                    n.notes.push(format!("{} | Connected", self.conn_name));
                    if let Some(Conn::Rithmic(_)) = &self.conn { n.notes.extend(crate::dlg::NOTICES.lines().map(String::from)); }
                }
                Err(e) => { n.denied = e.contains(af_rithmic::DENIED); n.notes.push(format!("{} | Connection failed: {e}", self.conn_name)); }
            }
        }
        let down = match &self.conn { Some(Conn::Rithmic(c)) => c.down(), Some(Conn::Dtc(c)) => c.down(), _ => None };
        if let Some(e) = down {
            n.notes.push(format!("{} | Connection lost: {e}", self.conn_name));
            (n.lost, n.forced) = (true, e.starts_with(af_rithmic::FORCED));
            self.end();
        }
        if let Some(f) = &mut self.feed { f.pump(); }
        let mut listed = false;
        if let Some(Conn::Rithmic(c)) = &self.conn { n.notes.extend(c.notes()); listed = c.listed(); }
        if !listed { self.told = 0; } else if self.told == 0 {
            let (_, own) = self.products();
            self.told = own.len().max(1);
            if std::mem::take(&mut self.listing) && !own.is_empty() { self.whole = now().div_euclid(DAY); }
            let _ = store::write_whole(&self.list, format!("{ALL}{}\n{}", self.whole, af_rithmic::symbols::to_text(&own)).as_bytes());
            let mut ex: Vec<&str> = own.iter().map(|p| p.exchange.as_str()).collect();
            ex.dedup();
            let like = own.iter().find(|p| p.code == "ES").or(own.first()).and_then(|p| Some(format!(", written like {}-{}", p.contracts.first()?.1, p.exchange))).unwrap_or_default();
            n.notes.push(format!("{} | Symbols of this login: {} futures with {} contracts on {}{like}", self.conn_name, own.len(), own.iter().map(|p| p.contracts.len()).sum::<usize>(), ex.join(", ")));
            let without: Vec<&str> = self.known.iter().filter(|k| !own.iter().any(|p| p.code == k.0 && p.exchange == k.1)).map(|k| k.0.as_str()).collect();
            if !without.is_empty() { n.notes.push(format!("{} | This login does not have {}", self.conn_name, without.join(", "))); }
        }
        if self.told > 0 && !self.listing && !self.tried && self.whole == 0 && self.waiting() == 0 {
            self.tried = true;
            n.notes.push(format!("{} | Asking for all futures of this login, the symbol list grows for some minutes", self.conn_name));
            self.ask_products(None);
        }
        if let Some(f) = &self.free { n.notes.extend(f.0.notes()); }
        self.next_asks();
        if let Some(k) = self.runs.iter().position(|a| now() - a.at > 4 * MIN) {
            n.notes.push(format!("HD Request | {} | No answer from the service: the download was given up", self.runs[k].sym));
            let a = &self.runs[k];
            let all = (a.from, a.to);
            self.end_ask(k, Some(all));
        }
        self.mix(s);
        let v: Vec<String> = self.hubs.values().filter(|h| h.live && !h.seeded && multi::parts(&h.sym).is_none()).map(|h| h.sym.clone()).collect();
        for sym in v {
            if self.fetches(|x| x == sym) { continue; }
            self.store(&sym, true);
            let Some(h) = self.hubs.get_mut(&sym) else { continue };
            (h.seeded, h.before) = (true, (h.day.4, h.day.5));
            let (tick, day) = (h.tick, crate::futures::session(&sym, now()));
            self.job(Job::Day { sym, tick, day });
        }
        let unit = STORE_SECS[s.store_unit.min(4)] * 1_000_000_000;
        let mut mend = vec![];
        let (began, most) = (std::time::Instant::now(), 10u128 << (self.behind / 8).min(4));
        self.behind += 1;
        for k in 0..20_000 {
            if k % 256 == 255 && began.elapsed().as_millis() >= most { break; }
            let Some(mut ev) = self.mixed.pop_front().or_else(|| self.rx.as_mut().and_then(|r| r.try_recv().ok()).or_else(|| self.free.as_mut().and_then(|f| f.1.try_recv().ok()))) else { self.behind = 0; break };
            self.msgs += 1;
            if let MdEvent::Tick { sym, tick } = ev {
                if self.sent.get(&sym) != Some(&tick) {
                    self.store(&sym, true);
                    if let Some(h) = self.hubs.get_mut(&sym) { (h.own, h.raw) = (tick, Default::default()); }
                    self.sent.insert(sym, tick);
                }
                continue;
            }
            let of = match &ev { MdEvent::Trade(t) => &t.sym, MdEvent::Bbo(b) => &b.sym, MdEvent::Depth(d) => &d.sym, MdEvent::History { sym, bars, .. } if !bars.is_empty() => sym, _ => "" };
            if !of.is_empty() && matches!(self.conn, Some(Conn::Rithmic(_))) && self.credit.get(of) != Some(&true) && !af_free::is_free(of) {
                self.credit.insert(of.into(), true);
                self.job(Job::Cover { sym: of.into(), kind: Hist::D1, svc: 1, from: 0, to: 1_000_000_000 });
            }
            let mut raw = None;
            {
                let sym = match &ev { MdEvent::Hidden(h) => &h.sym, MdEvent::Trade(t) => &t.sym, MdEvent::Bbo(b) => &b.sym, MdEvent::Depth(d) => &d.sym, MdEvent::Order(o) => &o.sym, MdEvent::Fill(f) => &f.sym, _ => "" };
                if let Some(h) = self.hubs.get_mut(sym).filter(|h| h.own != h.tick) { raw = Some(ev.clone()); h.raw.fit(&mut ev, h.own / h.tick); }
            }
            for m in &mut self.multis { self.mixed.extend(m.take(&ev)); }
            if let MdEvent::History { sym, kind, bars, last } = ev {
                let got = self.got.entry((sym.clone(), kind)).or_default();
                if let (Some(a), Some(b)) = (bars.first(), bars.last()) { *got = (got.0 + bars.len(), if got.0 == 0 { a.ts } else { got.1.min(a.ts) }, got.2.max(b.ts)); }
                let run = self.runs.iter().position(|a| a.sym == sym && a.kind == kind);
                for r in &mut self.runs { r.at = now(); }
                if last {
                    let (k, a, b) = self.got.remove(&(sym.clone(), kind)).unwrap_or_default();
                    let day = |t: Nanos| { let (y, m, d) = store::civil(t.div_euclid(DAY)); format!("{y}-{m:02}-{d:02}") };
                    let what = match kind { Hist::Ticks => "trades", Hist::M1 => "minutes", Hist::D1 => "days" };
                    n.notes.push(if k > 0 { format!("HD Request | {sym} | Received {k} {what}, {} to {}", day(a), day(b)) } else { format!("HD Request | {sym} | The service has no {what} {}", run.map_or("for the time asked for".into(), |k| format!("from {} to {}", day(self.runs[k].from), day(self.runs[k].to)))) });
                }
                let own = run.map(|k| self.runs[k].tick);
                let tick = self.hubs.get(&sym).map(|h| h.tick).or(own);
                let sent = self.sent.get(&sym).copied().or(tick);
                let fit = |p: Ticks| (p as f64 * sent.unwrap_or(1.0) / tick.unwrap_or(1.0)).round() as Ticks;
                if let Some(h) = self.hubs.get_mut(&sym) {
                    h.answered |= last;
                    if last && kind != Hist::D1 { h.seeded = false; }
                    if last && !n.touched.contains(&sym) { n.touched.insert(sym.clone()); }
                    if kind == Hist::D1 {
                        let today = crate::futures::session(&sym, now());
                        h.close = bars.last().map(|b| fit(b.c)).or(h.close);
                        h.prev = bars.iter().rev().find(|b| b.ts.div_euclid(DAY) < today).map(|b| fit(b.c)).or(h.prev);
                    }
                }
                if let (Some(tick), false) = (sent, bars.is_empty()) {
                    self.store(&sym, true);
                    self.job(Job::Merge { sym: sym.clone(), tick, kind, bars });
                }
                if let (true, Some(k)) = (last, run) {
                    let (tick, to) = (self.runs[k].tick, self.runs[k].to);
                    self.end_ask(k, None);
                    if let Some(a) = running(&sym, tick, kind, to, now()) { self.queue.push_back(a); }
                }
                if let (true, Hist::M1, Some(h)) = (last, kind, self.hubs.get(&sym)) { let t = h.tick; self.gapped.remove(&sym); self.trades(&sym, t, s); }
                continue;
            }
            if let MdEvent::Cut { sym, kind, from, to } = &ev {
                self.got.remove(&(sym.clone(), *kind));
                if let Some(h) = self.hubs.get_mut(sym) {
                    h.answered = true;
                    h.denied = matches!(&self.conn, Some(Conn::Rithmic(c)) if c.denied(sym));
                }
                if !n.touched.contains(sym) { n.touched.insert(sym.clone()); }
                if let Some(k) = self.runs.iter().position(|a| a.sym == *sym && a.kind == *kind) { n.notes.push(format!("HD Request | {sym} | The download broke off")); self.end_ask(k, Some((*from, *to))); }
                continue;
            }
            if let MdEvent::Gap { sym, ts } = &ev {
                if let Some(h) = self.hubs.get_mut(sym) { h.singles.clear(); h.ordered = false; let base = crate::bm::Base::of(h); if let Some(l) = &mut h.bm { l.restart(base); } }
                let Some(h) = self.hubs.get_mut(sym) else { continue };
                if let Some((a, b)) = h.span.take() {
                    let b = b.min(*ts);
                    h.lost.get_or_insert((b, true));
                    if a < b { for kind in [Hist::M1, Hist::Ticks] { let _ = self.jobs.send(Job::Cover { sym: sym.clone(), kind, svc: 0, from: a, to: b }); } }
                }
                continue;
            }
            let sym = match &ev { MdEvent::Hidden(h) => &h.sym, MdEvent::Trade(t) => &t.sym, MdEvent::Bbo(b) => &b.sym, MdEvent::Depth(d) => &d.sym, MdEvent::Order(o) => &o.sym, MdEvent::Fill(f) => &f.sym, MdEvent::DepthSnapshotEnd(s) => s, MdEvent::History { sym, .. } | MdEvent::Cut { sym, .. } | MdEvent::Gap { sym, .. } | MdEvent::Tick { sym, .. } => sym };
            let Some(h) = self.hubs.get_mut(sym) else { continue };
            if !n.touched.contains(sym) { n.touched.insert(sym.clone()); }
            if (h.bm_want.get() || h.followed) && h.bm.is_none() { h.bm = Some(crate::bm::Log::new(crate::bm::Base::of(h))); }
            if let MdEvent::Order(o) = &ev {
                if o.id == 0 {
                    h.ordered = true;
                    if let Some(log) = &mut h.bm { log.push(crate::bm::Feed::Ready); }
                    continue;
                }
                let had = h.singles.get(o.id).copied();
                h.singles.order(o.ts, o.id, o.gone, o.side == Side::Sell, if o.px == Ticks::MIN { i32::MIN } else { o.px as i32 }, o.qty);
                if let Some(log) = &mut h.bm {
                    let gone = o.gone || o.qty == 0;
                    if let Some(x) = h.singles.get(o.id).copied().or(had) { log.push(crate::bm::Feed::Order { ts: o.ts, id: o.id, had: had.is_some(), gone, bid: !x.ask, px: x.px, qty: o.qty }); }
                }
                continue;
            }
            if let MdEvent::Fill(f) = &ev {
                if let Some(log) = &mut h.bm { log.push(crate::bm::Feed::Trade { ts: f.ts, px: f.px, qty: f.qty, buy: f.buy, taker: f.taker, maker: f.maker }); }
                continue;
            }
            if let Some(log) = &mut h.bm {
                match &ev {
                    MdEvent::Trade(t) if !h.followed => log.push(crate::bm::Feed::Trade { ts: t.ts, px: t.px, qty: t.qty, buy: t.aggressor == Side::Buy, taker: 0, maker: 0 }),
                    MdEvent::Depth(d) => log.push(crate::bm::Feed::Depth { ts: d.ts, bid: d.side == Side::Buy, px: d.px, qty: d.qty }),
                    MdEvent::Bbo(b) => log.push(crate::bm::Feed::Bbo { bid: b.bid, ask: b.ask }),
                    _ => {}
                }
            }
            if let Some(x) = &mut h.heat { x.on_event(&ev); }
            h.tape.on_event(&ev);
            if let MdEvent::Trade(Trade { ts, .. }) | MdEvent::Depth(DepthUpdate { ts, .. }) | MdEvent::Bbo(Bbo { ts, .. }) = &ev {
                let d = ts - now();
                h.skew = Some(h.skew.map_or(d, |k| d.max(k - 20_000)));
                if h.span.is_none() { if let Some((t, all)) = h.lost.take() { mend.push((h.sym.clone(), h.tick, t, all)); } }
                h.span = Some(h.span.map_or((now(), now()), |s| (s.0, s.1.max(*ts))));
            }
            let record = s.record_depth && !h.aside;
            if record && !h.recording {
                let ts = now();
                for (side, book) in [Side::Buy, Side::Sell].into_iter().zip(h.book().map(Clone::clone)) { h.rec.extend(book.iter().map(|(p, q)| MdEvent::Depth(DepthUpdate { sym: h.sym.clone(), ts, side, px: *p, qty: *q }))); }
            }
            if let (true, true, MdEvent::Trade(Trade { ts, .. }) | MdEvent::Depth(DepthUpdate { ts, .. })) = (record, h.recording, &ev) {
                let day = ts.div_euclid(DAY);
                if day > h.whole && h.whole > 0 { for (side, book) in [Side::Buy, Side::Sell].into_iter().zip(h.book().map(Clone::clone)) { h.rec.extend(book.iter().map(|(p, q)| MdEvent::Depth(DepthUpdate { sym: h.sym.clone(), ts: *ts, side, px: *p, qty: *q }))); } }
                h.whole = h.whole.max(day);
            }
            if h.recording && !record { h.end_recording(); }
            h.recording = record;
            if h.pulls_want.get() && h.pulls.is_none() { h.pulls = Some(Pulls([(false, &h.bids), (true, &h.asks)].into_iter().flat_map(|(a, m)| m.iter().map(move |(p, q)| ((a, *p), (*q, false)))).collect())); }
            match &ev {
                MdEvent::Trade(t) => {
                    if let Some(p) = &mut h.pulls { let ask = t.aggressor == Side::Buy; p.trade(ask, t.px, t.qty, if ask { &h.asks } else { &h.bids }.get(&t.px).copied().unwrap_or(0)); }
                    let r = Bar::tick(t.ts, t.px, t.qty, t.aggressor == Side::Sell);
                    let at = now();
                    if at - self.beat.2 > 1_000_000_000 { (self.beat.4, self.beat.3, self.beat.2) = (self.beat.3 as f64, 0, at); }
                    self.beat = (at, (at - t.ts) / 1_000_000, self.beat.2, self.beat.3 + 1, self.beat.4);
                    let d = crate::futures::session(&t.sym, t.ts);
                    if d != h.day.0 {
                        h.before = (0, 0);
                        if h.day.0 != 0 { h.prev = h.last.as_ref().map(|l| l.px).or(h.prev); }
                        h.day = (d, t.px, t.px, t.px, 0, 0);
                    }
                    h.day.2 = h.day.2.max(t.px);
                    h.day.3 = h.day.3.min(t.px);
                    h.day.4 += t.qty as u64;
                    h.day.5 += 1;
                    let (b, a, size) = h.bbo.as_ref().map_or((0, 0, (0, 0)), |b| (b.bid, b.ask, (b.bid_qty, b.ask_qty)));
                    let all = (h.bids.values().fold(0u32, |s, q| s.saturating_add(*q)), h.asks.values().fold(0u32, |s, q| s.saturating_add(*q)));
                    h.tns.push_back(Tns { ts: t.ts, px: t.px, qty: t.qty, sell: t.aggressor == Side::Sell, bid: b, ask: a, size, all });
                    while h.tns.len() > s.tns_records.max(10.0) as usize { h.tns.pop_front(); }
                    h.last = Some(t.clone());
                    let r = r.quoted(b, a);
                    match n.trades.iter_mut().find(|x| x.0 == t.sym) {
                        Some(x) => x.1.push(r.clone()),
                        None => n.trades.push((t.sym.clone(), vec![r.clone()])),
                    }
                    if record { h.rec.push(raw.clone().unwrap_or_else(|| ev.clone())); }
                    let r = if let Some(MdEvent::Trade(t)) = &raw { Bar::tick(t.ts, t.px, t.qty, t.aggressor == Side::Sell) } else { r };
                    if unit == 0 {
                        h.new.push(r);
                    } else {
                        let k = t.ts.div_euclid(unit) * unit;
                        match &mut h.part {
                            Some(p) if p.ts == k => {
                                (p.h, p.l, p.c) = (p.h.max(r.h), p.l.min(r.l), r.c);
                                p.vol += r.vol;
                                p.bid_vol += r.bid_vol;
                                p.ask_vol += r.ask_vol;
                                p.trades += 1;
                            }
                            p => h.new.extend(p.replace(Bar { ts: k, ..r })),
                        }
                    }
                }
                MdEvent::Bbo(b) => {
                    if h.base_want.get() && (h.base.is_none() || h.bbo.as_ref().is_none_or(|o| (o.bid, o.ask) != (b.bid, b.ask))) { h.base = Some([h.bids.clone(), h.asks.clone()]); }
                    h.bbo = Some(b.clone());
                }
                MdEvent::Depth(d) => {
                    if let Some(p) = &mut h.pulls { p.depth(d.side == Side::Sell, d.px, d.qty); }
                    let book = if d.side == Side::Buy { &mut h.bids } else { &mut h.asks };
                    if d.qty == 0 { book.remove(&d.px); } else { book.insert(d.px, d.qty); }
                    if record { h.rec.push(raw.take().unwrap_or(ev)); }
                    continue;
                }
                MdEvent::Hidden(_) => if s.record_depth { h.rec.push(raw.clone().unwrap_or_else(|| ev.clone())); },
                _ => {}
            }
            n.events.push(ev);
        }
        for (sym, tick, lost, all) in mend {
            let to = -(-now()).div_euclid(MIN) * MIN;
            let from = if all || to - lost < 7 * MIN { lost.max(to - 5 * DAY) } else { to - 7 * MIN };
            if multi::parts(&sym).is_none() { self.queue.push_back(Ask { sym, tick, kind: Hist::M1, from: from.div_euclid(MIN) * MIN, to, at: to + 15_000_000_000, tries: 0 }); }
        }
        for h in self.hubs.values_mut().filter(|h| h.heat.is_none() && h.heat_want.get()) {
            h.heat = Some(Hub::heat());
            n.heat.push(h.sym.clone());
        }
        for k in n.touched.clone() { self.store(&k, false); }
        if now() - self.flush > 5_000_000_000 {
            self.flush = now();
            if self.conn.is_some() || self.free.is_some() { self.covered(); self.job(Job::Flush(false)); }
            self.compare();
        }
        while let Ok(d) = self.done.try_recv() {
            match d {
                Done::Day(sym, d) => if let Some(h) = self.hubs.get_mut(&sym).filter(|h| h.day.0 == d.0 || h.day.0 == 0) {
                    let more = if h.day.0 == 0 { (0, 0) } else { (h.day.4.saturating_sub(h.before.0), h.day.5.saturating_sub(h.before.1)) };
                    h.day = if h.day.0 == 0 { d } else { (d.0, d.1, d.2.max(h.day.2), d.3.min(h.day.3), d.4 + more.0, d.5 + more.1) };
                },
                Done::Gaps(sym, v) => if let Some(tick) = self.hubs.get(&sym).map(|h| h.tick) { for (a, b) in v.into_iter().rev() { self.ask(&sym, tick, Hist::Ticks, a, b, false); } },
                Done::Short(sym, v) => if let (Some(tick), Some(1 | 2), 0) = (self.hubs.get(&sym).map(|h| h.tick), self.svc(&sym), s.store_unit) {
                    let from = now() - (s.days_ticks * 24.0) as i64 * HOUR;
                    for (a, b) in v.into_iter().rev().filter(|x| x.0 >= from) { self.ask(&sym, tick, Hist::Ticks, a, b, false); }
                },
                d => n.done.push(d),
            }
        }
        n
    }
}


struct Sim {
    tx: tokio::sync::mpsc::UnboundedSender<MdEvent>,
    rx: Option<UnboundedReceiver<MdEvent>>,
    syms: Vec<(String, u64, Ticks)>,
    rng: u64,
    at: Nanos,
}
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
pub fn curve(seed: u64, m: i64) -> Ticks {
    let (t, p) = (m as f64, (seed % 1000) as f64);
    let w = |len: f64, a: f64, k: f64| (t / len * std::f64::consts::TAU + p * k).sin() * a;
    let noise = |m: i64| (mix(seed ^ m as u64) % 1000) as f64 / 1000.0 - 0.5;
    let n: f64 = (0..6).map(|k| noise(m - k)).sum::<f64>() * 3.0;
    (20_000.0 + p * 10.0 + w(20_160.0, 260.0, 1.0) + w(3_100.0, 90.0, 0.7) + w(347.0, 34.0, 0.3) + w(61.0, 11.0, 0.9) + n) as i64
}
impl Sim {
    fn new() -> Sim {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        Sim { tx, rx: Some(rx), syms: vec![], rng: now() as u64, at: now() }
    }
    fn r(&mut self, n: u64) -> u64 {
        self.rng = mix(self.rng);
        self.rng % n
    }
}
impl MarketDataFeed for Sim {
    fn subscribe(&mut self, sym: &SymbolId, _: bool) -> Result<(), FeedError> {
        if !self.syms.iter().any(|s| s.0 == *sym) {
            let seed = af_ui::hash(sym);
            self.syms.push((sym.clone(), seed, curve(seed, now() / MIN)));
        }
        Ok(())
    }
    fn unsubscribe(&mut self, sym: &SymbolId) -> Result<(), FeedError> {
        self.syms.retain(|s| s.0 != *sym);
        Ok(())
    }
    fn request_history(&mut self, sym: &SymbolId, kind: Hist, from: Nanos, _: Nanos) -> Result<(), FeedError> {
        let seed = af_ui::hash(sym);
        let bar = |m: i64, n: i64| {
            let v: Vec<Ticks> = (0..=n).step_by((n / 60).max(1) as usize).map(|k| curve(seed, m + k)).collect();
            let q = 200 + mix(seed ^ (m as u64) << 1) % 1500 * n as u64;
            let bid = q * (40 + mix(seed ^ m as u64 ^ 77) % 21) / 100;
            Bar { ts: m * MIN, o: v[0], h: v.iter().max().unwrap() + 1, l: v.iter().min().unwrap() - 1, c: v[v.len() - 1], vol: q, bid_vol: bid, ask_vol: q - bid, trades: (q / 3) as u32, near: [0; 2] }
        };
        let end = now() / MIN;
        let bars = match kind {
            Hist::D1 => (from / DAY..=end / 1440).map(|d| bar(d * 1440, 1440.min(end - d * 1440).max(1))).collect(),
            Hist::M1 => (from / MIN..end).map(|m| bar(m, 1)).collect(),
            Hist::Ticks => vec![],
        };
        let _ = self.tx.send(MdEvent::History { sym: sym.clone(), kind, bars, last: true });
        Ok(())
    }
    fn events(&mut self) -> Option<UnboundedReceiver<MdEvent>> {
        self.rx.take()
    }
    fn pump(&mut self) {
        let t = now();
        if t - self.at < 100_000_000 { return; }
        self.at = t;
        for i in 0..self.syms.len() {
            let (sym, seed, last) = self.syms[i].clone();
            let goal = curve(seed, t / MIN + 1);
            let n = self.r(4);
            let mut px = last;
            for k in 0..n {
                let up = self.r(100) < if goal > px { 60 } else { 40 };
                if self.r(3) == 0 { px += if up { 1 } else { -1 }; }
                let qty = 1 + (self.r(100) * self.r(100) / 700) as u32;
                let _ = self.tx.send(MdEvent::Trade(Trade { sym: sym.clone(), ts: t + k as i64 * 1000, px: if up { px + 1 } else { px }, qty, aggressor: if up { Side::Buy } else { Side::Sell } }));
            }
            self.syms[i].2 = px;
            for k in 0..12i64 {
                if last == px && self.r(4) != 0 { continue; }
                for (side, p) in [(Side::Buy, px - k), (Side::Sell, px + 1 + k)] {
                    let wall = mix(seed ^ p as u64) % 17 == 0;
                    let qty = (10 + self.r(60) + if wall { 300 } else { 0 }) as u32;
                    let _ = self.tx.send(MdEvent::Depth(DepthUpdate { sym: sym.clone(), ts: t, side, px: p, qty }));
                    let _ = self.tx.send(MdEvent::Depth(DepthUpdate { sym: sym.clone(), ts: t, side: side.opposite(), px: p, qty: 0 }));
                }
            }
            let (b, a) = (10 + self.r(60) as u32, 10 + self.r(60) as u32);
            let _ = self.tx.send(MdEvent::Bbo(Bbo { sym, ts: t, bid: px, bid_qty: b, ask: px + 1, ask_qty: a }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulling_and_stacking_start_at_the_last_trade() {
        let mut p = Pulls::default();
        p.depth(false, 10, 50);
        assert_eq!((p.change(false, 10, 30), p.change(false, 10, 65), p.change(true, 10, 65)), (-20, 15, 0));
        p.trade(false, 10, 5, 50);
        p.trade(false, 10, 10, 50);
        p.depth(false, 10, 35);
        assert_eq!(p.change(false, 10, 35), 0);
        p.depth(false, 10, 40);
        assert_eq!(p.change(false, 10, 40), 5);
        p.trade(false, 10, 1, 40);
        assert_eq!(p.change(false, 10, 39), 0);
    }

    #[test]
    fn a_login_without_a_password_goes_nowhere() {
        let dir = std::env::temp_dir().join(format!("arcticfox-servers-{}", std::process::id()));
        let mut d = Data::new(&dir);
        let mut s = Settings::default();
        (s.svc.service, s.svc.rithmic_user, s.svc.rithmic_gateway) = (1, "me".into(), "Tokyo".into());
        let e = d.connect(&s, String::new()).unwrap_err();
        assert!(e.contains("username and password") && !d.busy(), "{e}");
        d.wait();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn minutes_with_all_their_trades_keep_them() {
        let t = |m: i64, s: i64, q: u32| Bar::tick(m * MIN + s * 1_000_000_000, 100, q, false);
        let b = |m: i64, q: u64| Bar { vol: q, trades: 9, ..Bar::tick(m * MIN, 100, 1, false) };
        let old = vec![t(1, 5, 50), t(1, 9, 50), t(2, 50, 3)];
        let v = merge_minutes(&old, &[b(0, 70), b(1, 100), b(2, 90), b(3, 80)]);
        let short = |to: i64| short_minutes(&old, &[b(1, 101), b(2, 90), b(9, 5)], to * MIN, |_| false);
        assert_eq!((short(10), short(2)), (vec![(MIN, 3 * MIN)], vec![(MIN, 2 * MIN)]));
        assert!(short_minutes(&old, &[b(1, 100), b(2, 3)], 10 * MIN, |_| true).is_empty());
        assert_eq!(short_minutes(&[b(1, 9), b(5, 9)], &[b(1, 9), b(5, 9)], 10 * MIN, |t| t == 5 * MIN), [(5 * MIN, 6 * MIN)]);
        assert_eq!(v.iter().map(|r| (r.ts / MIN, r.vol)).collect::<Vec<_>>(), [(0, 70), (1, 50), (1, 50), (2, 90), (3, 80)]);
    }

    #[test]
    fn hours_without_trades_are_found_and_joined() {
        let b = |h: i64, m: i64, n: u32| Bar { trades: n, ..Bar::tick(h * HOUR + m * MIN, 100, 5, false) };
        let mut v = vec![];
        for r in [b(1, 0, 9), b(1, 5, 9), b(2, 0, 3), b(3, 0, 1), b(5, 59, 2), Bar { trades: 4, ..Bar::tick(7 * HOUR + 1, 1, 1, false) }] { add_gap(&mut v, &r); }
        assert_eq!(v, [(HOUR, 3 * HOUR), (5 * HOUR, 6 * HOUR)]);
    }

    #[test]
    fn text_export_reads_back_the_same() {
        let r = Bar { ts: 1_797_897_600_123_456_000, o: 29_677, h: 29_680, l: 29_670, c: 29_679, vol: 12, bid_vol: 5, ask_vol: 7, trades: 4, near: [0; 2] };
        assert_eq!(parse_text(&format!("Date, Time, ...\n{}\n", text_row(&r, 0.25, 1.0)), 0.25, 1.0), vec![r.clone()]);
        assert_eq!(parse_text(&text_row(&r, 0.25, 0.001), 0.25, 0.001), vec![r]);
    }

    #[test]
    fn daily_text_is_told_from_intraday_text() {
        assert_eq!(store::daily_parse("Date, Open, High, Low, Close, Volume, OpenInterest\n2026/12/22, 7000.25, 7010, 6990.5, 7001, 1200, 9\n", 0.25).len(), 1);
        assert!(store::daily_parse("2026/12/22, 10:00:00, 7000, 7010, 6990, 7001, 1200\n", 0.25).is_empty());
    }

    #[test]
    fn a_question_is_asked_once() {
        let dir = std::env::temp_dir().join(format!("af_ask_{}", std::process::id()));
        let mut d = Data::new(&dir);
        d.conn = Some(Conn::Sim);
        d.feed = Some(Box::new(Sim::new()));
        d.rx = d.feed.as_mut().and_then(|f| f.events());
        let set = Settings::default();
        let t = now();
        let round = |d: &mut Data, from: Nanos| {
            d.ask("ESH7-CME", 0.25, Hist::D1, from, now(), false);
            d.ask("ESH7-CME", 0.25, Hist::D1, from + 5, now(), false);
            let n = d.waiting();
            for _ in 0..3 { d.poll(&set); }
            (n, d.waiting())
        };
        assert_eq!(round(&mut d, t - 4 * DAY), (1, 0));
        assert_eq!(round(&mut d, t - 4 * DAY + 9), (0, 0));
        assert_eq!(round(&mut d, t - 40 * DAY), (1, 0));
        assert_eq!(round(&mut d, t - 4 * DAY), (0, 0));
        drop(d);
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn joining_keeps_what_is_there_and_days_are_deleted_apart() {
        let d = std::env::temp_dir().join(format!("af-join-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (tx, rx) = channel();
        let mut w = Worker { dir: d.clone(), files: HashMap::new(), depth: HashMap::new(), cov: HashMap::new(), saved: 0, tap: None };
        let bar = |m: i64, px: i64| Bar::tick(m * MIN, px, 1, false);
        w.run(Job::Append { sym: "X-Y".into(), tick: 1.0, recs: vec![bar(20, 5), bar(30, 5)] }, &tx).unwrap();
        w.run(Job::Append { sym: "Z-Y".into(), tick: 1.0, recs: vec![bar(10, 9), bar(20, 9), bar(25, 9), bar(40, 9)] }, &tx).unwrap();
        w.run(Job::Flush(true), &tx).unwrap();
        let all = |w: &mut Worker| { let mut v = vec![]; w.file("X-Y", 1.0).unwrap().read(0, i64::MAX, &mut |r| v.push((r.ts / MIN, r.c))).unwrap(); v };
        let path = store::intraday_path(&d, "Z-Y");
        w.run(Job::Import { sym: "X-Y".into(), tick: 1.0, unit: 1.0, path: path.clone(), join: true }, &tx).unwrap();
        assert_eq!(all(&mut w), [(10, 9), (20, 5), (30, 5), (40, 9)]);
        w.run(Job::Import { sym: "X-Y".into(), tick: 1.0, unit: 1.0, path, join: false }, &tx).unwrap();
        assert_eq!(all(&mut w), [(10, 9), (20, 9), (25, 9), (40, 9)]);
        let edit = |bars| Job::Edit { sym: "X-Y".into(), tick: 1.0, from: 20 * MIN, to: 25 * MIN + 1, bars };
        w.run(edit(vec![bar(40, 1)]), &tx).unwrap();
        assert_eq!(all(&mut w), [(10, 9), (40, 1), (40, 9)]);
        let m1 = || Job::Merge { sym: "X-Y".into(), tick: 1.0, kind: Hist::M1, bars: vec![Bar { vol: 99, trades: 9, ..bar(25, 9) }] };
        w.run(m1(), &tx).unwrap();
        assert_eq!(all(&mut w).len(), 3);
        w.run(Job::Unedit { sym: "X-Y".into(), from: 0 }, &tx).unwrap();
        w.run(m1(), &tx).unwrap();
        assert_eq!(all(&mut w), [(10, 9), (25, 9), (40, 1), (40, 9)]);
        let day = |n: i64| Bar { ts: n * DAY, ..bar(0, 7) };
        store::daily_merge(&d, "X-Y", 1.0, &[day(1), day(2)]).unwrap();
        w.run(Job::Adjust { sym: "X-Y".into(), tick: 1.0, from: DAY, to: 2 * DAY, mul: 2.0, add: 0.0, vol: 1.0, shift: 0, days: true }, &tx).unwrap();
        assert_eq!(store::daily_load(&d, "X-Y", 1.0).iter().map(|b| b.c).collect::<Vec<_>>(), [14, 7]);
        w.run(Job::Delete { sym: "X-Y".into(), tick: 1.0, from: i64::MIN, to: i64::MAX, days: true }, &tx).unwrap();
        assert!(store::daily_load(&d, "X-Y", 1.0).is_empty() && all(&mut w).len() == 4);
        drop((w, rx));
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn a_contract_that_is_over_is_made_of_the_front_month() {
        use crate::futures;
        let d = std::env::temp_dir().join(format!("af_over_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (tx, rx) = channel();
        let today = now().div_euclid(DAY);
        let sym = futures::expired("ESH7-CME", today).unwrap();
        let (roll, _) = futures::ended(&sym, today).unwrap();
        let legs = vec![futures::chain(&sym, 0, today, false).pop().unwrap()];
        let first = legs[0].from;
        let mut w = Worker { dir: d.clone(), files: HashMap::new(), depth: HashMap::new(), cov: HashMap::new(), saved: 0, tap: None };
        let recs: Vec<Bar> = (first - 10..roll + 10).map(|k| Bar::tick(k * DAY + 12 * HOUR, 100, 1, false)).collect();
        w.run(Job::Append { sym: futures::front(&sym).unwrap(), tick: 0.25, recs }, &tx).unwrap();
        w.run(Job::Load { key: 1, gen: 1, sym: sym.clone(), tick: 0.25, period: Period::Secs(60), opts: Opts::default(), from: 0, to: i64::MAX, daily: false, read: Reading::default(), legs, join: (false, false), ask: Some((1, 0)) }, &tx).unwrap();
        let Some((s, need)) = rx.try_iter().find_map(|x| match x { Done::Loaded { series, need, .. } => Some((series, need)), _ => None }) else { panic!() };
        assert_eq!(s.len() as i64, roll - first);
        w.tap = Some(vec![]);
        let legs = vec![futures::chain(&sym, 0, today, false).pop().unwrap()];
        w.run(Job::Load { key: 1, gen: 1, sym: sym.clone(), tick: 0.25, period: Period::Secs(60), opts: Opts::default(), from: 0, to: i64::MAX, daily: false, read: Reading::default(), legs, join: (false, false), ask: None }, &tx).unwrap();
        assert_eq!(w.tap.take().unwrap().len(), s.len());
        let f = need.iter().find(|n| n.0 == "@ES-CME").expect("the front month is asked for");
        assert!(f.1 >= (first - 1) * DAY && f.2 <= (roll + 1) * DAY, "{f:?}");
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn a_replay_has_the_recorded_book() {
        let dir = std::env::temp_dir().join(format!("af-past-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("MarketDepth")).unwrap();
        let d = |ts, side, px, qty| MdEvent::Depth(DepthUpdate { sym: "ES".into(), ts, side, px, qty });
        for (day, v) in [(0, vec![d(5, Side::Buy, 99, 7), d(6, Side::Sell, 101, 3), d(20, Side::Buy, 100, 4)]), (1, vec![d(DAY + 10, Side::Buy, 100, 0), d(DAY + 90, Side::Buy, 98, 1)])] {
            let mut w = AftWriter::open(&store::depth_path(&dir, "ES", day * DAY), "ES", 0.25).unwrap();
            for e in &v { w.write(e).unwrap(); }
            w.flush().unwrap();
        }
        let mut h = Hub::new("ES", 0.25, "");
        let mut p = Past::new(&dir, "ES", 0.25, 10, 30, &mut h);
        assert_eq!((h.bid(), h.ask(), h.tape.first()), (Some((100, 4)), Some((101, 3)), Some(10)));
        h.replayed(&Bar::tick(40, 100, 2, true));
        assert_eq!((h.bid(), h.tape.deals.len()), (Some((100, 4)), 1));
        while let Some(e) = p.next(DAY + 50) { h.booked(&e); }
        assert_eq!((h.bid(), h.bids.len()), (Some((99, 7)), 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn a_day_without_an_own_recording_is_taken_from_the_other_folder() {
        let dir = std::env::temp_dir().join(format!("af-lent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let put = |dir: &Path, day: i64, px: Ticks| {
            let p = store::depth_path(dir, "ES", day * DAY);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            let mut w = AftWriter::open(&p, "ES", 0.25).unwrap();
            for k in 0..60 { w.write(&MdEvent::Depth(DepthUpdate { sym: "ES".into(), ts: day * DAY + k, side: Side::Buy, px: px + k, qty: 1 + k as u32 })).unwrap(); }
            w.write(&MdEvent::Trade(Trade { sym: "ES".into(), ts: day * DAY + 100, px, qty: 1, aggressor: Side::Buy })).unwrap();
            w.flush().unwrap();
        };
        let today = now().div_euclid(DAY);
        put(&dir, today - 1, 1000);
        for day in [today - 2, today - 1] { put(&store::lent(&dir), day, 2000); }
        let mut w = Worker { dir: dir.clone(), files: HashMap::new(), depth: HashMap::new(), cov: HashMap::new(), saved: 0, tap: None };
        let (tx, rx) = channel();
        w.run(Job::Heat { sym: "ES".into(), tick: 0.25, from: (today - 2) * DAY, walls: false }, &tx).unwrap();
        let Ok(Done::Heat(_, _, _, t, lent)) = rx.try_recv() else { panic!() };
        assert_eq!((t.deals.iter().map(|d| (d.ts.div_euclid(DAY) - today, d.px)).collect::<Vec<_>>(), lent), (vec![(-2, 2000), (-1, 1000)], vec![today - 2]));
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn trades_of_missing_days_are_put_in_order() {
        let d = |day: i64, n: i64| Deal { ts: day * DAY + n, px: day as i32, qty: 1, buy: true };
        let mut v = vec![d(2, 0), d(2, 5), d(4, 0)];
        assert_eq!(add_days(&mut v, vec![d(1, 3), d(2, 1), d(3, 1), d(3, 2)]), [1, 3]);
        assert_eq!(v.iter().map(|x| x.px).collect::<Vec<_>>(), [1, 2, 2, 3, 3, 4]);
    }
    #[test]
    fn a_replay_has_a_market_of_its_own() {
        let mut h = Hub::new("ES", 0.25, "");
        for r in [Bar::tick(5, 100, 2, true), Bar::tick(6, 101, 3, false), Bar::tick(DAY + 1, 90, 1, true)] { h.replayed(&r); }
        assert_eq!((h.tns.len(), h.tns[0].sell, h.tns[1].sell), (3, true, false));
        assert_eq!((h.day, h.bid().unwrap().0, h.clock()), ((1, 90, 90, 90, 1, 1), 90, DAY + 1));
    }
    #[test]
    fn another_tick_size_keeps_the_prices() {
        let dir = std::env::temp_dir().join(format!("af_tick_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut d = Data::new(&dir);
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        (d.conn, d.rx) = (Some(Conn::Sim), Some(rx));
        let set = Settings::default();
        let trade = |px| MdEvent::Trade(Trade { sym: "ES".into(), ts: now(), px, qty: 1, aggressor: Side::Buy });
        let last = |d: &Data| d.hubs["ES"].last.as_ref().map(|l| l.px);
        d.open("ES", 1.0, "");
        for e in [MdEvent::Tick { sym: "ES".into(), tick: 1.0 }, trade(500)] { tx.send(e).unwrap(); }
        d.poll(&set);
        assert_eq!(last(&d), Some(500));
        d.retick("ES", 5.0);
        tx.send(trade(500)).unwrap();
        d.poll(&set);
        assert_eq!((d.hubs["ES"].tick, last(&d)), (5.0, Some(100)));
        let depth = |px, qty| MdEvent::Depth(DepthUpdate { sym: "ES".into(), ts: now(), side: Side::Buy, px, qty });
        for e in [depth(502, 3), depth(500, 4), depth(505, 1), depth(499, 9), depth(499, 0)] { tx.send(e).unwrap(); }
        d.poll(&set);
        assert_eq!(d.hubs["ES"].bids, BTreeMap::from([(100, 7), (101, 1)]));
        d.retick("ES", 1.0);
        assert_eq!((d.hubs["ES"].bids.clone(), last(&d)), (BTreeMap::from([(500, 4), (502, 3), (505, 1)]), Some(500)));
        d.retick("ES", 5.0);
        assert_eq!(d.hubs["ES"].bids, BTreeMap::from([(100, 7), (101, 1)]));
        assert_eq!(d.hubs["ES"].own, 1.0);
        for e in [MdEvent::Tick { sym: "ES".into(), tick: 5.0 }, trade(101)] { tx.send(e).unwrap(); }
        d.poll(&set);
        assert_eq!(last(&d), Some(101));
        drop(d);
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn records_of_rithmic_are_known_without_a_connection() {
        let d = std::env::temp_dir().join(format!("af_credit_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for (s, svc) in [("ESH7-CME", 1), ("NQH7-CME", 2)] {
            let mut c = Cover::default();
            c.add(Hist::D1, svc, 0, 1_000_000_000);
            std::fs::write(store::cover_path(&d, s), c.text()).unwrap();
        }
        let mut x = Data::new(&d);
        assert_eq!(["ESH7-CME", "NQH7-CME", "CLG7-NYMEX"].map(|s| x.rithmic(&d, s)), [true, false, false]);
        drop(x);
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn a_daily_chart_has_the_whole_of_today() {
        let d = std::env::temp_dir().join(format!("af_today_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let today = now().div_euclid(DAY) * DAY;
        let day = |t: Nanos, px| Bar { ts: t, ..Bar::tick(t, px, 10, false) };
        store::daily_merge(&d, "X-Y", 1.0, &[day(today - DAY, 5)]).unwrap();
        let mut w = Worker { dir: d.clone(), files: HashMap::new(), depth: HashMap::new(), cov: HashMap::new(), saved: 0, tap: None };
        for (t, px) in [(today - 1, 99), (today, 7), (today + 1, 9), (today + 2, 8)] { w.file("X-Y", 1.0).unwrap().push(Bar::tick(t, px, 2, false)).unwrap(); }
        let get = |w: &mut Worker, live| {
            let mut s = Series::from_days(Period::Secs(86_400), &store::daily_load(&d, "X-Y", 1.0), false, true);
            w.today(&mut s, "X-Y", 1.0, i64::MAX, &Reading { live, ..Default::default() }).unwrap();
            s.bars.iter().map(|b| (b.o, b.h, b.l, b.c, b.vol)).collect::<Vec<_>>()
        };
        assert_eq!(get(&mut w, true), [(5, 5, 5, 5, 10), (7, 9, 7, 8, 6)]);
        assert_eq!(get(&mut w, false).len(), 1);
        store::daily_merge(&d, "X-Y", 1.0, &[day(today, 6)]).unwrap();
        assert_eq!(get(&mut w, true)[1], (6, 6, 6, 6, 10));
        drop(w);
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn the_running_minute_is_asked_for_once_more() {
        let a = running("BTC-USD-COINBASE", 0.01, Hist::M1, 5 * MIN + 7, 5 * MIN + 9).unwrap();
        assert!(a.from == 5 * MIN && a.to == 6 * MIN && a.at > 6 * MIN);
        assert!(running(&a.sym, a.tick, a.kind, a.to, a.at).is_none(), "only once");
        assert!(running("ESH7-CME", 0.25, Hist::M1, 7, 9).is_none() && running(&a.sym, 0.01, Hist::Ticks, 7, 9).is_none());
    }
    #[test]
    fn a_short_time_closed_leaves_a_hole_that_is_asked_for_once() {
        let s = 1_000_000_000;
        let mut c = Cover::default();
        for (a, b) in [(100, 200), (232, 400), (401, 900), (2000, 3000)] { c.add(Hist::Ticks, 0, a * s, b * s); }
        assert_eq!(short_holes(&c, 1, 0, 3050 * s), [(200 * s, 232 * s)]);
        c.add(Hist::Ticks, 1, 180 * s, 232 * s);
        assert!(short_holes(&c, 1, 0, 3050 * s).is_empty());
    }
    #[test]
    fn what_an_interruption_left_out_is_asked_for() {
        let dir = std::env::temp_dir().join(format!("af_gap_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut d = Data::new(&dir);
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        (d.conn, d.rx) = (Some(Conn::Sim), Some(rx));
        d.open("ES", 0.25, "");
        let t = now();
        let trade = |ts| MdEvent::Trade(Trade { sym: "ES".into(), ts, px: 100, qty: 1, aggressor: Side::Buy });
        for e in [trade(t - 10 * MIN), trade(t - 9 * MIN), MdEvent::Gap { sym: "ES".into(), ts: t - 8 * MIN }, trade(t)] { tx.send(e).unwrap(); }
        d.poll(&Settings::default());
        let a = d.queue.front().expect("the minutes without data");
        assert_eq!((a.kind, a.from, a.from + 8 * MIN <= a.to && a.to >= t && a.at > a.to), (Hist::M1, (t - 8 * MIN).div_euclid(MIN) * MIN, true));
        assert!(d.hubs["ES"].span.is_some_and(|s| s.0 >= t) && d.hubs["ES"].lost.is_none());
        d.queue.clear();
        d.free = { let mut f = af_free::Free::new(); let r = f.events().unwrap(); Some((f, r)) };
        let (from, to) = (t.div_euclid(MIN) * MIN - 600 * MIN, t);
        let ask = |tries| Ask { sym: "BTCUSDT-BINANCE".into(), tick: 0.01, kind: Hist::M1, from, to, at: t, tries };
        for (tries, cut, left) in [(3, (from, from + 60 * MIN), Some((from, from + 60 * MIN, 0))), (0, (0, i64::MAX), Some((from, to, 1))), (3, (0, i64::MAX), None)] {
            d.runs.push(ask(tries));
            tx.send(MdEvent::Cut { sym: "BTCUSDT-BINANCE".into(), kind: Hist::M1, from: cut.0, to: cut.1 }).unwrap();
            d.poll(&Settings::default());
            assert_eq!(d.queue.pop_front().map(|a| (a.from, a.to, a.tries)), left);
        }
        d.open("BTCUSDT-BINANCE", 0.01, "").live = true;
        d.end();
        assert!(d.free.is_some() && d.conn.is_none() && d.hubs["BTCUSDT-BINANCE"].live && !d.hubs["ES"].live && d.hubs["ES"].lost.is_some());
        d.queue.clear();
        d.conn = Some(Conn::Sim);
        d.hubs.get_mut("ES").unwrap().lost = Some((t - 40 * MIN, false));
        d.open("ES", 0.25, "");
        let mut w = Worker { dir: dir.clone(), files: HashMap::new(), depth: HashMap::new(), cov: HashMap::new(), saved: 0, tap: None };
        w.cover("ES").add(Hist::M1, 0, 0, t - 40 * MIN);
        let need = w.missing("ES", false, 3, t - DAY, i64::MAX);
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        d.rx = Some(rx);
        tx.send(trade(now())).unwrap();
        d.poll(&Settings::default());
        let a = d.queue.iter().find(|a| a.sym == "ES").expect("the last minutes");
        assert!(need.len() == 1 && need[0].1 <= t - 40 * MIN && need[0].2 > a.from && a.to >= t, "{need:?}");
        drop((d, w));
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn jobs_run_in_order_and_a_load_sees_earlier_records() {
        let dir = std::env::temp_dir().join(format!("af_worker_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut d = Data::new(&dir);
        let recs: Vec<Bar> = (0..300).map(|i| Bar::tick(i * 1_000_000_000, 100 + i % 7, 1, false)).collect();
        d.job(Job::Append { sym: "ES".into(), tick: 0.25, recs });
        d.job(Job::Load { key: 5, gen: 1, sym: "ES".into(), tick: 0.25, period: Period::Secs(60), opts: Opts::default(), from: i64::MIN, to: i64::MAX, daily: false, read: Reading::default(), legs: vec![], join: (false, false), ask: None });
        let t = std::time::Instant::now();
        let s = loop {
            assert!(t.elapsed() < Duration::from_secs(10));
            if let Some(Done::Loaded { key: 5, series, .. }) = d.poll(&Settings::default()).done.into_iter().next() { break series; }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!((s.len(), s.bars[0].vol), (5, 60));
        drop(d);
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
