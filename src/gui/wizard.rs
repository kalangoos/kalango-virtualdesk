//! Nova máquina (frames "origem", "sistema e recursos", "criando"): where the system comes from (an ISO, a free
//! system to download, a copy of a machine, an existing disk), the resources it gets, and the creation with real
//! progress (download, SHA-256 check, disk, start).

use super::library_page::cpus_label;
use super::widgets::*;
use super::{icons, Ui};
use crate::catalog::{self, Download, Source, CATALOG};
use crate::i18n::{tr, trf};
use crate::model::{memory_label, tag_for, Firmware, Machine, NetworkMode, SharedFolder};
use gtk::prelude::*;
use gtk::{glib, Align};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Origin {
    Iso,
    Download,
    Copy,
    Disk,
}

struct Wiz {
    origin: Cell<Origin>,
    iso: RefCell<Option<PathBuf>>,
    entry: Cell<Option<usize>>,
    copy_of: RefCell<Option<String>>,
    disk: RefCell<Option<PathBuf>>,
    step: Cell<usize>,
    stack: gtk::Stack,
    steps: gtk::Box,
    title: gtk::Label,
    subtitle: gtk::Label,
    note: gtk::Label,
    next: gtk::Button,
    back: gtk::Button,
    origin_box: gtk::Box,
    form: gtk::Box,
    summary: gtk::Box,
    progress: gtk::Box,
    // form values
    name: gtk::Entry,
    os: gtk::Entry,
    cpus: gtk::Scale,
    mem: gtk::Scale,
    disk_gb: gtk::Scale,
    firmware: Cell<usize>,
    share_downloads: gtk::CheckButton,
    clipboard: gtk::CheckButton,
    start_after: gtk::CheckButton,
    isolated: gtk::CheckButton,
    download: RefCell<Option<Download>>,
    busy: Cell<bool>,
}

thread_local! {
    static WIZ: RefCell<Option<Rc<Wiz>>> = const { RefCell::new(None) };
}

/// Opens the assistant; `origin` = "baixar" (systems to download) or "disco" (an existing disk).
pub fn start(ui: &Rc<Ui>, origin: Option<&str>) {
    let Some(w) = WIZ.with(|w| w.borrow().clone()) else { return };
    if w.busy.get() {
        ui.go("nova");
        return;
    }
    w.origin.set(match origin {
        Some("baixar") => Origin::Download,
        Some("disco") => Origin::Disk,
        _ => Origin::Iso,
    });
    *w.iso.borrow_mut() = None;
    *w.disk.borrow_mut() = None;
    w.entry.set(None);
    goto(ui, &w, 0);
    ui.go("nova");
}

fn dl_dir() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Downloads).unwrap_or_else(|| glib::home_dir().join("Downloads"))
}

fn images_dir(ui: &Ui) -> PathBuf {
    ui.lib.root.parent().map(|p| p.join("imagens")).unwrap_or_else(|| ui.lib.root.join("imagens"))
}

fn scale(min: f64, max: f64, step: f64, val: f64) -> gtk::Scale {
    let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max.max(min + step), step);
    s.set_value(val);
    s.set_hexpand(true);
    s.set_draw_value(false);
    s.set_round_digits(0);
    s
}

