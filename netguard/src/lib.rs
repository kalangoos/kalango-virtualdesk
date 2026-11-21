//! The "internet only" network of a Kalango VirtualDesk machine.
//!
//! A machine's network is QEMU's user-mode NAT (slirp): every connection the machine makes becomes a connection made
//! by the QEMU process on this computer — so, left alone, the machine reaches whatever this computer reaches: the
//! router's admin page, the printer, the NAS, services that listen only on this computer (127.0.0.1, which the machine
//! sees as 10.0.2.2) and containers on local bridges. A sandbox copy runs code an agent chose; it must reach the
//! internet and nothing of the person's.
//!
//! This library is loaded into that QEMU (`LD_PRELOAD`, set by VirtualDesk only for machines with the "internet only"
//! network) and refuses, before they reach the kernel, the `connect`, `sendto`, `sendmsg` and `sendmmsg` calls whose
//! destination is not on the internet: private (RFC 1918), shared (CGNAT), loopback, link-local, multicast, reserved,
//! unique-local IPv6, the IPv4 forms hidden inside IPv6 (mapped, NAT64, 6to4), and every address of this computer's
//! own interfaces. The one exception is DNS (port 53) to the name servers of `/etc/resolv.conf`, which slirp itself
//! uses to answer the machine's lookups. A refused call fails with `ENETUNREACH`, which slirp turns into "network
//! unreachable" inside the machine.
//!
//! Why not a firewall: rules on this computer (nftables, a filtered tap) need root at run time; VirtualDesk runs as the
//! person. Why this is enough: the machine has no other way out — its only network card is slirp inside this process,
//! and the guest cannot change this process's code. VirtualDesk checks that the library really loaded (in
//! `/proc/<pid>/maps`) and turns the machine off if it did not, so a missing library never means a silently open
//! network.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// What may be reached besides the internet, and what of this computer may not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Policy {
    /// The name servers QEMU's slirp forwards the machine's DNS to (`/etc/resolv.conf`): port 53 only.
    pub dns: Vec<IpAddr>,
    /// This computer's own addresses (a public address on an interface is still this computer).
    pub host: Vec<IpAddr>,
    /// The networks this computer reaches directly (each interface's address and prefix length): its neighbours on
    /// them are the home network even when the addresses are public — an IPv6 /64 from the provider, a public /29.
    pub nets: Vec<(IpAddr, u8)>,
}

/// Whether `ip` is inside the network `net`/`len` (both of the same family).
pub fn in_net(ip: IpAddr, net: IpAddr, len: u8) -> bool {
    match (canonical(ip), canonical(net)) {
        (IpAddr::V4(a), IpAddr::V4(n)) => {
            let len = len.min(32) as u32;
            let mask = if len == 0 { 0 } else { u32::MAX << (32 - len) };
            u32::from(a) & mask == u32::from(n) & mask
        }
        (IpAddr::V6(a), IpAddr::V6(n)) => {
            let len = len.min(128) as u32;
            let mask = if len == 0 { 0 } else { u128::MAX << (128 - len) };
            u128::from(a) & mask == u128::from(n) & mask
        }
        _ => false,
    }
}

/// Addresses that are not "the internet": this computer, the home network, and the special ranges.
pub fn is_local_v4(a: Ipv4Addr) -> bool {
    let o = a.octets();
    o[0] == 0 // "this network": 0.0.0.0 reaches this computer
        || a.is_private() // 10/8, 172.16/12, 192.168/16
        || a.is_loopback() // 127/8
        || a.is_link_local() // 169.254/16 (cloud metadata lives here too)
        || (o[0] == 100 && (o[1] & 0xc0) == 64) // 100.64/10, carrier-grade NAT and overlay VPNs
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // 192.0.0/24, protocol assignments
        || (o[0] == 198 && (o[1] & 0xfe) == 18) // 198.18/15, benchmarking (used by some local proxies)
        || a.is_multicast() // 224/4
        || o[0] >= 240 // 240/4 reserved, and the broadcast address
}

