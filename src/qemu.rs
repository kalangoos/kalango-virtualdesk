//! Running a machine: the QEMU command line (a pure function, tested), starting the process in the background
//! (`-daemonize`, so machines keep running when the window closes), and the controls over QMP — pause, continue,
//! shut down, reset, turn off, USB and CD/DVD while running, snapshots, saved state.

use crate::i18n::{tr, trf};
use crate::library::{qemu_bin, qemu_img_bin, Host, Library};
use crate::model::{Firmware, Machine, NetworkMode};
use crate::qmp::Qmp;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Why an agent may not start this machine now (None: it may): it is for an agent (kalangod started this program) and
/// the network this computer is on is one the person keeps the agents off — unless the machine has no network.
pub fn agent_blocked(m: &Machine, for_agent: bool, blocked: &str) -> Option<String> {
    (for_agent && !blocked.is_empty() && m.network != NetworkMode::None)
        .then(|| trf("Agents may not use the network “{rede}” (Settings › Network), and this machine would go out through it.", &[("rede", blocked.to_string())]))
}

/// The variables that would decide what code QEMU loads (the dynamic loader's, glib's and iconv's modules): none of
/// this program's goes along.
pub fn loader_vars(keys: impl Iterator<Item = std::ffi::OsString>) -> Vec<std::ffi::OsString> {
    keys.filter(|k| {
        let s = k.to_string_lossy();
        s.starts_with("LD_") || matches!(s.as_ref(), "GCONV_PATH" | "GIO_EXTRA_MODULES" | "GIO_MODULE_DIR" | "GST_PLUGIN_PATH" | "LIBGL_DRIVERS_PATH")
    })
    .collect()
}

/// Whether process `pid` runs exactly this program.
pub fn same_exe(pid: i32, program: &Path) -> bool {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok().zip(std::fs::canonicalize(program).ok()).is_some_and(|(a, b)| a == b)
}

/// The first file of code mapped in a process (`/proc/PID/maps`) that is not in the system's folders nor one of
/// `extra` (the guard): None when there is none.
pub fn foreign_code(maps: &str, extra: &[PathBuf]) -> Option<String> {
    const SYSTEM: &[&str] = &["/usr/lib/", "/usr/lib64/", "/usr/libexec/", "/usr/bin/", "/usr/local/bin/", "/lib/", "/lib64/", "/usr/share/qemu/"];
    maps.lines().find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 6 || !f[1].contains('x') || !f[5].starts_with('/') {
            return None;
        }
        let path = f[5..].join(" ");
        let ok = SYSTEM.iter().any(|d| path.starts_with(d)) || extra.iter().any(|e| Path::new(&path) == e);
        (!ok).then_some(path)
    })
}

/// Why an "internet only" machine does not start without its guard.
fn no_guard() -> String {
    tr("The machine's network is “internet only”, but the part of Kalango VirtualDesk that keeps it off the home network (libkalango_netguard.so) is missing. Reinstall VirtualDesk, or choose another network in the machine's settings.").to_string()
}

/// The tag of the state kept by "Save state and close".
pub const SAVED_STATE_TAG: &str = "kvd-estado-salvo";

pub struct RunPaths {
    pub dir: PathBuf,
    pub qmp: PathBuf,
    pub vnc: PathBuf,
    pub qga: PathBuf,
    pub pid: PathBuf,
}

pub fn run_paths(lib: &Library, id: &str) -> RunPaths {
    let dir = lib.run_dir(id);
    RunPaths { qmp: dir.join("qmp.sock"), vnc: dir.join("vnc.sock"), qga: dir.join("qga.sock"), pid: dir.join("qemu.pid"), dir }
}

/// What to do at start besides the machine's own settings.
#[derive(Clone, Copy, Debug, Default)]
pub struct StartOptions {
    /// Start frozen (`-S`): used to load a saved state or a snapshot with memory before running.
    pub paused: bool,
    /// The sound card to start with, when it must be the one a snapshot was taken with (None: the machine's own).
    pub sound_card: Option<SoundCard>,
}

/// The sound card of a running QEMU (part of the devices a snapshot with memory holds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundCard {
    None,
    Output,
    Duplex,
}

impl SoundCard {
    /// The card a machine's settings give.
    pub fn of(m: &Machine) -> SoundCard {
        match (m.sound, m.microphone) {
            (false, _) => SoundCard::None,
            (true, false) => SoundCard::Output,
            (true, true) => SoundCard::Duplex,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            SoundCard::None => "nenhuma",
            SoundCard::Output => "saida",
            SoundCard::Duplex => "entrada_e_saida",
        }
    }

    pub fn from_word(w: &str) -> Option<SoundCard> {
        [SoundCard::None, SoundCard::Output, SoundCard::Duplex].into_iter().find(|c| c.word() == w)
    }

    /// The cards to try for a snapshot with memory whose card was not recorded (taken by an older VirtualDesk, which
    /// left the card out when this computer had no audio server): the machine's own first, then the others.
    pub fn candidates(m: &Machine) -> Vec<SoundCard> {
        let own = SoundCard::of(m);
        std::iter::once(own).chain([SoundCard::None, SoundCard::Output, SoundCard::Duplex].into_iter().filter(|c| *c != own)).collect()
    }
}

/// The file where a machine keeps which sound card each snapshot with memory (and the saved state) was taken with.
fn cards_file(lib: &Library, id: &str) -> PathBuf {
    lib.dir(id).join("placas-de-som.json")
}

/// The card a snapshot was taken with, when recorded.
pub fn recorded_card(lib: &Library, id: &str, tag: &str) -> Option<SoundCard> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(cards_file(lib, id)).ok()?).ok()?;
    v[tag].as_str().and_then(SoundCard::from_word)
}

/// Records the card the running QEMU has for a snapshot just taken.
fn discs_file(lib: &Library, id: &str) -> PathBuf {
    lib.dir(id).join("discos-dos-snapshots.json")
}

/// The disc that was in the drive when a snapshot with memory was taken (its memory may hold what the machine read
/// from it): Some("") for none, None when not recorded (an older snapshot).
pub fn recorded_disc(lib: &Library, id: &str, tag: &str) -> Option<String> {
    let v: serde_json::Value = std::fs::read(discs_file(lib, id)).ok().and_then(|b| serde_json::from_slice(&b).ok())?;
    v[tag].as_str().map(str::to_string)
}

fn record_disc(lib: &Library, id: &str, tag: &str) {
    let disc = lib.load(id).ok().and_then(|m| m.cdrom).unwrap_or_default();
    let p = discs_file(lib, id);
    let mut v: serde_json::Value = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| json!({}));
    v[tag] = json!(disc);
    let _ = std::fs::write(&p, v.to_string());
}

fn record_card(lib: &Library, id: &str, tag: &str) {
    let Some(card) = std::fs::read_to_string(run_paths(lib, id).dir.join("placa-de-som")).ok().and_then(|w| SoundCard::from_word(w.trim())) else { return };
    let p = cards_file(lib, id);
    let mut v: serde_json::Value = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| json!({}));
    v[tag] = json!(card.word());
    let _ = std::fs::write(&p, v.to_string());
}

/// Whether a failed load is about the devices (the snapshot holds a device this start does not have, or misses one).
fn devices_differ(e: &str) -> bool {
    ["Unknown savevm section", "Missing section footer", "error while loading state", "while loading VM state", "section", "load of migration failed"].iter().any(|s| e.contains(s))
}

