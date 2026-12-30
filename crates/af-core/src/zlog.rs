use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;

/// Adds text to a file of zstd frames: any zstd program opens it, also while it grows.
pub fn append(p: &Path, text: &str) -> io::Result<()> {
    if text.is_empty() { return Ok(()); }
    if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(p)?;
    let at = f.metadata()?.len();
    let r = f.write_all(&zstd::bulk::compress(text.as_bytes(), 9)?);
    if r.is_err() { let _ = f.set_len(at); }
    r
}

/// The whole text, or its complete lines when the last frame is not all there. The file stays as it is.
pub fn read(p: &Path) -> io::Result<String> {
    let mut v = vec![];
    match zstd::Decoder::new(std::fs::File::open(p)?)?.read_to_end(&mut v) {
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => {
            v.truncate(v.iter().rposition(|b| *b == b'\n').map_or(0, |k| k + 1));
        }
        Err(e) => return Err(e),
    }
    String::from_utf8(v).map_err(|_| io::Error::new(ErrorKind::InvalidData, "not a text"))
}

/// Takes off a last frame that a crash cut short, so that the file can grow on. Only for the one who writes it, before the first line.
pub fn mend(p: &Path) -> io::Result<()> {
    match std::fs::read(p) {
        Ok(b) if zstd::stream::decode_all(&b[..]).is_ok() => Ok(()),
        Ok(_) => write(p, &read(p)?),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// A log that has ended: many small frames become one.
pub fn pack(p: &Path) -> io::Result<()> {
    let b = std::fs::read(p)?;
    if zstd::zstd_safe::find_frame_compressed_size(&b).is_ok_and(|n| n == b.len()) { return Ok(()); }
    write(p, &read(p)?)
}

/// One frame at the highest level, through a temporary file.
pub fn write(p: &Path, text: &str) -> io::Result<()> {
    if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
    let tmp = p.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(&zstd::bulk::compress(text.as_bytes(), 22)?)?;
    f.sync_all()?;
    std::fs::rename(&tmp, p)
}

#[cfg(test)]
#[test]
fn a_log_grows_is_packed_and_survives_a_cut() {
    let p = std::env::temp_dir().join(format!("af_zlog_{}", std::process::id())).join("a.txt.zst");
    let line = |k: usize| format!("{} 7470 1798750800000000000 C 39.5 {k} 50 S 0.1307 7468.75\n", 1_798_415_933_620_710_000u64 + k as u64);
    let all: String = (0..500).map(line).collect();
    for k in 0..500 { append(&p, &line(k)).unwrap(); }
    assert_eq!(read(&p).unwrap(), all);
    let loose = std::fs::metadata(&p).unwrap().len();
    let f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
    f.set_len(loose - 5).unwrap();
    drop(f);
    let most: String = (0..499).map(line).collect();
    assert_eq!((read(&p).unwrap(), std::fs::metadata(&p).unwrap().len()), (most.clone(), loose - 5));
    mend(&p).unwrap();
    assert_eq!(read(&p).unwrap(), most);
    append(&p, &line(499)).unwrap();
    assert_eq!(read(&p).unwrap(), all);
    pack(&p).unwrap();
    assert!(read(&p).unwrap() == all && std::fs::metadata(&p).unwrap().len() * 8 < loose);
    std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
}
