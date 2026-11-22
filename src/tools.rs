//! The machines as tools for KalangoOS's agents (MCP through kalangod).
//!
//! kalangod owns the protocol, the levels, the approvals and the timeline; for each `vm.*` call it runs this program
//! as the person who called, in two steps:
//!
//!   kalango-virtualdesk ferramenta --aprovacao NOME '{args}'   → {"pedir": true|false, "motivo": "…"}
//!   kalango-virtualdesk ferramenta NOME '{args}'               → {"valor": …, "resumo": "…", "inverso": {…}|null}
//!                                                                or {"erro": "…"}
//!
//! The first step reads the person's choices in Ajustes › Agentes (frames 38/39: never / the first time / when going back /
//! always); the second does the work through the same code as the windows (`settings::apply`, `qemu::*`), so what an
//! agent changes is checked the same way and shows in the open window. `inverso` is the call that undoes the action
//! (the timeline's Desfazer).

use crate::i18n::{n_, tr, trf};
use crate::library::{Host, Library};
use crate::model::{Machine, NetworkMode, SharedFolder};
use crate::qemu;
use crate::settings::{self, Effect, Setting};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// One tool as kalangod lists it.
pub struct Tool {
    pub name: &'static str,
    /// the policy group in Ajustes › Agentes
    pub group: &'static str,
    pub description: &'static str,
    /// 1 read · 2 change · 3 your files / the machine's system · 4 destructive (the frame's levels)
    pub risk: u8,
    pub read_only: bool,
    pub destructive: bool,
}

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "vm.listar",
        group: "listar",
        description: n_("Lists the virtual machines and the state of each"),
        risk: 1,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "vm.captura_de_tela",
        group: "captura_de_tela",
        description: n_("A picture of the screen of a running machine"),
        risk: 1,
        read_only: true,
        destructive: false,
    },
    Tool {
        name: "vm.ajustes",
        group: "ajustes",
        description: n_("Reads or changes a machine's processors, memory, network, sound, CD…"),
        risk: 2,
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "vm.ligar",
        group: "ligar",
        description: n_("Turns a machine on (or resumes its saved state)"),
        risk: 2,
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "vm.clonar",
        group: "clonar",
        description: n_("Makes a disposable copy of a machine (a template) for an agent's sandbox, starting from a snapshot"),
        risk: 2,
        read_only: false,
        destructive: false,
    },
    Tool { name: "vm.pausar", group: "ligar", description: n_("Pauses a running machine"), risk: 2, read_only: false, destructive: false },
    Tool { name: "vm.continuar", group: "ligar", description: n_("Continues a paused machine"), risk: 2, read_only: false, destructive: false },
    Tool {
        name: "vm.snapshot",
        group: "snapshot",
        description: n_("Takes, lists, goes back to or deletes snapshots of a machine"),
        risk: 2,
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "vm.criar",
        group: "criar",
        description: n_("Creates a machine, optionally with an installation disc (ISO)"),
        risk: 2,
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "vm.pastas",
        group: "pastas",
        description: n_("Shares a folder of yours with a machine, stops sharing, or lists"),
        risk: 3,
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "vm.copiar_arquivo",
        group: "copiar_arquivo",
        description: n_("Copies a file into a running machine or out of it"),
        risk: 3,
        read_only: false,
        destructive: false,
    },
    Tool {
        name: "vm.executar",
        group: "executar",
        description: n_("Runs a command inside a running machine (through its guest agent)"),
        risk: 3,
        read_only: false,
        destructive: true,
    },
    Tool {
        name: "vm.desligar",
        group: "desligar",
        description: n_("Turns a machine off (asks its system, or at once with forcar)"),
        risk: 4,
        read_only: false,
        destructive: true,
    },
    Tool {
        name: "vm.apagar",
        group: "desligar",
        description: n_("Deletes a turned-off machine and its disks"),
        risk: 4,
        read_only: false,
        destructive: true,
    },
];

pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.name == name)
}

// ------------------------------------------------------------------ the person's choices (frames 38/39)

/// When a group asks the person first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Never,
    FirstTime,
    /// vm.snapshot: only going back (the current state is lost)
    WhenGoingBack,
    Always,
}

impl Ask {
    pub fn id(self) -> &'static str {
        match self {
            Ask::Never => "nunca",
            Ask::FirstTime => "primeira",
            Ask::WhenGoingBack => "ao_voltar",
            Ask::Always => "sempre",
        }
    }
    pub fn parse(s: &str) -> Option<Ask> {
        [Ask::Never, Ask::FirstTime, Ask::WhenGoingBack, Ask::Always].into_iter().find(|a| a.id() == s)
    }
}

/// The groups in the order of the settings page, with the default of each.
pub const GROUPS: &[(&str, Ask)] = &[
    ("listar", Ask::Never),
    ("captura_de_tela", Ask::Never),
    ("ajustes", Ask::FirstTime),
    ("ligar", Ask::FirstTime),
    ("snapshot", Ask::WhenGoingBack),
    ("clonar", Ask::FirstTime),
    ("criar", Ask::Always),
    ("pastas", Ask::Always),
    ("copiar_arquivo", Ask::Always),
    ("executar", Ask::Always),
    ("desligar", Ask::Always),
];

/// How strict a choice is (asks more → higher).
fn strictness(a: Ask) -> u8 {
    match a {
        Ask::Never => 0,
        Ask::FirstTime => 1,
        Ask::WhenGoingBack => 2,
        Ask::Always => 3,
    }
}

/// An old policy file, kept only where it is at least as strict as the defaults (for `library::migrate_config`): an
/// unprotected file may have been loosened by an agent.
pub fn stricter_policy(old: &Value) -> Value {
    let mut grupos = serde_json::Map::new();
    for (g, default) in GROUPS {
        if let Some(a) = old["grupos"][*g].as_str().and_then(Ask::parse) {
            if strictness(a) > strictness(*default) && (a != Ask::WhenGoingBack || *g == "snapshot") {
                grupos.insert(g.to_string(), json!(a.id()));
            }
        }
    }
    json!({ "grupos": grupos })
}

/// The person's choices for the agents: in ~/.config/kalango (from passwd), the folder kalangod protects.
pub fn policy_path() -> PathBuf {
    crate::library::kalango_config_dir().join("virtualdesk/agentes.json")
}

fn policy_file() -> Value {
    std::fs::read_to_string(policy_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}))
}

/// The choice for a group; destructive ones (level 4) always ask, whatever the file says.
pub fn ask_for(group: &str) -> Ask {
    let default = GROUPS.iter().find(|g| g.0 == group).map(|g| g.1).unwrap_or(Ask::Always);
    if group == "desligar" {
        return Ask::Always;
    }
    policy_file()["grupos"][group].as_str().and_then(Ask::parse).unwrap_or(default)
}

/// The groups where something of the person's can go into or out of a sandbox copy: the ones with a choice for
/// copies (VirtualDesk › Ajustes › O que os agentes podem fazer).
pub const CROSSING_GROUPS: &[&str] = &["ajustes", "pastas", "copiar_arquivo"];

/// What the person chose for a group on sandbox copies: always ask (the default), or never — only when chosen
/// explicitly for copies (`copias.GROUP` in agentes.json); the choice for the person's own machines never counts.
pub fn copies_ask(group: &str) -> Ask {
    match policy_file()["copias"][group].as_str() {
        Some(w) if w == Ask::Never.id() && CROSSING_GROUPS.contains(&group) => Ask::Never,
        _ => Ask::Always,
    }
}

pub fn set_copies_ask(group: &str, a: Ask) -> Result<(), String> {
    if !CROSSING_GROUPS.contains(&group) || !matches!(a, Ask::Never | Ask::Always) {
        return Err("only never or always, for the groups that cross into a copy".into());
    }
    let mut v = policy_file();
    v["copias"][group] = json!(a.id());
    let p = policy_path();
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&p, serde_json::to_string_pretty(&v).unwrap()).map_err(|e| e.to_string())
}

pub fn set_ask(group: &str, a: Ask) -> Result<(), String> {
    if group == "desligar" && a != Ask::Always {
        return Err(tr("Turning off and deleting always ask.").into());
    }
    if a == Ask::WhenGoingBack && group != "snapshot" {
        return Err("only for snapshots".into());
    }
    let mut v = policy_file();
    v["grupos"][group] = json!(a.id());
    let p = policy_path();
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&p, serde_json::to_string_pretty(&v).unwrap()).map_err(|e| e.to_string())
}

fn caller() -> String {
    std::env::var("KALANGO_CHAMADOR").unwrap_or_default()
}

/// Whether this call needs the person's approval first.
pub fn needs_approval(name: &str, args: &Value) -> Result<(bool, String), String> {
    decide(name, args).map(|(ask, why, _)| (ask, why))
}

