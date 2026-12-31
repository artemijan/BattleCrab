//! Port of `Config.IPConfigData` — the game server's network configuration:
//! the (subnet, host) pairs advertised to the login server so it can hand each
//! client the right game-server address for its network (`ServerList`).
//!
//! Manual mode: `config/ipconfig.xml` (copy of the shipped `ipconfig-default.xml`)
//! lists `<define subnet="a.b.c.d/n" address="x.x.x.x"/>` entries plus a default
//! `<gameserver address="...">`. Automatic mode (no file): enumerate the host's
//! network interfaces into subnet→address pairs and add `0.0.0.0/0` → external IP.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use commons::number::ToNumber;
use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::{info, warn};

pub const IPCONFIG_FILE: &str = "config/ipconfig.xml";

/// Parallel subnet/host lists, exactly like Java's `_subnets`/`_hosts`.
pub struct IpConfig {
    subnets: Vec<String>,
    hosts: Vec<String>,
}

impl IpConfig {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(root: &str) -> Self {
        let path = format!("{root}{IPCONFIG_FILE}");
        let mut cfg = IpConfig {
            subnets: Vec::new(),
            hosts: Vec::new(),
        };
        if std::path::Path::new(&path).exists() {
            info!("Network Config: ipconfig.xml exists using manual configuration...");
            cfg.parse_file(&path);
        } else {
            info!("Network Config: ipconfig.xml doesn't exist using automatic configuration...");
            cfg.auto_ip_config();
        }
        cfg
    }

    /// (subnet, host) pairs for `AuthRequest`; Java's empty-list fallbacks apply.
    #[must_use]
    pub fn pairs(&self) -> Vec<(String, String)> {
        if self.subnets.is_empty() {
            return vec![("0.0.0.0/0".to_string(), "127.0.0.1".to_string())];
        }
        self.subnets
            .iter()
            .cloned()
            .zip(self.hosts.iter().cloned())
            .collect()
    }

    /// Java `IPConfigData.getHosts()`: the advertised host per subnet.
    #[must_use]
    pub fn hosts(&self) -> &[String] {
        &self.hosts
    }

    fn parse_file(&mut self, path: &str) {
        match std::fs::read_to_string(path) {
            Ok(content) => self.parse(&content),
            Err(e) => warn!("Network Config: cannot read {path}: {e}"),
        }
    }

