//! The windows, in GTK 4 and the KalangoOS look (Design System page "27 · Kalango VirtualDesk"): the main window
//! with the rail (machines, systems to download, apps of the machines, performance, settings), the bar (search or
//! request, menu, window buttons) and the pages; and one window per running machine with its screen.
//!
//! The machines live in [`crate::library`]; their run state is polled once a second on a worker thread (pid files,
//! QMP, /proc) so the windows never wait on a machine.

pub mod agente;
pub mod apps;
pub mod display;
pub mod gpu_page;
pub mod icons;
pub mod integrado;
pub mod library_page;
pub mod perf_page;
pub mod prefs;
pub mod roteiro;
pub mod settings;
pub mod states;
pub mod theme;
pub mod vmwin;
pub mod widgets;
pub mod wizard;

use crate::i18n::{tr, trf};
use crate::library::{Host, Library};
use crate::model::Machine;
use crate::{perf, qemu};
use gtk::prelude::*;
use gtk::{gdk, gio, glib, Align, Orientation};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use widgets::{hbox, label, vbox};

pub const APP_ID: &str = "os.kalango.VirtualDesk";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// machines added, removed, renamed or their settings changed
    Machines,
    /// run states, measurements, pictures
    Live,
    /// the window's width class
    Layout,
    /// the selected machine
    Selection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Wide,
    Medium,
    Narrow,
}

