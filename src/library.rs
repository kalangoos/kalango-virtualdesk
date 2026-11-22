//! The library: the folder that holds one folder per machine, and what this computer offers (KVM, QEMU, firmware,
//! processors, memory, free space).
//!
//! The library lives in `$XDG_DATA_HOME/kalango/virtualdesk/maquinas`; `KALANGO_VIRTUALDESK_DIR` replaces it (tests and
//! screenshots use a folder under `target/`). Sockets go to `$XDG_RUNTIME_DIR/kalango-virtualdesk/<library hash>/<id>`
//! (short paths: a Unix socket path has to fit in 108 bytes).

use crate::i18n::{tr, trf};
use crate::model::{slug, Disk, Machine};
use std::path::{Path, PathBuf};
use std::process::Command;

/// QEMU and qemu-img, from the system's own folders only (never the PATH: a folder of the person's first in the PATH
/// would run another program as the machine, with the guard and the checks around it).
pub const TRUSTED_DIRS: &[&str] = &["/usr/bin", "/usr/libexec/kalango", "/usr/local/bin"];

/// A program in the trusted folders that is root's and only root may change (nor its folder).
pub fn trusted(name: &str) -> Option<PathBuf> {
    trusted_in(TRUSTED_DIRS, name)
}

/// As `trusted`, in these folders.
pub fn trusted_in(dirs: &[&str], name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let safe = |p: &Path| std::fs::metadata(p).is_ok_and(|m| m.uid() == 0 && m.mode() & 0o022 == 0);
    dirs.iter().map(|d| Path::new(d).join(name)).find(|p| p.is_file() && safe(p) && p.parent().is_some_and(safe))
}

/// The QEMU that runs the machines (where it would be when it is missing, for the error).
pub fn qemu_bin() -> PathBuf {
    trusted("qemu-system-x86_64").unwrap_or_else(|| PathBuf::from("/usr/bin/qemu-system-x86_64"))
}

pub fn qemu_img_bin() -> PathBuf {
    trusted("qemu-img").unwrap_or_else(|| PathBuf::from("/usr/bin/qemu-img"))
}

#[derive(Clone, Debug)]
pub struct Library {
    pub root: PathBuf,
}

impl Library {
    /// The person's library. Opening it never creates its folder: that happens only when a machine is made (created,
    /// imported or copied — `save`, `create`, `import_disk`), so starting the window, listing or asking about machines
    /// leaves the person's home as it was.
    pub fn open_default() -> Library {
        let root = match std::env::var_os("KALANGO_VIRTUALDESK_DIR") {
            Some(d) => PathBuf::from(d),
            None => data_home().join("kalango/virtualdesk/maquinas"),
        };
        Library::at(root)
    }

    /// The same as `open_default` (kept for the callers that only look a machine up).
    pub fn existing_default() -> Library {
        Library::open_default()
    }

    /// A library at a folder, without creating it.
    pub fn at(root: impl Into<PathBuf>) -> Library {
        let root = root.into();
        // absolute: QEMU runs in the background from "/", so every path it gets must be absolute
        let root = std::fs::canonicalize(&root).unwrap_or_else(|_| if root.is_absolute() { root.clone() } else { std::env::current_dir().unwrap_or_default().join(&root) });
        Library { root }
    }

    pub fn dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    /// Where the machine's sockets and pid file go while it runs.
    pub fn run_dir(&self, id: &str) -> PathBuf {
        self.run_dir_in(&runtime_base(), id)
    }

    /// `run_dir` under `base`. A socket path has to fit in 108 bytes: when `base` and the id make it longer, the
    /// machine's folder is named by a hash of its id instead (still one folder per machine). Deeper than that, `start`
    /// refuses (`check_run_dir`).
    pub fn run_dir_in(&self, base: &Path, id: &str) -> PathBuf {
        let lib = base.join("kalango-virtualdesk").join(format!("{:08x}", hash(&self.root.to_string_lossy())));
        let full = lib.join(id);
        if full.join("qmp.sock").as_os_str().len() < 100 {
            full
        } else {
            lib.join(format!("{:08x}", hash(id)))
        }
    }

