use crate::data::{curve, now, MIN};
use af_core::*;
use af_core::aft::AftReader;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

const DAY: i64 = 86_400_000_000_000;

struct Times { n: u64, steps: [u32; 400], most: f32 }
impl Times {
    const NEW: Times = Times { n: 0, steps: [0; 400], most: 0.0 };
    fn add(&mut self, ms: f32) {
        self.n += 1;
        self.steps[((ms * 2.0) as usize).min(399)] += 1;
        self.most = self.most.max(ms);
    }
    fn part(&self, p: f64) -> f32 {
        let (want, mut sum) = ((self.n as f64 * p).ceil() as u64, 0u64);
        self.steps.iter().position(|c| { sum += *c as u64; sum >= want }).map_or(0.0, |k| (k + 1) as f32 / 2.0)
    }
}
struct Meter { work: Times, gap: Times, late: u32, last: Option<Instant>, parts: Vec<(&'static str, f32)>, slow: Vec<(&'static str, f32)>, got: HashMap<String, (u64, u64)> }
impl Meter {
    fn new() -> Meter { Meter { work: Times::NEW, gap: Times::NEW, late: 0, last: None, parts: vec![], slow: vec![], got: HashMap::new() } }
}
static METER: Mutex<Option<Meter>> = Mutex::new(None);


pub fn round(t: Instant) {
    let mut m = METER.lock().unwrap();
    let Some(m) = m.as_mut() else { return };
    if let Some(l) = m.last.replace(t) {
        let ms = (t - l).as_secs_f32() * 1000.0;
        m.gap.add(ms);
        m.late += (ms > 33.4) as u32;
    }
    let ms = t.elapsed().as_secs_f32() * 1000.0;
    let parts = std::mem::take(&mut m.parts);
    if ms > m.work.most { m.slow = parts; }
    m.work.add(ms);
}
pub fn part(name: &'static str, t: &mut Instant) {
    if let Some(m) = METER.lock().unwrap().as_mut() { m.parts.push((name, t.elapsed().as_secs_f32() * 1000.0)); }
    *t = Instant::now();
}
pub fn memory(charts: &HashMap<u32, crate::chart::Chart>) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    if METER.lock().unwrap().is_none() { return; }
    let mut l = LAST.lock().unwrap();
    if l.is_some_and(|t| t.elapsed().as_secs() < 10) { return; }
    *l = Some(Instant::now());
    let mb = |x: usize| x as f64 / 1048576.0;
    let (mut s, mut d, mut own, mut deep, mut v, mut put) = ([0; 3], [0; 4], 0, 0, vec![], (0, 0));
    for c in charts.values() {
        for x in [Some(&c.s), c.base.as_ref()].into_iter().flatten() { for (a, b) in s.iter_mut().zip(x.memory()) { *a += b; } }
        deep += c.s.opts.full as usize;
        put = (put.0 + c.rests as usize, put.1 + c.put_away().unwrap_or(0));
        for q in &c.studies {
            let m = q.inst.as_ref().map_or([(0, 0); 4], |x| x.memory());
            let o = q.out.arr.values().map(|a| a.capacity() * 8).sum::<usize>();
            for (a, b) in d.iter_mut().zip(m) { *a += b.1; }
            own += o;
            v.push((m.iter().map(|b| b.1).sum::<usize>() + o, q.ms, c.s.len(), format!("{}\tchart {}\t{:.0} ms for all bars{}", q.def.id, c.num, q.full_ms, if q.can_rest() { "" } else { ", never rests" })));
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0));
    let mut t = format!("MB: bars {:.0}, volume at price {:.0} ({deep} of {} charts), inner {:.0} | indicators: bars {:.0}, values {:.0}, colours {:.0}, scratch {:.0}, program's own {:.0} | {} charts rest, {:.1} MB put away, {} rest in part\n", mb(s[0]), mb(s[1]), charts.len(), mb(s[2]), mb(d[0]), mb(d[1]), mb(d[2]), mb(d[3]), mb(own), put.0, mb(put.1), charts.values().filter(|c| c.dozes).count());
    for (m, ms, n, id) in &v { let _ = writeln!(t, "{:.2} MB\t{ms:.2} ms\t{n} bars\t{id}", mb(*m)); }
    let _ = std::fs::write("mem.txt", t);
}
pub fn took(sym: &str, recs: &[Bar]) {
    let mut m = METER.lock().unwrap();
    let Some(m) = m.as_mut() else { return };
    let e = m.got.entry(sym.into()).or_default();
    *e = (e.0 + recs.iter().map(|r| r.trades as u64).sum::<u64>(), e.1 + recs.iter().map(|r| r.vol).sum::<u64>());
}

