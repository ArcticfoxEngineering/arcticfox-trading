//! New versions come from the releases of the public repository. A setup is run only if it carries
//! the signature of the key below, so that the account on GitHub alone cannot put a program on a PC.
use af_ui::sys;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{mpsc::{channel, Receiver, Sender}, Arc};
use std::time::Duration;

const RELEASES: &str = "https://api.github.com/repos/ArcticfoxEngineering/arcticfox-trading/releases?per_page=20";
const KEY: &str = "3d753014ab16e4847c2a418c057146862608ce20f267a78f7baa2d6c6792d8f1";
const EVERY: i64 = 4 * 3600 * 1_000_000_000;
const LATER: i64 = 24 * 3600 * 1_000_000_000;
const MOST: u64 = 200 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Offer { pub version: String, pub notes: String, setup: String, sig: String }

pub enum News { Found(Box<Offer>), Nothing, Percent(u64), Ready(Box<Offer>, PathBuf), Failed(String) }

#[derive(Default)]
pub struct Updates {
    link: Option<(Sender<News>, Receiver<News>)>,
    next: i64,
    later: i64,
    asked: bool,
    loading: bool,
    /// The setup to run once everything is saved and closed.
    pub restart: Option<PathBuf>,
}

fn releases() -> String {
    if cfg!(debug_assertions) { std::env::var("ARCTICFOX_UPDATE_API").unwrap_or_default() } else { RELEASES.into() }
}
fn agent() -> ureq::Agent {
    #[allow(deprecated)]
    let ring = Arc::new(rustls::crypto::ring::default_provider());
    #[allow(deprecated)]
    let tls = ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(ring).build();
    ureq::Agent::config_builder().tls_config(tls).https_only(!cfg!(debug_assertions)).user_agent(concat!("Arcticfox/", env!("CARGO_PKG_VERSION"))).timeout_connect(Some(Duration::from_secs(20))).build().into()
}
fn number(v: &str) -> Option<[u32; 3]> {
    let mut p = v.strip_prefix('v').unwrap_or(v).split('.').map(|x| x.parse().ok());
    let n = [p.next()??, p.next()??, p.next()??];
    p.next().is_none().then_some(n)
}
/// The newest release above this version that has a signed setup, with the changes of all versions above this one.
fn offer(list: &Value, have: &str) -> Option<Offer> {
    let have = number(have)?;
    let mut newer: Vec<([u32; 3], &Value)> = list.as_array()?.iter()
        .filter(|r| r["draft"] != true && r["prerelease"] != true)
        .filter_map(|r| Some((number(r["tag_name"].as_str()?)?, r))).filter(|r| r.0 > have).collect();
    newer.sort_by(|a, b| b.0.cmp(&a.0));
    let asset = |r: &Value, name: &str| r["assets"].as_array()?.iter().find(|a| a["name"] == name)?["browser_download_url"].as_str().map(String::from);
    let (version, setup, sig) = newer.iter().find_map(|(v, r)| {
        let v = format!("{}.{}.{}", v[0], v[1], v[2]);
        let name = format!("ArcticfoxTrading-Setup-{v}.exe");
        Some((v.clone(), asset(r, &name)?, asset(r, &format!("{name}.sig"))?))
    })?;
    let mut lines: Vec<String> = vec![];
    for (v, r) in &newer {
        lines.push(format!("Version {}.{}.{}", v[0], v[1], v[2]));
        let body = r["body"].as_str().unwrap_or_default();
        lines.extend(body.split("**Download:**").next().unwrap_or_default().lines().map(|l| l.replace(['*', '`', '#'], "").trim().to_string()).filter(|l| !l.is_empty()));
    }
    if lines.len() > 24 { lines.truncate(23); lines.push("... the rest is on the Releases page".into()); }
    Some(Offer { version, notes: lines.join("\n"), setup, sig })
}
fn signed(key: &str, version: &str, file: &[u8], sig: &str) -> bool {
    let hex = |s: &str| (0..s.len()).step_by(2).map(|i| s.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok())).collect::<Option<Vec<u8>>>();
    let (Some(key), Some(sig)) = (hex(key), hex(sig.trim())) else { return false };
    let sha: String = ring::digest::digest(&ring::digest::SHA256, file).as_ref().iter().map(|b| format!("{b:02x}")).collect();
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key).verify(format!("arcticfox {version} {sha}").as_bytes(), &sig).is_ok()
}
fn check() -> Result<Option<Offer>, String> {
    let mut r = agent().get(releases()).config().timeout_global(Some(Duration::from_secs(30))).build().call().map_err(|e| e.to_string())?;
    let t = r.body_mut().with_config().limit(4 << 20).read_to_string().map_err(|e| e.to_string())?;
    Ok(offer(&serde_json::from_str(&t).map_err(|e| e.to_string())?, env!("CARGO_PKG_VERSION")))
}
fn download(o: &Offer, dir: &Path, tx: &Sender<News>) -> Result<PathBuf, String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let get = |url: &str| agent().get(url).config().timeout_global(Some(Duration::from_secs(900))).build().call().map_err(|x| x.to_string());
    let sig = get(&o.sig)?.body_mut().with_config().limit(1024).read_to_string().map_err(|x| e(&x))?;
    let mut r = get(&o.setup)?;
    let size: u64 = r.headers().get("content-length").and_then(|n| n.to_str().ok()?.parse().ok()).unwrap_or(0);
    let (mut file, mut from, mut part, mut told) = (vec![], r.body_mut().with_config().limit(MOST).reader(), [0; 65536], 0);
    loop {
        let n = std::io::Read::read(&mut from, &mut part).map_err(|x| e(&x))?;
        if n == 0 { break; }
        file.extend_from_slice(&part[..n]);
        let done = (file.len() as u64 * 100).checked_div(size).unwrap_or(0) / 10 * 10;
        if done > told { told = done; let _ = tx.send(News::Percent(done)); }
    }
    if !signed(KEY, &o.version, &file, &sig) { return Err("the file does not carry the signature of Arcticfox".into()); }
    std::fs::create_dir_all(dir).map_err(|x| e(&x))?;
    let to = dir.join(format!("ArcticfoxTrading-Setup-{}.exe", o.version));
    std::fs::write(&to, &file).map_err(|x| e(&x))?;
    std::fs::write(to.with_extension("exe.sig"), &sig).map_err(|x| e(&x))?;
    Ok(to)
}
/// Starts the setup. It waits for this process to end, installs into its folder and opens the program again.
pub fn run(setup: &Path) -> Result<(), String> {
    // The file has been on disk since it was checked.
    let file = std::fs::read(setup).map_err(|e| e.to_string())?;
    let sig = std::fs::read_to_string(setup.with_extension("exe.sig")).map_err(|e| e.to_string())?;
    let version = setup.file_stem().and_then(|s| s.to_str()?.rsplit('-').next()).unwrap_or_default();
    if !signed(KEY, version, &file, &sig) { return Err("the setup was changed after it was checked".into()); }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut c = std::process::Command::new(setup);
    c.arg("/update").arg(format!("/pid={}", std::process::id())).arg(format!("/D={}", exe.parent().unwrap_or(Path::new(".")).display()));
    for a in std::env::args().skip(1) { c.arg(format!("/arg={a}")); }
    c.spawn().map(|_| ()).map_err(|e| e.to_string())
}

