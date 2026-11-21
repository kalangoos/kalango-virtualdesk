//! The machine's window (frames "Janela da máquina (rodando, dispositivos)" and "(pausada, snapshots)"): the bar with
//! the machine's name and state, the toolbar in the middle (pause, snapshot, devices, folders, clipboard, keys, full
//! screen, shut down) and the machine's screen; the snapshot timeline slides in from the right.

use super::display::Display;
use super::library_page::{default_snapshot_name, state_words, when};
use super::widgets::*;
use super::{icons, settings, Change, RunState, Ui};
use crate::i18n::{tr, trf};
use crate::model::bytes_label;
use crate::{qemu, vnc};
use gtk::prelude::*;
use gtk::{gdk, glib, Align};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

struct Win {
    id: String,
    window: gtk::ApplicationWindow,
    display: Rc<Display>,
    title: gtk::Label,
    state_dot: gtk::Box,
    state: gtk::Label,
    perf: gtk::Label,
    pause: gtk::Button,
    clip: gtk::Button,
    veil: gtk::Box,
    veil_title: gtk::Label,
    veil_text: gtk::Label,
    veil_buttons: gtk::Box,
    hint: gtk::Box,
    hint_text: gtk::Label,
    sheet: gtk::Revealer,
    sheet_list: gtk::Box,
    sheet_sub: gtk::Label,
    selected_snap: RefCell<Option<String>>,
    last_state: Cell<Option<RunState>>,
    header: gtk::Revealer,
    connecting: Cell<bool>,
}

/// Opens (or brings forward) a machine's window.
pub fn open(ui: &Rc<Ui>, id: &str) {
    if let Some(w) = ui.vm_windows.borrow().get(id) {
        w.present();
        return;
    }
    let Some(m) = ui.machine(id) else { return };
    let w = build(ui, &m);
    SENDERS.with(|s| s.borrow_mut().insert(id.to_string(), Rc::downgrade(&w.display)));
    ui.vm_windows.borrow_mut().insert(id.to_string(), w.window.clone().upcast());
    w.window.present();
    if m.fullscreen_on_start {
        w.window.fullscreen();
    }
    if let Ok(path) = std::env::var("KALANGO_VIRTUALDESK_CAPTURA_MAQUINA") {
        super::capture_later(w.window.upcast_ref(), path, None);
    }
}

thread_local! {
    static SENDERS: std::cell::RefCell<std::collections::HashMap<String, std::rc::Weak<Display>>> = std::cell::RefCell::new(Default::default());
}

/// The input of a machine's open window (scripts and tests type through it).
pub fn sender(_ui: &Ui, id: &str) -> Option<vnc::Sender> {
    SENDERS.with(|s| s.borrow().get(id).and_then(|d| d.upgrade()).and_then(|d| d.sender()))
}

/// Opens the machine's window with the snapshot timeline showing.
pub fn open_snapshots(ui: &Rc<Ui>, id: &str) {
    open(ui, id);
    if let Some(w) = ui.vm_windows.borrow().get(id) {
        unsafe {
            if let Some(s) = w.data::<gtk::Revealer>("ka-folha") {
                s.as_ref().set_reveal_child(true);
            }
        }
    }
}

fn group_separator() -> gtk::Box {
    let s = hbox(0, "ka-div-ferramentas");
    s.set_size_request(1, 20);
    s.set_valign(Align::Center);
    s
}

fn popover_for(b: &gtk::MenuButton, child: &impl IsA<gtk::Widget>) -> gtk::Popover {
    let p = gtk::Popover::new();
    p.set_has_arrow(false);
    p.set_child(Some(child));
    p.set_position(gtk::PositionType::Bottom);
    b.set_popover(Some(&p));
    p
}

fn menu_tool(glyph: &str, text: &str, token: &str) -> gtk::MenuButton {
    let mb = gtk::MenuButton::new();
    mb.add_css_class("ka-ferramenta-menu");
    let row = hbox(3, "");
    row.append(&icons::icon(glyph, token, 24));
    let l = gtk::Label::new(Some(text));
    if token == "red" {
        l.add_css_class("cor-texto-red");
    }
    row.append(&l);
    let c = icons::icon("chevdown", "muted", 24);
    c.set_margin_start(2);
    row.append(&c);
    mb.set_child(Some(&row));
    mb.set_valign(Align::Center);
    mb
}