/// Whether a call asks, why, and whether it asks only because it is this program's first time for the tool's group
/// (the one case an approved call is remembered for: a call that did not ask — a sandbox copy's own work, a call the
/// person allows without asking — never counts as the first time).
fn decide(name: &str, args: &Value) -> Result<(bool, String, bool), String> {
    let t = find(name).ok_or_else(|| trf("unknown tool: {name}", &[("name", name.to_string())]))?;
    // a network wider than "internet only" for a sandbox copy (made that way, or opened later) asks every time,
    // whatever the settings say: no "first time" pass, so an agent approved once cannot reach the home network later
    if let Some(why) = widens_network(name, args) {
        return Ok((true, why, false));
    }
    // a disposable sandbox copy (made by vm.clonar, which asked when the agent got it): what the agent does inside it,
    // and turning it off or deleting it at the end, does not ask again. Anything else connects the copy — which
    // reaches the internet — to the person's devices or data: the microphone and the clipboard ask every time; files,
    // folders and disc images follow the person's choices, with that reason.
    let mut crossing = None;
    // the machine resolved once, as the call itself will resolve it, whatever key named it
    if name != "vm.clonar" && name != "vm.criar" && name != "vm.listar" {
        // (a call that names no machine, or one that does not exist, fails when it runs, by the same rule)
        if let Ok(m) = machine(&Library::existing_default(), args) {
            if m.sandbox_of.is_some() {
                if let Some(why) = connects_senses(name, args) {
                    return Ok((true, why, false));
                }
                if stays_inside(name, args) {
                    return Ok((false, String::new(), false));
                }
                crossing = Some(crossing_reason(&m));
            }
        }
    }
    if let Some(why) = crossing {
        // something of the person's crossing into or out of a copy that reaches the internet: never the "first time"
        // memory of ordinary calls (an approval on the person's own machine is not one for this), and never written to
        // it. It asks every time, unless the person chose "never" for copies explicitly (copias.GROUP in the file)
        return Ok(if copies_ask(t.group) == Ask::Never { (false, String::new(), false) } else { (true, why, false) });
    }
    // renaming one of the person's machines asks every time: the name is what later approval cards show, so a
    // "first time" pass for settings must not let an agent change what those cards mean
    if name == "vm.ajustes" && args["novo_nome"].as_str().is_some_and(|n| !n.trim().is_empty()) {
        if let Ok(m) = machine(&Library::existing_default(), args) {
            if m.sandbox_of.is_none() {
                return Ok((true, trf("renaming your machine {n} changes what later approvals show", &[("n", m.name.clone())]), false));
            }
        }
    }
    let a = ask_for(t.group);
    Ok(match a {
        Ask::Never => (false, String::new(), false),
        Ask::Always => (true, tr("you asked to be asked every time").to_string(), false),
        Ask::WhenGoingBack => {
            let back = args["acao"].as_str() == Some("voltar") || args["acao"].as_str() == Some("apagar");
            (back, if back { tr("going back to a snapshot loses what changed since").to_string() } else { String::new() }, false)
        }
        Ask::FirstTime => {
            let seen = policy_file()["aprovados"][t.group].as_array().is_some_and(|l| l.iter().any(|c| c.as_str() == Some(&caller())));
            (!seen, if seen { String::new() } else { tr("the first time this program asks for it").to_string() }, !seen)
        }
    })
}

/// Why a call opens a sandbox copy's network wider than "internet only" (None: it does not): `vm.clonar` with the
/// home network (or a word it does not know), or `vm.ajustes` widening the network of a copy.
fn widens_network(name: &str, args: &Value) -> Option<String> {
    let word = args["rede"].as_str().filter(|w| !w.is_empty());
    match name {
        "vm.clonar" => {
            // copying a machine the person did not mark as a template (one of theirs, with their things inside)
            if !machine(&Library::existing_default(), args).is_ok_and(|m| m.template) {
                return Some(tr("copying a machine that is not marked as a template for sandboxes asks every time").to_string());
            }
            let mode = word.map(NetworkMode::from_word).unwrap_or(Some(NetworkMode::InternetOnly));
            mode.is_none_or(|n| n.openness() > NetworkMode::InternetOnly.openness())
                .then(|| tr("a sandbox copy that reaches your home network and this computer asks every time").to_string())
        }
        "vm.ajustes" => {
            let w = word?;
            let m = machine(&Library::existing_default(), args).ok().filter(|m| m.sandbox_of.is_some())?;
            NetworkMode::from_word(w)
                .is_none_or(|n| n.openness() > m.network.openness())
                .then(|| tr("opening the network of a sandbox copy asks every time").to_string())
        }
        _ => None,
    }
}

/// The tools whose work stays inside a sandbox copy (they reach nothing of the person's).
const INSIDE: &[&str] = &["vm.listar", "vm.captura_de_tela", "vm.ligar", "vm.pausar", "vm.continuar", "vm.snapshot", "vm.executar", "vm.desligar", "vm.apagar"];

/// The settings of `vm.ajustes` that stay inside a copy: its own processors, memory, name, sound out, the window, and
/// a network made narrower (wider asks every time, before this). Turning the microphone or the clipboard off too.
const INSIDE_SETTINGS: &[&str] = &["id", "maquina", "cpus", "memoria_mb", "aninhada", "som", "tela_cheia_ao_abrir", "novo_nome", "rede"];

/// Whether a call on a sandbox copy stays inside it: an allowlist — whatever is not listed (a folder shared, a file
/// copied in or out, a disc image of the person's, a setting added later) asks as the person chose.
fn stays_inside(name: &str, args: &Value) -> bool {
    match name {
        t if INSIDE.contains(&t) => true,
        "vm.pastas" => matches!(args["acao"].as_str(), Some("listar" | "parar") | None),
        "vm.ajustes" => args.as_object().is_some_and(|o| {
            o.iter().all(|(k, v)| INSIDE_SETTINGS.contains(&k.as_str()) || (matches!(k.as_str(), "microfone" | "area_de_transferencia") && v == &json!(false)))
        }),
        _ => false,
    }
}

/// Why a call would let a sandbox copy hear the microphone or share the clipboard (they ask every time).
fn connects_senses(name: &str, args: &Value) -> Option<String> {
    if name != "vm.ajustes" {
        return None;
    }
    if args["microfone"] == json!(true) {
        return Some(tr("a sandbox copy, which reaches the internet, would hear your microphone: this asks every time").to_string());
    }
    if args["area_de_transferencia"] == json!(true) {
        return Some(tr("a sandbox copy, which reaches the internet, would share your clipboard: this asks every time").to_string());
    }
    None
}

/// The reason given when something of the person's would cross into or out of a sandbox copy.
fn crossing_reason(m: &Machine) -> String {
    match m.network {
        NetworkMode::None => trf("files or devices of yours would go into or out of the sandbox copy {n}", &[("n", m.name.clone())]),
        _ => trf("files or devices of yours would go into or out of the sandbox copy {n}, which reaches the internet", &[("n", m.name.clone())]),
    }
}

/// After an approved call ran, "the first time" is over for this caller.
fn remember(group: &str) {
    if ask_for(group) != Ask::FirstTime || caller().is_empty() {
        return;
    }
    let mut v = policy_file();
    let mut l = v["aprovados"][group].as_array().cloned().unwrap_or_default();
    if !l.iter().any(|c| c.as_str() == Some(&caller())) {
        l.push(json!(caller()));
        v["aprovados"][group] = json!(l);
        let p = policy_path();
        let _ = std::fs::create_dir_all(p.parent().unwrap());
        let _ = std::fs::write(&p, serde_json::to_string_pretty(&v).unwrap());
    }
}

// ------------------------------------------------------------------ the calls

pub struct Out {
    pub value: Value,
    pub summary: String,
    pub inverse: Option<Value>,
}

fn out(value: Value, summary: impl Into<String>) -> Out {
    Out { value, summary: summary.into(), inverse: None }
}

fn inv(tool: &str, args: Value) -> Option<Value> {
    Some(json!({ "ferramenta": tool, "argumentos": args }))
}

fn s<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    a[k].as_str().filter(|v| !v.is_empty()).ok_or_else(|| trf("argument '{k}' is required", &[("k", k.to_string())]))
}

/// Which machine a call names: `id` (or, the same, `maquina`; both must agree when both are given). The one rule used
/// to approve a call and to run it.
fn machine_key(a: &Value) -> Result<String, String> {
    let id = a["id"].as_str().map(str::trim).filter(|s| !s.is_empty());
    let alias = a["maquina"].as_str().map(str::trim).filter(|s| !s.is_empty());
    match (id, alias) {
        (Some(i), Some(m)) if !i.eq_ignore_ascii_case(m) => Err(tr("“id” and “maquina” name different machines").into()),
        (Some(k), _) | (None, Some(k)) => Ok(k.to_string()),
        (None, None) => Err(tr("say which machine (id or name)").into()),
    }
}

/// The machine by id or by name (agents often say the name).
fn machine(lib: &Library, a: &Value) -> Result<Machine, String> {
    let key = machine_key(a)?;
    let all = lib.list();
    all.iter()
        .find(|m| m.id == key)
        .or_else(|| all.iter().find(|m| m.name.eq_ignore_ascii_case(&key)))
        .cloned()
        .ok_or_else(|| trf("there is no machine “{m}”", &[("m", key)]))
}

fn state_word(lib: &Library, m: &Machine) -> &'static str {
    match qemu::state(lib, &m.id).as_deref() {
        None if m.saved_state => "estado_salvo",
        None => "desligada",
        Some("running") => "rodando",
        Some("paused") => "pausada",
        Some(_) => "ocupada",
    }
}

