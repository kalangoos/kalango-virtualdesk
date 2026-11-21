//! Modo integrado in the windows (frames 19–21): the sheet that prepares it and lists the machine's programs, the
//! small window that stays while the mode is on ("Ubuntu Dev · modo integrado · Sair"), and opening a program as a
//! window of this desktop.

use super::widgets::*;
use super::{icons, RunState, Ui};
use crate::i18n::{tr, trf};
use crate::integrated as it;
use gtk::prelude::*;
use gtk::{glib, Align};
use std::rc::Rc;

/// One machine in the mode: the listener here and the person the programs run as inside.
pub struct Session {
    /// kept for its Drop: the listener ends with the mode
    #[allow(dead_code)]
    pub client: it::Client,
    pub user: String,
    pub pill: gtk::Window,
    pub opened: std::cell::Cell<u32>,
}

pub fn active(ui: &Ui, id: &str) -> bool {
    ui.integrated.borrow().contains_key(id)
}

fn is_windows(ui: &Ui, id: &str) -> bool {
    ui.machine(id).is_some_and(|m| m.os.to_lowercase().contains("windows"))
}

/// The sheet over the machine's screen (frame 20): preparing, the programs, "Integrar agora".
pub fn sheet(ui: &Rc<Ui>, id: &str, parent: &gtk::Overlay) {
    let Some(m) = ui.machine(id) else { return };
    let veil = vbox(0, "ka-veu");
    let p = vbox(0, "ka-folha-integrado");
    p.set_size_request(560, -1);
    p.set_halign(Align::Center);
    p.set_valign(Align::Center);
    p.set_vexpand(true);
    let h = hbox(12, "");
    h.append(&os_logo(&machine_system(&m), 40));
    let t = vbox(4, "");
    t.append(&label(&trf("Programs of {n} on your desktop", &[("n", m.name.clone())]), "ka-titulo2"));
    t.append(&para(tr("Each program becomes a window of KalangoOS; the machine's own desktop is hidden."), "ka-fraco"));
    h.append(&t);
    p.append(&h);
    let c = caps(tr("Preparing"));
    c.set_margin_top(20);
    p.append(&c);
    let steps = vbox(10, "");
    steps.set_margin_top(10);
    p.append(&steps);
    let s2 = separator();
    s2.set_margin_top(16);
    s2.set_margin_bottom(14);
    p.append(&s2);
    p.append(&caps(tr("Open as a window")));
    let list = vbox(4, "");
    list.set_margin_top(10);
    p.append(&list);
    let foot = hbox(8, "");
    foot.set_margin_top(18);
    foot.append(&spacer());
    let cancel = button(tr("Close"), "plano");
    let go = button(tr("Integrate now"), "primario");
    go.set_sensitive(false);
    foot.append(&cancel);
    foot.append(&go);
    p.append(&foot);
    veil.append(&p);
    parent.add_overlay(&veil);
    {
        let (pa, v) = (parent.clone(), veil.clone());
        cancel.connect_clicked(move |_| pa.remove_overlay(&v));
    }
    let step = |glyph: &str, tok: &str, a: &str, b: &str| {
        let r = hbox(12, "");
        let d = hbox(0, "ka-passo-icone");
        d.add_css_class(&color_class(tok));
        d.set_size_request(28, 28);
        d.set_hexpand(false);
        let i = icons::icon(glyph, tok, 24);
        i.set_hexpand(true);
        d.append(&i);
        r.append(&d);
        let l = label(a, "ka-texto-medio");
        l.set_hexpand(true);
        r.append(&l);
        r.append(&label(b, "ka-texto2"));
        r
    };
    let windows = is_windows(ui, id);
    if let Some(why) = it::unavailable(&ui.lib, id, windows) {
        steps.append(&step("info", "muted", tr("Integrated mode unavailable"), ""));
        steps.append(&para(&why, "ka-texto2"));
        return;
    }
    steps.append(&step("clock", "accent", tr("Checking the machine"), tr("now…")));
    // the machine's side, off the main thread
    let (lib, idc, u) = (ui.lib.clone(), id.to_string(), ui.clone());
    background(
        move || {
            it::ensure_vsock(&lib, &idc)?;
            let g = it::guest_side(&lib, &idc)?;
            let apps = crate::guest::list_apps(&lib, &idc).unwrap_or_default();
            Ok::<_, String>((g, apps))
        },
        {
            let (steps, list, go, idc, parent, veil) = (steps.clone(), list.clone(), go.clone(), id.to_string(), parent.clone(), veil.clone());
            move |r: Result<(crate::integrated::GuestSide, Vec<crate::model::GuestApp>), String>| {
                while let Some(c) = steps.first_child() {
                    steps.remove(&c);
                }
                let (g, apps) = match r {
                    Ok(x) => x,
                    Err(e) => {
                        steps.append(&step("info", "muted", tr("The machine's guest agent did not answer"), ""));
                        steps.append(&para(&e, "ka-texto2"));
                        return;
                    }
                };
                steps.append(&step(
                    "check",
                    "teal",
                    &trf(
                        "vsock channel {c}:{p}",
                        &[("c", it::cid(&it::key(&u.lib, &idc)).to_string()), ("p", it::port(&it::key(&u.lib, &idc)).to_string())],
                    ),
                    tr("open"),
                ));
                if g.waypipe {
                    steps.append(&step("check", "teal", tr("waypipe in the machine"), tr("installed")));
                } else {
                    steps.append(&step("info", "gold", tr("waypipe in the machine"), tr("missing")));
                    if let Some(cmd) = g.install.clone() {
                        let b = button(tr("Install in the machine"), "secundario");
                        b.set_halign(Align::End);
                        let (u2, id2) = (u.clone(), idc.clone());
                        let (pa, v) = (parent.clone(), veil.clone());
                        b.connect_clicked(move |_| {
                            pa.remove_overlay(&v);
                            install(&u2, &id2, &cmd);
                        });
                        steps.append(&b);
                    }
                    return;
                }
                steps.append(&step("check", "teal", tr("The machine's desktop will hide"), tr("ready")));
                go.set_sensitive(true);
                let user = g.user.clone();
                {
                    let (u2, id2, user2, pa, v) = (u.clone(), idc.clone(), user.clone(), parent.clone(), veil.clone());
                    go.connect_clicked(move |_| {
                        pa.remove_overlay(&v);
                        enter(&u2, &id2, &user2);
                    });
                }
                for a in apps.iter().take(8) {
                    let r = hbox(12, "ka-linha-app");
                    r.append(&letter_tile(&a.name.chars().next().unwrap_or('?').to_uppercase().to_string(), "accent", 36));
                    let v = vbox(2, "");
                    v.set_hexpand(true);
                    v.append(&label(&a.name, "ka-texto-forte"));
                    let mname = u.machine(&idc).map(|m| m.name).unwrap_or_default();
                    v.append(&label(&trf("{a} ({m}) · stays in the dock", &[("a", a.name.clone()), ("m", mname)]), "ka-fraco2"));
                    r.append(&v);
                    let open = link(tr("Open"));
                    let (u2, id2, user2, app) = (u.clone(), idc.clone(), user.clone(), a.id.clone());
                    let (pa, vv) = (parent.clone(), veil.clone());
                    open.connect_clicked(move |_| {
                        pa.remove_overlay(&vv);
                        enter(&u2, &id2, &user2);
                        open_app(&u2, &id2, &app);
                    });
                    r.append(&open);
                    list.append(&r);
                }
                if apps.is_empty() {
                    list.append(&label(tr("No program with a menu entry was found in the machine."), "ka-fraco"));
                }
            }
        },
    );
}

