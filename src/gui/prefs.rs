//! Ajustes (the app's own settings): where the machines live, what this computer offers, and how to allow what is
//! missing.

use super::widgets::*;
use super::Ui;
use crate::i18n::{tr, trf};
use gtk::prelude::*;
use std::rc::Rc;

pub fn page(ui: &Rc<Ui>) -> gtk::Widget {
    let col = vbox(16, "ka-pagina");
    col.append(&label(tr("Settings"), "ka-titulo"));
    let g = group(tr("Where the machines live"));
    let open = button(tr("Open folder"), "secundario");
    let dir = ui.lib.root.clone();
    open.connect_clicked(move |_| {
        let _ = gtk::gio::AppInfo::launch_default_for_uri(&gtk::gio::File::for_path(&dir).uri(), None::<&gtk::gio::AppLaunchContext>);
    });
    group_add(
        &g,
        &setting_row(
            &match ui.lib.root.strip_prefix(crate::library::person_home()) {
                Ok(r) => format!("~/{}", r.display()),
                Err(_) => ui.lib.root.display().to_string(),
            },
            &trf("{s} free", &[("s", crate::model::bytes_label(ui.host.borrow().free_bytes))]),
            Some("folder"),
            Some(open.upcast_ref()),
        ),
    );
    col.append(&g);
    col.append(&agents(ui));
    let g = group(tr("This computer"));
    g.append(&super::states::checklist(ui));
    col.append(&g);
    let g = group(tr("To allow USB devices"));
    g.append(&para(
        tr("QEMU runs as your user. To share a USB device, your user needs to open it: a udev rule for the plugdev group does that."),
        "ka-texto2",
    ));
    let code = vbox(4, "ka-codigo");
    code.set_margin_top(10);
    code.append(&label("echo 'SUBSYSTEM==\"usb\", MODE=\"0664\", GROUP=\"plugdev\"' | sudo tee /etc/udev/rules.d/70-kalango-usb.rules", "ka-mono"));
    code.append(&label("sudo udevadm control --reload && sudo udevadm trigger", "ka-mono"));
    g.append(&code);
    col.append(&g);
    let g = group(tr("Clipboard and apps in the machines"));
    g.append(&para(
        tr("Inside each Linux machine install spice-vdagent (copy and paste) and qemu-guest-agent (programs in the dock, IP and network)."),
        "ka-texto2",
    ));
    let code = vbox(4, "ka-codigo");
    code.set_margin_top(10);
    code.append(&label("sudo apt install spice-vdagent qemu-guest-agent", "ka-mono"));
    code.append(&label("sudo dnf install spice-vdagent qemu-guest-agent", "ka-mono"));
    g.append(&code);
    col.append(&g);
    let sc = gtk::ScrolledWindow::new();
    sc.set_hscrollbar_policy(gtk::PolicyType::Never);
    sc.set_child(Some(&col));
    sc.upcast()
}

