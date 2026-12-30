use af_core::aft::{pack, AftReader};
use std::time::Instant;

// afm <file>...: size, events and time to read; packs a copy beside it when AFM_COPY names a folder.
fn main() {
    let dir = std::env::var("AFM_COPY").ok();
    for p in std::env::args().skip(1) {
        let mut p = std::path::PathBuf::from(p);
        let before = std::fs::metadata(&p).unwrap().len();
        let mut t = Instant::now();
        if let Some(d) = &dir {
            let to = std::path::Path::new(d).join(p.file_name().unwrap());
            std::fs::copy(&p, &to).unwrap();
            t = Instant::now();
            pack(&to).unwrap();
            p = to;
        }
        let (made, t) = (t.elapsed().as_secs_f32(), Instant::now());
        let r = AftReader::open(&p).unwrap();
        let (raw, n) = (r.raw_len(), r.count());
        let now = std::fs::metadata(&p).unwrap().len();
        println!("{:44} {n:>9} events, rows {raw:>9}, before {before:>9}, now {now:>9}: {:.2}x of the rows, {:.2}x of before; pack {made:.1} s, read {:.1} s", p.file_name().unwrap().to_string_lossy(), raw as f64 / now as f64, before as f64 / now as f64, t.elapsed().as_secs_f32());
    }
}
