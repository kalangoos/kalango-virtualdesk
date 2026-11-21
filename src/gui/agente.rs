//! "Pedir ao agente" (frames 22–24): the panel where a request becomes steps the person approves one by one, and the
//! library's strip with the suggestions (rules on real numbers) and what the agent did (with Undo).

use super::widgets::*;
use super::{icons, RunState, Ui};
use crate::agent;
use crate::i18n::{tr, trf};
use gtk::prelude::*;
use gtk::{glib, Align};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What one request did, for "Feito pelo agente" (kept in the library folder, `agente-resultados.json`).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct AgentResult {
    pub title: String,
    pub detail: String,
    pub ok: bool,
    /// timeline records that can be undone
    pub undo: Vec<u64>,
    pub output: String,
    pub machine: Option<String>,
    pub when: u64,
}

fn results_path(ui: &Ui) -> std::path::PathBuf {
    ui.lib.root.join("agente-resultados.json")
}

pub fn load_results(lib: &crate::library::Library) -> Vec<AgentResult> {
    std::fs::read_to_string(lib.root.join("agente-resultados.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_results(ui: &Ui) {
    let list: Vec<AgentResult> = ui.agent_results.borrow().iter().take(20).cloned().collect();
    if let Ok(t) = serde_json::to_string_pretty(&list) {
        let _ = std::fs::write(results_path(ui), t);
    }
}

struct Row {
    root: gtk::Box,
    num: gtk::Box,
    chip: gtk::Label,
}

struct Panel {
    root: gtk::Box,
    status: gtk::Label,
    steps: gtk::Box,
    plan: gtk::Box,
    output: gtk::Label,
    output_box: gtk::Box,
    answer: gtk::Label,
    approve: gtk::Button,
    deny: gtk::Button,
    cancel: gtk::Button,
    run: RefCell<Option<agent::Run>>,
    pending: Cell<Option<u64>>,
    /// the step the person just answered: its start comes next and reuses the row
    answered: RefCell<Option<String>>,
    rows: RefCell<Vec<Row>>,
    tools: RefCell<Vec<String>>,
    result: RefCell<AgentResult>,
    done: Cell<bool>,
}

fn set_row(r: &Row, text: &str, tok: &str, number: usize) {
    r.chip.set_text(text);
    for c in ["cor-teal", "cor-accent", "cor-gold", "cor-red", "cor-muted", "cor-blue"] {
        r.chip.remove_css_class(c);
    }
    r.chip.add_css_class(&color_class(tok));
    r.chip.set_visible(!text.is_empty());
    if tok == "gold" || text == tr("running") {
        r.root.add_css_class("agora");
    } else {
        r.root.remove_css_class("agora");
    }
    while let Some(c) = r.num.first_child() {
        r.num.remove(&c);
    }
    r.num.remove_css_class("feito");
    if tok == "teal" {
        r.num.add_css_class("feito");
        let i = icons::icon("check", "teal", 22);
        i.set_hexpand(true);
        r.num.append(&i);
    } else {
        let l = label(&number.to_string(), "ka-passo-numero");
        l.set_hexpand(true);
        r.num.append(&l);
    }
}

fn step_row(n: usize, title: &str, detail: &str) -> Row {
    let root = hbox(12, "ka-passo-agente");
    let num = hbox(0, "ka-passo-num");
    num.set_size_request(22, 22);
    num.set_valign(Align::Center);
    num.set_hexpand(false);
    root.append(&num);
    let v = vbox(2, "");
    v.set_hexpand(true);
    v.append(&line(title, "ka-texto-medio"));
    if !detail.is_empty() {
        let d = line(detail, if detail.starts_with('$') { "ka-mono-fraco" } else { "ka-fraco2" });
        v.append(&d);
    }
    root.append(&v);
    let chip = chip("", "accent");
    chip.set_valign(Align::Center);
    root.append(&chip);
    let r = Row { root, num, chip };
    set_row(&r, "", "accent", n);
    r
}

/// Opens the panel over `parent` (the library's content or a machine's screen).
pub fn open(ui: &Rc<Ui>, parent: &gtk::Overlay, machine: Option<String>, request: Option<String>) {
    // one panel per place
    let mut c = parent.first_child();
    while let Some(w) = c {
        c = w.next_sibling();
        if w.has_css_class("ka-painel-agente") {
            parent.remove_overlay(&w);
        }
    }
    let mname = machine.as_ref().and_then(|id| ui.machine(id)).map(|m| m.name);
    let root = vbox(0, "ka-painel-agente");
    root.set_widget_name("painel-agente");
    root.set_size_request(if machine.is_some() { 480 } else { 448 }, -1);
    root.set_halign(Align::End);
    root.set_valign(Align::Fill);
    if machine.is_none() {
        root.set_margin_top(16);
        root.set_margin_bottom(16);
        root.set_margin_end(16);
    }
    let head = hbox(10, "ka-painel-agente-topo");
    head.append(&icons::icon("spark", "accent", 24));
    let title = match &mname {
        Some(n) => trf("Agent · in the machine {n}", &[("n", n.clone())]),
        None => tr("Ask the agent").to_string(),
    };
    let t = line(&title, "ka-titulo3");
    t.set_hexpand(true);
    head.append(&t);
    let status = chip(tr("ready"), "teal");
    status.set_valign(Align::Center);
    head.append(&status);
    let close = icon_button("close", "muted", tr("Close"), "ka-icone");
    head.append(&close);
    root.append(&head);

    let body = vbox(0, "ka-painel-agente-corpo");
    let sc = gtk::ScrolledWindow::new();
    sc.set_hscrollbar_policy(gtk::PolicyType::Never);
    sc.set_vexpand(true);
    sc.set_child(Some(&body));
    root.append(&sc);

    // the request: a field until it is sent, then the bubble
    let ask = vbox(8, "");
    let intro = para(
        if machine.is_some() {
            tr("Say what this machine needs. Every step that changes something waits for your approval.")
        } else {
            tr("Say what you need. The agent creates, starts and changes the machines for you, and each step asks for your approval.")
        },
        "ka-texto2",
    );
    ask.append(&intro);
    let entry = gtk::Entry::new();
    entry.add_css_class("ka-pedir");
    entry.set_placeholder_text(Some(if machine.is_some() {
        tr("“install git in this machine”")
    } else {
        tr("“create an Alpine machine with 1 GB”")
    }));
    ask.append(&entry);
    let examples = vbox(6, "");
    let ex: Vec<String> = if let Some(n) = &mname {
        vec![tr("Take a snapshot before changing anything").to_string(), trf("Which version of the system is {n} running?", &[("n", n.clone())])]
    } else {
        vec![tr("Take a snapshot of every running machine").to_string(), tr("Which machines are on, and how much memory do they use?").to_string()]
    };
    for e in &ex {
        let b = link(e);
        b.set_halign(Align::Start);
        let en = entry.clone();
        let e2 = e.clone();
        b.connect_clicked(move |_| {
            en.set_text(&e2);
            en.emit_activate();
        });
        examples.append(&b);
    }
    ask.append(&examples);
    body.append(&ask);

    let bubble = hbox(0, "ka-bolha-pedido");
    bubble.set_halign(Align::End);
    bubble.set_margin_start(80);
    let bl = para("", "ka-texto");
    bubble.append(&bl);
    bubble.set_visible(false);
    body.append(&bubble);
    let lead = para(tr("I will do it like this. Nothing happens in the machine without your approval:"), "ka-texto2");
    lead.set_margin_top(14);
    lead.set_visible(false);
    body.append(&lead);
    let plan = vbox(6, "");
    plan.set_margin_top(8);
    body.append(&plan);
    let steps = vbox(8, "");
    steps.set_margin_top(8);
    body.append(&steps);
    let output_box = vbox(0, "ka-saida-agente");
    output_box.set_margin_top(10);
    let output = label("", "ka-mono-fraco");
    output.set_wrap(true);
    output.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    output.set_selectable(true);
    output.set_xalign(0.0);
    output_box.append(&output);
    output_box.set_visible(false);
    body.append(&output_box);
    let answer = para("", "ka-texto");
    answer.set_margin_top(12);
    answer.set_selectable(true);
    answer.set_visible(false);
    body.append(&answer);
    let limits = hbox(10, "ka-limites-agente");
    limits.set_margin_top(14);
    let sh = icons::icon("shield", "muted", 24);
    sh.set_valign(Align::Start);
    limits.append(&sh);
    limits.append(&para(
        if machine.is_some() {
            tr("Commands run through the machine's agent (qemu-guest-agent), one at a time, each with your approval. Actions the system also protects ask on KalangoOS's approval screen. If something goes wrong: go back to the snapshot.")
        } else {
            tr("Limits: the agent only acts on the machines, through kalangod; every change waits for your approval here, and the system may also ask on its approval screen. Everything goes to the timeline, with Undo.")
        },
        "ka-texto2",
    ));
    body.append(&limits);

    let foot = hbox(8, "ka-painel-agente-pe");
    let cancel = button(tr("Cancel"), "secundario");
    foot.append(&cancel);
    foot.append(&spacer());
    let deny = button(tr("Refuse"), "plano");
    let approve = button(tr("Approve the next"), "primario");
    let send = button(tr("Ask"), "primario");
    deny.set_visible(false);
    approve.set_visible(false);
    foot.append(&deny);
    foot.append(&approve);
    foot.append(&send);
    root.append(&foot);
    parent.add_overlay(&root);

    let p = Rc::new(Panel {
        root: root.clone(),
        status,
        steps,
        plan,
        output,
        output_box,
        answer,
        approve: approve.clone(),
        deny: deny.clone(),
        cancel: cancel.clone(),
        run: RefCell::new(None),
        pending: Cell::new(None),
        answered: RefCell::new(None),
        rows: RefCell::new(vec![]),
        tools: RefCell::new(vec![]),
        result: RefCell::new(AgentResult {
            title: String::new(),
            detail: String::new(),
            ok: true,
            undo: vec![],
            output: String::new(),
            machine: machine.clone(),
            when: 0,
        }),
        done: Cell::new(false),
    });
    {
        let (pa, r, p) = (parent.clone(), root.clone(), p.clone());
        close.connect_clicked(move |_| {
            p.run.borrow_mut().take();
            pa.remove_overlay(&r);
        });
    }
    {
        let (pa, r, p) = (parent.clone(), root.clone(), p.clone());
        cancel.connect_clicked(move |_| {
            // stopping the engine stops the request; what is done stays in the timeline
            p.run.borrow_mut().take();
            pa.remove_overlay(&r);
        });
    }
    {
        let p = p.clone();
        approve.connect_clicked(move |_| answer_step(&p, true));
    }
    {
        let p = p.clone();
        deny.connect_clicked(move |_| answer_step(&p, false));
    }
    let go = {
        let (u, p, entry, ask, bubble, bl, lead, send, machine, mname) = (
            ui.clone(),
            p.clone(),
            entry.clone(),
            ask.clone(),
            bubble.clone(),
            bl.clone(),
            lead.clone(),
            send.clone(),
            machine.clone(),
            mname.clone(),
        );
        Rc::new(move || {
            let text = entry.text().trim().to_string();
            if text.is_empty() || p.run.borrow().is_some() {
                return;
            }
            if let Some(why) = agent::unavailable() {
                u.toast(&why, None);
                return;
            }
            let full = agent::request_text(&text, machine.as_deref().zip(mname.as_deref()));
            match agent::start(&full) {
                Ok(run) => {
                    *p.run.borrow_mut() = Some(run);
                    ask.set_visible(false);
                    bl.set_text(&text);
                    bubble.set_visible(true);
                    lead.set_visible(true);
                    send.set_visible(false);
                    p.result.borrow_mut().title = text.clone();
                    set_status(&p, tr("thinking…"), "accent");
                    pump(&u, &p);
                }
                Err(e) => u.toast(&e, None),
            }
        })
    };
    {
        let g = go.clone();
        entry.connect_activate(move |_| g());
    }
    {
        let g = go.clone();
        send.connect_clicked(move |_| g());
    }
    if let Some(r) = request {
        entry.set_text(&r);
        go();
    } else {
        entry.grab_focus();
    }
}

fn set_status(p: &Panel, text: &str, tok: &str) {
    p.status.set_text(text);
    for c in ["cor-teal", "cor-accent", "cor-gold", "cor-red", "cor-muted", "cor-blue"] {
        p.status.remove_css_class(c);
    }
    p.status.add_css_class(&color_class(tok));
}

fn answer_step(p: &Rc<Panel>, yes: bool) {
    let Some(id) = p.pending.take() else { return };
    *p.answered.borrow_mut() = if yes { p.tools.borrow().last().cloned() } else { None };
    if let Some(r) = p.run.borrow_mut().as_mut() {
        r.answer(id, yes);
    }
    p.approve.set_visible(false);
    p.deny.set_visible(false);
    let rows = p.rows.borrow();
    if let Some((i, r)) = rows.iter().enumerate().next_back() {
        if yes {
            set_row(r, tr("running"), "accent", i + 1);
        } else {
            set_row(r, tr("refused"), "muted", i + 1);
        }
    }
    set_status(p, if yes { tr("running") } else { tr("thinking…") }, "accent");
}

/// Reads the engine's events while the request runs.
fn pump(ui: &Rc<Ui>, p: &Rc<Panel>) {
    let (u, p) = (ui.clone(), p.clone());
    glib::timeout_add_local(Duration::from_millis(80), move || loop {
        let ev = match p.run.borrow().as_ref().map(|r| r.events.try_recv()) {
            Some(Ok(v)) => v,
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => return glib::ControlFlow::Continue,
            _ => return glib::ControlFlow::Break,
        };
        handle(&u, &p, &ev);
        if p.done.get() {
            p.run.borrow_mut().take();
            return glib::ControlFlow::Break;
        }
    });
}

fn handle(ui: &Rc<Ui>, p: &Rc<Panel>, ev: &Value) {
    if std::env::var_os("KVD_DEBUG").is_some() {
        eprintln!("agente: {}", ev.to_string().chars().take(200).collect::<String>());
    }
    let s = |k: &str| ev[k].as_str().unwrap_or("").to_string();
    match ev["tipo"].as_str().unwrap_or("") {
        "plano" => {
            while let Some(c) = p.plan.first_child() {
                p.plan.remove(&c);
            }
            let done = ev["feitos"].as_u64().unwrap_or(0) as usize;
            for (i, st) in ev["passos"].as_array().into_iter().flatten().enumerate() {
                let r = step_row(i + 1, st.as_str().unwrap_or(""), "");
                if i < done {
                    set_row(&r, tr("done"), "teal", i + 1);
                }
                p.plan.append(&r.root);
            }
        }
        "ferramenta" => {
            let tool = s("nome");
            if tool == "agente.plano" {
                return;
            }
            if p.answered.borrow_mut().take().as_deref() == Some(tool.as_str()) {
                // the step the person approved: already on screen, running
                let n = p.rows.borrow().len();
                set_status(p, &trf("step {n}", &[("n", n.to_string())]), "accent");
                return;
            }
            let (t, d) = agent::step_words(&tool, &ev["argumentos"]);
            let n = p.rows.borrow().len() + 1;
            let r = step_row(n, &t, &d);
            set_row(&r, tr("running"), "accent", n);
            p.steps.append(&r.root);
            p.rows.borrow_mut().push(r);
            p.tools.borrow_mut().push(tool);
            set_status(p, &trf("step {n}", &[("n", n.to_string())]), "accent");
        }
        "pedido" => {
            // the engine waits: this step needs the person's answer
            let tool = s("nome");
            let (t, d) = agent::step_words(&tool, &ev["argumentos"]);
            let last_is_it = p.tools.borrow().last().is_some_and(|x| *x == tool);
            if !last_is_it {
                let n = p.rows.borrow().len() + 1;
                let r = step_row(n, &t, &d);
                p.steps.append(&r.root);
                p.rows.borrow_mut().push(r);
                p.tools.borrow_mut().push(tool);
            }
            let rows = p.rows.borrow();
            let n = rows.len();
            if let Some(r) = rows.last() {
                set_row(r, tr("waits for you"), "gold", n);
            }
            p.pending.set(ev["id"].as_u64());
            p.approve.set_visible(true);
            p.deny.set_visible(true);
            set_status(p, &trf("step {n} waits for you", &[("n", n.to_string())]), "gold");
        }
        "resultado" => {
            let ok = ev["ok"].as_bool().unwrap_or(false);
            let text = s("texto");
            let rows = p.rows.borrow();
            let n = rows.len();
            if let Some(r) = rows.last() {
                if ok {
                    set_row(r, tr("done"), "teal", n);
                } else {
                    set_row(r, tr("failed"), "red", n);
                }
            }
            let mut res = p.result.borrow_mut();
            if !ok {
                res.ok = false;
                res.output = text.clone();
            }
            if let Some((rec, undo)) = agent::record_of(&text) {
                if undo {
                    res.undo.push(rec);
                }
            }
            let summary = s("resumo");
            // looking around is not what the request did
            let looked = p.tools.borrow().last().is_some_and(|t| matches!(t.as_str(), "vm.listar" | "vm.captura_de_tela"));
            if !summary.is_empty() && !looked {
                if !res.detail.is_empty() {
                    res.detail.push_str(" · ");
                }
                res.detail.push_str(&summary);
            }
            // a command's output, as it came
            if p.tools.borrow().last().is_some_and(|t| t == "vm.executar") {
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    let out = format!("{}{}", v["saida"].as_str().unwrap_or(""), v["erros"].as_str().unwrap_or(""));
                    let tail: Vec<&str> = out.lines().rev().take(14).collect();
                    p.output.set_text(&tail.into_iter().rev().collect::<Vec<_>>().join("\n"));
                    p.output_box.set_visible(!out.trim().is_empty());
                    res.output = out;
                }
            } else if !ok {
                p.output.set_text(&text);
                p.output_box.set_visible(true);
            }
            drop(res);
            // the library and the windows show what changed
            *ui.machines.borrow_mut() = ui.lib.list();
            ui.changed(super::Change::Machines);
        }
        "resposta" => {
            p.answer.set_text(&agent::plain(&s("texto")));
            p.answer.set_visible(true);
        }
        "duvida" => {
            let opts: Vec<String> = ev["opcoes"].as_array().into_iter().flatten().filter_map(|o| o.as_str().map(str::to_string)).collect();
            p.answer.set_text(&format!("{}\n· {}", s("pergunta"), opts.join("\n· ")));
            p.answer.set_visible(true);
        }
        "parado" | "bloqueio" | "erro" | "sem_rede" => {
            let why = [s("motivo"), s("texto"), s("alvo"), s("url")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
            p.answer.set_text(&trf("The agent stopped: {w}", &[("w", why.clone())]));
            p.answer.set_visible(true);
            let mut res = p.result.borrow_mut();
            res.ok = false;
            res.output = why;
        }
        "fim" | "saiu" => finish(ui, p),
        _ => {}
    }
}

fn finish(ui: &Rc<Ui>, p: &Rc<Panel>) {
    if p.done.replace(true) {
        return;
    }
    p.approve.set_visible(false);
    p.deny.set_visible(false);
    p.cancel.set_label(tr("Close"));
    let mut res = p.result.borrow().clone();
    let steps = p.rows.borrow().len();
    set_status(p, if res.ok { tr("finished") } else { tr("stopped") }, if res.ok { "teal" } else { "red" });
    if steps > 0 {
        res.when = crate::model::now();
        if res.detail.is_empty() {
            res.detail = steps_label(steps);
        }
        ui.agent_results.borrow_mut().insert(0, res);
        save_results(ui);
    }
    let _ = &p.root;
}

// ---------------------------------------------------------------- the library's strip (frame 24)

/// Machines with updates waiting inside (from their guest agent): id → (count, when measured).
type Updates = Arc<Mutex<HashMap<String, (u64, u64)>>>;

const UPDATES_SCRIPT: &str = "if command -v apt >/dev/null 2>&1; then apt list --upgradable 2>/dev/null | grep -c upgradable; \
elif command -v dnf >/dev/null 2>&1; then dnf -q check-update 2>/dev/null | grep -c '^[A-Za-z0-9]'; \
elif command -v apk >/dev/null 2>&1; then apk -q version -l '<' 2>/dev/null | wc -l; \
elif command -v pacman >/dev/null 2>&1; then pacman -Qu 2>/dev/null | wc -l; else echo 0; fi";

/// A suggestion from the rules: (key, glyph, token, title, text, action).
pub struct Suggestion {
    pub key: String,
    pub glyph: &'static str,
    pub token: &'static str,
    pub title: String,
    pub text: String,
    pub action: String,
    pub machine: String,
    pub kind: &'static str,
}

/// The rules (pure, tested): updates waiting inside a running machine; a machine not started for three weeks.
pub fn rules(
    machines: &[crate::model::Machine],
    running: &[String],
    updates: &HashMap<String, (u64, u64)>,
    sizes: &HashMap<String, u64>,
    now: u64,
) -> Vec<Suggestion> {
    let mut out = vec![];
    for m in machines {
        if running.contains(&m.id) {
            if let Some((n, _)) = updates.get(&m.id).filter(|(n, _)| *n >= 5) {
                out.push(Suggestion {
                    key: format!("atualizar:{}:{}", m.id, n),
                    glyph: "snapshot",
                    token: "gold",
                    title: trf("{m} has {n} updates waiting", &[("m", m.name.clone()), ("n", n.to_string())]),
                    text: tr("Take a snapshot “Before the update” now? If something breaks, it goes back in seconds.").into(),
                    action: tr("Take snapshot").into(),
                    machine: m.id.clone(),
                    kind: "snapshot",
                });
            }
            continue;
        }
        let last = m.last_run.unwrap_or(m.created);
        let days = now.saturating_sub(last) / 86_400;
        if days >= 21 {
            let size = sizes.get(&m.id).copied().unwrap_or(0);
            out.push(Suggestion {
                key: format!("parada:{}", m.id),
                glyph: "disk",
                token: "blue",
                title: trf(
                    "{m} has not started for {w} weeks and takes {s}",
                    &[("m", m.name.clone()), ("w", (days / 7).to_string()), ("s", crate::model::bytes_label(size))],
                ),
                text: tr("Keep it, or save a copy elsewhere and delete it here?").into(),
                action: tr("See options").into(),
                machine: m.id.clone(),
                kind: "parada",
            });
        }
    }
    out
}

pub fn strip(ui: &Rc<Ui>) -> gtk::Box {
    let col = vbox(10, "");
    let updates: Updates = Arc::new(Mutex::new(HashMap::new()));
    let dismissed: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(vec![]));
    let shown = Rc::new(RefCell::new(String::new()));
    let tick = Rc::new(Cell::new(0u64));
    let rebuild = {
        let (u, col, updates, dismissed, shown) = (ui.clone(), col.clone(), updates.clone(), dismissed.clone(), shown.clone());
        Rc::new(move || {
            let machines = u.machines.borrow().clone();
            let running: Vec<String> = machines.iter().filter(|m| u.state(&m.id) != RunState::Off).map(|m| m.id.clone()).collect();
            let sizes: HashMap<String, u64> = machines.iter().map(|m| (m.id.clone(), u.lib.used_bytes(&m.id))).collect();
            let ups = updates.lock().map(|g| g.clone()).unwrap_or_default();
            let sugs: Vec<Suggestion> =
                rules(&machines, &running, &ups, &sizes, crate::model::now()).into_iter().filter(|s| !dismissed.borrow().contains(&s.key)).collect();
            let results = u.agent_results.borrow().clone();
            let sig = format!(
                "{:?}|{:?}",
                sugs.iter().map(|s| &s.key).collect::<Vec<_>>(),
                results.iter().map(|r| (r.when, r.undo.len())).collect::<Vec<_>>()
            );
            if *shown.borrow() == sig {
                return;
            }
            *shown.borrow_mut() = sig;
            while let Some(c) = col.first_child() {
                col.remove(&c);
            }
            for s in sugs {
                let k = hbox(12, "ka-sugestao");
                k.add_css_class(&format!("tom-{}", s.token));
                let t = hbox(0, "ka-sugestao-icone");
                let i = icons::icon(s.glyph, s.token, 24);
                i.set_hexpand(true);
                t.append(&i);
                t.set_valign(Align::Center);
                t.set_hexpand(false);
                k.append(&t);
                let v = vbox(2, "");
                v.set_hexpand(true);
                v.append(&line(&s.title, "ka-titulo-app"));
                v.append(&line(&s.text, "ka-fraco"));
                k.append(&v);
                let later = button(tr("Not now"), "plano");
                let act = button(&s.action, "primario");
                k.append(&later);
                k.append(&act);
                {
                    let (d, key, sh) = (dismissed.clone(), s.key.clone(), shown.clone());
                    let kk = k.clone();
                    later.connect_clicked(move |_| {
                        d.borrow_mut().push(key.clone());
                        sh.borrow_mut().clear();
                        kk.set_visible(false);
                    });
                }
                {
                    let (u2, id, kind, d, key) = (u.clone(), s.machine.clone(), s.kind, dismissed.clone(), s.key.clone());
                    let kk = k.clone();
                    act.connect_clicked(move |_| {
                        match kind {
                            "snapshot" => u2.snapshot(&id, tr("Before the update")),
                            _ => {
                                *u2.selected.borrow_mut() = Some(id.clone());
                                u2.changed(super::Change::Selection);
                            }
                        }
                        d.borrow_mut().push(key.clone());
                        kk.set_visible(false);
                    });
                }
                col.append(&k);
            }
            if !results.is_empty() {
                let c = caps(tr("Done by the agent"));
                c.set_margin_top(8);
                col.append(&c);
            }
            for (i, r) in results.iter().take(3).enumerate() {
                let k = hbox(12, "ka-resultado-agente");
                let tok = if r.ok { "teal" } else { "red" };
                let t = hbox(0, "ka-resultado-icone");
                t.add_css_class(&color_class(tok));
                let ic = icons::icon(if r.ok { "check" } else { "alert" }, tok, 24);
                ic.set_hexpand(true);
                t.append(&ic);
                t.set_valign(Align::Center);
                t.set_hexpand(false);
                k.append(&t);
                let v = vbox(2, "");
                v.set_hexpand(true);
                v.append(&line(&r.title, "ka-texto-forte"));
                v.append(&line(&format!("{} · {}", r.detail, super::library_page::ago(r.when)), "ka-fraco"));
                k.append(&v);
                let (text, what) = if r.ok && !r.undo.is_empty() {
                    (tr("Undo"), "desfazer")
                } else if !r.output.is_empty() {
                    (tr("See the output"), "saida")
                } else if r.machine.is_some() {
                    (tr("Open"), "abrir")
                } else {
                    ("", "")
                };
                if !text.is_empty() {
                    let b = button(text, "secundario");
                    b.set_valign(Align::Center);
                    let (u2, r2) = (u.clone(), r.clone());
                    b.connect_clicked(move |b| match what {
                        "desfazer" => {
                            b.set_sensitive(false);
                            let recs = r2.undo.clone();
                            let (u3, b2) = (u2.clone(), b.clone());
                            u2.toast(tr("Undoing… kalangod asks for your approval on the system's screen."), None);
                            background(
                                move || agent::undo(&recs),
                                move |res: Result<Vec<String>, String>| {
                                    b2.set_sensitive(true);
                                    match res {
                                        Ok(done) => {
                                            if let Some(x) = u3.agent_results.borrow_mut().get_mut(i) {
                                                x.undo.clear();
                                                x.detail = format!("{} · {}", tr("undone"), done.join(" · "));
                                            }
                                            save_results(&u3);
                                            *u3.machines.borrow_mut() = u3.lib.list();
                                            u3.changed(super::Change::Machines);
                                            u3.toast(tr("Undone."), None);
                                        }
                                        Err(e) => u3.toast(&e, None),
                                    }
                                },
                            );
                        }
                        "saida" => super::states::dialog(
                            &u2,
                            tr("The agent's output"),
                            &r2.output.chars().take(3000).collect::<String>(),
                            tr("Close"),
                            tr("OK"),
                            false,
                            |_| {},
                        ),
                        _ => {
                            if let Some(id) = &r2.machine {
                                super::vmwin::open(&u2, id);
                            }
                        }
                    });
                    k.append(&b);
                }
                col.append(&k);
            }
        })
    };
    rebuild();
    {
        let (u, updates) = (ui.clone(), updates.clone());
        let rb = rebuild.clone();
        let tick = tick.clone();
        glib::timeout_add_local(Duration::from_secs(2), move || {
            // updates inside the running machines: every ten minutes
            let t = tick.get();
            tick.set(t + 1);
            if t.is_multiple_of(300) {
                let ids: Vec<String> = u.machines.borrow().iter().filter(|m| u.state(&m.id) == RunState::Running).map(|m| m.id.clone()).collect();
                let (lib, up) = (u.lib.clone(), updates.clone());
                std::thread::spawn(move || {
                    for id in ids {
                        let Ok(mut g) = crate::qmp::GuestAgent::connect(&crate::qemu::run_paths(&lib, &id).qga, Duration::from_secs(3)) else {
                            continue;
                        };
                        if let Ok((_, out, _)) = g.run("/bin/sh", &["-c", UPDATES_SCRIPT], Duration::from_secs(60)) {
                            let n = out.trim().lines().last().and_then(|l| l.trim().parse().ok()).unwrap_or(0);
                            if let Ok(mut m) = up.lock() {
                                m.insert(id, (n, crate::model::now()));
                            }
                        }
                    }
                });
            }
            rb();
            glib::ControlFlow::Continue
        });
    }
    col
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Machine;

    #[test]
    fn suggestions_follow_the_numbers() {
        let now = 100 * 86_400;
        let mut a = Machine::new("a", "A");
        a.last_run = Some(now - 30 * 86_400);
        let mut b = Machine::new("b", "B");
        b.last_run = Some(now - 86_400);
        let c = Machine::new("c", "C");
        let ups: HashMap<String, (u64, u64)> = [("c".to_string(), (12, now)), ("b".to_string(), (2, now))].into();
        let s = rules(&[a, b, c], &["c".into()], &ups, &HashMap::new(), now);
        let kinds: Vec<_> = s.iter().map(|s| (s.machine.as_str(), s.kind)).collect();
        assert_eq!(kinds, vec![("a", "parada"), ("c", "snapshot")]);
    }
}

/// "1 step", "3 steps".
pub fn steps_label(n: usize) -> String {
    if n == 1 {
        tr("1 step").to_string()
    } else {
        trf("{n} steps", &[("n", n.to_string())])
    }
}

#[cfg(test)]
mod plural_tests {
    #[test]
    fn one_step_is_singular() {
        // (tests read the English source; the catalog gives the Portuguese)
        assert_eq!(super::steps_label(1), "1 step");
        assert_eq!(super::steps_label(3), "3 steps");
        assert_eq!(crate::i18n::catalog(Some("pt_BR"))["1 step"], "1 passo");
    }
}
