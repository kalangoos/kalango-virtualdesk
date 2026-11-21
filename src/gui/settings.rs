//! Ajustes da máquina (frames "hardware" and "compartilhar"): the sections on the left; on the right the groups of
//! settings, saved as they change. Processors, memory and firmware apply at the next start (a notice says so while
//! the machine runs); USB, CD/DVD and the clipboard apply at once.

use super::library_page::cpus_label;
use super::widgets::*;
use super::{icons, vmwin, Change, RunState, Ui};
use crate::i18n::{tr, trf};
use crate::model::{memory_label, tag_for, Firmware, Machine, NetworkMode, PortForward, SharedFolder};
use crate::settings::Setting;
use gtk::prelude::*;
use gtk::{glib, Align};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const SECTIONS: &[(&str, &str, &str)] = &[
    ("info", "Geral", "General"),
    ("cpu", "hw", "Processor and memory"),
    ("disk", "hw", "Disks"),
    ("display", "hw", "Display"),
    ("layers", "hw", "Video and GPU"),
    ("power", "hw", "Start-up"),
    ("network", "share", "Network"),
    ("usb", "share", "USB"),
    ("folder", "share", "Shared folders"),
    ("clip", "share", "Clipboard"),
    ("volume", "share", "Sound and camera"),
    ("snapshot", "snap", "Snapshots"),
];

struct Page {
    banner: gtk::Box,
    title: gtk::Label,
    sub: gtk::Label,
    side: gtk::Box,
    content: gtk::Box,
    scroll: gtk::ScrolledWindow,
    section: RefCell<String>,
    building: Cell<bool>,
}

thread_local! {
    static PAGE: RefCell<Option<Rc<Page>>> = const { RefCell::new(None) };
}

pub fn open(ui: &Rc<Ui>, id: &str) {
    open_section(ui, id, "cpu");
}

/// Opens the settings of a machine at a section (its glyph: "cpu", "folder", "usb"…).
pub fn open_section(ui: &Rc<Ui>, id: &str, section: &str) {
    *ui.editing.borrow_mut() = Some(id.to_string());
    if let Some(p) = PAGE.with(|p| p.borrow().clone()) {
        *p.section.borrow_mut() = section.to_string();
        build(ui, &p);
    }
    ui.go("ajustes-maquina");
}

pub fn page(ui: &Rc<Ui>) -> gtk::Widget {
    let col = vbox(0, "ka-pagina");
    let h = hbox(8, "");
    let back = icon_button("back", "text", tr("Back to the machines"), "");
    let u = ui.clone();
    back.connect_clicked(move |_| u.go("maquinas"));
    back.set_valign(Align::Start);
    back.set_margin_top(2);
    h.append(&back);
    let t = vbox(4, "");
    let title = label("", "ka-titulo");
    let sub = label("", "ka-fraco");
    t.append(&title);
    t.append(&sub);
    h.append(&t);
    col.append(&h);
    let banner = vbox(0, "");
    banner.set_margin_top(16);
    banner.set_visible(false);
    col.append(&banner);
    let row = hbox(20, "");
    row.set_margin_top(20);
    row.set_vexpand(true);
    let side = vbox(4, "ka-secoes");
    side.set_size_request(260, -1);
    row.append(&side);
    let content = vbox(16, "");
    content.set_hexpand(true);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_child(Some(&content));
    scroll.set_hexpand(true);
    row.append(&scroll);
    col.append(&row);
    let p = Rc::new(Page { banner, title, sub, side, content, scroll, section: RefCell::new("cpu".into()), building: Cell::new(false) });
    PAGE.with(|x| *x.borrow_mut() = Some(p.clone()));
    {
        let p = p.clone();
        let last: RefCell<Option<(bool, usize)>> = RefCell::new(None);
        ui.on_change(move |ui, c| {
            if ui.page() != "ajustes-maquina" {
                return;
            }
            let Some(id) = ui.editing.borrow().clone() else { return };
            match c {
                Change::Machines => build(ui, &p),
                Change::Live => {
                    // rebuild only when the run state changes (the notice and live controls)
                    let key = (ui.state(&id) != RunState::Off, 0);
                    if last.borrow().as_ref() != Some(&key) {
                        *last.borrow_mut() = Some(key);
                        build(ui, &p);
                    }
                }
                _ => {}
            }
        });
    }
    col.upcast()
}

/// Applies a change through [`crate::settings::apply`] (the same path the agents and MCP tools take): saved,
/// applied at once when QEMU can, otherwise waiting for the next start (the banner on top says so).
fn set(ui: &Rc<Ui>, p: &Rc<Page>, s: Setting) {
    if p.building.get() {
        return;
    }
    let Some(id) = ui.editing.borrow().clone() else { return };
    let running = ui.state(&id) != RunState::Off;
    if running && crate::settings::live(&s) {
        // QEMU is asked: off the main thread
        let (lib, host, u, pp) = (ui.lib.clone(), ui.host.borrow().clone(), ui.clone(), p.clone());
        background(
            move || crate::settings::apply(&lib, &host, &id, s),
            move |r| {
                if let Err(e) = r {
                    u.toast(&e, None);
                }
                *u.machines.borrow_mut() = u.lib.list();
                build(&u, &pp);
            },
        );
        return;
    }
    let host = ui.host.borrow().clone();
    match crate::settings::apply(&ui.lib, &host, &id, s) {
        Ok(_) => {
            *ui.machines.borrow_mut() = ui.lib.list();
            banner(ui, p);
        }
        Err(e) => {
            ui.toast(&e, None);
            *ui.machines.borrow_mut() = ui.lib.list();
            build(ui, p);
        }
    }
}