    /// `parseDocument`: `<gameserver address="..."><define subnet address/></gameserver>`.
    fn parse(&mut self, content: &str) {
        let mut reader = Reader::from_str(content);
        let mut default_address: Option<String> = None;
        loop {
            match reader.read_event() {
                Ok(Event::Start(e) | Event::Empty(e)) => {
                    let name = e.name();
                    if name.as_ref().eq_ignore_ascii_case("gameserver") {
                        default_address =
                            crate::xml::attr_str_ci(&e, "address").or(default_address);
                    } else if name.as_ref().eq_ignore_ascii_case("define")
                        && let (Some(subnet), Some(address)) = (
                            crate::xml::attr_str_ci(&e, "subnet"),
                            crate::xml::attr_str_ci(&e, "address"),
                        )
                    {
                        self.subnets.push(subnet);
                        self.hosts.push(address);
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => {
                    warn!("Network Config: error parsing {IPCONFIG_FILE}: {e}");
                    break;
                }
                _ => {}
            }
        }
        // The default (catch-all) server address.
        if let Some(addr) = default_address {
            self.hosts.push(addr);
        } else {
            warn!("Failed to load {IPCONFIG_FILE} file - default server address is missing.");
            self.hosts.push("127.0.0.1".to_string());
        }
        self.subnets.push("0.0.0.0/0".to_string());
    }

    /// `autoIpConfig`: derive subnets from local interfaces + external IP.
    fn auto_ip_config(&mut self) {
        let external_ip = fetch_external_ip().unwrap_or_else(|| "127.0.0.1".to_string());

        match if_addrs::get_if_addrs() {
            Ok(interfaces) => {
                for iface in interfaces {
                    let if_addrs::IfAddr::V4(v4) = iface.addr else {
                        continue;
                    };
                    let prefix = mask_to_prefix(v4.netmask);
                    let network = mask_network(v4.ip, v4.netmask);
                    let subnet = format!("{network}/{prefix}");
                    let host = v4.ip.to_string();
                    if !self.subnets.contains(&subnet) {
                        self.subnets.push(subnet.clone());
                        self.hosts.push(host.clone());
                        info!("Network Config: Adding new subnet: {subnet} address: {host}");
                    }
                }
            }
            Err(e) => warn!("Network Config: failed to enumerate interfaces: {e}"),
        }

        self.hosts.push(external_ip.clone());
        self.subnets.push("0.0.0.0/0".to_string());
        info!("Network Config: Adding new subnet: 0.0.0.0/0 address: {external_ip}");
    }
}

/// Count the leading one-bits of an IPv4 netmask → prefix length.
fn mask_to_prefix(mask: Ipv4Addr) -> u8 {
    u32::from(mask).count_ones().to_u8()
}

/// `ip & mask` as a dotted-quad string.
fn mask_network(ip: Ipv4Addr, mask: Ipv4Addr) -> Ipv4Addr {
    Ipv4Addr::from(u32::from(ip) & u32::from(mask))
}

/// Best-effort external IP (Java uses `https://checkip.amazonaws.com/`). We use
/// plain HTTP with a short timeout so boot never hangs; `None` on any failure.
fn fetch_external_ip() -> Option<String> {
    let timeout = Duration::from_millis(1500);
    let addr = ("checkip.amazonaws.com", 80)
        .to_socket_addrs()
        .ok()?
        .next()?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    stream.set_read_timeout(Some(timeout)).ok()?;
    stream.set_write_timeout(Some(timeout)).ok()?;
    stream
        .write_all(b"GET / HTTP/1.0\r\nHost: checkip.amazonaws.com\r\nConnection: close\r\n\r\n")
        .ok()?;
    let mut response = String::new();
    stream.read_to_string(&mut response).ok()?;
    let body = response.split("\r\n\r\n").nth(1)?.trim();
    // Validate it parses as an IPv4 address before trusting it.
    body.parse::<Ipv4Addr>().ok().map(|ip| ip.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_and_network() {
        assert_eq!(mask_to_prefix("255.255.255.0".parse().unwrap()), 24);
        assert_eq!(mask_to_prefix("255.0.0.0".parse().unwrap()), 8);
        assert_eq!(mask_to_prefix("255.255.255.255".parse().unwrap()), 32);
        assert_eq!(
            mask_network(
                "192.168.1.42".parse().unwrap(),
                "255.255.255.0".parse().unwrap()
            ),
            "192.168.1.0".parse::<Ipv4Addr>().unwrap()
        );
    }

    #[test]
    fn empty_falls_back_to_localhost() {
        let cfg = IpConfig {
            subnets: Vec::new(),
            hosts: Vec::new(),
        };
        assert_eq!(
            cfg.pairs(),
            vec![("0.0.0.0/0".to_string(), "127.0.0.1".to_string())]
        );
    }

    /// The defines keep their order, and the gameserver address (localhost when
    /// there is none) closes the list as the catch-all subnet.
    #[test]
    fn manual_config_resolves_per_subnet() {
        for (attribute, catch_all) in [
            (r#"address="192.168.1.17""#, "192.168.1.17"),
            ("", "127.0.0.1"),
        ] {
            let mut cfg = IpConfig {
                subnets: Vec::new(),
                hosts: Vec::new(),
            };
            cfg.parse(&format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<gameserver {attribute}>
    <define subnet="127.0.0.0/8" address="127.0.0.2" />
    <define subnet="192.168.1.0/24" address="192.168.1.18" />
</gameserver>"#
            ));
            assert_eq!(
                cfg.pairs(),
                [
                    ("127.0.0.0/8", "127.0.0.2"),
                    ("192.168.1.0/24", "192.168.1.18"),
                    ("0.0.0.0/0", catch_all),
                ]
                .map(|(subnet, host)| (subnet.to_string(), host.to_string())),
                "gameserver {attribute:?}"
            );
        }
    }
}
