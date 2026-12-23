use std::{
    io,
    net::{IpAddr, Ipv4Addr},
};

#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
enum Kind {
    Ethernet,
    Wifi,
    Other,
    Tether,
    Virtual,
}

// Interface names help rank candidates. They never decide which IP addresses
// are trusted, and a user can always pick another listed address.
fn kind(name: &str) -> Kind {
    let n = name.to_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|part| n.contains(part));
    if has(&[
        "docker",
        "veth",
        "virbr",
        "vbox",
        "virtualbox",
        "vmware",
        "vmnet",
        "vpn",
        "tailscale",
        "wireguard",
        "zerotier",
        "br-",
        "hyper-v",
        "wsl",
    ]) || n.starts_with("tun")
        || n.starts_with("tap")
        || n.starts_with("wg")
    {
        Kind::Virtual
    } else if has(&["rndis", "tether", "remote ndis"])
        || n.starts_with("usb") && !has(&["ethernet"])
    {
        Kind::Tether
    } else if n.starts_with("wl") || has(&["wi-fi", "wifi", "wireless"]) {
        Kind::Wifi
    } else if has(&["ethernet", "połączenie lokalne", "local area connection"])
        || n.starts_with("eth")
        || n.starts_with("en")
        || n == "lan"
    {
        Kind::Ethernet
    } else {
        Kind::Other
    }
}

#[derive(Clone, Debug)]
pub struct Adapter {
    pub ip: Ipv4Addr,
    name: String,
    kind: Kind,
}
impl Adapter {
    fn new(ip: Ipv4Addr, name: String) -> Self {
        Self {
            ip,
            kind: kind(&name),
            name,
        }
    }

    pub fn label(&self) -> String {
        let prefix = match self.kind {
            Kind::Ethernet if !self.name.to_lowercase().contains("ethernet") => "Ethernet · ",
            Kind::Wifi if !self.name.to_lowercase().contains("wi-fi") => "Wi-Fi · ",
            _ => "",
        };
        format!("{}  ·  {prefix}{}", self.ip, self.name)
    }

    fn rank(&self) -> (bool, bool, Kind) {
        (
            self.kind >= Kind::Tether,
            self.ip.is_link_local(),
            self.kind,
        )
    }
}

fn candidates(rows: impl Iterator<Item = (IpAddr, String, bool)>) -> Vec<Adapter> {
    let mut list = Vec::new();
    for (addr, name, up) in rows {
        if let IpAddr::V4(ip) = addr {
            if up && (ip.is_private() || ip.is_link_local()) {
                list.push(Adapter::new(ip, name));
            }
        }
    }
    list.sort_by_key(Adapter::rank);
    let mut seen = std::collections::HashSet::new();
    list.retain(|a| seen.insert(a.ip));
    list
}

pub fn adapters(local: bool) -> io::Result<Vec<Adapter>> {
    if local {
        return Ok(vec![Adapter::new(
            Ipv4Addr::LOCALHOST,
            "Test lokalny".into(),
        )]);
    }
    Ok(candidates(if_addrs::get_if_addrs()?.into_iter().map(|a| {
        let up = a.is_oper_up();
        (a.ip(), a.name, up)
    })))
}

