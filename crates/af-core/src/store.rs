use crate::types::*;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 4] = b"AFT2";
const FULL: usize = 8192;
const HEAD: u64 = 24;

struct Blk {
    pos: u64,
    clen: u32,
    n: u32,
    t0: Nanos,
    t1: Nanos,
}

pub struct TickFile {
    pub path: PathBuf,
    pub sym: String,
    pub tick: f64,
    mul: f64,
    blk: Vec<Blk>,
    end: u64,
    tail: Vec<Bar>,
}

const MOST: usize = 1 << 16;
fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m)
}
fn var(b: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        b.push(v as u8 | 0x80);
        v >>= 7;
    }
    b.push(v as u8);
}
fn zz(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}
fn unvar(d: &[u8], i: &mut usize) -> Option<u64> {
    let (mut v, mut s) = (0u64, 0);
    loop {
        let b = *d.get(*i)?;
        *i += 1;
        v |= ((b & 0x7f) as u64) << s;
        if b & 0x80 == 0 { return Some(v); }
        s += 7;
        if s > 63 { return None; }
    }
}
fn unzz(v: u64) -> i64 {
    (v >> 1) as i64 ^ -((v & 1) as i64)
}

fn enc(recs: &[Bar]) -> Vec<u8> {
    let (mut b, mut t, mut p) = (Vec::with_capacity(recs.len() * 6), 0i64, 0i64);
    for r in recs {
        let us = r.ts.div_euclid(1000);
        let one = r.o == r.c && r.h == r.c && r.l == r.c && r.trades == 1 && r.bid_vol + r.ask_vol == r.vol && (r.bid_vol == 0 || r.ask_vol == 0);
        let near = r.near != [0; 2];
        b.push(one as u8 | ((r.bid_vol > 0) as u8) << 1 | (near as u8) << 2);
        var(&mut b, zz(us - t));
        var(&mut b, zz(r.c - p));
        (t, p) = (us, r.c);
        var(&mut b, r.vol);
        if !one {
            var(&mut b, zz(r.o - r.c));
            var(&mut b, zz(r.h - r.c));
            var(&mut b, zz(r.l - r.c));
            var(&mut b, r.bid_vol);
            var(&mut b, r.ask_vol);
            var(&mut b, r.trades as u64);
        }
        if near { for x in r.near { var(&mut b, zz(x as i64)); } }
    }
    b
}

fn dec(d: &[u8], n: usize, f: &mut dyn FnMut(Bar)) -> Option<()> {
    let (mut i, mut t, mut p) = (0usize, 0i64, 0i64);
    for _ in 0..n {
        let fl = *d.get(i)?;
        i += 1;
        t += unzz(unvar(d, &mut i)?);
        p += unzz(unvar(d, &mut i)?);
        let vol = unvar(d, &mut i)?;
        let mut b = if fl & 1 != 0 {
            let sell = fl & 2 != 0;
            Bar { ts: t * 1000, o: p, h: p, l: p, c: p, vol, bid_vol: if sell { vol } else { 0 }, ask_vol: if sell { 0 } else { vol }, trades: 1, near: [0; 2] }
        } else {
            let (o, h, l) = (p + unzz(unvar(d, &mut i)?), p + unzz(unvar(d, &mut i)?), p + unzz(unvar(d, &mut i)?));
            Bar { ts: t * 1000, o, h, l, c: p, vol, bid_vol: unvar(d, &mut i)?, ask_vol: unvar(d, &mut i)?, trades: unvar(d, &mut i)? as u32, near: [0; 2] }
        };
        if fl & 4 != 0 { for x in &mut b.near { *x = unzz(unvar(d, &mut i)?) as i16; } }
        f(b);
    }
    Some(())
}

