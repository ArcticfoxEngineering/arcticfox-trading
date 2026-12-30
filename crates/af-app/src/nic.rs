use crate::grid::{head, it, Item, K};
use crate::App;
use af_ui::net::{adapters, Adapter, Kind};
use std::cell::RefCell;
use std::time::{Duration, Instant};

pub const PAGE: usize = 2;
pub const NAME: &str = "Rithmic Connection Helper";
pub const FIRST: &str = "Before the first connection leave only one network adapter active (see Rithmic Connection Helper)";
const TOP: u32 = 1;

thread_local! { static SEEN: RefCell<Option<(Instant, Vec<Adapter>)>> = const { RefCell::new(None) }; }

pub fn list() -> Vec<Adapter> {
    SEEN.with_borrow_mut(|s| {
        if s.as_ref().is_none_or(|s| s.0.elapsed() > Duration::from_secs(2)) { *s = Some((Instant::now(), adapters())); }
        s.as_ref().unwrap().1.clone()
    })
}
pub fn likely(v: &[Adapter]) -> Option<&Adapter> {
    v.iter().find(|a| a.kind == Kind::Physical).or(v.first())
}
pub fn warning(mac: &str, v: &[Adapter]) -> Option<String> {
    let a = likely(v)?;
    if mac.is_empty() { return (v.len() > 1).then(|| format!("{} network adapters are active. Before the first Rithmic login leave only one on, see {NAME}", v.len())); }
    (a.mac != mac).then(|| format!("The network adapter changed since the last successful Rithmic login, it is now {}. Rithmic may answer with code 13, see {NAME}", a.name))
}
pub fn named(id: &str) -> String {
    list().into_iter().find(|a| a.id == id).map_or(String::new(), |a| a.name)
}
fn command(a: &Adapter, metric: u32) -> String {
    let what = if metric == 0 { "-AutomaticMetric Enabled".into() } else { format!("-AutomaticMetric Disabled -InterfaceMetric {metric}") };
    format!("Set-NetIPInterface -InterfaceIndex {} -AddressFamily IPv4 {what}", a.index)
}
fn kept(id: &str, was: u32, old: Option<&Adapter>, new: &Adapter) -> Result<u32, String> {
    let top = |a: &Adapter| !a.auto && a.metric == TOP;
    if let Some(o) = old.filter(|o| o.id != new.id && top(o)) { return Err(format!("{} is still first. Press Undo, then choose the other adapter", o.name)); }
    Ok(if new.auto { 0 } else if !top(new) { new.metric } else if new.id == id { was } else { 0 })
}
fn elevate(what: &str) {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let args = format!("-NoProfile -NonInteractive -WindowStyle Hidden -Command \"Import-Module $PSHOME\\Modules\\NetTCPIP; {what}\"");
    af_ui::sys::shell("runas", &format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe"), &args);
}

pub fn rows(a: &App) -> Vec<Item> {
    let v = list();
    let info = |t: &str| it("", "", K::Info(t.into()));
    let mut r = vec![
        head("Login Refused With Code 13 (Permission Denied)"),
        info("Rithmic ties an account to the network adapter (MAC) of its first successful login. If another"),
        info("adapter is read later, the login is usually refused with code 13. A wrong user, password or server can do so too."),
        info("1. Turn off VPN, virtual and Bluetooth adapters in the network connections of Windows."),
        info("2. Leave one physical adapter active, the one of the first login."),
        info("3. Check username, password and server on Main Settings, then connect again (F11)."),
        info("If it stays, ask Rithmic or your broker which adapter the account is tied to."),
        head("Active Network Adapters, In The Order Of Windows"),
    ];
    let first = likely(&v).map(|a| a.id.clone());
    for a in &v {
        let kind = match a.kind { Kind::Physical => "Physical", Kind::Virtual => "Virtual", Kind::Vpn => "VPN", Kind::Bluetooth => "Bluetooth" };
        r.push(it(&a.name, "", K::Info(format!("{kind}, metric {}{}{}", a.metric, if a.auto { " (automatic)" } else { "" }, if first.as_ref() == Some(&a.id) { ", likely used by Rithmic" } else { "" }))));
        r.push(info(&format!("{}   {}", a.about, a.mac)));
    }
    if v.is_empty() { r.push(info("No active network adapter was found")); }
    let mac = &a.set.rithmic_mac;
    let last = if mac.is_empty() { "none yet on this computer".into() } else { format!("{mac}, {}", if likely(&v).is_some_and(|a| a.mac == *mac) { "the same adapter" } else { "the adapter has CHANGED" }) };
    r.extend([
        it("Adapter At The Last Successful Login", "", K::Info(last)),
        info("Likely means the first physical adapter. Rithmic's software chooses and does not tell which."),
        head("Primary Adapter"),
        it("Adapter", "/_adapter", K::Pick(choices(&v))),
        it("", "", K::Do(&["Make Primary", "Undo", "Refresh"])),
        info("Sets the interface metric of Windows to 1, so this adapter is listed first. Windows asks for permission."),
        info("It may help, it is no guarantee. The MAC address is never changed. The list shows the metric in force."),
        info("With a VPN on, traffic may then go past the VPN. Undo sets the old metric again."),
    ]);
    r
}
fn choices(v: &[Adapter]) -> Vec<String> {
    let some = v.iter().any(|a| a.kind == Kind::Physical);
    v.iter().filter(|a| !some || a.kind == Kind::Physical).map(|a| a.name.clone()).collect()
}
pub fn action(a: &mut App, b: usize, name: &str) {
    SEEN.set(None);
    if b > 1 { return; }
    let v = list();
    let (id, was) = (a.set.rithmic_adapter.clone(), a.set.rithmic_metric);
    let old = v.iter().find(|x| x.id == id);
    let new = if b == 0 { v.iter().find(|x| x.name == name) } else { None };
    if b == 0 && new.is_none() { return a.say("Choose an active adapter first"); }
    if b == 1 && old.is_none() { return a.say(if id.is_empty() { "No adapter was made primary" } else { "The primary adapter is not active. Switch it on, then press Undo" }); }
    let Some(n) = new else {
        elevate(&command(old.unwrap(), was));
        return a.say("Windows is asked to set the old metric again. The list shows the metric in force");
    };
    let metric = match kept(&id, was, old, n) { Ok(m) => m, Err(e) => return a.say(e) };
    elevate(&command(n, TOP));
    (a.set.rithmic_adapter, a.set.rithmic_metric) = (n.id.clone(), metric);
    a.save_settings();
    let left = if id.is_empty() || old.is_some() { "" } else { ". The adapter that was primary before is not active and keeps its metric" };
    a.say(format!("Windows is asked to put {} first. The list shows the metric in force{left}", n.name));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(id: &str, index: u32, kind: Kind) -> Adapter {
        Adapter { id: id.into(), index, name: id.into(), about: String::new(), kind, mac: format!("00-{index:02}"), metric: 25, auto: true }
    }
    #[test]
    fn the_first_physical_adapter_is_the_likely_one() {
        let (vpn, lan, wifi) = (one("vpn", 1, Kind::Vpn), one("lan", 2, Kind::Physical), one("wifi", 3, Kind::Physical));
        let all = [vpn.clone(), lan.clone(), wifi.clone()];
        assert_eq!((likely(&all), likely(&[vpn.clone()]), likely(&[])), (Some(&lan), Some(&vpn), None));
        assert_eq!(choices(&all), ["lan", "wifi"]);
        assert_eq!(choices(&[vpn.clone()]), ["vpn"]);
        assert!(warning("", &all).unwrap().starts_with("3 network adapters"));
        assert_eq!((warning("", &[lan.clone()]), warning("00-02", &all), warning("00-02", &[])), (None, None, None));
        assert!(warning("00-02", &[wifi, vpn]).unwrap().contains("now wifi"));
    }
    #[test]
    fn only_the_metric_is_set() {
        let (a, set) = (one("a", 7, Kind::Physical), "Set-NetIPInterface -InterfaceIndex 7 -AddressFamily IPv4 ");
        for (metric, s) in [(TOP, "-AutomaticMetric Disabled -InterfaceMetric 1"), (0, "-AutomaticMetric Enabled"), (40, "-AutomaticMetric Disabled -InterfaceMetric 40")] { assert_eq!(command(&a, metric), format!("{set}{s}")); }
    }
    #[test]
    fn the_old_metric_is_kept_when_windows_was_told_no() {
        let at = |id: &str, metric, auto| Adapter { metric, auto, ..one(id, 7, Kind::Physical) };
        let (own, top, plain) = (at("a", 40, false), at("a", TOP, false), at("b", 25, true));
        assert_eq!(kept("", 0, None, &own), Ok(40));
        assert_eq!(kept("a", 40, Some(&top), &top), Ok(40), "an undo that was refused leaves the first metric");
        assert_eq!(kept("a", 40, Some(&at("a", 30, false)), &at("a", 30, false)), Ok(30));
        assert_eq!(kept("a", 40, Some(&own), &plain), Ok(0));
        assert!(kept("a", 40, Some(&top), &plain).is_err());
    }
}
