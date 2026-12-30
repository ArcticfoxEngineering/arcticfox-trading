use crate::model::write_safe;
use af_core::store::{lent, DAY};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const API: &str = "https://api.arcticfox.engineer";
const WAIT: Duration = Duration::from_secs(20);
const PAUSE: Duration = Duration::from_secs(3);
const ROUND: Duration = Duration::from_secs(3600);
const AGAIN: Duration = Duration::from_secs(300);
const MOST: u64 = 4 << 30;
/// How much of what the server holds a PC fetches, the newest first.
const KEEP: u64 = 1 << 30;
const HOUR_MS: u64 = 3_600_000;
const KINDS: [(&str, &str, &str); 2] = [("options", "Options", ".zst"), ("depth", "MarketDepth", ".afm")];

#[derive(Debug, PartialEq)]
pub enum No { Blocked, Status(u16), Net }
pub enum Got { Blocked, File(&'static str, String) }

static DIR: Mutex<PathBuf> = Mutex::new(PathBuf::new());

pub fn api() -> &'static str {
    static AT: OnceLock<String> = OnceLock::new();
    AT.get_or_init(|| if cfg!(debug_assertions) { std::env::var("ARCTICFOX_API").unwrap_or_else(|_| API.into()) } else { API.into() })
}
pub fn home() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join("Arcticfox")
}
fn ours(t: &str) -> bool { t.len() == 36 && t.starts_with("anon") && t.bytes().all(|c| c.is_ascii_alphanumeric()) }
/// A random token of this install: no account, and nothing taken from the PC.
/// The server counts requests by it and can bar it.
fn kept_token(dir: &Path) -> String {
    let file = dir.join("account.json");
    let kept: Value = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if let Some(t) = kept["anon"].as_str().filter(|t| ours(t)) { return t.into(); }
    let t = format!("anon{}", crate::usage::random());
    // The file is replaced, so that what an earlier sign-in left in it goes.
    if std::fs::create_dir_all(dir).is_ok() { let _ = write_safe(&file, &json!({"anon": t}).to_string()); }
    t
}
/// None while the program only plays or measures: then nothing goes to the server.
pub fn token() -> Option<String> {
    static T: OnceLock<String> = OnceLock::new();
    if ["AF_PLAY", "AF_METER"].iter().any(|v| std::env::var_os(v).is_some()) { return None; }
    Some(T.get_or_init(|| kept_token(&home())).clone())
}

fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        #[allow(deprecated)]
        let ring = Arc::new(rustls::crypto::ring::default_provider());
        #[allow(deprecated)]
        let tls = ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(ring).build();
        ureq::Agent::config_builder().tls_config(tls).https_only(!cfg!(debug_assertions)).max_redirects(0).http_status_as_error(false).timeout_connect(Some(WAIT)).build().into()
    })
}
fn blocked(code: u16, body: &str) -> bool {
    code == 403 && serde_json::from_str::<Value>(body).is_ok_and(|v| v["error"] == "blocked")
}
pub fn call(path: &str, token: &str, body: Option<&str>, most: Duration) -> Result<ureq::http::Response<ureq::Body>, No> {
    let (url, who) = (format!("{}{path}", api()), format!("Bearer {token}"));
    let r = match body {
        None => agent().get(&url).header("authorization", &who).config().timeout_global(Some(most)).build().call(),
        Some(b) => agent().post(&url).header("authorization", &who).header("content-type", "application/json").config().timeout_global(Some(most)).build().send(b),
    };
    let mut r = r.map_err(|_| No::Net)?;
    let code = r.status().as_u16();
    if r.status().is_success() { return Ok(r); }
    let t = r.body_mut().with_config().limit(4096).read_to_string().unwrap_or_default();
    Err(if blocked(code, &t) { No::Blocked } else { No::Status(code) })
}