fn build(ui: &Rc<Ui>, m: &crate::model::Machine) -> Rc<Win> {
    let geo = gdk::Display::default().and_then(|d| d.monitors().item(0)).and_downcast::<gdk::Monitor>().map(|m| m.geometry());
    let (w, h) = match geo {
        Some(g) if g.width() > 0 => ((g.width() as f64 * 0.885) as i32, (g.height() as f64 * 0.89) as i32),
        _ => (1700, 962),
    };
    let window = gtk::ApplicationWindow::builder().application(&ui.app).title(&m.name).default_width(w).default_height(h).build();
    window.add_css_class("ka-janela");
    window.add_css_class("ka-janela-maquina");
    window.set_icon_name(Some(super::APP_ID));
    let no_bar = hbox(0, "");
    no_bar.set_visible(false);
    window.set_titlebar(Some(&no_bar));

    // the bar
    let left = hbox(10, "");
    left.append(&os_logo(&machine_system(m), 28));
    let names = vbox(1, "");
    names.set_valign(Align::Center);
    let title = label(&m.name, "ka-titulo-app");
    names.append(&title);
    let srow = hbox(6, "");
    let state_dot = dot("dim");
    srow.append(&state_dot);
    let state = label("", "ka-estado-pequeno");
    srow.append(&state);
    names.append(&srow);
    left.append(&names);

    let tools = hbox(2, "ka-ferramentas");
    tools.set_valign(Align::Center);
    let pause = tool_button("pause", tr("Pause"), "text", false);
    tools.append(&pause);
    let snap = tool_button("snapshot", tr("Snapshot"), "text", false);
    tools.append(&snap);
    let devices = menu_tool("usb", tr("Devices"), "text");
    tools.append(&devices);
    let folders = tool_button("folder", tr("Folders"), "text", false);
    tools.append(&folders);
    let integrate = tool_button("layers", tr("Integrate"), "text", false);
    tools.append(&integrate);
    let ask = tool_button("spark", tr("Agent"), "accent_text", false);
    tools.append(&ask);
    let clip = tool_button("clip", tr("Clipboard"), "accent_text", false);
    tools.append(&clip);
    tools.append(&group_separator());
    let keys = menu_tool("keyboard", tr("Keys"), "text");
    tools.append(&keys);
    let full = tool_button("fullscreen", tr("Full screen"), "text", false);
    tools.append(&full);
    let power = menu_tool("power", tr("Shut down"), "red");
    tools.append(&power);

    let right = hbox(16, "");
    let perf = label("", "ka-fraco2 ka-tnum");
    right.append(&perf);
    right.append(&super::controls());
    let cb = gtk::CenterBox::new();
    cb.add_css_class("ka-barra-maquina");
    cb.set_start_widget(Some(&left));
    cb.set_center_widget(Some(&tools));
    cb.set_end_widget(Some(&right));
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&cb));
    let header = gtk::Revealer::new();
    header.set_transition_type(gtk::RevealerTransitionType::SlideDown);
    header.set_transition_duration(220);
    header.set_child(Some(&handle));
    header.set_reveal_child(true);

    // the screen
    let display = Display::new();
    let screen_bg = hbox(0, "ka-fundo-tela");
    screen_bg.append(&display.picture);
    let body = gtk::Overlay::new();
    body.set_child(Some(&screen_bg));
    body.set_vexpand(true);

    // paused / off / starting veil
    let veil = vbox(8, "ka-veu-maquina");
    veil.set_halign(Align::Fill);
    veil.set_valign(Align::Fill);
    let vc = vbox(8, "");
    vc.set_halign(Align::Center);
    vc.set_valign(Align::Center);
    vc.set_vexpand(true);
    let badge = hbox(0, "ka-selo");
    badge.set_size_request(56, 56);
    badge.set_halign(Align::Center);
    let bi = icons::icon("pause", "gold", 24);
    bi.set_hexpand(true);
    badge.append(&bi);
    badge.set_hexpand(false);
    vc.append(&badge);
    let veil_title = label("", "ka-titulo-veu");
    veil_title.set_halign(Align::Center);
    veil_title.set_margin_top(8);
    vc.append(&veil_title);
    let veil_text = label("", "ka-texto2");
    veil_text.set_halign(Align::Center);
    vc.append(&veil_text);
    let veil_buttons = hbox(8, "");
    veil_buttons.set_halign(Align::Center);
    veil_buttons.set_margin_top(12);
    vc.append(&veil_buttons);
    veil.append(&vc);
    body.add_overlay(&veil);

    // keyboard hint
    let hint = hbox(10, "ka-dica-teclado");
    hint.append(&icons::icon("keyboard", "text", 24));
    let hint_text = label("", "ka-texto-medio");
    hint.append(&hint_text);
    hint.set_halign(Align::Center);
    hint.set_valign(Align::End);
    hint.set_margin_bottom(20);
    hint.set_can_target(false);
    hint.set_visible(false);
    body.add_overlay(&hint);

    // snapshot sheet
    let sheet = gtk::Revealer::new();
    sheet.set_transition_type(gtk::RevealerTransitionType::SlideLeft);
    sheet.set_transition_duration(260);
    sheet.set_halign(Align::End);
    let sh = vbox(0, "ka-folha-snapshots");
    sh.set_size_request(420, -1);
    let shh = hbox(8, "");
    let sht = vbox(4, "");
    sht.set_hexpand(true);
    sht.append(&label(tr("Snapshots"), "ka-titulo2"));
    let sheet_sub = label("", "ka-fraco");
    sht.append(&sheet_sub);
    shh.append(&sht);
    let close_sheet = icon_button("close", "muted", tr("Close"), "");
    shh.append(&close_sheet);
    let take = button(tr("Take snapshot"), "primario");
    shh.append(&take);
    sh.append(&shh);
    let sheet_list = vbox(0, "");
    sheet_list.set_margin_top(20);
    let ssc = gtk::ScrolledWindow::new();
    ssc.set_hscrollbar_policy(gtk::PolicyType::Never);
    ssc.set_vexpand(true);
    ssc.set_child(Some(&sheet_list));
    sh.append(&ssc);
    sheet.set_child(Some(&sh));
    body.add_overlay(&sheet);

    let root = vbox(0, "ka-raiz");
    root.append(&header);
    root.append(&body);
    window.set_child(Some(&root));
    unsafe {
        window.set_data("ka-folha", sheet.clone());
    }

    let win = Rc::new(Win {
        id: m.id.clone(),
        window: window.clone(),
        display: display.clone(),
        title,
        state_dot,
        state,
        perf,
        pause: pause.clone(),
        clip: clip.clone(),
        veil,
        veil_title,
        veil_text,
        veil_buttons,
        hint,
        hint_text,
        sheet: sheet.clone(),
        sheet_list,
        sheet_sub,
        selected_snap: RefCell::new(None),
        last_state: Cell::new(None),
        header: header.clone(),
        connecting: Cell::new(false),
    });

    // toolbar actions
    {
        let (u, w) = (ui.clone(), win.clone());
        pause.connect_clicked(move |_| match u.state(&w.id) {
            RunState::Paused => u.resume(&w.id),
            RunState::Running => u.pause(&w.id),
            _ => {}
        });
    }
    {
        let (u, w) = (ui.clone(), win.clone());
        snap.connect_clicked(move |_| {
            w.sheet.set_reveal_child(true);
            u.snapshot(&w.id, &default_snapshot_name());
        });
    }
    {
        let (u, w) = (ui.clone(), win.clone());
        take.connect_clicked(move |_| u.snapshot(&w.id, &default_snapshot_name()));
    }
    {
        let s = sheet.clone();
        close_sheet.connect_clicked(move |_| s.set_reveal_child(false));
    }
    {
        let (u, id, ov) = (ui.clone(), m.id.clone(), body.clone());
        ask.connect_clicked(move |_| super::agente::open(&u, &ov, Some(id.clone()), None));
    }
    {
        let (u, id, ov) = (ui.clone(), m.id.clone(), body.clone());
        integrate.connect_clicked(move |_| {
            if super::integrado::active(&u, &id) {
                super::integrado::leave_mode(&u, &id);
            } else {
                super::integrado::sheet(&u, &id, &ov);
            }
        });
    }
    {
        let (u, w) = (ui.clone(), win.clone());
        folders.connect_clicked(move |_| {
            settings::open_section(&u, &w.id, "folder");
            u.window.present();
        });
    }
    {
        let (u, w) = (ui.clone(), win.clone());
        clip.connect_clicked(move |_| toggle_clipboard(&u, &w));
    }
    {
        let window = window.clone();
        let w = win.clone();
        full.connect_clicked(move |_| {
            if window.is_fullscreen() {
                window.unfullscreen();
            } else {
                window.fullscreen();
                w.header.set_reveal_child(false);
            }
        });
    }
    // in full screen the bar comes down when the pointer touches the top
    {
        let mc = gtk::EventControllerMotion::new();
        let (w, win2) = (win.clone(), window.clone());
        mc.connect_motion(move |_, _, y| {
            if win2.is_fullscreen() {
                w.header.set_reveal_child(y < 6.0 || (w.header.reveals_child() && y < 60.0));
            }
        });
        window.add_controller(mc);
        let w = win.clone();
        window.connect_fullscreened_notify(move |win| {
            if !win.is_fullscreen() {
                w.header.set_reveal_child(true);
            }
        });
    }
    devices_popover(ui, &win, &devices);
    keys_popover(&win, &keys);
    power_popover(ui, &win, &power);

    // keyboard hint
    {
        let w = win.clone();
        display.on_capture(move || show_hint(&w, tr("Keyboard and mouse in the machine · Ctrl+Alt lets go")));
        let w = win.clone();
        display.on_release(move || show_hint(&w, tr("Keyboard back to this computer")));
    }
    {
        let (u, w) = (ui.clone(), win.clone());
        display.on_closed(move |_| {
            u.poll_now();
            w.last_state.set(None);
            update(&u, &w);
        });
    }
    // closing the window leaves the machine running (it is a process of its own)
    {
        let (u, w) = (ui.clone(), win.clone());
        window.connect_close_request(move |_| {
            w.display.disconnect();
            u.vm_windows.borrow_mut().remove(&w.id);
            if matches!(u.state(&w.id), RunState::Running | RunState::Paused) {
                let name = u.machine(&w.id).map(|m| m.name).unwrap_or_default();
                u.toast(&trf("{n} keeps running without a window.", &[("n", name)]), None);
            }
            glib::Propagation::Proceed
        });
    }
    {
        let (u, w) = (ui.clone(), win.clone());
        ui.on_change(move |_, c| {
            if matches!(c, Change::Live | Change::Machines) && u.vm_windows.borrow().contains_key(&w.id) {
                update(&u, &w);
            }
        });
    }
    update(ui, &win);
    win
}

