//! Ajustes › Vídeo e GPU (frames 17–18): what this computer offers, the three ways a machine can use a GPU, and the
//! system's approval to reserve a card or turn the IOMMU on (kalangod does the privileged part).

use super::widgets::*;
use super::{icons, Ui};
use crate::gpu;
use crate::i18n::{tr, trf};
use crate::model::{GpuMode, Machine};
use crate::settings::Setting;
use gtk::prelude::*;
use gtk::Align;
use std::rc::Rc;
use std::sync::OnceLock;

static HOST: OnceLock<gpu::Host> = OnceLock::new();

/// The detection, once per run (it asks QEMU and lspci).
pub fn host() -> Option<&'static gpu::Host> {
    HOST.get()
}

pub fn detect_later(done: impl FnOnce() + 'static) {
    if HOST.get().is_some() {
        done();
        return;
    }
    background(
        || {
            let mut h = gpu::detect();
            gpu::name_cards(&mut h);
            h
        },
        move |h| {
            let _ = HOST.set(h);
            done();
        },
    );
}

/// The section, appended to `content`. `set` applies a setting (the settings page's own path).
pub fn section(ui: &Rc<Ui>, content: &gtk::Box, m: &Machine, set: Rc<dyn Fn(Setting)>, chip_for: fn(&gtk::Box, &str, &str)) {
    let g = group(tr("Video and GPU"));
    content.append(&g);
    let Some(h) = host() else {
        g.append(&para(tr("Looking at this computer's GPUs…"), "ka-fraco"));
        return;
    };
    // what this computer has
    g.append(&caps(tr("This computer")));
    let det = gtk::FlowBox::new();
    det.set_selection_mode(gtk::SelectionMode::None);
    det.set_min_children_per_line(1);
    det.set_max_children_per_line(3);
    det.set_column_spacing(24);
    det.set_row_spacing(6);
    det.set_margin_top(8);
    let free: Vec<&gpu::Card> = h.cards.iter().filter(|c| gpu::dedicated_unavailable(h, c).is_none()).collect();
    let parts: Vec<(String, &gpu::Card)> = h.cards.iter().filter_map(|c| gpu::partitions(c).map(|p| (p, c))).collect();
    let cards_text = h
        .cards
        .iter()
        .map(|c| {
            format!(
                "{} ({})",
                c.name,
                if c.drives_display {
                    tr("screen")
                } else if free.iter().any(|f| f.addr == c.addr) {
                    tr("free")
                } else {
                    tr("busy")
                }
            )
        })
        .collect::<Vec<_>>()
        .join(" · ");
    let lines = [
        (
            h.qemu_virgl,
            if h.qemu_virgl {
                tr("QEMU with virgl: OpenGL in the machine").to_string()
            } else {
                tr("This QEMU has no virgl (virtio-vga-gl).").to_string()
            },
        ),
        (h.qemu_venus, gpu::venus_note(h)),
        (
            h.iommu_on,
            if h.iommu_on {
                trf("IOMMU on · {n} groups", &[("n", std::fs::read_dir("/sys/kernel/iommu_groups").map(|r| r.count()).unwrap_or(0).to_string())])
            } else {
                tr("IOMMU off").to_string()
            },
        ),
        (!h.cards.is_empty(), trf("{n} GPU: {l}", &[("n", h.cards.len().to_string()), ("l", cards_text)])),
        (
            !parts.is_empty(),
            if parts.is_empty() {
                tr("No GPU that can be partitioned (SR-IOV or vGPU)").to_string()
            } else {
                parts.iter().map(|(p, c)| format!("{}: {p}", c.name)).collect::<Vec<_>>().join(" · ")
            },
        ),
    ];
    for (ok, t) in lines {
        let r = hbox(8, "");
        r.append(&icons::icon(if ok { "check" } else { "info" }, if ok { "teal" } else { "muted" }, 24));
        r.append(&line(&t, if ok { "ka-texto2" } else { "ka-fraco" }));
        det.insert(&r, -1);
    }
    g.append(&det);

    // the three ways
    let c = caps(tr("How the machine uses the GPU"));
    c.set_margin_top(18);
    g.append(&c);
    let modes = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    modes.set_homogeneous(true);
    modes.set_margin_top(10);
    let shared_why = gpu::shared_unavailable(h);
    let free_name = free.first().map(|c| trf("{n} free", &[("n", c.name.clone())]));
    let opts: [(GpuMode, &str, String, &str, String, bool, &str); 4] = [
        (GpuMode::Basic, tr("Simple (2D)"), tr("virtio-vga · no 3D; works everywhere").to_string(), "muted", tr("2D").to_string(), true, "display"),
        (
            GpuMode::Shared3d,
            tr("Shared (3D)"),
            tr("virgl · the GPU stays with this computer and the other machines").to_string(),
            "teal",
            if shared_why.is_none() { tr("Recommended").to_string() } else { tr("unavailable").to_string() },
            shared_why.is_none(),
            "cpu",
        ),
        (
            GpuMode::Dedicated,
            tr("Dedicated (passthrough)"),
            tr("the machine gets a whole GPU (VFIO) · almost native speed").to_string(),
            "gold",
            free_name.clone().unwrap_or_else(|| tr("no free GPU").to_string()),
            free_name.is_some(),
            "cpu",
        ),
        (
            GpuMode::Partitioned,
            tr("Partitioned"),
            tr("a slice of a GPU (SR-IOV or vGPU) · several machines at once").to_string(),
            "muted",
            if parts.is_empty() { tr("unavailable").to_string() } else { tr("available").to_string() },
            !parts.is_empty(),
            "layers",
        ),
    ];
    for (mode, title, sub, tok, chip_text, ok, glyph) in opts {
        let b = gtk::Button::new();
        b.add_css_class("ka-modo-gpu");
        let sel = m.gpu == mode;
        if sel {
            b.add_css_class("ativo");
        }
        let v = vbox(6, "");
        let top = hbox(8, "");
        let t = hbox(0, "ka-modo-icone");
        t.add_css_class(&color_class(tok));
        let ic = icons::icon(glyph, tok, 24);
        ic.set_hexpand(true);
        t.append(&ic);
        t.set_hexpand(false);
        top.append(&t);
        top.append(&spacer());
        let ch = chip(&chip_text, tok);
        ch.set_valign(Align::Start);
        top.append(&ch);
        v.append(&top);
        let tl = line(title, if ok { "ka-texto-forte" } else { "ka-fraco" });
        tl.set_margin_top(6);
        v.append(&tl);
        v.append(&para(&sub, "ka-fraco2"));
        b.set_child(Some(&v));
        b.set_sensitive(ok || sel);
        let (set, dev) = (set.clone(), free.first().map(|c| c.addr.clone()).or_else(|| parts.first().map(|(_, c)| c.addr.clone())));
        b.connect_clicked(move |_| {
            if !sel {
                set(Setting::Gpu(mode, if matches!(mode, GpuMode::Dedicated | GpuMode::Partitioned) { dev.clone() } else { None }));
            }
        });
        modes.append(&b);
    }
    g.append(&modes);

    // shared 3D
    let sg = group(tr("Shared (3D)"));
    sg.set_margin_top(16);
    let on = gtk::Switch::new();
    on.set_active(m.gpu == GpuMode::Shared3d);
    on.set_valign(Align::Center);
    on.set_sensitive(shared_why.is_none());
    {
        let set = set.clone();
        on.connect_active_notify(move |s| set(Setting::Gpu(if s.is_active() { GpuMode::Shared3d } else { GpuMode::Basic }, None)));
    }
    let node = gpu::render_node(h).map(|p| p.display().to_string()).unwrap_or_default();
    let r = setting_row(
        tr("OpenGL in the machine (virgl)"),
        &trf("virtio-vga-gl · drawn by this computer's GPU ({n})", &[("n", node)]),
        None,
        Some(on.upcast_ref()),
    );
    match &shared_why {
        None => chip_for(&r, "religar", ""),
        Some(w) => chip_for(&r, "nao", w),
    }
    group_add(&sg, &r);
    let venus = gtk::Switch::new();
    venus.set_sensitive(false);
    venus.set_valign(Align::Center);
    let r = setting_row(tr("Vulkan in the machine (Venus)"), &gpu::venus_note(h), None, Some(venus.upcast_ref()));
    chip_for(&r, "nao", if h.qemu_venus { "" } else { tr("old QEMU") });
    group_add(&sg, &r);
    content.append(&sg);

    // dedicated
    let dg = group(tr("Dedicated (VFIO passthrough)"));
    dg.set_margin_top(16);
    for c in &h.cards {
        let r = hbox(12, "ka-linha-gpu");
        let why = gpu::dedicated_unavailable(h, c);
        r.append(&icons::icon("cpu", if why.is_none() { "text" } else { "muted" }, 24));
        let v = vbox(2, "");
        v.set_hexpand(true);
        let top = hbox(8, "");
        top.append(&line(&c.name, if why.is_none() { "ka-texto-forte" } else { "ka-fraco" }));
        match &why {
            Some(w) if c.drives_display => {
                let _ = w;
                top.append(&chip(&format!("{} · {}", tr("unavailable"), tr("used by the screen")), "muted"));
            }
            Some(w) => top.append(&chip(&format!("{} · {w}", tr("unavailable")), "muted")),
            None => top.append(&chip(tr("at the next start"), "gold")),
        }
        v.append(&top);
        let mut parts = vec![trf("IOMMU group {g}", &[("g", c.iommu_group.map(|g| g.to_string()).unwrap_or_else(|| "—".into()))])];
        parts.push(format!("{} {}", tr("video"), c.addr.trim_start_matches("0000:")));
        for (a, class) in &c.group_devices {
            parts.push(format!("{} {}", if class.starts_with("0x0403") { tr("audio") } else { tr("device") }, a.trim_start_matches("0000:")));
        }
        parts.push(format!("{} {}", tr("driver"), c.driver));
        if c.drives_display {
            parts.push(tr("shows this computer's screen").to_string());
        }
        v.append(&line(&parts.join(" · "), "ka-fraco2"));
        r.append(&v);
        if why.is_none() {
            let b = button(tr("Reserve for the machine"), "secundario");
            b.set_valign(Align::Center);
            let (u, card, name) = (ui.clone(), c.clone(), m.name.clone());
            b.connect_clicked(move |_| reserve_dialog(&u, &card, &name));
            r.append(&b);
        }
        dg.append(&r);
    }
    if !h.iommu_on {
        let (n, a, _) = notice("atencao", tr("Passthrough needs the IOMMU, which is off on this computer."), Some(tr("Turn on the IOMMU")));
        if let Some(a) = a {
            let (u, args) = (ui.clone(), gpu::iommu_args(h).to_string());
            a.connect_clicked(move |_| iommu_dialog(&u, &args));
        }
        n.set_margin_top(10);
        dg.append(&n);
    }
    if h.cards.iter().any(|c| c.drives_display) {
        let (n, _, _) = notice(
            "atencao",
            tr("Passing the GPU that shows the screen would leave this computer without a picture: VirtualDesk does not offer it."),
            None,
        );
        n.set_margin_top(10);
        dg.append(&n);
    }
    content.append(&dg);
}