/// The IPv4 address an IPv6 address stands for: mapped (::ffff:a.b.c.d), compatible (::a.b.c.d), NAT64
/// (64:ff9b::a.b.c.d) and 6to4 (2002:aabb:ccdd::).
fn embedded_v4(a: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = a.segments();
    let tail = Ipv4Addr::new((s[6] >> 8) as u8, s[6] as u8, (s[7] >> 8) as u8, s[7] as u8);
    if let Some(v4) = a.to_ipv4_mapped() {
        return Some(v4);
    }
    if s[..6].iter().all(|&x| x == 0) && !(s[6] == 0 && s[7] <= 1) {
        return Some(tail);
    }
    if s[0] == 0x64 && s[1] == 0xff9b && s[2..6].iter().all(|&x| x == 0) {
        return Some(tail);
    }
    if s[0] == 0x2002 {
        return Some(Ipv4Addr::new((s[1] >> 8) as u8, s[1] as u8, (s[2] >> 8) as u8, s[2] as u8));
    }
    None
}

pub fn is_local_v6(a: Ipv6Addr) -> bool {
    if let Some(v4) = embedded_v4(a) {
        return is_local_v4(v4);
    }
    let s0 = a.segments()[0];
    a.is_unspecified()
        || a.is_loopback()
        || (s0 & 0xffc0) == 0xfe80 // link-local
        || (s0 & 0xffc0) == 0xfec0 // site-local (deprecated, still routed by some networks)
        || (s0 & 0xfe00) == 0xfc00 // unique-local (the home network's own IPv6)
        || (s0 & 0xff00) == 0xff00 // multicast
}

/// One IPv4 or IPv6 address, the mapped forms folded into IPv4.
fn canonical(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(a) => a.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(ip),
        v4 => v4,
    }
}

/// Whether the machine's network may reach `ip:port`.
/// Whether a connection (`connect`: TCP, or a UDP socket tied to one address) may reach `ip:port`. A name server of
/// this computer's (`resolv.conf`) is reachable this way only when it is this computer's own (127.0.0.53, the system's
/// resolver): a name server on the home network (the router) only gets DNS questions, one datagram at a time
/// (`allowed_datagram`), never a stream of whatever.
pub fn allowed(p: &Policy, ip: IpAddr, port: u16) -> bool {
    let ip = canonical(ip);
    if port == 53 && ip.is_loopback() && p.dns.iter().any(|d| canonical(*d) == ip) {
        return true;
    }
    reachable(p, ip)
}

/// Whether a datagram may go to `ip:port`: as `allowed`, and a DNS question to a name server of `resolv.conf`.
pub fn allowed_datagram(p: &Policy, ip: IpAddr, port: u16, data: &[u8]) -> bool {
    let ip = canonical(ip);
    if port == 53 && p.dns.iter().any(|d| canonical(*d) == ip) {
        return is_dns_query(data);
    }
    allowed(p, ip, port)
}

/// A plain DNS question (RFC 1035): a 12-byte header asking (QR 0, standard query), one question, no answers, at most
/// one extra record (EDNS), and a name of labels up to 63 bytes ending in the root — not a tunnel of arbitrary bytes
/// dressed as DNS (a question still carries a name: what remains is noted in the README).
pub fn is_dns_query(b: &[u8]) -> bool {
    if b.len() < 17 || b.len() > 512 + 11 {
        return false;
    }
    let flags = u16::from_be_bytes([b[2], b[3]]);
    let (qd, an, ns, ar) = (u16::from_be_bytes([b[4], b[5]]), u16::from_be_bytes([b[6], b[7]]), u16::from_be_bytes([b[8], b[9]]), u16::from_be_bytes([b[10], b[11]]));
    if flags & 0x8000 != 0 || (flags >> 11) & 0xf != 0 || qd != 1 || an != 0 || ns != 0 || ar > 1 {
        return false;
    }
    let mut i = 12;
    loop {
        let Some(&l) = b.get(i) else { return false };
        if l == 0 {
            return b.len() >= i + 5;
        }
        if l > 63 {
            return false;
        }
        i += 1 + l as usize;
    }
}