pub fn page(ui: &Rc<Ui>) -> gtk::Widget {
    let col = vbox(0, "ka-pagina ka-assistente");
    let head = hbox(8, "");
    let t = vbox(4, "");
    t.set_hexpand(true);
    let title = label(tr("New machine"), "ka-titulo");
    let subtitle = label("", "ka-fraco");
    t.append(&title);
    t.append(&subtitle);
    head.append(&t);
    let steps = hbox(8, "ka-passos");
    steps.set_valign(Align::Center);
    head.append(&steps);
    col.append(&head);
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
    stack.set_transition_duration(320);
    stack.set_vexpand(true);
    stack.set_margin_top(24);
    let origin_box = vbox(0, "");
    let osc = gtk::ScrolledWindow::new();
    osc.set_hscrollbar_policy(gtk::PolicyType::Never);
    osc.set_child(Some(&origin_box));
    stack.add_named(&osc, Some("0"));
    // step 2: the form and the summary
    let two = hbox(40, "");
    let form = vbox(0, "");
    form.set_size_request(560, -1);
    form.set_hexpand(true);
    let summary = vbox(0, "ka-grupo ka-resumo");
    summary.set_hexpand(true);
    summary.set_valign(Align::Start);
    two.append(&form);
    two.append(&summary);
    let tsc = gtk::ScrolledWindow::new();
    tsc.set_hscrollbar_policy(gtk::PolicyType::Never);
    tsc.set_child(Some(&two));
    stack.add_named(&tsc, Some("1"));
    let progress = vbox(0, "ka-cartao ka-progresso-criar");
    progress.set_size_request(600, -1);
    progress.set_halign(Align::Center);
    progress.set_valign(Align::Center);
    stack.add_named(&progress, Some("2"));
    col.append(&stack);
    // footer
    col.append(&separator());
    let foot = hbox(8, "ka-rodape");
    foot.set_margin_top(14);
    let note = label("", "ka-fraco");
    note.set_hexpand(true);
    foot.append(&note);
    let back = button(tr("Cancel"), "plano");
    let next = button(tr("Continue"), "primario");
    foot.append(&back);
    foot.append(&next);
    col.append(&foot);

    let host = ui.host.borrow().clone();
    let name = gtk::Entry::new();
    name.add_css_class("ka-campo");
    let os = gtk::Entry::new();
    os.add_css_class("ka-campo");
    let w = Rc::new(Wiz {
        origin: Cell::new(Origin::Iso),
        iso: RefCell::new(None),
        entry: Cell::new(None),
        copy_of: RefCell::new(None),
        disk: RefCell::new(None),
        step: Cell::new(0),
        stack,
        steps,
        title,
        subtitle,
        note,
        next: next.clone(),
        back: back.clone(),
        origin_box,
        form,
        summary,
        progress,
        name,
        os,
        cpus: scale(1.0, host.cpus as f64, 1.0, 2.0),
        mem: scale(0.5, (host.memory_mb as f64 / 1024.0).floor().max(1.0), 0.5, 2.0),
        disk_gb: scale(4.0, 512.0, 1.0, 20.0),
        firmware: Cell::new(0),
        share_downloads: gtk::CheckButton::with_label(tr("Share the Downloads folder (read only)")),
        clipboard: gtk::CheckButton::with_label(tr("Shared clipboard")),
        start_after: gtk::CheckButton::with_label(tr("Start the machine and open the installation when done")),
        isolated: gtk::CheckButton::with_label(tr("No network (isolated machine)")),
        download: RefCell::new(None),
        busy: Cell::new(false),
    });
    // the person's files stay out of the machine unless they choose otherwise (and then only for reading)
    w.share_downloads.set_active(false);
    w.clipboard.set_active(true);
    w.start_after.set_active(true);
    WIZ.with(|x| *x.borrow_mut() = Some(w.clone()));
    {
        let (u, w) = (ui.clone(), w.clone());
        next.connect_clicked(move |_| match w.step.get() {
            0 => {
                if ready_origin(&w) {
                    prefill(&u, &w);
                    goto(&u, &w, 1);
                }
            }
            1 => create(&u, &w),
            _ => {}
        });
    }
    {
        let (u, w) = (ui.clone(), w.clone());
        back.connect_clicked(move |_| match w.step.get() {
            0 => u.go("maquinas"),
            1 => goto(&u, &w, 0),
            _ => {
                if let Some(d) = w.download.borrow_mut().as_mut() {
                    d.cancel();
                }
                *w.download.borrow_mut() = None;
                w.busy.set(false);
                goto(&u, &w, 0);
            }
        });
    }
    for s in [&w.cpus, &w.mem, &w.disk_gb] {
        let (u, w2) = (ui.clone(), w.clone());
        s.connect_value_changed(move |_| fill_summary(&u, &w2));
    }
    {
        let (u, w2) = (ui.clone(), w.clone());
        w.name.connect_changed(move |_| fill_summary(&u, &w2));
    }
    build_form(ui, &w);
    goto(ui, &w, 0);
    col.upcast()
}

fn steps_row(w: &Wiz, active: usize) {
    while let Some(c) = w.steps.first_child() {
        w.steps.remove(&c);
    }
    for (i, t) in [tr("Origin"), tr("System and resources"), tr("Create")].iter().enumerate() {
        if i > 0 {
            let l = hbox(0, if i <= active { "ka-passo-linha feito" } else { "ka-passo-linha" });
            l.set_size_request(28, 2);
            l.set_valign(Align::Center);
            w.steps.append(&l);
        }
        let m = hbox(
            0,
            if i < active {
                "ka-passo-marca feito"
            } else if i == active {
                "ka-passo-marca atual"
            } else {
                "ka-passo-marca"
            },
        );
        m.set_size_request(22, 22);
        m.set_valign(Align::Center);
        if i < active {
            let c = icons::icon("check", "accent_fg", 24);
            m.append(&c);
        } else {
            let n = label(&(i + 1).to_string(), "ka-passo-numero");
            n.set_hexpand(true);
            n.set_xalign(0.5);
            m.append(&n);
        }
        m.set_hexpand(false);
        w.steps.append(&m);
        w.steps.append(&label(t, if i == active { "ka-passo-texto atual" } else { "ka-passo-texto" }));
    }
}

fn goto(ui: &Rc<Ui>, w: &Rc<Wiz>, step: usize) {
    w.step.set(step);
    w.stack.set_visible_child_name(&step.to_string());
    steps_row(w, step);
    match step {
        0 => {
            w.title.set_text(tr("New machine"));
            w.subtitle.set_text(tr("Where does the system come from?"));
            w.note.set_text(tr("Step 1 of 3"));
            set_label(&w.back, tr("Cancel"));
            set_label(&w.next, tr("Continue"));
            w.next.set_visible(true);
            build_origin(ui, w);
        }
        1 => {
            w.title.set_text(tr("System and resources"));
            w.subtitle.set_text(&origin_text(ui, w));
            w.note.set_text(tr("Step 2 of 3 · everything can be changed later in the machine's settings"));
            set_label(&w.back, tr("Back"));
            set_label(&w.next, tr("Create machine"));
            w.next.set_visible(true);
            fill_summary(ui, w);
        }
        _ => {
            w.title.set_text(tr("Creating the machine"));
            w.subtitle.set_text(&w.name.text());
            w.note.set_text("");
            set_label(&w.back, tr("Cancel"));
            w.next.set_visible(false);
        }
    }
}

fn set_label(b: &gtk::Button, t: &str) {
    if let Some(l) = b.child().and_downcast::<gtk::Label>() {
        l.set_text(t);
    }
}

fn origin_text(ui: &Ui, w: &Wiz) -> String {
    match w.origin.get() {
        Origin::Iso => w.iso.borrow().as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        Origin::Download => w.entry.get().map(|i| trf("{n}, from its official site", &[("n", CATALOG[i].name.to_string())])).unwrap_or_default(),
        Origin::Copy => w.copy_of.borrow().as_ref().and_then(|id| ui.machine(id)).map(|m| trf("copy of {n}", &[("n", m.name)])).unwrap_or_default(),
        Origin::Disk => w.disk.borrow().as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
    }
}