/// A dialog in the shape of frame 18: what will happen, step by step; the steps marked "kalangod" are the system's.
fn steps_dialog(ui: &Rc<Ui>, title: &str, sub: &str, steps: &[(String, String, bool)], ok: &str, tone: &str, f: impl Fn(&Rc<Ui>) + 'static) {
    let veil = vbox(0, "ka-veu");
    let d = vbox(12, "ka-dialogo");
    d.set_size_request(640, -1);
    d.set_halign(Align::Center);
    d.set_valign(Align::Center);
    d.set_vexpand(true);
    let h = hbox(12, "");
    let t = hbox(0, "ka-modo-icone");
    t.add_css_class(&color_class(tone));
    let ic = icons::icon("shield", tone, 24);
    ic.set_hexpand(true);
    t.append(&ic);
    t.set_hexpand(false);
    t.set_valign(Align::Start);
    h.append(&t);
    let v = vbox(4, "");
    v.append(&para(title, "ka-titulo3"));
    v.append(&para(sub, "ka-fraco"));
    h.append(&v);
    d.append(&h);
    for (i, (a, b, sys)) in steps.iter().enumerate() {
        let r = hbox(12, "ka-passo-dialogo");
        let n = hbox(0, "ka-passo-num");
        n.set_size_request(22, 22);
        n.set_valign(Align::Center);
        let l = label(&(i + 1).to_string(), "ka-passo-numero");
        l.set_hexpand(true);
        n.append(&l);
        r.append(&n);
        let v = vbox(2, "");
        v.set_hexpand(true);
        v.append(&line(a, "ka-texto-forte"));
        v.append(&line(b, "ka-fraco2"));
        r.append(&v);
        if *sys {
            r.append(&chip("kalangod", "accent"));
        }
        d.append(&r);
    }
    let foot = hbox(8, "");
    foot.set_halign(Align::End);
    foot.set_margin_top(8);
    let no = button(tr("Not now"), "plano");
    let yes = button(ok, "primario");
    foot.append(&no);
    foot.append(&yes);
    d.append(&foot);
    veil.append(&d);
    ui.overlay.add_overlay(&veil);
    {
        let (o, v) = (ui.overlay.clone(), veil.clone());
        no.connect_clicked(move |_| o.remove_overlay(&v));
    }
    {
        let (o, v, u) = (ui.overlay.clone(), veil.clone(), ui.clone());
        yes.connect_clicked(move |_| {
            o.remove_overlay(&v);
            f(&u);
        });
    }
}