fn show_hint(w: &Rc<Win>, text: &str) {
    w.hint_text.set_text(text);
    w.hint.set_visible(true);
    let h = w.hint.clone();
    let t = text.to_string();
    let lt = w.hint_text.clone();
    glib::timeout_add_seconds_local_once(3, move || {
        if lt.text() == t {
            h.set_visible(false);
        }
    });
}

fn toggle_clipboard(ui: &Rc<Ui>, w: &Rc<Win>) {
    let Some(mut m) = ui.machine(&w.id) else { return };
    m.clipboard = !m.clipboard;
    let on = m.clipboard;
    w.display.clipboard_on.set(on);
    ui.save_machine(&m);
    if qemu::is_running(&ui.lib, &w.id) {
        let id = w.id.clone();
        ui.act(&w.id, None, move |l| qemu::set_clipboard_channel(l, &id, on), |_| {});
    }
    ui.toast(if on { tr("Clipboard shared with the machine.") } else { tr("Clipboard no longer shared.") }, None);
}

fn devices_popover(ui: &Rc<Ui>, w: &Rc<Win>, b: &gtk::MenuButton) {
    let content = vbox(0, "ka-popover-dispositivos");
    content.set_size_request(340, -1);
    let p = popover_for(b, &content);
    let (u, w2) = (ui.clone(), w.clone());
    p.connect_show(move |_| fill_devices(&u, &w2, &content));
}