/// Whether an address is on the internet (not this computer, its networks, nor the special ranges).
fn reachable(p: &Policy, ip: IpAddr) -> bool {
    let ip = canonical(ip);
    if p.host.iter().any(|h| canonical(*h) == ip) {
        return false;
    }
    // a network of length 0 would be "everything": never one of an interface, and never a reason to refuse it all
    if p.nets.iter().any(|(n, len)| *len > 0 && in_net(ip, *n, *len)) {
        return false;
    }
    match ip {
        IpAddr::V4(a) => !is_local_v4(a),
        IpAddr::V6(a) => !is_local_v6(a),
    }
}

/// The name servers in a resolv.conf.
pub fn parse_resolv(text: &str) -> Vec<IpAddr> {
    text.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            (w.next() == Some("nameserver")).then(|| w.next()).flatten()
        })
        // a scoped IPv6 server ("fe80::1%wlan0"): the address part
        .filter_map(|a| a.split('%').next().and_then(|a| a.parse().ok()))
        .collect()
}

// ------------------------------------------------------------------ the calls QEMU makes

/// The address a socket call is aimed at, if it is an internet one (other families — Unix sockets for QMP, VNC and
/// the guest agent, vsock — pass).
///
/// # Safety
/// `addr` is null or points at `len` readable bytes, as the C calls promise.
unsafe fn target(addr: *const libc::sockaddr, len: libc::socklen_t) -> Option<(IpAddr, u16)> {
    if addr.is_null() || (len as usize) < std::mem::size_of::<libc::sa_family_t>() {
        return None;
    }
    match (*addr).sa_family as libc::c_int {
        libc::AF_INET if len as usize >= std::mem::size_of::<libc::sockaddr_in>() => {
            let a = &*(addr as *const libc::sockaddr_in);
            Some((IpAddr::V4(Ipv4Addr::from(u32::from_be(a.sin_addr.s_addr))), u16::from_be(a.sin_port)))
        }
        libc::AF_INET6 if len as usize >= std::mem::size_of::<libc::sockaddr_in6>() => {
            let a = &*(addr as *const libc::sockaddr_in6);
            Some((IpAddr::V6(Ipv6Addr::from(a.sin6_addr.s6_addr)), u16::from_be(a.sin6_port)))
        }
        // an internet family with a short address: the kernel refuses it anyway; refusing here keeps it simple
        libc::AF_INET | libc::AF_INET6 => Some((IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0)),
        _ => None,
    }
}

/// Networks reached through a VPN interface (`/proc/net/route`): an interface whose name starts with one of
/// `vpn_names` (tun, wg…), every route but the default one (a VPN that carries everything is the way to the internet;
/// the networks it adds are someone's private network — the office, the home server).
pub fn vpn_routes_v4(table: &str, vpn_names: &[String]) -> Vec<(IpAddr, u8)> {
    // little-endian words: 0100A8C0 is 192.168.0.1
    let hex = |s: &str| u32::from_str_radix(s, 16).ok().map(|v| Ipv4Addr::from(v.to_le_bytes()));
    table
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 8 || !vpn_names.iter().any(|v| f[0].starts_with(v.as_str())) {
                return None;
            }
            let (dest, mask) = (hex(f[1])?, hex(f[7])?);
            let len = u32::from(mask).count_ones() as u8;
            (len > 0).then_some((IpAddr::V4(dest), len))
        })
        .collect()
}

