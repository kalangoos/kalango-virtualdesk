//! A virtual machine as the app keeps it: `machine.json` in the machine's folder, next to its disk (`disk.qcow2`),
//! its UEFI variables and the pictures of its snapshots. Everything here is plain data with serde; the folder and
//! the process are handled by `library` and `qemu`.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Firmware {
    #[default]
    Uefi,
    UefiSecureBoot,
    Bios,
}

/// How a machine gets its video (Ajustes › Vídeo e GPU).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum GpuMode {
    /// a simple virtual card (2D), drawn by QEMU
    #[default]
    Basic,
    /// virgl: OpenGL inside the machine, drawn by this computer's GPU
    Shared3d,
    /// a whole GPU of this computer (VFIO); `gpu_device` says which
    Dedicated,
    /// a slice of a GPU (SR-IOV function or mediated device); `gpu_device` says which
    Partitioned,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum NetworkMode {
    /// The machine reaches the internet through this computer (QEMU's user-mode network), and with it everything this
    /// computer reaches: the home network and this computer's own services.
    #[default]
    Nat,
    /// The internet only: the same user-mode network, with the home network, this computer and the special ranges
    /// refused inside QEMU (`kalango-netguard`). The default for sandbox copies.
    InternetOnly,
    /// No network: the card stays (so a snapshot with memory taken with any mode still loads) but its cable is
    /// unplugged and QEMU's network is restricted to the machine itself.
    None,
}