// A manual choice or a previously paired address stays put until it disappears.
// In automatic mode, upgrade to a better link if DHCP finishes after startup.
pub fn select(
    list: &[Adapter],
    old: &[Adapter],
    current: Option<Ipv4Addr>,
    pinned: bool,
    usb: bool,
) -> Option<Ipv4Addr> {
    let active = list.iter().find(|a| Some(a.ip) == current);
    if let Some(a) = active {
        if pinned || usb || a.rank() <= list.first()?.rank() {
            return Some(a.ip);
        }
    }
    if usb {
        // Windows sometimes names a tether "Ethernet 2". Linux can name
        // both wired adapters and phone tethers enx*, so allow manual choice.
        list.iter()
            .find(|a| a.kind == Kind::Tether)
            .or_else(|| {
                list.iter().find(|a| {
                    matches!(a.kind, Kind::Ethernet | Kind::Other)
                        && !old.iter().any(|b| b.ip == a.ip)
                })
            })
            .map(|a| a.ip)
    } else {
        list.first()
            .filter(|a| !matches!(a.kind, Kind::Tether | Kind::Virtual))
            .map(|a| a.ip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rows(items: &[(&str, &str, bool)]) -> Vec<Adapter> {
        candidates(
            items
                .iter()
                .map(|&(name, ip, up)| (ip.parse().unwrap(), name.into(), up)),
        )
    }
    const LAN: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 6);
    const WIFI: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 25);

    #[test]
    fn wired_pc_needs_no_wireless_interface() {
        for name in [
            "Ethernet",
            "Ethernet 3",
            "enp3s0",
            "eth0",
            "enx001122aabbcc",
            "Połączenie lokalne",
        ] {
            let list = rows(&[
                ("vEthernet (WSL)", "172.20.16.1", true),
                (name, "192.168.1.6", true),
            ]);
            assert_eq!(select(&list, &[], None, false, false), Some(LAN));
            assert!(list[0].label().contains("Ethernet"));
        }
    }

    #[test]
    fn wired_dhcp_can_replace_an_automatic_choice_only() {
        let old = rows(&[("Wi-Fi", "192.168.1.25", true)]);
        let both = rows(&[
            ("Wi-Fi", "192.168.1.25", true),
            ("Ethernet", "192.168.1.6", true),
        ]);
        assert_eq!(select(&both, &old, Some(WIFI), false, false), Some(LAN));
        assert_eq!(select(&both, &old, Some(WIFI), true, false), Some(WIFI));
        assert_eq!(select(&old, &both, Some(LAN), true, false), Some(WIFI));
    }

    #[test]
    fn prefer_working_wifi_over_inactive_or_link_local_ethernet() {
        let list = rows(&[
            ("Ethernet", "192.168.1.6", false),
            ("enp4s0", "169.254.10.2", true),
            ("wlp1s0", "192.168.1.25", true),
            ("VPN", "10.9.9.1", true),
        ]);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].ip, WIFI);
    }

    #[test]
    fn only_list_unique_local_ipv4_addresses() {
        let list = rows(&[
            ("Ethernet", "203.0.113.1", true),
            ("lo", "127.0.0.1", true),
            ("eth0", "fd00::3", true),
            ("vmnet1", "192.168.1.6", true),
            ("eth0", "192.168.1.6", true),
        ]);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].kind, Kind::Ethernet);
        assert_eq!(select(&[], &list, Some(LAN), true, false), None);
    }

    #[test]
    fn never_choose_a_virtual_adapter_or_tether_as_the_router_by_default() {
        let list = rows(&[
            ("vEthernet (Default Switch)", "172.20.16.1", true),
            ("rndis0", "192.168.42.2", true),
        ]);
        assert_eq!(select(&list, &[], None, false, false), None);
        assert_eq!(
            select(&list, &list, Some(list[1].ip), true, false),
            Some(list[1].ip)
        );
        let wired = rows(&[("enx123456", "192.168.1.6", true)]);
        assert_eq!(select(&wired, &wired, None, false, true), None);
        assert_eq!(select(&wired, &[], None, false, true), Some(LAN));
    }

    #[test]
    fn usb_waits_for_phone_without_taking_existing_lan() {
        let old = rows(&[("Ethernet", "192.168.1.6", true)]);
        let list = rows(&[
            ("Ethernet", "192.168.1.6", true),
            ("Ethernet 2", "192.168.42.2", true),
        ]);
        assert_eq!(select(&old, &old, None, false, true), None);
        assert_eq!(
            select(&list, &old, None, false, true),
            Some(Ipv4Addr::new(192, 168, 42, 2))
        );
        let usb = rows(&[
            ("enp2s0", "192.168.1.6", true),
            ("rndis0", "192.168.42.2", true),
        ]);
        assert_eq!(
            select(&usb, &usb, None, false, true),
            Some(Ipv4Addr::new(192, 168, 42, 2))
        );
        assert_eq!(select(&usb, &usb, None, false, false), Some(LAN));
    }
}
