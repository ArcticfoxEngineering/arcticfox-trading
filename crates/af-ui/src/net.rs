use std::ptr::null;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::Networking::WinSock::AF_INET;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Physical, Virtual, Vpn, Bluetooth }

#[derive(Clone, PartialEq, Debug)]
pub struct Adapter {
    pub id: String,
    pub index: u32,
    pub name: String,
    pub about: String,
    pub kind: Kind,
    pub mac: String,
    pub metric: u32,
    pub auto: bool,
}

const LOOPBACK: u32 = 24;
const UP: i32 = 1;
const PPP: u32 = 23;
const PROP_VIRTUAL: u32 = 53;
const TUNNEL: u32 = 131;
const VPN: [&str; 14] = ["vpn", "tap-", "tunnel", "wireguard", "wintun", "tailscale", "zerotier", "anyconnect", "fortinet", "pangp", "juniper networks virtual", "nordlynx", "hamachi", "wan miniport"];
const VIRTUAL: [&str; 7] = ["virtual", "vethernet", "hyper-v", "vmware", "virtualbox", "npcap", "loopback"];

pub fn classify(name: &str, about: &str, kind: u32, hardware: bool) -> Kind {
    let t = format!("{name} {about}").to_lowercase();
    let any = |v: &[&str]| v.iter().any(|w| t.contains(w));
    if t.contains("bluetooth") { Kind::Bluetooth } else if [PPP, PROP_VIRTUAL, TUNNEL].contains(&kind) || any(&VPN) { Kind::Vpn } else if !hardware || any(&VIRTUAL) { Kind::Virtual } else { Kind::Physical }
}

pub fn adapters() -> Vec<Adapter> {
    let mut size = 16_384u32;
    let mut buf: Vec<u64> = vec![];
    let mut code = 1;
    for _ in 0..3 {
        buf = vec![0; (size as usize).div_ceil(8)];
        code = unsafe { GetAdaptersAddresses(AF_INET as u32, GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER, null(), buf.as_mut_ptr().cast(), &mut size) };
        if code != windows_sys::Win32::Foundation::ERROR_BUFFER_OVERFLOW { break; }
    }
    let mut v = vec![];
    if code != 0 { return v; }
    let mut p: *const IP_ADAPTER_ADDRESSES_LH = buf.as_ptr().cast();
    while let Some(a) = unsafe { p.as_ref() } {
        p = a.Next;
        if a.OperStatus != UP || a.IfType == LOOPBACK { continue; }
        let index = unsafe { a.Anonymous1.Anonymous.IfIndex };
        let wide = |s: *const u16| if s.is_null() { String::new() } else { unsafe { String::from_utf16_lossy(std::slice::from_raw_parts(s, (0..).take_while(|n| *s.add(*n) != 0).count())) } };
        let (name, about) = (wide(a.FriendlyName), wide(a.Description));
        let mut row = MIB_IF_ROW2 { InterfaceIndex: index, ..Default::default() };
        let hardware = unsafe { GetIfEntry2(&mut row) } == 0 && row.InterfaceAndOperStatusFlags._bitfield & 1 == 1;
        let mut ip = MIB_IPINTERFACE_ROW::default();
        unsafe { InitializeIpInterfaceEntry(&mut ip) };
        (ip.Family, ip.InterfaceIndex) = (AF_INET, index);
        let known = unsafe { GetIpInterfaceEntry(&mut ip) } == 0;
        v.push(Adapter {
            id: unsafe { std::ffi::CStr::from_ptr(a.AdapterName.cast()) }.to_string_lossy().into_owned(), index,
            kind: classify(&name, &about, a.IfType, hardware), name, about,
            mac: a.PhysicalAddress.iter().take(a.PhysicalAddressLength as usize).map(|b| format!("{b:02X}")).collect::<Vec<_>>().join("-"),
            metric: if known { ip.Metric } else { a.Ipv4Metric }, auto: !known || ip.UseAutomaticMetric,
        });
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapters_are_told_apart() {
        for (name, about, kind, hardware, want) in [
            ("Ethernet", "Broadcom NetXtreme Gigabit Ethernet", 6, true, Kind::Physical),
            ("Wi-Fi", "Intel(R) Wi-Fi 6 AX200 160MHz", 71, true, Kind::Physical),
            ("vEthernet (WSL)", "Hyper-V Virtual Ethernet Adapter", 6, false, Kind::Virtual),
            ("Bluetooth Network Connection", "Bluetooth Device (Personal Area Network)", 6, true, Kind::Bluetooth),
            ("Ethernet 2", "TAP-Windows Adapter V9", 6, true, Kind::Vpn),
            ("Home", "WireGuard Tunnel", PROP_VIRTUAL, false, Kind::Vpn),
            ("Work", "Work", PPP, false, Kind::Vpn),
        ] { assert_eq!(classify(name, about, kind, hardware), want, "{about}"); }
    }
    #[test]
    fn the_adapters_of_this_computer_can_be_listed() {
        for a in adapters() { println!("{a:?}"); assert!(a.id.starts_with('{') && a.index > 0 && !a.name.is_empty()); }
    }
}