fn install(ui: &Rc<Ui>, id: &str, cmd: &str) {
    let (idc, cmdc) = (id.to_string(), cmd.to_string());
    super::states::dialog(
        ui,
        tr("Install waypipe in the machine?"),
        &trf("The machine's guest agent runs: {c}", &[("c", cmd.to_string())]),
        tr("Cancel"),
        tr("Install"),
        false,
        move |u| {
            let (cmd2, id2) = (cmdc.clone(), idc.clone());
            u.act(
                &idc,
                Some(tr("Installing…")),
                move |l| crate::integrated::install_guest_waypipe(l, &id2, &cmd2).map(|_| ()),
                |u| {
                    u.toast(tr("waypipe installed in the machine."), None);
                },
            );
        },
    );
}

/// Turns the mode on: the listener here, the machine's window hidden, the small window that leaves the mode.
pub fn enter(ui: &Rc<Ui>, id: &str, user: &str) {
    if active(ui, id) {
        return;
    }
    let Some(m) = ui.machine(id) else { return };
    let client = match it::start_client(&ui.lib, id, &m.name) {
        Ok(c) => c,
        Err(e) => {
            ui.toast(&e, None);
            return;
        }
    };
    let pill = gtk::Window::builder()
        .application(&ui.app)
        .title(trf("{n} · integrated mode", &[("n", m.name.clone())]))
        .default_width(400)
        .default_height(56)
        .build();
    pill.add_css_class("ka-janela");
    let no_bar = hbox(0, "");
    no_bar.set_visible(false);
    pill.set_titlebar(Some(&no_bar));
    let r = hbox(10, "ka-pilula");
    r.append(&os_logo(&machine_system(&m), 24));
    let t = vbox(1, "");
    t.set_hexpand(true);
    t.append(&label(&trf("{n} · integrated mode", &[("n", m.name.clone())]), "ka-texto-forte"));
    let sub = label(tr("the machine's desktop is hidden"), "ka-fraco2");
    t.append(&sub);
    r.append(&t);
    let leave = button(tr("Leave"), "secundario");
    r.append(&leave);
    let h = gtk::WindowHandle::new();
    h.set_child(Some(&r));
    pill.set_child(Some(&h));
    {
        let (u, idc) = (ui.clone(), id.to_string());
        leave.connect_clicked(move |_| leave_mode(&u, &idc));
    }
    {
        let (u, idc) = (ui.clone(), id.to_string());
        pill.connect_close_request(move |_| {
            leave_mode(&u, &idc);
            glib::Propagation::Proceed
        });
    }
    pill.present();
    if let Some(w) = ui.vm_windows.borrow().get(id) {
        w.set_visible(false);
    }
    ui.integrated.borrow_mut().insert(id.to_string(), Rc::new(Session { client, user: user.to_string(), pill, opened: std::cell::Cell::new(0) }));
    ui.toast(&trf("{n} is in integrated mode: its programs open as windows here.", &[("n", m.name)]), None);
}

