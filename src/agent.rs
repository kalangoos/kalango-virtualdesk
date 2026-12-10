//! "Pedir ao agente": KalangoOS's agent engine (`kalango-agente`, the local LFM3 model) working on the machines.
//!
//! The engine is a separate program of KalangoOS. It runs here with `--json` (one event per line) and
//! `--autonomia=sempre` (every step that changes something waits for the person's answer in our panel); its actions
//! on the machines are the `vm.*` tools of kalangod, which run this program's `ferramenta` and record everything in
//! the system timeline. Undo goes through kalangod too (`linha_do_tempo.desfazer`).

use crate::i18n::{tr, trf};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;

/// The engine: `$KALANGO_AGENTE`, the system's, next to this program, or on the PATH.
pub fn binary() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("KALANGO_AGENTE").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    let mut c = vec![PathBuf::from("/usr/libexec/kalango-agente")];
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())) {
        c.push(d.join("kalango-agente"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        c.extend(std::env::split_paths(&path).map(|d| d.join("kalango-agente")));
    }
    c.into_iter().find(|p| p.is_file())
}

pub fn kalangod_socket() -> PathBuf {
    std::env::var_os("KALANGOD_SOCKET").map(PathBuf::from).unwrap_or_else(|| "/run/kalango/mcp.sock".into())
}

/// Why the agent cannot work here now (None: it can).
pub fn unavailable() -> Option<String> {
    if binary().is_none() {
        return Some(tr("KalangoOS's agent engine (kalango-agente) is not installed on this computer.").into());
    }
    if std::os::unix::net::UnixStream::connect(kalangod_socket()).is_err() {
        return Some(tr("kalangod is not running: the agent has no tools for the machines.").into());
    }
    None
}

/// The request as the engine gets it: with the machine it is about, so the right tools come along.
pub fn request_text(request: &str, machine: Option<(&str, &str)>) -> String {
    match machine {
        Some((id, name)) => {
            trf("In the virtual machine “{n}” (id {id}): {r}", &[("n", name.to_string()), ("id", id.to_string()), ("r", request.to_string())])
        }
        None => trf("About the virtual machines of Kalango VirtualDesk: {r}", &[("r", request.to_string())]),
    }
}

/// One request running. Dropping it stops the engine.
pub struct Run {
    child: Child,
    stdin: Option<ChildStdin>,
    pub events: mpsc::Receiver<Value>,
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The engine's arguments for one request: the options, then `perguntar` and the request (the engine refuses free text
/// without `perguntar` as an unknown command; an older engine reads `perguntar` as part of the request).
fn engine_args(request: &str) -> [&str; 4] {
    ["--json", "--autonomia=sempre", "perguntar", request]
}

pub fn start(request: &str) -> Result<Run, String> {
    let bin = binary().ok_or_else(|| tr("KalangoOS's agent engine (kalango-agente) is not installed on this computer.").to_string())?;
    let mut child = Command::new(bin)
        .args(engine_args(request))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let out = child.stdout.take().ok_or("no output")?;
    let stdin = child.stdin.take();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                if tx.send(v).is_err() {
                    break;
                }
            }
        }
        let _ = tx.send(json!({"tipo": "saiu"}));
    });
    Ok(Run { child, stdin, events: rx })
}

impl Run {
    /// The person's answer to a step that waits ("uma-vez" or "negar").
    pub fn answer(&mut self, id: u64, yes: bool) {
        if let Some(s) = self.stdin.as_mut() {
            let _ = writeln!(s, "{}", json!({"resposta": if yes { "uma-vez" } else { "negar" }, "id": id}));
            let _ = s.flush();
        }
    }
}

/// What a finished tool step left in the timeline: (record, undoable).
pub fn record_of(result_text: &str) -> Option<(u64, bool)> {
    let v: Value = serde_json::from_str(result_text).ok()?;
    Some((v["registro"].as_u64()?, v["desfazivel"].as_bool().unwrap_or(false)))
}

/// A connection to kalangod's MCP socket (the system's tools, with its levels and approvals).
struct Kalangod {
    w: std::os::unix::net::UnixStream,
    r: BufReader<std::os::unix::net::UnixStream>,
    n: u64,
}

impl Kalangod {
    fn connect() -> Result<Kalangod, String> {
        let s = std::os::unix::net::UnixStream::connect(kalangod_socket())
            .map_err(|_| tr("kalangod is not running: the agent has no tools for the machines.").to_string())?;
        let w = s.try_clone().map_err(|e| e.to_string())?;
        let mut k = Kalangod { w, r: BufReader::new(s), n: 0 };
        k.call("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "kalango-virtualdesk", "version": env!("CARGO_PKG_VERSION")}}))?;
        Ok(k)
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.n += 1;
        writeln!(self.w, "{}", json!({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params})).map_err(|e| e.to_string())?;
        loop {
            let mut line = String::new();
            if self.r.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
                return Err("kalangod closed the connection".into());
            }
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if v["id"] != json!(self.n) {
                continue;
            }
            if let Some(e) = v.get("error") {
                return Err(e["message"].as_str().unwrap_or("error").to_string());
            }
            return Ok(v["result"].clone());
        }
    }