pub fn layout_for(width: i32) -> Layout {
    if width >= 1280 {
        Layout::Wide
    } else if width >= 900 {
        Layout::Medium
    } else {
        Layout::Narrow
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    Off,
    Running,
    Paused,
    /// an action is under way ("Ligando…", "Salvando o estado…")
    Busy,
}

/// What is known about a machine right now.
#[derive(Default)]
pub struct Live {
    pub pid: Option<i32>,
    pub qemu_status: Option<String>,
    pub busy: Option<String>,
    pub hist: perf::History,
    pub since: Option<u64>,
    pub thumb: Option<gdk::Texture>,
    pub thumb_mtime: Option<std::time::SystemTime>,
    pub agent: bool,
    pub ip: Option<String>,
}

impl Live {
    pub fn state(&self) -> RunState {
        if self.busy.is_some() {
            RunState::Busy
        } else if self.pid.is_none() {
            RunState::Off
        } else if self.qemu_status.as_deref() == Some("paused") {
            RunState::Paused
        } else {
            RunState::Running
        }
    }
}

pub const RAIL: &[(&str, &str, &str)] = &[
    ("maquinas", "display", "Machines"),
    ("sistemas", "download", "Systems to download"),
    ("apps", "apps", "Apps of the machines"),
    ("desempenho", "cpu", "Performance"),
    ("ajustes", "gear", "Settings"),
];

pub struct Ui {
    pub app: gtk::Application,
    pub window: gtk::ApplicationWindow,
    pub stack: gtk::Stack,
    pub overlay: gtk::Overlay,
    pub search: gtk::Entry,
    pub lib: Library,
    pub host: RefCell<Host>,
    pub machines: RefCell<Vec<Machine>>,
    pub live: RefCell<HashMap<String, Live>>,
    pub selected: RefCell<Option<String>>,
    /// the machine the settings page shows
    pub editing: RefCell<Option<String>>,
    pub vm_windows: RefCell<HashMap<String, gtk::Window>>,
    /// machines in integrated mode
    pub integrated: RefCell<HashMap<String, Rc<integrado::Session>>>,
    /// what the agent did in this session ("Feito pelo agente")
    pub agent_results: RefCell<Vec<agente::AgentResult>>,
    rail: RefCell<Vec<(String, gtk::Button)>>,
    page: RefCell<String>,
    layout: Cell<Layout>,
    on_change: RefCell<Vec<Box<dyn Fn(&Rc<Ui>, Change)>>>,
    on_page: RefCell<Vec<Box<dyn Fn(&Rc<Ui>, &str)>>>,
    toast_box: gtk::Box,
    polling: Cell<bool>,
    poll_count: Cell<u64>,
}

impl Ui {
    pub fn changed(self: &Rc<Self>, c: Change) {
        let list = self.on_change.take();
        for f in &list {
            f(self, c);
        }
        let mut cur = self.on_change.borrow_mut();
        let new = std::mem::take(&mut *cur);
        *cur = list;
        cur.extend(new);
    }

    pub fn on_change(&self, f: impl Fn(&Rc<Ui>, Change) + 'static) {
        self.on_change.borrow_mut().push(Box::new(f));
    }

    pub fn on_page(&self, f: impl Fn(&Rc<Ui>, &str) + 'static) {
        self.on_page.borrow_mut().push(Box::new(f));
    }

    pub fn layout(&self) -> Layout {
        self.layout.get()
    }

    pub fn page(&self) -> String {
        self.page.borrow().clone()
    }

    pub fn machine(&self, id: &str) -> Option<Machine> {
        self.machines.borrow().iter().find(|m| m.id == id).cloned()
    }

    pub fn state(&self, id: &str) -> RunState {
        self.live.borrow().get(id).map(|l| l.state()).unwrap_or(RunState::Off)
    }

    /// Shows a page.
    pub fn go(self: &Rc<Self>, page: &str) {
        let mut target = page.to_string();
        if target == "maquinas" && self.machines.borrow().is_empty() {
            target = "vazio".into();
        }
        if self.stack.child_by_name(&target).is_none() {
            return;
        }
        self.stack.set_transition_type(
            if matches!(target.as_str(), "nova" | "ajustes-maquina") || matches!(self.page().as_str(), "nova" | "ajustes-maquina") {
                gtk::StackTransitionType::SlideLeftRight
            } else {
                gtk::StackTransitionType::Crossfade
            },
        );
        self.stack.set_visible_child_name(&target);
        *self.page.borrow_mut() = target.clone();
        let rail_page = match target.as_str() {
            "nova" | "ajustes-maquina" | "vazio" | "sem-kvm" => "maquinas",
            p => p,
        };
        for (id, b) in self.rail.borrow().iter() {
            let on = id == rail_page;
            if on {
                b.add_css_class("ativo");
            } else {
                b.remove_css_class("ativo");
            }
            if let Some(img) = b.child().and_downcast::<gtk::Image>() {
                let glyph = RAIL.iter().find(|r| r.0 == id).map(|r| r.1).unwrap_or("display");
                icons::set(&img, glyph, "text", 24);
            }
        }
        let list = self.on_page.take();
        for f in &list {
            f(self, &target);
        }
        let mut cur = self.on_page.borrow_mut();
        let new = std::mem::take(&mut *cur);
        *cur = list;
        cur.extend(new);
    }

    /// Reads the library again (after creating, deleting, changing a machine).
    pub fn reload(self: &Rc<Self>) {
        *self.machines.borrow_mut() = self.lib.list();
        if self.selected.borrow().as_ref().is_some_and(|s| self.machine(s).is_none()) {
            *self.selected.borrow_mut() = None;
        }
        self.changed(Change::Machines);
        // the library and its empty state swap as machines come and go
        if matches!(self.page().as_str(), "vazio" | "maquinas") {
            self.go("maquinas");
        }
    }

    /// Saves a changed machine and tells the pages.
    pub fn save_machine(self: &Rc<Self>, m: &Machine) {
        if let Err(e) = self.lib.save(m) {
            self.toast(&e, None);
        }
        self.reload();
    }

    /// A short message at the bottom (the Design System's Toast); rises with the rápida spring, goes in 5 s.
    pub fn toast(self: &Rc<Self>, text: &str, action: Option<(&str, Box<dyn Fn(&Rc<Ui>)>)>) {
        // the same words go to the log (tests and support read them there)
        eprintln!("aviso: {text}");
        toast_in(
            &self.toast_box,
            text,
            action.map(|(a, f)| {
                let u = self.clone();
                (a.to_string(), Box::new(move || f(&u)) as Box<dyn Fn()>)
            }),
        );
    }

    pub fn set_busy(self: &Rc<Self>, id: &str, what: Option<&str>) {
        self.live.borrow_mut().entry(id.to_string()).or_default().busy = what.map(String::from);
        self.changed(Change::Live);
    }

    /// Starts a machine (resuming a saved state), then opens its window.
    pub fn start(self: &Rc<Self>, id: &str, open_window: bool) {
        let Some(m) = self.machine(id) else { return };
        if self.state(id) != RunState::Off {
            if open_window {
                vmwin::open(self, id);
            }
            return;
        }
        let problems = m.problems(self.host.borrow().cpus, self.host.borrow().memory_mb);
        if let Some(p) = problems.first() {
            self.toast(
                p,
                Some((
                    tr("Settings"),
                    Box::new({
                        let id = id.to_string();
                        move |u: &Rc<Ui>| settings::open(u, &id)
                    }),
                )),
            );
            return;
        }
        self.set_busy(id, Some(tr("Starting…")));
        let lib = self.lib.clone();
        let host = self.host.borrow().clone();
        let u = self.clone();
        let id = id.to_string();
        widgets::background(
            move || qemu::start_or_resume(&lib, &m, &host),
            move |r| {
                u.set_busy(&id, None);
                match r {
                    Ok(notes) => {
                        if let Some(mut m) = u.machine(&id) {
                            m.last_run = Some(crate::model::now());
                            m.saved_state = false;
                            let _ = u.lib.save(&m);
                        }
                        u.reload();
                        u.poll_now();
                        for n in notes {
                            u.toast(&n, None);
                        }
                        if open_window {
                            vmwin::open(&u, &id);
                        }
                    }
                    Err(e) => u.toast(&e, None),
                }
            },
        );
    }

    /// Runs a machine action on a worker thread; `busy` shows while it runs; errors become a toast.
    pub fn act(
        self: &Rc<Self>,
        id: &str,
        busy: Option<&str>,
        work: impl FnOnce(&Library) -> Result<(), String> + Send + 'static,
        after: impl FnOnce(&Rc<Ui>) + 'static,
    ) {
        if busy.is_some() {
            self.set_busy(id, busy);
        }
        let lib = self.lib.clone();
        let u = self.clone();
        let id = id.to_string();
        let had_busy = busy.is_some();
        widgets::background(
            move || work(&lib),
            move |r| {
                if had_busy {
                    u.set_busy(&id, None);
                }
                match r {
                    Ok(()) => after(&u),
                    Err(e) => u.toast(&e, None),
                }
                u.poll_now();
            },
        );
    }

    pub fn pause(self: &Rc<Self>, id: &str) {
        let i = id.to_string();
        self.act(id, None, move |l| qemu::pause(l, &i), |_| {});
    }

    pub fn resume(self: &Rc<Self>, id: &str) {
        let i = id.to_string();
        self.act(id, None, move |l| qemu::resume(l, &i), |_| {});
    }

    pub fn shutdown(self: &Rc<Self>, id: &str) {
        let i = id.to_string();
        self.act(id, None, move |l| qemu::shutdown(l, &i), |u| u.toast(tr("The machine was asked to shut down."), None));
    }

    pub fn turn_off(self: &Rc<Self>, id: &str) {
        let i = id.to_string();
        self.act(id, Some(tr("Turning off…")), move |l| qemu::kill(l, &i), |_| {});
    }

    pub fn reset(self: &Rc<Self>, id: &str) {
        let i = id.to_string();
        self.act(id, None, move |l| qemu::reset(l, &i), |_| {});
    }

    pub fn save_state(self: &Rc<Self>, id: &str) {
        let Some(m) = self.machine(id) else { return };
        let i = id.to_string();
        self.act(
            id,
            Some(tr("Saving the state…")),
            move |l| qemu::save_state_and_close(l, &m),
            move |u| {
                if let Some(mut m) = u.machine(&i) {
                    m.saved_state = true;
                    u.save_machine(&m);
                }
                u.toast(tr("State saved: the machine continues from here next time."), None);
            },
        );
    }

    /// Takes a snapshot named `name`, with a picture of the screen.
    pub fn snapshot(self: &Rc<Self>, id: &str, name: &str) {
        let Some(m) = self.machine(id) else { return };
        let tag = m.next_snapshot_tag();
        let name = name.to_string();
        let lib = self.lib.clone();
        let u = self.clone();
        let idc = id.to_string();
        self.set_busy(id, Some(tr("Taking snapshot…")));
        widgets::background(
            {
                let tag = tag.clone();
                move || {
                    let pic = lib.dir(&m.id).join("snapshots").join(format!("{tag}.png"));
                    let running = qemu::is_running(&lib, &m.id);
                    if running {
                        let _ = qemu::screenshot(&lib, &m.id, &pic);
                    } else if lib.dir(&m.id).join("thumb.png").exists() {
                        let _ = std::fs::create_dir_all(pic.parent().unwrap());
                        let _ = std::fs::copy(lib.dir(&m.id).join("thumb.png"), &pic);
                    }
                    let r = qemu::snapshot_save(&lib, &m, &tag);
                    if r.is_err() {
                        let _ = std::fs::remove_file(&pic);
                    }
                    r
                }
            },
            move |r| {
                u.set_busy(&idc, None);
                match r {
                    Ok(with_memory) => {
                        if let Some(mut m) = u.machine(&idc) {
                            let parent = m.current_snapshot.clone();
                            m.snapshots.push(crate::model::Snapshot {
                                tag: tag.clone(),
                                name: name.clone(),
                                parent,
                                created: crate::model::now(),
                                with_memory,
                                description: String::new(),
                            });
                            m.current_snapshot = Some(tag.clone());
                            u.save_machine(&m);
                            let size = crate::library::disk_info(&u.lib.disk_path(&m, &m.disks[0]))
                                .map(|i| crate::model::bytes_label(i.actual_size))
                                .unwrap_or_default();
                            let idd = idc.clone();
                            let tg = tag.clone();
                            u.toast(
                                &trf("Snapshot “{n}” saved · disk now {s}", &[("n", name.clone()), ("s", size)]),
                                Some((tr("Undo"), Box::new(move |u: &Rc<Ui>| u.delete_snapshot(&idd, &tg)))),
                            );
                        }
                    }
                    Err(e) => u.toast(&e, None),
                }
            },
        );
    }

    pub fn restore_snapshot(self: &Rc<Self>, id: &str, tag: &str) {
        let Some(m) = self.machine(id) else { return };
        let Some(s) = m.snapshot(tag).cloned() else { return };
        let host = self.host.borrow().clone();
        let t = tag.to_string();
        let idc = id.to_string();
        self.act(id, Some(tr("Going back…")), move |l| qemu::snapshot_load(l, &m, &host, &t, s.with_memory), {
            let tag = tag.to_string();
            move |u| {
                if let Some(mut m) = u.machine(&idc) {
                    m.current_snapshot = Some(tag.clone());
                    m.saved_state = false;
                    u.save_machine(&m);
                }
                u.toast(tr("The machine is back at the snapshot."), None);
            }
        });
    }

    pub fn delete_snapshot(self: &Rc<Self>, id: &str, tag: &str) {
        let Some(m) = self.machine(id) else { return };
        let t = tag.to_string();
        let idc = id.to_string();
        let tag = tag.to_string();
        self.act(
            id,
            Some(tr("Deleting snapshot…")),
            move |l| qemu::snapshot_delete(l, &m, &t),
            move |u| {
                if let Some(mut m) = u.machine(&idc) {
                    m.forget_snapshot(&tag);
                    let _ = std::fs::remove_file(u.lib.dir(&idc).join("snapshots").join(format!("{tag}.png")));
                    u.save_machine(&m);
                }
            },
        );
    }

    /// Polls now instead of waiting for the next second.
    pub fn poll_now(self: &Rc<Self>) {
        poll(self);
    }
}

pub fn toast_in(boxx: &gtk::Box, text: &str, action: Option<(String, Box<dyn Fn()>)>) {
    let t = hbox(10, "ka-toast");
    t.set_size_request(380, -1);
    let ic = icons::icon("check", "teal", 24);
    t.append(&ic);
    let l = widgets::para(text, "ka-toast-texto");
    t.append(&l);
    if let Some((a, f)) = action {
        let b = gtk::Button::new();
        b.add_css_class("ka-toast-acao");
        b.set_child(Some(&gtk::Label::new(Some(&a))));
        b.set_valign(Align::Center);
        let t2 = t.clone();
        b.connect_clicked(move |_| {
            f();
            t2.set_visible(false);
        });
        t.append(&b);
    }
    let close = widgets::icon_button("close", "dim", "", "");
    close.set_size_request(24, 24);
    t.append(&close);
    let anim = widgets::animated(&t);
    boxx.append(&anim);
    anim.entrar((0.0, 24.0), 1.0);
    let weak = anim.downgrade();
    let tb = boxx.clone();
    let go = move || {
        if let Some(a) = weak.upgrade() {
            let tb = tb.clone();
            let a2 = a.clone();
            a.sair((0.0, 24.0), 1.0, move || {
                if a2.parent().is_some() {
                    tb.remove(&a2)
                }
            });
        }
    };
    let go2 = go.clone();
    close.connect_clicked(move |_| go2());
    glib::timeout_add_seconds_local_once(5, go);
}

/// One poll result per machine.
struct Polled {
    id: String,
    pid: Option<i32>,
    status: Option<String>,
    sample: Option<perf::Sample>,
    agent: Option<(bool, Option<String>)>,
}

fn poll(ui: &Rc<Ui>) {
    if ui.polling.replace(true) {
        return;
    }
    let n = ui.poll_count.get();
    ui.poll_count.set(n + 1);
    let lib = ui.lib.clone();
    let ids: Vec<(String, bool)> =
        ui.machines.borrow().iter().map(|m| (m.id.clone(), ui.live.borrow().get(&m.id).map(|l| l.agent).unwrap_or(false))).collect();
    let u = ui.clone();
    widgets::background(
        move || {
            let mut out = vec![];
            for (id, had_agent) in ids {
                let pid = qemu::running_pid(&lib, &id);
                let mut status = None;
                let mut sample = None;
                let mut agent = None;
                if let Some(p) = pid {
                    if let Ok(mut q) = qemu::qmp(&lib, &id) {
                        q.set_timeout(std::time::Duration::from_millis(800));
                        status = q.status().ok();
                    }
                    sample = perf::sample(p);
                    // agent and network: every 2 s when known, every 10 s to discover it
                    if (had_agent && n.is_multiple_of(2)) || n.is_multiple_of(10) {
                        let ok = crate::guest::available(&lib, &id);
                        let ip = if ok { crate::guest::ipv4(&lib, &id) } else { None };
                        agent = Some((ok, ip));
                        if ok {
                            if let (Some(s), Some((rx, tx))) = (sample.as_mut(), crate::guest::net_counters(&lib, &id)) {
                                s.net_rx = Some(rx);
                                s.net_tx = Some(tx);
                            }
                        }
                    }
                    // a fresh picture of the screen every 3 s while it runs
                    if n.is_multiple_of(3) && status.as_deref() == Some("running") {
                        let pic = lib.dir(&id).join("thumb.png");
                        let tmp = lib.dir(&id).join(".thumb.png");
                        if qemu::screenshot(&lib, &id, &tmp).is_ok() {
                            let _ = std::fs::rename(&tmp, &pic);
                        }
                    }
                }
                out.push(Polled { id, pid, status, sample, agent });
            }
            out
        },
        move |res| {
            u.polling.set(false);
            let cpus = u.host.borrow().cpus;
            let mut stopped = vec![];
            {
                let mut live = u.live.borrow_mut();
                for p in res {
                    let l = live.entry(p.id.clone()).or_default();
                    if l.pid.is_some() && p.pid.is_none() {
                        stopped.push(p.id.clone());
                        l.hist = perf::History::default();
                        l.since = None;
                        l.agent = false;
                        l.ip = None;
                    }
                    if p.pid.is_some() && l.since.is_none() {
                        l.since = Some(crate::model::now());
                    }
                    l.pid = p.pid;
                    l.qemu_status = p.status;
                    if let Some(mut s) = p.sample {
                        // keep the last network counters between agent polls
                        if s.net_rx.is_none() {
                            if let Some(last) = l.hist.last {
                                s.net_rx = last.net_rx;
                                s.net_tx = last.net_tx;
                            }
                        }
                        l.hist.push(s, cpus);
                    }
                    if let Some((ok, ip)) = p.agent {
                        l.agent = ok;
                        l.ip = ip;
                    }
                    let pic = u.lib.dir(&p.id).join("thumb.png");
                    let mt = std::fs::metadata(&pic).and_then(|m| m.modified()).ok();
                    if mt.is_some() && mt != l.thumb_mtime {
                        l.thumb_mtime = mt;
                        l.thumb = gdk::Texture::from_filename(&pic).ok();
                    }
                }
            }
            // a dedicated GPU goes back to this computer when its machine turns off (kalangod, recorded in the timeline)
            for id in stopped {
                if let Some(dev) = u.machine(&id).filter(|m| m.gpu == crate::model::GpuMode::Dedicated).and_then(|m| m.gpu_device) {
                    widgets::background(move || crate::agent::call_tool("gpu.vfio_devolver", serde_json::json!({ "endereco": dev })), |_| {});
                }
            }
            u.changed(Change::Live);
        },
    );
}

fn window_controls() -> gtk::Box {
    let c = hbox(8, "");
    c.set_valign(Align::Center);
    for (glyph, what, tip) in [("min", 0, tr("Minimize")), ("max", 1, tr("Maximize")), ("close", 2, tr("Close"))] {
        let b = gtk::Button::new();
        b.add_css_class("ka-controle-janela");
        let i = icons::icon(glyph, "text", 16);
        b.set_child(Some(&i));
        b.set_tooltip_text(Some(tip));
        b.set_valign(Align::Center);
        b.connect_clicked(move |b| {
            let Some(w) = b.root().and_downcast::<gtk::Window>() else { return };
            match what {
                0 => w.minimize(),
                1 => {
                    if w.is_maximized() {
                        w.unmaximize()
                    } else {
                        w.maximize()
                    }
                }
                _ => w.close(),
            }
        });
        c.append(&b);
    }
    c
}

pub fn controls() -> gtk::Box {
    window_controls()
}

fn menu_model() -> gio::Menu {
    let m = gio::Menu::new();
    let s1 = gio::Menu::new();
    s1.append(Some(tr("New machine…")), Some("app.nova"));
    s1.append(Some(tr("Import disk…")), Some("app.importar"));
    m.append_section(None, &s1);
    let s3 = gio::Menu::new();
    s3.append(Some(tr("Settings")), Some("app.ajustes"));
    s3.append(Some(tr("About Kalango VirtualDesk")), Some("app.sobre"));
    s3.append(Some(tr("Quit")), Some("app.sair"));
    m.append_section(None, &s3);
    m
}

/// The window's size from the screen it opens on (about 78 % × 84 %, like the design's 1500 × 910 on 1920 × 1080).
fn initial_size() -> (i32, i32) {
    if let Some((w, h)) =
        std::env::var("KALANGO_VIRTUALDESK_TAMANHO").ok().and_then(|s| s.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))))
    {
        return (w, h);
    }
    // the smallest screen the session has (a nested session's output can be small)
    let geo = gdk::Display::default().and_then(|d| {
        let ms = d.monitors();
        (0..ms.n_items()).filter_map(|i| ms.item(i).and_downcast::<gdk::Monitor>().map(|m| m.geometry())).min_by_key(|g| g.width())
    });
    if std::env::var_os("KVD_DEBUG").is_some() {
        eprintln!("monitor: {geo:?}");
    }
    match geo {
        Some(g) if g.width() > 0 => ((g.width() as f64 * 0.78) as i32, (g.height() as f64 * 0.84) as i32),
        _ => (1500, 910),
    }
}