/// A group whose title has a chip beside it (when its settings take effect), as the frames draw it.
fn group_with_chip(title: &str, when: &str, token: &str) -> gtk::Box {
    let g = group(title);
    if let Some(c) = g.first_child() {
        g.remove(&c);
        let h = hbox(8, "ka-caps-linha");
        c.set_margin_bottom(0);
        h.append(&c);
        h.append(&chip(when, token));
        h.set_margin_bottom(10);
        g.prepend(&h);
    }
    g
}

/// A chip next to a setting's title: "na hora", "ao religar" or "indisponível · why".
fn mark(row: &gtk::Box, kind: &str, why: &str) {
    let (t, tok) = match kind {
        "agora" => (tr("applies now").to_string(), "teal"),
        "religar" => (tr("at the next start").to_string(), "gold"),
        _ => (if why.is_empty() { tr("unavailable").to_string() } else { format!("{} · {why}", tr("unavailable")) }, "muted"),
    };
    let mut c = row.first_child();
    while let Some(w) = c {
        if let Some(v) = w.downcast_ref::<gtk::Box>() {
            if let Some(title) = v.first_child().and_downcast::<gtk::Label>() {
                v.remove(&title);
                title.set_hexpand(false);
                // next to the chip the title keeps its words (an ellipsized label shrinks to "…")
                title.set_ellipsize(gtk::pango::EllipsizeMode::None);
                let h = hbox(8, "");
                h.append(&title);
                h.append(&chip(&t, tok));
                v.prepend(&h);
                return;
            }
        }
        c = w.next_sibling();
    }
}

/// The notice on top: what waits for the next start, and the button that restarts the machine to apply it.
fn banner(ui: &Rc<Ui>, p: &Rc<Page>) {
    let b = &p.banner;
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
    let Some(id) = ui.editing.borrow().clone() else { return };
    let Some(m) = ui.machine(&id) else { return };
    let list = crate::settings::pending(&ui.lib, &m);
    b.set_visible(!list.is_empty());
    if list.is_empty() {
        return;
    }
    let text = if list.len() == 1 {
        trf("1 change applies at the next start: {l}.", &[("l", list.join(", "))])
    } else {
        trf("{n} changes apply at the next start: {l}.", &[("n", list.len().to_string()), ("l", list.join(", "))])
    };
    let (n, a, _) = notice("atencao", &text, Some(tr("Restart now")));
    if let Some(a) = a {
        let (u, id) = (ui.clone(), id.clone());
        a.connect_clicked(move |_| {
            let Some(m) = u.machine(&id) else { return };
            let host = u.host.borrow().clone();
            let idc = id.clone();
            u.act(
                &id,
                Some(tr("Restarting…")),
                move |l| crate::qemu::restart_with_new_settings(l, &m, &host, std::time::Duration::from_secs(60)).map(|_| ()),
                move |u| {
                    u.toast(&trf("{n} restarted with the new settings.", &[("n", u.machine(&idc).map(|m| m.name).unwrap_or_default())]), None);
                },
            );
        });
    }
    b.append(&n);
}

fn build(ui: &Rc<Ui>, p: &Rc<Page>) {
    let Some(id) = ui.editing.borrow().clone() else { return };
    let Some(m) = ui.machine(&id) else {
        ui.go("maquinas");
        return;
    };
    p.building.set(true);
    let (words, _, _) = super::library_page::state_words(ui, &m);
    p.title.set_text(&trf("Settings · {n}", &[("n", m.name.clone())]));
    p.sub.set_text(&match &m.sandbox_of {
        Some(t) => format!("{} › {} · {} · {}", tr("Machines"), m.name, trf("disposable copy of {t}", &[("t", t.clone())]), words.to_lowercase()),
        None => format!("{} › {} · {}", tr("Machines"), m.name, words.to_lowercase()),
    });
    let sec = p.section.borrow().clone();
    let group_of = SECTIONS.iter().find(|s| s.0 == sec).map(|s| s.1).unwrap_or("hw");
    // the sections (the Design System's Item lateral)
    while let Some(c) = p.side.first_child() {
        p.side.remove(&c);
    }
    for (g, grp, t) in SECTIONS {
        let b = gtk::Button::new();
        b.add_css_class("ka-item-lateral");
        let on = *g == sec;
        if on {
            b.add_css_class("ativo");
        }
        let r = hbox(12, "");
        let i = icons::icon(g, if on { "text" } else { "muted" }, 24);
        r.append(&i);
        r.append(&label(tr(t), if on { "ka-texto-forte" } else { "ka-texto" }));
        b.set_child(Some(&r));
        let (u, pp, gg, grp) = (ui.clone(), p.clone(), g.to_string(), *grp);
        b.connect_clicked(move |_| {
            if grp == "snap" {
                if let Some(id) = u.editing.borrow().clone() {
                    vmwin::open_snapshots(&u, &id);
                }
                return;
            }
            *pp.section.borrow_mut() = gg.clone();
            build(&u, &pp);
        });
        p.side.append(&b);
    }
    while let Some(c) = p.content.first_child() {
        p.content.remove(&c);
    }
    let running = ui.state(&id) != RunState::Off;
    match group_of {
        "Geral" => general(ui, p, &m),
        "share" => sharing(ui, p, &m, running),
        _ => hardware(ui, p, &m, running),
    }
    p.building.set(false);
    banner(ui, p);
    // the chosen section's group comes into view
    let target = SECTIONS.iter().find(|s| s.0 == sec).map(|s| tr(s.2).to_uppercase());
    if let Some(t) = target {
        let (sc, content) = (p.scroll.clone(), p.content.clone());
        glib::idle_add_local_once(move || {
            let mut c = content.first_child();
            while let Some(w) = c {
                if let Some(l) = w.first_child().and_downcast::<gtk::Label>() {
                    if l.text() == t {
                        if let Some(pt) = w.compute_point(&content, &gtk::graphene::Point::new(0.0, 0.0)) {
                            sc.vadjustment().set_value((pt.y() - 8.0).max(0.0) as f64);
                        }
                    }
                }
                c = w.next_sibling();
            }
        });
    }
}

