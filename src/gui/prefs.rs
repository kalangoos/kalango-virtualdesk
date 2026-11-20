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
            &ui.lib.root.display().to_string(),
            &trf("{s} free", &[("s", crate::model::bytes_label(ui.host.borrow().free_bytes))]),
            Some("folder"),
            Some(open.upcast_ref()),
        ),
    );
    col.append(&g);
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