fn reserve_dialog(ui: &Rc<Ui>, c: &gpu::Card, machine: &str) {
    let mut fns = vec![c.addr.trim_start_matches("0000:").to_string()];
    fns.extend(c.group_devices.iter().map(|(a, _)| a.trim_start_matches("0000:").to_string()));
    let steps = vec![
        (
            trf("Release the video and audio from the {d} driver", &[("d", c.driver.clone())]),
            trf("{f} · the whole IOMMU group", &[("f", fns.join(" and "))]),
            true,
        ),
        (tr("Give them to vfio-pci").to_string(), tr("only while the machine runs").to_string(), true),
        (
            trf("Start {m} with the GPU", &[("m", machine.to_string())]),
            tr("-device vfio-pci · a monitor on that GPU shows the machine").to_string(),
            false,
        ),
        (
            trf("When it turns off: give it back to {d}", &[("d", c.driver.clone())]),
            tr("stays in the timeline · Undo brings it back at once").to_string(),
            false,
        ),
    ];
    let addr = c.addr.clone();
    steps_dialog(
        ui,
        &trf("Reserve {g} for {m}?", &[("g", c.name.clone()), ("m", machine.to_string())]),
        tr("The system takes the GPU from this computer's driver and gives it to the machine. When the machine turns off, it comes back."),
        &steps,
        tr("Approve and start"),
        "accent",
        move |u| {
            let a = addr.clone();
            let u2 = u.clone();
            u.toast(tr("kalangod asks for your approval on the system's screen."), None);
            background(
                move || crate::agent::call_tool("gpu.vfio_reservar", serde_json::json!({ "endereco": a })),
                move |r: Result<String, String>| match r {
                    Ok(s) => u2.toast(&s, None),
                    Err(e) => u2.toast(&e, None),
                },
            );
        },
    );
}

