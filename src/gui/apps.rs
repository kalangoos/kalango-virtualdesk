//! Apps das máquinas (frame "Apps das máquinas na dock"): the programs of a running machine (read by its guest
//! agent), pinned to this computer's dock as launchers. A launcher starts the machine if needed and opens the
//! program inside it; the machine's window comes forward.

use super::widgets::*;
use super::{icons, Change, RunState, Ui};
use crate::i18n::{tr, trf};
use crate::model::GuestApp;
use gtk::prelude::*;
use gtk::{glib, Align};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

struct Page {
    filters: gtk::Box,
    grid: gtk::FlowBox,
    info: gtk::Box,
    current: RefCell<Option<String>>,
    search: gtk::Entry,
    loaded: RefCell<Option<(String, Vec<GuestApp>)>>,
}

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
    if ui.state(id) == RunState::Off {
        ui.start(id, false);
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

pub fn page(ui: &Rc<Ui>) -> gtk::Widget {
    let col = vbox(0, "ka-pagina");
    col.append(&label(tr("Apps of the machines"), "ka-titulo"));
    let s = label(tr("Pin programs of a machine to the dock: one click starts the machine and opens the program."), "ka-fraco");
    s.set_margin_top(4);
    col.append(&s);
    let fr = hbox(8, "");
    fr.set_margin_top(20);
    let filters = hbox(8, "");
    fr.append(&filters);
    fr.append(&spacer());
    let search = gtk::Entry::new();
    search.add_css_class("ka-pedir");
    search.set_placeholder_text(Some(tr("Search the machine's apps")));
    search.set_primary_icon_paintable(icons::texture("search", "muted", 24).as_ref());
    search.set_size_request(260, -1);
    fr.append(&search);
    col.append(&fr);
    let grid = gtk::FlowBox::new();
    grid.set_selection_mode(gtk::SelectionMode::None);
    grid.set_homogeneous(true);
    grid.set_max_children_per_line(4);
    grid.set_min_children_per_line(1);
    grid.set_column_spacing(16);
    grid.set_row_spacing(16);
    grid.set_margin_top(16);
    col.append(&grid);
    let info = vbox(8, "");
    info.set_margin_top(20);
    col.append(&info);
    let p = Rc::new(Page { filters, grid, info, current: RefCell::new(None), search: search.clone(), loaded: RefCell::new(None) });
    {
        let (u, p2) = (ui.clone(), p.clone());
        search.connect_changed(move |_| fill(&u, &p2));
    }
    {
        let p2 = p.clone();
        ui.on_page(move |u, page| {
            if page == "apps" {
                rebuild(u, &p2, true);
            }
        });
        let p3 = p.clone();
        ui.on_change(move |u, c| {
            if u.page() == "apps" && c == Change::Machines {
                rebuild(u, &p3, false);
            }
        });
    }
    let sc = gtk::ScrolledWindow::new();
    sc.set_hscrollbar_policy(gtk::PolicyType::Never);
    sc.set_child(Some(&col));
    sc.upcast()
}

fn rebuild(ui: &Rc<Ui>, p: &Rc<Page>, reload: bool) {
    while let Some(c) = p.filters.first_child() {
        p.filters.remove(&c);
    }
    let ms = ui.machines.borrow().clone();
    if p.current.borrow().as_ref().is_none_or(|c| !ms.iter().any(|m| &m.id == c)) {
        // the first running machine, else the first one
        let first = ms.iter().find(|m| ui.state(&m.id) == RunState::Running).or(ms.first()).map(|m| m.id.clone());
        *p.current.borrow_mut() = first;
    }
    for m in &ms {
        let n = m.apps.len();
        let t = if n > 0 { trf("{m} · {n} pinned", &[("m", m.name.clone()), ("n", n.to_string())]) } else { m.name.clone() };
        let b = filter(&t, p.current.borrow().as_deref() == Some(&m.id));
        let (u, p2, id) = (ui.clone(), p.clone(), m.id.clone());
        b.connect_clicked(move |_| {
            *p2.current.borrow_mut() = Some(id.clone());
            rebuild(&u, &p2, true);
        });
        p.filters.append(&b);
    }
    if reload {
        *p.loaded.borrow_mut() = None;
        if let Some(id) = p.current.borrow().clone() {
            if ui.state(&id) == RunState::Running {
                let (lib, u, p2, idc) = (ui.lib.clone(), ui.clone(), p.clone(), id.clone());
                background(
                    move || crate::guest::list_apps(&lib, &idc),
                    move |r| {
                        match r {
                            Ok(v) => *p2.loaded.borrow_mut() = Some((id.clone(), v)),
                            Err(_) => *p2.loaded.borrow_mut() = Some((id.clone(), vec![])),
                        }
                        fill(&u, &p2);
                    },
                );
            }
        }
    }
    fill(ui, p);
}

fn fill(ui: &Rc<Ui>, p: &Rc<Page>) {
    while let Some(c) = p.grid.first_child() {
        p.grid.remove(&c);
    }
    while let Some(c) = p.info.first_child() {
        p.info.remove(&c);
    }
    let Some(id) = p.current.borrow().clone() else {
        p.info.append(&label(tr("Create a machine first."), "ka-fraco"));
        return;
    };
    let Some(m) = ui.machine(&id) else { return };
    let running = ui.state(&id) == RunState::Running;
    let agent = ui.live.borrow().get(&id).map(|l| l.agent).unwrap_or(false);
    let loaded = p.loaded.borrow().clone().filter(|(i, _)| *i == id).map(|(_, v)| v);
    // what is known: the guest's list when it runs, else the pinned ones
    let mut apps: Vec<GuestApp> = loaded.clone().unwrap_or_default();
    for a in &m.apps {
        if !apps.iter().any(|x| x.id == a.id) {
            apps.push(a.clone());
        }
    }
    let q = p.search.text().to_lowercase();
    apps.retain(|a| q.is_empty() || a.name.to_lowercase().contains(&q));
    for a in &apps {
        let pinned = m.apps.iter().any(|x| x.id == a.id);
        let k = vbox(0, "ka-cartao ka-cartao-app");
        if pinned {
            k.add_css_class("fixado");
        }
        let top = hbox(16, "");
        top.append(&letter_tile(&a.name.chars().next().unwrap_or('?').to_uppercase().to_string(), "accent", 48));
        let v = vbox(4, "");
        v.set_hexpand(true);
        v.set_valign(Align::Center);
        v.append(&line(&a.name, "ka-titulo3"));
        v.append(&line(&trf("in the machine {n}", &[("n", m.name.clone())]), "ka-fraco"));
        top.append(&v);
        if pinned {
            top.append(&chip(tr("in the dock"), "accent"));
        }
        k.append(&top);
        let s = separator();
        s.set_margin_top(16);
        s.set_margin_bottom(12);
        k.append(&s);
        let r = hbox(8, "");
        let open = link(tr("Open"));
        let (u, idc, aid) = (ui.clone(), id.clone(), a.id.clone());
        open.connect_clicked(move |_| launch(&u, &idc, &aid));
        r.append(&open);
        r.append(&spacer());
        r.append(&label(tr("Pin to the dock"), "ka-texto-medio"));
        let sw = gtk::Switch::new();
        sw.set_active(pinned);
        let (u, p2, idc, app) = (ui.clone(), p.clone(), id.clone(), a.clone());
        sw.connect_active_notify(move |s| {
            if let Err(e) = pin(&u, &idc, &app, s.is_active()) {
                u.toast(&e, None);
            }
            fill(&u, &p2);
        });
        r.append(&sw);
        k.append(&r);
        p.grid.append(&k);
    }
    let text = if !running && m.apps.is_empty() {
        tr("Start the machine to see its programs here.")
    } else if running && !agent {
        tr("The machine's guest agent does not answer: install qemu-guest-agent in it to list and open its programs.")
    } else if running && loaded.is_none() {
        tr("Reading the machine's programs…")
    } else if running && apps.is_empty() {
        tr("No program with a menu entry was found in the machine.")
    } else {
        tr("The program opens inside the machine and its window comes forward. Needs qemu-guest-agent in the machine.")
    };
    let (n, _, _) = notice("info", text, None);
    p.info.append(&n);
}

#[cfg(test)]
mod tests {
    #[test]
    fn launchers_open_the_app_in_the_machine() {
        let a = crate::model::GuestApp { id: "org.x.Editor".into(), name: "Editor".into(), pinned: true };
        let t = super::launcher_text("/usr/bin/kalango-virtualdesk", "lab", "Lab", &a);
        assert!(t.contains("Exec=/usr/bin/kalango-virtualdesk --abrir-app lab org.x.Editor"));
        assert!(t.contains("Name=Editor (Lab)\n"));
        assert!(super::launcher_path("lab", "a b/c").to_string_lossy().ends_with("os.kalango.VirtualDesk.lab.a_b_c.desktop"));
    }
}