/// Which audio server the host has: PipeWire/PulseAudio (through its pulse socket) or none.
pub fn host_audio() -> &'static str {
    let rt = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    if std::env::var_os("PULSE_SERVER").is_some() || rt.is_some_and(|r| r.join("pulse/native").exists()) {
        "pa"
    } else {
        "none"
    }
}

/// The QEMU arguments for a machine (without the program name). Pure: everything it needs comes in.
pub fn command_line(
    m: &Machine,
    lib: &Library,
    host: &Host,
    paths: &RunPaths,
    opts: StartOptions,
    usb_present: &[(String, String)],
    audio: &str,
) -> Vec<String> {
    let mut a: Vec<String> = vec![];
    let mut push = |v: &[&str]| a.extend(v.iter().map(|s| s.to_string()));
    let dir = lib.dir(&m.id);
    let name = m.name.replace(',', ",,");
    push(&["-name", &format!("{name},process=kvd-{}", m.id)]);
    let secure = m.firmware == Firmware::UefiSecureBoot && host.ovmf_secure_code.is_some();
    push(&["-machine", if secure { "q35,smm=on,vmport=off" } else { "q35,vmport=off" }]);
    if host.kvm {
        push(&["-accel", "kvm", "-cpu", if m.nested { "host" } else { "host,-vmx,-svm" }]);
    } else {
        push(&["-accel", "tcg", "-cpu", "max"]);
    }
    push(&["-smp", &m.cpus.max(1).to_string(), "-m", &format!("{}M", m.memory_mb.max(crate::model::MIN_MEMORY_MB))]);
    // firmware
    if m.firmware != Firmware::Bios {
        let code = if secure { host.ovmf_secure_code.as_ref() } else { host.ovmf_code.as_ref() };
        if let Some(code) = code {
            if secure {
                push(&["-global", "driver=cfi.pflash01,property=secure,value=on"]);
            }
            push(&["-drive", &format!("if=pflash,format=raw,unit=0,readonly=on,file={}", qarg(code))]);
            let vars = dir.join(if secure { "efivars-secure.fd" } else { "efivars.fd" });
            push(&["-drive", &format!("if=pflash,format=raw,unit=1,file={}", qarg(&vars))]);
        }
    }
    // disks: named block nodes (disk0, disk1…) so snapshots can say which ones carry the state
    let cd_first = m.boot_cd_first && m.cdrom.is_some();
    for (i, d) in m.disks.iter().enumerate() {
        let p = lib.disk_path(m, d);
        push(&["-blockdev", &format!("driver=file,filename={},node-name=disk{i}-file,discard=unmap", qarg(&p))]);
        push(&["-blockdev", &format!("driver={},file=disk{i}-file,node-name=disk{i},discard=unmap", d.format)]);
        let boot = if i == 0 {
            if cd_first {
                ",bootindex=2"
            } else {
                ",bootindex=1"
            }
        } else {
            ""
        };
        push(&["-device", &format!("virtio-blk-pci,drive=disk{i},id=vd{i}{boot}")]);
    }
    // the CD/DVD drive is always there, so an image can go in and out while the machine runs
    let mut cd = String::from("if=none,id=cd0,media=cdrom,readonly=on");
    if let Some(iso) = m.cdrom.as_ref().filter(|p| Path::new(p).exists()) {
        cd.push_str(&format!(",file={}", qarg(Path::new(iso))));
    }
    push(&["-drive", &cd]);
    push(&["-device", &format!("ide-cd,drive=cd0,bus=ide.1,id=cdrom0{}", if cd_first { ",bootindex=1" } else { ",bootindex=3" })]);
    // network: the same card in every mode, so a snapshot with memory loads whatever the mode is now. What changes is
    // what QEMU's user network lets through: everything (NAT), the internet only (kalango-netguard, loaded by
    // `start`; forwarded ports listen on this computer only, never on the home network) or nothing (restrict=on, and
    // the cable unplugged by `enforce_network`)
    let mut nic = String::from("user,id=net0,model=virtio-net-pci");
    match m.network {
        NetworkMode::Nat | NetworkMode::InternetOnly => {
            let bind = if m.network == NetworkMode::InternetOnly { "127.0.0.1" } else { "" };
            for f in &m.forwards {
                nic.push_str(&format!(",hostfwd={}:{bind}:{}-:{}", if f.proto == "udp" { "udp" } else { "tcp" }, f.host, f.guest));
            }
        }
        NetworkMode::None => nic.push_str(",restrict=on"),
    }
    push(&["-nic", &nic]);
    // USB: the tablet gives an absolute pointer (the mouse goes where the window says, no capture needed)
    push(&["-device", "qemu-xhci,id=xhci", "-device", "usb-tablet,bus=xhci.0"]);
    for (v, p) in usb_present {
        push(&["-device", &format!("usb-host,bus=xhci.0,vendorid=0x{v},productid=0x{p},id=usb-{v}-{p}")]);
    }
    // display: served by VNC on a Unix socket only this user can open; the app draws it
    let vnc = format!("unix:{}", paths.vnc.display());
    match (m.gpu, host.render_node.as_ref()) {
        // shared 3D: virgl drawn by this computer's GPU off screen, still shown over VNC
        (crate::model::GpuMode::Shared3d, Some(node)) => {
            push(&["-vga", "none", "-device", "virtio-vga-gl", "-display", &format!("egl-headless,rendernode={}", node.display()), "-vnc", &vnc]);
        }
        _ => push(&["-vga", "none", "-device", "virtio-vga", "-display", "none", "-vnc", &vnc]),
    }
    // a dedicated GPU (already given to vfio-pci by kalangod) or a slice of one; the virtual card above stays for
    // the window until the machine's own driver takes over
    if matches!(m.gpu, crate::model::GpuMode::Dedicated | crate::model::GpuMode::Partitioned) {
        if let Some(dev) = &m.gpu_device {
            if dev.starts_with('/') {
                push(&["-device", &format!("vfio-pci,sysfsdev={dev}")]);
            } else {
                push(&["-device", &format!("vfio-pci,host={dev},multifunction=on")]);
            }
        }
    }
    // the vsock for the integrated mode (programs of the machine as windows here). Present from the start: q35's
    // root bus cannot take it later
    if host.vsock {
        push(&["-device", &format!("vhost-vsock-pci,guest-cid={},id=vsock0", crate::integrated::cid(&crate::integrated::key(lib, &m.id)))]);
    }
    // guest channels: the agent and the clipboard
    push(&["-device", "virtio-serial-pci,id=vser"]);
    push(&[
        "-chardev",
        &format!("socket,id=qga0,path={},server=on,wait=off", qarg(&paths.qga)),
        "-device",
        "virtserialport,chardev=qga0,name=org.qemu.guest_agent.0",
    ]);
    if m.clipboard {
        push(&[
            "-chardev",
            "qemu-vdagent,id=vdagent0,clipboard=on,mouse=off",
            "-device",
            "virtserialport,chardev=vdagent0,name=com.redhat.spice.0,id=vdport0",
        ]);
    }
    // shared folders
    for (i, s) in m.shared.iter().enumerate() {
        if Path::new(&s.path).is_dir() && crate::model::valid_tag(&s.tag) {
            push(&[
                "-virtfs",
                &format!(
                    "local,path={},mount_tag={},security_model=none,id=fs{i}{}",
                    qarg(Path::new(&s.path)),
                    s.tag,
                    if s.read_only { ",readonly=on" } else { "" }
                ),
            ]);
        }
    }
    // sound: the same sound card whether or not this computer has an audio server now (QEMU's "none" backend then),
    // so a snapshot with memory taken on one start loads on another; a snapshot's own card when it is loaded
    let card = opts.sound_card.unwrap_or(SoundCard::of(m));
    if card != SoundCard::None {
        push(&[
            "-audiodev",
            &format!("{audio},id=snd0"),
            "-device",
            "intel-hda",
            "-device",
            if card == SoundCard::Duplex { "hda-duplex,audiodev=snd0" } else { "hda-output,audiodev=snd0" },
        ]);
    }
    push(&["-device", "virtio-balloon-pci", "-object", "rng-random,filename=/dev/urandom,id=rng0", "-device", "virtio-rng-pci,rng=rng0"]);
    push(&["-qmp", &format!("unix:{},server=on,wait=off", paths.qmp.display())]);
    push(&["-rtc", "base=utc", "-boot", "menu=off"]);
    if opts.paused {
        push(&["-S"]);
    }
    push(&["-daemonize", "-pidfile", &paths.pid.display().to_string()]);
    a
}