    /// One tool; its JSON answer (an error when the tool failed or the person said no).
    fn tool(&mut self, name: &str, args: Value) -> Result<Value, String> {
        let res = self.call("tools/call", json!({"name": name, "arguments": args}))?;
        let text = res["content"][0]["text"].as_str().unwrap_or("").to_string();
        if res["isError"].as_bool() == Some(true) {
            return Err(text);
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
    }
}

/// Calls one kalangod tool (it may wait for the person's approval on the system's screen) and says what happened.
pub fn call_tool(name: &str, args: Value) -> Result<String, String> {
    let v = Kalangod::connect()?.tool(name, args)?;
    Ok(v["resumo"].as_str().or(v["acao"].as_str()).map(str::to_string).unwrap_or_else(|| tr("Done.").to_string()))
}

/// Undoes timeline records through kalangod (newest first). kalangod asks the person on its approval screen.
pub fn undo(records: &[u64]) -> Result<Vec<String>, String> {
    let mut k = Kalangod::connect()?;
    let mut done = vec![];
    let mut sorted = records.to_vec();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    for id in sorted {
        let v = k.tool("linha_do_tempo.desfazer", json!({"id": id}))?;
        done.push(v["acao"].as_str().map(str::to_string).unwrap_or_else(|| v.to_string()));
    }
    Ok(done)
}

/// A tool step in words for the panel: a title and what it acts on.
pub fn step_words(tool: &str, args: &Value) -> (String, String) {
    let s = |k: &str| args[k].as_str().unwrap_or("").to_string();
    let title = match tool {
        "vm.listar" => tr("Look at the machines").to_string(),
        "vm.criar" => trf("Create “{n}”", &[("n", s("nome"))]),
        "vm.ligar" => tr("Turn the machine on").to_string(),
        "vm.pausar" => tr("Pause the machine").to_string(),
        "vm.continuar" => tr("Continue the machine").to_string(),
        "vm.desligar" => tr("Turn the machine off").to_string(),
        "vm.apagar" => tr("Delete the machine").to_string(),
        "vm.snapshot" => match args["acao"].as_str() {
            Some("tirar") => tr("Take a snapshot").to_string(),
            Some("voltar") => tr("Go back to a snapshot").to_string(),
            Some("apagar") => tr("Delete a snapshot").to_string(),
            _ => tr("Look at the snapshots").to_string(),
        },
        "vm.ajustes" => tr("Change the settings").to_string(),
        "vm.pastas" => match args["acao"].as_str() {
            Some("compartilhar") => trf("Share {p}", &[("p", s("caminho"))]),
            Some("parar") => tr("Stop sharing a folder").to_string(),
            _ => tr("Look at the shared folders").to_string(),
        },
        "vm.copiar_arquivo" => tr("Copy a file").to_string(),
        "vm.clonar" => tr("Make a disposable copy for a sandbox").to_string(),
        "vm.executar" => tr("Run a command in the machine").to_string(),
        "vm.captura_de_tela" => tr("Look at the machine's screen").to_string(),
        "agente.plano" => tr("Lay out the plan").to_string(),
        other => other.replace(['.', '_'], " "),
    };
    let detail = match tool {
        "vm.executar" => format!("$ {}", s("comando")),
        "vm.snapshot" if !s("nome").is_empty() => format!("“{}”", s("nome")),
        "vm.criar" => {
            let mut p = vec![];
            if let Some(c) = args["cpus"].as_u64() {
                p.push(format!("{c} CPUs"));
            }
            if let Some(m) = args["memoria_mb"].as_u64() {
                p.push(crate::model::memory_label(m));
            }
            if let Some(d) = args["disco_gb"].as_u64() {
                p.push(format!("{d} GB"));
            }
            p.join(" · ")
        }
        "vm.ajustes" => args
            .as_object()
            .map(|o| {
                o.iter()
                    .filter(|(k, _)| *k != "id")
                    .map(|(k, v)| format!("{} {}", k.replace('_', " "), v.to_string().trim_matches('"')))
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
            .unwrap_or_default(),
        "vm.copiar_arquivo" => format!("{} → {}", s("de"), s("para")),
        _ => String::new(),
    };
    (title, detail)
}

/// Markdown from the model, as plain text for a label (bold and code marks out).
pub fn plain(md: &str) -> String {
    md.replace("**", "")
        .replace('`', "")
        .lines()
        .map(|l| l.trim_start_matches("# ").trim_start_matches("## "))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_read_as_words() {
        let (t, d) = step_words("vm.executar", &json!({"id": "x", "comando": "apt-get update"}));
        assert!(!t.is_empty());
        assert_eq!(d, "$ apt-get update");
        let (_, d) = step_words("vm.criar", &json!({"nome": "Lab", "cpus": 4, "memoria_mb": 8192, "disco_gb": 64}));
        assert!(d.starts_with("4 CPUs") && d.ends_with("64 GB"), "{d}");
    }

    #[test]
    fn records_and_markdown() {
        assert_eq!(record_of(r#"{"registro": 7, "desfazivel": true}"#), Some((7, true)));
        assert_eq!(record_of("texto"), None);
        assert_eq!(plain("**Oficina** – `3.24`"), "Oficina – 3.24");
    }

    #[test]
    fn the_request_goes_after_perguntar() {
        assert_eq!(engine_args("instale o git"), ["--json", "--autonomia=sempre", "perguntar", "instale o git"]);
    }

    #[test]
    fn the_request_names_the_machine() {
        let r = request_text("instale o git", Some(("lab", "Lab")));
        assert!(r.contains("Lab") && r.contains("lab") && r.contains("instale o git"));
    }
}
