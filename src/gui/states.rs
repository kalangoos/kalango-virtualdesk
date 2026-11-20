//! The states of frame "Estados (vazio, sem KVM, ligando)": no machine yet, no access to KVM, and the dialogs
//! (delete, go back to a snapshot, about).

use super::widgets::*;
use super::{icons, wizard, Ui};
use crate::i18n::{tr, trf};
use gtk::prelude::*;
use gtk::{gdk, glib, Align};
use std::rc::Rc;

fn check_row(ok: bool, text: &str) -> gtk::Box {
    let r = hbox(6, "");
    r.append(&icons::icon(if ok { "check" } else { "info" }, if ok { "teal" } else { "muted" }, 24));
    r.append(&label(text, if ok { "ka-texto2" } else { "ka-fraco" }));
    r
}

/// The host's checklist (KVM, QEMU, space, TPM).
pub fn checklist(ui: &Rc<Ui>) -> gtk::Box {
    let h = ui.host.borrow();
    let v = vbox(4, "");
    v.append(&check_row(h.kvm, if h.kvm { tr("Virtualization (KVM) available") } else { tr("No access to KVM") }));
    v.append(&check_row(
        h.qemu.is_some(),
        &h.qemu
            .as_ref()
            .map(|q| trf("QEMU {v} installed", &[("v", q.clone())]))
            .unwrap_or_else(|| tr("QEMU not installed (qemu-system-x86)").to_string()),
    ));
    v.append(&check_row(
        h.ovmf_code.is_some(),
        if h.ovmf_code.is_some() { tr("UEFI firmware installed") } else { tr("UEFI firmware missing (ovmf) · BIOS still works") },
    ));
    v.append(&check_row(h.free_bytes > 10 << 30, &trf("{s} free for disks", &[("s", crate::model::bytes_label(h.free_bytes))])));
    v.append(&check_row(h.swtpm, if h.swtpm { tr("swtpm (TPM) installed") } else { tr("swtpm (TPM) not installed · optional") }));
    v
}

pub fn empty(ui: &Rc<Ui>) -> gtk::Widget {
    let v = vbox(8, "ka-pagina");
    v.set_valign(Align::Center);
    v.set_halign(Align::Center);
    let ill = hbox(0, "ka-ilustracao");
    ill.set_size_request(96, 96);
    ill.set_halign(Align::Center);
    let logo = gtk::Image::from_paintable(Some(
        &gdk::Texture::from_bytes(&glib::Bytes::from_static(include_bytes!("../../assets/icons/hicolor/128x128/apps/os.kalango.VirtualDesk.png")))
            .expect("icon"),
    ));
    logo.set_pixel_size(60);
    logo.set_hexpand(true);
    ill.append(&logo);
    ill.set_hexpand(false);
    v.append(&ill);
    let t = label(tr("No machine yet"), "ka-titulo2");
    t.set_halign(Align::Center);
    t.set_margin_top(16);
    v.append(&t);
    let s = label(tr("A virtual machine is a whole computer inside a window: try systems without fear of breaking this one."), "ka-fraco");
    s.set_wrap(true);
    s.set_max_width_chars(48);
    s.set_justify(gtk::Justification::Center);
    s.set_halign(Align::Center);
    v.append(&s);
    let b = button(tr("Create the first machine"), "primario");
    b.set_halign(Align::Center);
    b.set_margin_top(24);
    let u = ui.clone();
    b.connect_clicked(move |_| wizard::start(&u, None));
    v.append(&b);
    let b2 = button(tr("Download a free system"), "plano");
    b2.set_halign(Align::Center);
    let u = ui.clone();
    b2.connect_clicked(move |_| wizard::start(&u, Some("baixar")));
    v.append(&b2);
    let c = caps(tr("This computer is ready"));
    c.set_margin_top(48);
    v.append(&c);
    v.append(&checklist(ui));
    v.upcast()
}

