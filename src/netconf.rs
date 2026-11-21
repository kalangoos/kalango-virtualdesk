//! What the "internet only" guard refuses besides this computer and its own networks, passed to it in QEMU's
//! environment (read by `netguard`):
//!
//! - `KALANGO_NETGUARD_PREFIXO_IPV6`: the provider's delegated IPv6 prefix length (each global /64 of this computer
//!   counts as that wider network; default 56);
//! - `KALANGO_NETGUARD_VPN`: names of VPN interfaces whose routes (but not a default route) are someone's private
//!   network (default tun, wg, tap, tailscale, zt, ppp, nebula);
//! - `KALANGO_NETGUARD_BLOQUEAR`: addresses and networks to refuse too — the person's (`bloquear` in
//!   `~/.config/kalango/virtualdesk/rede.json`) and the router's public address, asked over NAT-PMP when the router
//!   answers it (kept 10 minutes).
//!
//! `rede.json`: `{"prefixo_ipv6": 48, "vpn": ["wg", "tun"], "bloquear": ["203.0.113.0/24"]}` (every key optional).

use serde_json::Value;
use std::net::{Ipv4Addr, UdpSocket};
use std::path::PathBuf;
use std::time::Duration;

fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".config"));
    base.join("kalango/virtualdesk/rede.json")
}

/// The variables for the guard, from the person's settings and the router.
pub fn guard_env() -> Vec<(String, String)> {
    let cfg: Value = std::fs::read_to_string(config_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    env_from(&cfg, router_public_address())
}

/// The variables from the settings file's contents and the router's public address. Pure.
pub fn env_from(cfg: &Value, wan: Option<Ipv4Addr>) -> Vec<(String, String)> {
    let mut out = vec![];
    if let Some(n) = cfg["prefixo_ipv6"].as_u64().filter(|n| (16..=64).contains(n)) {
        out.push(("KALANGO_NETGUARD_PREFIXO_IPV6".into(), n.to_string()));
    }
    if let Some(v) = cfg["vpn"].as_array() {
        out.push(("KALANGO_NETGUARD_VPN".into(), v.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(",")));
    }
    let mut block: Vec<String> = cfg["bloquear"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default();
    if let Some(wan) = wan {
        block.push(wan.to_string());
    }
    if !block.is_empty() {
        out.push(("KALANGO_NETGUARD_BLOQUEAR".into(), block.join(",")));
    }
    out
}

/// The default IPv4 gateway (`/proc/net/route`).
pub fn default_gateway(table: &str) -> Option<Ipv4Addr> {
    table.lines().skip(1).find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        (f.len() > 7 && f[1] == "00000000" && f[7] == "00000000")
            .then(|| u32::from_str_radix(f[2], 16).ok().map(|v| Ipv4Addr::from(v.to_le_bytes())))
            .flatten()
    })
}

/// A NAT-PMP answer to "external address" (RFC 6886): version 0, opcode 128, result 0, then the address.
pub fn parse_natpmp(b: &[u8]) -> Option<Ipv4Addr> {
    (b.len() >= 12 && b[0] == 0 && b[1] == 128 && b[2] == 0 && b[3] == 0).then(|| Ipv4Addr::new(b[8], b[9], b[10], b[11]))
}

/// The router's public address, when it speaks NAT-PMP (asked once per 10 minutes; 300 ms at most).
fn router_public_address() -> Option<Ipv4Addr> {
    let cache = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)?.join("kalango-virtualdesk/roteador-publico");
    if let Ok(md) = std::fs::metadata(&cache) {
        if md.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e < Duration::from_secs(600)) {
            return std::fs::read_to_string(&cache).ok().and_then(|s| s.trim().parse().ok());
        }
    }
    let gw = default_gateway(&std::fs::read_to_string("/proc/net/route").ok()?)?;
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.set_read_timeout(Some(Duration::from_millis(300))).ok()?;
    let found = s.send_to(&[0, 0], (gw, 5351)).ok().and_then(|_| {
        let mut b = [0u8; 16];
        s.recv(&mut b).ok().and_then(|n| parse_natpmp(&b[..n]))
    });
    let _ = std::fs::create_dir_all(cache.parent()?);
    let _ = std::fs::write(&cache, found.map(|a| a.to_string()).unwrap_or_default());
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gateway_and_the_router_s_answer_are_read() {
        let t = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\n\
                 docker0\t000011AC\t00000000\t0001\t0\t0\t0\t0000FFFF\n\
                 wlp41s0\t00000000\t0100A8C0\t0003\t0\t0\t600\t00000000\n";
        assert_eq!(default_gateway(t), Some(Ipv4Addr::new(192, 168, 0, 1)));
        assert_eq!(parse_natpmp(&[0, 128, 0, 0, 0, 0, 1, 2, 203, 0, 113, 7]), Some(Ipv4Addr::new(203, 0, 113, 7)));
        assert_eq!(parse_natpmp(&[0, 128, 0, 3, 0, 0, 1, 2, 203, 0, 113, 7]), None, "an error result");
    }

    #[test]
    fn the_person_s_settings_reach_the_guard() {
        let cfg: Value = serde_json::from_str(r#"{"prefixo_ipv6": 48, "vpn": ["wg"], "bloquear": ["198.51.100.0/24"]}"#).unwrap();
        let e = env_from(&cfg, Some(Ipv4Addr::new(203, 0, 113, 7)));
        let get = |k: &str| e.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone());
        assert_eq!(get("KALANGO_NETGUARD_PREFIXO_IPV6").as_deref(), Some("48"));
        assert_eq!(get("KALANGO_NETGUARD_VPN").as_deref(), Some("wg"));
        assert_eq!(get("KALANGO_NETGUARD_BLOQUEAR").as_deref(), Some("198.51.100.0/24,203.0.113.7"));
        assert!(env_from(&Value::Null, None).is_empty(), "nothing set: the guard's defaults");
        assert!(env_from(&serde_json::json!({"prefixo_ipv6": 3}), None).is_empty(), "an impossible prefix is ignored");
    }
}