fn describe(lib: &Library, m: &Machine) -> Value {
    json!({
        "id": m.id, "nome": m.name, "sistema": m.os, "estado": state_word(lib, m),
        "cpus": m.cpus, "memoria_mb": m.memory_mb, "disco_gb": m.disks.first().map(|d| d.size_gb),
        "rede": m.network.word(), "copia_de": m.sandbox_of, "modelo": m.template,
        "area_de_transferencia": m.clipboard, "som": m.sound, "microfone": m.microphone, "aninhada": m.nested,
        "cd": m.cdrom, "pastas": m.shared.iter().map(|f| json!({"caminho": f.path, "etiqueta": f.tag, "somente_leitura": f.read_only})).collect::<Vec<_>>(),
        "snapshots": m.snapshots.iter().map(|s| json!({"tag": s.tag, "nome": s.name, "com_memoria": s.with_memory, "criado": s.created})).collect::<Vec<_>>(),
        "snapshot_atual": m.current_snapshot,
    })
}

pub fn run(lib: &Library, name: &str, a: &Value) -> Result<Out, String> {
    // asked (and so approved by the person, through kalangod) because it was this program's first time? decided
    // before the call changes anything
    let first_time = decide(name, a).is_ok_and(|d| d.2);
    let host = Host::detect(lib);
    let r = match name {
        "vm.listar" => {
            let l: Vec<Value> = lib.list().iter().map(|m| describe(lib, m)).collect();
            let n = l.len();
            Ok(out(json!({ "maquinas": l }), machines_label(n)))
        }
        "vm.criar" => create(lib, &host, a),
        "vm.ligar" => {
            let m = machine(lib, a)?;
            if qemu::is_running(lib, &m.id) {
                return Ok(out(describe(lib, &m), trf("{n} was already on", &[("n", m.name.clone())])));
            }
            let notes = qemu::start_or_resume(lib, &m, &host)?;
            let mut mm = lib.load(&m.id)?;
            mm.saved_state = false;
            mm.last_run = Some(crate::model::now());
            lib.save(&mm)?;
            Ok(Out {
                value: json!({ "maquina": describe(lib, &mm), "avisos": notes }),
                summary: trf("turned {n} on", &[("n", m.name.clone())]),
                inverse: inv("vm.desligar", json!({ "id": m.id })),
            })
        }
        "vm.pausar" | "vm.continuar" => {
            let m = machine(lib, a)?;
            if !qemu::is_running(lib, &m.id) {
                return Err(tr("The machine is off.").into());
            }
            let pause = name == "vm.pausar";
            if pause {
                qemu::pause(lib, &m.id)?
            } else {
                qemu::resume(lib, &m.id)?
            }
            Ok(Out {
                value: describe(lib, &m),
                summary: if pause { trf("paused {n}", &[("n", m.name.clone())]) } else { trf("continued {n}", &[("n", m.name.clone())]) },
                inverse: inv(if pause { "vm.continuar" } else { "vm.pausar" }, json!({ "id": m.id })),
            })
        }
        "vm.desligar" => {
            let m = machine(lib, a)?;
            if !qemu::is_running(lib, &m.id) {
                return Ok(out(describe(lib, &m), trf("{n} was already off", &[("n", m.name.clone())])));
            }
            let force = a["forcar"].as_bool().unwrap_or(false);
            if force {
                qemu::kill(lib, &m.id)?;
            } else {
                qemu::shutdown(lib, &m.id)?;
                // the guest decides; up to a minute
                let limit = a["espera_s"].as_u64().unwrap_or(60).min(300);
                for _ in 0..limit * 2 {
                    if !qemu::is_running(lib, &m.id) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                if qemu::is_running(lib, &m.id) {
                    return Err(tr("The machine's system did not turn off; call again with forcar to turn it off at once.").into());
                }
            }
            Ok(Out {
                value: describe(lib, &m),
                summary: trf("turned {n} off", &[("n", m.name.clone())]),
                inverse: inv("vm.ligar", json!({ "id": m.id })),
            })
        }
        "vm.apagar" => {
            let m = machine(lib, a)?;
            if qemu::is_running(lib, &m.id) {
                return Err(tr("Turn the machine off before deleting it.").into());
            }
            lib.delete(&m.id)?;
            Ok(out(json!({ "apagada": m.id }), trf("deleted {n}", &[("n", m.name)])))
        }
        "vm.snapshot" => snapshot(lib, &host, a),
        "vm.clonar" => clone_template(lib, &host, a),
        "vm.ajustes" => adjust(lib, &host, a),
        "vm.pastas" => folders(lib, &host, a),
        "vm.executar" => {
            let m = machine(lib, a)?;
            let cmd = s(a, "comando")?;
            let secs = a["tempo_s"].as_u64().unwrap_or(120).clamp(1, 3600);
            let mut g = crate::qmp::GuestAgent::connect(&qemu::run_paths(lib, &m.id).qga, Duration::from_secs(5))
                .map_err(|_| tr("The machine's guest agent did not answer (is qemu-guest-agent installed in it?).").to_string())?;
            let (code, so, se) = g.run("/bin/sh", &["-c", cmd], Duration::from_secs(secs))?;
            let cut = |t: String| -> String {
                if t.len() > 64_000 {
                    format!("…{}", &t[t.len() - 64_000..])
                } else {
                    t
                }
            };
            Ok(out(
                json!({ "codigo": code, "saida": cut(so), "erros": cut(se) }),
                trf("ran in {n}: code {c}", &[("n", m.name), ("c", code.to_string())]),
            ))
        }
        "vm.copiar_arquivo" => copy_file(lib, a),
        "vm.captura_de_tela" => {
            let m = machine(lib, a)?;
            if !qemu::is_running(lib, &m.id) {
                return Err(tr("The machine is off.").into());
            }
            let dir = std::env::var_os("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".cache"))
                .join("kalango/virtualdesk/capturas");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let f = dir.join(format!("{}-{}.png", m.id, crate::model::now()));
            qemu::screenshot(lib, &m.id, &f)?;
            let (w, h) = png_size(&f).unwrap_or((0, 0));
            Ok(out(
                json!({ "arquivo": f, "largura": w, "altura": h }),
                trf("screen of {n} ({w}×{h})", &[("n", m.name), ("w", w.to_string()), ("h", h.to_string())]),
            ))
        }
        _ => Err(trf("unknown tool: {name}", &[("name", name.to_string())])),
    };
    if r.is_ok() && first_time {
        if let Some(t) = find(name) {
            remember(t.group);
        }
    }
    r
}

/// "1 machine", "3 machines" (the summary of vm.listar in the timeline).
fn machines_label(n: usize) -> String {
    if n == 1 {
        tr("1 machine").to_string()
    } else {
        trf("{n} machines", &[("n", n.to_string())])
    }
}

fn png_size(p: &Path) -> Option<(u32, u32)> {
    let b = std::fs::read(p).ok()?;
    (b.len() > 24 && &b[1..4] == b"PNG")
        .then(|| (u32::from_be_bytes(b[16..20].try_into().unwrap()), u32::from_be_bytes(b[20..24].try_into().unwrap())))
}

fn create(lib: &Library, host: &Host, a: &Value) -> Result<Out, String> {
    let name = s(a, "nome")?.trim().to_string();
    let mut m = Machine::new("", &name);
    if let Some(o) = a["sistema"].as_str() {
        m.os = o.to_string();
    }
    if let Some(n) = a["cpus"].as_u64() {
        m.cpus = (n as u32).clamp(1, host.cpus.max(1));
    }
    if let Some(mb) = a["memoria_mb"].as_u64() {
        if mb < crate::model::MIN_MEMORY_MB || (host.memory_mb > 0 && mb > host.memory_mb) {
            return Err(tr("Memory must be between 256 MB and what this computer has.").into());
        }
        m.memory_mb = mb;
    }
    if let Some(gb) = a["disco_gb"].as_u64() {
        m.disks[0].size_gb = gb.clamp(1, 4096);
    }
    if let Some(iso) = a["iso"].as_str().filter(|i| !i.is_empty()) {
        let p = std::fs::canonicalize(iso).map_err(|e| format!("{iso}: {e}"))?;
        if !is_disc_image(&p) {
            return Err(trf("{f} is not a disc image (.iso with ISO 9660 or UDF, or a raw disk image)", &[("f", iso.to_string())]));
        }
        if m.os.is_empty() {
            m.os = crate::oslogo::iso_label(&p).unwrap_or_default();
        }
        m.cdrom = Some(p.display().to_string());
        m.boot_cd_first = true;
    }
    let free = crate::library::free_space(&lib.root);
    if free > 0 && free < 2 << 30 {
        return Err(tr("There is not enough free space on this computer's disk.").into());
    }
    let m = lib.create(m)?;
    Ok(Out {
        summary: trf(
            "created {n} ({c} CPUs, {mem})",
            &[("n", m.name.clone()), ("c", m.cpus.to_string()), ("mem", crate::model::memory_label(m.memory_mb))],
        ),
        value: describe(lib, &m),
        inverse: inv("vm.apagar", json!({ "id": m.id })),
    })
}

/// A disposable copy of a template machine for a sandbox: its disks (with their snapshots) are copied — a reflink on
/// filesystems that have it, so it is instant and takes no space until it changes — and, with `snapshot`, it starts
/// right where that snapshot was (memory included: no boot). The template itself never changes.
fn clone_template(lib: &Library, host: &Host, a: &Value) -> Result<Out, String> {
    let t0 = std::time::Instant::now();
    let src = machine(lib, a)?;
    if qemu::is_running(lib, &src.id) {
        return Err(tr("Turn the template machine off before copying it.").into());
    }
    let name = a["nome"].as_str().filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| format!("sandbox-{}", &crate::model::now().to_string()[6..]));
    // the network: the internet only unless asked otherwise — a sandbox runs code an agent chose, and must not reach
    // the person's home network or this computer's own services. The card is the same in every mode, so the
    // template's snapshot with memory loads whatever the mode is
    let network = match a["rede"].as_str().filter(|w| !w.is_empty()) {
        Some(w) => NetworkMode::from_word(w).ok_or_else(|| tr("rede: nat, internet or nenhuma").to_string())?,
        None => NetworkMode::InternetOnly,
    };
    if network == NetworkMode::InternetOnly && host.netguard.is_none() {
        return Err(tr("The machine's network is “internet only”, but the part of Kalango VirtualDesk that keeps it off the home network (libkalango_netguard.so) is missing. Reinstall VirtualDesk, or choose another network in the machine's settings.").into());
    }
    // a copy never takes the id or the name of another machine: a tool that names it would then mean that one
    if name_taken(&lib.list(), &name) {
        return Err(trf("there is already a machine called “{n}”", &[("n", name.clone())]));
    }
    // the snapshot the copy starts from (named, or the template's latest with memory: a ready machine in under a
    // second), checked before anything is copied
    let latest = src.snapshots.iter().rev().find(|s| s.with_memory).map(|s| s.tag.clone());
    let start_from = match a["snapshot"].as_str().filter(|k| !k.is_empty()).map(str::to_string).or(latest) {
        Some(key) => Some(src.snapshot(&key).or_else(|| src.snapshots.iter().find(|s| s.name == key)).cloned().ok_or_else(|| trf("there is no snapshot “{s}”", &[("s", key.clone())]))?),
        None => None,
    };
    let mut m = lib.clone_machine(&src, &name)?;
    let mut memory_ok = make_sandbox(&mut m, &src.id, network);
    // the copy inherits no snapshot: only the one state it starts from, and that one is gone from its disk once it
    // has started. Going back on a copy reaches only snapshots it took itself — never the template's memory
    let keep = start_from.as_ref().map(|s| s.tag.clone());
    m.snapshots.clear();
    m.current_snapshot = None;
    m.saved_state = false;
    for f in ["memoria-com-dados.json", "discos-dos-snapshots.json"] {
        let _ = std::fs::remove_file(lib.dir(&m.id).join(f));
    }
    let _ = std::fs::remove_dir_all(lib.dir(&m.id).join("snapshots"));
    let strip = |except: Option<&str>| -> Result<(), String> {
        for d in &m.disks {
            let p = lib.disk_path(&m, d);
            for tag in qemu::disk_snapshots(&p) {
                if Some(tag.as_str()) != except {
                    qemu::delete_disk_snapshot(&p, &tag)?;
                }
            }
        }
        Ok(())
    };
    if let Err(e) = strip(keep.as_deref()) {
        let _ = lib.delete(&m.id);
        return Err(e);
    }
    lib.save(&m)?;
    let copied_ms = t0.elapsed().as_millis() as u64;
    let mut started = false;
    if let Some(snap) = start_from {
        // the template's memory goes into the copy only when it is clean: not drawn by this computer's GPU (virgl)
        // nor with the microphone's card (other devices than the copy's), and holding nothing of the person's
        // (taint.rs: a file in the drive, a shared folder, a file copied in, the clipboard, a USB device, at any moment
        // since its last cold boot). Otherwise the copy boots from the snapshot's disk
        memory_ok &= !crate::taint::tainted(lib, &src.id, &snap.tag);
        let r = if snap.with_memory && memory_ok {
            // loaded, then gone from the copy's disk (it has its memory now)
            qemu::snapshot_load(lib, &m, host, &snap.tag, true).map_err(qemu::explain_snapshot).and_then(|_| qemu::snapshot_delete(lib, &m, &snap.tag))
        } else {
            qemu::snapshot_load(lib, &m, host, &snap.tag, false).and_then(|_| strip(None)).and_then(|_| qemu::start_or_resume(lib, &m, host).map(|_| ()))
        };
        if let Err(e) = r {
            let _ = qemu::kill(lib, &m.id);
            let _ = lib.delete(&m.id);
            return Err(e);
        }
        let mut mm = lib.load(&m.id)?;
        mm.last_run = Some(crate::model::now());
        lib.save(&mm)?;
        started = true;
    }
    Ok(Out {
        value: json!({ "id": m.id, "modelo": src.id, "ligada": started, "rede": network.word(), "com_memoria": memory_ok, "copia_ms": copied_ms, "pronta_ms": t0.elapsed().as_millis() as u64 }),
        summary: trf("disposable copy {n} of {t}", &[("n", m.name.clone()), ("t", src.name.clone())]),
        inverse: None,
    })
}

/// Whether a file is a disc image: an .iso, .img or .raw whose contents say so — ISO 9660 ("CD001") or UDF ("BEA01",
/// "NSR02", "NSR03") in the volume descriptors at 32 KB, or a partition table (MBR signature, GPT header).
pub fn is_disc_image(p: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !matches!(ext.as_str(), "iso" | "img" | "raw") || !p.is_file() {
        return false;
    }
    let Ok(mut f) = std::fs::File::open(p) else { return false };
    let mut head = [0u8; 1024];
    let n = f.read(&mut head).unwrap_or(0);
    let mbr = n >= 512 && head[510] == 0x55 && head[511] == 0xAA;
    let gpt = n >= 520 && &head[512..520] == b"EFI PART";
    let mut vd = [0u8; 6];
    let iso_udf = f.seek(SeekFrom::Start(0x8000)).is_ok()
        && f.read_exact(&mut vd).is_ok()
        && matches!(&vd[1..6], b"CD001" | b"BEA01" | b"NSR02" | b"NSR03");
    iso_udf || ((ext == "img" || ext == "raw" || ext == "iso") && (mbr || gpt))
}

/// Whether a new copy's name would be another machine's id or name (a tool naming it would then mean that one).
pub fn name_taken(all: &[Machine], name: &str) -> bool {
    all.iter().any(|x| x.id.eq_ignore_ascii_case(name) || x.name.eq_ignore_ascii_case(name) || x.id == crate::model::slug(name))
}

/// What a sandbox copy keeps of its template: nothing of the person's and nothing of this computer's hardware — no
/// shared folder, no USB device of this computer, no microphone, no clipboard shared with this computer, no GPU of
/// this computer (passthrough, a slice of one, or virgl drawn by it) — and the network asked for (forwarded ports
/// only with the home network). Returns whether the template's snapshots with memory still load (not when the
/// template's card was virgl, or its sound card had the microphone: the copy has other devices).
pub fn make_sandbox(m: &mut Machine, template: &str, network: NetworkMode) -> bool {
    m.sandbox_of = Some(template.to_string());
    // a copy is never a template (copies of it would be copies of an agent's work)
    m.template = false;
    m.shared.clear();
    m.usb.clear();
    // the drive: a template's disc is whatever the person put there (any file, from the window); the copy runs what
    // an agent chose, so it never gets it
    m.cdrom = None;
    m.boot_cd_first = false;
    // the sound card with a microphone (hda-duplex) is another device than without (hda-output): its memory would
    // not load in the copy, which then boots from the snapshot's disk, like a virgl one
    let mic_card = m.microphone && m.sound;
    m.microphone = false;
    // (the clipboard channel is never in a snapshot: snapshots are taken with it unplugged)
    m.clipboard = false;
    let memory_ok = m.gpu != crate::model::GpuMode::Shared3d && !mic_card;
    m.gpu = crate::model::GpuMode::Basic;
    m.gpu_device = None;
    m.network = network;
    if network != NetworkMode::Nat {
        m.forwards.clear();
    }
    memory_ok
}

fn snapshot(lib: &Library, host: &Host, a: &Value) -> Result<Out, String> {
    let m = machine(lib, a)?;
    match a["acao"].as_str().unwrap_or("listar") {
        "listar" => {
            let l: Vec<Value> = m
                .snapshot_timeline()
                .iter()
                .map(|s| json!({"tag": s.tag, "nome": s.name, "com_memoria": s.with_memory, "criado": s.created, "pai": s.parent}))
                .collect();
            Ok(out(json!({ "snapshots": l, "atual": m.current_snapshot }), trf("{n} snapshots of {m}", &[("n", l.len().to_string()), ("m", m.name)])))
        }
        "tirar" => {
            let label = a["nome"].as_str().filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| tr("Taken by an agent").to_string());
            let tag = take(lib, &m, &label)?;
            Ok(Out {
                value: json!({ "tag": tag, "nome": label }),
                summary: trf("snapshot “{s}” of {m}", &[("s", label), ("m", m.name.clone())]),
                inverse: inv("vm.snapshot", json!({ "id": m.id, "acao": "apagar", "tag": tag })),
            })
        }
        "voltar" => {
            let key = s(a, "tag").or_else(|_| s(a, "nome"))?;
            let snap = m
                .snapshot(key)
                .or_else(|| m.snapshots.iter().find(|s| s.name == key))
                .cloned()
                .ok_or_else(|| trf("there is no snapshot “{s}”", &[("s", key.to_string())]))?;
            // where it is now is kept first, so going back can be undone
            let before = take(lib, &m, tr("Before going back (automatic)"))?;
            let m = lib.load(&m.id)?;
            qemu::snapshot_load(lib, &m, host, &snap.tag, snap.with_memory).map_err(qemu::explain_snapshot)?;
            let mut mm = lib.load(&m.id)?;
            mm.current_snapshot = Some(snap.tag.clone());
            mm.saved_state = false;
            lib.save(&mm)?;
            Ok(Out {
                value: json!({ "voltou_para": snap.tag, "guardado_antes": before }),
                summary: trf("{m} went back to “{s}”", &[("m", m.name.clone()), ("s", snap.name)]),
                inverse: inv("vm.snapshot", json!({ "id": m.id, "acao": "voltar", "tag": before })),
            })
        }
        "apagar" => {
            let tag = s(a, "tag")?;
            if m.snapshot(tag).is_none() {
                return Err(trf("there is no snapshot “{s}”", &[("s", tag.to_string())]));
            }
            qemu::snapshot_delete(lib, &m, tag)?;
            let mut mm = lib.load(&m.id)?;
            mm.forget_snapshot(tag);
            lib.save(&mm)?;
            Ok(out(json!({ "apagado": tag }), trf("deleted snapshot {s} of {m}", &[("s", tag.to_string()), ("m", m.name)])))
        }
        o => Err(trf("unknown action: {a}", &[("a", o.to_string())])),
    }
}

