//! Apps das máquinas (frame 30 "Apps das máquinas (redesenho)"): what each machine has, grouped by machine, with the
//! programs' own icons (read from the guest's .desktop files and icon theme), used-lately first, search across every
//! machine, pin to the dock, and clear empty states. Clicking an app opens it as a window of this desktop through
//! the integrated mode (else inside the machine), starting or continuing the machine first.

use super::widgets::*;
use super::{icons, Change, RunState, Ui};
use crate::i18n::{tr, trf};
use crate::model::GuestApp;
use gtk::prelude::*;
use gtk::{glib, Align};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

/// The launchers live in the person's applications folder (the dock shows pinned launchers from there).
fn launcher_dir() -> PathBuf {
    glib::user_data_dir().join("applications")
}

pub fn launcher_path(machine: &str, app: &str) -> PathBuf {
    let safe: String = app.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    launcher_dir().join(format!("os.kalango.VirtualDesk.{machine}.{safe}.desktop"))
}

/// The launcher's text (pure, tested).
pub fn launcher_text(exe: &str, machine_id: &str, machine_name: &str, app: &GuestApp) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName={} ({})\nComment={}\nExec={} --abrir-app {} {}\nIcon=os.kalango.VirtualDesk\nTerminal=false\nCategories=Utility;\nX-Kalango-Maquina={}\n",
        app.name,
        machine_name,
        trf("In the machine {n}", &[("n", machine_name.to_string())]),
        exe,
        machine_id,
        app.id,
        machine_id
    )
}

pub fn pin(ui: &Rc<Ui>, id: &str, app: &GuestApp, on: bool) -> Result<(), String> {
    let path = launcher_path(id, &app.id);
    if on {
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "kalango-virtualdesk".into());
        let name = ui.machine(id).map(|m| m.name).unwrap_or_default();
        std::fs::create_dir_all(launcher_dir()).map_err(|e| e.to_string())?;
        std::fs::write(&path, launcher_text(&exe, id, &name, app)).map_err(|e| e.to_string())?;
    } else {
        let _ = std::fs::remove_file(&path);
    }
    if let Some(mut m) = ui.machine(id) {
        m.apps.retain(|a| a.id != app.id);
        if on {
            let mut a = app.clone();
            a.pinned = true;
            m.apps.push(a);
        }
        ui.lib.save(&m)?;
        *ui.machines.borrow_mut() = ui.lib.list();
    }
    Ok(())
}

