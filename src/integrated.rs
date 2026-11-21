//! Modo integrado: the programs of a machine as windows of this computer's desktop.
//!
//! Linux machines: each program runs inside the machine under `waypipe server`, which speaks Wayland to a
//! `waypipe client` here over a vsock (a socket between the machine and this computer, no network), and the client
//! hands the windows to this computer's compositor (niri) — real windows, with their own place in the dock.
//! Windows machines: each program opens with FreeRDP's RemoteApp (`/app:`) in a window of its own, when FreeRDP is
//! installed here.
//!
//! The vsock device is part of every machine from its start (q35 cannot plug it in later).

use crate::i18n::{tr, trf};
use crate::library::Library;
use crate::qemu;
use serde_json::json;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// The key of a machine for the vsock: its run folder, which is unique per library and machine (two libraries can
/// both have a machine called "oficina", and a vsock address taken by one makes the other fail to start).
pub fn key(lib: &Library, id: &str) -> String {
    lib.run_dir(id).display().to_string()
}

/// The machine's address on the vsock (3 and up; 0–2 are reserved), stable for each machine (`key`).
pub fn cid(id: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in id.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    3 + h % 1_000_000
}

/// The port this computer listens on for one machine's programs.
pub fn port(id: &str) -> u32 {
    20_000 + cid(id) % 40_000
}

/// The waypipe of this computer: KALANGO_VIRTUALDESK_WAYPIPE, next to our own binary, or on the PATH.
pub fn host_waypipe() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("KALANGO_VIRTUALDESK_WAYPIPE").map(PathBuf::from).filter(|p| p.exists()) {
        return Some(p);
    }
    if let Some(p) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("waypipe"))).filter(|p| p.exists()) {
        return Some(p);
    }
    std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).map(|d| d.join("waypipe")).find(|p| p.exists()))
}

/// FreeRDP for Windows machines.
pub fn host_freerdp() -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path).flat_map(|d| ["xfreerdp3", "wlfreerdp3", "xfreerdp", "wlfreerdp"].map(move |n| d.join(n))).find(|p| p.exists())
    })
}

/// Why the mode cannot start on this machine now (None: it can).
pub fn unavailable(lib: &Library, id: &str, windows: bool) -> Option<String> {
    if !qemu::is_running(lib, id) {
        return Some(tr("Start the machine first.").into());
    }
    if windows {
        return host_freerdp()
            .is_none()
            .then(|| tr("FreeRDP is not installed on this computer: Windows programs stay in the machine's window.").into());
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return Some(tr("This desktop is not Wayland: the programs cannot become windows here.").into());
    }
    if host_waypipe().is_none() {
        return Some(tr("waypipe is not installed on this computer.").into());
    }
    if !std::path::Path::new("/dev/vhost-vsock").exists() {
        return Some(tr("This computer has no vsock for machines (module vhost_vsock).").into());
    }
    None
}

/// Plugs the vsock into the running machine (once).
pub fn ensure_vsock(lib: &Library, id: &str) -> Result<(), String> {
    let mut q = qemu::qmp(lib, id)?;
    let present = q
        .execute("qom-list", Some(json!({ "path": "/machine/peripheral" })))
        .map(|v| v.as_array().is_some_and(|a| a.iter().any(|p| p["name"] == "vsock0")))
        .unwrap_or(false);
    if present {
        return Ok(());
    }
    // machines started before this version have no vsock: a restart adds it
    let _ = &mut q;
    Err(tr("Restart the machine once to turn on integrated mode (it gets its vsock at start).").into())
}

/// What the machine has for the mode.
#[derive(Debug, Clone, Default)]
pub struct GuestSide {
    pub waypipe: bool,
    pub vsock: bool,
    /// the person who uses the machine's desktop (the programs run as them)
    pub user: String,
    /// how to install waypipe there (apt, dnf, apk…), when it is missing
    pub install: Option<String>,
}

const GUEST_CHECK: &str = r#"command -v waypipe >/dev/null && echo waypipe=1 || echo waypipe=0
[ -e /dev/vsock ] || modprobe vmw_vsock_virtio_transport 2>/dev/null; [ -e /dev/vsock ] && echo vsock=1 || echo vsock=0
u=$(loginctl list-sessions --no-legend 2>/dev/null | awk '$3!="" && $3!="gdm" {print $3; exit}')
[ -z "$u" ] && u=$(awk -F: '$3>=1000 && $3<60000 {print $1; exit}' /etc/passwd)
[ -z "$u" ] && u=root
echo user=$u
for p in apt-get dnf zypper apk pacman; do command -v $p >/dev/null && { echo pm=$p; break; }; done"#;

pub fn parse_guest(out: &str) -> GuestSide {
    let mut g = GuestSide::default();
    for l in out.lines() {
        match l.split_once('=') {
            Some(("waypipe", v)) => g.waypipe = v == "1",
            Some(("vsock", v)) => g.vsock = v == "1",
            Some(("user", v)) => g.user = v.trim().to_string(),
            Some(("pm", v)) => {
                g.install = Some(
                    match v.trim() {
                        "apt-get" => "apt-get install -y waypipe",
                        "dnf" => "dnf install -y waypipe",
                        "zypper" => "zypper --non-interactive install waypipe",
                        "apk" => "apk add waypipe",
                        _ => "pacman -S --noconfirm waypipe",
                    }
                    .to_string(),
                )
            }
            _ => {}
        }
    }
    g
}