/// Leaves the mode: the machine's windows close here (their connection ends) and its own window comes back.
pub fn leave_mode(ui: &Rc<Ui>, id: &str) {
    let s = ui.integrated.borrow_mut().remove(id);
    if let Some(s) = s {
        s.pill.close();
    }
    if ui.state(id) != RunState::Off {
        super::vmwin::open(ui, id);
        if let Some(w) = ui.vm_windows.borrow().get(id) {
            w.set_visible(true);
            w.present();
        }
    }
}

/// Opens a program of the machine as a window here (entering the mode first if needed).
pub fn open_app(ui: &Rc<Ui>, id: &str, app: &str) {
    let user = ui.integrated.borrow().get(id).map(|s| s.user.clone());
    let Some(user) = user else {
        ui.toast(tr("Turn on integrated mode first."), None);
        return;
    };
    let (lib, idc, appc) = (ui.lib.clone(), id.to_string(), app.to_string());
    let u = ui.clone();
    background(
        move || {
            let exec = it::desktop_exec(&lib, &idc, &appc)?;
            it::open_program(&lib, &idc, &user, &exec)
        },
        {
            let idc = id.to_string();
            move |r: Result<(), String>| match r {
                Ok(()) => {
                    if let Some(s) = u.integrated.borrow().get(&idc) {
                        s.opened.set(s.opened.get() + 1);
                    }
                }
                Err(e) => u.toast(&e, None),
            }
        },
    );
}