/// As `vpn_routes_v4`, from `/proc/net/ipv6_route` (destination, length in hex, …, interface last).
pub fn vpn_routes_v6(table: &str, vpn_names: &[String]) -> Vec<(IpAddr, u8)> {
    table
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 10 || !vpn_names.iter().any(|v| f[9].starts_with(v.as_str())) {
                return None;
            }
            let dest = u128::from_str_radix(f[0], 16).ok()?;
            let len = u8::from_str_radix(f[1], 16).ok()?;
            (len > 0).then_some((IpAddr::V6(Ipv6Addr::from(dest)), len))
        })
        .collect()
}

/// The provider usually delegates a whole prefix (a /56, a /48) and the home has several /64s in it: each global
/// IPv6 network of this computer counts as that wider one (`len`).
pub fn widen_v6(nets: &[(IpAddr, u8)], len: u8) -> Vec<(IpAddr, u8)> {
    nets.iter()
        .filter(|(ip, l)| matches!(ip, IpAddr::V6(a) if !is_local_v6(*a)) && *l > len && len > 0)
        .map(|(ip, _)| (*ip, len))
        .collect()
}

/// "203.0.113.7, 2001:db8::/48" — addresses and networks to refuse besides the rest (the router's public address,
/// networks the person names).
pub fn parse_extra(s: &str) -> Vec<(IpAddr, u8)> {
    s.split([',', ' ', '\n'])
        .filter(|x| !x.is_empty())
        .filter_map(|x| {
            let (a, l) = x.split_once('/').map(|(a, l)| (a, l.parse().ok())).unwrap_or((x, None));
            let ip: IpAddr = a.trim().parse().ok()?;
            Some((ip, l.unwrap_or(if ip.is_ipv4() { 32 } else { 128 })))
        })
        .collect()
}

/// The prefix length a netmask stands for (its leading ones).
fn mask_len(mask: IpAddr) -> u8 {
    match mask {
        IpAddr::V4(m) => u32::from(m).leading_ones() as u8,
        IpAddr::V6(m) => u128::from(m).leading_ones() as u8,
    }
}

/// This computer's addresses and the networks they sit on, right now.
fn host_addrs() -> (Vec<IpAddr>, Vec<(IpAddr, u8)>) {
    let (mut addrs, mut nets) = (vec![], vec![]);
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 {
            return (addrs, nets);
        }
        let mut cur = list;
        let size = std::mem::size_of::<libc::sockaddr_in6>() as libc::socklen_t;
        while !cur.is_null() {
            let ifa = &*cur;
            // getifaddrs gives a whole sockaddr_in or sockaddr_in6 for each family; `target` reads only that much
            if let Some((ip, _)) = target(ifa.ifa_addr, size) {
                addrs.push(ip);
                if let Some((mask, _)) = target(ifa.ifa_netmask, size) {
                    nets.push((ip, mask_len(mask)));
                }
            }
            cur = ifa.ifa_next;
        }
        libc::freeifaddrs(list);
    }
    (addrs, nets)
}

#[cfg_attr(test, allow(dead_code))]
fn read_policy() -> Policy {
    let dns = std::fs::read_to_string("/etc/resolv.conf").map(|t| parse_resolv(&t)).unwrap_or_default();
    let (host, mut nets) = host_addrs();
    // what VirtualDesk passes on (from its settings and from the router): see `netconf.rs` there
    let v6_len = std::env::var("KALANGO_NETGUARD_PREFIXO_IPV6").ok().and_then(|v| v.parse().ok()).unwrap_or(56);
    let vpn: Vec<String> = std::env::var("KALANGO_NETGUARD_VPN")
        .unwrap_or_else(|_| "tun,wg,tap,tailscale,zt,ppp,nebula".into())
        .split(',')
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    let wide = widen_v6(&nets, v6_len);
    nets.extend(wide);
    nets.extend(vpn_routes_v4(&std::fs::read_to_string("/proc/net/route").unwrap_or_default(), &vpn));
    nets.extend(vpn_routes_v6(&std::fs::read_to_string("/proc/net/ipv6_route").unwrap_or_default(), &vpn));
    nets.extend(parse_extra(&std::env::var("KALANGO_NETGUARD_BLOQUEAR").unwrap_or_default()));
    Policy { dns, host, nets }
}