pub fn guest_side(lib: &Library, id: &str) -> Result<GuestSide, String> {
    let mut g = crate::qmp::GuestAgent::connect(&qemu::run_paths(lib, id).qga, Duration::from_secs(5))?;
    let (_, out, _) = g.run("/bin/sh", &["-c", GUEST_CHECK], Duration::from_secs(20))?;
    Ok(parse_guest(&out))
}

/// Installs waypipe inside the machine (the person approved it).
pub fn install_guest_waypipe(lib: &Library, id: &str, cmd: &str) -> Result<String, String> {
    let mut g = crate::qmp::GuestAgent::connect(&qemu::run_paths(lib, id).qga, Duration::from_secs(5))?;
    let (code, out, err) = g.run("/bin/sh", &["-c", cmd], Duration::from_secs(600))?;
    if code == 0 {
        Ok(out)
    } else {
        Err(format!("{err}{out}").trim().to_string())
    }
}

/// The listener on this computer that turns one machine's programs into windows. Kept while the mode is on.
pub struct Client {
    pub child: Child,
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn start_client(lib: &Library, id: &str, machine_name: &str) -> Result<Client, String> {
    let id = &key(lib, id);
    let wp = host_waypipe().ok_or_else(|| tr("waypipe is not installed on this computer.").to_string())?;
    let child = Command::new(wp)
        .args(["-c", "none", "--vsock", "-s", &port(id).to_string(), "--title-prefix", &format!("{machine_name} · "), "client"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(Client { child })
}

/// The command that runs inside the machine for one program (pure, tested). `exec` is the program's command line.
pub fn guest_command(id: &str, user: &str, exec: &str) -> String {
    let safe_user: String = user.chars().filter(|c| c.is_ascii_alphanumeric() || "._-".contains(*c)).collect();
    let quoted = exec.replace('\'', r"'\''");
    format!(
        r#"uid=$(id -u {safe_user}); d=/run/user/$uid; [ -d $d ] || {{ mkdir -p $d; chown {safe_user} $d; chmod 700 $d; }}
exec su {safe_user} -s /bin/sh -c 'export XDG_RUNTIME_DIR='$d'; setsid waypipe -c none --vsock -s 2:{port} server -- {quoted} >/dev/null 2>&1 &'"#,
        port = port(id)
    )
}

/// The command line of a program from its .desktop file inside the machine.
pub fn desktop_exec(lib: &Library, id: &str, app: &str) -> Result<String, String> {
    let safe: String = app.chars().filter(|c| c.is_ascii_alphanumeric() || "._-".contains(*c)).collect();
    let mut g = crate::qmp::GuestAgent::connect(&qemu::run_paths(lib, id).qga, Duration::from_secs(5))?;
    let script = format!(
        "f=$(ls /usr/share/applications/{safe}.desktop /usr/local/share/applications/{safe}.desktop /home/*/.local/share/applications/{safe}.desktop 2>/dev/null | head -1); grep -m1 '^Exec=' \"$f\" | cut -d= -f2- | sed 's/ %[a-zA-Z]//g'"
    );
    let (_, out, _) = g.run("/bin/sh", &["-c", &script], Duration::from_secs(10))?;
    let e = out.trim().to_string();
    if e.is_empty() {
        Err(trf("The machine has no program “{a}”.", &[("a", app.to_string())]))
    } else {
        Ok(e)
    }
}

/// Opens one program of the machine as a window here (the client must be listening).
pub fn open_program(lib: &Library, id: &str, user: &str, exec: &str) -> Result<(), String> {
    let mut g = crate::qmp::GuestAgent::connect(&qemu::run_paths(lib, id).qga, Duration::from_secs(5))?;
    let (code, out, err) = g.run("/bin/sh", &["-c", &guest_command(&key(lib, id), user, exec)], Duration::from_secs(20))?;
    if code == 0 {
        Ok(())
    } else {
        Err(format!("{err}{out}").trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_stable_and_valid() {
        assert_eq!(cid("lab"), cid("lab"));
        assert_ne!(cid("lab"), cid("lab-2"));
        assert!(cid("x") >= 3);
        assert!((20_000..60_000).contains(&port("lab")));
    }

    #[test]
    fn the_guest_check_is_read() {
        let g = parse_guest("waypipe=0\nvsock=1\nuser=dev\npm=apt-get\n");
        assert!(!g.waypipe && g.vsock);
        assert_eq!(g.user, "dev");
        assert_eq!(g.install.as_deref(), Some("apt-get install -y waypipe"));
    }

    #[test]
    fn the_guest_command_keeps_its_quotes_and_user() {
        let c = guest_command("lab", "dev; rm -rf /", "foot -e 'echo oi'");
        assert!(c.contains("su devrm-rf"), "{c}");
        assert!(c.contains(r"foot -e '\''echo oi'\''"), "{c}");
        assert!(c.contains(&format!("2:{}", port("lab"))));
    }
}