fn iommu_dialog(ui: &Rc<Ui>, args: &str) {
    let steps = vec![
        (trf("Add {a}", &[("a", args.to_string())]), tr("in /etc/default/grub · a copy is kept to undo").to_string(), true),
        (tr("Update GRUB").to_string(), "update-grub".to_string(), true),
        (tr("Restart when you want").to_string(), tr("nothing changes until the restart").to_string(), false),
    ];
    steps_dialog(
        ui,
        tr("Turn the IOMMU on in this computer?"),
        tr("GPU passthrough needs the IOMMU. The system adds an option to the start-up line and asks you to restart."),
        &steps,
        tr("Approve"),
        "gold",
        move |u| {
            let u2 = u.clone();
            u.toast(tr("kalangod asks for your approval on the system's screen."), None);
            background(
                || crate::agent::call_tool("gpu.iommu_ligar", serde_json::json!({})),
                move |r: Result<String, String>| match r {
                    Ok(s) => u2.toast(&s, None),
                    Err(e) => u2.toast(&e, None),
                },
            );
        },
    );
}

thread_local! {
    static LOAD: std::cell::RefCell<std::collections::HashMap<String, (std::time::Instant, Option<u32>, bool)>> = Default::default();
}

/// "GPU RTX 3090 · 12%" for a machine that uses a GPU (the window's and the performance page's line). The load is
/// read off the main thread, at most every 3 s.
pub fn usage_text(ui: &Ui, m: &Machine) -> Option<String> {
    if m.gpu == GpuMode::Basic {
        return None;
    }
    let Some(h) = host() else {
        detect_later(|| {});
        return None;
    };
    let node = ui.host.borrow().render_node.clone();
    let card = match m.gpu {
        GpuMode::Shared3d => h.cards.iter().find(|c| c.render_node.is_some() && c.render_node == node).or(h.cards.first()),
        _ => h.cards.iter().find(|c| Some(&c.addr) == m.gpu_device.as_ref()),
    }?
    .clone();
    let key = card.addr.clone();
    let (stale, load) = LOAD.with(|l| {
        let l = l.borrow();
        match l.get(&key) {
            Some((t, v, busy)) => (t.elapsed().as_secs() >= 3 && !busy, *v),
            None => (true, None),
        }
    });
    if stale {
        LOAD.with(|l| {
            let prev = l.borrow().get(&key).and_then(|x| x.1);
            l.borrow_mut().insert(key.clone(), (std::time::Instant::now(), prev, true));
        });
        let c2 = card.clone();
        background(
            move || gpu::load(&c2),
            move |v| {
                LOAD.with(|l| {
                    l.borrow_mut().insert(key, (std::time::Instant::now(), v, false));
                })
            },
        );
    }
    let short = card.name.split('[').nth(1).map(|s| s.trim_end_matches(']').to_string()).unwrap_or(card.name.clone());
    Some(match load {
        Some(p) => trf("GPU {g} · {p}%", &[("g", short), ("p", p.to_string())]),
        None => trf("GPU {g}", &[("g", short)]),
    })
}
