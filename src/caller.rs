//! Who runs this program, told by the kernel and never by the environment (an agent can set any variable for a
//! program it runs):
//!
//! - inside the agents' slice (`kalango-agentes.slice`, where kalangod runs every command and connector of an agent):
//!   an agent ran this program by itself, around kalangod. It may only read (the list of machines, the approval
//!   question); everything that changes or starts a machine, the window and the tests are refused — an agent works on
//!   machines through kalangod's `vm.*` tools, with their approvals;
//! - vouched for by kalangod (a one-time proof on standard input, confirmed over kalangod's own socket): a `vm.*` call
//!   of an agent, approved by kalangod; kalangod is asked which network is kept off the agents now;
//! - the window: the person. A change from the command line without kalangod's proof is refused (a connector or a
//!   script that got out of the agents' slice is not the person).

use std::path::Path;

/// Whether a process's cgroup (the text of `/proc/PID/cgroup`) is inside the agents' slice.
pub fn in_agents_slice_text(cgroup: &str) -> bool {
    cgroup.lines().any(|l| l.contains("/kalango-agentes.slice"))
}

fn parent_of(pid: &str) -> Option<String> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(')')?.1.split_whitespace().nth(1).map(String::from)
}

/// This process, or its parent, is inside the agents' slice.
pub fn in_agents_slice() -> bool {
    let me = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    let parent = parent_of("self").and_then(|p| std::fs::read_to_string(format!("/proc/{p}/cgroup")).ok()).unwrap_or_default();
    in_agents_slice_text(&me) || in_agents_slice_text(&parent)
}

/// Whether a program path is kalangod (also when the file was replaced by an upgrade: "kalangod (deleted)").
pub fn is_kalangod_exe(exe: &Path) -> bool {
    exe.file_name().is_some_and(|n| n.to_string_lossy().starts_with("kalangod"))
}

/// The `ferramenta` calls that only read, allowed even from the agents' slice.
pub fn read_only_call(args: &[String]) -> bool {
    match args {
        [f, ..] if matches!(f.as_str(), "--listar" | "--aprovacao" | "--maquina") => true,
        [name, _] => name == "vm.listar",
        _ => false,
    }
}

static VOUCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// This run was vouched for by kalangod (a call of an agent it approved).
pub fn vouched() -> bool {
    VOUCHED.load(std::sync::atomic::Ordering::SeqCst)
}

/// The system's kalangod (root's socket at /run/kalango/mcp.sock, answered by root) — or, on a computer without it (a
/// development session), the one in `KALANGOD_SOCKET`, answered by a kalangod program. Never a socket that anything
/// else answers: a program of the agent could serve a socket that says "yes" to everything.
fn kalangod() -> Option<std::os::unix::net::UnixStream> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    let system = Path::new("/run/kalango/mcp.sock");
    let (path, want_root) = match std::fs::metadata(system) {
        Ok(md) if md.file_type().is_socket() && md.uid() == 0 => (system.to_path_buf(), true),
        _ => (std::env::var_os("KALANGOD_SOCKET").map(std::path::PathBuf::from)?, false),
    };
    let s = std::os::unix::net::UnixStream::connect(&path).ok()?;
    let (pid, uid) = peer(&s)?;
    let ok = if want_root {
        uid == 0
    } else {
        uid == unsafe { libc::getuid() } && std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|e| is_kalangod_exe(&e))
    };
    ok.then_some(s)
}

/// Who answers a Unix socket (pid, uid), by the kernel.
fn peer(s: &std::os::unix::net::UnixStream) -> Option<(i32, u32)> {
    use std::os::fd::AsRawFd;
    let mut c: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let r = unsafe { libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, &mut c as *mut _ as *mut libc::c_void, &mut len) };
    (r == 0).then_some((c.pid, c.uid))
}

fn ask(method: &str, params: serde_json::Value) -> Option<serde_json::Value> {
    use std::io::{BufRead, BufReader, Write};
    let s = kalangod()?;
    s.set_read_timeout(Some(std::time::Duration::from_secs(5))).ok()?;
    let mut w = s.try_clone().ok()?;
    writeln!(w, "{}", serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})).ok()?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).ok()?;
    let v: serde_json::Value = serde_json::from_str(&line).ok()?;
    Some(v["result"].clone())
}

/// A change made from the command line must come from kalangod: kalangod writes a one-time proof on this program's
/// standard input ("prova HEX") and answers, for that proof only and once, that it started this call of this tool.
/// Anything else — a program outside the agents' slice too (a connector that got out of it, a script) — is refused:
/// the person changes machines in the window.
pub fn vouch(tool: &str) -> bool {
    use std::io::BufRead;
    if unsafe { libc::isatty(0) } == 1 {
        return false;
    }
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_err() {
        return false;
    }
    let Some(proof) = line.trim().strip_prefix("prova ").filter(|p| p.len() >= 32 && p.chars().all(|c| c.is_ascii_hexdigit())) else {
        return false;
    };
    let ok = ask("kalango/prova_vm", serde_json::json!({"prova": proof, "ferramenta": tool})).is_some_and(|r| r["ok"] == true);
    VOUCHED.store(ok, std::sync::atomic::Ordering::SeqCst);
    ok
}

/// The network this computer is on that the person keeps the agents off, as kalangod says now (a network kalangod
/// cannot tell counts as kept off).
pub fn blocked_network() -> Option<String> {
    match ask("kalango/redes_agentes", serde_json::json!({})) {
        Some(r) => r["bloqueada_agora"].as_str().map(String::from),
        // kalangod vouched for this call a moment ago and does not answer now: not a time to start a machine with network
        None => Some(i18n_unknown()),
    }
}

fn i18n_unknown() -> String {
    crate::i18n::tr("unknown (kalangod did not answer)").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agents_slice_is_told_by_the_cgroup() {
        assert!(in_agents_slice_text("0::/user.slice/user-1000.slice/user@1000.service/kalango.slice/kalango-agentes.slice/t1.scope\n"));
        assert!(in_agents_slice_text("0::/kalango.slice/kalango-agentes.slice/run-u5.scope\n"));
        assert!(!in_agents_slice_text("0::/user.slice/user-1000.slice/session-2.scope\n"));
        assert!(!in_agents_slice_text("0::/system.slice/kalangod.service\n"));
        // this test does not run among the agents
        assert!(!in_agents_slice());
    }

    #[test]
    fn only_reading_is_allowed_from_the_agents_slice() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(read_only_call(&s(&["vm.listar", "{}"])));
        assert!(read_only_call(&s(&["--listar"])));
        assert!(read_only_call(&s(&["--maquina", "{\"id\":\"x\"}"])));
        assert!(read_only_call(&s(&["--aprovacao", "vm.ligar", "{}"])));
        for n in ["vm.ligar", "vm.ajustes", "vm.clonar", "vm.snapshot", "vm.executar", "vm.copiar_arquivo", "vm.captura_de_tela"] {
            assert!(!read_only_call(&s(&[n, "{}"])), "{n}");
        }
    }

    #[test]
    fn kalangod_is_told_by_its_program() {
        assert!(is_kalangod_exe(Path::new("/usr/libexec/kalango/kalangod")));
        assert!(is_kalangod_exe(Path::new("/usr/libexec/kalango/kalangod (deleted)")), "after an upgrade");
        assert!(!is_kalangod_exe(Path::new("/home/ana/falso")));
        // nothing vouched for this test
        assert!(!vouched());
    }
}
