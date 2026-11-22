//! Scripted runs through the real interface, for testing (`KALANGO_VIRTUALDESK_ROTEIRO=<file>`): each line finds a
//! button by its label or tooltip in the app's windows and activates it, exactly as a click would, waits for the
//! machine's state, types into the machine's screen, and saves pictures of the windows. Lines:
//!
//! ```text
//! pagina maquinas            # shows a page
//! ajustes-de <id> network    # a machine's settings at a section (cpu, folder, network…)
//! clicar Ligar               # the first visible button labelled (or with the tooltip) "Ligar"
//! clicar-em <id> Ligar       # the same, inside the card of machine <id>
//! esperar 2000               # milliseconds
//! esperar-estado <id> Running|Paused|Off   # up to 120 s
//! teclar <id> texto\n        # typed into the machine's screen (US keys)
//! capturar nome              # nome-main.png and nome-vm-<id>.png next to the script
//! sair
//! ```
//! Every step is printed to stderr with "roteiro:"; a step that cannot be done ends the run with an error.

use super::{RunState, Ui};
use gtk::glib;
use gtk::prelude::*;
use std::path::PathBuf;
use std::rc::Rc;

fn windows(ui: &Ui) -> Vec<gtk::Window> {
    // the machines' windows first: a toolbar button wins over a card's button with the same tooltip
    let mut v: Vec<gtk::Window> = ui.vm_windows.borrow().values().cloned().collect();
    v.push(ui.window.clone().upcast());
    v
}

fn texts(w: &gtk::Widget) -> Vec<String> {
    let mut out = vec![];
    if let Some(t) = w.tooltip_text() {
        out.push(t.to_string());
    }
    fn walk(w: &gtk::Widget, out: &mut Vec<String>) {
        // a menu button's popover holds other buttons: they are not its words
        if w.is::<gtk::Popover>() {
            return;
        }
        if let Some(l) = w.downcast_ref::<gtk::Label>() {
            out.push(l.text().to_string());
        }
        let mut c = w.first_child();
        while let Some(x) = c {
            walk(&x, out);
            c = x.next_sibling();
        }
    }
    walk(w, &mut out);
    out
}

fn find_button(root: &gtk::Widget, text: &str) -> Option<gtk::Widget> {
    find_button_in(root, text, false)
}

/// `popover`: inside an open popover (its surface may map a frame later than the button that opened it).
fn find_button_in(root: &gtk::Widget, text: &str, popover: bool) -> Option<gtk::Widget> {
    if (root.is::<gtk::Button>() || root.is::<gtk::MenuButton>() || root.is::<gtk::Switch>())
        && (root.is_drawable() || popover)
        && texts(root).iter().any(|t| t == text)
    {
        return Some(root.clone());
    }
    let mut c = root.first_child();
    while let Some(x) = c {
        // a menu's popover counts even before its surface shows (an X server without a window manager never maps it)
        if x.is_visible() || popover || x.is::<gtk::Popover>() {
            if let Some(f) = find_button_in(&x, text, popover || x.is::<gtk::Popover>()) {
                return Some(f);
            }
        }
        c = x.next_sibling();
    }
    None
}

fn find_named(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    let mut c = root.first_child();
    while let Some(x) = c {
        if let Some(f) = find_named(&x, name) {
            return Some(f);
        }
        c = x.next_sibling();
    }
    None
}

fn activate(w: &gtk::Widget) {
    if let Some(b) = w.downcast_ref::<gtk::Button>() {
        b.emit_clicked();
    } else if let Some(m) = w.downcast_ref::<gtk::MenuButton>() {
        m.popup();
    } else if let Some(s) = w.downcast_ref::<gtk::Switch>() {
        s.set_active(!s.is_active());
    }
}

