//! Free systems to download: each comes from its project's official server and is checked against the SHA-256 the
//! project publishes before any machine uses it. Versions are found at download time (the newest file that matches),
//! so the list does not go stale with every release.

use crate::i18n::{n_, tr, trf};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[derive(Clone, Copy, Debug)]
pub enum Source {
    /// A checksum file (`hash  file` or `SHA256 (file) = hash` lines) next to the images; the newest file named
    /// `prefix…suffix` is taken.
    Sums { dir: &'static str, sums: &'static str, prefix: &'static str, suffix: &'static str },
    /// A folder listing that holds the checksum file (its name changes per build).
    Listing { dir: &'static str, sums_prefix: &'static str, sums_suffix: &'static str, prefix: &'static str, suffix: &'static str },
    /// Alpine's release description (YAML with `iso:` and `sha256:` per flavor).
    AlpineYaml { yaml: &'static str, flavor: &'static str },
    /// Shown but not downloadable yet.
    NotYet,
}

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    /// token of the tile's colour, and the letter on it (kept with each system for the design scripts and a fallback
    /// tile; the screens show the system's own mark)
    #[allow(dead_code)]
    pub color: &'static str,
    #[allow(dead_code)]
    pub letter: &'static str,
    pub size_hint: &'static str,
    pub source: Source,
    /// suggested resources: cpus, memory MB, disk GB
    pub cpus: u32,
    pub memory_mb: u64,
    pub disk_gb: u64,
}

pub const CATALOG: &[Entry] = &[
    Entry {
        id: "kalangoos",
        name: "KalangoOS",
        desc: n_("Not published yet"),
        color: "accent",
        letter: "K",
        size_hint: "",
        source: Source::NotYet,
        cpus: 4,
        memory_mb: 8192,
        disk_gb: 64,
    },
    Entry {
        id: "ubuntu",
        name: "Ubuntu 26.04 LTS",
        desc: n_("Desktop"),
        color: "coral",
        letter: "U",
        size_hint: "6 GB",
        source: Source::Sums { dir: "https://releases.ubuntu.com/26.04/", sums: "SHA256SUMS", prefix: "ubuntu-26.04", suffix: "-desktop-amd64.iso" },
        cpus: 2,
        memory_mb: 4096,
        disk_gb: 40,
    },
    Entry {
        id: "fedora",
        name: "Fedora 43",
        desc: n_("Workstation"),
        color: "blue",
        letter: "F",
        size_hint: "2,6 GB",
        source: Source::Listing {
            dir: "https://download.fedoraproject.org/pub/fedora/linux/releases/43/Workstation/x86_64/iso/",
            sums_prefix: "Fedora-Workstation-43-",
            sums_suffix: "-CHECKSUM",
            prefix: "Fedora-Workstation-Live-43",
            suffix: ".iso",
        },
        cpus: 2,
        memory_mb: 4096,
        disk_gb: 40,
    },
    Entry {
        id: "debian",
        name: "Debian 13",
        desc: n_("Network install"),
        color: "red",
        letter: "D",
        size_hint: "750 MB",
        source: Source::Sums {
            dir: "https://cdimage.debian.org/debian-cd/current/amd64/iso-cd/",
            sums: "SHA256SUMS",
            prefix: "debian-13",
            suffix: "-amd64-netinst.iso",
        },
        cpus: 2,
        memory_mb: 2048,
        disk_gb: 20,
    },
    Entry {
        id: "mint",
        name: "Linux Mint 22",
        desc: n_("Cinnamon"),
        color: "teal",
        letter: "M",
        size_hint: "2,9 GB",
        source: Source::Sums {
            dir: "https://mirrors.edge.kernel.org/linuxmint/stable/22.2/",
            sums: "sha256sum.txt",
            prefix: "linuxmint-22",
            suffix: "-cinnamon-64bit.iso",
        },
        cpus: 2,
        memory_mb: 4096,
        disk_gb: 40,
    },
    Entry {
        id: "alpine",
        name: "Alpine",
        desc: n_("Virtual · tiny"),
        color: "purple",
        letter: "A",
        size_hint: "70 MB",
        source: Source::AlpineYaml {
            yaml: "https://dl-cdn.alpinelinux.org/alpine/latest-stable/releases/x86_64/latest-releases.yaml",
            flavor: "alpine-virt",
        },
        cpus: 1,
        memory_mb: 512,
        disk_gb: 8,
    },
    Entry {
        id: "arch",
        name: "Arch Linux",
        desc: n_("Installer"),
        color: "blue",
        letter: "A",
        size_hint: "1,4 GB",
        source: Source::Sums {
            dir: "https://geo.mirror.pkgbuild.com/iso/latest/",
            sums: "sha256sums.txt",
            prefix: "archlinux-20",
            suffix: "-x86_64.iso",
        },
        cpus: 2,
        memory_mb: 2048,
        disk_gb: 20,
    },
    Entry {
        id: "opensuse",
        name: "openSUSE Tumbleweed",
        desc: n_("Network install"),
        color: "teal",
        letter: "O",
        size_hint: "200 MB",
        source: Source::Sums {
            dir: "https://download.opensuse.org/tumbleweed/iso/",
            sums: "openSUSE-Tumbleweed-NET-x86_64-Current.iso.sha256",
            prefix: "openSUSE-Tumbleweed-NET-x86_64",
            suffix: ".iso",
        },
        cpus: 2,
        memory_mb: 2048,
        disk_gb: 20,
    },
];