#[derive(Clone, PartialEq, Debug)]
struct Item { kind: usize, name: String, bytes: u64, modified: u64 }
impl Item {
    fn path(&self, dir: &Path) -> PathBuf { dir.join(KINDS[self.kind].1).join(&self.name) }
    fn day(&self) -> &str {
        let s = self.name.strip_suffix(".txt.zst").or(self.name.strip_suffix(".afm")).unwrap_or("");
        s.len().checked_sub(10).and_then(|k| s.get(k..)).filter(|d| d.bytes().enumerate().all(|(k, b)| if k == 4 || k == 7 { b == b'-' } else { b.is_ascii_digit() })).unwrap_or("")
    }
}
fn items(v: &Value) -> Vec<Item> {
    let plain = |n: &str, end: &str| n.len() <= 128 && n.len() > end.len() && n.ends_with(end) && !n.starts_with('.') && n.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c));
    v["files"].as_array().into_iter().flatten().filter_map(|f| {
        let kind = KINDS.iter().position(|k| f["kind"] == k.0)?;
        let name = f["name"].as_str().filter(|n| plain(n, KINDS[kind].2))?;
        Some(Item { kind, name: name.into(), bytes: f["bytes"].as_u64()?, modified: f["modified"].as_u64()? })
    }).collect()
}
fn wanted(mut v: Vec<Item>, own: &Path, most: u64) -> Vec<Item> {
    v.retain(|f| std::fs::metadata(f.path(own)).map_or(0, |m| m.len()) <= 64);
    v.sort_by(|a, b| b.day().cmp(a.day()).then(a.kind.cmp(&b.kind)).then_with(|| a.name.cmp(&b.name)));
    let mut sum = 0u64;
    v.into_iter().take_while(|f| { sum = sum.saturating_add(f.bytes); sum <= most }).collect()
}
fn millis(t: SystemTime) -> u64 { t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }
fn due(f: &Item, have: Option<u64>, now: u64) -> bool {
    let Some(have) = have else { return true };
    f.modified.abs_diff(have) > 2 && (now.saturating_sub(f.modified) > HOUR_MS || f.modified.saturating_sub(have) > 6 * HOUR_MS)
}
fn prune(dir: &Path, keep: &[Item]) {
    let keep: HashSet<PathBuf> = keep.iter().map(|f| f.path(dir)).collect();
    for k in KINDS {
        for e in std::fs::read_dir(dir.join(k.1)).into_iter().flatten().flatten() {
            if e.path().is_file() && !keep.contains(&e.path()) { let _ = std::fs::remove_file(e.path()); }
        }
    }
}
fn store(r: &mut dyn Read, to: &Path, size: Option<u64>, modified: u64, go: &dyn Fn() -> bool) -> std::io::Result<()> {
    let bad = |t: &str| std::io::Error::other(t.to_string());
    if let Some(d) = to.parent() { std::fs::create_dir_all(d)?; }
    let part = to.with_extension("part");
    let mut f = std::fs::File::create(&part)?;
    let r = (|| {
        let (mut b, mut n) = (vec![0u8; 64 << 10], 0u64);
        loop {
            let k = r.read(&mut b)?;
            if k == 0 { break; }
            n += k as u64;
            if n > MOST || !go() { return Err(bad("stopped")); }
            f.write_all(&b[..k])?;
        }
        if size != Some(n) { return Err(bad("the file is not whole")); }
        f.sync_all()?;
        f.set_modified(UNIX_EPOCH + Duration::from_millis(modified))
    })();
    drop(f);
    r.and_then(|_| std::fs::rename(&part, to)).inspect_err(|_| { let _ = std::fs::remove_file(&part); })
}
fn round(token: &str, tx: &Sender<Got>) -> Result<(), No> {
    let mut last = Instant::now();
    let mut ask = |path: &str, most: Duration| {
        std::thread::sleep(PAUSE.saturating_sub(last.elapsed()));
        last = Instant::now();
        call(path, token, None, most)
    };
    let t = match ask("/v1/data", WAIT) {
        Ok(mut r) => r.body_mut().with_config().limit(16 << 20).read_to_string().map_err(|_| No::Net)?,
        // A server that gives no data, or does not know these tokens.
        Err(No::Status(401 | 403 | 404)) => return Ok(()),
        Err(e) => return Err(e),
    };
    let all = items(&serde_json::from_str(&t).unwrap_or_default());
    if all.is_empty() { return Ok(()); }
    let own = DIR.lock().unwrap().clone();
    let (dir, list) = (lent(&own), wanted(all, &own, KEEP));
    prune(&dir, &list);
    let still = || *DIR.lock().unwrap() == own;
    let mut end = Ok(());
    for f in list {
        let to = f.path(&dir);
        if !due(&f, std::fs::metadata(&to).and_then(|m| m.modified()).ok().map(millis), millis(SystemTime::now())) { continue; }
        if !still() { return Ok(()); }
        // The version is in the address, so a cache on the way may keep the answer for good.
        match ask(&format!("/v1/data/{}/{}?v={}", KINDS[f.kind].0, f.name, f.modified), Duration::from_secs(120 + f.bytes / 50_000)) {
            Ok(mut r) => {
                let size = r.headers().get("content-length").and_then(|n| n.to_str().ok()?.parse().ok());
                let done = store(&mut r.body_mut().with_config().limit(MOST).reader(), &to, size, f.modified, &still);
                if done.is_ok() { let _ = tx.send(Got::File(KINDS[f.kind].0, f.name)); } else { end = Err(No::Net); }
            }
            Err(No::Status(404)) => {}
            Err(e) => return Err(e),
        }
    }
    end
}
pub fn folder(dir: &Path) { *DIR.lock().unwrap() = dir.into(); }
pub fn start(token: String, dir: &Path) -> Receiver<Got> {
    folder(dir);
    let (tx, rx) = channel();
    let _ = std::thread::Builder::new().name("account".into()).spawn(move || loop {
        let r = round(&token, &tx);
        if r == Err(No::Blocked) { let _ = tx.send(Got::Blocked); break; }
        std::thread::sleep(if r.is_ok() { ROUND } else { AGAIN });
    });
    rx
}