fn build(app: &gtk::Application) -> Rc<Ui> {
    let (w, h) = initial_size();
    let window = gtk::ApplicationWindow::builder().application(app).title("Kalango VirtualDesk").default_width(w).default_height(h).build();
    window.add_css_class("ka-janela");
    window.set_icon_name(Some(APP_ID));
    let no_bar = gtk::Box::new(Orientation::Horizontal, 0);
    no_bar.set_visible(false);
    window.set_titlebar(Some(&no_bar));

    let rail_box = vbox(0, "ka-trilho");
    let logo = gtk::Image::from_paintable(Some(
        &gdk::Texture::from_bytes(&glib::Bytes::from_static(include_bytes!("../../assets/icons/hicolor/128x128/apps/os.kalango.VirtualDesk.png")))
            .expect("app icon"),
    ));
    logo.set_pixel_size(36);
    logo.set_size_request(36, 36);
    logo.set_halign(Align::Center);
    rail_box.append(&logo);
    rail_box.append(&hbox(0, "ka-trilho-linha"));

    let bar = hbox(10, "ka-barra");
    let name = label("Kalango VirtualDesk", "ka-titulo-app");
    name.set_hexpand(true);
    bar.append(&name);
    let search = gtk::Entry::new();
    search.add_css_class("ka-pedir");
    search.set_size_request(340, 32);
    search.set_valign(Align::Center);
    search.set_placeholder_text(Some(tr("Search or ask: “create a machine with…”")));
    search.set_primary_icon_paintable(icons::texture("spark", "accent", 13).as_ref());
    let sbox = gtk::Overlay::new();
    sbox.set_child(Some(&search));
    let key = label("Ctrl K", "ka-atalho");
    key.set_halign(Align::End);
    key.set_valign(Align::Center);
    key.set_margin_end(8);
    key.set_can_target(false);
    sbox.add_overlay(&key);
    bar.append(&sbox);
    let menu = gtk::MenuButton::new();
    menu.add_css_class("ka-icone");
    menu.set_child(Some(&icons::icon("menu", "muted", 24)));
    menu.set_valign(Align::Center);
    menu.set_menu_model(Some(&menu_model()));
    menu.set_tooltip_text(Some(tr("Menu")));
    bar.append(&menu);
    bar.append(&window_controls());
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&bar));

    let stack = gtk::Stack::new();
    stack.set_transition_duration(220);
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.add_css_class("ka-paginas");
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&stack));
    let toast_box = vbox(8, "");
    toast_box.set_halign(Align::Center);
    toast_box.set_valign(Align::End);
    toast_box.set_margin_bottom(24);
    overlay.add_overlay(&toast_box);

    let right = vbox(0, "");
    right.append(&handle);
    right.append(&overlay);
    right.set_hexpand(true);
    let root = hbox(0, "ka-raiz");
    root.append(&rail_box);
    root.append(&right);
    window.set_child(Some(&root));

    let lib = Library::open_default();
    let host = Host::detect(&lib);
    let machines = lib.list();
    let results = agente::load_results(&lib);
    let ui = Rc::new(Ui {
        app: app.clone(),
        window: window.clone(),
        stack: stack.clone(),
        overlay,
        search: search.clone(),
        lib,
        host: RefCell::new(host),
        machines: RefCell::new(machines),
        live: RefCell::new(HashMap::new()),
        selected: RefCell::new(None),
        editing: RefCell::new(None),
        vm_windows: RefCell::new(HashMap::new()),
        integrated: RefCell::new(HashMap::new()),
        agent_results: RefCell::new(results),
        rail: RefCell::new(vec![]),
        page: RefCell::new(String::new()),
        layout: Cell::new(layout_for(w)),
        on_change: RefCell::new(vec![]),
        on_page: RefCell::new(vec![]),
        toast_box,
        polling: Cell::new(false),
        poll_count: Cell::new(0),
    });

    for (id, glyph, title) in RAIL {
        let b = gtk::Button::new();
        b.add_css_class("ka-trilho-botao");
        b.set_child(Some(&icons::icon(glyph, "text", 24)));
        b.set_tooltip_text(Some(tr(title)));
        b.set_halign(Align::Center);
        let u = ui.clone();
        let id2 = id.to_string();
        b.connect_clicked(move |_| {
            if id2 == "sistemas" {
                wizard::start(&u, Some("baixar"));
            } else {
                u.go(&id2)
            }
        });
        rail_box.append(&b);
        ui.rail.borrow_mut().push((id.to_string(), b));
    }

    stack.add_named(&library_page::page(&ui), Some("maquinas"));
    stack.add_named(&wizard::page(&ui), Some("nova"));
    stack.add_named(&settings::page(&ui), Some("ajustes-maquina"));
    stack.add_named(&apps::page(&ui), Some("apps"));
    stack.add_named(&perf_page::page(&ui), Some("desempenho"));
    stack.add_named(&prefs::page(&ui), Some("ajustes"));
    stack.add_named(&states::empty(&ui), Some("vazio"));
    stack.add_named(&states::no_kvm(&ui), Some("sem-kvm"));

    // search: a machine by name opens it; anything else filters the library
    {
        let u = ui.clone();
        search.connect_activate(move |e| {
            let text = e.text().to_string().to_lowercase();
            if text.trim().is_empty() {
                return;
            }
            let found = u.machines.borrow().iter().find(|m| m.name.to_lowercase().contains(text.trim())).map(|m| m.id.clone());
            match found {
                Some(id) => {
                    e.set_text("");
                    *u.selected.borrow_mut() = Some(id);
                    u.go("maquinas");
                    u.changed(Change::Selection);
                }
                // not a machine: a request for the agent
                None => {
                    let request = e.text().trim().to_string();
                    e.set_text("");
                    u.go("maquinas");
                    agente::open(&u, &u.overlay, None, Some(request));
                }
            }
        });
    }

    {
        let u = ui.clone();
        window.connect_default_width_notify(move |w| {
            let l = layout_for(w.default_width());
            if l != u.layout.get() {
                u.layout.set(l);
                u.changed(Change::Layout);
            }
        });
    }
    {
        let u = ui.clone();
        window.connect_maximized_notify(move |w| {
            let width = if w.is_maximized() { w.width().max(w.default_width()) } else { w.default_width() };
            let l = layout_for(width);
            if l != u.layout.get() {
                u.layout.set(l);
                u.changed(Change::Layout);
            }
        });
    }
    {
        // closing the main window keeps the machines running (they are processes of their own); the VM windows too
        let u = ui.clone();
        window.connect_close_request(move |_| {
            for w in u.vm_windows.borrow().values() {
                w.close();
            }
            glib::Propagation::Proceed
        });
    }
    {
        let u = ui.clone();
        glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
            poll(&u);
            glib::ControlFlow::Continue
        });
        // the width the compositor really gave (tiling decides it, not the default size)
        let u = ui.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
            let w = u.window.width();
            if w > 0 {
                let l = layout_for(w);
                if l != u.layout.get() {
                    u.layout.set(l);
                    u.changed(Change::Layout);
                }
            }
            glib::ControlFlow::Continue
        });
    }
    actions(app, &ui);
    ui
}