/// A guess of the system from an image's file name ("debian-13.2.0-amd64-netinst.iso" → "Debian 13").
pub fn guess_os(file: &str) -> String {
    let f = file.to_lowercase();
    let ver = |prefix: &str| -> String {
        f.split(prefix)
            .nth(1)
            .map(|r| r.trim_start_matches(['-', '_']))
            .map(|r| r.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>())
            .unwrap_or_default()
    };
    let major = |v: String| v.split('.').next().unwrap_or("").to_string();
    for (key, name, full) in [
        ("debian", "Debian", false),
        ("ubuntu", "Ubuntu", true),
        ("fedora-workstation-live", "Fedora", false),
        ("fedora", "Fedora", false),
        ("linuxmint", "Linux Mint", false),
        ("alpine-virt", "Alpine", true),
        ("alpine", "Alpine", true),
        ("archlinux", "Arch Linux", false),
        ("kalango", "KalangoOS", true),
        ("opensuse", "openSUSE", false),
    ] {
        if f.contains(key) {
            let v = ver(key);
            let v = if full { v.trim_end_matches('.').to_string() } else { major(v) };
            return if v.is_empty() { name.to_string() } else { format!("{name} {v}") };
        }
    }
    String::new()
}

fn ready_origin(w: &Wiz) -> bool {
    match w.origin.get() {
        Origin::Iso => w.iso.borrow().is_some(),
        Origin::Download => w.entry.get().is_some(),
        Origin::Copy => w.copy_of.borrow().is_some(),
        Origin::Disk => w.disk.borrow().is_some(),
    }
}