    /// Every machine, newest use first.
    pub fn list(&self) -> Vec<Machine> {
        let mut out = vec![];
        if let Ok(rd) = std::fs::read_dir(&self.root) {
            for e in rd.flatten() {
                if let Ok(m) = self.load(&e.file_name().to_string_lossy()) {
                    out.push(m);
                }
            }
        }
        out.sort_by(|a, b| b.last_run.unwrap_or(b.created).cmp(&a.last_run.unwrap_or(a.created)).then(a.name.cmp(&b.name)));
        out
    }

    pub fn load(&self, id: &str) -> Result<Machine, String> {
        let p = self.dir(id).join("machine.json");
        let b = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let mut m: Machine = serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", p.display()))?;
        m.id = id.to_string();
        Ok(m)
    }

    /// Writes machine.json (through a temporary file, so a crash never leaves half a file).
    pub fn save(&self, m: &Machine) -> Result<(), String> {
        let dir = self.dir(&m.id);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let tmp = dir.join(".machine.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(m).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, dir.join("machine.json")).map_err(|e| e.to_string())
    }

    /// An id (folder name) from the name that no machine uses yet.
    pub fn free_id(&self, name: &str) -> String {
        let base = slug(name);
        if !self.dir(&base).exists() {
            return base;
        }
        (2..).map(|i| format!("{base}-{i}")).find(|c| !self.dir(c).exists()).unwrap()
    }

    /// The absolute path of a machine's disk.
    pub fn disk_path(&self, m: &Machine, d: &Disk) -> PathBuf {
        let p = Path::new(&d.file);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.dir(&m.id).join(p)
        }
    }

    /// Creates a new machine: its folder, its empty disks (qcow2, growing as they are used) and machine.json.
    pub fn create(&self, mut m: Machine) -> Result<Machine, String> {
        if m.id.is_empty() || self.dir(&m.id).exists() {
            m.id = self.free_id(&m.name);
        }
        let dir = self.dir(&m.id);
        std::fs::create_dir_all(&dir)
            .map_err(|e| trf("Could not create the folder {p}: {e}", &[("p", dir.display().to_string()), ("e", e.to_string())]))?;
        for d in &m.disks {
            let p = self.disk_path(&m, d);
            if !p.exists() {
                if let Err(e) = create_disk(&p, d.size_gb) {
                    let _ = std::fs::remove_dir_all(&dir);
                    return Err(e);
                }
            }
        }
        m.created = crate::model::now();
        self.save(&m)?;
        Ok(m)
    }

    /// A full, independent copy of a stopped machine (its disks with their snapshots).
    pub fn clone_machine(&self, src: &Machine, name: &str) -> Result<Machine, String> {
        let mut m = src.clone();
        m.name = name.to_string();
        m.id = self.free_id(name);
        m.created = crate::model::now();
        m.last_run = None;
        m.saved_state = false;
        let dir = self.dir(&m.id);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        for (i, d) in src.disks.iter().enumerate() {
            let from = self.disk_path(src, d);
            let file = format!("disk{}.{}", if i == 0 { String::new() } else { (i + 1).to_string() }, d.format);
            let to = dir.join(&file);
            copy_file(&from, &to).inspect_err(|_| {
                let _ = std::fs::remove_dir_all(&dir);
            })?;
            m.disks[i].file = file;
        }
        // UEFI variables and snapshot pictures come along
        for extra in ["efivars.fd", "thumb.png", "placas-de-som.json", "discos-dos-snapshots.json"] {
            let f = self.dir(&src.id).join(extra);
            if f.exists() {
                let _ = std::fs::copy(&f, dir.join(extra));
            }
        }
        let snaps = self.dir(&src.id).join("snapshots");
        if snaps.is_dir() {
            let _ = std::fs::create_dir_all(dir.join("snapshots"));
            if let Ok(rd) = std::fs::read_dir(&snaps) {
                for e in rd.flatten() {
                    let _ = std::fs::copy(e.path(), dir.join("snapshots").join(e.file_name()));
                }
            }
        }
        self.save(&m)?;
        Ok(m)
    }