pub fn no_kvm(ui: &Rc<Ui>) -> gtk::Widget {
    let v = vbox(8, "ka-pagina");
    v.set_valign(Align::Center);
    v.set_halign(Align::Center);
    v.set_size_request(520, -1);
    v.append(&tile("alert", "red", 48));
    let t = label(tr("No access to virtualization"), "ka-titulo2");
    t.set_margin_top(12);
    v.append(&t);
    v.append(&para(tr("Your user cannot use /dev/kvm. Machines still start, but emulated: about 10 times slower."), "ka-fraco"));
    let c = caps(tr("To allow it (asks for your password)"));
    c.set_margin_top(16);
    v.append(&c);
    let code = vbox(4, "ka-codigo");
    code.append(&label("sudo usermod -aG kvm $USER", "ka-mono"));
    code.append(&label(tr("# then log out and in again"), "ka-mono ka-comentario"));
    v.append(&code);
    let row = hbox(8, "");
    row.set_margin_top(12);
    let again = button(tr("Check again"), "primario");
    let u = ui.clone();
    again.connect_clicked(move |_| {
        let h = crate::library::Host::detect(&u.lib);
        let ok = h.kvm;
        *u.host.borrow_mut() = h;
        if ok {
            u.go("maquinas");
        } else {
            u.toast(tr("Still no access to KVM."), None);
        }
    });
    row.append(&again);
    let anyway = button(tr("Continue without KVM"), "secundario");
    let u = ui.clone();
    anyway.connect_clicked(move |_| u.go("maquinas"));
    row.append(&anyway);
    v.append(&row);
    let sc = gtk::ScrolledWindow::new();
    sc.set_child(Some(&v));
    sc.upcast()
}

/// A small dialog over the window: title, text, buttons (the last is the main action).
pub fn dialog(ui: &Rc<Ui>, title: &str, text: &str, cancel: &str, ok: &str, danger: bool, f: impl Fn(&Rc<Ui>) + 'static) {
    let veil = vbox(0, "ka-veu");
    let d = vbox(12, "ka-dialogo");
    d.set_size_request(420, -1);
    d.set_halign(Align::Center);
    d.set_valign(Align::Center);
    d.set_vexpand(true);
    d.append(&label(title, "ka-titulo3"));
    d.append(&para(text, "ka-texto2"));
    let r = hbox(8, "");
    r.set_halign(Align::End);
    r.set_margin_top(8);
    let c = button(cancel, "secundario");
    let o = button(ok, if danger { "perigo" } else { "primario" });
    r.append(&c);
    r.append(&o);
    d.append(&r);
    let a = animated(&d);
    veil.append(&a);
    a.entrar((0.0, 12.0), 0.96);
    ui.overlay.add_overlay(&veil);
    let (ov, v2) = (ui.overlay.clone(), veil.clone());
    c.connect_clicked(move |_| ov.remove_overlay(&v2));
    let (ov, v2, u) = (ui.overlay.clone(), veil.clone(), ui.clone());
    o.connect_clicked(move |_| {
        ov.remove_overlay(&v2);
        f(&u);
    });
    ui.window.present();
}

pub fn confirm_delete(ui: &Rc<Ui>, id: &str) {
    let Some(m) = ui.machine(id) else { return };
    let size = crate::model::bytes_label(ui.lib.used_bytes(id));
    let id = id.to_string();
    dialog(
        ui,
        &trf("Delete “{n}”?", &[("n", m.name.clone())]),
        &trf("The disk, its snapshots and settings ({s}) will be deleted from this computer. This cannot be undone.", &[("s", size)]),
        tr("Cancel"),
        tr("Delete"),
        true,
        move |u| {
            if crate::qemu::is_running(&u.lib, &id) {
                let _ = crate::qemu::kill(&u.lib, &id);
            }
            if let Some(w) = u.vm_windows.borrow_mut().remove(&id) {
                w.close();
            }
            match u.lib.delete(&id) {
                Ok(()) => u.reload(),
                Err(e) => u.toast(&e, None),
            }
        },
    );
}

pub fn confirm_restore(ui: &Rc<Ui>, id: &str, tag: &str) {
    let Some(m) = ui.machine(id) else { return };
    let Some(s) = m.snapshot(tag).cloned() else { return };
    let (id, tag) = (id.to_string(), tag.to_string());
    dialog(
        ui,
        &trf("Go back to “{n}”?", &[("n", s.name.clone())]),
        if s.with_memory {
            tr("What happened in the machine after this snapshot is lost (take a snapshot first if you want to keep it). It comes back running.")
        } else {
            tr("What happened in the machine after this snapshot is lost (take a snapshot first if you want to keep it). The machine restarts from the disk.")
        },
        tr("Cancel"),
        tr("Go back"),
        false,
        move |u| u.restore_snapshot(&id, &tag),
    );
}

pub fn about(ui: &Rc<Ui>) {
    dialog(
        ui,
        "Kalango VirtualDesk",
        &trf("Version {v} · virtual machines on QEMU/KVM · GPL-3.0-or-later", &[("v", env!("CARGO_PKG_VERSION").to_string())]),
        tr("Close"),
        tr("OK"),
        false,
        |_| {},
    );
}
