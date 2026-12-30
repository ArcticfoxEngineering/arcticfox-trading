use crate::types::*;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

pub const VERSION: u16 = 2;
const GROWS: u16 = 1;
const MAGIC: &[u8; 4] = b"AFT1";
const BLOCK_RAW: usize = 64 * 1024;
const BLOCK_MOST: usize = 256 << 20;
const PACKED: u32 = 1 << 31;
const PACK_EVENTS: usize = 1 << 18;

#[derive(Debug, thiserror::Error)]
pub enum AftError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("not an .afm file")]
    BadMagic,
    #[error("damaged data, the file stays as it is")]
    Damaged,
    #[error("file version {0} is newer than this build ({VERSION})")]
    TooNew(u16),
}

fn put_var(b: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        b.push(v as u8 | 0x80);
        v >>= 7;
    }
    b.push(v as u8);
}
fn zz(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}
fn unzz(v: u64) -> i64 {
    (v >> 1) as i64 ^ -((v & 1) as i64)
}

struct Cur<'a>(&'a [u8]);
impl Cur<'_> {
    fn u8(&mut self) -> Option<u8> {
        let (&b, r) = self.0.split_first()?;
        self.0 = r;
        Some(b)
    }
    fn var(&mut self) -> Option<u64> {
        let (mut v, mut s) = (0u64, 0);
        loop {
            let b = self.u8()?;
            v |= ((b & 0x7f) as u64) << s;
            if b & 0x80 == 0 {
                return Some(v);
            }
            s += 7;
            if s > 63 {
                return None;
            }
        }
    }
    fn i64(&mut self) -> Option<i64> {
        let (a, r) = self.0.split_first_chunk::<8>()?;
        self.0 = r;
        Some(i64::from_le_bytes(*a))
    }
}

pub struct AftWriter {
    f: File,
    raw: Vec<u8>,
    base: Option<i64>,
    last: i64,
    mul: f64,
}
fn scaled(e: &MdEvent, m: f64) -> MdEvent {
    let (p, mut e) = (|x: &mut Ticks| *x = (*x as f64 * m).round() as Ticks, e.clone());
    match &mut e {
        MdEvent::Trade(t) => p(&mut t.px),
        MdEvent::Bbo(b) => { p(&mut b.bid); p(&mut b.ask); }
        MdEvent::Depth(d) => p(&mut d.px),
        MdEvent::Hidden(h) => p(&mut h.px),
        _ => {}
    }
    e
}

fn whole_blocks(path: &Path) -> Result<(f64, Option<u64>), AftError> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let mut h = [0u8; 16];
    f.read_exact(&mut h)?;
    if &h[..4] != MAGIC { return Err(AftError::BadMagic); }
    let mut pos = 16 + u16::from_le_bytes([h[14], h[15]]) as u64;
    let mut n = [0u8; 4];
    while pos + 8 <= len {
        f.seek(SeekFrom::Start(pos))?;
        f.read_exact(&mut n)?;
        let next = pos + 8 + u32::from_le_bytes(n) as u64;
        if next > len { break; }
        pos = next;
    }
    Ok((f64::from_le_bytes(h[6..14].try_into().unwrap()), (pos < len).then_some(pos)))
}

fn head(version: u16, sym: &str, tick_size: f64) -> Vec<u8> {
    let mut h = MAGIC.to_vec();
    h.extend(version.to_le_bytes());
    h.extend(tick_size.to_le_bytes());
    h.extend((sym.len() as u16).to_le_bytes());
    h.extend(sym.as_bytes());
    h
}

fn crc(d: &[u8]) -> u32 {
    !d.iter().fold(!0u32, |c, b| (0..8).fold(c ^ *b as u32, |c, _| c >> 1 ^ if c & 1 == 1 { 0xEDB8_8320 } else { 0 }))
}