/// Takes a snapshot and records it in the machine's tree (the same as the window's Snapshot button).
pub fn take(lib: &Library, m: &Machine, label: &str) -> Result<String, String> {
    let tag = m.next_snapshot_tag();
    let with_memory = qemu::snapshot_save(lib, m, &tag).map_err(qemu::explain_snapshot)?;
    let mut mm = lib.load(&m.id)?;
    let parent = mm.current_snapshot.clone();
    mm.snapshots.push(crate::model::Snapshot {
        tag: tag.clone(),
        name: label.to_string(),
        parent,
        created: crate::model::now(),
        with_memory,
        description: String::new(),
    });
    mm.current_snapshot = Some(tag.clone());
    lib.save(&mm)?;
    Ok(tag)
}

fn effect_word(e: Effect) -> &'static str {
    match e {
        Effect::Now => "na_hora",
        Effect::NextBoot => "ao_religar",
    }
}

fn adjust(lib: &Library, host: &Host, a: &Value) -> Result<Out, String> {
    let m = machine(lib, a)?;
    let mut changes: Vec<(String, Setting, Value)> = vec![];
    let b = |k: &str| a[k].as_bool();
    if let Some(n) = a["cpus"].as_u64() {
        changes.push(("cpus".into(), Setting::Cpus(n as u32), json!(m.cpus)));
    }
    if let Some(n) = a["memoria_mb"].as_u64() {
        changes.push(("memoria_mb".into(), Setting::MemoryMb(n), json!(m.memory_mb)));
    }
    if let Some(v) = b("aninhada") {
        changes.push(("aninhada".into(), Setting::Nested(v), json!(m.nested)));
    }
    if let Some(v) = b("area_de_transferencia") {
        changes.push(("area_de_transferencia".into(), Setting::Clipboard(v), json!(m.clipboard)));
    }
    if let Some(v) = b("som") {
        changes.push(("som".into(), Setting::Sound(v), json!(m.sound)));
    }
    if let Some(v) = b("microfone") {
        changes.push(("microfone".into(), Setting::Microphone(v), json!(m.microphone)));
    }
    if let Some(v) = b("tela_cheia_ao_abrir") {
        changes.push(("tela_cheia_ao_abrir".into(), Setting::FullscreenOnStart(v), json!(m.fullscreen_on_start)));
    }
    if let Some(r) = a["rede"].as_str() {
        let n = NetworkMode::from_word(r).ok_or_else(|| tr("rede: nat, internet or nenhuma").to_string())?;
        changes.push(("rede".into(), Setting::Network(n), json!(m.network.word())));
    }
    if let Some(c) = a.get("cd").filter(|c| !c.is_null()) {
        let iso = c
            .as_str()
            .filter(|c| !c.is_empty())
            .map(|c| std::fs::canonicalize(c).map(|p| p.display().to_string()).map_err(|e| format!("{c}: {e}")))
            .transpose()?;
        // on a sandbox copy a disc goes in only from the window, chosen by the person: an agent could make any file
        // look like a disc image (the magic bytes are plain text), and the copy runs what an agent chose
        if iso.is_some() && m.sandbox_of.is_some() {
            return Err(tr("On a sandbox copy a disc goes in only from the window (Settings › Disks), chosen by you.").into());
        }
        // only a disc image goes into the CD/DVD drive: any other file of the person's would be read by the machine
        if let Some(f) = &iso {
            if !is_disc_image(Path::new(f)) {
                return Err(trf("{f} is not a disc image (.iso with ISO 9660 or UDF, or a raw disk image)", &[("f", f.clone())]));
            }
        }
        changes.push(("cd".into(), Setting::Cdrom(iso), json!(m.cdrom.clone().unwrap_or_default())));
    }
    if let Some(n) = a["novo_nome"].as_str().filter(|n| !n.trim().is_empty()) {
        // a new name never another machine's (a tool naming that one would mean this one)
        let others: Vec<Machine> = lib.list().into_iter().filter(|x| x.id != m.id).collect();
        if name_taken(&others, n.trim()) {
            return Err(trf("there is already a machine called “{n}”", &[("n", n.trim().to_string())]));
        }
        changes.push(("novo_nome".into(), Setting::Name(n.trim().to_string()), json!(m.name)));
    }
    if changes.is_empty() {
        return Ok(out(describe(lib, &m), trf("settings of {m}", &[("m", m.name)])));
    }
    let mut done = serde_json::Map::new();
    let mut undo = serde_json::Map::new();
    undo.insert("id".into(), json!(m.id));
    for (k, st, old) in changes {
        let e = settings::apply(lib, host, &m.id, st).map_err(|e| {
            if done.is_empty() {
                e
            } else {
                format!("{e} ({}: {})", tr("already changed"), done.keys().cloned().collect::<Vec<_>>().join(", "))
            }
        })?;
        done.insert(k.clone(), json!(effect_word(e)));
        undo.insert(k, old);
    }
    let mm = lib.load(&m.id)?;
    let pending = settings::pending(lib, &mm);
    Ok(Out {
        summary: trf("changed {k} of {m}", &[("k", done.keys().cloned().collect::<Vec<_>>().join(", ")), ("m", m.name)]),
        value: json!({ "efeito": done, "esperando_religar": pending, "maquina": describe(lib, &mm) }),
        inverse: inv("vm.ajustes", Value::Object(undo)),
    })
}