fn device_row(glyph: &str, title: &str, sub: &str, token: &str) -> gtk::Box {
    let r = hbox(10, "ka-linha-dispositivo");
    let i = icons::icon(glyph, token, 24);
    r.append(&i);
    let t = vbox(2, "");
    t.set_hexpand(true);
    t.append(&line(title, "ka-texto-medio"));
    t.append(&line(sub, "ka-fraco2"));
    r.append(&t);
    r
}

fn fill_devices(ui: &Rc<Ui>, w: &Rc<Win>, c: &gtk::Box) {
    while let Some(x) = c.first_child() {
        c.remove(&x);
    }
    let Some(m) = ui.machine(&w.id) else { return };
    let running = qemu::is_running(&ui.lib, &w.id);
    let cap = caps(tr("USB of this computer"));
    cap.set_margin_bottom(6);
    c.append(&cap);
    let usb: Vec<_> = qemu::host_usb().into_iter().filter(|u| !u.hub && u.vendor != "1d6b").collect();
    if usb.is_empty() {
        c.append(&label(tr("No USB device plugged in."), "ka-fraco"));
    }
    for d in usb {
        let on = m.usb.iter().any(|x| x.vendor == d.vendor && x.product == d.product);
        let r = device_row(
            "usb",
            &d.name,
            if !d.writable {
                tr("no permission to share")
            } else if on {
                tr("connected to the machine")
            } else {
                tr("stays on this computer")
            },
            if on { "teal" } else { "muted" },
        );
        let sw = gtk::Switch::new();
        sw.set_active(on);
        sw.set_sensitive(d.writable);
        sw.set_valign(Align::Center);
        let (u, id) = (ui.clone(), w.id.clone());
        let dd = d.clone();
        sw.connect_state_set(move |_, want| {
            let Some(mut m) = u.machine(&id) else { return glib::Propagation::Stop };
            m.usb.retain(|x| !(x.vendor == dd.vendor && x.product == dd.product));
            if want {
                m.usb.push(crate::model::UsbDevice { vendor: dd.vendor.clone(), product: dd.product.clone(), name: dd.name.clone() });
            }
            u.save_machine(&m);
            if running {
                let (v, p) = (dd.vendor.clone(), dd.product.clone());
                let i2 = id.clone();
                u.act(&id, None, move |l| qemu::usb_attach(l, &i2, &v, &p, want), |_| {});
            }
            glib::Propagation::Proceed
        });
        r.append(&sw);
        c.append(&r);
    }
    c.append(&popover_sep());
    c.append(&caps(tr("CD/DVD")));
    let iso = m.cdrom.clone();
    let r = device_row(
        "disc",
        &iso.as_ref()
            .and_then(|p| std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_else(|| tr("Empty").to_string()),
        &iso.as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|md| trf("{s} · read only", &[("s", bytes_label(md.len()))]))
            .unwrap_or_else(|| tr("put an image in the drive").to_string()),
        "muted",
    );
    let act = link(if iso.is_some() { tr("Eject") } else { tr("Choose…") });
    {
        let (u, w2, has) = (ui.clone(), w.clone(), iso.is_some());
        act.connect_clicked(move |_| {
            if has {
                set_cd(&u, &w2.id, None);
            } else {
                choose_iso(&u, &w2);
            }
        });
    }
    r.append(&act);
    c.append(&r);
    c.append(&popover_sep());
    c.append(&caps(tr("Network")));
    let ip = ui.live.borrow().get(&w.id).and_then(|l| l.ip.clone());
    let fwd = m.forwards.iter().map(|f| format!("{} → {}", f.host, f.guest)).collect::<Vec<_>>().join(", ");
    let sub = [ip.unwrap_or_default(), if fwd.is_empty() { String::new() } else { trf("port {p}", &[("p", fwd)]) }]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let net = match m.network {
        crate::model::NetworkMode::Nat => tr("Internet (NAT)"),
        crate::model::NetworkMode::InternetOnly => tr("Internet only"),
        crate::model::NetworkMode::None => tr("No network"),
    };
    let r = device_row("network", net, &sub, "muted");
    c.append(&r);
    c.append(&popover_sep());
    c.append(&caps(tr("Sound and camera")));
    let r = device_row("volume", tr("Machine sound"), if m.sound { tr("plays on the speakers here") } else { tr("muted") }, "muted");
    c.append(&r);
    let r = device_row("mic", tr("Microphone"), if m.microphone { tr("the machine hears") } else { tr("the machine does not hear") }, "muted");
    c.append(&r);
    let hint = label(tr("Sound and microphone change at the next start."), "ka-apagado");
    hint.set_margin_top(6);
    c.append(&hint);
}

