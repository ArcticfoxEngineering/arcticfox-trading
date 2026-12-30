use af_core::types::{Bar, Hist, Nanos};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const REC: u64 = 40;
const EPOCH_US: i64 = 25_569 * 86_400 * 1_000_000;

pub fn find(symbol: &str) -> Option<PathBuf> {
    let dirs = std::env::var("AF_SIERRA_DATA").into_iter().chain(["C:/SierraChart2308/Data", "C:/SierraChart/Data"].map(String::from));
    dirs.map(|d| Path::new(&d).join(format!("{symbol}.scid"))).find(|p| p.is_file())
}

fn time_at(f: &mut File, header: u64, i: u64) -> std::io::Result<i64> {
    let mut b = [0u8; 8];
    f.seek(SeekFrom::Start(header + i * REC))?;
    f.read_exact(&mut b)?;
    Ok(i64::from_le_bytes(b))
}

pub fn each(path: &Path, tick: f64, from: Nanos, f: &mut dyn FnMut(Bar)) -> std::io::Result<()> {
    let mut file = File::open(path)?;
    let mut h = [0u8; 56];
    file.read_exact(&mut h)?;
    if &h[0..4] != b"SCID" || u32::from_le_bytes(h[8..12].try_into().unwrap()) as u64 != REC {
        return Err(std::io::Error::other("not a SCID file with 40-byte records"));
    }
    let header = u32::from_le_bytes(h[4..8].try_into().unwrap()) as u64;
    let n = file.metadata()?.len().saturating_sub(header) / REC;
    let want = (from / 1_000).saturating_add(EPOCH_US);
    let (mut lo, mut hi) = (0u64, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if time_at(&mut file, header, mid)? < want { lo = mid + 1 } else { hi = mid }
    }
    file.seek(SeekFrom::Start(header + lo * REC))?;
    let mut r = BufReader::with_capacity(1 << 20, file);
    let mut b = [0u8; REC as usize];
    let px = |p: f32| (p as f64 / tick).round() as i64;
    for _ in lo..n {
        r.read_exact(&mut b)?;
        let fl = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let u = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let (vol, close) = (u(28), fl(20));
        if vol == 0 || close <= 0.0 { continue; }
        let open = fl(8);
        let (o, hi, lo_) = if open == 0.0 || open < -1e37 { (close, close, close) } else { (open, fl(12), fl(16)) };
        let quote = if open == 0.0 || open < -1e37 { (px(fl(16)), px(fl(12))) } else { (0, 0) };
        let ts = (i64::from_le_bytes(b[0..8].try_into().unwrap()) - EPOCH_US) * 1_000;
        f(Bar { ts, o: px(o), h: px(hi), l: px(lo_), c: px(close), vol: vol as u64, bid_vol: u(32) as u64, ask_vol: u(36) as u64, trades: u(24), near: [0; 2] }.quoted(quote.0, quote.1));
    }
    Ok(())
}

pub fn load(path: &Path, tick: f64, kind: Hist, from: Nanos) -> std::io::Result<Vec<Bar>> {
    let step = match kind { Hist::Ticks => 0, Hist::M1 => 60, Hist::D1 => 86_400 } * 1_000_000_000;
    let mut bars = Vec::<Bar>::new();
    each(path, tick, from, &mut |r| {
        if step == 0 { return bars.push(r); }
        let ts = r.ts.div_euclid(step) * step;
        match bars.last_mut() {
            Some(x) if x.ts == ts => {
                x.h = x.h.max(r.h);
                x.l = x.l.min(r.l);
                x.c = r.c;
                x.vol += r.vol;
                x.bid_vol += r.bid_vol;
                x.ask_vol += r.ask_vol;
                x.trades += r.trades;
            }
            _ => bars.push(Bar { ts, ..r }),
        }
    })?;
    Ok(bars)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(t_unix_s: i64, close: f32, vol: u32) -> Vec<u8> {
        let mut v = ((t_unix_s * 1_000_000) + EPOCH_US).to_le_bytes().to_vec();
        for x in [0.0f32, close, close, close] { v.extend(x.to_le_bytes()); }
        for x in [1u32, vol, 0, vol] { v.extend(x.to_le_bytes()); }
        v
    }

    #[test]
    fn ticks_become_minute_bars_from_the_requested_time() {
        let mut d = b"SCID".to_vec();
        d.extend(56u32.to_le_bytes());
        d.extend(40u32.to_le_bytes());
        d.resize(56, 0);
        for (t, p, v) in [(0, 100.0, 1), (60, 100.0, 2), (61, 101.0, 3), (119, 99.5, 1), (120, 0.0, 0), (125, 100.25, 4)] {
            d.extend(rec(t, p, v));
        }
        let p = std::env::temp_dir().join(format!("af_scid_test_{}.scid", std::process::id()));
        std::fs::write(&p, d).unwrap();
        let bars = load(&p, 0.25, Hist::M1, 60_000_000_000).unwrap();
        std::fs::remove_file(&p).ok();
        assert_eq!(bars.len(), 2);
        assert_eq!((bars[0].ts, bars[0].o, bars[0].h, bars[0].l, bars[0].c, bars[0].vol), (60_000_000_000, 400, 404, 398, 398, 6));
        assert_eq!((bars[1].ts, bars[1].c, bars[1].vol), (120_000_000_000, 401, 4));
    }
}