    /// A new machine whose disk is a copy of an existing disk image (qcow2, raw, vmdk, vdi, vhdx), converted to qcow2.
    pub fn import_disk(&self, image: &Path, mut m: Machine) -> Result<Machine, String> {
        m.id = self.free_id(&m.name);
        let dir = self.dir(&m.id);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let to = dir.join("disk.qcow2");
        let out = Command::new(qemu_img_bin()).args(["convert", "-p", "-O", "qcow2"]).arg(image).arg(&to).output().map_err(|e| qemu_img_missing(&e))?;
        if !out.status.success() {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(trf("Could not read the disk image: {e}", &[("e", String::from_utf8_lossy(&out.stderr).trim().to_string())]));
        }
        let size = disk_info(&to).map(|i| i.virtual_size.div_ceil(1 << 30)).unwrap_or(0);
        m.disks = vec![Disk { file: "disk.qcow2".into(), format: "qcow2".into(), size_gb: size }];
        m.created = crate::model::now();
        self.save(&m)?;
        Ok(m)
    }

    /// Deletes a machine's folder (disks, snapshots, everything).
    pub fn delete(&self, id: &str) -> Result<(), String> {
        let dir = self.dir(id);
        // only ever a folder inside the library
        if dir.parent() != Some(self.root.as_path()) || id.is_empty() || id.contains('/') || id.starts_with('.') {
            return Err(tr("Refused: that is not a machine of the library.").into());
        }
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        // and its folder of sockets in the runtime folder (left behind, each deleted sandbox copy kept one)
        let run = self.run_dir(id);
        if !run.join("qemu.pid").exists() || !crate::qemu::is_running(self, id) {
            let _ = std::fs::remove_dir_all(&run);
            // the library's folder there too, once it holds nothing (remove_dir refuses a folder with something in it)
            if let Some(p) = run.parent() {
                let _ = std::fs::remove_dir(p);
            }
        }
        Ok(())
    }

    /// Bytes the machine's folder takes on disk (the real size of sparse files).
    pub fn used_bytes(&self, id: &str) -> u64 {
        fn walk(p: &Path) -> u64 {
            use std::os::unix::fs::MetadataExt;
            let Ok(md) = std::fs::symlink_metadata(p) else { return 0 };
            if md.is_dir() {
                std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| walk(&e.path())).sum()).unwrap_or(0)
            } else {
                md.blocks() * 512
            }
        }
        walk(&self.dir(id))
    }
}

/// The person's ~/.config/kalango, from passwd — the folder kalangod protects from the agents. Never
/// XDG_CONFIG_HOME: a session can point that anywhere, and the agents' rules (agentes.json, rede.json) must stay where
/// agents cannot write. A file left at XDG_CONFIG_HOME by an older version is brought over once (`migrate_config`).
pub fn kalango_config_dir() -> PathBuf {
    static MIGRATED: std::sync::Once = std::sync::Once::new();
    let dir = person_home().join(".config/kalango");
    if test_home().is_none() {
        MIGRATED.call_once(|| {
            if let Some(old) = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()) {
                migrate_config(&old.join("kalango/virtualdesk"), &dir.join("virtualdesk"));
            }
        });
    }
    dir
}

/// Tests only: a home to use instead of the one in passwd (`KALANGO_VIRTUALDESK_TEST_HOME`), so a test never touches
/// the real one. kalangod removes this variable from what it runs unless it is itself a test session, so it never
/// reaches an agent's call.
fn test_home() -> Option<PathBuf> {
    std::env::var_os("KALANGO_VIRTUALDESK_TEST_HOME").map(PathBuf::from).filter(|p| p.is_absolute())
}

