//! Changing a machine's settings, the same way for the window, the agent and the MCP tools: each change is saved in
//! machine.json and, when QEMU can take it while the machine runs, applied at once (CD/DVD, USB, clipboard, forwarded
//! ports, full screen). The rest takes effect at the next start; [`pending`] says which changes are waiting.

use crate::i18n::tr;
use crate::library::{Host, Library};
use crate::model::{Firmware, GpuMode, Machine, NetworkMode, PortForward, SharedFolder, UsbDevice};
use crate::qemu;

#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    Name(String),
    Os(String),
    Cpus(u32),
    MemoryMb(u64),
    Nested(bool),
    FullscreenOnStart(bool),
    Firmware(Firmware),
    BootCdFirst(bool),
    Cdrom(Option<String>),
    Clipboard(bool),
    Network(NetworkMode),
    AddForward(PortForward),
    RemoveForward {
        proto: String,
        host: u16,
    },
    AddShared(SharedFolder),
    RemoveShared(String),
    SharedReadOnly(String, bool),
    Usb {
        vendor: String,
        product: String,
        name: String,
        on: bool,
    },
    Sound(bool),
    Microphone(bool),
    /// a template for sandboxes (agents may copy it)
    Template(bool),
    GrowDisk {
        index: usize,
        gb: u64,
    },
    /// how the machine gets its video; the device for a dedicated or partitioned GPU
    Gpu(GpuMode, Option<String>),
}

/// When a change takes effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// applied to the running machine already (or nothing runs, and it is simply saved)
    Now,
    /// saved; the machine gets it at its next start
    NextBoot,
}

/// Whether a setting can change while the machine runs (the window shows "na hora" or "ao religar").
pub fn live(s: &Setting) -> bool {
    matches!(
        s,
        Setting::Name(_)
            | Setting::Os(_)
            | Setting::Template(_)
            | Setting::FullscreenOnStart(_)
            | Setting::Cdrom(_)
            | Setting::Clipboard(_)
            | Setting::AddForward(_)
            | Setting::RemoveForward { .. }
            | Setting::Usb { .. }
    )
}