fn popover_sep() -> gtk::Box {
    let s = separator();
    s.set_margin_top(10);
    s.set_margin_bottom(10);
    s
}

fn set_cd(ui: &Rc<Ui>, id: &str, iso: Option<String>) {
    let Some(mut m) = ui.machine(id) else { return };
    m.cdrom = iso.clone();
    if iso.is_none() {
        m.boot_cd_first = false;
    }
    ui.save_machine(&m);
    if qemu::is_running(&ui.lib, id) {
        let id2 = id.to_string();
        ui.act(id, None, move |l| qemu::change_cd(l, &id2, iso.as_deref().map(std::path::Path::new)), |_| {});
    }
}

fn choose_iso(ui: &Rc<Ui>, w: &Rc<Win>) {
    let f = gtk::FileDialog::new();
    f.set_title(tr("Choose an image"));
    let filter = gtk::FileFilter::new();
    filter.add_suffix("iso");
    filter.add_suffix("img");
    filter.set_name(Some(tr("Disc images")));
    let list = gtk::gio::ListStore::new::<gtk::FileFilter>();
    list.append(&filter);
    f.set_filters(Some(&list));
    let (u, id) = (ui.clone(), w.id.clone());
    f.open(Some(&w.window), None::<&gtk::gio::Cancellable>, move |r| {
        if let Ok(file) = r {
            if let Some(p) = file.path() {
                set_cd(&u, &id, Some(p.display().to_string()));
            }
        }
    });
}

fn keys_popover(w: &Rc<Win>, b: &gtk::MenuButton) {
    let c = vbox(2, "");
    c.set_size_request(240, -1);
    let p = popover_for(b, &c);
    use vnc::keys::*;
    let combos: Vec<(String, Vec<(u32, u32)>)> = vec![
        ("Ctrl+Alt+Delete".into(), vec![CTRL, ALT, DELETE]),
        ("Ctrl+Alt+Backspace".into(), vec![CTRL, ALT, BACKSPACE]),
        (tr("System key (Super)").into(), vec![META]),
        ("Print Screen".into(), vec![PRINT]),
        ("Ctrl+Alt+F1".into(), vec![CTRL, ALT, F[0]]),
        ("Ctrl+Alt+F2".into(), vec![CTRL, ALT, F[1]]),
        ("Ctrl+Alt+F3".into(), vec![CTRL, ALT, F[2]]),
        ("Ctrl+Alt+F7".into(), vec![CTRL, ALT, F[6]]),
    ];
    for (t, k) in combos {
        let b = gtk::Button::new();
        b.add_css_class("ka-item-menu");
        b.set_child(Some(&label(&t, "ka-texto")));
        let (w2, p2) = (w.clone(), p.clone());
        b.connect_clicked(move |_| {
            if let Some(s) = w2.display.sender() {
                s.combo(&k);
            }
            p2.popdown();
        });
        c.append(&b);
    }
}