/// How long a read of the name servers and of the interfaces is kept: a datagram stream (a game, a video call, DNS)
/// calls sendto thousands of times a second, and reading both each time cost ~0.85 ms per datagram. A network
/// change (another Wi-Fi) is seen within this time.
const POLICY_TTL: std::time::Duration = std::time::Duration::from_secs(2);

#[cfg_attr(test, allow(dead_code))]
fn current_policy() -> std::sync::Arc<Policy> {
    use std::sync::{Arc, Mutex};
    static CACHE: Mutex<Option<(std::time::Instant, Arc<Policy>)>> = Mutex::new(None);
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match g.as_ref() {
        Some((at, p)) if at.elapsed() < POLICY_TTL => p.clone(),
        _ => {
            let p = Arc::new(read_policy());
            *g = Some((std::time::Instant::now(), p.clone()));
            p
        }
    }
}

/// Whether a call to `addr` must be refused (and noted in the log VirtualDesk named, for the machine's settings).
///
/// # Safety
/// As [`target`].
#[cfg_attr(test, allow(dead_code))]
unsafe fn refuse(addr: *const libc::sockaddr, len: libc::socklen_t, data: Option<&[u8]>) -> bool {
    let Some((ip, port)) = target(addr, len) else { return false };
    // a panic must not cross into C: when anything goes wrong, refuse
    let ok = std::panic::catch_unwind(|| match data {
        Some(d) => allowed_datagram(&current_policy(), ip, port, d),
        None => allowed(&current_policy(), ip, port),
    })
    .unwrap_or(false);
    if !ok {
        if let Some(log) = std::env::var_os("KALANGO_NETGUARD_LOG") {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
                let _ = writeln!(f, "{} {ip} {port}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0));
            }
        }
        *libc::__errno_location() = libc::ENETUNREACH;
    }
    !ok
}

/// The C library's own function, found past this library.
///
/// # Safety
/// `T` is the function's real type.
#[cfg_attr(test, allow(dead_code))]
unsafe fn real<T: Copy>(name: &std::ffi::CStr) -> Option<T> {
    let p = libc::dlsym(libc::RTLD_NEXT, name.as_ptr());
    (!p.is_null()).then(|| std::mem::transmute_copy(&p))
}

#[cfg(not(test))]
mod exported {
    use super::*;
    use libc::{c_int, c_uint, mmsghdr, msghdr, size_t, sockaddr, socklen_t, ssize_t};

    type Connect = unsafe extern "C" fn(c_int, *const sockaddr, socklen_t) -> c_int;
    type SendTo = unsafe extern "C" fn(c_int, *const libc::c_void, size_t, c_int, *const sockaddr, socklen_t) -> ssize_t;
    type SendMsg = unsafe extern "C" fn(c_int, *const msghdr, c_int) -> ssize_t;
    type SendMmsg = unsafe extern "C" fn(c_int, *mut mmsghdr, c_uint, c_int) -> c_int;

    /// The bytes a message carries (its pieces together; enough to read a DNS question).
    unsafe fn gathered(m: &msghdr) -> Vec<u8> {
        let mut out = vec![];
        if m.msg_iov.is_null() {
            return out;
        }
        for i in 0..m.msg_iovlen {
            let v = &*m.msg_iov.add(i);
            if !v.iov_base.is_null() {
                out.extend_from_slice(std::slice::from_raw_parts(v.iov_base as *const u8, v.iov_len.min(2048)));
            }
            if out.len() > 2048 {
                break;
            }
        }
        out
    }

    fn missing() -> c_int {
        unsafe { *libc::__errno_location() = libc::ENOSYS };
        -1
    }

    /// # Safety
    /// As the C library's `connect`.
    #[no_mangle]
    pub unsafe extern "C" fn connect(fd: c_int, addr: *const sockaddr, len: socklen_t) -> c_int {
        if refuse(addr, len, None) {
            return -1;
        }
        match real::<Connect>(c"connect") {
            Some(f) => f(fd, addr, len),
            None => missing(),
        }
    }