/// The home the program's files go under: the one in passwd (or a test's, above). Never HOME or the XDG variables.
pub fn person_home() -> PathBuf {
    test_home().unwrap_or_else(passwd_home)
}

/// The home in passwd for this user (HOME only if passwd has none).
pub fn passwd_home() -> PathBuf {
    // SAFETY: getpwuid_r writes into the buffers given; the result is read only when it points at `pw`
    unsafe {
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut buf = vec![0 as libc::c_char; 16384];
        let mut out: *mut libc::passwd = std::ptr::null_mut();
        if libc::getpwuid_r(libc::getuid(), &mut pw, buf.as_mut_ptr(), buf.len(), &mut out) == 0 && !out.is_null() && !pw.pw_dir.is_null() {
            let d = std::ffi::CStr::from_ptr(pw.pw_dir).to_string_lossy().to_string();
            if !d.is_empty() {
                return PathBuf::from(d);
            }
        }
    }
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

/// Brings agentes.json and rede.json from where an older version kept them (XDG_CONFIG_HOME, which agents may have
/// been able to write) to the protected folder, once, when the new file does not exist yet — keeping only what is at
/// least as strict as the defaults: each group asks at least as the default does, no "never" for copies, no
/// remembered "first time" approvals; every blocked network stays, and the IPv6 prefix only if it blocks more.
pub fn migrate_config(old: &Path, new: &Path) {
    if old == new {
        return;
    }
    let read = |f: &str| std::fs::read_to_string(old.join(f)).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let write = |f: &str, v: &serde_json::Value| {
        let _ = std::fs::create_dir_all(new);
        let _ = std::fs::write(new.join(f), serde_json::to_string_pretty(v).unwrap_or_default());
    };
    if !new.join("agentes.json").exists() {
        if let Some(v) = read("agentes.json") {
            write("agentes.json", &crate::tools::stricter_policy(&v));
        }
    }
    if !new.join("rede.json").exists() {
        if let Some(mut v) = read("rede.json") {
            if v["prefixo_ipv6"].as_u64().is_some_and(|n| n > 56) {
                v.as_object_mut().map(|o| o.remove("prefixo_ipv6"));
            }
            write("rede.json", &v);
        }
    }
}

fn data_home() -> PathBuf {
    person_home().join(".local/share")
}

fn hash(s: &str) -> u32 {
    // FNV-1a: a short, stable name for the library's run folder
    let mut h: u32 = 0x811c_9dc5;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

fn qemu_img_missing(e: &std::io::Error) -> String {
    trf("qemu-img did not run ({e}). Install the qemu-utils package.", &[("e", e.to_string())])
}

/// An empty qcow2 disk of `size_gb` (it takes almost nothing until the machine writes).
pub fn create_disk(path: &Path, size_gb: u64) -> Result<(), String> {
    let out = Command::new(qemu_img_bin())
        .args(["create", "-q", "-f", "qcow2", "-o", "lazy_refcounts=on"])
        .arg(path)
        .arg(format!("{size_gb}G"))
        .output()
        .map_err(|e| qemu_img_missing(&e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(trf("Could not create the disk: {e}", &[("e", String::from_utf8_lossy(&out.stderr).trim().to_string())]))
    }
}

/// Grows a disk (the guest then extends its partition).
pub fn resize_disk(path: &Path, size_gb: u64) -> Result<(), String> {
    let out = Command::new(qemu_img_bin()).arg("resize").arg(path).arg(format!("{size_gb}G")).output().map_err(|e| qemu_img_missing(&e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[derive(Debug, Clone, Default)]
pub struct DiskInfo {
    pub virtual_size: u64,
    pub actual_size: u64,
    /// (read from qemu-img with the sizes; kept for checks)
    #[allow(dead_code)]
    pub format: String,
}

pub fn disk_info(path: &Path) -> Result<DiskInfo, String> {
    let out = Command::new(qemu_img_bin()).args(["info", "--output=json", "-U"]).arg(path).output().map_err(|e| qemu_img_missing(&e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    Ok(DiskInfo {
        virtual_size: v["virtual-size"].as_u64().unwrap_or(0),
        actual_size: v["actual-size"].as_u64().unwrap_or(0),
        format: v["format"].as_str().unwrap_or("").to_string(),
    })
}

/// Copies a file keeping it sparse (cp --sparse=always, which also reflinks where the filesystem can).
fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    let out = Command::new("cp").args(["--sparse=always", "--reflink=auto"]).arg(from).arg(to).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(trf("Could not copy the disk: {e}", &[("e", String::from_utf8_lossy(&out.stderr).trim().to_string())]))
    }
}

/// What this computer offers.
#[derive(Clone, Debug, Default)]
pub struct Host {
    pub cpus: u32,
    pub memory_mb: u64,
    /// /dev/kvm exists and this user can open it
    pub kvm: bool,
    /// /dev/kvm exists (but maybe without permission)
    #[allow(dead_code)]
    pub kvm_device: bool,
    pub qemu: Option<String>,
    #[allow(dead_code)]
    pub qemu_img: bool,
    pub ovmf_code: Option<PathBuf>,
    pub ovmf_vars: Option<PathBuf>,
    pub ovmf_secure_code: Option<PathBuf>,
    pub ovmf_secure_vars: Option<PathBuf>,
    pub swtpm: bool,
    pub free_bytes: u64,
    /// /dev/vhost-vsock can be opened (integrated mode)
    pub vsock: bool,
    /// a GPU render node for shared 3D (virgl)
    pub render_node: Option<PathBuf>,
    /// the guard that keeps an "internet only" machine off the home network (`kalango-netguard`, built into this
    /// program: `guard::BYTES`)
    pub netguard: Option<&'static [u8]>,
}

impl Host {
    pub fn detect(library: &Library) -> Host {
        let cpus = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(1);
        let memory_mb = std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|s| {
                s.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|k| k.parse::<u64>().ok())
            })
            .map(|k| k / 1024)
            .unwrap_or(0);
        let kvm_device = Path::new("/dev/kvm").exists();
        let kvm = kvm_device && std::fs::OpenOptions::new().read(true).write(true).open("/dev/kvm").is_ok();
        let qemu = Command::new(qemu_bin()).arg("--version").output().ok().filter(|o| o.status.success()).map(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            s.split_whitespace().nth(3).unwrap_or("").to_string()
        });
        let qemu_img = Command::new(qemu_img_bin()).arg("--version").output().map(|o| o.status.success()).unwrap_or(false);
        let first = |c: &[&str]| c.iter().map(PathBuf::from).find(|p| p.exists());
        let swtpm = Command::new("swtpm").arg("--version").output().map(|o| o.status.success()).unwrap_or(false);
        let free_bytes = free_space(&library.root);
        Host {
            cpus,
            memory_mb,
            kvm,
            kvm_device,
            qemu,
            qemu_img,
            ovmf_code: first(&["/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/OVMF/OVMF_CODE.fd", "/usr/share/edk2/ovmf/OVMF_CODE.fd"]),
            ovmf_vars: first(&["/usr/share/OVMF/OVMF_VARS_4M.fd", "/usr/share/OVMF/OVMF_VARS.fd", "/usr/share/edk2/ovmf/OVMF_VARS.fd"]),
            ovmf_secure_code: first(&["/usr/share/OVMF/OVMF_CODE_4M.secboot.fd", "/usr/share/OVMF/OVMF_CODE_4M.ms.fd"]),
            ovmf_secure_vars: first(&["/usr/share/OVMF/OVMF_VARS_4M.ms.fd"]),
            swtpm,
            free_bytes,
            render_node: (0..8).map(|i| PathBuf::from(format!("/dev/dri/renderD{}", 128 + i))).find(|p| p.exists()),
            vsock: std::fs::OpenOptions::new().read(true).write(true).open("/dev/vhost-vsock").is_ok(),
            netguard: Some(crate::guard::BYTES).filter(|b| !b.is_empty()),
        }
    }
}

/// The person's runtime folder: `$XDG_RUNTIME_DIR`, else `/run/user/UID` (never a folder in /tmp, which anyone could
/// have made first).
pub fn runtime_base() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })))
}