fn switch(on: bool) -> gtk::Switch {
    let s = gtk::Switch::new();
    s.set_active(on);
    s.set_valign(Align::Center);
    s
}

fn general(ui: &Rc<Ui>, p: &Rc<Page>, m: &Machine) {
    let g = group(tr("General"));
    let (fb, e, _) = field(tr("Name"), &m.name, tr("Shown in the library and in the dock"), Some("display"));
    let (u, pp) = (ui.clone(), p.clone());
    e.connect_changed(move |e| {
        let t = e.text().trim().to_string();
        if !t.is_empty() {
            set(&u, &pp, Setting::Name(t));
        }
    });
    g.append(&fb);
    let (fb, e, _) = field(tr("System"), &m.os, "", Some("display"));
    fb.set_margin_top(12);
    let (u, pp) = (ui.clone(), p.clone());
    e.connect_changed(move |e| {
        let t = e.text().trim().to_string();
        set(&u, &pp, Setting::Os(t));
    });
    g.append(&fb);
    let info = label(&trf("Folder: {p}", &[("p", ui.lib.dir(&m.id).display().to_string())]), "ka-fraco2");
    info.set_margin_top(12);
    info.set_selectable(true);
    g.append(&info);
    p.content.append(&g);
    // a template for the agents' sandboxes (frame 36): copying it asks only the first time, any other machine every
    // time. A copy is never a template.
    if m.sandbox_of.is_none() {
        let s = group(tr("Agents' sandbox"));
        let sw = switch(m.template);
        let (u, pp) = (ui.clone(), p.clone());
        sw.connect_active_notify(move |s| {
            let on = s.is_active();
            set(&u, &pp, Setting::Template(on));
        });
        let r = setting_row(
            tr("Template for sandboxes"),
            tr("Agents may make disposable copies of this machine, asking only the first time. Copying a machine that is not a template asks every time."),
            Some("shield"),
            Some(sw.upcast_ref()),
        );
        mark(&r, "agora", "");
        group_add(&s, &r);
        p.content.append(&s);
    }
    let d = group(tr("Delete"));
    let r = setting_row(
        tr("Delete this machine"),
        tr("The disk, the snapshots and the settings go away."),
        None,
        Some(button(tr("Delete…"), "perigo").upcast_ref()),
    );
    if let Some(b) = r.last_child().and_downcast::<gtk::Button>() {
        let (u, id) = (ui.clone(), m.id.clone());
        b.connect_clicked(move |_| super::states::confirm_delete(&u, &id));
    }
    group_add(&d, &r);
    p.content.append(&d);
}

fn slider_row(title: &str, value: &str, s: &gtk::Scale, help: &str) -> gtk::Box {
    let v = vbox(6, "");
    let h = hbox(0, "");
    h.append(&label(title, "ka-texto-medio"));
    h.append(&spacer());
    h.append(&label(value, "ka-texto-forte"));
    v.append(&h);
    v.append(s);
    if !help.is_empty() {
        v.append(&label(help, "ka-fraco2"));
    }
    v
}