pub fn file_stem(sym: &str) -> String {
    sym.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.#$ ".contains(c) { c } else { '_' }).collect()
}
pub fn intraday_path(dir: &Path, sym: &str) -> PathBuf {
    dir.join(format!("{}.aft", file_stem(sym)))
}
pub fn daily_path(dir: &Path, sym: &str) -> PathBuf {
    dir.join(format!("{}.afd", file_stem(sym)))
}
pub fn cover_path(dir: &Path, sym: &str) -> PathBuf {
    dir.join(format!("{}.afr", file_stem(sym)))
}
pub const LENT: &str = "Rithmic Test";
pub fn lent(dir: &Path) -> PathBuf {
    dir.join(LENT)
}
pub fn depth_path(dir: &Path, sym: &str, day: Nanos) -> PathBuf {
    let (y, m, d) = civil(day.div_euclid(DAY));
    dir.join("MarketDepth").join(format!("{}.{y:04}-{m:02}-{d:02}.afm", file_stem(sym)))
}

pub const DAY: Nanos = 86_400_000_000_000;

pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (m <= 2) as i64, m, (doy - (153 * mp + 2) / 5 + 1) as u32)
}
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let (era, m) = (y.div_euclid(400), m as i64);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

pub fn new_york_close(day: i64) -> i64 {
    let (y, ..) = civil(day);
    let sunday = |m: u32, n: i64| { let d = days_from_civil(y, m, 1); d + (3 - d).rem_euclid(7) + 7 * (n - 1) };
    day * 86_400 + if day >= sunday(3, 2) && day < sunday(11, 1) { 20 } else { 21 } * 3600
}

impl TickFile {
    pub fn open(dir: &Path, sym: &str, tick: f64) -> io::Result<TickFile> {
        fs::create_dir_all(dir)?;
        let path = intraday_path(dir, sym);
        if fs::metadata(&path).map_or(0, |m| m.len()) == 0 {
            fs::write(&path, head(sym, tick))?;
        }
        let mut f = Self::open_path(&path)?;
        f.fit(tick)?;
        Ok(f)
    }
    pub fn view(&mut self, tick: f64) {
        let r = tick / self.tick;
        self.mul = if r.is_finite() && r > 0.0 && (r - 1.0).abs() > 1e-6 { r } else { 1.0 };
    }
    pub fn fit(&mut self, tick: f64) -> io::Result<()> {
        self.view(tick);
        let r = 1.0 / self.mul;
        if r < 1.5 || (r - r.round()).abs() > 1e-6 * r { return Ok(()); }
        self.flush()?;
        let r = r.round() as i64;
        let tmp = self.path.with_extension("aft.tmp");
        let (mut src, mut out) = (File::open(&self.path)?, File::create(&tmp)?);
        let h = head(&self.sym, tick);
        out.write_all(&h)?;
        let (mut pos, mut blk) = (h.len() as u64, vec![]);
        for b in &self.blk {
            let mut v = Vec::with_capacity(MOST.min(b.n as usize));
            if self.block(&mut src, b, &mut |x| v.push(Bar { o: x.o * r, h: x.h * r, l: x.l * r, c: x.c * r, near: x.near.map(|n| (n as i64 * r) as i16), ..x })).is_err() { continue; }
            pos = write_blocks(&mut out, pos, &v, &mut blk)?;
        }
        out.sync_all()?;
        drop((src, out));
        fs::rename(&tmp, &self.path)?;
        (self.blk, self.end, self.tick, self.mul) = (blk, pos, tick, 1.0);
        Ok(())
    }

    pub fn open_path(path: &Path) -> io::Result<TickFile> {
        let mut f = File::open(path)?;
        let mut h = [0u8; 14];
        f.read_exact(&mut h)?;
        if &h[..4] != MAGIC { return Err(bad("not an .aft file")); }
        let tick = f64::from_le_bytes(h[4..12].try_into().unwrap());
        let mut s = vec![0u8; u16::from_le_bytes([h[12], h[13]]) as usize];
        f.read_exact(&mut s)?;
        let (len, mut pos) = (f.metadata()?.len(), 14 + s.len() as u64);
        let mut blk = vec![];
        let mut b = [0u8; HEAD as usize];
        while pos + HEAD <= len {
            f.seek(SeekFrom::Start(pos))?;
            f.read_exact(&mut b)?;
            let u = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
            let t = |o: usize| i64::from_le_bytes(b[o..o + 8].try_into().unwrap());
            if pos + HEAD + u(0) as u64 > len || u(4) == 0 { break; }
            blk.push(Blk { pos, clen: u(0), n: u(4), t0: t(8), t1: t(16) });
            pos += HEAD + u(0) as u64;
        }
        Ok(TickFile { path: path.into(), sym: String::from_utf8_lossy(&s).into_owned(), tick, mul: 1.0, blk, end: pos, tail: vec![] })
    }