/// Whether a machine's runtime folder can be used: its runtime base is this user's own and closed to others, and its
/// sockets' paths fit.
pub fn check_run_dir(base: &Path, dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let md = std::fs::metadata(base).map_err(|e| format!("{}: {e}", base.display()))?;
    if md.uid() != unsafe { libc::getuid() } || md.mode() & 0o077 != 0 {
        return Err(trf("{p} is not this user's own folder.", &[("p", base.display().to_string())]));
    }
    if dir.join("qmp.sock").as_os_str().len() >= 108 {
        return Err(trf("The runtime folder {p} is too deep for the machine's sockets.", &[("p", base.display().to_string())]));
    }
    Ok(())
}

pub fn free_space(p: &Path) -> u64 {
    use std::ffi::CString;
    // (the library's folder may not exist yet: the space where it will be made)
    let Some(p) = p.ancestors().find(|a| a.exists()) else { return 0 };
    let Ok(c) = CString::new(p.as_os_str().as_encoded_bytes()) else { return 0 };
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0 {
        s.f_bavail as u64 * s.f_frsize as u64
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_unprotected_config_comes_over_once_only_as_strict_as_the_defaults() {
        let d = std::env::temp_dir().join(format!("kvd-migrar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (old, new) = (d.join("xdg/kalango/virtualdesk"), d.join("casa/.config/kalango/virtualdesk"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(
            old.join("agentes.json"),
            r#"{"grupos": {"executar": "nunca", "listar": "sempre", "snapshot": "sempre", "ajustes": "nunca"}, "copias": {"copiar_arquivo": "nunca"}, "aprovados": {"ajustes": ["/usr/bin/x"]}}"#,
        )
        .unwrap();
        std::fs::write(old.join("rede.json"), r#"{"bloquear": ["192.0.2.0/24"], "prefixo_ipv6": 64, "vpn": ["198.51.100.0/24"]}"#).unwrap();
        migrate_config(&old, &new);
        let a: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(new.join("agentes.json")).unwrap()).unwrap();
        // looser than the defaults: dropped; stricter: kept; "never" for copies and remembered approvals: dropped
        assert_eq!(a, serde_json::json!({"grupos": {"listar": "sempre", "snapshot": "sempre"}}));
        let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(new.join("rede.json")).unwrap()).unwrap();
        assert_eq!(r, serde_json::json!({"bloquear": ["192.0.2.0/24"], "vpn": ["198.51.100.0/24"]}), "a longer IPv6 prefix blocks less: dropped");
        // once: the new file is never overwritten
        std::fs::write(old.join("agentes.json"), r#"{"grupos": {"criar": "nunca"}}"#).unwrap();
        std::fs::write(new.join("agentes.json"), r#"{"grupos": {"criar": "sempre"}}"#).unwrap();
        migrate_config(&old, &new);
        assert!(std::fs::read_to_string(new.join("agentes.json")).unwrap().contains("sempre"));
        let _ = std::fs::remove_dir_all(&d);
    }

    fn temp(name: &str) -> Library {
        let d = std::env::temp_dir().join(format!("kvd-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Library::at(d)
    }

    #[test]
    fn create_list_clone_delete() {
        let lib = temp("lib");
        let mut m = Machine::new("", "Servidor de testes");
        m.disks[0].size_gb = 1;
        let m = lib.create(m).expect("create");
        assert_eq!(m.id, "servidor-de-testes");
        let disk = lib.disk_path(&m, &m.disks[0]);
        let info = disk_info(&disk).unwrap();
        assert_eq!(info.format, "qcow2");
        assert_eq!(info.virtual_size, 1 << 30);
        assert!(info.actual_size < 1 << 20, "a new disk takes almost nothing");
        // a second one with the same name gets another id
        let mut m2 = Machine::new("", "Servidor de testes");
        m2.disks[0].size_gb = 1;
        let m2 = lib.create(m2).unwrap();
        assert_eq!(m2.id, "servidor-de-testes-2");
        let c = lib.clone_machine(&m, "Cópia").unwrap();
        assert_eq!(c.id, "copia");
        assert!(lib.disk_path(&c, &c.disks[0]).exists());
        assert_eq!(lib.list().len(), 3);
        lib.delete(&c.id).unwrap();
        assert!(lib.delete("../x").is_err());
        assert_eq!(lib.list().len(), 2);
        let _ = std::fs::remove_dir_all(&lib.root);
    }

    #[test]
    fn deleting_a_machine_takes_its_runtime_folder_too() {
        let lib = temp("run");
        let mut m = Machine::new("", "Caixa");
        m.disks[0].size_gb = 1;
        let m = lib.create(m).unwrap();
        let run = lib.run_dir(&m.id);
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(run.join("rede-bloqueada.log"), "1 192.168.0.1 80\n").unwrap();
        lib.delete(&m.id).unwrap();
        assert!(!run.exists());
        let _ = std::fs::remove_dir_all(&lib.root);
    }

    #[test]
    fn run_dir_is_short_and_per_library() {
        let a = Library { root: "/a".into() }.run_dir("maquina-com-um-nome-bem-comprido-mesmo");
        let b = Library { root: "/b".into() }.run_dir("maquina-com-um-nome-bem-comprido-mesmo");
        assert_ne!(a, b);
        assert!(a.join("qmp.sock").as_os_str().len() < 108);
        // a long runtime folder: the machine's folder named by a hash, still one per machine
        let long = PathBuf::from(format!("/run/{}", "pasta-de-execucao/".repeat(2)));
        let l = Library { root: "/a".into() };
        let (x, y) = (l.run_dir_in(&long, "maquina-com-um-nome-bem-comprido-mesmo"), l.run_dir_in(&long, "outra-maquina-com-nome-comprido"));
        assert!(x.join("qmp.sock").as_os_str().len() < 108, "{}", x.display());
        assert_ne!(x, y);
    }

    #[test]
    fn programs_come_only_from_root_s_folders() {
        // a program of this user's (as a QEMU in a folder of theirs would be) is not trusted, even listed first
        let d = std::env::temp_dir().join(format!("kvd-trust-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("sh"), "#!/bin/sh\n").unwrap();
        let dir = d.display().to_string();
        assert_eq!(trusted_in(&[&dir], "sh"), None);
        // the system's own, root's and closed to others, is
        assert_eq!(trusted_in(&[&dir, "/usr/bin"], "sh"), Some(PathBuf::from("/usr/bin/sh")));
        assert_eq!(trusted_in(&["/usr/bin"], "nao-existe-kvd"), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_runtime_folder_must_be_this_user_s_and_closed() {
        use std::os::unix::fs::PermissionsExt;
        // root's folder is not this user's (the tests do not run as root)
        assert!(check_run_dir(Path::new("/"), Path::new("/x")).is_err());
        let d = std::env::temp_dir().join(format!("kvd-base-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(check_run_dir(&d, &d.join("m")).is_err(), "open to others");
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(check_run_dir(&d, &d.join("m")).is_ok());
        let deep = d.join("x".repeat(120));
        assert!(check_run_dir(&d, &deep).is_err(), "too deep for a socket");
        let _ = std::fs::remove_dir_all(&d);
    }
}