/// Applies a change: checks it, saves it, and applies it to the running machine when QEMU can.
pub fn apply(lib: &Library, host: &Host, id: &str, s: Setting) -> Result<Effect, String> {
    let mut m = lib.load(id)?;
    let running = qemu::is_running(lib, id);
    // what cannot be done at all is refused before anything changes
    match &s {
        Setting::Cpus(n) if *n == 0 || *n > host.cpus.max(1) => return Err(tr("That many processors is more than this computer has.").into()),
        Setting::MemoryMb(mb) if *mb < crate::model::MIN_MEMORY_MB || (host.memory_mb > 0 && *mb > host.memory_mb) => {
            return Err(tr("Memory must be between 256 MB and what this computer has.").into())
        }
        Setting::Firmware(Firmware::UefiSecureBoot) if host.ovmf_secure_code.is_none() => {
            return Err(tr("This computer has no Secure Boot firmware (package ovmf).").into())
        }
        Setting::Firmware(Firmware::Uefi) if host.ovmf_code.is_none() => return Err(tr("UEFI firmware (package ovmf) is not installed.").into()),
        Setting::Template(true) if m.sandbox_of.is_some() => return Err(tr("A sandbox copy cannot be a template.").into()),
        // a sandbox copy runs code an agent chose: no device or GPU of this computer goes into it
        Setting::Usb { on: true, .. } | Setting::Gpu(GpuMode::Dedicated | GpuMode::Partitioned | GpuMode::Shared3d, _) if m.sandbox_of.is_some() => {
            return Err(tr("A sandbox copy does not take devices or the GPU of this computer.").into())
        }
        Setting::GrowDisk { .. } if running => return Err(tr("Turn the machine off to grow its disk.").into()),
        Setting::GrowDisk { index, gb } => {
            let d = m.disks.get(*index).ok_or("no such disk")?;
            if *gb <= d.size_gb {
                return Err(tr("A disk can only grow.").into());
            }
            if !m.snapshots.is_empty() {
                return Err(tr("A disk with snapshots cannot grow: delete them first.").into());
            }
        }
        Setting::AddShared(f) if !crate::model::valid_tag(&f.tag) || !std::path::Path::new(&f.path).is_dir() => {
            return Err(tr("That folder does not exist or its name is not valid.").into())
        }
        Setting::Gpu(GpuMode::Shared3d, _) if host.render_node.is_none() => {
            return Err(tr("This computer has no GPU render node (/dev/dri/renderD*).").into())
        }
        Setting::Gpu(GpuMode::Dedicated | GpuMode::Partitioned, None) => return Err(tr("Choose which GPU.").into()),
        Setting::AddForward(f) if m.forwards.iter().any(|x| x.proto == f.proto && x.host == f.host) => {
            return Err(tr("That port is already forwarded.").into())
        }
        _ => {}
    }
    // live first: if QEMU refuses, nothing is saved
    if running {
        match &s {
            Setting::Cdrom(iso) => qemu::change_cd(lib, id, iso.as_deref().map(std::path::Path::new))?,
            Setting::Clipboard(on) => qemu::set_clipboard_channel(lib, id, *on)?,
            Setting::AddForward(f) => qemu::hostfwd(lib, id, &f.proto, f.host, f.guest, true)?,
            Setting::RemoveForward { proto, host } => qemu::hostfwd(lib, id, proto, *host, 0, false)?,
            Setting::Usb { vendor, product, on, .. } => qemu::usb_attach(lib, id, vendor, product, *on)?,
            _ => {}
        }
    }
    match s.clone() {
        Setting::Name(n) => m.name = n,
        Setting::Os(o) => m.os = o,
        Setting::Cpus(n) => m.cpus = n,
        Setting::MemoryMb(mb) => m.memory_mb = mb,
        Setting::Nested(b) => m.nested = b,
        Setting::FullscreenOnStart(b) => m.fullscreen_on_start = b,
        Setting::Firmware(f) => m.firmware = f,
        Setting::BootCdFirst(b) => m.boot_cd_first = b && m.cdrom.is_some(),
        Setting::Cdrom(c) => {
            if c.is_none() {
                m.boot_cd_first = false;
            }
            m.cdrom = c;
        }
        Setting::Clipboard(b) => m.clipboard = b,
        Setting::Network(n) => m.network = n,
        Setting::AddForward(f) => m.forwards.push(f),
        Setting::RemoveForward { proto, host } => m.forwards.retain(|f| !(f.proto == proto && f.host == host)),
        Setting::AddShared(f) => {
            m.shared.retain(|x| x.tag != f.tag);
            m.shared.push(f);
        }
        Setting::RemoveShared(tag) => m.shared.retain(|x| x.tag != tag),
        Setting::SharedReadOnly(tag, ro) => {
            for f in m.shared.iter_mut().filter(|f| f.tag == tag) {
                f.read_only = ro;
            }
        }
        Setting::Usb { vendor, product, name, on } => {
            m.usb.retain(|u| !(u.vendor == vendor && u.product == product));
            if on {
                m.usb.push(UsbDevice { vendor, product, name });
            }
        }
        Setting::Sound(b) => m.sound = b,
        Setting::Microphone(b) => m.microphone = b,
        Setting::Template(b) => m.template = b,
        Setting::Gpu(mode, dev) => {
            m.gpu = mode;
            m.gpu_device = if matches!(mode, GpuMode::Dedicated | GpuMode::Partitioned) { dev } else { None };
        }
        Setting::GrowDisk { index, gb } => {
            crate::library::resize_disk(&lib.disk_path(&m, &m.disks[index]), gb)?;
            m.disks[index].size_gb = gb;
        }
    }
    lib.save(&m)?;
    Ok(if !running || live(&s) { Effect::Now } else { Effect::NextBoot })
}