    pub fn symbol_of(path: &Path) -> Option<String> {
        let (mut f, mut h) = (File::open(path).ok()?, [0u8; 14]);
        f.read_exact(&mut h).ok()?;
        if &h[..4] != MAGIC { return None; }
        let mut s = vec![0u8; u16::from_le_bytes([h[12], h[13]]) as usize];
        f.read_exact(&mut s).ok()?;
        String::from_utf8(s).ok()
    }

    pub fn first(&self) -> Option<Nanos> {
        self.blk.first().map(|b| b.t0).or(self.tail.first().map(|r| r.ts))
    }
    pub fn last(&self) -> Option<Nanos> {
        self.tail.last().map(|r| r.ts).or(self.blk.last().map(|b| b.t1))
    }
    pub fn count(&self) -> u64 {
        self.blk.iter().map(|b| b.n as u64).sum::<u64>() + self.tail.len() as u64
    }

    fn block(&self, f: &mut File, b: &Blk, out: &mut dyn FnMut(Bar)) -> io::Result<()> {
        if b.n as usize > MOST { return Err(bad("damaged .aft block")); }
        let mut z = vec![0u8; b.clen as usize];
        f.seek(SeekFrom::Start(b.pos + HEAD))?;
        f.read_exact(&mut z)?;
        let raw = zstd::bulk::decompress(&z, b.n as usize * 70)?;
        dec(&raw, b.n as usize, out).ok_or_else(|| bad("damaged .aft block"))
    }

    pub fn read(&self, from: Nanos, to: Nanos, f: &mut dyn FnMut(&Bar)) -> io::Result<()> {
        let m = 1.0 / self.mul;
        let f = &mut |r: &Bar| if m == 1.0 { f(r) } else { f(&scaled(r, m)) };
        let mut file = File::open(&self.path)?;
        let s = self.blk.partition_point(|b| b.t1 < from);
        for b in self.blk[s..].iter().take_while(|b| b.t0 < to) {
            let mut v = Vec::with_capacity(MOST.min(b.n as usize));
            if let Err(e) = self.block(&mut file, b, &mut |r| v.push(r)) { if e.kind() == io::ErrorKind::UnexpectedEof { return Err(e); } continue; }
            v.iter().filter(|r| r.ts >= from && r.ts < to).for_each(&mut *f);
        }
        for r in self.tail.iter().filter(|r| r.ts >= from && r.ts < to) { f(r); }
        Ok(())
    }

    pub fn push(&mut self, r: Bar) -> io::Result<()> {
        if self.last().is_some_and(|t| r.ts < t) { return Ok(()); }
        self.tail.push(if self.mul == 1.0 { r } else { scaled(&r, self.mul) });
        if self.tail.len() >= FULL { self.flush() } else { Ok(()) }
    }

    pub fn flush(&mut self) -> io::Result<()> {
        if self.tail.is_empty() { return Ok(()); }
        if self.blk.last().is_some_and(|b| (b.n as usize) < FULL / 2) {
            let b = self.blk.last().unwrap();
            let (mut v, pos) = (Vec::with_capacity(b.n as usize + self.tail.len()), b.pos);
            if self.block(&mut File::open(&self.path)?, b, &mut |r| v.push(r)).is_ok() {
                v.append(&mut self.tail);
                self.tail = v;
                self.end = pos;
                self.blk.pop();
            }
        }
        let mut f = OpenOptions::new().write(true).open(&self.path)?;
        f.seek(SeekFrom::Start(self.end))?;
        let n = self.blk.len();
        match write_blocks(&mut f, self.end, &self.tail, &mut self.blk) {
            Ok(p) => { self.end = p; self.tail.clear(); f.set_len(p) }
            Err(e) => { self.blk.truncate(n); Err(e) }
        }
    }