/// How long a silence of QEMU's monitor is looked at, while a snapshot or a saved state is written or read: when it
/// runs out and QEMU's processor time moved, the wait goes on (a loaded computer, a big machine's memory); when it did
/// not move, QEMU is stuck and the call ends with the command it did not answer. Two minutes, plus half a minute per GB.
pub fn answer_wait(m: &Machine) -> Duration {
    Duration::from_secs(120 + m.memory_mb / 1024 * 30)
}

/// Sets the waits of a snapshot connection: patient while QEMU works, up to the whole job's time.
fn patient(lib: &Library, m: &Machine, q: &mut Qmp) {
    q.set_timeout(answer_wait(m));
    if let Some(pid) = running_pid(lib, &m.id) {
        q.patient(pid, job_wait(m));
    }
}

/// How long a whole snapshot job may take: ten minutes, or two per GB of memory when that is more.
pub fn job_wait(m: &Machine) -> Duration {
    Duration::from_secs(600.max(m.memory_mb / 1024 * 120))
}

/// The command line a machine would start with, as one string (for checks).
pub fn cmdline_of(m: &Machine, lib: &Library, host: &Host) -> String {
    command_line(m, lib, host, &run_paths(lib, &m.id), StartOptions::default(), &[], host_audio()).join(" ")
}

/// Commas in a path must be doubled inside a QEMU option.
fn qarg(p: &Path) -> String {
    p.display().to_string().replace(',', ",,")
}

/// The USB devices of this computer: (vendor, product, name, bus path in /dev, can this user open it).
#[derive(Clone, Debug, PartialEq)]
pub struct HostUsb {
    pub vendor: String,
    pub product: String,
    pub name: String,
    pub dev: PathBuf,
    pub writable: bool,
    /// USB hubs and the host controllers are not offered
    pub hub: bool,
}