fn power_popover(ui: &Rc<Ui>, w: &Rc<Win>, b: &gtk::MenuButton) {
    let c = vbox(2, "");
    c.set_size_request(260, -1);
    let p = popover_for(b, &c);
    let items: Vec<(&str, &str, &str, Box<dyn Fn(&Rc<Ui>, &str)>)> = vec![
        ("power", tr("Shut down"), tr("asks the system to shut down"), Box::new(|u, id| u.shutdown(id))),
        ("restart", tr("Restart"), tr("like the reset button"), Box::new(|u, id| u.reset(id))),
        ("layers", tr("Save state and close"), tr("continues from here next time"), Box::new(|u, id| u.save_state(id))),
        ("close", tr("Turn off now"), tr("like pulling the plug"), Box::new(|u, id| u.turn_off(id))),
    ];
    for (g, t, s, f) in items {
        let b = gtk::Button::new();
        b.add_css_class("ka-item-menu");
        let r = hbox(10, "");
        r.append(&icons::icon(g, if g == "close" { "red" } else { "muted" }, 24));
        let v = vbox(1, "");
        v.append(&label(t, "ka-texto-medio"));
        v.append(&label(s, "ka-fraco2"));
        r.append(&v);
        b.set_child(Some(&r));
        let (u, id, p2) = (ui.clone(), w.id.clone(), p.clone());
        b.connect_clicked(move |_| {
            p2.popdown();
            f(&u, &id);
        });
        c.append(&b);
    }
}

fn update(ui: &Rc<Ui>, w: &Rc<Win>) {
    let Some(m) = ui.machine(&w.id) else {
        w.window.close();
        return;
    };
    w.title.set_text(&m.name);
    w.window.set_title(Some(&m.name));
    let st = ui.state(&w.id);
    let (words, tok, since) = state_words(ui, &m);
    for c in ["cor-teal", "cor-gold", "cor-blue", "cor-dim", "cor-accent"] {
        w.state_dot.remove_css_class(c);
        w.state.remove_css_class(&format!("cor-texto-{}", c.trim_start_matches("cor-")));
    }
    w.state_dot.add_css_class(&color_class(tok));
    w.state.add_css_class(&format!("cor-texto-{}", if tok == "dim" { "text2" } else { tok }));
    let uptime = ui.live.borrow().get(&w.id).and_then(|l| l.since).map(|s| {
        let d = crate::model::now().saturating_sub(s);
        format!("{:02}:{:02}:{:02}", d / 3600, (d / 60) % 60, d % 60)
    });
    w.state.set_text(&match (st, uptime) {
        (RunState::Running, Some(u)) => format!("{words} · {u}"),
        (RunState::Paused, _) => words.clone(),
        _ if !since.is_empty() => format!("{words} · {since}"),
        _ => words.clone(),
    });
    let r = ui.live.borrow().get(&w.id).map(|l| l.hist.now()).unwrap_or_default();
    let cpus = ui.host.borrow().cpus as f64;
    w.perf.set_text(&match st {
        RunState::Running => {
            let base =
                trf("CPU {c}% · memory {m}", &[("c", format!("{:.0}", r.cpu * cpus / m.cpus.max(1) as f64 * 100.0)), ("m", bytes_label(r.rss))]);
            match super::gpu_page::usage_text(ui, &m) {
                Some(g) => format!("{base} · {g}"),
                None => base,
            }
        }
        RunState::Paused => trf("CPU 0% · {m} reserved", &[("m", bytes_label(r.rss))]),
        _ => String::new(),
    });
    // the clipboard button shows if it is on
    if m.clipboard {
        w.clip.add_css_class("ativo");
    } else {
        w.clip.remove_css_class("ativo");
    }
    w.display.clipboard_on.set(m.clipboard);
    // connect the screen when the machine runs
    if matches!(st, RunState::Running | RunState::Paused) && !w.display.connected() && !w.connecting.get() {
        w.connecting.set(true);
        let p = qemu::run_paths(&ui.lib, &w.id).vnc;
        match w.display.connect(&p) {
            Ok(()) => {}
            Err(e) => {
                if std::env::var_os("KVD_DEBUG").is_some() {
                    eprintln!("vnc: {e}");
                }
            }
        }
        w.connecting.set(false);
    }
    // snapshots list
    fill_sheet(ui, w, &m);
    if w.last_state.get() == Some(st) {
        return;
    }
    w.last_state.set(Some(st));
    match st {
        RunState::Paused => set_tool(&w.pause, "play", tr("Continue"), "accent_fg"),
        _ => set_tool(&w.pause, "pause", tr("Pause"), "text"),
    }
    if st == RunState::Paused {
        w.pause.add_css_class("ka-destaque");
    } else {
        w.pause.remove_css_class("ka-destaque");
    }
    w.pause.set_sensitive(matches!(st, RunState::Running | RunState::Paused));
    while let Some(c) = w.veil_buttons.first_child() {
        w.veil_buttons.remove(&c);
    }
    let add = |text: &str, kind: &str, f: Box<dyn Fn(&Rc<Ui>, &str)>| {
        let b = button(text, kind);
        let (u, id) = (ui.clone(), w.id.clone());
        b.connect_clicked(move |_| f(&u, &id));
        w.veil_buttons.append(&b);
    };
    match st {
        RunState::Running => w.veil.set_visible(false),
        RunState::Paused => {
            w.veil.set_visible(true);
            w.veil.remove_css_class("opaco");
            w.veil_title.set_text(tr("Paused"));
            w.veil_text.set_text(tr("Memory stays reserved. Nothing runs until you continue."));
            add(tr("Continue"), "primario", Box::new(|u, id| u.resume(id)));
            add(tr("Save state and close"), "secundario", Box::new(|u, id| u.save_state(id)));
        }
        RunState::Busy => {
            w.veil.set_visible(true);
            w.veil.add_css_class("opaco");
            w.veil_title.set_text(&words);
            w.veil_text.set_text("");
        }
        RunState::Off => {
            w.veil.set_visible(true);
            w.veil.add_css_class("opaco");
            w.veil_title.set_text(if m.saved_state { tr("State saved") } else { tr("The machine is off") });
            w.veil_text.set_text(if m.saved_state { tr("Start it to continue where it stopped.") } else { tr("Start it to see its screen here.") });
            add(tr("Start"), "primario", Box::new(|u, id| u.start(id, true)));
            add(
                tr("Settings"),
                "secundario",
                Box::new(|u, id| {
                    settings::open(u, id);
                    u.window.present();
                }),
            );
        }
    }
    // the badge's glyph follows the state
    if let Some(badge) = w.veil.first_child().and_then(|vc| vc.first_child()) {
        if let Some(img) = badge.first_child().and_downcast::<gtk::Image>() {
            let (g, t) = match st {
                RunState::Paused => ("pause", "gold"),
                RunState::Busy => ("clock", "accent"),
                _ => ("power", "muted"),
            };
            icons::set(&img, g, t, 24);
        }
        for c in ["cor-gold", "cor-accent", "cor-muted"] {
            badge.remove_css_class(c);
        }
        badge.add_css_class(match st {
            RunState::Paused => "cor-gold",
            RunState::Busy => "cor-accent",
            _ => "cor-muted",
        });
    }
}