    pub fn replace(&mut self, from: Nanos, to: Nanos, recs: &[Bar]) -> io::Result<()> {
        self.flush()?;
        if recs.is_empty() && self.blk.iter().all(|b| b.t1 < from || b.t0 >= to) { return Ok(()); }
        let other: Vec<Bar>;
        let recs = if self.mul == 1.0 { recs } else { other = recs.iter().map(|r| scaled(r, self.mul)).collect(); &other };
        let tmp = self.path.with_extension("aft.tmp");
        let mut src = File::open(&self.path)?;
        let mut out = File::create(&tmp)?;
        let start = self.blk.first().map_or(self.end, |b| b.pos);
        let mut head = vec![0u8; start as usize];
        src.read_exact(&mut head)?;
        out.write_all(&head)?;
        let (mut pos, mut blk, mut pend, mut done) = (start, vec![], Vec::<Bar>::new(), false);
        for b in &self.blk {
            if b.t1 < from || b.t0 >= to {
                if b.t0 >= to && !done { pend.extend_from_slice(recs); done = true; }
                pos = write_blocks(&mut out, pos, &std::mem::take(&mut pend), &mut blk)?;
                let mut raw = vec![0u8; (HEAD + b.clen as u64) as usize];
                src.seek(SeekFrom::Start(b.pos))?;
                src.read_exact(&mut raw)?;
                out.write_all(&raw)?;
                blk.push(Blk { pos, ..*b });
                pos += raw.len() as u64;
            } else {
                let mut v = vec![];
                if let Err(e) = self.block(&mut src, b, &mut |r| v.push(r)) { if e.kind() == io::ErrorKind::UnexpectedEof { return Err(e); } v.clear(); }
                let (a, c) = (v.partition_point(|r| r.ts < from), v.partition_point(|r| r.ts < to));
                pend.extend_from_slice(&v[..a]);
                if !done && (c < v.len() || b.t1 >= to) { pend.extend_from_slice(recs); done = true; }
                pend.extend_from_slice(&v[c..]);
            }
        }
        if !done { pend.extend_from_slice(recs); }
        pos = write_blocks(&mut out, pos, &pend, &mut blk)?;
        out.sync_all()?;
        drop((src, out));
        fs::rename(&tmp, &self.path)?;
        (self.blk, self.end) = (blk, pos);
        Ok(())
    }
}

fn head(sym: &str, tick: f64) -> Vec<u8> {
    let mut h = MAGIC.to_vec();
    h.extend(tick.to_le_bytes());
    h.extend((sym.len() as u16).to_le_bytes());
    h.extend(sym.as_bytes());
    h
}
fn scaled(r: &Bar, m: f64) -> Bar {
    let p = |x: Ticks| (x as f64 * m).round() as Ticks;
    Bar { o: p(r.o), h: p(r.h), l: p(r.l), c: p(r.c), ..r.clone() }
}
fn write_blocks(f: &mut File, mut pos: u64, recs: &[Bar], blk: &mut Vec<Blk>) -> io::Result<u64> {
    for c in recs.chunks(FULL) {
        let z = zstd::bulk::compress(&enc(c), 3)?;
        let (t0, t1) = (c[0].ts, c[c.len() - 1].ts);
        let mut b = Vec::with_capacity(z.len() + HEAD as usize);
        b.extend((z.len() as u32).to_le_bytes());
        b.extend((c.len() as u32).to_le_bytes());
        b.extend(t0.to_le_bytes());
        b.extend(t1.to_le_bytes());
        b.extend(&z);
        f.write_all(&b)?;
        blk.push(Blk { pos, clen: z.len() as u32, n: c.len() as u32, t0, t1 });
        pos += b.len() as u64;
    }
    Ok(pos)
}

impl Drop for TickFile {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}


