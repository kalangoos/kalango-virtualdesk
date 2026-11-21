//! Who runs this program, told by the kernel and never by the environment (an agent can set any variable for a
//! program it runs):
//!
//! - inside the agents' slice (`kalango-agentes.slice`, where kalangod runs every command and connector of an agent):
//!   an agent ran this program by itself, around kalangod. It may only read (the list of machines, the approval
//!   question); everything that changes or starts a machine, the window and the tests are refused — an agent works on
//!   machines through kalangod's `vm.*` tools, with their approvals;
//! - started by kalangod (the parent process is kalangod): a `vm.*` call of an agent, approved by kalangod. kalangod's
//!   word about the network (`KALANGO_REDE_SEM_AGENTES`) is taken only then, and kalangod is also asked directly;
//! - anything else: the person (the window, their terminal).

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

/// Whether a program path is kalangod.
pub fn is_kalangod_exe(exe: &Path) -> bool {
    exe.file_name().is_some_and(|n| n == "kalangod")
}

/// This process was started by kalangod (its parent's program is kalangod, and the parent is outside the agents'
/// slice).
pub fn started_by_kalangod() -> bool {
    let Some(p) = parent_of("self") else { return false };
    std::fs::read_link(format!("/proc/{p}/exe")).is_ok_and(|e| is_kalangod_exe(&e)) && !in_agents_slice()
}

/// The `ferramenta` calls that only read, allowed even from the agents' slice.
pub fn read_only_call(args: &[String]) -> bool {
    match args {
        [f, ..] if matches!(f.as_str(), "--listar" | "--aprovacao" | "--maquina") => true,
        [name, _] => name == "vm.listar",
        _ => false,
    }
}

/// The network this computer is on that the person keeps the agents off, as kalangod says — asked over its socket
/// (the answer is about this user, by the kernel's word) — or as it passed when it started this program.
pub fn blocked_network() -> Option<String> {
    let from_kalangod = std::env::var("KALANGO_REDE_SEM_AGENTES").ok().filter(|s| !s.is_empty());
    from_kalangod.or_else(ask_kalangod)
}

fn ask_kalangod() -> Option<String> {
    use std::io::{BufRead, BufReader, Write};
    let sock = std::env::var_os("KALANGOD_SOCKET").map(std::path::PathBuf::from).unwrap_or_else(|| "/run/kalango/mcp.sock".into());
    let s = std::os::unix::net::UnixStream::connect(sock).ok()?;
    s.set_read_timeout(Some(std::time::Duration::from_secs(3))).ok()?;
    let mut w = s.try_clone().ok()?;
    writeln!(w, r#"{{"jsonrpc":"2.0","id":1,"method":"kalango/redes_agentes","params":{{}}}}"#).ok()?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).ok()?;
    let v: serde_json::Value = serde_json::from_str(&line).ok()?;
    v["result"]["bloqueada_agora"].as_str().map(String::from)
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
        assert!(!is_kalangod_exe(Path::new("/home/ana/kalangod-falso")));
        // this test was not started by kalangod
        assert!(!started_by_kalangod());
    }
}