struct Tape { r: std::iter::Peekable<AftReader>, path: std::path::PathBuf, book: [BTreeMap<Ticks, u32>; 2], t0: Nanos, bbo: (Ticks, u32, Ticks, u32) }
fn time(e: &MdEvent) -> Option<Nanos> {
    match e { MdEvent::Depth(d) => Some(d.ts), MdEvent::Trade(t) => Some(t.ts), _ => None }
}
impl Tape {
    fn open(path: &std::path::Path, skip: i64) -> Option<Tape> {
        let mut t = Tape { r: AftReader::open(path).ok()?.peekable(), path: path.into(), book: Default::default(), t0: 0, bbo: Default::default() };
        while t.r.peek().is_some_and(|e| time(e).is_none()) { t.r.next(); }
        t.t0 = time(t.r.peek()?)? + skip;
        let to = t.t0;
        while t.next(to).is_some() {}
        t.r.peek()?;
        Some(t)
    }
    fn next(&mut self, to: Nanos) -> Option<MdEvent> {
        loop {
            match self.r.peek() { Some(e) if time(e).is_none() => { self.r.next(); } Some(e) if time(e) <= Some(to) => break, _ => return None }
        }
        let e = self.r.next()?;
        if let MdEvent::Depth(d) = &e {
            let b = &mut self.book[(d.side == Side::Sell) as usize];
            if d.qty == 0 { b.remove(&d.px); } else { b.insert(d.px, d.qty); }
        }
        Some(e)
    }
    fn best(&self) -> (Ticks, u32, Ticks, u32) {
        let (b, a) = (self.book[0].last_key_value(), self.book[1].first_key_value());
        (b.map_or(0, |b| *b.0), b.map_or(0, |b| *b.1), a.map_or(0, |a| *a.0), a.map_or(0, |a| *a.1))
    }
}