fn build_origin(ui: &Rc<Ui>, w: &Rc<Wiz>) {
    let b = &w.origin_box;
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
    let cards = hbox(16, "");
    cards.set_homogeneous(true);
    for (o, g, t, s, tok) in [
        (Origin::Iso, "disc", tr("Image file"), tr("An .iso you already have"), "accent"),
        (Origin::Download, "download", tr("Download a free system"), tr("From the checked list below"), "teal"),
        (Origin::Copy, "copy", tr("Copy a machine"), tr("A full, independent copy"), "gold"),
        (Origin::Disk, "disk", tr("Use an existing disk"), tr(".qcow2, .img, .vmdk or .vdi"), "blue"),
    ] {
        let k = gtk::Button::new();
        k.add_css_class("ka-cartao");
        k.add_css_class("ka-origem");
        let sel = w.origin.get() == o;
        if sel {
            k.add_css_class("selecionado");
        }
        let o2 = gtk::Overlay::new();
        let v = vbox(4, "");
        v.append(&tile(g, tok, 40));
        let tl = label(t, "ka-titulo3");
        tl.set_margin_top(12);
        v.append(&tl);
        v.append(&line(s, "ka-fraco"));
        o2.set_child(Some(&v));
        if sel {
            let ck = hbox(0, "ka-marcado");
            ck.set_size_request(20, 20);
            ck.append(&icons::icon("check", "accent_fg", 20));
            ck.set_halign(Align::End);
            ck.set_valign(Align::Start);
            o2.add_overlay(&ck);
        }
        k.set_child(Some(&o2));
        let (u, w2) = (ui.clone(), w.clone());
        k.connect_clicked(move |_| {
            w2.origin.set(o);
            build_origin(&u, &w2);
            match o {
                Origin::Iso if w2.iso.borrow().is_none() => choose_file(&u, &w2, false),
                Origin::Disk if w2.disk.borrow().is_none() => choose_file(&u, &w2, true),
                _ => {}
            }
        });
        cards.append(&k);
    }
    b.append(&cards);
    // the chosen thing
    let chosen = hbox(16, "ka-tracejado ka-escolhido");
    chosen.set_margin_top(20);
    match w.origin.get() {
        Origin::Iso | Origin::Disk => {
            let disk = w.origin.get() == Origin::Disk;
            let p = if disk { w.disk.borrow().clone() } else { w.iso.borrow().clone() };
            match &p {
                // the image's system by its name or its volume label
                Some(p) if !disk => {
                    let n = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let sys = if crate::oslogo::os_id(&n) != "kalangoos" { n } else { crate::oslogo::iso_label(p).unwrap_or(n) };
                    chosen.append(&os_logo(&sys, 48));
                }
                _ => chosen.append(&tile(if disk { "disk" } else { "disc" }, "accent", 48)),
            }
            let v = vbox(4, "");
            v.set_hexpand(true);
            v.set_valign(Align::Center);
            match &p {
                Some(p) => {
                    let n = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    v.append(&line(&n, "ka-titulo3"));
                    let size = std::fs::metadata(p).map(|m| crate::model::bytes_label(m.len())).unwrap_or_default();
                    let g = guess_os(&n);
                    let mut parts = vec![size, p.parent().map(|d| d.display().to_string()).unwrap_or_default()];
                    if !g.is_empty() {
                        parts.push(trf("recognised: {s}", &[("s", g)]));
                    }
                    v.append(&line(&parts.join(" · "), "ka-fraco"));
                }
                None => {
                    v.append(&label(if disk { tr("No disk chosen") } else { tr("No image chosen") }, "ka-titulo3"));
                    v.append(&label(tr("Choose a file, or drop it anywhere on this window."), "ka-fraco"));
                }
            }
            chosen.append(&v);
            let b2 = button(if p.is_some() { tr("Change…") } else { tr("Choose…") }, "secundario");
            let (u, w2) = (ui.clone(), w.clone());
            b2.connect_clicked(move |_| choose_file(&u, &w2, disk));
            chosen.append(&b2);
            b.append(&chosen);
        }
        Origin::Copy => {
            let v = vbox(8, "");
            v.set_hexpand(true);
            v.append(&label(tr("Which machine?"), "ka-titulo3"));
            let ms: Vec<Machine> = ui.machines.borrow().clone();
            if ms.is_empty() {
                v.append(&label(tr("There is no machine to copy yet."), "ka-fraco"));
            }
            let names: Vec<String> = ms.iter().map(|m| m.name.clone()).collect();
            if !names.is_empty() {
                let cur = w.copy_of.borrow().clone().and_then(|id| ms.iter().position(|m| m.id == id)).unwrap_or(0);
                *w.copy_of.borrow_mut() = Some(ms[cur].id.clone());
                let d = select(&names, cur);
                d.set_size_request(320, -1);
                d.set_halign(Align::Start);
                let w2 = w.clone();
                d.connect_selected_notify(move |d| {
                    if let Some(m) = ms.get(d.selected() as usize) {
                        *w2.copy_of.borrow_mut() = Some(m.id.clone());
                    }
                });
                v.append(&d);
                v.append(&label(tr("The machine must be off. Its snapshots come along."), "ka-fraco"));
            }
            chosen.append(&tile("copy", "gold", 48));
            chosen.append(&v);
            b.append(&chosen);
        }
        Origin::Download => {}
    }
    // the catalog
    let hdr = hbox(0, "");
    hdr.set_margin_top(28);
    hdr.append(&caps(tr("Free systems to download")));
    hdr.append(&spacer());
    hdr.append(&label(tr("Downloaded straight from each one's official site"), "ka-fraco"));
    b.append(&hdr);
    let grid = gtk::FlowBox::new();
    grid.set_selection_mode(gtk::SelectionMode::None);
    grid.set_homogeneous(true);
    grid.set_max_children_per_line(3);
    grid.set_min_children_per_line(1);
    grid.set_column_spacing(16);
    grid.set_row_spacing(12);
    grid.set_margin_top(12);
    for (i, e) in CATALOG.iter().enumerate() {
        let k = gtk::Button::new();
        k.add_css_class("ka-cartao");
        k.add_css_class("ka-sistema");
        if w.origin.get() == Origin::Download && w.entry.get() == Some(i) {
            k.add_css_class("selecionado");
        }
        let r = hbox(16, "");
        r.append(&os_logo(e.name, 48));
        let v = vbox(4, "");
        v.set_hexpand(true);
        v.set_valign(Align::Center);
        v.append(&line(e.name, "ka-titulo3"));
        let d = if e.size_hint.is_empty() { tr(e.desc).to_string() } else { format!("{} · {}", tr(e.desc), e.size_hint) };
        v.append(&line(&d, "ka-fraco"));
        r.append(&v);
        let available = !matches!(e.source, Source::NotYet);
        if available {
            r.append(&icon_button("download", "text", tr("Download"), "ka-fundo"));
        } else {
            r.append(&chip(tr("soon"), "muted"));
        }
        k.set_child(Some(&r));
        k.set_sensitive(available);
        let (u, w2) = (ui.clone(), w.clone());
        k.connect_clicked(move |_| {
            w2.origin.set(Origin::Download);
            w2.entry.set(Some(i));
            build_origin(&u, &w2);
        });
        grid.append(&k);
    }
    b.append(&grid);
    let (n, _, _) = notice("info", tr("Drop an .iso file anywhere on the window to start from it."), None);
    n.set_margin_top(20);
    b.append(&n);
    // drop an .iso on the page
    let drop = gtk::DropTarget::new(gtk::gio::File::static_type(), gtk::gdk::DragAction::COPY);
    let (u, w2) = (ui.clone(), w.clone());
    drop.connect_drop(move |_, v, _, _| {
        if let Ok(f) = v.get::<gtk::gio::File>() {
            if let Some(p) = f.path() {
                let disk = !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("iso"));
                if disk {
                    *w2.disk.borrow_mut() = Some(p);
                    w2.origin.set(Origin::Disk);
                } else {
                    *w2.iso.borrow_mut() = Some(p);
                    w2.origin.set(Origin::Iso);
                }
                build_origin(&u, &w2);
                return true;
            }
        }
        false
    });
    b.add_controller(drop);
}

fn choose_file(ui: &Rc<Ui>, w: &Rc<Wiz>, disk: bool) {
    let f = gtk::FileDialog::new();
    f.set_title(if disk { tr("Choose a disk image") } else { tr("Choose an installation image") });
    let filter = gtk::FileFilter::new();
    if disk {
        for s in ["qcow2", "img", "raw", "vmdk", "vdi", "vhdx"] {
            filter.add_suffix(s);
        }
        filter.set_name(Some(tr("Disk images")));
    } else {
        filter.add_suffix("iso");
        filter.set_name(Some(tr("Disc images (.iso)")));
    }
    let list = gtk::gio::ListStore::new::<gtk::FileFilter>();
    list.append(&filter);
    f.set_filters(Some(&list));
    f.set_initial_folder(Some(&gtk::gio::File::for_path(dl_dir())));
    let (u, w2) = (ui.clone(), w.clone());
    f.open(Some(&ui.window), None::<&gtk::gio::Cancellable>, move |r| {
        if let Ok(file) = r {
            if let Some(p) = file.path() {
                if disk {
                    *w2.disk.borrow_mut() = Some(p);
                } else {
                    *w2.iso.borrow_mut() = Some(p);
                }
                build_origin(&u, &w2);
            }
        }
    });
}

fn field_block(title: &str, w: &impl IsA<gtk::Widget>, help: &str) -> gtk::Box {
    let b = vbox(6, "");
    b.set_margin_bottom(18);
    b.append(&label(title, "ka-rotulo"));
    b.append(w);
    if !help.is_empty() {
        b.append(&label(help, "ka-ajuda"));
    }
    b
}

