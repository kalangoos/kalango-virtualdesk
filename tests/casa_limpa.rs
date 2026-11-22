//! Opening VirtualDesk never writes in the person's home: the command-line tools (what kalangod runs for the agents)
//! and the window starting, with a fresh HOME, leave no `kalango` folder behind. The library's folder is made only
//! when a machine is made.
//! The window part needs Xvfb (skipped, and said so, without it).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const BIN: &str = env!("CARGO_BIN_EXE_kalango-virtualdesk");

/// Every path under `dir` (folders and files) whose name holds "kalango".
fn kalango_paths(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.file_name().is_some_and(|n| n.to_string_lossy().contains("kalango")) {
                out.push(p.clone());
            }
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                out.extend(kalango_paths(&p));
            }
        }
    }
    out
}

/// The program with a fresh home in place of the passwd one (`KALANGO_VIRTUALDESK_TEST_HOME`: where the library and
/// the agents' rules go), and HOME and the XDG folders pointing elsewhere inside the same test folder — which the
/// program must not use either.
fn fresh(home: &Path) -> Command {
    let mut c = Command::new(BIN);
    c.env_clear()
        .env("KALANGO_VIRTUALDESK_TEST_HOME", home.join("passwd"))
        .env("HOME", home.join("env-home"))
        .env("XDG_CONFIG_HOME", home.join("xdg-config"))
        .env("XDG_DATA_HOME", home.join("xdg-data"))
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .env("LANG", "C.UTF-8")
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
}

#[test]
fn the_tools_and_the_window_create_nothing_in_a_fresh_home() {
    let d = tempfile_dir();
    let home = d.join("casa");
    std::fs::create_dir_all(home.join("run")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(home.join("run"), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    // the folders it would use are the (test) passwd home's — so the checks below watch the right place
    let o = fresh(&home).arg("--pastas").output().unwrap();
    let p: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let passwd = home.join("passwd");
    assert_eq!(p["maquinas"], serde_json::json!(passwd.join(".local/share/kalango/virtualdesk/maquinas")));
    assert_eq!(p["configuracao"], serde_json::json!(passwd.join(".config/kalango/virtualdesk")));
    // what kalangod asks (reading) and what it runs for the agents (refused here without its proof)
    for args in [
        vec!["ferramenta", "vm.listar", "{}"],
        vec!["ferramenta", "--aprovacao", "vm.ligar", r#"{"id":"x"}"#],
        vec!["ferramenta", "--aprovacao", "vm.ajustes", r#"{"id":"x","novo_nome":"y"}"#],
        vec!["ferramenta", "--maquina", r#"{"id":"x"}"#],
        vec!["ferramenta", "vm.ligar", r#"{"id":"x"}"#],
        vec!["ferramenta", "vm.criar", r#"{"nome":"nova"}"#],
        vec!["ferramenta", "vm.clonar", r#"{"id":"x"}"#],
    ] {
        let o = fresh(&home).args(&args).output().unwrap();
        let left = kalango_paths(&home);
        assert!(left.is_empty(), "{args:?} created {left:?} ({})", String::from_utf8_lossy(&o.stdout));
    }
    // the window, started and closed
    let has_xvfb = std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("Xvfb").is_file()));
    if !has_xvfb {
        eprintln!("(no Xvfb: the window part did not run)");
    } else {
        let n = 140 + std::process::id() % 50;
        let mut x = Command::new("Xvfb").arg(format!(":{n}")).args(["-screen", "0", "1280x800x24"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(800));
        let script = d.join("roteiro");
        std::fs::write(&script, "esperar 1500\nsair\n").unwrap();
        let mut w = fresh(&home)
            .env("DISPLAY", format!(":{n}"))
            .env("GDK_BACKEND", "x11")
            .env("KALANGO_VIRTUALDESK_ROTEIRO", &script)
            .spawn()
            .unwrap();
        let t0 = std::time::Instant::now();
        let status = loop {
            if let Some(s) = w.try_wait().unwrap() {
                break Some(s);
            }
            if t0.elapsed() > Duration::from_secs(60) {
                let _ = w.kill();
                let _ = w.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let _ = x.kill();
        let _ = x.wait();
        assert!(status.is_some_and(|s| s.success()), "the window did not run its script and close: {status:?}");
        let left = kalango_paths(&home);
        assert!(left.is_empty(), "the window created {left:?}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

fn tempfile_dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("kvd-casa-limpa-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