/// What KalangoOS's agents may do with the machines (frames 38/39): one row per group of `vm.*` tools, with when it asks.
fn agents(ui: &Rc<Ui>) -> gtk::Box {
    use crate::tools::{ask_for, copies_ask, set_ask, set_copies_ask, Ask, CROSSING_GROUPS, GROUPS, TOOLS};
    let g = group(tr("What the agents can do"));
    g.append(&para(tr("What KalangoOS's agents can do with VirtualDesk (MCP tools through kalangod)."), "ka-texto2"));
    let grid = gtk::Grid::new();
    grid.add_css_class("ka-tabela");
    // (frames 38/39: rows 46 px apart with a hairline between them; the selects 152 and 176 px wide)
    grid.set_column_spacing(18);
    grid.set_row_spacing(0);
    grid.set_margin_top(12);
    for (i, h) in [tr("Tool"), tr("What it does"), tr("Level"), tr("Asks for approval"), tr("On sandbox copies")].iter().enumerate() {
        grid.attach(&caps(h), i as i32, 0, 1, 1);
    }
    let level = |r: u8, group: &str| -> (String, &'static str) {
        match r {
            1 => (tr("1 · read").into(), "teal"),
            2 => (tr("2 · change").into(), "blue"),
            3 if group == "executar" => (tr("3 · the machine's system").into(), "gold"),
            3 => (tr("3 · your files").into(), "gold"),
            _ => (tr("4 · destructive").into(), "red"),
        }
    };
    for (row, (group_id, _)) in GROUPS.iter().enumerate() {
        let tools: Vec<_> = TOOLS.iter().filter(|t| t.group == *group_id).collect();
        let names = tools.iter().map(|t| t.name).collect::<Vec<_>>().join(" · ");
        let first = tools[0];
        let r = row as i32 * 2 + 2;
        let line = separator();
        line.set_margin_top(if row == 0 { 8 } else { 0 });
        if row > 0 {
            grid.attach(&line, 0, r - 1, 5, 1);
        }
        let n = label(&names, "ka-mono");
        n.set_valign(gtk::Align::Center);
        grid.attach(&n, 0, r, 1, 1);
        let d = label(tr(first.description), "ka-texto2");
        d.set_hexpand(true);
        d.set_wrap(true);
        d.set_max_width_chars(70);
        d.set_valign(gtk::Align::Center);
        grid.attach(&d, 1, r, 1, 1);
        let (lt, tok) = level(first.risk, group_id);
        let c = chip(&lt, tok);
        c.set_halign(gtk::Align::Start);
        c.set_valign(gtk::Align::Center);
        grid.attach(&c, 2, r, 1, 1);
        let mut opts = vec![Ask::Never, Ask::FirstTime];
        if *group_id == "snapshot" {
            opts.push(Ask::WhenGoingBack);
        }
        opts.push(Ask::Always);
        let words = |a: Ask| match a {
            Ask::Never => tr("never").to_string(),
            Ask::FirstTime => tr("the first time").to_string(),
            Ask::WhenGoingBack => tr("when going back").to_string(),
            Ask::Always => tr("always").to_string(),
        };
        let now = ask_for(group_id);
        let sel = select(&opts.iter().map(|a| words(*a)).collect::<Vec<_>>(), opts.iter().position(|a| *a == now).unwrap_or(0));
        sel.set_size_request(152, -1);
        sel.set_margin_top(5);
        sel.set_margin_bottom(5);
        // level 4 cannot be loosened
        sel.set_sensitive(*group_id != "desligar");
        if *group_id == "desligar" {
            sel.set_tooltip_text(Some(tr("Turning off and deleting always ask.")));
        }
        let (u, gid) = (ui.clone(), group_id.to_string());
        sel.connect_selected_notify(move |d| {
            if let Some(a) = opts.get(d.selected() as usize) {
                match set_ask(&gid, *a) {
                    Ok(()) => u.toast(tr("Saved: the agents follow it from their next call."), None),
                    Err(e) => u.toast(&e, None),
                }
            }
        });
        grid.attach(&sel, 3, r, 1, 1);
        // on sandbox copies (frame 38): a choice only where something of the person's crosses into or out of a copy
        if CROSSING_GROUPS.contains(group_id) {
            let copts = [Ask::Always, Ask::Never];
            let cw = [tr("asks every time").to_string(), tr("never").to_string()];
            let cs = select(&cw, copts.iter().position(|a| *a == copies_ask(group_id)).unwrap_or(0));
            cs.set_size_request(176, -1);
            cs.set_margin_top(5);
            cs.set_margin_bottom(5);
            let (u, gid) = (ui.clone(), group_id.to_string());
            cs.connect_selected_notify(move |d| {
                if let Some(a) = copts.get(d.selected() as usize) {
                    match set_copies_ask(&gid, *a) {
                        Ok(()) => u.toast(tr("Saved: the agents follow it from their next call."), None),
                        Err(e) => u.toast(&e, None),
                    }
                }
            });
            grid.attach(&cs, 4, r, 1, 1);
        } else {
            let what = match *group_id {
                "listar" | "captura_de_tela" => tr("only reads"),
                "clonar" | "criar" => "—",
                _ => tr("stays inside the copy"),
            };
            let l = label(what, "ka-fraco");
            l.set_halign(gtk::Align::Start);
            l.set_valign(gtk::Align::Center);
            grid.attach(&l, 4, r, 1, 1);
        }
    }
    g.append(&grid);
    let n = para(tr("The levels are kalangod's (1 read … 4 destructive); level 4 always asks. Everything an agent does goes to the system timeline, with Undo when it can be undone."), "ka-fraco");
    n.set_margin_top(10);
    g.append(&n);
    let n = para(tr("On sandbox copies: what goes into or out of a copy asks every time — an approval “the first time” on your machines does not count for a copy. “Never” applies only to what you choose here. The microphone, the clipboard and a network wider than “internet only” always ask; a disc goes into a copy only from the window."), "ka-fraco");
    n.set_margin_top(6);
    g.append(&n);
    g
}