/// Writes a closed day again at the highest compression. The file is replaced only after the new one was read back and is equal.
pub fn pack(path: &Path) -> Result<(), AftError> {
    let mut r = AftReader::open(path)?;
    if r.version == VERSION && r.blocks().all(|b| b.1 & PACKED != 0) { return Ok(()); }
    let mut raw = r.raw_len();
    let tmp = path.with_extension("afm.tmp");
    let mut f = std::io::BufWriter::new(File::create(&tmp)?);
    f.write_all(&head(VERSION, &r.sym, r.tick_size))?;
    loop {
        let ev: Vec<MdEvent> = r.by_ref().take(PACK_EVENTS).collect();
        if ev.is_empty() { break; }
        // The first block carries the size the rows of the whole file had.
        let mut z = (std::mem::take(&mut raw).min(u32::MAX as u64) as u32).to_le_bytes().to_vec();
        z.extend(crate::pack::encode(&ev));
        f.write_all(&(z.len() as u32 + 4).to_le_bytes())?;
        f.write_all(&(ev.len() as u32 | PACKED).to_le_bytes())?;
        f.write_all(&crc(&z).to_le_bytes())?;
        f.write_all(&z)?;
    }
    f.into_inner().map_err(|e| e.into_error())?.sync_all()?;
    let (mut a, mut b) = (AftReader::open(path)?, AftReader::open(&tmp)?);
    let same = loop { match (a.next(), b.next()) { (None, None) => break true, (x, y) if x == y => {} _ => break false } };
    if !same || r.damaged || a.damaged || b.damaged {
        std::fs::remove_file(&tmp)?;
        return Err(AftError::Damaged);
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

impl AftWriter {
    pub fn open(path: &Path, sym: &str, tick_size: f64) -> Result<Self, AftError> {
        let exists = path.exists() && std::fs::metadata(path)?.len() > 16;
        if !exists { std::fs::write(path, [])?; }
        let (own, cut) = if exists { whole_blocks(path)? } else { (tick_size, None) };
        if let Some(n) = cut { OpenOptions::new().write(true).open(path)?.set_len(n)?; }
        let mul = tick_size / own;
        let mul = if mul.is_finite() && mul > 0.0 && (mul - 1.0).abs() > 1e-6 { mul } else { 1.0 };
        let mut f = OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
        if !exists {
            f.write_all(&head(GROWS, sym, tick_size))?;
        }
        Ok(AftWriter { f, raw: vec![], base: None, last: 0, mul })
    }

    pub fn write(&mut self, ev: &MdEvent) -> Result<(), AftError> {
        let other;
        let ev = if self.mul == 1.0 { ev } else { other = scaled(ev, self.mul); &other };
        let (kind, ts) = match ev {
            MdEvent::Trade(t) => (1u8, t.ts),
            MdEvent::Bbo(b) => (2, b.ts),
            MdEvent::Depth(d) => (3, d.ts),
            MdEvent::Hidden(h) => (4, h.ts),
            _ => return Ok(()),
        };
        let base = *self.base.get_or_insert_with(|| {
            self.raw.extend(ts.to_le_bytes());
            self.last = ts;
            ts
        });
        let _ = base;
        self.raw.push(kind);
        put_var(&mut self.raw, zz(ts - self.last));
        self.last = ts;
        match ev {
            MdEvent::Trade(t) => {
                put_var(&mut self.raw, zz(t.px));
                put_var(&mut self.raw, t.qty as u64);
                self.raw.push((t.aggressor == Side::Sell) as u8);
            }
            MdEvent::Bbo(b) => {
                put_var(&mut self.raw, zz(b.bid));
                put_var(&mut self.raw, b.bid_qty as u64);
                put_var(&mut self.raw, zz(b.ask));
                put_var(&mut self.raw, b.ask_qty as u64);
            }
            MdEvent::Depth(d) => {
                self.raw.push((d.side == Side::Sell) as u8);
                put_var(&mut self.raw, zz(d.px));
                put_var(&mut self.raw, d.qty as u64);
            }
            MdEvent::Hidden(h) => {
                put_var(&mut self.raw, zz(h.px));
                put_var(&mut self.raw, h.qty as u64);
                self.raw.push((h.side == Side::Sell) as u8 | match h.kind { Kind::Iceberg => 0, Kind::Stop => 2, Kind::Liquidation => 4 });
            }
            _ => {}
        }
        if self.raw.len() >= BLOCK_RAW {
            self.flush()?;
        }
        Ok(())
    }

    pub fn flush(&mut self) -> Result<(), AftError> {
        if self.raw.is_empty() {
            return Ok(());
        }
        let z = zstd::bulk::compress(&self.raw, 3)?;
        let mut blk = Vec::with_capacity(z.len() + 8);
        blk.extend((z.len() as u32).to_le_bytes());
        blk.extend((self.raw.len() as u32).to_le_bytes());
        blk.extend(z);
        let at = self.f.seek(SeekFrom::End(0))?;
        if let Err(e) = self.f.write_all(&blk) { let _ = self.f.set_len(at); return Err(e.into()); }
        self.raw.clear();
        self.base = None;
        Ok(())
    }
}

impl Drop for AftWriter {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

pub struct AftReader {
    pub sym: String,
    pub tick_size: f64,
    data: Vec<u8>,
    pos: usize,
    block: Vec<MdEvent>,
    bi: usize,
    mul: f64,
    version: u16,
    packed: Option<crate::pack::Unpack>,
    pub damaged: bool,
}

impl AftReader {
    pub fn open(path: &Path) -> Result<Self, AftError> {
        let mut data = vec![];
        File::open(path)?.read_to_end(&mut data)?;
        if data.len() < 16 || &data[..4] != MAGIC {
            return Err(AftError::BadMagic);
        }
        let ver = u16::from_le_bytes([data[4], data[5]]);
        if ver > VERSION {
            return Err(AftError::TooNew(ver));
        }
        let tick_size = f64::from_le_bytes(data[6..14].try_into().unwrap());
        let n = u16::from_le_bytes([data[14], data[15]]) as usize;
        let sym = data.get(16..16 + n).map(|s| String::from_utf8_lossy(s).into_owned()).ok_or(AftError::BadMagic)?;
        Ok(AftReader { sym, tick_size, pos: 16 + n, data, block: vec![], bi: 0, mul: 1.0, version: ver, packed: None, damaged: false })
    }

    pub fn view(mut self, tick: f64) -> Self {
        let r = self.tick_size / tick;
        if r.is_finite() && r > 0.0 && (r - 1.0).abs() > 1e-6 { self.mul = r; }
        self
    }

    fn blocks(&self) -> impl Iterator<Item = (&[u8], u32)> {
        let mut d = &self.data[self.pos..];
        std::iter::from_fn(move || {
            let n = |k: usize| Some(u32::from_le_bytes(d.get(k..k + 4)?.try_into().unwrap()));
            let (c, r) = (n(0)? as usize, n(4)?);
            let z = d.get(8..8 + c)?;
            d = &d[8 + c..];
            Some((z, r))
        })
    }

    pub fn raw_len(&self) -> u64 {
        self.blocks().map(|(z, r)| if r & PACKED == 0 { r as u64 } else { z.get(4..8).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()) as u64) }).sum()
    }

    fn next_block(&mut self) -> bool {
        let d = &self.data[self.pos..];
        let (Some(c), Some(r)) = (d.get(0..4), d.get(4..8)) else { return false };
        let (cl, rl) = (u32::from_le_bytes(c.try_into().unwrap()) as usize, u32::from_le_bytes(r.try_into().unwrap()) as usize);
        let Some(z) = d.get(8..8 + cl) else { return false };
        self.pos += 8 + cl;
        self.bi = 0;
        self.block.clear();
        if rl as u32 & PACKED != 0 {
            let good = z.len() > 8 && z[..4] == crc(&z[4..]).to_le_bytes();
            if good { self.packed = Some(crate::pack::Unpack::new(z[8..].to_vec(), rl as u32 & !PACKED)); } else { self.damaged = true; }
            return true;
        }
        let block = Some(rl).filter(|n| *n <= BLOCK_MOST).and_then(|n| zstd::bulk::decompress(z, n).ok()).and_then(|raw| self.decode(&raw));
        self.damaged |= block.is_none();
        self.block = block.unwrap_or_default();
        true
    }

    fn decode(&self, raw: &[u8]) -> Option<Vec<MdEvent>> {
        let mut c = Cur(raw);
        let mut ts = c.i64()?;
        let mut out = vec![];
        let sym = self.sym.clone();
        while let Some(kind) = c.u8() {
            ts += unzz(c.var()?);
            out.push(match kind {
                1 => MdEvent::Trade(Trade { sym: sym.clone(), ts, px: unzz(c.var()?), qty: c.var()? as u32, aggressor: if c.u8()? == 1 { Side::Sell } else { Side::Buy } }),
                2 => MdEvent::Bbo(Bbo { sym: sym.clone(), ts, bid: unzz(c.var()?), bid_qty: c.var()? as u32, ask: unzz(c.var()?), ask_qty: c.var()? as u32 }),
                3 => MdEvent::Depth(DepthUpdate { sym: sym.clone(), ts, side: if c.u8()? == 1 { Side::Sell } else { Side::Buy }, px: unzz(c.var()?), qty: c.var()? as u32 }),
                4 => { let (px, qty, f) = (unzz(c.var()?), c.var()? as u32, c.u8()?); MdEvent::Hidden(Hidden { sym: sym.clone(), ts, px, qty, side: if f & 1 == 1 { Side::Sell } else { Side::Buy }, kind: if f & 4 != 0 { Kind::Liquidation } else if f & 2 != 0 { Kind::Stop } else { Kind::Iceberg } }) }
                _ => return Some(out),
            });
        }
        Some(out)
    }
}

impl Iterator for AftReader {
    type Item = MdEvent;
    fn next(&mut self) -> Option<MdEvent> {
        loop {
            if let Some(e) = self.packed.as_mut().and_then(|p| p.next(&self.sym)) {
                return Some(if self.mul == 1.0 { e } else { scaled(&e, self.mul) });
            }
            self.packed = None;
            if let Some(e) = self.block.get(self.bi) {
                self.bi += 1;
                return Some(if self.mul == 1.0 { e.clone() } else { scaled(e, self.mul) });
            }
            if !self.next_block() {
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{feed::MarketDataFeed, mock::MockFeed};

    fn events(n: usize) -> Vec<MdEvent> {
        let mut f = MockFeed::new(7, "ES", 20_000);
        f.subscribe(&"ES".into(), true).unwrap();
        let mut rx = f.events().unwrap();
        let mut v = vec![];
        while v.len() < n {
            f.pump();
            while let Ok(e) = rx.try_recv() {
                if matches!(e, MdEvent::Trade(_) | MdEvent::Bbo(_) | MdEvent::Depth(_)) { v.push(e) }
            }
        }
        v
    }
    fn tmp(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("af_{name}_{}.aft", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn round_trip_is_identical() {
        let mut ev = events(20_000);
        for (k, (side, kind)) in [(Side::Buy, Kind::Stop), (Side::Sell, Kind::Iceberg), (Side::Sell, Kind::Liquidation)].into_iter().enumerate() { ev.insert(5000 + k * 40, MdEvent::Hidden(Hidden { sym: "ES".into(), ts: 9_000_000 + k as i64, px: 28_000, qty: 7, side, kind })); }
        let p = tmp("rt");
        let mut w = AftWriter::open(&p, "ES", 0.25).unwrap();
        for e in &ev { w.write(e).unwrap(); }
        drop(w);
        let r = AftReader::open(&p).unwrap();
        assert_eq!((r.sym.as_str(), r.tick_size), ("ES", 0.25));
        assert_eq!(r.collect::<Vec<_>>(), ev);
        println!("raw events {} -> {} bytes", ev.len(), std::fs::metadata(&p).unwrap().len());
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn truncated_tail_keeps_complete_blocks() {
        let ev = events(20_000);
        let p = tmp("trunc");
        let mut w = AftWriter::open(&p, "ES", 0.25).unwrap();
        for e in &ev[..10_000] { w.write(e).unwrap(); }
        w.flush().unwrap();
        let good = std::fs::metadata(&p).unwrap().len();
        for e in &ev[10_000..] { w.write(e).unwrap(); }
        w.flush().unwrap();
        drop(w);
        let f = OpenOptions::new().write(true).open(&p).unwrap();
        f.set_len(std::fs::metadata(&p).unwrap().len() - 3).unwrap();
        drop(f);
        let got: Vec<_> = AftReader::open(&p).unwrap().collect();
        assert!(got.len() >= 10_000 && got.len() < ev.len(), "{}", got.len());
        assert_eq!(got, ev[..got.len()]);
        assert!(good > 0);
        let (mut raw, q) = (std::fs::read(&p).unwrap(), tmp("huge"));
        raw[22..26].fill(255);
        std::fs::write(&q, &raw).unwrap();
        assert!(AftReader::open(&q).unwrap().count() < got.len());
        let _ = std::fs::remove_file(&q);
        let mut w = AftWriter::open(&p, "ES", 0.25).unwrap();
        for e in &ev[..100] { w.write(e).unwrap(); }
        drop(w);
        assert_eq!(AftReader::open(&p).unwrap().count(), got.len() + 100);
        let one = |px| MdEvent::Depth(DepthUpdate { sym: "ES".into(), ts: 1, side: Side::Buy, px, qty: 1 });
        let mut w = AftWriter::open(&p, "ES", 0.5).unwrap();
        w.write(&one(50)).unwrap();
        drop(w);
        assert_eq!((AftReader::open(&p).unwrap().last(), AftReader::open(&p).unwrap().view(0.5).last()), (Some(one(100)), Some(one(50))));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn replay_bars_equal_live_bars() {
        let ev = events(5000);
        let p = tmp("bars");
        let mut w = AftWriter::open(&p, "ES", 0.25).unwrap();
        for e in &ev { w.write(e).unwrap(); }
        drop(w);
        let trades = |it: &mut dyn Iterator<Item = MdEvent>| it.filter_map(|e| if let MdEvent::Trade(t) = e { Some(t) } else { None }).collect::<Vec<_>>();
        let live = trades(&mut ev.clone().into_iter());
        let replay = trades(&mut AftReader::open(&p).unwrap());
        assert_eq!(live, replay);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn a_packed_day_is_equal_grows_on_and_survives_damage() {
        let mut ev = events(300_000);
        let odd = [
            MdEvent::Bbo(Bbo { sym: "ES".into(), ts: -5, bid: i64::MIN / 4, bid_qty: u32::MAX, ask: 0, ask_qty: 0 }),
            MdEvent::Trade(Trade { sym: "ES".into(), ts: i64::MAX / 2 + 7, px: -3, qty: 0, aggressor: Side::Sell }),
            MdEvent::Depth(DepthUpdate { sym: "ES".into(), ts: 1_234_567, side: Side::Buy, px: i64::MAX / 4, qty: u32::MAX }),
        ];
        ev.splice(1000..1000, odd);
        for (k, kind) in [Kind::Stop, Kind::Iceberg, Kind::Liquidation].into_iter().enumerate() { for side in [Side::Buy, Side::Sell] { ev.insert(9000 + k, MdEvent::Hidden(Hidden { sym: "ES".into(), ts: 9 + k as i64, px: 28_000, qty: 7, side, kind })); } }
        let p = tmp("pack");
        let mut w = AftWriter::open(&p, "ES", 0.25).unwrap();
        for e in &ev { w.write(e).unwrap(); }
        drop(w);
        let (old, raw) = (std::fs::metadata(&p).unwrap().len(), AftReader::open(&p).unwrap().raw_len());
        pack(&p).unwrap();
        let new = std::fs::metadata(&p).unwrap().len();
        assert!(new * 10 < old * 9, "{old} {new}");
        assert_eq!(AftReader::open(&p).unwrap().raw_len(), raw);
        assert!(AftReader::open(&p).unwrap().eq(ev.iter().cloned()));
        let mut w = AftWriter::open(&p, "ES", 0.25).unwrap();
        for e in &ev[..50] { w.write(e).unwrap(); }
        drop(w);
        assert!(AftReader::open(&p).unwrap().eq(ev.iter().chain(&ev[..50]).cloned()));
        pack(&p).unwrap();
        assert!(AftReader::open(&p).unwrap().eq(ev.iter().chain(&ev[..50]).cloned()));

        let whole = std::fs::read(&p).unwrap();
        std::fs::write(&p, &whole[..whole.len() - 9]).unwrap();
        assert!(AftReader::open(&p).unwrap().eq(ev[..PACK_EVENTS].iter().cloned()), "a cut file keeps its whole blocks");
        let mut bad = whole.clone();
        bad[5000] ^= 1;
        std::fs::write(&p, &bad).unwrap();
        let mut r = AftReader::open(&p).unwrap();
        assert_eq!((r.by_ref().count(), r.damaged), (ev.len() + 50 - PACK_EVENTS, true));
        let mut w = AftWriter::open(&p, "ES", 0.25).unwrap();
        w.write(&ev[0]).unwrap();
        drop(w);
        let bad = std::fs::read(&p).unwrap();
        assert!(matches!(pack(&p), Err(AftError::Damaged)));
        assert_eq!(std::fs::read(&p).unwrap(), bad, "a damaged file is not replaced");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn garbage_file_is_rejected() {
        let p = tmp("bad");
        std::fs::write(&p, b"nope nope nope nope nope").unwrap();
        assert!(matches!(AftReader::open(&p), Err(AftError::BadMagic)));
        let _ = std::fs::remove_file(&p);
    }
}