fn hardware(ui: &Rc<Ui>, p: &Rc<Page>, m: &Machine, running: bool) {
    let host = ui.host.borrow().clone();
    let _ = running;
    let g = group(tr("Processor and memory"));
    let cs = gtk::Scale::with_range(gtk::Orientation::Horizontal, 1.0, host.cpus.max(2) as f64, 1.0);
    cs.set_value(m.cpus as f64);
    cs.set_draw_value(false);
    let cl = trf("{n} of {t} cores", &[("n", m.cpus.to_string()), ("t", host.cpus.to_string())]);
    let row = slider_row(tr("Processors"), &cl, &cs, "");
    mark(&row, "religar", "");
    let (u, pp) = (ui.clone(), p.clone());
    let vl = row.first_child().and_then(|h| h.last_child()).and_downcast::<gtk::Label>().unwrap();
    let hc = host.cpus;
    cs.connect_value_changed(move |s| {
        let n = s.value() as u32;
        vl.set_text(&trf("{n} of {t} cores", &[("n", n.to_string()), ("t", hc.to_string())]));
        set(&u, &pp, Setting::Cpus(n));
    });
    g.append(&row);
    let ms = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.5, (host.memory_mb as f64 / 1024.0).floor().max(1.0), 0.5);
    ms.set_value(m.memory_mb as f64 / 1024.0);
    ms.set_draw_value(false);
    ms.add_css_class("ka-ouro");
    let used = ui.live.borrow().get(&m.id).filter(|_| running).map(|l| crate::model::bytes_label(l.hist.now().rss));
    let row = slider_row(
        tr("Memory"),
        &trf("{m} of {t}", &[("m", memory_label(m.memory_mb)), ("t", memory_label(host.memory_mb / 1024 * 1024))]),
        &ms,
        &match used {
            Some(u) => trf(
                "In use now: {u}. Above {h} this computer runs out of room.",
                &[("u", u), ("h", memory_label(host.memory_mb * 2 / 3 / 1024 * 1024))],
            ),
            None => trf("Above {h} this computer runs out of room.", &[("h", memory_label(host.memory_mb * 2 / 3 / 1024 * 1024))]),
        },
    );
    row.set_margin_top(14);
    mark(&row, "religar", "");
    let vl = row.first_child().and_then(|h| h.last_child()).and_downcast::<gtk::Label>().unwrap();
    let (u, pp) = (ui.clone(), p.clone());
    let hm = host.memory_mb;
    ms.connect_value_changed(move |s| {
        let mb = (s.value() * 1024.0) as u64;
        vl.set_text(&trf("{m} of {t}", &[("m", memory_label(mb)), ("t", memory_label(hm / 1024 * 1024))]));
        set(&u, &pp, Setting::MemoryMb(mb));
    });
    g.append(&row);
    let sw = switch(m.nested);
    let (u, pp) = (ui.clone(), p.clone());
    sw.connect_active_notify(move |s| {
        let on = s.is_active();
        set(&u, &pp, Setting::Nested(on));
    });
    let r = setting_row(tr("Nested virtualization"), tr("Run machines inside this machine"), None, Some(sw.upcast_ref()));
    mark(&r, "religar", "");
    r.set_margin_top(14);
    g.append(&r);
    p.content.append(&g);

    let g = group(tr("Disks"));
    for (i, d) in m.disks.iter().enumerate() {
        let path = ui.lib.disk_path(m, d);
        let info = crate::library::disk_info(&path).ok();
        let snaps_in_disk = !m.snapshots.is_empty();
        let grow = button(tr("Grow…"), "secundario");
        let r = setting_row(
            &trf(
                "{n} · {s} GB",
                &[
                    ("n", if i == 0 { tr("Main disk").to_string() } else { trf("Disk {n}", &[("n", (i + 1).to_string())]) }),
                    ("s", d.size_gb.to_string()),
                ],
            ),
            &trf(
                "{f} · uses {u} · virtio · discards free blocks (TRIM)",
                &[("f", d.format.clone()), ("u", info.map(|i| crate::model::bytes_label(i.actual_size)).unwrap_or_default())],
            ),
            Some("disk"),
            Some(grow.upcast_ref()),
        );
        if running {
            mark(&r, "nao", tr("turn it off"));
        }
        let (u, pp, id) = (ui.clone(), p.clone(), m.id.clone());
        grow.connect_clicked(move |_| {
            let Some(m) = u.machine(&id) else { return };
            if u.state(&id) != RunState::Off {
                u.toast(tr("Turn the machine off to grow its disk."), None);
                return;
            }
            if snaps_in_disk {
                u.toast(tr("A disk with snapshots cannot grow: delete them first."), None);
                return;
            }
            let new = m.disks[i].size_gb + 10;
            let host = u.host.borrow().clone();
            match crate::settings::apply(&u.lib, &host, &id, Setting::GrowDisk { index: i, gb: new }) {
                Ok(_) => {
                    *u.machines.borrow_mut() = u.lib.list();
                    u.toast(&trf("The disk now has {n} GB. Extend the partition inside the machine.", &[("n", new.to_string())]), None);
                    build(&u, &pp);
                }
                Err(e) => u.toast(&e, None),
            }
        });
        group_add(&g, &r);
    }
    let cd = m.cdrom.clone();
    let eject = button(if cd.is_some() { tr("Eject") } else { tr("Choose…") }, "secundario");
    let r = setting_row(
        &cd.as_ref()
            .and_then(|c| std::path::Path::new(c).file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_else(|| tr("CD/DVD empty").to_string()),
        tr("CD/DVD · read only"),
        Some("disc"),
        Some(eject.upcast_ref()),
    );
    mark(&r, "agora", "");
    let (u, pp, id) = (ui.clone(), p.clone(), m.id.clone());
    eject.connect_clicked(move |_| {
        let has = u.machine(&id).and_then(|m| m.cdrom).is_some();
        if has {
            set(&u, &pp, Setting::Cdrom(None));
            build(&u, &pp);
        } else {
            choose_iso(&u, &pp, &id);
        }
    });
    group_add(&g, &r);
    p.content.append(&g);

    let row2 = hbox(16, "");
    row2.set_homogeneous(true);
    let g = group(tr("Display"));
    let res = select(&[tr("Fit the window").to_string()], 0);
    res.set_sensitive(false);
    let r = setting_row(tr("Resolution"), tr("the machine's picture scales to the window"), None, Some(res.upcast_ref()));
    mark(&r, "nao", tr("the guest decides"));
    group_add(&g, &r);
    let card = match m.gpu {
        crate::model::GpuMode::Basic => ("virtio-vga", tr("2D")),
        crate::model::GpuMode::Shared3d => ("virtio-vga-gl", tr("shared 3D (virgl)")),
        crate::model::GpuMode::Dedicated => ("vfio-pci", tr("dedicated GPU")),
        crate::model::GpuMode::Partitioned => ("vfio-pci", tr("partitioned GPU")),
    };
    group_add(&g, &setting_row(tr("Video card"), card.1, None, Some(label(card.0, "ka-valor").upcast_ref())));
    let fs = switch(m.fullscreen_on_start);
    let (u, pp) = (ui.clone(), p.clone());
    fs.connect_active_notify(move |s| {
        let on = s.is_active();
        set(&u, &pp, Setting::FullscreenOnStart(on));
    });
    let r = setting_row(tr("Open in full screen"), "", None, Some(fs.upcast_ref()));
    mark(&r, "agora", "");
    group_add(&g, &r);
    row2.append(&g);
    let g = group(tr("Start-up"));
    let fw = select(
        &[tr("UEFI").to_string(), tr("UEFI + Secure Boot").to_string(), tr("BIOS").to_string()],
        match m.firmware {
            Firmware::Uefi => 0,
            Firmware::UefiSecureBoot => 1,
            Firmware::Bios => 2,
        },
    );
    fw.set_size_request(240, -1);
    let (u, pp) = (ui.clone(), p.clone());
    fw.connect_selected_notify(move |d| {
        let f = [Firmware::Uefi, Firmware::UefiSecureBoot, Firmware::Bios][d.selected().min(2) as usize];
        set(&u, &pp, Setting::Firmware(f));
    });
    let r = setting_row(tr("Firmware"), "", None, Some(fw.upcast_ref()));
    mark(&r, "religar", "");
    group_add(&g, &r);
    let cdf = switch(m.boot_cd_first);
    cdf.set_sensitive(m.cdrom.is_some());
    let (u, pp) = (ui.clone(), p.clone());
    cdf.connect_active_notify(move |s| {
        let on = s.is_active();
        set(&u, &pp, Setting::BootCdFirst(on));
    });
    let r = setting_row(tr("Start from the CD/DVD"), tr("while installing; then the disk"), None, Some(cdf.upcast_ref()));
    mark(&r, if m.cdrom.is_some() { "religar" } else { "nao" }, if m.cdrom.is_some() { "" } else { tr("no image in the drive") });
    group_add(&g, &r);
    let tpm = switch(false);
    tpm.set_sensitive(false);
    group_add(
        &g,
        &setting_row(
            tr("TPM 2.0"),
            if host.swtpm { tr("not offered yet") } else { tr("Needs swtpm on this computer") },
            None,
            Some(tpm.upcast_ref()),
        ),
    );
    row2.append(&g);
    p.content.append(&row2);
    // video and GPU (frame 17): the detection runs once, off the main thread
    let setter: Rc<dyn Fn(Setting)> = {
        let (u, pp) = (ui.clone(), p.clone());
        Rc::new(move |s| {
            set(&u, &pp, s);
            build(&u, &pp);
        })
    };
    super::gpu_page::section(ui, &p.content, m, setter, mark);
    if super::gpu_page::host().is_none() {
        let (u, pp) = (ui.clone(), p.clone());
        super::gpu_page::detect_later(move || build(&u, &pp));
    }
}