/// (sha256, file) pairs from a checksum file in either common format.
pub fn parse_sums(text: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    for l in text.lines() {
        let l = l.trim();
        if let Some(rest) = l.strip_prefix("SHA256 (") {
            if let Some((file, hash)) = rest.split_once(") = ") {
                out.push((hash.trim().to_lowercase(), file.to_string()));
            }
        } else if let Some((hash, file)) = l.split_once(char::is_whitespace) {
            if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
                out.push((hash.to_lowercase(), file.trim().trim_start_matches('*').to_string()));
            }
        }
    }
    out
}

/// Compares names with their numbers as numbers ("22.10" after "22.9").
pub fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let split = |s: &str| -> Vec<(String, u64)> {
        let mut v = vec![];
        let mut text = String::new();
        let mut num = String::new();
        for c in s.chars() {
            if c.is_ascii_digit() {
                num.push(c);
            } else {
                if !num.is_empty() {
                    v.push((std::mem::take(&mut text), num.parse().unwrap_or(0)));
                    num.clear();
                }
                text.push(c);
            }
        }
        v.push((text, num.parse().unwrap_or(0)));
        v
    };
    split(a).cmp(&split(b))
}

pub fn pick<'a>(list: &'a [(String, String)], prefix: &str, suffix: &str) -> Option<&'a (String, String)> {
    list.iter().filter(|(_, f)| f.starts_with(prefix) && f.ends_with(suffix)).max_by(|a, b| version_cmp(&a.1, &b.1))
}

/// The `iso` and `sha256` of one flavor in Alpine's YAML.
pub fn parse_alpine(yaml: &str, flavor: &str) -> Option<(String, String)> {
    let mut in_flavor = false;
    let (mut iso, mut sha) = (None, None);
    for l in yaml.lines() {
        let t = l.trim().trim_start_matches("- ").trim();
        if let Some(f) = t.strip_prefix("flavor:") {
            if in_flavor && iso.is_some() {
                break;
            }
            in_flavor = f.trim() == flavor;
            continue;
        }
        if in_flavor {
            if let Some(v) = t.strip_prefix("iso:") {
                iso = Some(v.trim().to_string());
            } else if let Some(v) = t.strip_prefix("sha256:") {
                sha = Some(v.trim().to_string());
            }
        }
    }
    Some((sha?, iso?))
}