pub fn daily_text(bars: &[Bar], tick: f64) -> String {
    let mut s = String::from("Date, Open, High, Low, Close, Volume, OpenInterest\n");
    for b in bars {
        let (y, m, d) = civil(b.ts.div_euclid(DAY));
        let p = |t: Ticks| format!("{:.12e}", t as f64 * tick).parse::<f64>().unwrap_or(0.0);
        s += &format!("{y:04}-{m:02}-{d:02}, {}, {}, {}, {}, {}, {}\n", p(b.o), p(b.h), p(b.l), p(b.c), b.vol, b.trades);
    }
    s
}

pub fn daily_parse(t: &str, tick: f64) -> Vec<Bar> {
    let mut v: Vec<Bar> = t
        .lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.split(',').map(str::trim).collect();
            let mut d = p.first()?.split(['-', '/']);
            let (y, m, dd) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
            if !(1..=12).contains(&m) || !(1..=31).contains(&dd) { return None; }
            let n = |i: usize| p.get(i).and_then(|x| x.parse::<f64>().ok());
            let x = |i: usize| n(i).map(|v| (v / tick).round() as Ticks);
            Some(Bar { ts: days_from_civil(y, m, dd) * DAY, o: x(1)?, h: x(2)?, l: x(3)?, c: x(4)?, vol: n(5).unwrap_or(0.0) as u64, bid_vol: 0, ask_vol: 0, trades: n(6).unwrap_or(0.0) as u32, near: [0; 2] })
        })
        .collect();
    v.sort_by_key(|b| b.ts);
    v.dedup_by_key(|b| b.ts);
    v
}

pub fn daily_load(dir: &Path, sym: &str, tick: f64) -> Vec<Bar> {
    fs::read_to_string(daily_path(dir, sym)).map(|t| daily_parse(&t, tick)).unwrap_or_default()
}