impl crate::App {
    pub fn follow_account(&mut self) {
        while let Some(g) = self.account.as_ref().and_then(|a| a.try_recv().ok()) {
            match g {
                Got::Blocked => self.say("The Arcticfox server gives this PC no more data"),
                Got::File(kind, name) => {
                    self.note(format!("{} | {name}", af_core::store::LENT));
                    let from = crate::data::now();
                    let shown: Vec<String> = self.data.hubs.keys().filter(|s| kind == "depth" && name.strip_prefix(&af_core::store::file_stem(s)).is_some_and(|r| r.len() == 15 && r.starts_with('.'))).cloned().collect();
                    for s in shown {
                        let near = self.data.hubs[&s].heated * 3600e9 + DAY as f64;
                        let day = lent_day(&name).unwrap_or(0);
                        if (from - day * DAY) as f64 <= near && self.charts.values().any(|c| c.set.symbol == s && c.reads_depth()) { self.load_heat(&s); }
                    }
                }
            }
        }
    }
}
fn lent_day(name: &str) -> Option<i64> {
    let d = Item { kind: 1, name: name.into(), bytes: 0, modified: 0 };
    let mut p = d.day().split('-').map(|x| x.parse::<i64>().ok());
    Some(af_core::store::days_from_civil(p.next()??, p.next()?? as u32, p.next()?? as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("af_account_{n}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn a_pc_makes_its_token_once_and_an_old_sign_in_goes() {
        let d = dir("token");
        std::fs::write(d.join("account.json"), r#"{"session":"sealed","device":"0123"}"#).unwrap();
        let one = kept_token(&d);
        assert!(ours(&one) && kept_token(&d) == one);
        assert_eq!(std::fs::read_to_string(d.join("account.json")).unwrap(), json!({"anon": one}).to_string());
        assert!(blocked(403, r#"{"error":"blocked"}"#) && !blocked(403, r#"{"error":"data"}"#) && !blocked(401, "<html>"));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn the_newest_missing_files_come_first_and_stay_in_their_folder() {
        let d = dir("list");
        std::fs::create_dir_all(d.join("MarketDepth")).unwrap();
        std::fs::write(d.join("MarketDepth/OWN.2026-12-29.afm"), [0; 100]).unwrap();
        let f = |kind: &str, name: &str, bytes: u64| json!({"kind": kind, "name": name, "bytes": bytes, "modified": 5});
        let v = items(&json!({"files": [f("depth", "ES.2026-12-28.afm", 10), f("depth", "OWN.2026-12-29.afm", 10), f("depth", "ES.2026-12-29.afm", 10), f("options", "chain-ES-2026-12-29.txt.zst", 1),
            f("trades", "ES.2026-12-29.aft", 1), f("depth", "../x.afm", 1), f("depth", "C:x.afm", 1), f("depth", "a\\b.afm", 1), f("depth", "x.exe", 1), f("secret", "x.afm", 1), f("depth", ".afm", 1)]}));
        let names = |m| wanted(v.clone(), &d, m).into_iter().map(|f| f.name).collect::<Vec<_>>();
        assert_eq!(names(100), ["chain-ES-2026-12-29.txt.zst", "ES.2026-12-29.afm", "ES.2026-12-28.afm"]);
        assert_eq!(names(12), ["chain-ES-2026-12-29.txt.zst", "ES.2026-12-29.afm"]);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_file_is_whole_or_not_there_and_comes_again_when_it_changed() {
        let d = dir("file");
        let f = Item { kind: 1, name: "ES.2026-12-29.afm".into(), bytes: 4, modified: 1_798_000_000_000 };
        let to = f.path(&d);
        assert!(store(&mut &b"abc"[..], &to, Some(4), f.modified, &|| true).is_err() && store(&mut &b"abcd"[..], &to, Some(4), f.modified, &|| false).is_err());
        assert_eq!(std::fs::read_dir(d.join("MarketDepth")).unwrap().count(), 0);
        store(&mut &b"abcd"[..], &to, Some(4), f.modified, &|| true).unwrap();
        let have = millis(std::fs::metadata(&to).unwrap().modified().unwrap());
        let now = f.modified + 10 * HOUR_MS;
        assert!(!due(&f, Some(have), now) && due(&f, None, now));
        let new = |h: u64| Item { modified: f.modified + h * HOUR_MS, ..f.clone() };
        assert!(due(&new(2), Some(have), now) && !due(&new(5), Some(have), f.modified + 5 * HOUR_MS) && due(&new(7), Some(have), f.modified + 7 * HOUR_MS));
        prune(&d, &[]);
        assert!(!to.exists());
        std::fs::remove_dir_all(d).unwrap();
    }
}