/// The changes waiting for the next start of a running machine, in words ("processadores 4 → 6").
pub fn pending(lib: &Library, m: &Machine) -> Vec<String> {
    let Some(was) = qemu::started_with(lib, &m.id) else { return vec![] };
    let mut out = vec![];
    let fw = |f: Firmware| match f {
        Firmware::Uefi => "UEFI",
        Firmware::UefiSecureBoot => "UEFI + Secure Boot",
        Firmware::Bios => "BIOS",
    };
    let yes = |b: bool| if b { tr("on") } else { tr("off") };
    if was.cpus != m.cpus {
        out.push(format!("{} {} → {}", tr("processors"), was.cpus, m.cpus));
    }
    if was.memory_mb != m.memory_mb {
        out.push(format!("{} {} → {}", tr("memory"), crate::model::memory_label(was.memory_mb), crate::model::memory_label(m.memory_mb)));
    }
    if was.nested != m.nested {
        out.push(format!("{} {} → {}", tr("nested virtualization"), yes(was.nested), yes(m.nested)));
    }
    if was.firmware != m.firmware {
        out.push(format!("{} {} → {}", tr("firmware"), fw(was.firmware), fw(m.firmware)));
    }
    if was.boot_cd_first != m.boot_cd_first {
        out.push(tr("start-up order").to_string());
    }
    if was.network != m.network {
        out.push(tr("network mode").to_string());
    }
    if was.shared != m.shared {
        out.push(tr("shared folders").to_string());
    }
    if was.gpu != m.gpu || was.gpu_device != m.gpu_device {
        out.push(tr("video and GPU").to_string());
    }
    if was.sound != m.sound || was.microphone != m.microphone {
        out.push(tr("sound and microphone").to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host() -> Host {
        Host { cpus: 8, memory_mb: 16384, kvm: true, ovmf_code: Some("/x".into()), ovmf_vars: Some("/y".into()), ..Default::default() }
    }

    fn lib(name: &str) -> (Library, String) {
        let d = std::env::temp_dir().join(format!("kvd-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let lib = Library::at(d);
        let mut m = Machine::new("", "Teste");
        m.disks[0].size_gb = 1;
        let m = lib.create(m).unwrap();
        (lib, m.id)
    }

    #[test]
    fn a_sandbox_copy_takes_no_device_or_gpu_of_this_computer() {
        let (lib, id) = lib("caixa");
        let mut m = lib.load(&id).unwrap();
        m.sandbox_of = Some("modelo".into());
        lib.save(&m).unwrap();
        let mut h = host();
        h.render_node = Some("/dev/dri/renderD128".into());
        let usb = Setting::Usb { vendor: "0781".into(), product: "5581".into(), name: "Pendrive".into(), on: true };
        assert!(apply(&lib, &h, &id, usb).is_err());
        assert!(apply(&lib, &h, &id, Setting::Gpu(GpuMode::Shared3d, None)).is_err());
        assert!(apply(&lib, &h, &id, Setting::Gpu(GpuMode::Dedicated, Some("0000:0c:00.0".into()))).is_err());
        assert!(lib.load(&id).unwrap().usb.is_empty());
        // taking one off, or the plain card, is fine
        assert!(apply(&lib, &h, &id, Setting::Usb { vendor: "0781".into(), product: "5581".into(), name: String::new(), on: false }).is_ok());
        assert!(apply(&lib, &h, &id, Setting::Gpu(GpuMode::Basic, None)).is_ok());
        let _ = std::fs::remove_dir_all(&lib.root);
    }

    #[test]
    fn changes_are_checked_saved_and_said_when() {
        let (lib, id) = lib("a");
        let h = host();
        assert_eq!(apply(&lib, &h, &id, Setting::Cpus(4)).unwrap(), Effect::Now, "off: saved, taken at the next start");
        assert_eq!(lib.load(&id).unwrap().cpus, 4);
        assert!(apply(&lib, &h, &id, Setting::Cpus(64)).is_err());
        assert!(apply(&lib, &h, &id, Setting::MemoryMb(100)).is_err());
        apply(&lib, &h, &id, Setting::Firmware(Firmware::Bios)).unwrap();
        assert!(apply(&lib, &h, &id, Setting::Firmware(Firmware::UefiSecureBoot)).is_err(), "no Secure Boot firmware on this host");
        apply(&lib, &h, &id, Setting::AddForward(PortForward { proto: "tcp".into(), host: 2222, guest: 22, label: String::new() })).unwrap();
        assert!(apply(&lib, &h, &id, Setting::AddForward(PortForward { proto: "tcp".into(), host: 2222, guest: 80, label: String::new() })).is_err());
        apply(&lib, &h, &id, Setting::RemoveForward { proto: "tcp".into(), host: 2222 }).unwrap();
        let dir = std::env::temp_dir().display().to_string();
        apply(&lib, &h, &id, Setting::AddShared(SharedFolder { path: dir, tag: "tmp".into(), read_only: false })).unwrap();
        apply(&lib, &h, &id, Setting::SharedReadOnly("tmp".into(), true)).unwrap();
        assert!(lib.load(&id).unwrap().shared[0].read_only);
        assert!(apply(&lib, &h, &id, Setting::AddShared(SharedFolder { path: "/nao/existe".into(), tag: "x".into(), read_only: true })).is_err());
        apply(&lib, &h, &id, Setting::GrowDisk { index: 0, gb: 2 }).unwrap();
        assert_eq!(
            crate::library::disk_info(&lib.disk_path(&lib.load(&id).unwrap(), &lib.load(&id).unwrap().disks[0])).unwrap().virtual_size,
            2 << 30
        );
        assert!(apply(&lib, &h, &id, Setting::GrowDisk { index: 0, gb: 1 }).is_err(), "never shrinks");
        apply(&lib, &h, &id, Setting::Cdrom(None)).unwrap();
        assert!(!lib.load(&id).unwrap().boot_cd_first);
        let _ = std::fs::remove_dir_all(&lib.root);
    }

    #[test]
    fn what_can_change_live() {
        assert!(live(&Setting::Clipboard(true)));
        assert!(live(&Setting::Cdrom(None)));
        assert!(!live(&Setting::Cpus(2)));
        assert!(!live(&Setting::AddShared(SharedFolder { path: "/".into(), tag: "a".into(), read_only: true })));
    }
}