pub fn daily_merge(dir: &Path, sym: &str, tick: f64, new: &[Bar]) -> io::Result<Vec<Bar>> {
    let mut m: std::collections::BTreeMap<Nanos, Bar> = daily_load(dir, sym, tick).into_iter().map(|b| (b.ts, b)).collect();
    m.extend(new.iter().map(|b| { let ts = b.ts.div_euclid(DAY) * DAY; (ts, Bar { ts, ..b.clone() }) }));
    let v: Vec<Bar> = m.into_values().collect();
    fs::create_dir_all(dir)?;
    daily_save(dir, sym, tick, &v)?;
    Ok(v)
}
pub fn daily_save(dir: &Path, sym: &str, tick: f64, v: &[Bar]) -> io::Result<()> {
    write_whole(&daily_path(dir, sym), daily_text(v, tick).as_bytes())
}
pub fn write_whole(p: &Path, b: &[u8]) -> io::Result<()> {
    let mut tmp = p.as_os_str().to_owned();
    tmp.push(".tmp");
    let mut f = File::create(&tmp)?;
    f.write_all(b)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("af_store_{n}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }
    fn ticks(a: i64, n: i64) -> Vec<Bar> {
        (a..a + n).map(|i| Bar::tick(i * 1_000_000, 20_000 + (i * 7919) % 13 - 6, 1 + (i % 5) as u32, i % 3 == 0)).collect()
    }
    fn all(f: &TickFile) -> Vec<Bar> {
        let mut v = vec![];
        f.read(i64::MIN, i64::MAX, &mut |r| v.push(r.clone())).unwrap();
        v
    }

    #[test]
    fn append_reopen_and_time_range() {
        let d = dir("append");
        let want = ticks(0, 20_000);
        {
            let mut f = TickFile::open(&d, "ESH7-CME", 0.25).unwrap();
            for (i, r) in want.iter().enumerate() {
                f.push(r.clone()).unwrap();
                if i % 700 == 0 { f.flush().unwrap(); }
            }
        }
        let f = TickFile::open(&d, "ESH7-CME", 0.25).unwrap();
        assert_eq!((f.sym.as_str(), f.tick, f.count()), ("ESH7-CME", 0.25, 20_000));
        assert!(f.blk.len() <= 6, "small blocks were joined: {}", f.blk.len());
        assert_eq!(all(&f), want);
        let mut v = vec![];
        f.read(5_000_000_000, 5_003_000_000, &mut |r| v.push(r.clone())).unwrap();
        assert_eq!(v, want[5000..5003]);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_quote_of_a_trade_is_kept() {
        let d = dir("quote");
        let v = vec![Bar::tick(1000, 100, 3, true).quoted(100, 103), Bar::tick(2000, 101, 1, false), Bar { h: 104, trades: 5, ..Bar::tick(3000, 102, 9, false) }.quoted(99, 102), Bar::tick(4000, 90, 1, false).quoted(95, 96)];
        { let mut f = TickFile::open(&d, "Q", 0.25).unwrap(); for r in &v { f.push(r.clone()).unwrap(); } }
        let f = TickFile::open(&d, "Q", 0.25).unwrap();
        assert_eq!((all(&f), all(&f).iter().map(|r| r.near).collect::<Vec<_>>()), (v, vec![[0, 3], [0, 0], [3, 0], [-5, 6]]));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn replace_inserts_older_data_and_swaps_a_range() {
        let d = dir("replace");
        let mut f = TickFile::open(&d, "ES", 0.25).unwrap();
        let want = ticks(0, 30_000);
        for r in &want[10_000..] { f.push(r.clone()).unwrap(); }
        f.replace(i64::MIN, want[10_000].ts, &want[..10_000]).unwrap();
        assert_eq!(all(&f), want);
        let bar = Bar { ts: want[12_000].ts, o: 5, h: 9, l: -3, c: 4, vol: 100, bid_vol: 40, ask_vol: 55, trades: 17, near: [0; 2] };
        f.replace(want[12_000].ts, want[29_000].ts, std::slice::from_ref(&bar)).unwrap();
        let got = all(&f);
        assert_eq!(got.len(), 12_000 + 1 + 1000);
        assert_eq!(got[12_000], bar);
        assert_eq!(got[12_001], want[29_000]);
        f.replace(i64::MIN, i64::MAX, &[]).unwrap();
        assert_eq!(f.count(), 0);
        f.push(want[0].clone()).unwrap();
        assert_eq!(all(&f), want[..1]);
        drop(f);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn torn_tail_is_cut_and_foreign_file_refused() {
        let d = dir("torn");
        {
            let mut f = TickFile::open(&d, "ES", 0.25).unwrap();
            for r in ticks(0, 10_000) { f.push(r).unwrap(); }
        }
        let p = intraday_path(&d, "ES");
        let len = fs::metadata(&p).unwrap().len();
        OpenOptions::new().write(true).open(&p).unwrap().set_len(len - 3).unwrap();
        let f = TickFile::open(&d, "ES", 0.25).unwrap();
        assert_eq!(f.count(), FULL as u64);
        fs::write(d.join("X.aft"), b"SCID0000000000000000").unwrap();
        assert!(TickFile::open(&d, "X", 0.25).is_err());
        drop(f);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_damaged_block_loses_only_itself_and_reading_never_cuts() {
        let d = dir("hole");
        let want = ticks(0, 20_000);
        {
            let mut f = TickFile::open(&d, "ES", 0.25).unwrap();
            for r in &want { f.push(r.clone()).unwrap(); }
        }
        let p = intraday_path(&d, "ES");
        let at = TickFile::open_path(&p).unwrap().blk[1].pos;
        let mut raw = fs::read(&p).unwrap();
        raw[(at + HEAD) as usize..(at + HEAD) as usize + 40].fill(0);
        raw.extend([9; 10]);
        fs::write(&p, &raw).unwrap();
        let mut f = TickFile::open(&d, "ES", 0.25).unwrap();
        assert_eq!((all(&f).len(), fs::metadata(&p).unwrap().len()), (20_000 - FULL, raw.len() as u64));
        f.push(ticks(20_000, 1)[0].clone()).unwrap();
        f.flush().unwrap();
        assert_eq!(all(&TickFile::open_path(&p).unwrap()).len(), 20_001 - FULL);
        f.replace(want[9000].ts, want[9001].ts, &want[9000..9001]).unwrap();
        assert_eq!(all(&f).len(), 20_002 - FULL);
        drop(f);
        let f = TickFile::open_path(&p).unwrap();
        let (at, n) = (f.blk[0].pos as usize, f.blk[0].n as usize);
        drop(f);
        let mut raw = fs::read(&p).unwrap();
        raw[at + 4..at + 8].fill(255);
        fs::write(&p, &raw).unwrap();
        assert_eq!(all(&TickFile::open_path(&p).unwrap()).len(), 20_002 - FULL - n);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn another_tick_size_does_not_mix_prices() {
        let d = dir("tick");
        let want = ticks(0, 9000);
        { let mut f = TickFile::open(&d, "X", 0.1).unwrap(); for r in &want { f.push(r.clone()).unwrap(); } }
        let mut f = TickFile::open(&d, "X", 0.01).unwrap();
        assert_eq!((f.tick, f.count(), all(&f)[7].c), (0.01, 9000, want[7].c * 10));
        f.fit(0.1).unwrap();
        assert_eq!((f.tick, all(&f)), (0.01, want));
        f.push(ticks(9000, 1)[0].clone()).unwrap();
        f.replace(5_000_000, 6_000_000, &ticks(5, 1)).unwrap();
        assert_eq!(all(&f), ticks(0, 9001));
        drop(f);
        assert_eq!(all(&TickFile::open(&d, "X", 0.01).unwrap())[9000].c, ticks(9000, 1)[0].c * 10);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn new_york_closes_an_hour_earlier_in_summer() {
        let h = |y, m, d| { let x = days_from_civil(y, m, d); (new_york_close(x) - x * 86_400) / 3600 };
        assert_eq!([h(2026, 12, 24), h(2026, 3, 7), h(2026, 3, 8), h(2026, 7, 1), h(2026, 10, 31), h(2026, 11, 1)], [21, 21, 20, 20, 20, 21]);
    }

    #[test]
    fn tiny_prices_keep_their_digits() {
        let b = [Bar { ts: DAY, o: 12_345, h: 12_999, l: 12_001, c: 12_346, vol: 1, bid_vol: 0, ask_vol: 0, trades: 0, near: [0; 2] }];
        assert_eq!(daily_parse(&daily_text(&b, 1e-10), 1e-10)[0].c, 12_346);
        assert!(daily_text(&[Bar { o: 23_457, ..b[0].clone() }], 0.1).contains(", 2345.7,"));
    }

    #[test]
    fn daily_text_round_trip_and_merge() {
        let d = dir("daily");
        let b = |day: i64, c: i64| Bar { ts: day * DAY, o: c - 1, h: c + 4, l: c - 4, c, vol: 10, bid_vol: 0, ask_vol: 0, trades: 7, near: [0; 2] };
        daily_merge(&d, "ESH7-CME", 0.25, &[b(20_000, 100), b(20_001, 101)]).unwrap();
        let v = daily_merge(&d, "ESH7-CME", 0.25, &[b(20_001, 150), b(20_002, 160)]).unwrap();
        assert_eq!(v.iter().map(|x| x.c).collect::<Vec<_>>(), [100, 150, 160]);
        assert_eq!(daily_load(&d, "ESH7-CME", 0.25), v);
        let hand = daily_parse("2024/2/29, 1.25, 2, 1, 1.5, 9\nrubbish\n", 0.25);
        assert_eq!((hand.len(), hand[0].o, hand[0].vol, civil(hand[0].ts / DAY)), (1, 5, 9, (2024, 2, 29)));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn names_stay_in_the_folder() {
        assert_eq!(file_stem("..\\a/b:c?"), "..\\a/b:c?".replace(['\\', '/', ':', '?'], "_"));
        assert!(depth_path(Path::new("D"), "ESH7-CME", 1_797_897_600 * 1_000_000_000).ends_with("MarketDepth/ESH7-CME.2026-12-22.afm"));
    }
}