fn choose_iso(ui: &Rc<Ui>, p: &Rc<Page>, id: &str) {
    let f = gtk::FileDialog::new();
    f.set_title(tr("Choose an image"));
    let (u, pp, id) = (ui.clone(), p.clone(), id.to_string());
    f.open(Some(&ui.window), None::<&gtk::gio::Cancellable>, move |r| {
        if let Ok(file) = r {
            if let Some(path) = file.path() {
                let _ = &id;
                set(&u, &pp, Setting::Cdrom(Some(path.display().to_string())));
                build(&u, &pp);
            }
        }
    });
}

fn sharing(ui: &Rc<Ui>, p: &Rc<Page>, m: &Machine, running: bool) {
    // shared folders
    let g = group_with_chip(tr("Shared folders"), tr("at the next start"), "gold");
    if m.shared.is_empty() && m.sandbox_of.is_some() {
        let l = para(tr("None. A sandbox copy takes none of your folders; sharing one asks for your approval."), "ka-texto-medio");
        l.set_margin_bottom(8);
        g.append(&l);
    }
    for (i, s) in m.shared.iter().enumerate() {
        let r = hbox(10, "ka-poco ka-linha-pasta");
        r.append(&icons::icon("folder", "accent", 24));
        let v = vbox(2, "");
        v.set_hexpand(true);
        v.append(&line(&s.path, "ka-texto-medio"));
        v.append(&line(&trf("in the machine: tag “{t}”", &[("t", s.tag.clone())]), "ka-fraco2"));
        r.append(&v);
        let ro = gtk::Button::new();
        ro.add_css_class("ka-chip-botao");
        ro.set_child(Some(&chip(if s.read_only { tr("read only") } else { tr("read and write") }, if s.read_only { "gold" } else { "muted" })));
        let (u, pp, tag, ro_now) = (ui.clone(), p.clone(), s.tag.clone(), s.read_only);
        ro.connect_clicked(move |_| {
            let _ = i;
            set(&u, &pp, Setting::SharedReadOnly(tag.clone(), !ro_now));
            build(&u, &pp);
        });
        r.append(&ro);
        let del = icon_button("trash", "muted", tr("Remove"), "");
        let (u, pp, tag2) = (ui.clone(), p.clone(), s.tag.clone());
        del.connect_clicked(move |_| {
            set(&u, &pp, Setting::RemoveShared(tag2.clone()));
            build(&u, &pp);
        });
        r.append(&del);
        r.set_margin_bottom(8);
        g.append(&r);
    }
    let add = link(tr("+ Add folder"));
    let (u, pp) = (ui.clone(), p.clone());
    add.connect_clicked(move |_| {
        let f = gtk::FileDialog::new();
        f.set_title(tr("Folder to share"));
        let (u2, p2) = (u.clone(), pp.clone());
        f.select_folder(Some(&u.window), None::<&gtk::gio::Cancellable>, move |r| {
            if let Ok(file) = r {
                if let Some(path) = file.path() {
                    let s = path.display().to_string();
                    let taken: Vec<String> = u2
                        .editing
                        .borrow()
                        .clone()
                        .and_then(|id| u2.machine(&id))
                        .map(|m| m.shared.iter().map(|x| x.tag.clone()).collect())
                        .unwrap_or_default();
                    let mut tag = tag_for(&s);
                    let mut n = 2;
                    while taken.contains(&tag) {
                        tag = format!("{}_{n}", tag_for(&s));
                        n += 1;
                    }
                    // a new folder starts read only: writing is a choice made afterwards
                    set(&u2, &p2, Setting::AddShared(SharedFolder { path: s.clone(), tag, read_only: true }));
                    build(&u2, &p2);
                }
            }
        });
    });
    g.append(&add);
    if let Some(s) = m.shared.first() {
        let c = caps(tr("To mount it in the machine's Linux"));
        c.set_margin_top(16);
        c.set_margin_bottom(8);
        g.append(&c);
        let code = hbox(8, "ka-codigo");
        let v = vbox(4, "");
        v.set_hexpand(true);
        let cmd = format!("sudo mkdir -p /mnt/{t} && sudo mount -t 9p -o trans=virtio,version=9p2000.L {t} /mnt/{t}", t = s.tag);
        let l = label(&cmd, "ka-mono");
        l.set_selectable(true);
        l.set_wrap(true);
        v.append(&l);
        v.append(&label(tr("# unmount it before a snapshot with memory"), "ka-mono ka-comentario"));
        code.append(&v);
        let cp = icon_button("copy", "muted", tr("Copy"), "");
        cp.connect_clicked(move |b| {
            b.clipboard().set_text(&cmd);
            if let Some(i) = b.child().and_downcast::<gtk::Image>() {
                icons::set(&i, "check", "teal", 24);
                let i2 = i.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(1200), move || icons::set(&i2, "copy", "muted", 24));
            }
        });
        code.append(&cp);
        g.append(&code);
    }
    p.content.append(&g);

    // clipboard
    let g = group(tr("Clipboard"));
    let cs = switch(m.clipboard);
    let (u, pp, id) = (ui.clone(), p.clone(), m.id.clone());
    cs.connect_active_notify(move |s| {
        let on = s.is_active();
        let _ = &id;
        set(&u, &pp, Setting::Clipboard(on));
    });
    let clip_sub = if m.sandbox_of.is_some() { tr("Off in the copy; turning it on asks your approval when an agent asks") } else { tr("Text both ways") };
    let r = setting_row(tr("Copy and paste between this computer and the machine"), clip_sub, None, Some(cs.upcast_ref()));
    mark(&r, "agora", "");
    group_add(&g, &r);
    let agent_state = if !running {
        tr("checked while the machine runs").to_string()
    } else if !ui.live.borrow().get(&m.id).map(|l| l.agent).unwrap_or(false) {
        tr("install spice-vdagent in the machine").to_string()
    } else {
        tr("guest agent answers").to_string()
    };
    group_add(&g, &setting_row(tr("spice-vdagent in the machine"), "", None, Some(label(&agent_state, "ka-valor").upcast_ref())));
    p.content.append(&g);

    let row2 = hbox(16, "");
    row2.set_homogeneous(true);
    // USB
    let g = group(tr("USB"));
    // a sandbox copy takes no device of this computer (the settings refuse it): it says so instead of the list
    let devs: Vec<_> = if m.sandbox_of.is_some() {
        let r = hbox(10, "");
        r.append(&icons::icon("shield", "teal", 24));
        let v = vbox(2, "");
        v.append(&line(tr("A sandbox copy takes no device of this computer."), "ka-texto"));
        v.append(&para(tr("No pen drive, camera or microphone: what it runs was chosen by an agent."), "ka-fraco2"));
        r.append(&v);
        g.append(&r);
        vec![]
    } else {
        crate::qemu::host_usb().into_iter().filter(|u| !u.hub && u.vendor != "1d6b").collect()
    };
    let devs_empty_ok = m.sandbox_of.is_some();
    if devs.is_empty() && !devs_empty_ok {
        g.append(&label(tr("No USB device plugged in."), "ka-fraco"));
    }
    let mut any_denied = false;
    for d in devs {
        let on = m.usb.iter().any(|x| x.vendor == d.vendor && x.product == d.product);
        any_denied |= !d.writable;
        let s = switch(on);
        s.set_sensitive(d.writable);
        let (u, pp, id) = (ui.clone(), p.clone(), m.id.clone());
        let dd = d.clone();
        s.connect_active_notify(move |s| {
            let want = s.is_active();
            let _ = &id;
            set(&u, &pp, Setting::Usb { vendor: dd.vendor.clone(), product: dd.product.clone(), name: dd.name.clone(), on: want });
        });
        let sub = format!("{}:{}{}", d.vendor, d.product, if on { format!(" · {}", tr("connected")) } else { String::new() });
        let r = setting_row(&d.name, &sub, Some(if d.name.to_lowercase().contains("cam") { "camera" } else { "usb" }), Some(s.upcast_ref()));
        if d.writable {
            mark(&r, "agora", "");
        } else {
            mark(&r, "nao", tr("no permission"));
        }
        group_add(&g, &r);
    }
    if any_denied {
        let l = para(tr("Greyed out: this user cannot open those devices (/dev/bus/usb). A udev rule for the plugdev group allows it."), "ka-fraco2");
        l.set_margin_top(12);
        g.append(&l);
    }
    row2.append(&g);
    // network
    let g = group(tr("Network"));
    // the three modes, in this order in the selector (the Design System's "Seletor")
    const MODES: [NetworkMode; 3] = [NetworkMode::Nat, NetworkMode::InternetOnly, NetworkMode::None];
    let mode = select(
        &[tr("Internet and home network").to_string(), tr("Internet only").to_string(), tr("No network").to_string()],
        MODES.iter().position(|x| *x == m.network).unwrap_or(0),
    );
    mode.set_size_request(200, -1);
    let (u, pp) = (ui.clone(), p.clone());
    mode.connect_selected_notify(move |d| {
        let n = MODES.get(d.selected() as usize).copied().unwrap_or_default();
        set(&u, &pp, Setting::Network(n));
        build(&u, &pp);
    });
    let what = match m.network {
        NetworkMode::Nat => tr("Reaches the internet, your home network and this computer"),
        NetworkMode::InternetOnly => tr("Without your home network and this computer"),
        NetworkMode::None => tr("No connection; the cable is unplugged"),
    };
    let r = setting_row(tr("Mode"), what, None, Some(mode.upcast_ref()));
    mark(&r, "religar", "");
    group_add(&g, &r);
    if m.network != NetworkMode::None {
        // the caption and its chip "applies now" (frames 09 and 34)
        let c = hbox(8, "");
        c.append(&caps(&if m.network == NetworkMode::InternetOnly {
            format!("{} · {}", tr("Forwarded ports"), tr("on this computer only"))
        } else {
            tr("Forwarded ports").to_string()
        }));
        c.append(&chip(tr("applies now"), "teal"));
        c.set_margin_top(14);
        c.set_margin_bottom(8);
        g.append(&c);
        if m.forwards.is_empty() {
            let l = label(tr("None."), "ka-texto-medio");
            l.set_margin_bottom(8);
            g.append(&l);
        }
        for (i, f) in m.forwards.iter().enumerate() {
            let r = hbox(10, "ka-poco ka-linha-porta");
            r.append(&label(&format!("{} {} → {}", f.proto.to_uppercase(), f.host, f.guest), "ka-mono"));
            r.append(&line(&f.label, "ka-fraco"));
            let del = icon_button("trash", "muted", tr("Remove"), "");
            let (u, pp, fp, fh) = (ui.clone(), p.clone(), f.proto.clone(), f.host);
            del.connect_clicked(move |_| {
                let _ = i;
                set(&u, &pp, Setting::RemoveForward { proto: fp.clone(), host: fh });
                build(&u, &pp);
            });
            r.append(&del);
            r.set_margin_bottom(6);
            g.append(&r);
        }
        let add = hbox(8, "");
        let hp = gtk::SpinButton::with_range(1024.0, 65535.0, 1.0);
        hp.add_css_class("ka-numero");
        hp.set_value(2222.0 + m.forwards.len() as f64);
        let gp = gtk::SpinButton::with_range(1.0, 65535.0, 1.0);
        gp.add_css_class("ka-numero");
        gp.set_value(22.0);
        add.append(&label(tr("This computer"), "ka-fraco"));
        add.append(&hp);
        add.append(&label("→", "ka-fraco"));
        add.append(&gp);
        // the editor shows when asked ("+ Forward port", as frames 09 and 34 draw it)
        add.set_visible(false);
        let open = link(tr("+ Forward port"));
        {
            let (add, me) = (add.clone(), open.clone());
            open.connect_clicked(move |_| {
                add.set_visible(true);
                me.set_visible(false);
            });
        }
        let b = button(tr("Forward"), "");
        let (u, pp) = (ui.clone(), p.clone());
        b.connect_clicked(move |_| {
            let (h, gg) = (hp.value() as u16, gp.value() as u16);
            set(
                &u,
                &pp,
                Setting::AddForward(PortForward {
                    proto: "tcp".into(),
                    host: h,
                    guest: gg,
                    label: if gg == 22 { "SSH".into() } else { String::new() },
                }),
            );
            build(&u, &pp);
        });
        add.append(&b);
        g.append(&open);
        g.append(&add);
    }
    // "internet only" at work: what the machine tried to reach and was refused, since it started
    if m.network == NetworkMode::InternetOnly && running {
        let (n, places) = refused(&ui.lib, &m.id);
        let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
        sep.set_margin_top(14);
        sep.set_margin_bottom(10);
        g.append(&sep);
        let r = hbox(10, "");
        r.append(&icons::icon("shield", "teal", 24));
        let v = vbox(2, "");
        v.append(&line(
            &refused_label(n),
            "ka-texto",
        ));
        if !places.is_empty() {
            v.append(&line(&places, "ka-fraco2"));
        }
        r.append(&v);
        g.append(&r);
    }
    row2.append(&g);
    p.content.append(&row2);
    // sound
    let g = group(tr("Sound and camera"));
    let snd = switch(m.sound);
    let (u, pp) = (ui.clone(), p.clone());
    snd.connect_active_notify(move |s| {
        let on = s.is_active();
        set(&u, &pp, Setting::Sound(on));
    });
    let r = setting_row(tr("Machine sound"), tr("plays on this computer's speakers"), Some("volume"), Some(snd.upcast_ref()));
    mark(&r, "religar", "");
    group_add(&g, &r);
    let mic = switch(m.microphone);
    let (u, pp) = (ui.clone(), p.clone());
    mic.connect_active_notify(move |s| {
        let on = s.is_active();
        set(&u, &pp, Setting::Microphone(on));
    });
    let r = setting_row(tr("Microphone"), tr("the machine hears this computer's microphone"), Some("mic"), Some(mic.upcast_ref()));
    mark(&r, "religar", "");
    group_add(&g, &r);
    let _ = cpus_label;
    p.content.append(&g);
}

