fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |k: usize, d: i64| a.get(k).and_then(|x| x.parse::<i64>().ok()).map_or(d, |x| x * 1_000_000_000);
    let f = af_core::store::TickFile::open_path(std::path::Path::new(&a[0])).expect("open the file");
    println!("{} tick {} records {}", f.sym, f.tick, f.count());
    f.read(n(1, 0), n(2, i64::MAX), &mut |b| println!("{} {} {} {} {} {} {}", b.ts / 1_000_000_000, b.o, b.h, b.l, b.c, b.vol, b.trades)).expect("read the file");
}