fn fetch(url: &str) -> Result<String, String> {
    let out =
        Command::new("curl").args(["-fsSL", "--max-time", "30", url]).output().map_err(|e| trf("curl did not run: {e}", &[("e", e.to_string())]))?;
    if !out.status.success() {
        return Err(trf("The server did not answer ({u}).", &[("u", url.to_string())]));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Where to download from and the hash to expect: (url, file name, sha256).
pub fn resolve(e: &Entry) -> Result<(String, String, String), String> {
    match e.source {
        Source::Sums { dir, sums, prefix, suffix } => {
            let list = parse_sums(&fetch(&format!("{dir}{sums}"))?);
            let (h, f) = pick(&list, prefix, suffix).ok_or_else(|| tr("No matching image was found on the server.").to_string())?;
            Ok((format!("{dir}{f}"), f.clone(), h.clone()))
        }
        Source::Listing { dir, sums_prefix, sums_suffix, prefix, suffix } => {
            let html = fetch(dir)?;
            let mut names: Vec<String> =
                html.split('"').filter(|s| s.starts_with(sums_prefix) && s.ends_with(sums_suffix) && !s.contains('/')).map(String::from).collect();
            names.sort_by(|a, b| version_cmp(a, b));
            let sums = names.pop().ok_or_else(|| tr("No matching image was found on the server.").to_string())?;
            let list = parse_sums(&fetch(&format!("{dir}{sums}"))?);
            let (h, f) = pick(&list, prefix, suffix).ok_or_else(|| tr("No matching image was found on the server.").to_string())?;
            Ok((format!("{dir}{f}"), f.clone(), h.clone()))
        }
        Source::AlpineYaml { yaml, flavor } => {
            let (h, f) = parse_alpine(&fetch(yaml)?, flavor).ok_or_else(|| tr("No matching image was found on the server.").to_string())?;
            let dir = &yaml[..yaml.rfind('/').unwrap_or(0) + 1];
            Ok((format!("{dir}{f}"), f, h))
        }
        Source::NotYet => Err(tr("This system has no public image yet.").into()),
    }
}

/// The SHA-256 of a file (the coreutils tool, fast and always there).
pub fn sha256_file(p: &Path) -> Result<String, String> {
    let out = Command::new("sha256sum").arg(p).output().map_err(|e| e.to_string())?;
    String::from_utf8_lossy(&out.stdout).split_whitespace().next().map(|s| s.to_lowercase()).ok_or_else(|| "sha256sum".into())
}

/// A download in progress (curl in the background into `<file>.part`).
pub struct Download {
    pub dest: PathBuf,
    pub sha256: String,
    pub total: u64,
    child: Child,
}

impl Download {
    pub fn start(url: &str, dest: &Path, sha256: &str) -> Result<Download, String> {
        if let Some(d) = dest.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        // the size first, for the progress bar
        let head = Command::new("curl").args(["-fsSLI", "--max-time", "30", url]).output().map_err(|e| e.to_string())?;
        let total = String::from_utf8_lossy(&head.stdout)
            .lines()
            .filter_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<u64>().unwrap_or(0)))
            .next_back()
            .unwrap_or(0);
        let part = part_path(dest);
        let child = Command::new("curl")
            .args(["-fsSL", "--retry", "3", "-C", "-", "-o"])
            .arg(&part)
            .arg(url)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(Download { dest: dest.into(), sha256: sha256.into(), total, child })
    }

    pub fn done_bytes(&self) -> u64 {
        std::fs::metadata(part_path(&self.dest)).map(|m| m.len()).unwrap_or(0)
    }

    /// None while it runs; when curl ends, checks the hash and moves the file in place.
    pub fn poll(&mut self) -> Option<Result<PathBuf, String>> {
        let st = self.child.try_wait().ok()??;
        if !st.success() {
            return Some(Err(tr("The download stopped. Check the connection and try again.").into()));
        }
        let part = part_path(&self.dest);
        Some(match sha256_file(&part) {
            Ok(h) if h == self.sha256 => std::fs::rename(&part, &self.dest).map(|_| self.dest.clone()).map_err(|e| e.to_string()),
            Ok(_) => {
                let _ = std::fs::remove_file(&part);
                Err(tr("The downloaded file does not match the published SHA-256 and was deleted.").into())
            }
            Err(e) => Err(e),
        })
    }

    pub fn cancel(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn part_path(dest: &Path) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_files_in_both_formats() {
        let a = parse_sums("abc  x\n157d353f8e54252cad2d9812a0d56bb7fa2231fc154a110e1d180d7480ef8b4f *debian-13.2.0-amd64-netinst.iso\n");
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].1, "debian-13.2.0-amd64-netinst.iso");
        let b = parse_sums("# Fedora-Workstation-Live-43-1.6.x86_64.iso: 2742190080 bytes\nSHA256 (Fedora-Workstation-Live-43-1.6.x86_64.iso) = 2A4A16c009244eb5ab2198700eb04103793b62407e8596f30a3e0cc8ac294d77\n");
        assert_eq!(b[0].0, "2a4a16c009244eb5ab2198700eb04103793b62407e8596f30a3e0cc8ac294d77");
    }

    #[test]
    fn the_newest_matching_file_wins() {
        let list: Vec<(String, String)> = [
            "ubuntu-26.04-desktop-amd64.iso",
            "ubuntu-26.04.1-desktop-amd64.iso",
            "ubuntu-26.04.1-live-server-amd64.iso",
            "ubuntu-26.04.10-desktop-amd64.iso",
        ]
        .iter()
        .map(|f| ("h".to_string(), f.to_string()))
        .collect();
        assert_eq!(pick(&list, "ubuntu-26.04", "-desktop-amd64.iso").unwrap().1, "ubuntu-26.04.10-desktop-amd64.iso");
    }

    #[test]
    fn alpine_yaml() {
        let y = "-\n  title: \"Standard\"\n  flavor: alpine-standard\n  iso: alpine-standard-3.24.4-x86_64.iso\n  sha256: aaa\n-\n  flavor: alpine-virt\n  iso: alpine-virt-3.24.4-x86_64.iso\n  sha256: bbb\n";
        assert_eq!(parse_alpine(y, "alpine-virt"), Some(("bbb".into(), "alpine-virt-3.24.4-x86_64.iso".into())));
    }
}