impl crate::App {
    fn update_link(&mut self) -> Sender<News> {
        self.updates.link.get_or_insert_with(channel).0.clone()
    }
    /// `asked`: from the menu, so "nothing new" and errors are told too.
    pub fn update_check(&mut self, asked: bool) {
        if releases().is_empty() || !asked && ["AF_PLAY", "AF_METER"].iter().any(|v| std::env::var_os(v).is_some()) { return; }
        self.updates.asked |= asked;
        let tx = self.update_link();
        std::thread::spawn(move || {
            let _ = tx.send(match check() { Ok(Some(o)) => News::Found(Box::new(o)), Ok(None) => News::Nothing, Err(e) => News::Failed(e) });
        });
    }
    pub fn update_get(&mut self, o: Offer) {
        if std::mem::replace(&mut self.updates.loading, true) { return; }
        self.say(format!("Downloading version {}", o.version));
        let (tx, dir) = (self.update_link(), crate::account::home().join("update"));
        std::thread::spawn(move || {
            let _ = tx.send(match download(&o, &dir, &tx) { Ok(p) => News::Ready(Box::new(o), p), Err(e) => News::Failed(e) });
        });
    }
    pub fn update_restart(&mut self, setup: PathBuf) {
        self.updates.restart = Some(setup);
        // The same road as "Yes" to "Save changes before closing?".
        sys::post(self.main, sys::Ev::Choice(0, Some(true)));
    }
    pub fn follow_update(&mut self, t: i64) {
        if t >= self.updates.next { self.updates.next = t + EVERY; self.update_check(false); }
        while let Some(n) = self.updates.link.as_ref().and_then(|l| l.1.try_recv().ok()) {
            match n {
                News::Found(o) => if !self.updates.loading && (std::mem::take(&mut self.updates.asked) || t >= self.updates.later) {
                    self.updates.later = t + LATER;
                    self.open_dlg(crate::dlg::Dlg::Update(o, None));
                },
                News::Nothing => if std::mem::take(&mut self.updates.asked) { self.open_dlg(crate::dlg::Dlg::Message("Check for Updates".into(), format!("Arcticfox Trading {} is the newest version.", env!("CARGO_PKG_VERSION")))); },
                News::Percent(p) => self.say(format!("Downloading the update: {p}%")),
                News::Ready(o, p) => { self.updates.loading = false; self.open_dlg(crate::dlg::Dlg::Update(o, Some(p))); }
                News::Failed(e) => {
                    let shown = std::mem::take(&mut self.updates.loading) | std::mem::take(&mut self.updates.asked);
                    self.say(format!("The update did not work: {e}"));
                    if shown { self.open_dlg(crate::dlg::Dlg::Message("Update".into(), format!("The update did not work.\n\n{e}"))); }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use serde_json::json;

    fn release(tag: &str, v: &str, draft: bool) -> Value {
        let name = format!("ArcticfoxTrading-Setup-{v}.exe");
        json!({"tag_name": tag, "draft": draft, "body": format!("- **change** of {v}\n\n**Download:** x"), "assets": [{"name": name, "browser_download_url": "s"}, {"name": format!("{name}.sig"), "browser_download_url": "g"}]})
    }
    #[test]
    fn the_newest_signed_release_is_offered_with_all_changes_since() {
        let list = json!([release("v0.4.0", "0.4.0", false), release("v0.10.0", "0.10.0", false), release("v0.5.0", "0.5.0", false), release("v0.11.0", "0.11.0", true), {"tag_name": "v0.12.0", "assets": []}]);
        let o = offer(&list, "0.4.0").unwrap();
        assert_eq!(o.version, "0.10.0");
        assert!(o.notes.find("change of 0.10.0").unwrap() < o.notes.find("change of 0.5.0").unwrap() && !o.notes.contains("Download") && !o.notes.contains("of 0.4.0"));
        assert_eq!(offer(&list, "0.12.0"), None);
    }
    #[test]
    fn only_the_signed_file_of_that_version_passes() {
        let k = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let sha = hex(ring::digest::digest(&ring::digest::SHA256, b"setup").as_ref());
        let (key, sig) = (hex(k.public_key().as_ref()), hex(k.sign(format!("arcticfox 0.5.0 {sha}").as_bytes()).as_ref()));
        assert!(signed(&key, "0.5.0", b"setup", &sig));
        assert!(!signed(&key, "0.6.0", b"setup", &sig) && !signed(&key, "0.5.0", b"other", &sig) && !signed(&key, "0.5.0", b"setup", "zz") && !signed(KEY, "0.5.0", b"setup", &sig));
    }
}