fn slider_block(title: &str, s: &gtk::Scale, value: &gtk::Label, help: &str, gold: bool) -> gtk::Box {
    let b = vbox(4, "");
    b.set_margin_bottom(14);
    let h = hbox(0, "");
    h.append(&label(title, "ka-texto-medio"));
    h.append(&spacer());
    value.add_css_class("ka-texto-forte");
    h.append(value);
    b.append(&h);
    if gold {
        s.add_css_class("ka-ouro");
    }
    b.append(s);
    b.append(&label(help, "ka-fraco2"));
    b
}

fn build_form(ui: &Rc<Ui>, w: &Rc<Wiz>) {
    let f = &w.form;
    let host = ui.host.borrow().clone();
    w.name.set_primary_icon_paintable(icons::texture("display", "muted", 24).as_ref());
    f.append(&field_block(tr("Name"), &w.name, tr("Shows in the library and in the dock")));
    f.append(&field_block(tr("System"), &w.os, tr("Only a name for you: the machine runs any 64-bit system")));
    let cv = label("", "");
    let mv = label("", "");
    let dv = label("", "");
    f.append(&slider_block(tr("Processors"), &w.cpus, &cv, tr("More than half makes this computer slow."), false));
    f.append(&slider_block(tr("Memory"), &w.mem, &mv, tr("The machine only takes what it needs up to this limit."), true));
    f.append(&slider_block(
        tr("Disk"),
        &w.disk_gb,
        &dv,
        &trf("Grows as it is used (qcow2): today it takes almost nothing. {s} free here.", &[("s", crate::model::bytes_label(host.free_bytes))]),
        false,
    ));
    let upd = {
        let (w2, cv, mv, dv) = (w.clone(), cv.clone(), mv.clone(), dv.clone());
        let hc = host.cpus;
        let hm = host.memory_mb;
        move || {
            cv.set_text(&trf("{n} of {t}", &[("n", (w2.cpus.value() as u32).to_string()), ("t", hc.to_string())]));
            mv.set_text(&trf("{m} of {t}", &[("m", memory_label((w2.mem.value() * 1024.0) as u64)), ("t", memory_label(hm / 1024 * 1024))]));
            dv.set_text(&format!("{} GB", w2.disk_gb.value() as u64));
        }
    };
    upd();
    for s in [&w.cpus, &w.mem, &w.disk_gb] {
        let u2 = upd.clone();
        s.connect_value_changed(move |_| u2());
    }
    f.append(&label(tr("Start-up"), "ka-texto-medio"));
    let (seg, btns) = segmented(&[tr("UEFI"), tr("UEFI + Secure Boot"), tr("BIOS")], 0);
    seg.set_halign(Align::Start);
    seg.set_size_request(420, -1);
    seg.set_margin_top(8);
    seg.set_margin_bottom(18);
    for (i, b) in btns.iter().enumerate() {
        let w2 = w.clone();
        let (u, w3) = (ui.clone(), w.clone());
        b.connect_clicked(move |_| {
            w2.firmware.set(i);
            fill_summary(&u, &w3);
        });
    }
    f.append(&seg);
    for c in [&w.share_downloads, &w.clipboard, &w.start_after, &w.isolated] {
        f.append(c);
        let (u, w2) = (ui.clone(), w.clone());
        c.connect_toggled(move |_| fill_summary(&u, &w2));
    }
}

/// Suggested resources for what was chosen.
fn prefill(ui: &Rc<Ui>, w: &Rc<Wiz>) {
    let (name, os, cpus, mem, disk) = match w.origin.get() {
        Origin::Download => {
            let e = &CATALOG[w.entry.get().unwrap_or(0)];
            (e.name.to_string(), e.name.to_string(), e.cpus, e.memory_mb, e.disk_gb)
        }
        Origin::Iso => {
            let n = w.iso.borrow().as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let mut g = guess_os(&n);
            if g.is_empty() {
                g = w.iso.borrow().as_ref().and_then(|p| crate::oslogo::iso_label(p)).map(|l| guess_os(&l)).unwrap_or_default();
            }
            let e = CATALOG.iter().find(|e| !g.is_empty() && e.name.split(' ').next() == g.split(' ').next());
            (
                if g.is_empty() { tr("New machine").to_string() } else { g.clone() },
                g,
                e.map(|e| e.cpus).unwrap_or(2),
                e.map(|e| e.memory_mb).unwrap_or(2048),
                e.map(|e| e.disk_gb).unwrap_or(20),
            )
        }
        Origin::Copy => {
            let m = w.copy_of.borrow().as_ref().and_then(|id| ui.machine(id));
            match m {
                Some(m) => {
                    (trf("{n} (copy)", &[("n", m.name.clone())]), m.os.clone(), m.cpus, m.memory_mb, m.disks.first().map(|d| d.size_gb).unwrap_or(20))
                }
                None => (String::new(), String::new(), 2, 2048, 20),
            }
        }
        Origin::Disk => {
            let n = w.disk.borrow().as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            (n, String::new(), 2, 2048, 20)
        }
    };
    w.name.set_text(&name);
    w.os.set_text(&os);
    w.cpus.set_value(cpus as f64);
    w.mem.set_value(mem as f64 / 1024.0);
    w.disk_gb.set_value(disk as f64);
    let copy_or_disk = matches!(w.origin.get(), Origin::Copy | Origin::Disk);
    w.disk_gb.set_sensitive(!copy_or_disk);
    w.start_after.set_label(Some(if copy_or_disk {
        tr("Start the machine when done")
    } else {
        tr("Start the machine and open the installation when done")
    }));
}