fn folders(lib: &Library, host: &Host, a: &Value) -> Result<Out, String> {
    let m = machine(lib, a)?;
    match a["acao"].as_str().unwrap_or("listar") {
        "listar" => Ok(out(json!({ "pastas": describe(lib, &m)["pastas"] }), trf("folders of {m}", &[("m", m.name)]))),
        "compartilhar" => {
            let p = std::fs::canonicalize(s(a, "caminho")?).map_err(|e| e.to_string())?;
            let tag = a["etiqueta"].as_str().map(str::to_string).unwrap_or_else(|| crate::model::tag_for(&p.display().to_string()));
            let ro = a["somente_leitura"].as_bool().unwrap_or(true);
            let e = settings::apply(
                lib,
                host,
                &m.id,
                Setting::AddShared(SharedFolder { path: p.display().to_string(), tag: tag.clone(), read_only: ro }),
            )?;
            Ok(Out {
                value: json!({ "etiqueta": tag, "somente_leitura": ro, "efeito": effect_word(e), "montar": format!("mount -t 9p -o trans=virtio,version=9p2000.L {tag} /mnt/{tag}") }),
                summary: trf("shared {p} with {m}", &[("p", p.display().to_string()), ("m", m.name.clone())]),
                inverse: inv("vm.pastas", json!({ "id": m.id, "acao": "parar", "etiqueta": tag })),
            })
        }
        "parar" => {
            let tag = s(a, "etiqueta")?;
            let f = m.shared.iter().find(|f| f.tag == tag).cloned().ok_or_else(|| trf("no folder “{t}” is shared", &[("t", tag.to_string())]))?;
            let e = settings::apply(lib, host, &m.id, Setting::RemoveShared(tag.to_string()))?;
            Ok(Out {
                value: json!({ "efeito": effect_word(e) }),
                summary: trf("stopped sharing {p} with {m}", &[("p", f.path.clone()), ("m", m.name.clone())]),
                inverse: inv(
                    "vm.pastas",
                    json!({ "id": m.id, "acao": "compartilhar", "caminho": f.path, "etiqueta": f.tag, "somente_leitura": f.read_only }),
                ),
            })
        }
        o => Err(trf("unknown action: {a}", &[("a", o.to_string())])),
    }
}

const MAX_COPY: u64 = 64 << 20;