pub fn host_usb() -> Vec<HostUsb> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir("/sys/bus/usb/devices") else { return out };
    for e in rd.flatten() {
        let p = e.path();
        let read = |f: &str| std::fs::read_to_string(p.join(f)).map(|s| s.trim().to_string()).unwrap_or_default();
        let (vendor, product) = (read("idVendor"), read("idProduct"));
        if vendor.is_empty() {
            continue;
        }
        let (bus, devnum) = (read("busnum"), read("devnum"));
        let dev = PathBuf::from(format!("/dev/bus/usb/{:0>3}/{:0>3}", bus, devnum));
        let name = [read("manufacturer"), read("product")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        let writable = std::fs::OpenOptions::new().write(true).open(&dev).is_ok();
        let hub = read("bDeviceClass") == "09";
        out.push(HostUsb { vendor, product, name: if name.is_empty() { tr("USB device").to_string() } else { name }, dev, writable, hub });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out.dedup_by(|a, b| a.vendor == b.vendor && a.product == b.product);
    out
}

/// The process of a running machine (from its pid file, checked against /proc so a reused pid never counts).
pub fn running_pid(lib: &Library, id: &str) -> Option<i32> {
    let p = run_paths(lib, id);
    let pid: i32 = std::fs::read_to_string(&p.pid).ok()?.trim().parse().ok()?;
    let cmd = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let needle = p.qmp.display().to_string();
    if String::from_utf8_lossy(&cmd).contains(&needle) {
        Some(pid)
    } else {
        None
    }
}

pub fn is_running(lib: &Library, id: &str) -> bool {
    running_pid(lib, id).is_some()
}

pub fn qmp(lib: &Library, id: &str) -> Result<Qmp, String> {
    Qmp::connect(&run_paths(lib, id).qmp)
}

/// What happened at start that the person should know (devices left out and why).
pub type Notices = Vec<String>;

/// Starts a machine in the background. Returns the notices (USB devices that could not be shared…) or QEMU's
/// own error.
pub fn start(lib: &Library, m: &Machine, host: &Host, opts: StartOptions) -> Result<Notices, String> {
    if is_running(lib, &m.id) {
        return Ok(vec![]);
    }
    if host.qemu.is_none() {
        return Err(tr("QEMU is not installed on this computer (package qemu-system-x86).").into());
    }
    if m.network == NetworkMode::InternetOnly && host.netguard.is_none() {
        return Err(no_guard());
    }
    // the one place every start goes through (turning on, continuing a saved state, a snapshot with memory, a command
    // that starts it): an agent never starts a machine with network on a network the person keeps the agents off
    // (who calls: a call kalangod vouched for — an agent's — not a variable; and the network kept off the agents, as
    // kalangod says now)
    if crate::caller::vouched() {
        if let Some(why) = agent_blocked(m, true, &crate::caller::blocked_network().unwrap_or_default()) {
            return Err(why);
        }
    }
    let paths = run_paths(lib, &m.id);
    crate::library::check_run_dir(&crate::library::runtime_base(), &paths.dir)?;
    std::fs::create_dir_all(&paths.dir).map_err(|e| e.to_string())?;
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(&paths.dir, std::fs::Permissions::from_mode(0o700));
    for s in [&paths.qmp, &paths.vnc, &paths.qga, &paths.pid] {
        let _ = std::fs::remove_file(s);
    }
    // UEFI variables: each machine has its own copy of the template
    let dir = lib.dir(&m.id);
    let secure = m.firmware == Firmware::UefiSecureBoot && host.ovmf_secure_code.is_some();
    if m.firmware != Firmware::Bios {
        let (vars, tpl) =
            if secure { (dir.join("efivars-secure.fd"), host.ovmf_secure_vars.clone()) } else { (dir.join("efivars.fd"), host.ovmf_vars.clone()) };
        if !vars.exists() {
            match tpl {
                Some(t) => {
                    std::fs::copy(&t, &vars).map_err(|e| e.to_string())?;
                }
                None => return Err(tr("UEFI firmware (package ovmf) is not installed. Choose BIOS in the machine's settings or install it.").into()),
            }
        }
    }
    let mut notices = vec![];
    if !host.kvm {
        notices.push(tr("Without access to KVM the machine runs emulated and slow.").to_string());
    }
    // USB devices chosen for this machine: only the ones plugged in and that this user can open
    let present = host_usb();
    let mut usb = vec![];
    // a sandbox copy runs code an agent chose: no device of this computer goes into it, even if listed (defence in
    // depth; vm.clonar never lists one)
    let wanted: &[crate::model::UsbDevice] = if m.sandbox_of.is_some() { &[] } else { &m.usb };
    for u in wanted {
        match present.iter().find(|h| h.vendor == u.vendor && h.product == u.product) {
            Some(h) if h.writable => usb.push((u.vendor.clone(), u.product.clone())),
            Some(h) => notices.push(trf("{d}: no permission to share it (see USB in the settings).", &[("d", h.name.clone())])),
            None => {}
        }
    }
    for s in &m.shared {
        if !Path::new(&s.path).is_dir() {
            notices.push(trf("Shared folder {p} does not exist and was left out.", &[("p", s.path.clone())]));
        }
    }
    // a dedicated GPU must already belong to vfio-pci (kalangod does that, with approval); else QEMU fails late
    if m.gpu == crate::model::GpuMode::Dedicated {
        let dev = m.gpu_device.clone().unwrap_or_default();
        let driver = std::fs::read_link(format!("/sys/bus/pci/devices/{dev}/driver"))
            .ok()
            .and_then(|l| l.file_name().map(|n| n.to_string_lossy().to_string()));
        if driver.as_deref() != Some("vfio-pci") {
            return Err(trf(
                "The GPU {d} is not given to virtual machines yet (driver vfio-pci): ask for it in Ajustes › Vídeo e GPU.",
                &[("d", dev)],
            ));
        }
    }
    let args = command_line(m, lib, host, &paths, opts, &usb, host_audio());
    let qemu_path = qemu_bin();
    let mut cmd = Command::new(&qemu_path);
    cmd.args(&args);
    // nothing of this program's environment decides what code QEMU loads: no LD_* variable goes along (the guard's
    // LD_PRELOAD is set below, by us)
    for k in loader_vars(std::env::vars_os().map(|(k, _)| k)) {
        cmd.env_remove(&k);
    }
    // "internet only": the guard (built into this program) is written into the machine's runtime folder, checked byte
    // for byte, and goes into QEMU — or the machine does not start (never a silently open network)
    let guard = match m.network {
        NetworkMode::InternetOnly => {
            let bytes = host.netguard.ok_or_else(no_guard)?;
            let (file, ino) = crate::guard::place(&paths.dir, bytes)?;
            cmd.env("LD_PRELOAD", &file).env("KALANGO_NETGUARD_LOG", paths.dir.join("rede-bloqueada.log"));
            for (k, v) in crate::netconf::guard_env() {
                cmd.env(k, v);
            }
            Some((file, ino, bytes))
        }
        _ => None,
    };
    // a sandbox copy's QEMU carries a mark kalangod finds in /proc, wherever its sockets are (to turn it off when this
    // computer joins a network kept off the agents)
    if m.sandbox_of.is_some() {
        cmd.env("KALANGO_VD_COPIA", "1");
    }
    let out = cmd.output().map_err(|e| trf("QEMU did not start: {e}", &[("e", e.to_string())]))?;
    // what the machine started with: settings changed later apply at the next start (see settings::pending)
    let _ = std::fs::write(paths.dir.join("started.json"), serde_json::to_vec(m).unwrap_or_default());
    let _ = std::fs::write(paths.dir.join("placa-de-som"), opts.sound_card.unwrap_or(SoundCard::of(m)).word());
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(explain(&err));
    }
    // the socket appears right away with -daemonize; wait a moment for it
    for _ in 0..50 {
        if paths.qmp.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let pid = running_pid(lib, &m.id);
    if let Some((file, ino, bytes)) = &guard {
        let loaded = pid.is_some_and(|pid| crate::guard::loaded(pid, file, *ino, bytes));
        if !loaded {
            let _ = kill(lib, &m.id);
            return Err(tr("The machine was turned off: its “internet only” network could not be enforced (the guard did not load into QEMU).").into());
        }
    }
    // the process is the QEMU we started, and runs only the system's code (and the guard): no other library slipped in
    if let Some(pid) = pid {
        let exe_ok = same_exe(pid, &qemu_path);
        let maps = std::fs::read_to_string(format!("/proc/{pid}/maps")).unwrap_or_default();
        let extra: Vec<PathBuf> = guard.iter().map(|g| g.0.clone()).collect();
        let foreign = foreign_code(&maps, &extra);
        if !exe_ok || foreign.is_some() {
            let _ = kill(lib, &m.id);
            return Err(trf(
                "The machine was turned off: its QEMU is not the system's or runs code from outside the system's folders ({f}).",
                &[("f", foreign.unwrap_or_else(|| "exe".into()))],
            ));
        }
    }
    enforce_network(lib, m);
    Ok(notices)
}

/// "No network": the cable unplugged. Again after every snapshot with memory is loaded (the link state comes back
/// with the snapshot).
pub fn enforce_network(lib: &Library, m: &Machine) {
    if m.network == NetworkMode::None {
        if let Ok(mut q) = qmp(lib, &m.id) {
            unplug_cable(&mut q, m);
        }
    }
}

/// As `enforce_network`, on a QMP connection already open (QEMU serves one client at a time: a second connection
/// would wait for the first to close).
pub fn unplug_cable(q: &mut Qmp, m: &Machine) {
    if m.network == NetworkMode::None {
        let _ = q.execute("set_link", Some(json!({ "name": "net0", "up": false })));
    }
}

/// QEMU's error in words people understand, followed by QEMU's own line.
pub fn explain(err: &str) -> String {
    let first = err.lines().rfind(|l| !l.trim().is_empty()).unwrap_or(err).trim();
    let first = first.trim_start_matches("qemu-system-x86_64: ");
    let why = if err.contains("Could not set up host forwarding rule") {
        tr("A forwarded port is already in use on this computer.")
    } else if err.contains("Permission denied") && err.contains("kvm") {
        tr("No permission to use KVM.")
    } else if err.contains("Failed to get \"write\" lock") || err.contains("Failed to get shared \"write\" lock") {
        tr("The disk is in use by another program (another copy of this machine is running?).")
    } else if err.contains("cannot set up guest memory") || err.contains("Cannot allocate memory") {
        tr("There is not enough free memory for this machine.")
    } else if err.contains("No such file or directory") {
        tr("A file of the machine is missing.")
    } else {
        tr("QEMU refused to start the machine.")
    };
    format!("{why} ({first})")
}

pub fn pause(lib: &Library, id: &str) -> Result<(), String> {
    qmp(lib, id)?.execute("stop", None).map(|_| ())
}

pub fn resume(lib: &Library, id: &str) -> Result<(), String> {
    qmp(lib, id)?.execute("cont", None).map(|_| ())
}

/// Asks the guest to shut down (like pressing the power button).
pub fn shutdown(lib: &Library, id: &str) -> Result<(), String> {
    qmp(lib, id)?.execute("system_powerdown", None).map(|_| ())
}

pub fn reset(lib: &Library, id: &str) -> Result<(), String> {
    qmp(lib, id)?.execute("system_reset", None).map(|_| ())
}

/// Turns the machine off at once (like pulling the plug), and waits for the process to go.
pub fn kill(lib: &Library, id: &str) -> Result<(), String> {
    let pid = running_pid(lib, id);
    // a QEMU that hangs (its monitor does not answer) must not hang this: two seconds for QMP
    let r = Qmp::connect_within(&run_paths(lib, id).qmp, Duration::from_secs(2)).and_then(|mut q| q.execute("quit", None).map(|_| ()));
    if let Some(pid) = pid {
        for i in 0..160 {
            if !Path::new(&format!("/proc/{pid}")).exists() {
                break;
            }
            // QMP did not get through: end it the hard way (only this exact pid, checked above); a QEMU stuck in its
            // main loop ignores SIGTERM, so SIGKILL after that
            if i == 60 {
                unsafe { libc::kill(pid, libc::SIGTERM) };
            }
            if i == 120 {
                unsafe { libc::kill(pid, libc::SIGKILL) };
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    if is_running(lib, id) {
        r.and(Err(tr("The machine did not turn off.").into()))
    } else {
        Ok(())
    }
}

/// The run state as QEMU says: "running", "paused", "shutdown"… or None when the machine is off.
pub fn state(lib: &Library, id: &str) -> Option<String> {
    if !is_running(lib, id) {
        return None;
    }
    let mut q = qmp(lib, id).ok()?;
    q.set_timeout(Duration::from_secs(2));
    q.status().ok()
}

/// Puts an image in the CD/DVD drive (or empties it) while the machine runs.
pub fn change_cd(lib: &Library, id: &str, iso: Option<&Path>) -> Result<(), String> {
    let mut q = qmp(lib, id)?;
    match iso {
        Some(p) => q
            .execute(
                "blockdev-change-medium",
                Some(json!({ "id": "cdrom0", "filename": p.display().to_string(), "format": "raw", "read-only-mode": "read-only" })),
            )
            .map(|_| ()),
        None => q.execute("eject", Some(json!({ "id": "cdrom0", "force": true }))).map(|_| ()),
    }
}

/// Connects or disconnects a USB device of this computer to the running machine.
pub fn usb_attach(lib: &Library, id: &str, vendor: &str, product: &str, on: bool) -> Result<(), String> {
    let mut q = qmp(lib, id)?;
    let dev = format!("usb-{vendor}-{product}");
    if on {
        q.execute(
            "device_add",
            Some(json!({ "driver": "usb-host", "bus": "xhci.0", "vendorid": format!("0x{vendor}"), "productid": format!("0x{product}"), "id": dev })),
        )
        .map(|_| ())
    } else {
        q.execute("device_del", Some(json!({ "id": dev }))).map(|_| ())
    }
}

/// Forwards a port while the machine runs (QEMU's user network takes it at once).
pub fn hostfwd(lib: &Library, id: &str, proto: &str, host: u16, guest: u16, add: bool) -> Result<(), String> {
    // as at start: an "internet only" machine's ports listen on this computer only; "no network" forwards nothing
    let mode = lib.load(id).map(|m| m.network).unwrap_or_default();
    if add && mode == NetworkMode::None {
        return Err(tr("The machine has no network.").into());
    }
    let bind = if mode == NetworkMode::InternetOnly { "127.0.0.1" } else { "" };
    let mut q = qmp(lib, id)?;
    let line = if add { format!("hostfwd_add net0 {proto}:{bind}:{host}-:{guest}") } else { format!("hostfwd_remove net0 {proto}:{bind}:{host}") };
    let out = q.execute("human-monitor-command", Some(json!({ "command-line": line })))?;
    // the monitor answers in words: removing says "… removed", a failure says what failed
    let text = out.as_str().unwrap_or("").trim().to_string();
    let low = text.to_lowercase();
    if text.is_empty() || (low.contains("removed") && !low.contains("not")) {
        Ok(())
    } else {
        Err(text)
    }
}

/// A monitor command's text answer (for checks: "info usernet", "info qtree"…).
pub fn monitor(lib: &Library, id: &str, line: &str) -> Result<String, String> {
    let mut q = qmp(lib, id)?;
    q.execute("human-monitor-command", Some(json!({ "command-line": line }))).map(|v| v.as_str().unwrap_or("").to_string())
}

/// The machine as it was when it started (None when it is off or started by an older version).
pub fn started_with(lib: &Library, id: &str) -> Option<Machine> {
    if !is_running(lib, id) {
        return None;
    }
    serde_json::from_slice(&std::fs::read(run_paths(lib, id).dir.join("started.json")).ok()?).ok()
}

/// Shuts the machine down (asking the guest first, then for real after `grace`) and starts it again with its
/// current settings.
pub fn restart_with_new_settings(lib: &Library, m: &Machine, host: &Host, grace: Duration) -> Result<Notices, String> {
    if is_running(lib, &m.id) {
        let _ = shutdown(lib, &m.id);
        let t0 = std::time::Instant::now();
        while is_running(lib, &m.id) && t0.elapsed() < grace {
            std::thread::sleep(Duration::from_millis(250));
        }
        if is_running(lib, &m.id) {
            kill(lib, &m.id)?;
        }
    }
    start(lib, m, host, StartOptions::default())
}

/// Saves a picture of the machine's screen (PNG).
pub fn screenshot(lib: &Library, id: &str, to: &Path) -> Result<(), String> {
    if let Some(p) = to.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    match qmp(lib, id)?.execute("screendump", Some(json!({ "filename": to.display().to_string(), "format": "png" }))) {
        Ok(_) => Ok(()),
        // a GL card (shared 3D) has no surface for screendump: one frame over VNC instead
        Err(e) if e.contains("no surface") => crate::vnc::grab_png(&run_paths(lib, id).vnc, to),
        Err(e) => Err(e),
    }
}

/// Snapshot errors in words people understand.
pub fn explain_snapshot(e: String) -> String {
    if e.contains("Migration is disabled") && e.contains("VirtFS") {
        tr("A shared folder is mounted in the machine: unmount it there (or turn the machine off) to keep its memory.").to_string()
    } else if e.contains("does not support snapshots") || e.contains("doesn't support") {
        tr("A disk of this machine cannot hold snapshots (only qcow2 disks can).").to_string()
    } else {
        e
    }
}

/// QEMU 8 cannot save the clipboard channel's state (its chardev blocks migration, and snapshots with memory are
/// migrations into the disk). So the channel is unplugged for the save or load and plugged back after; the guest's
/// vdagent reconnects by itself.
fn vdagent_off(q: &mut Qmp, m: &Machine) -> bool {
    if !m.clipboard {
        return false;
    }
    let del = q.execute("device_del", Some(json!({ "id": "vdport0" })));
    // the port goes at once, but its chardev is released a moment later
    let mut last = Err(String::new());
    for _ in 0..60 {
        last = q.execute("chardev-remove", Some(json!({ "id": "vdagent0" })));
        match &last {
            Ok(_) => break,
            Err(e) if e.contains("not found") => break,
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    if std::env::var_os("KVD_DEBUG").is_some() {
        eprintln!("vdagent_off: del {del:?} remove {last:?}");
    }
    true
}

/// As `vdagent_off`, and whether the channel really went: a machine still in its firmware has not taken the port yet
/// and keeps it ("unplug pending"); a snapshot then would wait on that forever (QEMU stops answering). None: it went
/// (or there was none); Some(reason): it did not, and nothing is saved or loaded.
fn vdagent_off_checked(q: &mut Qmp, m: &Machine) -> Result<bool, String> {
    let off = vdagent_off(q, m);
    if off {
        let gone = q.execute("chardev-remove", Some(json!({ "id": "vdagent0" }))).err().is_some_and(|e| e.contains("not found"));
        if !gone {
            vdagent_on(q);
            return Err(tr("The machine is still starting (its clipboard channel is busy): take or load the snapshot in a moment.").into());
        }
    }
    Ok(off)
}

fn vdagent_on(q: &mut Qmp) {
    let a = q.execute(
        "chardev-add",
        Some(json!({ "id": "vdagent0", "backend": { "type": "qemu-vdagent", "data": { "clipboard": true, "mouse": false } } })),
    );
    let b = q.execute(
        "device_add",
        Some(json!({ "driver": "virtserialport", "chardev": "vdagent0", "name": "com.redhat.spice.0", "id": "vdport0", "bus": "vser.0" })),
    );
    if std::env::var_os("KVD_DEBUG").is_some() {
        eprintln!("vdagent_on: add {a:?} device {b:?}");
    }
}

/// Plugs or unplugs the clipboard channel of a running machine (the switch in its window).
pub fn set_clipboard_channel(lib: &Library, id: &str, on: bool) -> Result<(), String> {
    let mut q = qmp(lib, id)?;
    let mut m = Machine::new(id, "");
    m.clipboard = true;
    if on {
        vdagent_on(&mut q);
    } else {
        vdagent_off(&mut q, &m);
    }
    Ok(())
}

fn disk_nodes(m: &Machine) -> Vec<String> {
    (0..m.disks.len()).map(|i| format!("disk{i}")).collect()
}

/// Takes a snapshot: with the machine running, memory and devices too (it comes back running where it was);
/// stopped, the disks only.
pub fn snapshot_save(lib: &Library, m: &Machine, tag: &str) -> Result<bool, String> {
    if m.disks.is_empty() {
        return Err(tr("The machine has no disk to keep the snapshot in.").into());
    }
    if is_running(lib, &m.id) {
        let mut q = qmp(lib, &m.id)?;
        patient(lib, m, &mut q);
        let job = format!("save-{tag}");
        let off = vdagent_off_checked(&mut q, m)?;
        let r = q
            .execute("snapshot-save", Some(json!({ "job-id": job, "tag": tag, "vmstate": "disk0", "devices": disk_nodes(m) })))
            .and_then(|_| q.wait_job(&job, job_wait(m)))
            .map_err(explain_snapshot);
        if off {
            vdagent_on(&mut q);
        }
        if r.is_ok() {
            record_card(lib, &m.id, tag);
            record_disc(lib, &m.id, tag);
        }
        r.map(|_| true)
    } else {
        for d in &m.disks {
            img_snapshot(&lib.disk_path(m, d), "-c", tag)?;
        }
        Ok(false)
    }
}

/// Goes back to a snapshot. A snapshot with memory resumes running (the machine is started frozen first if it was
/// off); a disk-only one needs the machine off.
pub fn snapshot_load(lib: &Library, m: &Machine, host: &Host, tag: &str, with_memory: bool) -> Result<(), String> {
    let running = is_running(lib, &m.id);
    if with_memory {
        // the devices the snapshot was taken with: its recorded sound card, or (an older snapshot) each card in turn
        let cards = match recorded_card(lib, &m.id, tag) {
            Some(c) => vec![c],
            None => SoundCard::candidates(m),
        };
        let mut last = String::new();
        for (i, card) in cards.iter().enumerate() {
            let now = std::fs::read_to_string(run_paths(lib, &m.id).dir.join("placa-de-som")).ok().and_then(|w| SoundCard::from_word(w.trim()));
            if is_running(lib, &m.id) && now != Some(*card) {
                kill(lib, &m.id)?;
            }
            if !is_running(lib, &m.id) {
                start(lib, m, host, StartOptions { paused: true, sound_card: Some(*card) })?;
            }
            match load_into_running(lib, m, tag) {
                Ok(()) => {
                    record_card(lib, &m.id, tag);
                    return Ok(());
                }
                Err(e) if devices_differ(&e) && i + 1 < cards.len() => last = e,
                Err(e) => {
                    last = e;
                    break;
                }
            }
        }
        if devices_differ(&last) {
            let _ = kill(lib, &m.id);
            return Err(trf(
                "This snapshot was taken with other devices and cannot be resumed with its memory ({e}). Go back to it with the machine off (its disk only), or start the machine fresh.",
                &[("e", last)],
            ));
        }
        Err(last)
    } else {
        if running {
            kill(lib, &m.id)?;
        }
        for d in &m.disks {
            img_snapshot(&lib.disk_path(m, d), "-a", tag)?;
        }
        if running {
            start(lib, m, host, StartOptions::default())?;
        }
        Ok(())
    }
}

/// Loads a snapshot with memory into the running (paused) QEMU and lets it run.
fn load_into_running(lib: &Library, m: &Machine, tag: &str) -> Result<(), String> {
    let mut q = qmp(lib, &m.id)?;
    patient(lib, m, &mut q);
    let job = format!("load-{tag}");
    let off = vdagent_off(&mut q, m);
    let r = q
        .execute("snapshot-load", Some(json!({ "job-id": job, "tag": tag, "vmstate": "disk0", "devices": disk_nodes(m) })))
        .and_then(|_| q.wait_job(&job, job_wait(m)))
        .map_err(explain_snapshot);
    if off {
        vdagent_on(&mut q);
    }
    r?;
    unplug_cable(&mut q, m);
    if q.status()? != "running" {
        q.execute("cont", None)?;
    }
    Ok(())
}

pub fn snapshot_delete(lib: &Library, m: &Machine, tag: &str) -> Result<(), String> {
    if is_running(lib, &m.id) {
        let mut q = qmp(lib, &m.id)?;
        patient(lib, m, &mut q);
        let job = format!("del-{tag}");
        q.execute("snapshot-delete", Some(json!({ "job-id": job, "tag": tag, "devices": disk_nodes(m) })))?;
        q.wait_job(&job, job_wait(m))
    } else {
        for d in &m.disks {
            img_snapshot(&lib.disk_path(m, d), "-d", tag)?;
        }
        Ok(())
    }
}

/// The snapshot tags inside a disk file (to reconcile machine.json with the disk).
pub fn disk_snapshots(path: &Path) -> Vec<String> {
    let Ok(out) = Command::new(qemu_img_bin()).args(["snapshot", "-U", "-l"]).arg(path).output() else { return vec![] };
    String::from_utf8_lossy(&out.stdout).lines().skip(2).filter_map(|l| l.split_whitespace().nth(1).map(String::from)).collect()
}

fn img_snapshot(disk: &Path, op: &str, tag: &str) -> Result<(), String> {
    let out = Command::new(qemu_img_bin()).args(["snapshot", op, tag]).arg(disk).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// "Save state and close": keeps memory and devices in the disk and turns the machine off; the next start comes
/// back where it was.
pub fn save_state_and_close(lib: &Library, m: &Machine) -> Result<(), String> {
    let mut q = qmp(lib, &m.id)?;
    patient(lib, m, &mut q);
    let _ = q.execute("snapshot-delete", Some(json!({ "job-id": "del-saved", "tag": SAVED_STATE_TAG, "devices": disk_nodes(m) })));
    let _ = q.wait_job("del-saved", Duration::from_secs(60));
    let off = vdagent_off(&mut q, m);
    let r = q
        .execute("snapshot-save", Some(json!({ "job-id": "save-state", "tag": SAVED_STATE_TAG, "vmstate": "disk0", "devices": disk_nodes(m) })))
        .and_then(|_| q.wait_job("save-state", job_wait(m)))
        .map_err(explain_snapshot);
    if let Err(e) = r {
        if off {
            vdagent_on(&mut q);
        }
        return Err(e);
    }
    record_card(lib, &m.id, SAVED_STATE_TAG);
    record_disc(lib, &m.id, SAVED_STATE_TAG);
    drop(q);
    kill(lib, &m.id)
}

/// Starts a machine; with a saved state, it resumes from it (and the state is dropped from the disk afterwards).
pub fn start_or_resume(lib: &Library, m: &Machine, host: &Host) -> Result<Notices, String> {
    if !m.saved_state {
        return start(lib, m, host, StartOptions::default());
    }
    // the sound card the state was saved with — or, an older state without the record, each card in turn
    let cards = match recorded_card(lib, &m.id, SAVED_STATE_TAG) {
        Some(c) => vec![c],
        None => SoundCard::candidates(m),
    };
    let mut notes = vec![];
    let mut loaded: Result<(), String> = Err(String::new());
    for (i, card) in cards.iter().enumerate() {
        if is_running(lib, &m.id) {
            kill(lib, &m.id)?;
        }
        notes = start(lib, m, host, StartOptions { paused: true, sound_card: Some(*card) })?;
        let mut q = qmp(lib, &m.id)?;
        patient(lib, m, &mut q);
        let off = vdagent_off(&mut q, m);
        loaded = q
            .execute("snapshot-load", Some(json!({ "job-id": "load-state", "tag": SAVED_STATE_TAG, "vmstate": "disk0", "devices": disk_nodes(m) })))
            .and_then(|_| q.wait_job("load-state", job_wait(m)));
        if off {
            vdagent_on(&mut q);
        }
        match &loaded {
            Ok(()) => break,
            Err(e) if devices_differ(e) && i + 1 < cards.len() => continue,
            Err(_) => break,
        }
    }
    let mut q = qmp(lib, &m.id)?;
    unplug_cable(&mut q, m);
    // a state that did not load leaves the machine half-way: it starts over from the firmware (a cold boot)
    if loaded.is_err() {
        let _ = q.execute("system_reset", None);
    }
    if q.status().ok().as_deref() != Some("running") {
        q.execute("cont", None)?;
    }
    let _ = q.execute("snapshot-delete", Some(json!({ "job-id": "del-state", "tag": SAVED_STATE_TAG, "devices": disk_nodes(m) })));
    let _ = q.wait_job("del-state", Duration::from_secs(120));
    match loaded {
        Ok(()) => Ok(notes),
        // the state did not load with any sound card (the settings changed since?): the machine starts fresh, and says
        Err(e) => Ok([notes, vec![trf("The saved state could not be resumed ({e}); the machine started fresh.", &[("e", e)])]].concat()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PortForward, SharedFolder};

    fn host() -> Host {
        Host {
            cpus: 16,
            memory_mb: 46 * 1024,
            kvm: true,
            kvm_device: true,
            qemu: Some("8.2.2".into()),
            qemu_img: true,
            ovmf_code: Some("/fw/CODE.fd".into()),
            ovmf_vars: Some("/fw/VARS.fd".into()),
            ovmf_secure_code: Some("/fw/SEC.fd".into()),
            ovmf_secure_vars: Some("/fw/SECVARS.fd".into()),
            swtpm: false,
            free_bytes: 0,
            vsock: true,
            render_node: Some("/dev/dri/renderD128".into()),
            netguard: Some(b"guard"),
        }
    }

    fn args(m: &Machine, h: &Host) -> String {
        let lib = Library { root: "/lib".into() };
        let p = run_paths(&lib, &m.id);
        command_line(m, &lib, h, &p, StartOptions::default(), &[("0781".into(), "5581".into())], "pa").join(" ")
    }

    #[test]
    fn the_command_line_follows_the_machine() {
        let mut m = Machine::new("lab", "Lab, um");
        m.cpus = 4;
        m.memory_mb = 8192;
        m.cdrom = Some("/".into()); // exists
        m.boot_cd_first = true;
        m.forwards.push(PortForward { proto: "tcp".into(), host: 2222, guest: 22, label: String::new() });
        m.shared.push(SharedFolder { path: "/".into(), tag: "raiz".into(), read_only: true });
        let a = args(&m, &host());
        assert!(a.contains("-name Lab,, um,process=kvd-lab"), "{a}");
        assert!(a.contains("-accel kvm -cpu host,-vmx,-svm"));
        assert!(a.contains("-smp 4 -m 8192M"));
        assert!(a.contains("file=/fw/CODE.fd") && a.contains("file=/lib/lab/efivars.fd"));
        assert!(a.contains("driver=qcow2,file=disk0-file,node-name=disk0"));
        assert!(a.contains("virtio-blk-pci,drive=disk0,id=vd0,bootindex=2"));
        assert!(a.contains("ide-cd,drive=cd0,bus=ide.1,id=cdrom0,bootindex=1"));
        assert!(a.contains("hostfwd=tcp::2222-:22"));
        assert!(a.contains("usb-host,bus=xhci.0,vendorid=0x0781,productid=0x5581"));
        assert!(a.contains("-display none -vnc unix:"));
        let mut g = m.clone();
        g.gpu = crate::model::GpuMode::Shared3d;
        let b = args(&g, &host());
        assert!(b.contains("-device virtio-vga-gl -display egl-headless,rendernode=/dev/dri/renderD128 -vnc unix:"), "{b}");
        assert!(a.contains(&format!(
            "vhost-vsock-pci,guest-cid={},id=vsock0",
            crate::integrated::cid(&crate::integrated::key(&Library { root: "/lib".into() }, "lab"))
        )));
        assert!(a.contains("qemu-vdagent,id=vdagent0,clipboard=on") && a.contains("name=com.redhat.spice.0,id=vdport0"));
        assert!(a.contains("mount_tag=raiz,security_model=none,id=fs0,readonly=on"));
        assert!(a.contains("-audiodev pa,id=snd0") && a.contains("hda-output"));
        // no audio server here now: the same card, with QEMU's silent backend
        let lib = Library { root: "/lib".into() };
        let silent = command_line(&m, &lib, &host(), &run_paths(&lib, &m.id), StartOptions::default(), &[], "none").join(" ");
        assert!(silent.contains("-audiodev none,id=snd0") && silent.contains("hda-output"), "{silent}");
        assert!(a.ends_with(&format!("-pidfile {}", run_paths(&Library { root: "/lib".into() }, "lab").pid.display())));
        assert!(!a.contains(" -S "));
    }

    #[test]
    fn choices_change_the_line() {
        let mut m = Machine::new("x", "X");
        m.firmware = Firmware::Bios;
        m.network = NetworkMode::None;
        m.clipboard = false;
        m.sound = false;
        m.nested = true;
        let mut h = host();
        h.kvm = false;
        let a = args(&m, &h);
        assert!(!a.contains("pflash"));
        // no network: the card stays (snapshots with memory), restricted, and no port is forwarded
        assert!(a.contains("-nic user,id=net0,model=virtio-net-pci,restrict=on "), "{a}");
        assert!(!a.contains("vdagent"));
        assert!(!a.contains("audiodev"));
        assert!(a.contains("-accel tcg -cpu max"));
        m.firmware = Firmware::UefiSecureBoot;
        let a = args(&m, &host());
        assert!(a.contains("q35,smm=on") && a.contains("file=/fw/SEC.fd") && a.contains("efivars-secure.fd"));
        assert!(a.contains("-cpu host "), "nested keeps vmx: {a}");
    }

    #[test]
    fn the_network_mode_never_changes_the_devices() {
        let mut m = Machine::new("n", "N");
        m.forwards.push(PortForward { proto: "tcp".into(), host: 2222, guest: 22, label: String::new() });
        let mut lines = vec![];
        for mode in [NetworkMode::Nat, NetworkMode::InternetOnly, NetworkMode::None] {
            m.network = mode;
            let a = args(&m, &host());
            let nic = a.split(" -nic ").nth(1).unwrap().split(' ').next().unwrap().to_string();
            // everything but the user network's options is the same
            lines.push(a.replace(&nic, "NIC"));
            match mode {
                NetworkMode::Nat => assert_eq!(nic, "user,id=net0,model=virtio-net-pci,hostfwd=tcp::2222-:22"),
                // the forwarded port listens on this computer only, not on the home network
                NetworkMode::InternetOnly => assert_eq!(nic, "user,id=net0,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:2222-:22"),
                NetworkMode::None => assert_eq!(nic, "user,id=net0,model=virtio-net-pci,restrict=on"),
            }
        }
        assert!(lines.windows(2).all(|w| w[0] == w[1]));
    }

    #[test]
    fn an_agent_does_not_start_a_machine_with_network_on_a_network_kept_off_the_agents() {
        let mut m = Machine::new("c", "C");
        m.network = NetworkMode::InternetOnly;
        assert!(agent_blocked(&m, true, "Celular de Ana").unwrap().contains("Celular de Ana"));
        assert!(agent_blocked(&m, false, "Celular de Ana").is_none(), "the person decides for themselves");
        assert!(agent_blocked(&m, true, "").is_none(), "not on a blocked network");
        m.network = NetworkMode::Nat;
        assert!(agent_blocked(&m, true, "Celular de Ana").is_some());
        m.network = NetworkMode::None;
        assert!(agent_blocked(&m, true, "Celular de Ana").is_none(), "no network: fine");
    }

    #[test]
    fn a_snapshot_s_sound_card_is_recorded_and_used() {
        let d = std::env::temp_dir().join(format!("kvd-placa-{}", std::process::id()));
        let lib = Library::at(&d);
        let mut m = Machine::new("s", "S");
        m.sound = true;
        std::fs::create_dir_all(lib.dir("s")).unwrap();
        // nothing recorded (an older snapshot): the machine's own card first, then each other
        assert_eq!(recorded_card(&lib, "s", "s1"), None);
        assert_eq!(SoundCard::candidates(&m), vec![SoundCard::Output, SoundCard::None, SoundCard::Duplex]);
        // the card the running QEMU had is kept with the snapshot
        let run = run_paths(&lib, "s").dir;
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(run.join("placa-de-som"), SoundCard::None.word()).unwrap();
        record_card(&lib, "s", "s1");
        assert_eq!(recorded_card(&lib, "s", "s1"), Some(SoundCard::None));
        // and the start for that snapshot has that card, whatever the machine's settings say now
        let paths = run_paths(&lib, "s");
        let with = command_line(&m, &lib, &host(), &paths, StartOptions { paused: true, sound_card: Some(SoundCard::None) }, &[], "pa").join(" ");
        assert!(!with.contains("intel-hda"), "{with}");
        let own = command_line(&m, &lib, &host(), &paths, StartOptions::default(), &[], "pa").join(" ");
        assert!(own.contains("hda-output"));
        assert!(devices_differ("qemu-system-x86_64: Unknown savevm section or instance 'hda-audio' 0"));
        assert!(devices_differ("Error -22 while loading VM state"));
        assert!(!devices_differ("Disk full"));
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&run);
    }

    #[test]
    fn bigger_machines_get_more_time_for_their_memory() {
        let mut m = Machine::new("x", "X");
        m.memory_mb = 512;
        assert_eq!(answer_wait(&m), Duration::from_secs(120));
        m.memory_mb = 32 * 1024;
        assert_eq!(answer_wait(&m), Duration::from_secs(120 + 32 * 30));
        assert_eq!(job_wait(&m), Duration::from_secs(32 * 120));
    }

    #[test]
    fn the_loader_s_variables_do_not_reach_qemu() {
        let keys = ["LD_PRELOAD", "LD_LIBRARY_PATH", "LD_AUDIT", "GCONV_PATH", "GIO_EXTRA_MODULES", "HOME", "PATH", "XDG_RUNTIME_DIR"];
        let out = loader_vars(keys.iter().map(std::ffi::OsString::from));
        assert_eq!(out, ["LD_PRELOAD", "LD_LIBRARY_PATH", "LD_AUDIT", "GCONV_PATH", "GIO_EXTRA_MODULES"].map(std::ffi::OsString::from).to_vec());
    }

    #[test]
    fn the_process_s_program_is_compared() {
        let me = std::process::id() as i32;
        let exe = std::fs::read_link("/proc/self/exe").unwrap();
        assert!(same_exe(me, &exe));
        assert!(!same_exe(me, Path::new("/usr/bin/sh")), "another program");
    }

    #[test]
    fn code_from_outside_the_system_is_found() {
        let maps = "55d0-55d1 r-xp 0 103:07 1 /usr/bin/qemu-system-x86_64\n\
                    7f00-7f01 r-xp 0 103:07 2 /usr/lib/x86_64-linux-gnu/libc.so.6\n\
                    7f02-7f03 r--p 0 103:07 3 /home/ana/dados.bin\n\
                    7f04-7f05 r-xp 0 0:5 4 /run/user/1000/kalango-virtualdesk/x/c/netguard.so\n\
                    7f06-7f07 r-xp 0 0:0 0 [vdso]\n";
        let guard = PathBuf::from("/run/user/1000/kalango-virtualdesk/x/c/netguard.so");
        assert_eq!(foreign_code(maps, std::slice::from_ref(&guard)), None, "the system's code, data files and the guard");
        assert_eq!(foreign_code(maps, &[]), Some(guard.display().to_string()), "the guard is only allowed where we put it");
        let evil = format!("{maps}7f08-7f09 r-xp 0 103:07 5 /home/ana/.local/lib/libmal.so\n");
        assert_eq!(foreign_code(&evil, &[guard]), Some("/home/ana/.local/lib/libmal.so".into()));
    }

    #[test]
    fn internet_only_without_its_guard_does_not_start() {
        let d = std::env::temp_dir().join(format!("kvd-guard-{}", std::process::id()));
        let lib = Library::at(&d);
        let mut m = Machine::new("g", "G");
        m.network = NetworkMode::InternetOnly;
        let mut h = host();
        h.netguard = None;
        let e = start(&lib, &m, &h, StartOptions::default()).unwrap_err();
        assert!(e.contains("libkalango_netguard.so"), "{e}");
        assert!(!run_paths(&lib, "g").pid.exists(), "nothing was started");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn snapshot_errors_are_explained() {
        let e = explain_snapshot("Migration is disabled when VirtFS export path '/x' is mounted in the guest using mount_tag 't'".into());
        assert!(e.starts_with("A shared folder is mounted"), "{e}");
        assert_eq!(explain_snapshot("other".into()), "other");
    }

    #[test]
    fn qemu_errors_are_explained() {
        let e = explain("qemu-system-x86_64: -nic user,hostfwd=tcp::22-:22: Could not set up host forwarding rule 'tcp::22-:22'");
        assert!(e.starts_with("A forwarded port is already in use"), "{e}");
        assert!(explain("weird").starts_with("QEMU refused"));
    }
}