    /// # Safety
    /// As the C library's `sendto`.
    #[no_mangle]
    pub unsafe extern "C" fn sendto(fd: c_int, buf: *const libc::c_void, n: size_t, flags: c_int, addr: *const sockaddr, len: socklen_t) -> ssize_t {
        let data = if buf.is_null() { &[][..] } else { std::slice::from_raw_parts(buf as *const u8, n) };
        if refuse(addr, len, Some(data)) {
            return -1;
        }
        match real::<SendTo>(c"sendto") {
            Some(f) => f(fd, buf, n, flags, addr, len),
            None => missing() as ssize_t,
        }
    }

    /// # Safety
    /// As the C library's `sendmsg`.
    #[no_mangle]
    pub unsafe extern "C" fn sendmsg(fd: c_int, msg: *const msghdr, flags: c_int) -> ssize_t {
        if !msg.is_null() && refuse((*msg).msg_name as *const sockaddr, (*msg).msg_namelen, Some(&gathered(&*msg))) {
            return -1;
        }
        match real::<SendMsg>(c"sendmsg") {
            Some(f) => f(fd, msg, flags),
            None => missing() as ssize_t,
        }
    }

    /// # Safety
    /// As the C library's `sendmmsg`.
    #[no_mangle]
    pub unsafe extern "C" fn sendmmsg(fd: c_int, v: *mut mmsghdr, n: c_uint, flags: c_int) -> c_int {
        for i in 0..n as usize {
            if v.is_null() {
                break;
            }
            let h = &(*v.add(i)).msg_hdr;
            if refuse(h.msg_name as *const sockaddr, h.msg_namelen, Some(&gathered(h))) {
                return -1;
            }
        }
        match real::<SendMmsg>(c"sendmmsg") {
            Some(f) => f(fd, v, n, flags),
            None => missing(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p() -> Policy {
        Policy { dns: vec!["127.0.0.53".parse().unwrap(), "192.168.0.1".parse().unwrap()], host: vec!["203.0.113.7".parse().unwrap()], nets: vec![] }
    }
    fn ok(ip: &str, port: u16) -> bool {
        allowed(&p(), ip.parse().unwrap(), port)
    }

    #[test]
    fn the_internet_is_reachable() {
        for ip in ["1.1.1.1", "8.8.8.8", "93.184.215.14", "2606:4700:4700::1111", "2001:4860:4860::8888", "::ffff:1.1.1.1", "64:ff9b::808:808"] {
            assert!(ok(ip, 443), "{ip}");
        }
    }

    #[test]
    fn the_home_network_and_this_computer_are_not() {
        for ip in [
            "10.0.0.1", "10.0.2.2", "172.16.0.1", "172.31.255.254", "172.17.0.1", "192.168.0.1", "192.168.1.50", "127.0.0.1", "127.0.0.53",
            "0.0.0.0", "169.254.169.254", "100.64.0.1", "100.127.255.254", "192.0.0.10", "198.18.0.1", "224.0.0.251", "239.255.255.250",
            "255.255.255.255", "240.0.0.1", "::", "::1", "fe80::1", "fd00::1", "fc12::1", "fec0::1", "ff02::fb", "::ffff:192.168.0.1",
            "::ffff:127.0.0.1", "::192.168.0.1", "64:ff9b::c0a8:1", "2002:c0a8:1::1", "203.0.113.7", "::ffff:203.0.113.7",
        ] {
            assert!(!ok(ip, 80), "{ip}");
        }
        // the edges of the ranges stay on the internet
        for ip in ["172.15.255.255", "172.32.0.1", "100.63.255.255", "100.128.0.1", "198.17.255.255", "198.20.0.1", "11.0.0.1", "192.169.0.1"] {
            assert!(ok(ip, 80), "{ip}");
        }
    }

    /// A DNS question for example.com (A, with an EDNS record).
    fn query() -> Vec<u8> {
        let mut q = vec![0x12, 0x34, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 1];
        q.extend_from_slice(b"\x07example\x03com\x00\x00\x01\x00\x01");
        q.extend_from_slice(&[0, 0, 41, 4, 208, 0, 0, 0, 0, 0, 0]);
        q
    }

    #[test]
    fn dns_goes_only_to_the_name_servers_and_only_as_questions() {
        let d = |ip: &str, data: &[u8]| allowed_datagram(&p(), ip.parse().unwrap(), 53, data);
        assert!(d("192.168.0.1", &query()), "a question to the router's name server");
        assert!(d("::ffff:192.168.0.1", &query()));
        assert!(!d("192.168.0.1", b"GET / HTTP/1.1\r\nHost: x\r\n\r\n"), "anything else on port 53 is not DNS");
        let mut answer = query();
        answer[2] |= 0x80;
        assert!(!d("192.168.0.1", &answer), "an answer is not a question");
        let mut two = query();
        two[5] = 2;
        assert!(!d("192.168.0.1", &two), "one question only");
        assert!(!d("192.168.0.2", &query()), "not a name server of resolv.conf");
        // a stream (TCP) to the router's port 53 is not allowed; the system's own resolver (loopback) is
        assert!(!ok("192.168.0.1", 53));
        assert!(ok("127.0.0.53", 53));
        assert!(!ok("127.0.0.53", 80));
        assert!(!ok("192.168.0.1", 80));
        assert!(!allowed_datagram(&p(), "192.168.0.1".parse().unwrap(), 80, &query()), "a question elsewhere is not DNS");
        assert!(!ok("127.0.0.1", 53));
        assert!(!ok("192.168.0.2", 53));
    }

    #[test]
    fn resolv_conf_is_read() {
        let t = "# generated\nnameserver 127.0.0.53\noptions edns0\nnameserver fe80::1%wlan0\nsearch home\nnameserver bad\n";
        assert_eq!(parse_resolv(t), vec!["127.0.0.53".parse::<IpAddr>().unwrap(), "fe80::1".parse().unwrap()]);
    }

    #[test]
    fn socket_addresses_are_read_from_the_c_structs() {
        unsafe {
            let mut a: libc::sockaddr_in = std::mem::zeroed();
            a.sin_family = libc::AF_INET as libc::sa_family_t;
            a.sin_port = 8080u16.to_be();
            a.sin_addr.s_addr = u32::from(Ipv4Addr::new(192, 168, 0, 17)).to_be();
            let t = target(&a as *const _ as *const libc::sockaddr, std::mem::size_of::<libc::sockaddr_in>() as u32);
            assert_eq!(t, Some(("192.168.0.17".parse().unwrap(), 8080)));
            let mut u: libc::sockaddr_un = std::mem::zeroed();
            u.sun_family = libc::AF_UNIX as libc::sa_family_t;
            assert_eq!(target(&u as *const _ as *const libc::sockaddr, std::mem::size_of::<libc::sockaddr_un>() as u32), None);
            // a short internet address is refused, not misread
            assert_eq!(target(&a as *const _ as *const libc::sockaddr, 4), Some((IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0)));
        }
    }

    #[test]
    fn this_computer_s_own_addresses_are_found() {
        let (addrs, nets) = host_addrs();
        assert!(addrs.iter().any(|a| a.is_loopback()));
        assert!(nets.iter().any(|(n, len)| n.is_loopback() && (*len == 8 || *len == 128)), "{nets:?}");
    }

    #[test]
    fn neighbours_on_this_computer_s_networks_are_not_the_internet() {
        // an interface with a provider's IPv6 /64 and one on a public /29: their neighbours are the home network
        let p = Policy {
            dns: vec![],
            host: vec!["2001:db8:1:2::10".parse().unwrap(), "198.51.100.10".parse().unwrap()],
            nets: vec![("2001:db8:1:2::10".parse().unwrap(), 64), ("198.51.100.10".parse().unwrap(), 29), ("::".parse().unwrap(), 0)],
        };
        let ok = |ip: &str| allowed(&p, ip.parse().unwrap(), 443);
        assert!(!ok("2001:db8:1:2::1"), "the router on the /64");
        assert!(!ok("2001:db8:1:2:abcd:ef01:2345:6789"), "a neighbour on the /64");
        assert!(!ok("198.51.100.9") && !ok("198.51.100.14"), "neighbours on the /29");
        assert!(ok("2001:db8:1:3::1"), "the next /64 is the internet");
        assert!(ok("198.51.100.16"), "past the /29");
        assert!(ok("2606:4700:4700::1111"), "a /0 network never refuses everything");
    }

    #[test]
    fn vpn_networks_are_refused_but_not_a_vpn_that_carries_everything() {
        let vpn = vec!["wg".to_string(), "tun".to_string()];
        let v4 = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
            wlp41s0\t00000000\t0100A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
            wg0\t00000000\t00000000\t0001\t0\t0\t0\t00000000\t0\t0\t0\n\
            wg0\t0000080A\t00000000\t0001\t0\t0\t0\t0000FFFF\t0\t0\t0\n\
            tun0\t0071338D\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0\n";
        let r = vpn_routes_v4(v4, &vpn);
        assert_eq!(r, vec![("10.8.0.0".parse().unwrap(), 16), ("141.51.113.0".parse().unwrap(), 24)]);
        let v6 = "fd7a115c000000000000000000000000 30 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 tailscale0\n\
            20010db8000100000000000000000000 30 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 wg0\n\
            00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 00000400 00000001 00000000 00000003 wg0\n";
        assert_eq!(vpn_routes_v6(v6, &vpn), vec![("2001:db8:1::".parse().unwrap(), 48)]);
        // a public network behind the VPN is refused; the internet beside it is not
        let p = Policy { dns: vec![], host: vec![], nets: r };
        assert!(!allowed(&p, "141.51.113.20".parse().unwrap(), 443));
        assert!(allowed(&p, "141.51.114.20".parse().unwrap(), 443));
    }

    #[test]
    fn the_delegated_ipv6_prefix_and_named_networks_are_refused() {
        let nets = vec![("2001:db8:1:2::10".parse().unwrap(), 64), ("fe80::1".parse().unwrap(), 64), ("192.168.0.17".parse().unwrap(), 24)];
        let wide = widen_v6(&nets, 56);
        assert_eq!(wide, vec![("2001:db8:1:2::10".parse().unwrap(), 56)]);
        let p = Policy { dns: vec![], host: vec![], nets: [nets, wide, parse_extra("203.0.113.7, 2001:db8:9::/48")].concat() };
        let ok = |ip: &str| allowed(&p, ip.parse().unwrap(), 443);
        assert!(!ok("2001:db8:1:7::1"), "another /64 of the same /56 (another room's network)");
        assert!(ok("2001:db8:1:100::1"), "past the /56");
        assert!(!ok("203.0.113.7"), "the router's public address");
        assert!(!ok("2001:db8:9:1::5"));
        assert_eq!(parse_extra("nada, 10.0.0.0/8"), vec![("10.0.0.0".parse().unwrap(), 8)]);
    }

    #[test]
    fn netmasks_are_prefix_lengths() {
        assert_eq!(mask_len("255.255.255.0".parse().unwrap()), 24);
        assert_eq!(mask_len("ffff:ffff:ffff:ffff::".parse().unwrap()), 64);
        assert!(in_net("10.1.2.3".parse().unwrap(), "10.1.0.0".parse().unwrap(), 16));
        assert!(!in_net("10.2.0.1".parse().unwrap(), "10.1.0.0".parse().unwrap(), 16));
        assert!(!in_net("10.1.2.3".parse().unwrap(), "fe80::1".parse().unwrap(), 10), "different families");
    }
}