fn copy_file(lib: &Library, a: &Value) -> Result<Out, String> {
    let m = machine(lib, a)?;
    let from = s(a, "de")?;
    let to = s(a, "para")?;
    let into = match a["sentido"].as_str().unwrap_or("para_maquina") {
        "para_maquina" => true,
        "da_maquina" => false,
        _ => return Err(tr("sentido: para_maquina or da_maquina").into()),
    };
    let mut g = crate::qmp::GuestAgent::connect(&qemu::run_paths(lib, &m.id).qga, Duration::from_secs(10))
        .map_err(|_| tr("The machine's guest agent did not answer (is qemu-guest-agent installed in it?).").to_string())?;
    if into {
        let data = std::fs::read(from).map_err(|e| format!("{from}: {e}"))?;
        if data.len() as u64 > MAX_COPY {
            return Err(tr("Files up to 64 MB; share a folder for bigger ones.").into());
        }
        // a file of this computer goes into the machine's memory (taint.rs)
        crate::taint::mark(lib, &m.id);
        // its folder, made if missing (as `cp` into a new folder would need; the guest agent opens only files)
        if let Some(parent) = Path::new(to).parent().filter(|p| !p.as_os_str().is_empty() && *p != Path::new("/")) {
            let _ = g.run("/bin/mkdir", &["-p", &parent.to_string_lossy()], Duration::from_secs(10));
        }
        let h = g.execute("guest-file-open", Some(json!({ "path": to, "mode": "w" })))?;
        for chunk in data.chunks(1 << 20) {
            g.execute("guest-file-write", Some(json!({ "handle": h, "buf-b64": b64_encode(chunk) })))?;
        }
        g.execute("guest-file-close", Some(json!({ "handle": h })))?;
        Ok(Out {
            value: json!({ "bytes": data.len() }),
            summary: trf("copied {f} into {m}:{t}", &[("f", from.to_string()), ("m", m.name), ("t", to.to_string())]),
            inverse: None,
        })
    } else {
        if Path::new(to).exists() {
            return Err(trf("{f} already exists here", &[("f", to.to_string())]));
        }
        let h = g.execute("guest-file-open", Some(json!({ "path": from, "mode": "r" })))?;
        let mut data = vec![];
        loop {
            let r = g.execute("guest-file-read", Some(json!({ "handle": h, "count": 1 << 20 })))?;
            data.extend(crate::qmp::b64_decode(r["buf-b64"].as_str().unwrap_or("")));
            if data.len() as u64 > MAX_COPY {
                let _ = g.execute("guest-file-close", Some(json!({ "handle": h })));
                return Err(tr("Files up to 64 MB; share a folder for bigger ones.").into());
            }
            if r["eof"].as_bool().unwrap_or(true) {
                break;
            }
        }
        g.execute("guest-file-close", Some(json!({ "handle": h })))?;
        std::fs::write(to, &data).map_err(|e| format!("{to}: {e}"))?;
        Ok(Out {
            value: json!({ "bytes": data.len(), "arquivo": to }),
            summary: trf("copied {m}:{f} to {t}", &[("m", m.name), ("f", from.to_string()), ("t", to.to_string())]),
            inverse: None,
        })
    }
}

pub fn b64_encode(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        o.push(T[(n >> 18) as usize & 63] as char);
        o.push(T[(n >> 12) as usize & 63] as char);
        o.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        o.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    o
}

/// The JSON Schema of each tool's arguments (kalangod repeats them; the test checks both agree on the names).
pub fn schema(name: &str) -> Value {
    let id = json!({"type": "string", "description": "id or name of the machine"});
    let p = |props: Value, req: &[&str]| json!({"type": "object", "properties": props, "required": req});
    match name {
        "vm.listar" => p(json!({}), &[]),
        "vm.criar" => p(
            json!({"nome": {"type": "string"}, "iso": {"type": "string"}, "sistema": {"type": "string"}, "cpus": {"type": "integer", "minimum": 1}, "memoria_mb": {"type": "integer", "minimum": 256}, "disco_gb": {"type": "integer", "minimum": 1}}),
            &["nome"],
        ),
        "vm.ligar" | "vm.pausar" | "vm.continuar" | "vm.apagar" | "vm.captura_de_tela" => p(json!({"id": id}), &["id"]),
        "vm.clonar" => p(
            json!({"id": id, "nome": {"type": "string"}, "snapshot": {"type": "string", "description": "tag or name of the snapshot to start from"}, "rede": {"type": "string", "enum": ["nat", "internet", "nenhuma"], "description": "nat: internet and the home network; internet: the internet only; nenhuma: no network"}}),
            &["id"],
        ),
        "vm.desligar" => p(json!({"id": id, "forcar": {"type": "boolean"}, "espera_s": {"type": "integer", "minimum": 1, "maximum": 300}}), &["id"]),
        "vm.snapshot" => p(
            json!({"id": id, "acao": {"type": "string", "enum": ["listar", "tirar", "voltar", "apagar"]}, "nome": {"type": "string"}, "tag": {"type": "string"}}),
            &["id", "acao"],
        ),
        "vm.ajustes" => p(
            json!({"id": id, "cpus": {"type": "integer", "minimum": 1}, "memoria_mb": {"type": "integer", "minimum": 256}, "aninhada": {"type": "boolean"}, "area_de_transferencia": {"type": "boolean"}, "som": {"type": "boolean"}, "microfone": {"type": "boolean"}, "tela_cheia_ao_abrir": {"type": "boolean"}, "rede": {"type": "string", "enum": ["nat", "internet", "nenhuma"], "description": "nat: internet and the home network; internet: the internet only; nenhuma: no network"}, "cd": {"type": "string", "description": "ISO path; empty ejects"}, "novo_nome": {"type": "string"}}),
            &["id"],
        ),
        "vm.pastas" => p(
            json!({"id": id, "acao": {"type": "string", "enum": ["listar", "compartilhar", "parar"]}, "caminho": {"type": "string"}, "etiqueta": {"type": "string"}, "somente_leitura": {"type": "boolean"}}),
            &["id", "acao"],
        ),
        "vm.executar" => {
            p(json!({"id": id, "comando": {"type": "string"}, "tempo_s": {"type": "integer", "minimum": 1, "maximum": 3600}}), &["id", "comando"])
        }
        "vm.copiar_arquivo" => p(
            json!({"id": id, "de": {"type": "string"}, "para": {"type": "string"}, "sentido": {"type": "string", "enum": ["para_maquina", "da_maquina"]}}),
            &["id", "de", "para"],
        ),
        _ => p(json!({}), &[]),
    }
}