fn fill_summary(ui: &Rc<Ui>, w: &Rc<Wiz>) {
    let s = &w.summary;
    while let Some(c) = s.first_child() {
        s.remove(&c);
    }
    let host = ui.host.borrow().clone();
    let cpus = w.cpus.value() as u32;
    let mem_mb = (w.mem.value() * 1024.0) as u64;
    let disk = w.disk_gb.value() as u64;
    s.append(&caps(tr("Summary")));
    let n = line(&w.name.text(), "ka-titulo2");
    n.set_margin_top(10);
    s.append(&n);
    let fw = [tr("UEFI"), tr("UEFI + Secure Boot"), tr("BIOS")][w.firmware.get()];
    let net = if w.isolated.is_active() { tr("no network") } else { tr("NAT") };
    let os = w.os.text();
    let parts =
        [os.to_string(), cpus_label(cpus), memory_label(mem_mb), trf("{n} GB disk", &[("n", disk.to_string())]), fw.to_string(), net.to_string()];
    s.append(&line(&parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · "), "ka-fraco"));
    let c = caps(tr("This computer"));
    c.set_margin_top(28);
    s.append(&c);
    // what the machines running now take
    let (mut used_cpus, mut used_mem) = (0u32, 0u64);
    for m in ui.machines.borrow().iter() {
        if ui.state(&m.id) != super::RunState::Off {
            used_cpus += m.cpus;
            used_mem += m.memory_mb;
        }
    }
    for (t, v, frac, used, tok) in [
        (
            tr("Processors"),
            trf("{n} of {t} cores", &[("n", cpus.to_string()), ("t", host.cpus.to_string())]),
            cpus as f64 / host.cpus.max(1) as f64,
            used_cpus as f64 / host.cpus.max(1) as f64,
            "teal",
        ),
        (
            tr("Memory"),
            trf("{m} of {t}", &[("m", memory_label(mem_mb)), ("t", memory_label(host.memory_mb / 1024 * 1024))]),
            mem_mb as f64 / host.memory_mb.max(1) as f64,
            used_mem as f64 / host.memory_mb.max(1) as f64,
            "gold",
        ),
        (
            tr("Disk"),
            trf("up to {n} GB of {f} free", &[("n", disk.to_string()), ("f", crate::model::bytes_label(host.free_bytes))]),
            (disk as f64 * 1073741824.0) / host.free_bytes.max(1) as f64,
            0.0,
            "blue",
        ),
    ] {
        let r = hbox(0, "");
        r.set_margin_top(14);
        r.append(&label(t, "ka-texto-medio"));
        r.append(&spacer());
        r.append(&label(&v, "ka-texto2"));
        s.append(&r);
        let bar = gtk::DrawingArea::new();
        bar.set_content_height(10);
        bar.set_margin_top(8);
        bar.set_draw_func(move |_, cr, w, h| {
            let (w, h) = (w as f64, h as f64);
            let rr = |cr: &gtk::cairo::Context, x: f64, wd: f64| {
                let r = 4.0f64.min(wd / 2.0);
                cr.new_sub_path();
                cr.arc(x + wd - r, r, r, -std::f64::consts::FRAC_PI_2, 0.0);
                cr.arc(x + wd - r, h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
                cr.arc(x + r, h - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
                cr.arc(x + r, r, r, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
                cr.close_path();
            };
            rr(cr, 0.0, w);
            super::theme::source(cr, "realce", 0.08);
            let _ = cr.fill();
            if used > 0.0 {
                rr(cr, 0.0, (w * used.min(1.0)).max(8.0));
                super::theme::source(cr, "text2", 0.35);
                let _ = cr.fill();
            }
            rr(cr, w * used.min(1.0), (w * frac.min(1.0 - used.min(1.0))).max(8.0));
            super::theme::source(cr, tok, 1.0);
            let _ = cr.fill();
        });
        s.append(&bar);
    }
    let g = label(tr("Grey: what the other running machines already take."), "ka-fraco2");
    g.set_margin_top(14);
    s.append(&g);
    if cpus * 2 > host.cpus || mem_mb * 2 > host.memory_mb {
        let (n, _, _) = notice("atencao", tr("More than half of this computer: it may get slow while the machine runs."), None);
        n.set_margin_top(16);
        s.append(&n);
    }
    let c = caps(tr("Shared folders"));
    c.set_margin_top(24);
    s.append(&c);
    if !w.share_downloads.is_active() {
        let n = para(
            tr("None: the machine does not see your files. Sharing is your choice, and starts read only — writing can be allowed later in Settings."),
            "ka-fraco",
        );
        n.set_margin_top(10);
        s.append(&n);
    } else {
        let r = hbox(10, "ka-poco ka-linha-pasta");
        r.set_margin_top(10);
        r.append(&icons::icon("folder", "accent", 24));
        r.append(&label(&dl_dir().display().to_string(), "ka-texto-medio"));
        r.append(&line(&trf("→ in the machine: tag “{t}”", &[("t", tag_for(&dl_dir().display().to_string()))]), "ka-fraco"));
        r.append(&chip(tr("read only"), "gold"));
        s.append(&r);
    }
}

fn progress_row(glyph: &str, tok: &str, text: &str, value: &str) -> gtk::Box {
    let r = hbox(16, "ka-passo-criar");
    let d = hbox(0, "ka-passo-icone");
    d.add_css_class(&color_class(if tok == "dim" { "muted" } else { tok }));
    d.set_size_request(32, 32);
    let i = icons::icon(glyph, if tok == "dim" { "muted" } else { tok }, 24);
    i.set_hexpand(true);
    d.append(&i);
    d.set_hexpand(false);
    d.set_halign(Align::Start);
    r.append(&d);
    let l = label(text, if tok == "dim" { "ka-fraco" } else { "ka-texto-medio" });
    l.set_hexpand(true);
    r.append(&l);
    r.append(&label(value, if tok == "dim" { "ka-apagado" } else { "ka-texto2" }));
    r
}

/// Step 3: does the work and shows each part.
fn create(ui: &Rc<Ui>, w: &Rc<Wiz>) {
    let name = w.name.text().trim().to_string();
    if name.is_empty() {
        ui.toast(tr("Give the machine a name."), None);
        return;
    }
    let mut m = Machine::new("", &name);
    m.os = w.os.text().trim().to_string();
    m.cpus = w.cpus.value() as u32;
    m.memory_mb = (w.mem.value() * 1024.0) as u64;
    m.disks[0].size_gb = w.disk_gb.value() as u64;
    m.firmware = [Firmware::Uefi, Firmware::UefiSecureBoot, Firmware::Bios][w.firmware.get()];
    m.clipboard = w.clipboard.is_active();
    m.network = if w.isolated.is_active() { NetworkMode::None } else { NetworkMode::Nat };
    if w.share_downloads.is_active() {
        let d = dl_dir().display().to_string();
        m.shared.push(SharedFolder { tag: tag_for(&d), path: d, read_only: true });
    }
    w.busy.set(true);
    goto(ui, w, 2);
    let start = w.start_after.is_active();
    match w.origin.get() {
        Origin::Iso => {
            m.cdrom = w.iso.borrow().as_ref().map(|p| p.display().to_string());
            m.boot_cd_first = true;
            finish(ui, w, m, None, start);
        }
        Origin::Download => download_then(ui, w, m, start),
        Origin::Copy => {
            let src = w.copy_of.borrow().clone().and_then(|id| ui.machine(&id));
            match src {
                Some(src) if ui.state(&src.id) == super::RunState::Off => {
                    show_progress(ui, w, &[("copy", "accent", tr("Copying the disks"), String::new())], None);
                    let lib = ui.lib.clone();
                    let (u, w2) = (ui.clone(), w.clone());
                    background(
                        move || {
                            let mut c = lib.clone_machine(&src, &m.name)?;
                            c.cpus = m.cpus;
                            c.memory_mb = m.memory_mb;
                            c.os = m.os.clone();
                            c.clipboard = m.clipboard;
                            c.network = m.network;
                            lib.save(&c)?;
                            Ok(c)
                        },
                        move |r: Result<Machine, String>| done(&u, &w2, r, start),
                    );
                }
                _ => fail(ui, w, tr("Turn the machine off to copy it.").into()),
            }
        }
        Origin::Disk => {
            let Some(path) = w.disk.borrow().clone() else { return };
            show_progress(ui, w, &[("disk", "accent", tr("Converting the disk to qcow2"), String::new())], None);
            let lib = ui.lib.clone();
            let (u, w2) = (ui.clone(), w.clone());
            background(move || lib.import_disk(&path, m), move |r| done(&u, &w2, r, start));
        }
    }
}

fn show_progress(ui: &Rc<Ui>, w: &Rc<Wiz>, rows: &[(&str, &str, &str, String)], dl: Option<(f64, String)>) {
    let p = &w.progress;
    while let Some(c) = p.first_child() {
        p.remove(&c);
    }
    let top = hbox(16, "");
    let os = w.os.text().to_string();
    let sys = w.entry.get().map(|i| CATALOG[i].name.to_string()).unwrap_or(os);
    top.append(&os_logo(&sys, 56));
    let v = vbox(4, "");
    v.set_valign(Align::Center);
    let current = rows.iter().find(|r| r.1 == "accent").map(|r| r.2.to_string()).unwrap_or_default();
    v.append(&label(&current, "ka-titulo2"));
    if let Some((_, t)) = &dl {
        v.append(&label(t, "ka-fraco"));
    }
    top.append(&v);
    p.append(&top);
    if let Some((frac, _)) = dl {
        let h = hbox(0, "");
        h.set_margin_top(24);
        h.append(&label(tr("Download"), "ka-texto"));
        h.append(&spacer());
        h.append(&label(&format!("{:.0}%", frac * 100.0), "ka-fraco ka-texto-forte"));
        p.append(&h);
        let pb = gtk::ProgressBar::new();
        pb.set_fraction(frac);
        pb.set_margin_top(6);
        p.append(&pb);
    }
    let list = vbox(16, "");
    list.set_margin_top(24);
    for (g, t, txt, v) in rows {
        list.append(&progress_row(g, t, txt, v));
    }
    p.append(&list);
    let s = separator();
    s.set_margin_top(24);
    p.append(&s);
    let f = hbox(8, "");
    f.set_margin_top(14);
    f.append(&para(tr("You can close this window: the work goes on and tells you when it is done."), "ka-fraco"));
    p.append(&f);
    let _ = ui;
}

fn download_then(ui: &Rc<Ui>, w: &Rc<Wiz>, m: Machine, start: bool) {
    let e = CATALOG[w.entry.get().unwrap_or(0)];
    show_progress(ui, w, &[("check", "accent", tr("Finding the newest image"), String::new())], None);
    let (u, w2) = (ui.clone(), w.clone());
    let dir = images_dir(ui);
    background(
        move || catalog::resolve(&e),
        move |r| match r {
            Err(err) => fail(&u, &w2, err),
            Ok((url, file, sha)) => {
                let dest = dir.join(&file);
                // already downloaded and checked earlier
                if dest.exists() && catalog::sha256_file(&dest).ok().as_deref() == Some(sha.as_str()) {
                    let mut m = m;
                    m.cdrom = Some(dest.display().to_string());
                    m.boot_cd_first = true;
                    finish(&u, &w2, m, None, start);
                    return;
                }
                match Download::start(&url, &dest, &sha) {
                    Err(err) => fail(&u, &w2, err),
                    Ok(d) => {
                        *w2.download.borrow_mut() = Some(d);
                        let m = RefCell::new(Some(m));
                        let t0 = std::time::Instant::now();
                        let (u3, w3) = (u.clone(), w2.clone());
                        glib::timeout_add_local(std::time::Duration::from_millis(500), move || {
                            let mut dl = w3.download.borrow_mut();
                            let Some(d) = dl.as_mut() else { return glib::ControlFlow::Break };
                            let done_b = d.done_bytes();
                            let frac = if d.total > 0 { done_b as f64 / d.total as f64 } else { 0.0 };
                            let speed = done_b as f64 / t0.elapsed().as_secs_f64().max(0.5);
                            let left = if speed > 0.0 && d.total > done_b { ((d.total - done_b) as f64 / speed) as u64 } else { 0 };
                            let info = trf(
                                "from the official site · {a} of {b} · {s} · {l} left",
                                &[
                                    ("a", crate::model::bytes_label(done_b)),
                                    ("b", crate::model::bytes_label(d.total)),
                                    ("s", crate::perf::rate_label(speed)),
                                    ("l", format!("{} s", left)),
                                ],
                            );
                            match d.poll() {
                                None => {
                                    drop(dl);
                                    show_progress(
                                        &u3,
                                        &w3,
                                        &[
                                            ("check", "teal", tr("Disk space checked"), crate::model::bytes_label(u3.host.borrow().free_bytes)),
                                            (
                                                "download",
                                                "accent",
                                                &trf("Downloading {n}", &[("n", e.name.to_string())]),
                                                format!("{:.0}%", frac * 100.0),
                                            ),
                                            ("shield", "dim", tr("Check SHA-256"), tr("waiting").into()),
                                            ("disk", "dim", tr("Create the disk (qcow2)"), tr("waiting").into()),
                                            ("play", "dim", tr("Start and open the installation"), tr("waiting").into()),
                                        ],
                                        Some((frac, info)),
                                    );
                                    glib::ControlFlow::Continue
                                }
                                Some(Err(err)) => {
                                    *dl = None;
                                    drop(dl);
                                    fail(&u3, &w3, err);
                                    glib::ControlFlow::Break
                                }
                                Some(Ok(path)) => {
                                    *dl = None;
                                    drop(dl);
                                    if let Some(mut m) = m.borrow_mut().take() {
                                        m.cdrom = Some(path.display().to_string());
                                        m.boot_cd_first = true;
                                        finish(&u3, &w3, m, None, start);
                                    }
                                    glib::ControlFlow::Break
                                }
                            }
                        });
                    }
                }
            }
        },
    );
}

fn finish(ui: &Rc<Ui>, w: &Rc<Wiz>, m: Machine, _: Option<()>, start: bool) {
    show_progress(
        ui,
        w,
        &[
            (
                "check",
                "teal",
                tr("Image ready"),
                m.cdrom.as_ref().and_then(|p| std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().to_string())).unwrap_or_default(),
            ),
            ("disk", "accent", &trf("Creating the {n} GB disk (qcow2)", &[("n", m.disks[0].size_gb.to_string())]), String::new()),
            ("play", "dim", tr("Start and open the installation"), tr("waiting").into()),
        ],
        None,
    );
    let lib = ui.lib.clone();
    let (u, w2) = (ui.clone(), w.clone());
    background(move || lib.create(m), move |r| done(&u, &w2, r, start));
}

fn done(ui: &Rc<Ui>, w: &Rc<Wiz>, r: Result<Machine, String>, start: bool) {
    w.busy.set(false);
    match r {
        Ok(m) => {
            ui.reload();
            *ui.selected.borrow_mut() = Some(m.id.clone());
            ui.go("maquinas");
            ui.toast(&trf("“{n}” was created.", &[("n", m.name.clone())]), None);
            if start {
                ui.start(&m.id, true);
            }
        }
        Err(e) => fail(ui, w, e),
    }
}

fn fail(ui: &Rc<Ui>, w: &Rc<Wiz>, e: String) {
    w.busy.set(false);
    let p = &w.progress;
    while let Some(c) = p.first_child() {
        p.remove(&c);
    }
    p.append(&tile("alert", "red", 48));
    let t = label(tr("The machine was not created"), "ka-titulo2");
    t.set_margin_top(12);
    p.append(&t);
    let l = para(&e, "ka-texto2");
    l.set_margin_top(6);
    p.append(&l);
    let b = button(tr("Back"), "secundario");
    b.set_halign(Align::Start);
    b.set_margin_top(16);
    let (u, w2) = (ui.clone(), w.clone());
    b.connect_clicked(move |_| goto(&u, &w2, 1));
    p.append(&b);
}

#[cfg(test)]
mod tests {
    #[test]
    fn systems_are_recognised_from_file_names() {
        assert_eq!(super::guess_os("debian-13.2.0-amd64-netinst.iso"), "Debian 13");
        assert_eq!(super::guess_os("alpine-virt-3.24.4-x86_64.iso"), "Alpine 3.24.4");
        assert_eq!(super::guess_os("ubuntu-26.04.1-desktop-amd64.iso"), "Ubuntu 26.04.1");
        assert_eq!(super::guess_os("Fedora-Workstation-Live-43-1.6.x86_64.iso"), "Fedora 43");
        assert_eq!(super::guess_os("linuxmint-22.2-cinnamon-64bit.iso"), "Linux Mint 22");
        assert_eq!(super::guess_os("whatever.iso"), "");
    }
}