/// From a launcher: start the machine if it is off, wait for its agent, open the program, show the window.
pub fn launch(ui: &Rc<Ui>, id: &str, app_id: &str) {
    if ui.machine(id).is_none() {
        ui.toast(tr("That machine no longer exists."), None);
        return;
    }
    match ui.state(id) {
        RunState::Off => ui.start(id, false),
        RunState::Paused => ui.resume(id),
        _ => {}
    }
    let windows = ui.machine(id).is_some_and(|m| m.os.to_lowercase().contains("windows"));
    let (lib, idc) = (ui.lib.clone(), id.to_string());
    let u = ui.clone();
    background(
        move || -> Result<Option<crate::integrated::GuestSide>, String> {
            // the agent comes up with the guest's system
            for _ in 0..120 {
                if crate::guest::available(&lib, &idc) {
                    // as a window of this desktop when the integrated mode can work; else inside the machine
                    if crate::integrated::unavailable(&lib, &idc, windows).is_none() {
                        if let Ok(g) = crate::integrated::guest_side(&lib, &idc) {
                            if g.waypipe && g.vsock {
                                return Ok(Some(g));
                            }
                        }
                    }
                    return Ok(None);
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            Err(tr("The machine's guest agent did not answer (is qemu-guest-agent installed in it?).").to_string())
        },
        {
            let (id, app) = (id.to_string(), app_id.to_string());
            move |r: Result<Option<crate::integrated::GuestSide>, String>| match r {
                Ok(Some(g)) => {
                    super::integrado::enter(&u, &id, &g.user);
                    super::integrado::open_app(&u, &id, &app);
                }
                Ok(None) => {
                    let (lib, id2, app2, u2) = (u.lib.clone(), id.clone(), app.clone(), u.clone());
                    background(
                        move || crate::guest::launch_app(&lib, &id2, &app2),
                        move |r: Result<(), String>| match r {
                            Ok(()) => super::vmwin::open(&u2, &id),
                            Err(e) => u2.toast(&e, None),
                        },
                    );
                }
                Err(e) => u.toast(&e, None),
            }
        },
    );
}

/// The apps a machine had the last time its agent answered (with icons and when each was used from here), kept in
/// its folder so they show while it is paused or off.
pub fn known_apps(lib: &crate::library::Library, id: &str) -> Vec<GuestApp> {
    std::fs::read_to_string(lib.dir(id).join("apps.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_known(lib: &crate::library::Library, id: &str, apps: &[GuestApp]) {
    if let Ok(t) = serde_json::to_string_pretty(apps) {
        let _ = std::fs::write(lib.dir(id).join("apps.json"), t);
    }
}

/// The guest's list, merged with what was known (the use times stay).
fn merge(fresh: Vec<GuestApp>, known: &[GuestApp]) -> Vec<GuestApp> {
    fresh
        .into_iter()
        .map(|mut a| {
            if let Some(k) = known.iter().find(|k| k.id == a.id) {
                a.last_used = k.last_used;
            }
            a
        })
        .collect()
}

fn mark_used(lib: &crate::library::Library, id: &str, app: &str) {
    let mut k = known_apps(lib, id);
    if let Some(a) = k.iter_mut().find(|a| a.id == app) {
        a.last_used = Some(crate::model::now());
        save_known(lib, id, &k);
    }
}

fn icons_dir(lib: &crate::library::Library, id: &str) -> PathBuf {
    lib.dir(id).join("icones")
}

/// The app's own icon (copied from the machine), or its first letter on a tile of the machine's colour.
fn app_icon(ui: &Ui, id: &str, a: &GuestApp, size: i32) -> gtk::Widget {
    let dir = icons_dir(&ui.lib, id);
    for ext in ["png", "svg"] {
        let f = dir.join(format!("{}.{ext}", a.id));
        if f.exists() {
            let img = gtk::Image::from_file(&f);
            img.set_pixel_size(size);
            img.set_size_request(size, size);
            img.set_halign(Align::Start);
            return img.upcast();
        }
    }
    let t = letter_tile(&a.name.chars().next().unwrap_or('?').to_uppercase().to_string(), machine_color(ui, id), size);
    t.set_halign(Align::Start);
    t.upcast()
}

struct Page {
    recent: gtk::FlowBox,
    recent_title: gtk::Label,
    machines: gtk::Box,
    search: gtk::Entry,
    /// the apps read from each running machine in this visit
    loaded: RefCell<std::collections::HashMap<String, Vec<GuestApp>>>,
}

pub fn page(ui: &Rc<Ui>) -> gtk::Widget {
    let col = vbox(0, "ka-pagina");
    let h = hbox(16, "");
    let t = vbox(4, "");
    t.set_hexpand(true);
    t.append(&label(tr("Apps of the machines"), "ka-titulo"));
    t.append(&para(tr("Click an app and it opens as a KalangoOS window, next to yours; the machine starts by itself if it is off."), "ka-fraco"));
    h.append(&t);
    let search = gtk::Entry::new();
    search.add_css_class("ka-pedir");
    search.set_placeholder_text(Some(tr("Search every machine")));
    search.set_primary_icon_paintable(icons::texture("search", "muted", 24).as_ref());
    search.set_size_request(300, -1);
    search.set_valign(Align::Start);
    h.append(&search);
    col.append(&h);
    let recent_title = caps(tr("Used lately"));
    recent_title.set_margin_top(20);
    col.append(&recent_title);
    let recent = gtk::FlowBox::new();
    recent.set_selection_mode(gtk::SelectionMode::None);
    recent.set_homogeneous(true);
    recent.set_min_children_per_line(1);
    recent.set_max_children_per_line(4);
    recent.set_column_spacing(16);
    recent.set_row_spacing(16);
    recent.set_margin_top(10);
    col.append(&recent);
    let machines = vbox(16, "");
    machines.set_margin_top(20);
    col.append(&machines);
    let p = Rc::new(Page { recent, recent_title, machines, search: search.clone(), loaded: RefCell::new(Default::default()) });
    {
        let (u, p2) = (ui.clone(), p.clone());
        search.connect_changed(move |_| fill(&u, &p2));
    }
    {
        let p2 = p.clone();
        ui.on_page(move |u, page| {
            if page == "apps" {
                reload(u, &p2);
            }
        });
        let p3 = p.clone();
        let last: Rc<RefCell<String>> = Rc::default();
        ui.on_change(move |u, c| {
            if u.page() != "apps" {
                return;
            }
            // a machine started, stopped, or its agent came up: read again
            let key: String = u
                .machines
                .borrow()
                .iter()
                .map(|m| format!("{}{:?}{}", m.id, u.state(&m.id), u.live.borrow().get(&m.id).is_some_and(|l| l.agent)))
                .collect();
            if c == Change::Machines || *last.borrow() != key {
                *last.borrow_mut() = key;
                reload(u, &p3);
            }
        });
    }
    let sc = gtk::ScrolledWindow::new();
    sc.set_hscrollbar_policy(gtk::PolicyType::Never);
    sc.set_child(Some(&col));
    sc.upcast()
}

/// Reads the apps of every running machine with an agent (and their icons), then draws.
fn reload(ui: &Rc<Ui>, p: &Rc<Page>) {
    fill(ui, p);
    for m in ui.machines.borrow().iter() {
        let agent = ui.live.borrow().get(&m.id).is_some_and(|l| l.agent);
        if ui.state(&m.id) != RunState::Running || !agent {
            continue;
        }
        let (lib, id, u, p2) = (ui.lib.clone(), m.id.clone(), ui.clone(), p.clone());
        background(
            move || {
                let fresh = crate::guest::list_apps(&lib, &id).ok()?;
                let list = merge(fresh, &known_apps(&lib, &id));
                save_known(&lib, &id, &list);
                let dir = icons_dir(&lib, &id);
                for a in &list {
                    let _ = crate::guest::fetch_icon(&lib, &id, a, &dir);
                }
                Some((id, list))
            },
            move |r| {
                if let Some((id, list)) = r {
                    p2.loaded.borrow_mut().insert(id, list);
                    fill(&u, &p2);
                }
            },
        );
    }
}

fn tile(ui: &Rc<Ui>, p: &Rc<Page>, m: &crate::model::Machine, a: &GuestApp, dim: bool, wide: bool) -> gtk::Widget {
    let pinned = m.apps.iter().any(|x| x.id == a.id);
    let b = gtk::Button::new();
    b.add_css_class(if wide { "ka-app-recente" } else { "ka-app-bloco" });
    if pinned {
        b.add_css_class("fixado");
    }
    if dim {
        b.add_css_class("esmaecido");
    }
    b.set_tooltip_text(Some(&trf("Open {a} as a window of this desktop", &[("a", a.name.clone())])));
    let used = match a.last_used {
        Some(t) => super::library_page::ago(t),
        None => tr("never opened from here").to_string(),
    };
    let ov = gtk::Overlay::new();
    if wide {
        let r = hbox(12, "");
        r.append(&app_icon(ui, &m.id, a, 48));
        let v = vbox(4, "");
        v.set_valign(Align::Center);
        v.set_hexpand(true);
        v.append(&line(&a.name, "ka-texto-forte"));
        let w = hbox(6, "");
        let d = dot(machine_color(ui, &m.id));
        d.set_valign(Align::Center);
        w.append(&d);
        w.append(&line(&format!("{} · {used}", m.name.split_whitespace().next().unwrap_or(&m.name)), "ka-fraco2"));
        v.append(&w);
        r.append(&v);
        if pinned {
            let c = chip(tr("in the dock"), "accent");
            c.set_valign(Align::Center);
            r.append(&c);
        }
        ov.set_child(Some(&r));
    } else {
        let v = vbox(4, "");
        v.append(&app_icon(ui, &m.id, a, 48));
        let n = line(&a.name, "ka-texto-forte");
        n.set_margin_top(10);
        v.append(&n);
        v.append(&line(&used, "ka-fraco2"));
        ov.set_child(Some(&v));
        // pin to the dock
        let pin_b = gtk::Button::new();
        pin_b.add_css_class("ka-alfinete");
        if pinned {
            pin_b.add_css_class("ativo");
        }
        pin_b.set_child(Some(&icons::icon("dockpin", if pinned { "accent" } else { "muted" }, 24)));
        pin_b.set_tooltip_text(Some(if pinned { tr("Unpin from the dock") } else { tr("Pin to the dock") }));
        pin_b.set_halign(Align::End);
        pin_b.set_valign(Align::Start);
        let (u, p2, id, app) = (ui.clone(), p.clone(), m.id.clone(), a.clone());
        pin_b.connect_clicked(move |_| {
            if let Err(e) = pin(&u, &id, &app, !pinned) {
                u.toast(&e, None);
            } else if !pinned {
                u.toast(&trf("{a} is in the dock: one click opens it, starting the machine if needed.", &[("a", app.name.clone())]), None);
            }
            fill(&u, &p2);
        });
        ov.add_overlay(&pin_b);
    }
    b.set_child(Some(&ov));
    let (u, p2, id, app) = (ui.clone(), p.clone(), m.id.clone(), a.id.clone());
    b.connect_clicked(move |_| {
        mark_used(&u.lib, &id, &app);
        if u.state(&id) == RunState::Paused {
            u.resume(&id);
        }
        launch(&u, &id, &app);
        fill(&u, &p2);
    });
    b.upcast()
}

fn fill(ui: &Rc<Ui>, p: &Rc<Page>) {
    let q = p.search.text().to_lowercase();
    let matches = |a: &GuestApp| q.is_empty() || a.name.to_lowercase().contains(&q) || a.id.to_lowercase().contains(&q);
    let ms = ui.machines.borrow().clone();
    // what each machine has: read now, or the last known list
    let lists: Vec<(crate::model::Machine, Vec<GuestApp>)> = ms
        .iter()
        .map(|m| {
            let v = p.loaded.borrow().get(&m.id).cloned().unwrap_or_else(|| {
                let mut k = known_apps(&ui.lib, &m.id);
                for a in &m.apps {
                    if !k.iter().any(|x| x.id == a.id) {
                        k.push(a.clone());
                    }
                }
                k
            });
            (m.clone(), v)
        })
        .collect();
    // used lately, across machines
    while let Some(c) = p.recent.first_child() {
        p.recent.remove(&c);
    }
    let mut recent: Vec<(&crate::model::Machine, &GuestApp)> =
        lists.iter().flat_map(|(m, v)| v.iter().filter(|a| a.last_used.is_some() && matches(a)).map(move |a| (m, a))).collect();
    recent.sort_by_key(|(_, a)| std::cmp::Reverse(a.last_used));
    for (m, a) in recent.iter().take(4) {
        p.recent.insert(&tile(ui, p, m, a, false, true), -1);
    }
    p.recent_title.set_visible(!recent.is_empty());
    p.recent.set_visible(!recent.is_empty());
    // one card per machine
    while let Some(c) = p.machines.first_child() {
        p.machines.remove(&c);
    }
    if ms.is_empty() {
        p.machines.append(&para(tr("Create a machine first."), "ka-fraco"));
    }
    for (m, list) in &lists {
        let st = ui.state(&m.id);
        let agent = ui.live.borrow().get(&m.id).is_some_and(|l| l.agent);
        let shown: Vec<&GuestApp> = list.iter().filter(|a| matches(a)).collect();
        if !q.is_empty() && shown.is_empty() {
            continue;
        }
        let card = hbox(0, "ka-cartao-maquina-apps");
        card.set_overflow(gtk::Overflow::Hidden);
        // the machine's colour, a 4 px band (drawn: a box would take the row's spare width)
        let bar = gtk::DrawingArea::new();
        bar.set_content_width(4);
        bar.set_hexpand(false);
        let tok = machine_color(ui, &m.id);
        bar.set_draw_func(move |_, cr, w, h| {
            super::theme::source(cr, tok, 1.0);
            cr.rectangle(0.0, 0.0, w as f64, h as f64);
            let _ = cr.fill();
        });
        card.append(&bar);
        let body = vbox(0, "ka-corpo-maquina-apps");
        body.set_hexpand(true);
        let head = hbox(12, "");
        let lg = os_logo(&machine_system(m), 32);
        lg.set_valign(Align::Start);
        head.append(&lg);
        let t = vbox(2, "");
        t.set_hexpand(true);
        let tl = hbox(10, "");
        let nm = line(&m.name, "ka-titulo3");
        nm.set_hexpand(false);
        nm.set_ellipsize(gtk::pango::EllipsizeMode::None);
        tl.append(&nm);
        let (words, tok, _) = super::library_page::state_words(ui, m);
        let c = chip(&words.to_lowercase(), tok);
        c.set_valign(Align::Center);
        tl.append(&c);
        t.append(&tl);
        let count = match (st, list.len()) {
            (RunState::Off, 0) => tr("the apps show with the machine on").to_string(),
            (RunState::Running, 0) if !agent => tr("apps unknown").to_string(),
            (RunState::Paused, 0) => tr("apps unknown").to_string(),
            (RunState::Paused, n) => trf("{n} apps · from the last time it ran", &[("n", n.to_string())]),
            (_, n) => trf("{n} apps", &[("n", n.to_string())]),
        };
        t.append(&line(&count, "ka-fraco2"));
        head.append(&t);
        match st {
            RunState::Running => {
                let show = button(tr("Show the machine"), "plano");
                let (u, id) = (ui.clone(), m.id.clone());
                show.connect_clicked(move |_| super::vmwin::open(&u, &id));
                head.append(&show);
                let integ = button(tr("Integrate"), "primario");
                integ.set_sensitive(agent);
                let (u, id) = (ui.clone(), m.id.clone());
                integ.connect_clicked(move |_| integrate(&u, &id));
                head.append(&integ);
            }
            RunState::Paused => {
                let b = button(tr("Continue"), "secundario");
                let (u, id) = (ui.clone(), m.id.clone());
                b.connect_clicked(move |_| u.resume(&id));
                head.append(&b);
            }
            RunState::Off => {
                let b = button(tr("Start"), "secundario");
                let (u, id) = (ui.clone(), m.id.clone());
                b.connect_clicked(move |_| u.start(&id, false));
                head.append(&b);
            }
            _ => {}
        }
        body.append(&head);
        let grid = gtk::FlowBox::new();
        grid.set_selection_mode(gtk::SelectionMode::None);
        grid.set_homogeneous(true);
        grid.set_min_children_per_line(2);
        grid.set_max_children_per_line(6);
        grid.set_column_spacing(8);
        grid.set_row_spacing(8);
        grid.set_margin_top(14);
        grid.set_margin_start(44);
        let empty = |glyph: &str, tok: &str, text: &str| {
            let r = hbox(10, "ka-estado-vazio-apps");
            r.set_margin_top(12);
            r.set_margin_start(44);
            r.append(&icons::icon(glyph, tok, 24));
            r.append(&para(text, "ka-texto2"));
            r
        };
        match st {
            RunState::Running if !agent && list.is_empty() => {
                let r = empty("info", "blue", tr("Install the machine's agent to see its apps:"));
                let cmd = guest_agent_command(&m.os);
                let code = label(&cmd, "ka-mono ka-codigo-linha");
                r.append(&code);
                let copy = button(tr("Copy the command"), "plano");
                copy.connect_clicked(move |b| {
                    b.clipboard().set_text(&cmd);
                });
                r.append(&copy);
                body.append(&r);
            }
            RunState::Paused if list.is_empty() => {
                body.append(&empty("pause", "gold", tr("Paused: continue the machine to see its apps.")));
            }
            RunState::Off if list.is_empty() => {
                body.append(&empty(
                    "power",
                    "muted",
                    tr("Start the machine to see its apps. The ones you pin to the dock start the machine by themselves."),
                ));
            }
            _ => {
                let dim = st == RunState::Paused;
                for a in shown.iter().take(if q.is_empty() { 12 } else { 60 }) {
                    grid.insert(&tile(ui, p, m, a, dim, false), -1);
                }
                if dim {
                    let n = vbox(4, "ka-nota-pausada");
                    let h2 = hbox(8, "");
                    h2.append(&icons::icon("pause", "gold", 24));
                    h2.append(&line(tr("Paused"), "ka-texto-forte"));
                    n.append(&h2);
                    n.append(&para(tr("Clicking an app continues the machine and opens the app; it carries on where it stopped."), "ka-fraco2"));
                    grid.insert(&n, -1);
                }
                if shown.is_empty() && st == RunState::Running {
                    body.append(&empty("clock", "muted", tr("Reading the machine's apps…")));
                } else {
                    body.append(&grid);
                }
            }
        }
        card.append(&body);
        p.machines.append(&card);
    }
}

/// The command that installs the guest agent, for the machine's system (a guess from its name; apt by default).
pub fn guest_agent_command(os: &str) -> String {
    let o = os.to_lowercase();
    if o.contains("fedora") || o.contains("rhel") || o.contains("centos") || o.contains("rocky") || o.contains("alma") {
        "sudo dnf install qemu-guest-agent".into()
    } else if o.contains("alpine") {
        "apk add qemu-guest-agent".into()
    } else if o.contains("arch") || o.contains("manjaro") {
        "sudo pacman -S qemu-guest-agent".into()
    } else if o.contains("suse") {
        "sudo zypper install qemu-guest-agent".into()
    } else {
        "sudo apt install qemu-guest-agent".into()
    }
}

/// "Integrar": the integrated mode for a running machine (its programs as windows here), from this page.
fn integrate(ui: &Rc<Ui>, id: &str) {
    let windows = ui.machine(id).is_some_and(|m| m.os.to_lowercase().contains("windows"));
    let (lib, idc, u) = (ui.lib.clone(), id.to_string(), ui.clone());
    background(
        move || {
            if let Some(why) = crate::integrated::unavailable(&lib, &idc, windows) {
                return Err(why);
            }
            crate::integrated::ensure_vsock(&lib, &idc)?;
            crate::integrated::guest_side(&lib, &idc)
        },
        {
            let id = id.to_string();
            move |r: Result<crate::integrated::GuestSide, String>| match r {
                Ok(g) if g.waypipe => super::integrado::enter(&u, &id, &g.user),
                // waypipe missing inside: the machine's window has the sheet that installs it
                Ok(_) => {
                    super::vmwin::open(&u, &id);
                    u.toast(tr("The machine needs waypipe for the integrated mode: use Integrate in its window to install it."), None);
                }
                Err(e) => u.toast(&e, None),
            }
        },
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn known_apps_keep_when_they_were_used() {
        let k = vec![crate::model::GuestApp { id: "a".into(), name: "A".into(), last_used: Some(5), ..Default::default() }];
        let fresh = vec![
            crate::model::GuestApp { id: "a".into(), name: "A".into(), ..Default::default() },
            crate::model::GuestApp { id: "b".into(), name: "B".into(), ..Default::default() },
        ];
        let m = super::merge(fresh, &k);
        assert_eq!(m[0].last_used, Some(5));
        assert_eq!(m[1].last_used, None);
        assert_eq!(super::guest_agent_command("Fedora 43"), "sudo dnf install qemu-guest-agent");
        assert_eq!(super::guest_agent_command("Alpine 3.24"), "apk add qemu-guest-agent");
    }

    #[test]
    fn launchers_open_the_app_in_the_machine() {
        let a = crate::model::GuestApp { id: "org.x.Editor".into(), name: "Editor".into(), pinned: true, ..Default::default() };
        let t = super::launcher_text("/usr/bin/kalango-virtualdesk", "lab", "Lab", &a);
        assert!(t.contains("Exec=/usr/bin/kalango-virtualdesk --abrir-app lab org.x.Editor"));
        assert!(t.contains("Name=Editor (Lab)\n"));
        assert!(super::launcher_path("lab", "a b/c").to_string_lossy().ends_with("os.kalango.VirtualDesk.lab.a_b_c.desktop"));
    }
}