/// The "internet only" guard's log of a running machine: how many calls it refused, and where they went (the first
/// three places; this computer's own 127.0.0.1 is 10.0.2.2 inside the machine).
pub fn refused(lib: &crate::library::Library, id: &str) -> (usize, String) {
    let text = std::fs::read_to_string(crate::qemu::run_paths(lib, id).dir.join("rede-bloqueada.log")).unwrap_or_default();
    refused_summary(&text)
}

/// "Nothing tried…", "1 attempt…", "3 attempts…".
pub fn refused_label(n: usize) -> String {
    match n {
        0 => tr("Nothing tried to reach your home network since it started").to_string(),
        1 => tr("1 attempt to reach your home network refused since it started").to_string(),
        _ => trf("{n} attempts to reach your home network refused since it started", &[("n", n.to_string())]),
    }
}

fn refused_summary(text: &str) -> (usize, String) {
    let mut places: Vec<String> = vec![];
    let mut n = 0;
    for l in text.lines() {
        let Some(ip) = l.split_whitespace().nth(1) else { continue };
        n += 1;
        let p = if ip.starts_with("127.") || ip == "::1" { format!("10.0.2.2 ({})", tr("this computer")) } else { ip.to_string() };
        if !places.contains(&p) {
            places.push(p);
        }
    }
    let more = places.len().saturating_sub(3);
    places.truncate(3);
    let mut s = places.join(", ");
    if more > 0 {
        s.push_str(&trf(" and {n} more", &[("n", more.to_string())]));
    }
    (n, s)
}

#[cfg(test)]
mod refused_tests {
    #[test]
    fn the_guard_log_is_summed_up() {
        let log = "1 192.168.0.1 80\n2 127.0.0.1 18977\n3 127.0.0.1 53\n4 169.254.169.254 80\n5 10.0.0.1 80\n6 172.17.0.1 80\n";
        let (n, s) = super::refused_summary(log);
        assert_eq!(n, 6);
        assert!(s.starts_with("192.168.0.1, 10.0.2.2 ("), "{s}");
        assert!(s.contains("169.254.169.254") && !s.contains("10.0.0.1"), "{s}");
        assert_eq!(super::refused_summary(""), (0, String::new()));
        assert_eq!(super::refused_label(1), "1 attempt to reach your home network refused since it started");
        assert!(super::refused_label(3).starts_with("3 attempts"));
        assert_eq!(
            crate::i18n::catalog(Some("pt_BR"))["1 attempt to reach your home network refused since it started"],
            "1 tentativa de alcançar a rede de casa recusada desde que ligou"
        );
    }
}
