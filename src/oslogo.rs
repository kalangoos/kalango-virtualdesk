//! Which system a machine runs, for showing its mark. The marks come from Simple Icons (CC0-1.0; each mark belongs to
//! its owner and is used only to say which system it is). KalangoOS shows its own symbol, and so does any system
//! without a mark (unknown, an imported disk).

/// The marks the app carries: (id, the file's bytes).
pub const LOGOS: &[(&str, &[u8])] = &[
    ("ubuntu", include_bytes!("../assets/os/ubuntu.svg")),
    ("debian", include_bytes!("../assets/os/debian.svg")),
    ("fedora", include_bytes!("../assets/os/fedora.svg")),
    ("alpinelinux", include_bytes!("../assets/os/alpinelinux.svg")),
    ("archlinux", include_bytes!("../assets/os/archlinux.svg")),
    ("opensuse", include_bytes!("../assets/os/opensuse.svg")),
    ("linuxmint", include_bytes!("../assets/os/linuxmint.svg")),
    ("elementary", include_bytes!("../assets/os/elementary.svg")),
    ("kalilinux", include_bytes!("../assets/os/kalilinux.svg")),
    ("freebsd", include_bytes!("../assets/os/freebsd.svg")),
    ("kalangoos", include_bytes!("../assets/os/kalangoos.png")),
];

/// The mark for a system's name, file name or volume label ("Debian 13", "Fedora-WS-Live-43", "ARCH_202611").
pub fn os_id(text: &str) -> &'static str {
    let t = text.to_lowercase();
    let has = |k: &str| t.contains(k);
    if has("kalango") {
        "kalangoos"
    } else if has("ubuntu") || has("kubuntu") || has("xubuntu") {
        "ubuntu"
    } else if has("debian") {
        "debian"
    } else if has("fedora") {
        "fedora"
    } else if has("alpine") {
        "alpinelinux"
    } else if has("arch") && !has("search") {
        "archlinux"
    } else if has("opensuse") || has("suse") || has("tumbleweed") || has("leap") {
        "opensuse"
    } else if has("mint") {
        "linuxmint"
    } else if has("elementary") {
        "elementary"
    } else if has("kali") {
        "kalilinux"
    } else if has("freebsd") {
        "freebsd"
    } else {
        "kalangoos"
    }
}

/// The bytes of a mark (KalangoOS's when the id is unknown).
pub fn bytes(id: &str) -> &'static [u8] {
    LOGOS.iter().find(|(i, _)| *i == id).or_else(|| LOGOS.iter().find(|(i, _)| *i == "kalangoos")).map(|(_, b)| *b).unwrap_or(&[])
}

/// An ISO 9660 image's volume label (32 bytes at 0x8028), e.g. "Fedora-WS-Live-43-1-6", "ARCH_202611".
pub fn iso_label(path: &std::path::Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    f.seek(SeekFrom::Start(0x8000)).ok()?;
    let mut b = [0u8; 72];
    f.read_exact(&mut b).ok()?;
    if &b[1..6] != b"CD001" {
        return None;
    }
    let l = String::from_utf8_lossy(&b[40..72]).trim().to_string();
    (!l.is_empty()).then_some(l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn systems_get_their_marks() {
        assert_eq!(os_id("Debian 13"), "debian");
        assert_eq!(os_id("Fedora-WS-Live-43-1-6"), "fedora");
        assert_eq!(os_id("alpine-virt-3.24.4-x86_64.iso"), "alpinelinux");
        assert_eq!(os_id("ARCH_202611"), "archlinux");
        assert_eq!(os_id("Linux Mint 22"), "linuxmint");
        assert_eq!(os_id("openSUSE Tumbleweed"), "opensuse");
        assert_eq!(os_id("Windows 11"), "kalangoos", "no mark: the KalangoOS symbol");
        assert_eq!(os_id(""), "kalangoos");
        for (id, b) in LOGOS {
            assert!(!b.is_empty(), "{id}");
        }
    }

    #[test]
    fn the_test_image_has_a_label() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/iso/alpine-virt-3.24.4-x86_64.iso");
        if p.exists() {
            let l = iso_label(&p).unwrap();
            assert_eq!(os_id(&l), "alpinelinux", "{l}");
        }
    }
}