pub fn run(ui: &Rc<Ui>, file: PathBuf) {
    let lines: Vec<String> = std::fs::read_to_string(&file)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let dir = file.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let ui = ui.clone();
    glib::spawn_future_local(async move {
        glib::timeout_future(std::time::Duration::from_millis(800)).await;
        for l in lines {
            eprintln!("roteiro: {l}");
            let (cmd, rest) = l.split_once(' ').unwrap_or((l.as_str(), ""));
            let ok = match cmd {
                "pagina" => {
                    ui.go(rest);
                    true
                }
                // a machine's settings at a section (its glyph: cpu, folder, network…), as its card's menu opens them
                "ajustes-de" => {
                    let (id, section) = rest.split_once(' ').unwrap_or((rest, "cpu"));
                    let ok = ui.machine(id).is_some();
                    if ok {
                        super::settings::open_section(&ui, id, section);
                    }
                    ok
                }
                "clicar" | "clicar-em" | "clicar-principal" => {
                    let (scope, text) =
                        if cmd == "clicar-em" { rest.split_once(' ').map(|(a, b)| (Some(a), b)).unwrap_or((None, rest)) } else { (None, rest) };
                    let mut found = None;
                    for _ in 0..20 {
                        let ws = if cmd == "clicar-principal" { vec![ui.window.clone().upcast()] } else { windows(&ui) };
                        for w in ws {
                            let root: gtk::Widget = match scope {
                                Some(id) => match find_named(w.upcast_ref(), id) {
                                    Some(r) => r,
                                    None => continue,
                                },
                                None => w.clone().upcast(),
                            };
                            if let Some(b) = find_button(&root, text) {
                                found = Some(b);
                                break;
                            }
                        }
                        if found.is_some() {
                            break;
                        }
                        glib::timeout_future(std::time::Duration::from_millis(250)).await;
                    }
                    match found {
                        Some(b) => {
                            eprintln!("roteiro:   → {} {:?}", b.type_().name(), texts(&b));
                            activate(&b);
                            true
                        }
                        None => {
                            if std::env::var_os("KVD_DEBUG").is_some() {
                                fn dump(w: &gtk::Widget, d: usize) {
                                    if d > 40 {
                                        return;
                                    }
                                    if w.is::<gtk::MenuButton>() || w.is::<gtk::Popover>() || d < 2 {
                                        eprintln!("{}{} vis={} {:?}", " ".repeat(d), w.type_().name(), w.is_visible(), texts(w));
                                    }
                                    let mut c = w.first_child();
                                    while let Some(x) = c {
                                        dump(&x, d + 1);
                                        c = x.next_sibling();
                                    }
                                }
                                for w in windows(&ui) {
                                    dump(w.upcast_ref(), 0);
                                }
                            }
                            false
                        }
                    }
                }
                // types a request into the agent's open panel and sends it
                "escrever-agente" => {
                    fn find_entry(w: &gtk::Widget, inside: bool) -> Option<gtk::Entry> {
                        // a finished panel hides its field (one request per panel): a hidden one does not count, so
                        // the next request goes through "Buscar ou pedir" and opens a new panel, as a person's would
                        if !w.is_visible() {
                            return None;
                        }
                        let inside = inside || w.has_css_class("ka-painel-agente");
                        if inside {
                            if let Some(e) = w.downcast_ref::<gtk::Entry>() {
                                return Some(e.clone());
                            }
                        }
                        let mut c = w.first_child();
                        while let Some(x) = c {
                            if let Some(e) = find_entry(&x, inside) {
                                return Some(e);
                            }
                            c = x.next_sibling();
                        }
                        None
                    }
                    // no panel open: the library's "Buscar ou pedir" field
                    match windows(&ui).iter().find_map(|w| find_entry(w.upcast_ref(), false)).or_else(|| Some(ui.search.clone())) {
                        Some(e) => {
                            e.set_text(rest);
                            e.emit_activate();
                            true
                        }
                        None => false,
                    }
                }
                // approves every step the agent asks for, until a text shows: `aprovar-ate 300 terminou`
                "aprovar-ate" => {
                    let (secs, want) = rest.split_once(' ').unwrap_or(("120", rest));
                    let mut ok = false;
                    for _ in 0..secs.parse::<u64>().unwrap_or(120) * 4 {
                        if windows(&ui).iter().any(|w| texts(w.upcast_ref()).iter().any(|t| t.contains(want))) {
                            ok = true;
                            break;
                        }
                        let label = crate::i18n::tr("Approve the next");
                        if let Some(b) = windows(&ui)
                            .iter()
                            .find_map(|w| find_button_in(w.upcast_ref(), label, false))
                            .and_then(|b| b.downcast::<gtk::Button>().ok())
                        {
                            if b.is_visible() && b.is_sensitive() {
                                eprintln!("roteiro:   aprova um passo");
                                b.emit_clicked();
                            }
                        }
                        glib::timeout_future(std::time::Duration::from_millis(250)).await;
                    }
                    ok
                }
                // waits (up to N seconds) until some window shows a text: `esperar-texto 120 espera você`
                "esperar-texto" => {
                    let (secs, want) = rest.split_once(' ').unwrap_or(("60", rest));
                    let mut ok = false;
                    for _ in 0..secs.parse::<u64>().unwrap_or(60) * 4 {
                        if windows(&ui).iter().any(|w| texts(w.upcast_ref()).iter().any(|t| t.contains(want))) {
                            ok = true;
                            break;
                        }
                        glib::timeout_future(std::time::Duration::from_millis(250)).await;
                    }
                    ok
                }
                "esperar" => {
                    glib::timeout_future(std::time::Duration::from_millis(rest.parse().unwrap_or(1000))).await;
                    true
                }
                "esperar-estado" => {
                    let (id, want) = rest.split_once(' ').unwrap_or((rest, "Running"));
                    let mut ok = false;
                    for _ in 0..240 {
                        let st = ui.state(id);
                        if format!("{st:?}") == want {
                            ok = true;
                            break;
                        }
                        let _ = RunState::Off;
                        glib::timeout_future(std::time::Duration::from_millis(500)).await;
                    }
                    ok
                }
                "teclar" => {
                    let (id, text) = rest.split_once(' ').unwrap_or((rest, ""));
                    let text = text.replace("\\n", "\n");
                    let sender = super::vmwin::sender(&ui, id);
                    match sender {
                        Some(s) => {
                            for c in text.chars() {
                                let (sym, ev, shift) = crate::selftest::ascii_key(c);
                                if shift {
                                    s.key(0xffe1, 42, true);
                                }
                                s.key(sym, ev, true);
                                s.key(sym, ev, false);
                                if shift {
                                    s.key(0xffe1, 42, false);
                                }
                                glib::timeout_future(std::time::Duration::from_millis(20)).await;
                            }
                            true
                        }
                        None => false,
                    }
                }
                "capturar" => {
                    super::capture_later(ui.window.upcast_ref(), dir.join(format!("{rest}-main.png")).display().to_string(), None);
                    for (id, w) in ui.vm_windows.borrow().iter() {
                        super::capture_later(w, dir.join(format!("{rest}-vm-{id}.png")).display().to_string(), None);
                    }
                    glib::timeout_future(std::time::Duration::from_millis(1200)).await;
                    true
                }
                "fechar-popovers" => {
                    fn walk(w: &gtk::Widget) {
                        if let Some(m) = w.downcast_ref::<gtk::MenuButton>() {
                            m.popdown();
                        }
                        let mut c = w.first_child();
                        while let Some(x) = c {
                            walk(&x);
                            c = x.next_sibling();
                        }
                    }
                    for w in windows(&ui) {
                        walk(w.upcast_ref());
                    }
                    true
                }
                "sair" => {
                    let ws: Vec<gtk::Window> = ui.vm_windows.borrow().values().cloned().collect();
                    for w in ws {
                        w.close();
                    }
                    ui.app.quit();
                    true
                }
                _ => false,
            };
            if !ok {
                eprintln!("roteiro: FALHOU em “{l}”");
                return;
            }
        }
        eprintln!("roteiro: fim");
    });
}