type Subs = Arc<Mutex<Vec<(String, usize, bool)>>>;
pub struct Play { tx: UnboundedSender<MdEvent>, rx: Option<UnboundedReceiver<MdEvent>>, subs: Subs, known: Vec<String>, at: Vec<Ticks> }
impl Play {
    pub fn new() -> Option<Play> {
        let v = std::env::var("AF_PLAY").ok()?;
        let mut p = v.split(';');
        let (dir, speed, skip) = (p.next()?.to_string(), p.next().and_then(|x| x.parse::<f64>().ok()).unwrap_or(1.0), p.next().and_then(|x| x.parse::<i64>().ok()).unwrap_or(0));
        let mut files: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "afm")).collect();
        files.sort();
        let tapes: Vec<Tape> = files.iter().filter_map(|f| Tape::open(f, skip * 1_000_000_000)).collect();
        if tapes.is_empty() { return None; }
        let at = tapes.iter().map(|t| t.best().0).collect();
        let (tx, rx) = unbounded_channel();
        let subs = Subs::default();
        let (out, who) = (tx.clone(), subs.clone());
        *METER.lock().unwrap() = Some(Meter::new());
        std::thread::Builder::new().name("play".into()).spawn(move || run(tapes, speed, skip, out, who)).ok()?;
        Some(Play { tx, rx: Some(rx), subs, known: vec![], at })
    }
}
pub fn watch() {
    if std::env::var_os("AF_METER").is_none() || METER.lock().unwrap().is_some() { return; }
    *METER.lock().unwrap() = Some(Meter::new());
    let _ = std::thread::Builder::new().name("meter".into()).spawn(|| { let (tx, _rx) = unbounded_channel(); run(vec![], 1.0, 0, tx, Subs::default()) });
}
fn run(mut tapes: Vec<Tape>, speed: f64, skip: i64, out: UnboundedSender<MdEvent>, who: Subs) {
    let begun = Instant::now();
    let mut wall = vec![now(); tapes.len()];
    let mut sent: BTreeMap<String, (u64, u64, Nanos)> = BTreeMap::new();
    let (mut told, mut events) = (Instant::now(), 0u64);
    loop {
        std::thread::sleep(std::time::Duration::from_millis(4));
        let new: Vec<(String, usize)> = who.lock().unwrap().iter_mut().filter_map(|s| (!std::mem::replace(&mut s.2, true)).then(|| (s.0.clone(), s.1))).collect();
        let t = now();
        for (sym, k) in new {
            for (n, side) in [Side::Buy, Side::Sell].into_iter().enumerate() {
                for (px, qty) in &tapes[k].book[n] { let _ = out.send(MdEvent::Depth(DepthUpdate { sym: sym.clone(), ts: t, side, px: *px, qty: *qty })); }
            }
            let _ = out.send(MdEvent::DepthSnapshotEnd(sym.clone()));
            let (bid, bid_qty, ask, ask_qty) = tapes[k].best();
            let _ = out.send(MdEvent::Bbo(Bbo { sym, ts: t, bid, bid_qty, ask, ask_qty }));
        }
        let subs = who.lock().unwrap().clone();
        for (k, tape) in tapes.iter_mut().enumerate() {
            let to = tape.t0 + ((t - wall[k]) as f64 * speed) as i64;
            while let Some(e) = tape.next(to) {
                let ts = wall[k] + ((time(&e).unwrap() - tape.t0) as f64 / speed) as i64;
                let best = tape.best();
                let moved = std::mem::replace(&mut tape.bbo, best) != best && best.0 > 0 && best.2 > best.0;
                for (sym, _, _) in subs.iter().filter(|s| s.1 == k) {
                    let mut e = e.clone();
                    match &mut e { MdEvent::Depth(d) => { d.sym.clone_from(sym); d.ts = ts; } MdEvent::Trade(x) => { x.sym.clone_from(sym); x.ts = ts; let s = sent.entry(sym.clone()).or_insert((0, 0, ts)); *s = (s.0 + 1, s.1 + x.qty as u64, s.2); } _ => {} }
                    let _ = out.send(e);
                    events += 1;
                    if moved { let _ = out.send(MdEvent::Bbo(Bbo { sym: sym.clone(), ts, bid: best.0, bid_qty: best.1, ask: best.2, ask_qty: best.3 })); events += 1; }
                }
            }
            if tape.r.peek().is_none() { if let Some(x) = Tape::open(&tape.path.clone(), skip * 1_000_000_000) { (*tape, wall[k]) = (x, now()); } }
        }
        if told.elapsed().as_secs() < 10 { continue; }
        told = Instant::now();
        let mut m = METER.lock().unwrap();
        let Some(m) = m.as_mut() else { continue };
        let mut o = String::new();
        let (w, g) = (std::mem::replace(&mut m.work, Times::NEW), std::mem::replace(&mut m.gap, Times::NEW));
        let (a, b) = (sent.values().fold((0, 0), |a, x| (a.0 + x.0, a.1 + x.1)), m.got.iter().filter(|x| sent.contains_key(x.0)).fold((0, 0), |a, x| (a.0 + x.1.0, a.1 + x.1.1)));
        let _ = writeln!(o, "{:>6} s | {} symbols | messages {events} | trades sent {} took {} | volume sent {} took {} | pictures {} | round ms 50% {:.1} 99% {:.1} most {:.1} | between ms 50% {:.1} 99% {:.1} most {:.1} | over 33 ms {} | longest {}",
            begun.elapsed().as_secs(), subs.len(), a.0, b.0, a.1, b.1, g.n, w.part(0.5), w.part(0.99), w.most, g.part(0.5), g.part(0.99), g.most, std::mem::take(&mut m.late), std::mem::take(&mut m.slow).iter().filter(|x| x.1 >= 0.5).map(|x| format!("{} {:.1}", x.0, x.1)).collect::<Vec<_>>().join(", "));
        let _ = std::fs::OpenOptions::new().create(true).append(true).open("play.txt").and_then(|mut f| std::io::Write::write_all(&mut f, o.as_bytes()));
        let _ = std::fs::write("play-sent.txt", sent.iter().map(|(s, x)| format!("{s} {} {} {}\n", x.0, x.1, x.2)).collect::<String>());
        if out.is_closed() { return; }
    }
}
impl MarketDataFeed for Play {
    fn subscribe(&mut self, sym: &SymbolId, _: bool) -> Result<(), FeedError> {
        let mut s = self.subs.lock().unwrap();
        if s.iter().any(|x| x.0 == *sym) { return Ok(()); }
        let k = self.known.iter().position(|x| x == sym).unwrap_or_else(|| { self.known.push(sym.clone()); self.known.len() - 1 });
        s.push((sym.clone(), k % self.at.len(), false));
        Ok(())
    }
    fn unsubscribe(&mut self, sym: &SymbolId) -> Result<(), FeedError> {
        self.subs.lock().unwrap().retain(|s| s.0 != *sym);
        Ok(())
    }
    fn request_history(&mut self, sym: &SymbolId, kind: Hist, from: Nanos, _: Nanos) -> Result<(), FeedError> {
        let k = self.known.iter().position(|x| x == sym).unwrap_or(0) % self.at.len();
        let (end, seed) = (now() / MIN, k as u64 + 1);
        let by = self.at[k] - curve(seed, end);
        let bar = |m: i64, n: i64| { let (o, c) = (curve(seed, m) + by, curve(seed, m + n) + by); let vol = 300 + (m % 700) as u64 * n as u64; Bar { ts: m * MIN, o, h: o.max(c) + 2, l: o.min(c) - 2, c, vol, bid_vol: vol / 2, ask_vol: vol - vol / 2, trades: 100, near: [0; 2] } };
        let bars = match kind { Hist::D1 => (from / DAY..end / 1440).map(|d| bar(d * 1440, 1440)).collect(), Hist::M1 => (from / MIN..end).map(|m| bar(m, 1)).collect(), Hist::Ticks => vec![] };
        let _ = self.tx.send(MdEvent::History { sym: sym.clone(), kind, bars, last: true });
        Ok(())
    }
    fn events(&mut self) -> Option<UnboundedReceiver<MdEvent>> { self.rx.take() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_part_of_the_rounds_and_the_longest() {
        let mut t = Times::NEW;
        for k in 0..100 { t.add(if k < 98 { 5.2 } else { 40.0 }); }
        assert_eq!((t.part(0.5), t.part(0.98), t.part(0.99), t.most), (5.5, 5.5, 40.5, 40.0));
    }
    #[test]
    #[ignore = "only for looking at recordings"]
    fn when_the_recordings_are_busy() {
        for f in std::fs::read_dir(std::env::var("AF_TAPE").unwrap()).unwrap().flatten() {
            let (mut m, mut t0) = (BTreeMap::<i64, (u32, u32)>::new(), 0);
            for e in AftReader::open(&f.path()).unwrap() { if let Some(t) = time(&e) { if t0 == 0 { t0 = t; } let x = m.entry((t - t0) / (600 * 1_000_000_000)).or_default(); x.0 += 1; x.1 += matches!(e, MdEvent::Trade(_)) as u32; } }
            println!("{:?} from {} s of the day: {:?}", f.file_name(), t0 / 1_000_000_000 % 86_400, m.iter().map(|x| (x.0 * 600, x.1.0, x.1.1)).collect::<Vec<_>>());
        }
    }
    #[test]
    #[ignore = "after a load test"]
    fn no_trade_was_lost() {
        let dir = std::path::PathBuf::from(std::env::var("AF_PLAYED").unwrap());
        let mut bad = vec![];
        for l in std::fs::read_to_string(dir.join("play-sent.txt")).unwrap().lines() {
            let p: Vec<&str> = l.split(' ').collect();
            let f = store::TickFile::open_path(&store::intraday_path(&dir.join("Data"), p[0])).unwrap();
            let (mut n, mut v) = (0u64, 0u64);
            f.read(p[3].parse().unwrap(), i64::MAX, &mut |b| if b.trades <= 1 { n += 1; v += b.vol; }).unwrap();
            println!("{} sent {} volume {} | file {n} volume {v}", p[0], p[1], p[2]);
            if v.to_string() != p[2] { bad.push(p[0].to_string()); }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }
}
