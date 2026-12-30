use af_core::store::TickFile;
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (src, tick, out) = (std::path::Path::new(&a[0]), a[1].parse::<f64>().unwrap(), std::path::Path::new(&a[2]));
    let sym = src.file_stem().unwrap().to_string_lossy().into_owned();
    let t = Instant::now();
    let mut f = TickFile::open(out, &sym, tick).unwrap();
    af_dtc::scid::each(src, tick, i64::MIN / 2, &mut |r| f.push(r).unwrap()).unwrap();
    f.flush().unwrap();
    let size = |p: &std::path::Path| std::fs::metadata(p).unwrap().len() as f64 / 1e6;
    println!("{} records in {:.2?}: {:.1} MB .scid -> {:.1} MB .aft", f.count(), t.elapsed(), size(src), size(&f.path));
    let (t, mut n, mut v) = (Instant::now(), 0u64, 0u64);
    f.read(i64::MIN, i64::MAX, &mut |r| { n += 1; v += r.vol; }).unwrap();
    println!("read back {n} records, volume {v}, in {:.2?}", t.elapsed());
}