fn fill_sheet(ui: &Rc<Ui>, w: &Rc<Win>, m: &crate::model::Machine) {
    let key = format!("{}|{:?}|{:?}|{:?}", m.snapshots.len(), m.current_snapshot, w.selected_snap.borrow(), ui.state(&w.id));
    if w.sheet_list.widget_name() == key.as_str() {
        return;
    }
    w.sheet_list.set_widget_name(&key);
    while let Some(c) = w.sheet_list.first_child() {
        w.sheet_list.remove(&c);
    }
    let size = m.disks.first().and_then(|d| crate::library::disk_info(&ui.lib.disk_path(m, d)).ok()).map(|i| i.actual_size).unwrap_or(0);
    let n = m.snapshots.len();
    w.sheet_sub.set_text(&format!(
        "{} · {}",
        if n == 1 { tr("1 point").to_string() } else { trf("{n} points", &[("n", n.to_string())]) },
        trf("{s} in the machine's disk", &[("s", bytes_label(size))])
    ));
    let o = gtk::Overlay::new();
    let rail = hbox(0, "ka-trilho-tempo");
    rail.set_halign(Align::Start);
    rail.set_margin_start(34);
    rail.set_size_request(2, -1);
    o.set_child(Some(&rail));
    let list = vbox(6, "");
    o.add_overlay(&list);
    o.set_measure_overlay(&list, true);
    let line_now = m.current_line();
    // now
    let now = hbox(14, "ka-item-tempo");
    let d = hbox(0, "ka-no-tempo atual");
    d.set_valign(Align::Start);
    now.append(&d);
    let v = vbox(2, "");
    v.append(&label(tr("Now"), "ka-texto-forte cor-texto-accent"));
    let (words, _, _) = state_words(ui, m);
    v.append(&label(&trf("current state · {s}", &[("s", words.to_lowercase())]), "ka-fraco2"));
    now.append(&v);
    list.append(&now);
    let sel = w.selected_snap.borrow().clone().or_else(|| m.current_snapshot.clone());
    for s in m.snapshot_timeline() {
        let branch = !line_now.contains(&s.tag) && m.current_snapshot.is_some();
        let item = vbox(10, "ka-item-tempo");
        let is_sel = sel.as_deref() == Some(&s.tag);
        if is_sel {
            item.add_css_class("escolhido");
        }
        let top = hbox(14, "");
        let d = hbox(0, "ka-no-tempo");
        if is_sel {
            d.add_css_class("marcado");
        }
        d.set_valign(Align::Start);
        top.append(&d);
        let pic_path = ui.lib.dir(&m.id).join("snapshots").join(format!("{}.png", s.tag));
        if let Ok(t) = gdk::Texture::from_filename(&pic_path) {
            let p = screen_picture();
            p.set_paintable(Some(&t));
            p.set_size_request(112, 63);
            let f = hbox(0, "ka-tela-miniatura");
            f.set_overflow(gtk::Overflow::Hidden);
            f.append(&p);
            f.set_valign(Align::Start);
            top.append(&f);
        }
        let v = vbox(3, "");
        v.set_hexpand(true);
        let nr = hbox(6, "");
        if branch {
            nr.append(&icons::icon("branch", "purple", 16));
        }
        nr.append(&line(&s.name, "ka-texto-forte"));
        v.append(&nr);
        v.append(&para(&format!("{} · {}", when(s.created), if s.with_memory { tr("with memory") } else { tr("disk only") }), "ka-fraco2"));
        if branch {
            v.append(&label(tr("side branch"), "ka-fraco2 cor-texto-purple"));
        }
        top.append(&v);
        item.append(&top);
        if is_sel {
            let acts = hbox(8, "");
            acts.set_margin_start(28);
            let back = button(tr("Go back to this"), "primario");
            let (u, id, tag) = (ui.clone(), m.id.clone(), s.tag.clone());
            back.connect_clicked(move |_| super::states::confirm_restore(&u, &id, &tag));
            acts.append(&back);
            let newm = button(tr("New machine from here"), "plano");
            let (u, id, tag) = (ui.clone(), m.id.clone(), s.tag.clone());
            newm.connect_clicked(move |_| machine_from_snapshot(&u, &id, &tag));
            acts.append(&newm);
            acts.append(&spacer());
            let del = icon_button("trash", "red", tr("Delete"), "");
            let (u, id, tag) = (ui.clone(), m.id.clone(), s.tag.clone());
            del.connect_clicked(move |_| u.delete_snapshot(&id, &tag));
            acts.append(&del);
            item.append(&acts);
        }
        let gc = gtk::GestureClick::new();
        let (u, w2, tag) = (ui.clone(), w.clone(), s.tag.clone());
        gc.connect_released(move |_, _, _, _| {
            *w2.selected_snap.borrow_mut() = Some(tag.clone());
            if let Some(m) = u.machine(&w2.id) {
                fill_sheet(&u, &w2, &m);
            }
        });
        top.add_controller(gc);
        list.append(&item);
    }
    if m.snapshots.is_empty() {
        let e = para(tr("No snapshot yet. A snapshot keeps this moment: you can come back to it whenever you want."), "ka-fraco");
        e.set_margin_start(56);
        e.set_margin_top(12);
        list.append(&e);
    }
    w.sheet_list.append(&o);
}

