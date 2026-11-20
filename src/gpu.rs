//! Video and GPU (Ajustes › Vídeo e GPU, frames 17–18): what this computer can give a machine, found in /sys.
//!
//! Three ways, each said plainly when it cannot be used here:
//! - **shared 3D**: virgl (OpenGL) through `virtio-vga-gl`, drawn by this computer's GPU off screen (egl-headless)
//!   and sent to our window over VNC as always. Vulkan through Venus needs QEMU 9.2 or newer.
//! - **dedicated** (VFIO passthrough): the whole card goes to the machine. Needs the IOMMU on, and the card must not
//!   be the one drawing this computer's screen — that one is never offered without a loud warning, and the binding
//!   itself is kalangod's job, with approval and undo. Here we only find the cards and plan.
//! - **partitioned**: SR-IOV virtual functions or mediated devices (mdev), when the card and driver offer them.

use crate::i18n::{tr, trf};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    /// PCI address, e.g. 0000:10:00.0
    pub addr: String,
    pub vendor: String,
    pub device: String,
    pub name: String,
    pub driver: String,
    pub iommu_group: Option<u32>,
    /// the other devices in its IOMMU group (they go with it), with their class
    pub group_devices: Vec<(String, String)>,
    /// it draws this computer's screen now (a connected output, or the boot display)
    pub drives_display: bool,
    pub render_node: Option<PathBuf>,
    pub sriov_vfs: u32,
    pub mdev_types: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Host {
    pub cards: Vec<Card>,
    pub iommu_on: bool,
    /// the kernel line asks for the IOMMU explicitly
    pub iommu_cmdline: bool,
    pub cpu_vendor: String,
    pub qemu_virgl: bool,
    pub qemu_venus: bool,
    pub qemu_vfio: bool,
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn link_name(p: &Path) -> Option<String> {
    std::fs::read_link(p).ok().and_then(|l| l.file_name().map(|n| n.to_string_lossy().to_string()))
}

/// What the QEMU here offers: (virgl, venus, vfio).
pub fn qemu_offers() -> (bool, bool, bool) {
    let help = std::process::Command::new("qemu-system-x86_64")
        .args(["-device", "virtio-vga-gl,help"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    let list = std::process::Command::new("qemu-system-x86_64")
        .args(["-device", "help"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    (list.contains("\"virtio-vga-gl\""), help.contains("venus"), list.contains("\"vfio-pci\""))
}

pub fn detect() -> Host {
    detect_in(Path::new("/sys"), &read(Path::new("/proc/cmdline")), qemu_offers())
}

/// The detection over a /sys tree (tests use a made-up one).
pub fn detect_in(sys: &Path, cmdline: &str, (virgl, venus, vfio): (bool, bool, bool)) -> Host {
    let mut cards = vec![];
    let pci = sys.join("bus/pci/devices");
    let mut addrs: Vec<PathBuf> = std::fs::read_dir(&pci).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    addrs.sort();
    // outputs connected now, per PCI device
    let mut connected: Vec<String> = vec![];
    let mut render: Vec<(String, PathBuf)> = vec![];
    for e in std::fs::read_dir(sys.join("class/drm")).map(|r| r.flatten().collect::<Vec<_>>()).unwrap_or_default() {
        let name = e.file_name().to_string_lossy().to_string();
        let target = std::fs::read_link(e.path()).map(|p| p.display().to_string()).unwrap_or_default();
        let dev = target
            .split('/')
            .rev()
            .skip_while(|s| !s.contains(':') || s.starts_with("card") || s.starts_with("render"))
            .find(|s| s.matches(':').count() == 2)
            .unwrap_or("")
            .to_string();
        if name.starts_with("card") && name.contains('-') && read(&e.path().join("status")) == "connected" {
            connected.push(dev.clone());
        }
        if name.starts_with("renderD") {
            render.push((dev, PathBuf::from("/dev/dri").join(&name)));
        }
    }
    for d in addrs {
        if !read(&d.join("class")).starts_with("0x03") {
            continue;
        }
        let addr = d.file_name().unwrap().to_string_lossy().to_string();
        let group = link_name(&d.join("iommu_group")).and_then(|g| g.parse().ok());
        let mut group_devices = vec![];
        if let Some(g) = group {
            for m in
                std::fs::read_dir(sys.join(format!("kernel/iommu_groups/{g}/devices"))).map(|r| r.flatten().collect::<Vec<_>>()).unwrap_or_default()
            {
                let a = m.file_name().to_string_lossy().to_string();
                if a != addr {
                    group_devices.push((a.clone(), read(&pci.join(&a).join("class"))));
                }
            }
            group_devices.sort();
        }
        let mdev_types = std::fs::read_dir(sys.join(format!("class/mdev_bus/{addr}/mdev_supported_types")))
            .map(|r| r.flatten().map(|e| read(&e.path().join("name")).to_string()).filter(|n| !n.is_empty()).collect())
            .unwrap_or_default();
        cards.push(Card {
            vendor: read(&d.join("vendor")),
            device: read(&d.join("device")),
            name: String::new(),
            driver: link_name(&d.join("driver")).unwrap_or_default(),
            iommu_group: group,
            group_devices,
            drives_display: connected.contains(&addr) || read(&d.join("boot_vga")) == "1",
            render_node: render.iter().find(|(a, _)| *a == addr).map(|(_, p)| p.clone()),
            sriov_vfs: read(&d.join("sriov_totalvfs")).parse().unwrap_or(0),
            mdev_types,
            addr,
        });
    }
    let groups = std::fs::read_dir(sys.join("kernel/iommu_groups")).map(|r| r.count()).unwrap_or(0);
    Host {
        cards,
        iommu_on: groups > 0,
        iommu_cmdline: cmdline.contains("intel_iommu=on") || cmdline.contains("amd_iommu=on") || cmdline.contains("iommu=pt"),
        cpu_vendor: std::fs::read_to_string("/proc/cpuinfo")
            .ok()
            .and_then(|c| c.lines().find(|l| l.starts_with("vendor_id")).map(|l| l.split(':').nth(1).unwrap_or("").trim().to_string()))
            .unwrap_or_default(),
        qemu_virgl: virgl,
        qemu_venus: venus,
        qemu_vfio: vfio,
    }
}

/// The cards' names from lspci (best effort; the ids stay when lspci is missing).
pub fn name_cards(h: &mut Host) {
    for c in &mut h.cards {
        let o = std::process::Command::new("lspci").args(["-mm", "-s", &c.addr]).output();
        let t = o.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        let parts: Vec<&str> = t.split('"').filter(|s| !s.trim().is_empty()).collect();
        // slot, class, vendor, device…
        c.name = match (parts.get(2), parts.get(3)) {
            (Some(v), Some(d)) => format!("{} {}", short_vendor(v), d),
            _ => format!("{}:{}", c.vendor.trim_start_matches("0x"), c.device.trim_start_matches("0x")),
        };
    }
}

fn short_vendor(v: &str) -> &str {
    if v.contains("NVIDIA") {
        "NVIDIA"
    } else if v.contains("AMD") || v.contains("ATI") {
        "AMD"
    } else if v.contains("Intel") {
        "Intel"
    } else {
        v
    }
}

/// The render node for shared 3D: the card that is not given away (the first with one).
pub fn render_node(h: &Host) -> Option<PathBuf> {
    h.cards
        .iter()
        .filter_map(|c| c.render_node.clone())
        .next()
        .or_else(|| Path::new("/dev/dri/renderD128").exists().then(|| "/dev/dri/renderD128".into()))
}

/// Why shared 3D cannot be used (None: it can).
pub fn shared_unavailable(h: &Host) -> Option<String> {
    if !h.qemu_virgl {
        return Some(tr("This QEMU has no virgl (virtio-vga-gl).").into());
    }
    if render_node(h).is_none() {
        return Some(tr("This computer has no GPU render node (/dev/dri/renderD*).").into());
    }
    None
}

pub fn venus_note(h: &Host) -> String {
    if h.qemu_venus {
        tr("Vulkan (Venus) available.").into()
    } else {
        tr("Vulkan inside the machine (Venus) needs QEMU 9.2 or newer; this one gives OpenGL.").into()
    }
}

/// Why this card cannot go whole to a machine (None: it can, after binding it to vfio-pci).
pub fn dedicated_unavailable(h: &Host, c: &Card) -> Option<String> {
    if !h.qemu_vfio {
        return Some(tr("This QEMU has no VFIO.").into());
    }
    if !h.iommu_on {
        return Some(tr("The IOMMU is off: it must be turned on in the firmware and in the kernel line.").into());
    }
    if c.group_devices
        .iter()
        .any(|(_, class)| !(class.starts_with("0x03") || class.starts_with("0x0403") || class.starts_with("0x0c03") || class.starts_with("0x0c80")))
    {
        return Some(tr("Its IOMMU group has other devices that would have to go with it.").into());
    }
    if c.drives_display {
        return Some(tr("It draws this computer's screen: giving it to a machine turns your screen off.").into());
    }
    None
}

/// What the kernel line needs for the IOMMU on this CPU.
pub fn iommu_args(h: &Host) -> &'static str {
    if h.cpu_vendor.contains("Intel") {
        "intel_iommu=on iommu=pt"
    } else {
        "amd_iommu=on iommu=pt"
    }
}

/// Partitioning (SR-IOV or mdev) of this card, in words; None when the card offers none.
pub fn partitions(c: &Card) -> Option<String> {
    if c.sriov_vfs > 0 {
        return Some(trf("SR-IOV: up to {n} virtual GPUs", &[("n", c.sriov_vfs.to_string())]));
    }
    if !c.mdev_types.is_empty() {
        return Some(trf("mediated devices: {t}", &[("t", c.mdev_types.join(", "))]));
    }
    None
}

/// The GPU a machine uses now and how busy it is, for the window and the performance page (NVIDIA through
/// nvidia-smi; others through the DRM busy file when the driver has one).
pub fn load(c: &Card) -> Option<u32> {
    if c.vendor == "0x10de" {
        let o = std::process::Command::new("nvidia-smi")
            .args(["--query-gpu=utilization.gpu", "--format=csv,noheader,nounits", "-i", &c.addr.to_lowercase()])
            .output()
            .ok()?;
        return String::from_utf8_lossy(&o.stdout).trim().lines().next()?.trim().parse().ok();
    }
    read(&Path::new("/sys/bus/pci/devices").join(&c.addr).join("gpu_busy_percent")).parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn fake() -> PathBuf {
        let s = std::env::temp_dir().join(format!("kvd-gpu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&s);
        let dev = |a: &str, class: &str, group: u32, boot: &str| {
            let d = s.join("devices/pci0000:00").join(a);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("class"), class).unwrap();
            std::fs::write(d.join("vendor"), "0x10de").unwrap();
            std::fs::write(d.join("device"), "0x2204").unwrap();
            std::fs::write(d.join("boot_vga"), boot).unwrap();
            let g = s.join(format!("kernel/iommu_groups/{group}/devices"));
            std::fs::create_dir_all(&g).unwrap();
            symlink(&d, g.join(a)).unwrap();
            symlink(s.join(format!("kernel/iommu_groups/{group}")), d.join("iommu_group")).unwrap();
            std::fs::create_dir_all(s.join("bus/pci/devices")).unwrap();
            symlink(&d, s.join("bus/pci/devices").join(a)).unwrap();
            d
        };
        let main = dev("0000:10:00.0", "0x030000", 9, "1");
        dev("0000:10:00.1", "0x040300", 9, "");
        dev("0000:20:00.0", "0x030000", 4, "0");
        dev("0000:20:00.2", "0x0c0330", 4, "");
        dev("0000:30:00.0", "0x030000", 5, "0");
        dev("0000:30:00.1", "0x020000", 5, "");
        std::fs::create_dir_all(s.join("class/drm")).unwrap();
        std::fs::create_dir_all(main.join("drm/card1-DP-2")).unwrap();
        std::fs::write(main.join("drm/card1-DP-2/status"), "connected").unwrap();
        symlink(main.join("drm/card1-DP-2"), s.join("class/drm/card1-DP-2")).unwrap();
        std::fs::create_dir_all(main.join("drm/renderD128")).unwrap();
        symlink(main.join("drm/renderD128"), s.join("class/drm/renderD128")).unwrap();
        s
    }

    #[test]
    fn cards_groups_and_the_screen_are_found() {
        let s = fake();
        let h = detect_in(&s, "quiet splash", (true, false, true));
        assert_eq!(h.cards.len(), 3);
        let main = &h.cards[0];
        assert!(main.drives_display);
        assert_eq!(main.iommu_group, Some(9));
        assert_eq!(main.group_devices, vec![("0000:10:00.1".to_string(), "0x040300".to_string())]);
        assert_eq!(main.render_node.as_deref(), Some(Path::new("/dev/dri/renderD128")));
        assert!(h.iommu_on && !h.iommu_cmdline);
        assert!(dedicated_unavailable(&h, main).is_some(), "the screen's card is never simply offered");
        assert!(dedicated_unavailable(&h, &h.cards[1]).is_none(), "a USB controller of the card may go with it");
        assert!(dedicated_unavailable(&h, &h.cards[2]).is_some(), "a network card in the group blocks it");
        assert!(shared_unavailable(&h).is_none());
        assert!(shared_unavailable(&detect_in(&s, "", (false, false, true))).is_some());
        let _ = std::fs::remove_dir_all(&s);
    }
}