/// `kalango-virtualdesk ferramenta …`: prints one JSON line and says whether it worked.
pub fn cli(args: &[String]) -> std::process::ExitCode {
    let print = |v: Value| println!("{v}");
    match args {
        [l] if l == "--listar" => {
            print(json!(TOOLS.iter().map(|t| json!({"nome": t.name, "grupo": t.group, "descricao": t.description, "risco": t.risk, "somente_leitura": t.read_only, "destrutiva": t.destructive, "esquema": schema(t.name)})).collect::<Vec<_>>()));
            std::process::ExitCode::SUCCESS
        }
        [f, name, a] if f == "--aprovacao" => {
            match serde_json::from_str::<Value>(a).map_err(|e| e.to_string()).and_then(|a| needs_approval(name, &a)) {
                Ok((ask, why)) => {
                    print(json!({ "pedir": ask, "motivo": why }));
                    std::process::ExitCode::SUCCESS
                }
                Err(e) => {
                    print(json!({ "erro": e }));
                    std::process::ExitCode::FAILURE
                }
            }
        }
        // the machine a call means (by id first, then by name): for kalangod, which must check the same one
        [f, a] if f == "--maquina" => {
            let lib = Library::open_default();
            match serde_json::from_str::<Value>(a).map_err(|e| e.to_string()).and_then(|a| machine(&lib, &a)) {
                Ok(m) => {
                    print(describe(&lib, &m));
                    std::process::ExitCode::SUCCESS
                }
                Err(e) => {
                    print(json!({ "erro": e }));
                    std::process::ExitCode::FAILURE
                }
            }
        }
        [name, a] => {
            // a change from the command line is kalangod's (an agent's call it approved), with its one-time proof; the
            // person changes machines in the window
            if !crate::caller::read_only_call(args) && !crate::caller::vouch(name) {
                print(json!({ "erro": tr("Changes to machines from the command line come only through kalangod (an agent's vm.* tools); use the window.") }));
                return std::process::ExitCode::FAILURE;
            }
            let lib = Library::open_default();
            match serde_json::from_str::<Value>(a).map_err(|e| e.to_string()).and_then(|a| run(&lib, name, &a)) {
                Ok(o) => {
                    print(json!({ "valor": o.value, "resumo": o.summary, "inverso": o.inverse }));
                    std::process::ExitCode::SUCCESS
                }
                Err(e) => {
                    print(json!({ "erro": e }));
                    std::process::ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("uso: kalango-virtualdesk ferramenta --listar | --aprovacao NOME JSON | --maquina JSON | NOME JSON");
            std::process::ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests that point the settings and the library elsewhere (process-wide variables) run one at a time.
    static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn only_a_call_that_asked_the_first_time_is_remembered() {
        let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("kvd-lembrar-{}", std::process::id()));
        std::env::set_var("KALANGO_VIRTUALDESK_TEST_HOME", &d);
        std::env::set_var("KALANGO_VIRTUALDESK_DIR", d.join("maquinas"));
        std::env::set_var("KALANGO_CHAMADOR", "/usr/bin/agente-lembrar");
        let lib = Library::open_default();
        let mut c = Machine::new("caixa-l", "caixa-l");
        c.sandbox_of = Some("modelo".into());
        lib.save(&c).unwrap();
        lib.save(&Machine::new("minha-l", "minha-l")).unwrap();
        set_ask("ajustes", Ask::FirstTime).unwrap();
        set_ask("ligar", Ask::FirstTime).unwrap();
        let iso = d.join("disco.iso");
        std::fs::write(&iso, b"iso").unwrap();
        let cd = json!({"id": "caixa-l", "cd": iso});
        // 1. a disc image of the person's into the copy asks (and the person says no: it does not run)
        assert!(needs_approval("vm.ajustes", &cd).unwrap().0);
        // 2. the copy's own processors: no asking, and it runs
        assert!(!needs_approval("vm.ajustes", &json!({"id": "caixa-l", "cpus": 1})).unwrap().0);
        run(&lib, "vm.ajustes", &json!({"id": "caixa-l", "cpus": 1})).unwrap();
        // 3. the same disc image still asks: step 2 was not an approval
        assert!(needs_approval("vm.ajustes", &cd).unwrap().0, "a call that did not ask is not the first time");
        // 4. the microphone of the person's own machine still asks
        assert!(needs_approval("vm.ajustes", &json!({"id": "minha-l", "microfone": true})).unwrap().0);
        // turning a copy on (its own work) never counts as the first "ligar" for the person's machines
        let d_ligar = decide("vm.ligar", &json!({"id": "caixa-l"})).unwrap();
        assert!(!d_ligar.0 && !d_ligar.2);
        assert!(needs_approval("vm.ligar", &json!({"id": "minha-l"})).unwrap().0);
        // an approved first time is remembered (decided before it runs)
        assert!(decide("vm.ajustes", &json!({"id": "minha-l", "cpus": 1})).unwrap().2);
        run(&lib, "vm.ajustes", &json!({"id": "minha-l", "cpus": 1})).unwrap();
        assert!(!needs_approval("vm.ajustes", &json!({"id": "minha-l", "cpus": 1})).unwrap().0);
        // …and is never an approval for something crossing into a copy: the disc image still asks, every time
        assert!(needs_approval("vm.ajustes", &cd).unwrap().0, "the person's own machine's approval does not cover the copy");
        let dc = decide("vm.ajustes", &cd).unwrap();
        assert!(dc.0 && !dc.2, "a crossing never counts as a first time");
        // even when the person said "never" for settings in general; only "never" for copies, explicitly, does
        set_ask("ajustes", Ask::Never).unwrap();
        assert!(needs_approval("vm.ajustes", &cd).unwrap().0);
        set_copies_ask("ajustes", Ask::Never).unwrap();
        assert!(!needs_approval("vm.ajustes", &cd).unwrap().0, "the person's explicit choice for copies");
        assert!(set_copies_ask("ligar", Ask::Never).is_err(), "only the groups that cross have the choice");
        set_copies_ask("ajustes", Ask::Always).unwrap();
        assert!(needs_approval("vm.ajustes", &cd).unwrap().0);
        // renaming the person's own machine asks every time, even after settings were approved the first time
        set_ask("ajustes", Ask::FirstTime).unwrap();
        assert!(!needs_approval("vm.ajustes", &json!({"id": "minha-l", "cpus": 1})).unwrap().0, "remembered");
        let ren = decide("vm.ajustes", &json!({"id": "minha-l", "novo_nome": "outra"})).unwrap();
        assert!(ren.0 && !ren.2, "a rename of the person's machine asks every time and is never remembered");
        assert!(needs_approval("vm.ajustes", &json!({"maquina": "minha-l", "novo_nome": "outra"})).unwrap().0, "named by maquina");
        assert!(!needs_approval("vm.ajustes", &json!({"id": "caixa-l", "novo_nome": "caixa-2"})).unwrap().0, "a copy's own name stays inside");
        // a new name that is another machine's is refused
        assert!(run(&lib, "vm.ajustes", &json!({"id": "caixa-l", "novo_nome": "minha-l"})).is_err());
        assert!(run(&lib, "vm.ajustes", &json!({"id": "caixa-l", "novo_nome": "caixa-l"})).is_ok(), "its own name");
        // on a copy, a disc never comes from an agent's call (a disc image is easy to fake); ejecting is fine
        let mut real = vec![0u8; 0x8000 + 2048];
        real[0x8001..0x8006].copy_from_slice(b"CD001");
        let fake = d.join("documento.iso");
        std::fs::write(&fake, &real).unwrap();
        assert!(run(&lib, "vm.ajustes", &json!({"id": "caixa-l", "cd": fake})).err().unwrap_or_default().contains("window"));
        assert!(run(&lib, "vm.ajustes", &json!({"id": "caixa-l", "cd": ""})).is_ok());
        // on the person's machine, a file that is not a disc image never goes in
        assert!(run(&lib, "vm.ajustes", &json!({"id": "minha-l", "cd": iso})).err().unwrap_or_default().contains("disc image"));
        std::env::remove_var("KALANGO_CHAMADOR");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_copy_is_checked_whatever_key_names_it() {
        let d = std::env::temp_dir().join(format!("kvd-chave-{}", std::process::id()));
        let lib = Library::at(d.join("maquinas"));
        let mut c = Machine::new("copia", "copia");
        c.sandbox_of = Some("modelo".into());
        lib.save(&c).unwrap();
        lib.save(&Machine::new("minha", "minha")).unwrap();
        assert_eq!(machine(&lib, &json!({"maquina": "copia"})).unwrap().id, "copia");
        assert_eq!(machine(&lib, &json!({"id": "copia", "maquina": "COPIA"})).unwrap().id, "copia");
        assert!(machine(&lib, &json!({"id": "copia", "maquina": "minha"})).is_err(), "two machines named at once");
        assert!(machine(&lib, &json!({"nome": "copia"})).is_err(), "nome is never which machine (vm.clonar's new name)");
        assert!(machine(&lib, &json!({})).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_disc_images_go_into_the_drive() {
        let d = std::env::temp_dir().join(format!("kvd-disco-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mk = |name: &str, at: usize, magic: &[u8]| {
            let mut b = vec![0u8; 0x8000 + 2048];
            b[at..at + magic.len()].copy_from_slice(magic);
            let p = d.join(name);
            std::fs::write(&p, b).unwrap();
            p
        };
        assert!(is_disc_image(&mk("alpine.iso", 0x8001, b"CD001")), "ISO 9660");
        assert!(is_disc_image(&mk("dvd.iso", 0x8001, b"NSR02")), "UDF");
        assert!(is_disc_image(&mk("disco.img", 510, &[0x55, 0xAA])), "a disk with a partition table");
        assert!(!is_disc_image(&mk("senhas.iso", 0, b"segredo")), "an .iso that is not one");
        assert!(!is_disc_image(&mk("documento.pdf", 0x8001, b"CD001")), "not an image's name");
        std::fs::write(d.join("chaves.txt"), "ssh-ed25519 AAAA").unwrap();
        assert!(!is_disc_image(&d.join("chaves.txt")));
        assert!(!is_disc_image(&d.join("nao-existe.iso")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_copy_never_takes_another_machine_s_name() {
        let mut a = Machine::new("alpine-de-testes", "Alpine de testes");
        a.name = "Alpine de testes".into();
        let b = Machine::new("outra", "modelo-alpine");
        let all = [a, b];
        assert!(name_taken(&all, "alpine-de-testes"), "an id");
        assert!(name_taken(&all, "ALPINE DE TESTES"), "a name, any case");
        assert!(name_taken(&all, "modelo-alpine"), "another's name");
        assert!(name_taken(&all, "Alpine de Testes!"), "whose id would be an existing one");
        assert!(!name_taken(&all, "sandbox-1234"));
    }

    #[test]
    fn the_list_summary_says_one_machine() {
        assert_eq!(machines_label(1), "1 machine");
        assert_eq!(machines_label(2), "2 machines");
    }

    #[test]
    fn base64_round_trips() {
        for t in [&b""[..], b"a", b"ab", b"abc", b"\x00\xff\x10kalango"] {
            assert_eq!(crate::qmp::b64_decode(&b64_encode(t)), t);
        }
        assert_eq!(b64_encode(b"oi"), "b2k=");
    }

    #[test]
    fn every_tool_has_a_group_and_a_schema() {
        for t in TOOLS {
            assert!(GROUPS.iter().any(|g| g.0 == t.group), "{}", t.name);
            assert_eq!(schema(t.name)["type"], "object");
        }
    }

    #[test]
    fn a_sandbox_copy_takes_nothing_of_the_person_s_or_of_this_computer() {
        use crate::model::{GpuMode, PortForward, SharedFolder, UsbDevice};
        let mut m = Machine::new("modelo", "modelo");
        m.shared.push(SharedFolder { path: "/home/x/Documentos".into(), tag: "docs".into(), read_only: false });
        m.usb.push(UsbDevice { vendor: "0781".into(), product: "5581".into(), name: "Pendrive".into() });
        m.forwards.push(PortForward { proto: "tcp".into(), host: 2222, guest: 22, label: String::new() });
        m.microphone = true;
        m.clipboard = true;
        m.gpu = GpuMode::Dedicated;
        m.gpu_device = Some("0000:0c:00.0".into());
        m.template = true;
        m.cdrom = Some("/home/x/Documentos/senhas.txt".into());
        m.boot_cd_first = true;
        let mut c = m.clone();
        // with the microphone, the template's memory does not fit the copy's devices: it boots from the disk
        assert!(!make_sandbox(&mut c, "modelo", NetworkMode::InternetOnly));
        let mut quiet = m.clone();
        quiet.microphone = false;
        assert!(make_sandbox(&mut quiet, "modelo", NetworkMode::InternetOnly), "no virgl, no microphone: memory loads");
        assert_eq!(c.sandbox_of.as_deref(), Some("modelo"));
        assert!(!c.template, "a copy of a template is not a template");
        assert!(c.shared.is_empty() && c.usb.is_empty() && c.forwards.is_empty());
        assert!(!c.microphone && !c.clipboard);
        assert!(c.cdrom.is_none() && !c.boot_cd_first, "the template's drive stays with the template");
        assert_eq!((c.gpu, c.gpu_device.clone()), (GpuMode::Basic, None));
        assert_eq!(c.network, NetworkMode::InternetOnly);
        // "no network" is kept in the copy's own file, so it survives a cold restart
        let mut n = m.clone();
        make_sandbox(&mut n, "modelo", NetworkMode::None);
        assert_eq!(n.network, NetworkMode::None);
        let back: Machine = serde_json::from_str(&serde_json::to_string(&n).unwrap()).unwrap();
        assert_eq!(back.network, NetworkMode::None);
        // with the home network the forwarded ports stay; a virgl template boots its copy instead
        let mut h = m.clone();
        h.gpu = GpuMode::Shared3d;
        assert!(!make_sandbox(&mut h, "modelo", NetworkMode::Nat));
        assert_eq!(h.forwards.len(), 1);
        assert_eq!(h.gpu, GpuMode::Basic);
    }

    #[test]
    fn the_person_s_choices_decide_who_asks() {
        let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("kvd-tools-{}", std::process::id()));
        std::env::set_var("KALANGO_VIRTUALDESK_TEST_HOME", &d);
        // the test's own library from the start (a question about a machine reads the library)
        std::env::set_var("KALANGO_VIRTUALDESK_DIR", d.join("maquinas"));
        assert!(!needs_approval("vm.listar", &json!({})).unwrap().0);
        assert!(needs_approval("vm.executar", &json!({})).unwrap().0);
        assert!(!needs_approval("vm.snapshot", &json!({"acao": "tirar"})).unwrap().0);
        assert!(needs_approval("vm.snapshot", &json!({"acao": "voltar"})).unwrap().0);
        assert!(set_ask("desligar", Ask::Never).is_err(), "level 4 always asks");
        set_ask("executar", Ask::Never).unwrap();
        assert!(!needs_approval("vm.executar", &json!({})).unwrap().0);
        std::env::set_var("KALANGO_CHAMADOR", "/usr/bin/agente");
        assert!(needs_approval("vm.ligar", &json!({})).unwrap().0, "first time");
        remember("ligar");
        assert!(!needs_approval("vm.ligar", &json!({})).unwrap().0, "not again");
        std::env::set_var("KALANGO_CHAMADOR", "/usr/bin/outro");
        assert!(needs_approval("vm.ligar", &json!({})).unwrap().0, "another program asks again");
        // a sandbox copy: what the agent does in it, and deleting it at the end, does not ask again
        std::env::set_var("KALANGO_VIRTUALDESK_DIR", d.join("maquinas"));
        let lib = Library::open_default();
        let mut sand = Machine::new("caixa-1", "caixa-1");
        sand.sandbox_of = Some("modelo".into());
        lib.save(&sand).unwrap();
        lib.save(&Machine::new("minha", "minha")).unwrap();
        set_ask("executar", Ask::Always).unwrap();
        for t in ["vm.executar", "vm.desligar", "vm.apagar", "vm.snapshot", "vm.captura_de_tela"] {
            assert!(!needs_approval(t, &json!({"id": "caixa-1", "acao": "tirar"})).unwrap().0, "{t} on a sandbox copy");
        }
        // …but what crosses between the copy and the person's things follows the person's choices ("always" here)
        sand.network = NetworkMode::InternetOnly;
        lib.save(&sand).unwrap();
        for (t, a) in [
            ("vm.copiar_arquivo", json!({"id": "caixa-1", "de": "/tmp/x", "para": "/root/x"})),
            ("vm.copiar_arquivo", json!({"id": "caixa-1", "de": "/root/x", "para": "/tmp/x", "sentido": "da_maquina"})),
            ("vm.pastas", json!({"id": "caixa-1", "acao": "compartilhar", "caminho": "/tmp"})),
        ] {
            assert!(needs_approval(t, &a).unwrap().0, "{t} {a}");
        }
        set_ask("ajustes", Ask::Always).unwrap();
        assert!(needs_approval("vm.ajustes", &json!({"id": "caixa-1", "cd": "/tmp/x.iso"})).unwrap().0, "a disc image of the person's");
        // the reason says why: a copy with internet
        let (_, why) = needs_approval("vm.copiar_arquivo", &json!({"id": "caixa-1", "de": "/tmp/x", "para": "/root/x"})).unwrap();
        assert!(why.contains("sandbox copy") && why.contains("internet"), "{why}");
        // the microphone and the clipboard ask every time, whatever the person chose for settings — and whatever key
        // names the copy
        set_ask("ajustes", Ask::Never).unwrap();
        assert!(needs_approval("vm.ajustes", &json!({"maquina": "caixa-1", "microfone": true})).unwrap().0, "named by maquina");
        assert!(needs_approval("vm.copiar_arquivo", &json!({"maquina": "caixa-1", "de": "/tmp/x", "para": "/root/x"})).unwrap().0);
        for k in ["microfone", "area_de_transferencia"] {
            assert!(needs_approval("vm.ajustes", &json!({"id": "caixa-1", k: true})).unwrap().0, "{k} on");
            assert!(!needs_approval("vm.ajustes", &json!({"id": "caixa-1", k: false})).unwrap().0, "{k} off stays inside");
        }
        // an allowlist: what stays inside does not ask; anything not listed follows the person's choice
        set_ask("ajustes", Ask::Always).unwrap();
        for a in [json!({"id": "caixa-1", "cpus": 2}), json!({"id": "caixa-1", "memoria_mb": 1024, "som": false}), json!({"id": "caixa-1", "novo_nome": "x"})] {
            assert!(!needs_approval("vm.ajustes", &a).unwrap().0, "{a}");
        }
        for a in [json!({"id": "caixa-1", "usb": "0781:5581"}), json!({"id": "caixa-1", "gpu": "dedicada"}), json!({"id": "caixa-1", "cd": ""})] {
            assert!(needs_approval("vm.ajustes", &a).unwrap().0, "{a}");
        }
        assert!(needs_approval("vm.pastas", &json!({"id": "caixa-1", "acao": "montar"})).unwrap().0, "an action not listed");
        assert!(!needs_approval("vm.pastas", &json!({"id": "caixa-1", "acao": "listar"})).unwrap().0);
        set_ask("ajustes", Ask::Always).unwrap();
        assert!(!needs_approval("vm.pastas", &json!({"id": "caixa-1", "acao": "parar", "etiqueta": "x"})).unwrap().0);
        // opening its network wider asks every time, even when the person said "never" for settings
        set_ask("ajustes", Ask::Never).unwrap();
        assert!(needs_approval("vm.ajustes", &json!({"id": "caixa-1", "rede": "nat"})).unwrap().0, "internet only → home network");
        assert!(needs_approval("vm.ajustes", &json!({"id": "caixa-1", "rede": "casa"})).unwrap().0);
        assert!(needs_approval("vm.ajustes", &json!({"id": "caixa-1", "rede": "wifi"})).unwrap().0);
        assert!(!needs_approval("vm.ajustes", &json!({"id": "caixa-1", "rede": "nenhuma"})).unwrap().0, "closing it is fine");
        assert!(!needs_approval("vm.ajustes", &json!({"id": "caixa-1", "cpus": 2})).unwrap().0);
        sand.network = NetworkMode::None;
        lib.save(&sand).unwrap();
        assert!(needs_approval("vm.ajustes", &json!({"id": "caixa-1", "rede": "internet"})).unwrap().0, "none → internet");
        // a copy with the home network asks every time, even after this program's first copy was approved
        std::env::set_var("KALANGO_CHAMADOR", "/usr/bin/kalangod-agent");
        set_ask("clonar", Ask::FirstTime).unwrap();
        let mut tpl = Machine::new("modelo", "modelo");
        tpl.template = true;
        lib.save(&tpl).unwrap();
        remember("clonar");
        // one of the person's machines that is not a template: every time, even after the first copy
        assert!(needs_approval("vm.clonar", &json!({"id": "minha"})).unwrap().0, "not a template");
        assert!(needs_approval("vm.clonar", &json!({"id": "nao-existe"})).unwrap().0, "unknown");
        assert!(!needs_approval("vm.clonar", &json!({"id": "modelo"})).unwrap().0, "internet only: the first time was enough");
        assert!(!needs_approval("vm.clonar", &json!({"id": "modelo", "rede": "nenhuma"})).unwrap().0);
        for w in ["nat", "casa", "wifi"] {
            assert!(needs_approval("vm.clonar", &json!({"id": "modelo", "rede": w})).unwrap().0, "clonar {w}");
        }
        set_ask("clonar", Ask::Never).unwrap();
        assert!(needs_approval("vm.clonar", &json!({"id": "modelo", "rede": "nat"})).unwrap().0, "even with never");
        assert!(needs_approval("vm.executar", &json!({"id": "minha"})).unwrap().0, "the person's own machine still asks");
        assert!(needs_approval("vm.apagar", &json!({"id": "minha"})).unwrap().0);
        let _ = std::fs::remove_dir_all(&d);
    }
}