fn actions(app: &gtk::Application, ui: &Rc<Ui>) {
    let add = |name: &str, accels: &[&str], f: Box<dyn Fn(&Rc<Ui>)>| {
        let a = gio::SimpleAction::new(name, None);
        let u = ui.clone();
        a.connect_activate(move |_, _| f(&u));
        app.add_action(&a);
        if !accels.is_empty() {
            app.set_accels_for_action(&format!("app.{name}"), accels);
        }
    };
    add("nova", &["<Control>n"], Box::new(|u| wizard::start(u, None)));
    add("importar", &["<Control>i"], Box::new(|u| wizard::start(u, Some("disco"))));
    add(
        "buscar",
        &["<Control>k"],
        Box::new(|u| {
            u.search.grab_focus();
        }),
    );
    add("ajustes", &["<Control>comma"], Box::new(|u| u.go("ajustes")));
    add("sair", &["<Control>q"], Box::new(|u| u.app.quit()));
    add("sobre", &[], Box::new(states::about));
}

/// For checking screens: after `KALANGO_VIRTUALDESK_CAPTURA_MS` (default 2500 ms) the window is drawn into a PNG.
pub fn capture_later(w: &gtk::Window, path: String, quit: Option<gtk::Application>) {
    let ms = std::env::var("KALANGO_VIRTUALDESK_CAPTURA_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(2500);
    let w = w.clone();
    glib::timeout_add_local_once(std::time::Duration::from_millis(ms), move || {
        let paintable = gtk::WidgetPaintable::new(Some(&w));
        let (width, height) = (w.width() as f64, w.height() as f64);
        let snap = gtk::Snapshot::new();
        paintable.snapshot(&snap, width, height);
        if let (Some(node), Some(native)) = (snap.to_node(), w.native()) {
            if let Some(r) = native.renderer() {
                let tex = r.render_texture(&node, None);
                let _ = tex.save_to_png(&path);
            }
        }
        if let Some(a) = quit {
            a.quit();
        }
    });
}

/// Runs the app (returns the exit code). `open` is a machine id to show at once (from a launcher in the dock).
pub fn run(open: Option<String>, open_app: Option<(String, String)>) -> glib::ExitCode {
    let app = gtk::Application::builder().application_id(APP_ID).flags(gio::ApplicationFlags::NON_UNIQUE).build();
    app.connect_startup(|_| {
        if let Some(d) = gdk::Display::default() {
            theme::start(&d);
        }
    });
    app.connect_activate(move |app| {
        let ui = build(app);
        let host_ok = ui.host.borrow().kvm || std::env::var_os("KALANGO_VIRTUALDESK_SEM_KVM_OK").is_some();
        let start = std::env::var("KALANGO_VIRTUALDESK_PAGINA").ok().unwrap_or_default();
        let first = if !start.is_empty() {
            start
        } else if !host_ok {
            "sem-kvm".to_string()
        } else {
            "maquinas".to_string()
        };
        ui.go(&first);
        ui.window.present();
        poll(&ui);
        if let Some(id) = open.clone() {
            ui.start(&id, true);
        }
        if let Some((id, app_id)) = open_app.clone() {
            apps::launch(&ui, &id, &app_id);
        }
        // for checking screens: while KALANGO_VIRTUALDESK_PEDIDO names a file, its appearance asks for pictures of every
        // window of the app (main.png, then one per machine window), written next to it; the file is then removed
        if let Ok(trigger) = std::env::var("KALANGO_VIRTUALDESK_PEDIDO") {
            let u = ui.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(400), move || {
                let t = std::path::PathBuf::from(&trigger);
                if t.exists() {
                    let page = std::fs::read_to_string(&t).unwrap_or_default();
                    let _ = std::fs::remove_file(&t);
                    let dir = t.parent().map(|p| p.to_path_buf()).unwrap_or_default();
                    let page = page.trim();
                    if !page.is_empty() {
                        u.go(page);
                    }
                    capture_later(u.window.upcast_ref(), dir.join("cap-main.png").display().to_string(), None);
                    for (id, w) in u.vm_windows.borrow().iter() {
                        capture_later(w, dir.join(format!("cap-vm-{id}.png")).display().to_string(), None);
                    }
                }
                glib::ControlFlow::Continue
            });
        }
        if let Ok(f) = std::env::var("KALANGO_VIRTUALDESK_ROTEIRO") {
            roteiro::run(&ui, std::path::PathBuf::from(f));
        }
        if let Ok(path) = std::env::var("KALANGO_VIRTUALDESK_CAPTURA") {
            let quit = std::env::var_os("KALANGO_VIRTUALDESK_CAPTURA_SAIR").map(|_| app.clone());
            capture_later(ui.window.upcast_ref(), path, quit);
        }
        unsafe {
            ui.window.set_data("ka-ui", ui.clone());
        }
    });
    app.run_with_args::<&str>(&[])
}