/// A new machine that starts from a snapshot: a copy whose disk goes back to that point.
fn machine_from_snapshot(ui: &Rc<Ui>, id: &str, tag: &str) {
    let Some(m) = ui.machine(id) else { return };
    let Some(s) = m.snapshot(tag).cloned() else { return };
    if ui.state(id) != RunState::Off {
        ui.toast(tr("Turn the machine off to make a copy from a snapshot."), None);
        return;
    }
    let name = trf("{n} · {s}", &[("n", m.name.clone()), ("s", s.name.clone())]);
    let lib = ui.lib.clone();
    let u = ui.clone();
    let tag = tag.to_string();
    let idc = id.to_string();
    ui.set_busy(id, Some(tr("Copying…")));
    background(
        move || {
            let mut c = lib.clone_machine(&m, &name)?;
            for d in &c.disks {
                let out = std::process::Command::new(crate::library::qemu_img_bin())
                    .args(["snapshot", "-a", &tag])
                    .arg(lib.disk_path(&c, d))
                    .output()
                    .map_err(|e| e.to_string())?;
                if !out.status.success() {
                    return Err(String::from_utf8_lossy(&out.stderr).to_string());
                }
            }
            c.current_snapshot = Some(tag.clone());
            c.saved_state = false;
            lib.save(&c)?;
            Ok(c)
        },
        move |r: Result<crate::model::Machine, String>| {
            u.set_busy(&idc, None);
            match r {
                Ok(c) => {
                    u.reload();
                    u.toast(&trf("“{n}” is ready.", &[("n", c.name)]), None);
                }
                Err(e) => u.toast(&e, None),
            }
        },
    );
}