impl NetworkMode {
    /// The word agents use (`vm.*` tools): "nat" (or "casa"), "internet", "nenhuma".
    pub fn word(self) -> &'static str {
        match self {
            NetworkMode::Nat => "nat",
            NetworkMode::InternetOnly => "internet",
            NetworkMode::None => "nenhuma",
        }
    }

    pub fn from_word(w: &str) -> Option<NetworkMode> {
        match w {
            "nat" | "casa" => Some(NetworkMode::Nat),
            "internet" => Some(NetworkMode::InternetOnly),
            "nenhuma" => Some(NetworkMode::None),
            _ => None,
        }
    }

    /// How open it is (to tell loosening from tightening).
    pub fn openness(self) -> u8 {
        match self {
            NetworkMode::None => 0,
            NetworkMode::InternetOnly => 1,
            NetworkMode::Nat => 2,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PortForward {
    /// "tcp" or "udp"
    pub proto: String,
    pub host: u16,
    pub guest: u16,
    #[serde(default)]
    pub label: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SharedFolder {
    /// The folder on this computer.
    pub path: String,
    /// The name the guest mounts (`mount -t 9p -o trans=virtio <tag> <dir>`).
    pub tag: String,
    #[serde(default)]
    pub read_only: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct UsbDevice {
    /// Four hex digits each, without 0x.
    pub vendor: String,
    pub product: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    /// A file name inside the machine's folder, or an absolute path.
    pub file: String,
    /// "qcow2" or "raw"
    #[serde(default = "qcow2")]
    pub format: String,
    pub size_gb: u64,
}

fn qcow2() -> String {
    "qcow2".into()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    /// The tag inside the qcow2 file.
    pub tag: String,
    pub name: String,
    /// The snapshot this one was taken after (the tree's branches).
    #[serde(default)]
    pub parent: Option<String>,
    /// Seconds since 1970.
    pub created: u64,
    /// Taken with the machine running: memory and devices too, it resumes where it was.
    #[serde(default)]
    pub with_memory: bool,
    #[serde(default)]
    pub description: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct GuestApp {
    /// The .desktop file name inside the guest, without the extension.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub pinned: bool,
    /// the Icon= of its .desktop (a theme name or a path inside the guest)
    #[serde(default)]
    pub icon: String,
    /// when it was last opened from here (seconds since 1970)
    #[serde(default)]
    pub last_used: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Machine {
    /// The folder name: lowercase letters, digits and dashes.
    pub id: String,
    pub name: String,
    /// What the person (or the image) says the system is: "Debian 13".
    #[serde(default)]
    pub os: String,
    pub cpus: u32,
    pub memory_mb: u64,
    pub disks: Vec<Disk>,
    /// An installation image in the CD/DVD drive.
    #[serde(default)]
    pub cdrom: Option<String>,
    /// Start from the CD/DVD before the disk (while installing).
    #[serde(default)]
    pub boot_cd_first: bool,
    #[serde(default)]
    pub firmware: Firmware,
    #[serde(default)]
    pub network: NetworkMode,
    #[serde(default)]
    pub forwards: Vec<PortForward>,
    #[serde(default)]
    pub shared: Vec<SharedFolder>,
    #[serde(default = "yes")]
    pub clipboard: bool,
    #[serde(default)]
    pub usb: Vec<UsbDevice>,
    #[serde(default = "yes")]
    pub sound: bool,
    #[serde(default)]
    pub microphone: bool,
    #[serde(default)]
    pub nested: bool,
    #[serde(default)]
    pub gpu: GpuMode,
    /// the PCI address (or mdev path) for a dedicated or partitioned GPU
    #[serde(default)]
    pub gpu_device: Option<String>,
    #[serde(default)]
    pub fullscreen_on_start: bool,
    #[serde(default)]
    pub snapshots: Vec<Snapshot>,
    /// The snapshot the disk is based on now (where a new one hangs in the tree).
    #[serde(default)]
    pub current_snapshot: Option<String>,
    /// The state saved by "Save state and close", resumed by the next start.
    #[serde(default)]
    pub saved_state: bool,
    /// A disposable copy made by `vm.clonar` for an agent's sandbox (its template's id): the library shows it apart
    /// and the agents platform deletes it when the run ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox_of: Option<String>,
    /// The person marked it as a template for sandboxes (Settings › General): agents may copy it (asked the first
    /// time); copying any other machine asks every time.
    #[serde(default)]
    pub template: bool,
    #[serde(default)]
    pub apps: Vec<GuestApp>,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub last_run: Option<u64>,
}

fn yes() -> bool {
    true
}

pub const MIN_MEMORY_MB: u64 = 256;

impl Machine {
    /// A new machine with sensible values: 2 CPUs, 2 GB, a 20 GB disk, UEFI, NAT.
    pub fn new(id: &str, name: &str) -> Self {
        Machine {
            id: id.into(),
            name: name.into(),
            os: String::new(),
            cpus: 2,
            memory_mb: 2048,
            disks: vec![Disk { file: "disk.qcow2".into(), format: "qcow2".into(), size_gb: 20 }],
            cdrom: None,
            boot_cd_first: false,
            firmware: Firmware::Uefi,
            network: NetworkMode::Nat,
            forwards: vec![],
            shared: vec![],
            clipboard: true,
            usb: vec![],
            sound: true,
            microphone: false,
            nested: false,
            gpu: GpuMode::Basic,
            gpu_device: None,
            fullscreen_on_start: false,
            snapshots: vec![],
            current_snapshot: None,
            saved_state: false,
            sandbox_of: None,
            template: false,
            apps: vec![],
            created: now(),
            last_run: None,
        }
    }

    /// Problems that keep the machine from starting, for the person to fix (empty when it can start).
    pub fn problems(&self, host_cpus: u32, host_memory_mb: u64) -> Vec<String> {
        use crate::i18n::{tr, trf};
        let mut out = vec![];
        if self.cpus == 0 || self.cpus > host_cpus.max(1) {
            out.push(trf("Processors must be between 1 and {n}.", &[("n", host_cpus.to_string())]));
        }
        if self.memory_mb < MIN_MEMORY_MB {
            out.push(tr("Memory must be at least 256 MB.").to_string());
        } else if host_memory_mb > 0 && self.memory_mb > host_memory_mb {
            out.push(tr("Memory is more than this computer has.").to_string());
        }
        if self.disks.is_empty() && self.cdrom.is_none() {
            out.push(tr("The machine has no disk and no installation image.").to_string());
        }
        let mut seen = std::collections::HashSet::new();
        for f in &self.forwards {
            if !seen.insert((f.proto.clone(), f.host)) {
                out.push(trf("Port {p} is forwarded twice.", &[("p", f.host.to_string())]));
            }
        }
        let mut tags = std::collections::HashSet::new();
        for s in &self.shared {
            if !valid_tag(&s.tag) {
                out.push(trf("The shared folder name “{t}” can only have letters, digits, - and _.", &[("t", s.tag.clone())]));
            }
            if !tags.insert(s.tag.clone()) {
                out.push(trf("Two shared folders are called “{t}”.", &[("t", s.tag.clone())]));
            }
        }
        out
    }

    /// The snapshot by tag.
    pub fn snapshot(&self, tag: &str) -> Option<&Snapshot> {
        self.snapshots.iter().find(|s| s.tag == tag)
    }

    /// A tag no snapshot uses yet ("s1", "s2"…).
    pub fn next_snapshot_tag(&self) -> String {
        (1..).map(|i| format!("s{i}")).find(|t| self.snapshot(t).is_none()).unwrap()
    }

    /// The snapshots in the order of the timeline: newest first, each branch after its parent.
    pub fn snapshot_timeline(&self) -> Vec<&Snapshot> {
        let mut v: Vec<&Snapshot> = self.snapshots.iter().collect();
        v.sort_by(|a, b| b.created.cmp(&a.created).then(b.tag.cmp(&a.tag)));
        v
    }

    /// The tags on the path from the current snapshot back to the first (the line the machine is on now); the
    /// others are side branches.
    pub fn current_line(&self) -> Vec<String> {
        let mut out = vec![];
        let mut cur = self.current_snapshot.clone();
        while let Some(t) = cur {
            if out.contains(&t) {
                break;
            }
            cur = self.snapshot(&t).and_then(|s| s.parent.clone());
            out.push(t);
        }
        out
    }

    /// After deleting `tag`, its children hang from its parent.
    pub fn forget_snapshot(&mut self, tag: &str) {
        let parent = self.snapshot(tag).and_then(|s| s.parent.clone());
        self.snapshots.retain(|s| s.tag != tag);
        for s in &mut self.snapshots {
            if s.parent.as_deref() == Some(tag) {
                s.parent = parent.clone();
            }
        }
        if self.current_snapshot.as_deref() == Some(tag) {
            self.current_snapshot = parent;
        }
    }
}

/// A shared folder's tag as QEMU and the guest accept it.
pub fn valid_tag(t: &str) -> bool {
    !t.is_empty() && t.len() <= 31 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A tag made from a folder name ("Meus Projetos" → "Meus_Projetos").
pub fn tag_for(path: &str) -> String {
    let base = std::path::Path::new(path).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut t: String = base.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    t.truncate(31);
    if t.trim_matches('_').is_empty() {
        "pasta".into()
    } else {
        t
    }
}

/// A folder id from a name: lowercase ASCII, dashes ("Servidor de testes" → "servidor-de-testes").
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' => 'a',
            'é' | 'ê' | 'è' | 'É' | 'Ê' => 'e',
            'í' | 'Í' => 'i',
            'ó' | 'ô' | 'õ' | 'Ó' | 'Ô' | 'Õ' => 'o',
            'ú' | 'ü' | 'Ú' => 'u',
            'ç' | 'Ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let t = out.trim_end_matches('-');
    let mut t = t.to_string();
    t.truncate(40);
    if t.is_empty() {
        "maquina".into()
    } else {
        t
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// "2 GB", "512 MB".
pub fn memory_label(mb: u64) -> String {
    if mb >= 1024 && mb.is_multiple_of(1024) {
        format!("{} GB", mb / 1024)
    } else if mb >= 1024 {
        format!("{:.1} GB", mb as f64 / 1024.0).replace('.', ",")
    } else {
        format!("{mb} MB")
    }
}

/// Bytes for people: "18,4 GB", "640 MB", "12 KB".
pub fn bytes_label(b: u64) -> String {
    const K: f64 = 1024.0;
    let f = b as f64;
    let s = if f >= K * K * K {
        format!("{:.1} GB", f / (K * K * K))
    } else if f >= K * K {
        format!("{:.0} MB", f / (K * K))
    } else if f >= K {
        format!("{:.0} KB", f / K)
    } else {
        format!("{b} B")
    };
    s.replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip_and_defaults() {
        let mut m = Machine::new("lab", "Laboratório");
        m.forwards.push(PortForward { proto: "tcp".into(), host: 2222, guest: 22, label: "SSH".into() });
        let s = serde_json::to_string(&m).unwrap();
        let back: Machine = serde_json::from_str(&s).unwrap();
        assert_eq!(back, m);
        // an old file without the newer fields still loads
        let old = r#"{"id":"x","name":"X","cpus":1,"memory_mb":512,"disks":[{"file":"disk.qcow2","size_gb":8}]}"#;
        let m: Machine = serde_json::from_str(old).unwrap();
        assert!(m.clipboard && m.sound && m.network == NetworkMode::Nat && m.firmware == Firmware::Uefi);
        assert_eq!(m.disks[0].format, "qcow2");
    }

    #[test]
    fn problems_are_found() {
        let mut m = Machine::new("a", "A");
        assert!(m.problems(16, 46 * 1024).is_empty());
        m.cpus = 32;
        m.memory_mb = 100;
        m.forwards = vec![PortForward { proto: "tcp".into(), host: 80, guest: 80, label: String::new() }; 2];
        m.shared = vec![SharedFolder { path: "/tmp".into(), tag: "a b".into(), read_only: false }];
        let p = m.problems(16, 46 * 1024);
        assert_eq!(p.len(), 4, "{p:?}");
    }

    #[test]
    fn snapshot_tree() {
        let mut m = Machine::new("a", "A");
        for (t, p, c) in [("s1", None, 1), ("s2", Some("s1"), 2), ("s3", Some("s2"), 3), ("s4", Some("s1"), 4)] {
            m.snapshots.push(Snapshot {
                tag: t.into(),
                name: t.into(),
                parent: p.map(Into::into),
                created: c,
                with_memory: false,
                description: String::new(),
            });
        }
        m.current_snapshot = Some("s3".into());
        assert_eq!(m.current_line(), vec!["s3", "s2", "s1"]);
        assert_eq!(m.next_snapshot_tag(), "s5");
        assert_eq!(m.snapshot_timeline()[0].tag, "s4");
        m.forget_snapshot("s2");
        assert_eq!(m.snapshot("s3").unwrap().parent.as_deref(), Some("s1"));
        m.forget_snapshot("s3");
        assert_eq!(m.current_snapshot.as_deref(), Some("s1"));
    }

    #[test]
    fn names_become_ids_and_tags() {
        assert_eq!(slug("Servidor de testes"), "servidor-de-testes");
        assert_eq!(slug("Laboratório KalangoOS 0.3"), "laboratorio-kalangoos-0-3");
        assert_eq!(slug("!!!"), "maquina");
        assert_eq!(tag_for("/home/x/Meus Projetos"), "Meus_Projetos");
        assert!(valid_tag("Downloads") && !valid_tag("a/b") && !valid_tag(""));
    }

    #[test]
    fn labels() {
        assert_eq!(memory_label(2048), "2 GB");
        assert_eq!(memory_label(512), "512 MB");
        assert_eq!(memory_label(1536), "1,5 GB");
        assert_eq!(bytes_label(19_756_849_561), "18,4 GB");
    }
}
