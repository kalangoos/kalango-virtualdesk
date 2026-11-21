//! Máquinas: the library as a grid of cards (frame "Máquinas (grade)") or a list with the selected machine's detail
//! (frame "Máquinas (lista e detalhe)"). Cards show the machine's screen live while it runs.

use super::widgets::*;
use super::{icons, settings, vmwin, wizard, Change, Layout, RunState, Ui};
use crate::i18n::{tr, trf};
use crate::model::{bytes_label, memory_label, Machine};
use crate::perf::rate_label;
use gtk::prelude::*;
use gtk::{gdk, gio, glib, Align};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Running,
    Paused,
    Off,
}

/// The parts of a card (or list row) that change while the machine runs.
struct Parts {
    id: String,
    root: gtk::Widget,
    pic: gtk::Picture,
    live_chip: gtk::Box,
    veil: gtk::Box,
    dot: gtk::Box,
    state: gtk::Label,
    since: gtk::Label,
    usage: gtk::Label,
    actions: gtk::Box,
    bar: Option<gtk::ProgressBar>,
    last_state: Cell<Option<RunState>>,
}

struct Detail {
    root: gtk::Box,
    id: RefCell<Option<String>>,
}

struct Page {
    grid: gtk::FlowBox,
    list: gtk::Box,
    detail: Detail,
    views: gtk::Stack,
    subtitle: gtk::Label,
    filters: gtk::Box,
    filter: Cell<Filter>,
    list_mode: Cell<bool>,
    parts: RefCell<Vec<Parts>>,
    suggestion: gtk::Box,
    suggestion_text: (gtk::Label, gtk::Label),
    suggestion_for: RefCell<Option<String>>,
    dismissed: RefCell<Vec<String>>,
}

pub fn state_words(ui: &Ui, m: &Machine) -> (String, &'static str, String) {
    let live = ui.live.borrow();
    let l = live.get(&m.id);
    let st = l.map(|l| l.state()).unwrap_or(RunState::Off);
    match st {
        RunState::Busy => (l.and_then(|l| l.busy.clone()).unwrap_or_default(), "accent", String::new()),
        RunState::Running => {
            let since = l.and_then(|l| l.since).map(ago).unwrap_or_default();
            (tr("Running").to_string(), "teal", since)
        }
        RunState::Paused => (tr("Paused").to_string(), "gold", String::new()),
        RunState::Off if m.saved_state => (tr("Saved state").to_string(), "blue", tr("continues where it stopped").to_string()),
        RunState::Off => (
            tr("Off").to_string(),
            "dim",
            m.last_run.map(|t| trf("last on {t}", &[("t", when(t))])).unwrap_or_else(|| tr("never started").to_string()),
        ),
    }
}

/// "há 42 min", "há 2 h".
pub fn ago(t: u64) -> String {
    let d = crate::model::now().saturating_sub(t);
    if d < 60 {
        tr("just now").to_string()
    } else if d < 3600 {
        trf("{n} min ago", &[("n", (d / 60).to_string())])
    } else if d < 86400 {
        trf("{n} h ago", &[("n", (d / 3600).to_string())])
    } else {
        trf("{n} days ago", &[("n", (d / 86400).to_string())])
    }
}

/// "hoje 14:02", "ontem", "12/11".
pub fn when(t: u64) -> String {
    let Ok(dt) = glib::DateTime::from_unix_local(t as i64) else { return String::new() };
    let now = glib::DateTime::now_local().ok();
    let day = |d: &glib::DateTime| d.ymd();
    let hm = dt.format("%H:%M").map(|s| s.to_string()).unwrap_or_default();
    match now {
        Some(n) if day(&n) == day(&dt) => trf("today {t}", &[("t", hm)]),
        Some(n) if n.add_days(-1).map(|y| day(&y) == day(&dt)).unwrap_or(false) => trf("yesterday {t}", &[("t", hm)]),
        _ => dt.format("%d/%m").map(|s| s.to_string()).unwrap_or_default(),
    }
}

pub fn cpus_label(n: u32) -> String {
    if n == 1 {
        tr("1 CPU").to_string()
    } else {
        trf("{n} CPUs", &[("n", n.to_string())])
    }
}

fn header(ui: &Rc<Ui>, p: &Rc<RefCell<Option<Rc<Page>>>>) -> (gtk::Box, gtk::Label, gtk::Box) {
    let h = hbox(8, "");
    let t = vbox(4, "");
    t.append(&label(tr("Machines"), "ka-titulo"));
    let sub = label("", "ka-fraco");
    t.append(&sub);
    t.set_hexpand(true);
    h.append(&t);
    let alt = hbox(0, "ka-alternar");
    alt.set_valign(Align::Center);
    let g = gtk::Button::new();
    g.set_child(Some(&icons::icon("grid", "text", 24)));
    g.set_tooltip_text(Some(tr("Grid")));
    g.add_css_class("ativo");
    let l = gtk::Button::new();
    l.set_child(Some(&icons::icon("list", "muted", 24)));
    l.set_tooltip_text(Some(tr("List")));
    alt.append(&g);
    alt.append(&l);
    for (b, list) in [(g.clone(), false), (l.clone(), true)] {
        let p = p.clone();
        let (g, l) = (g.clone(), l.clone());
        let u = ui.clone();
        b.connect_clicked(move |_| {
            let Some(pg) = p.borrow().clone() else { return };
            pg.list_mode.set(list);
            for (x, on, glyph) in [(&g, !list, "grid"), (&l, list, "list")] {
                if on {
                    x.add_css_class("ativo");
                } else {
                    x.remove_css_class("ativo");
                }
                if let Some(i) = x.child().and_downcast::<gtk::Image>() {
                    icons::set(&i, glyph, if on { "text" } else { "muted" }, 24);
                }
            }
            pg.views.set_visible_child_name(if list { "lista" } else { "grade" });
            rebuild(&u, &pg);
        });
    }
    h.append(&alt);
    let imp = button(tr("Import disk"), "secundario");
    imp.set_margin_start(4);
    let u = ui.clone();
    imp.connect_clicked(move |_| wizard::start(&u, Some("disco")));
    h.append(&imp);
    let nb = button(tr("New machine"), "primario");
    let u = ui.clone();
    nb.connect_clicked(move |_| wizard::start(&u, None));
    h.append(&nb);
    (h, sub, alt)
}

pub fn page(ui: &Rc<Ui>) -> gtk::Widget {
    let holder: Rc<RefCell<Option<Rc<Page>>>> = Rc::new(RefCell::new(None));
    let col = vbox(0, "ka-pagina");
    let (head, subtitle, _) = header(ui, &holder);
    col.append(&head);

    // the agent's suggestion (memory almost full)
    let sug = hbox(12, "ka-sugestao");
    sug.set_margin_top(16);
    let sp = hbox(0, "ka-sugestao-icone");
    let spi = icons::icon("spark", "accent", 24);
    spi.set_hexpand(true);
    sp.append(&spi);
    sp.set_hexpand(false);
    sp.set_valign(Align::Center);
    sug.append(&sp);
    let st = vbox(2, "");
    st.set_hexpand(true);
    let s1 = line("", "ka-titulo-app");
    let s2 = line("", "ka-fraco");
    st.append(&s1);
    st.append(&s2);
    sug.append(&st);
    let later = button(tr("Not now"), "plano");
    sug.append(&later);
    let see = button(tr("See the change"), "primario");
    sug.append(&see);
    sug.set_visible(false);
    col.append(&sug);
    // the other suggestions and what the agent did (frame 24)
    let strip = super::agente::strip(ui);
    strip.set_margin_top(12);
    col.append(&strip);

    // filters
    let frow = hbox(8, "");
    frow.set_margin_top(20);
    let filters = hbox(8, "");
    frow.append(&filters);
    frow.append(&spacer());
    frow.append(&caps(tr("Order: recent use")));
    col.append(&frow);

    let grid = gtk::FlowBox::new();
    grid.set_selection_mode(gtk::SelectionMode::None);
    grid.set_homogeneous(true);
    grid.set_column_spacing(16);
    grid.set_row_spacing(16);
    grid.set_min_children_per_line(1);
    grid.set_max_children_per_line(3);
    grid.set_valign(Align::Start);
    grid.set_margin_top(12);

    let list = vbox(8, "");
    list.set_hexpand(true);
    let detail_root = vbox(0, "ka-cartao ka-detalhe");
    detail_root.set_size_request(464, -1);
    detail_root.set_valign(Align::Start);
    let lrow = hbox(24, "");
    lrow.set_margin_top(12);
    let lcol = vbox(0, "");
    lcol.set_hexpand(true);
    let lhead = hbox(0, "ka-cabeca-lista");
    for (t, w) in [(tr("Machine"), 364), (tr("State"), 180), (tr("Using now"), 160), (tr("Disk"), 100), (tr("Snapshots"), 80)] {
        let c = caps(t);
        c.set_size_request(w, -1);
        lhead.append(&c);
    }
    lcol.append(&lhead);
    lcol.append(&separator());
    list.set_margin_top(8);
    lcol.append(&list);
    lrow.append(&lcol);
    lrow.append(&detail_root);

    let views = gtk::Stack::new();
    views.set_transition_type(gtk::StackTransitionType::Crossfade);
    views.set_transition_duration(180);
    views.add_named(&grid, Some("grade"));
    views.add_named(&lrow, Some("lista"));
    views.set_vexpand(true);
    col.append(&views);

    let pg = Rc::new(Page {
        grid,
        list,
        detail: Detail { root: detail_root, id: RefCell::new(None) },
        views,
        subtitle,
        filters,
        filter: Cell::new(Filter::All),
        list_mode: Cell::new(false),
        parts: RefCell::new(vec![]),
        suggestion: sug.clone(),
        suggestion_text: (s1, s2),
        suggestion_for: RefCell::new(None),
        dismissed: RefCell::new(vec![]),
    });
    *holder.borrow_mut() = Some(pg.clone());
    {
        let pg = pg.clone();
        later.connect_clicked(move |_| {
            if let Some(id) = pg.suggestion_for.borrow().clone() {
                pg.dismissed.borrow_mut().push(id);
            }
            pg.suggestion.set_visible(false);
        });
    }
    {
        let pg = pg.clone();
        let u = ui.clone();
        see.connect_clicked(move |_| {
            if let Some(id) = pg.suggestion_for.borrow().clone() {
                settings::open_section(&u, &id, "cpu");
            }
        });
    }
    if std::env::var("KALANGO_VIRTUALDESK_VISTA").as_deref() == Ok("lista") {
        pg.list_mode.set(true);
        pg.views.set_visible_child_name("lista");
    }
    rebuild(ui, &pg);
    {
        let pg = pg.clone();
        ui.on_change(move |ui, c| match c {
            Change::Machines | Change::Layout | Change::Selection => rebuild(ui, &pg),
            Change::Live => refresh(ui, &pg),
        });
    }
    let sc = gtk::ScrolledWindow::new();
    sc.set_hscrollbar_policy(gtk::PolicyType::Never);
    sc.set_child(Some(&col));
    sc.upcast()
}

fn counts(ui: &Ui) -> (usize, usize, usize, usize) {
    let ms = ui.machines.borrow();
    let mut r = (ms.len(), 0, 0, 0);
    for m in ms.iter() {
        match ui.state(&m.id) {
            RunState::Running | RunState::Busy => r.1 += 1,
            RunState::Paused => r.2 += 1,
            RunState::Off => r.3 += 1,
        }
    }
    r
}

fn matches(ui: &Ui, f: Filter, id: &str) -> bool {
    match (f, ui.state(id)) {
        (Filter::All, _) => true,
        (Filter::Running, RunState::Running | RunState::Busy) => true,
        (Filter::Paused, RunState::Paused) => true,
        (Filter::Off, RunState::Off) => true,
        _ => false,
    }
}

fn rebuild_filters(ui: &Rc<Ui>, pg: &Rc<Page>) {
    while let Some(c) = pg.filters.first_child() {
        pg.filters.remove(&c);
    }
    let (all, run, paused, off) = counts(ui);
    for (f, t) in [
        (Filter::All, trf("All · {n}", &[("n", all.to_string())])),
        (Filter::Running, trf("Running · {n}", &[("n", run.to_string())])),
        (Filter::Paused, trf("Paused · {n}", &[("n", paused.to_string())])),
        (Filter::Off, trf("Off · {n}", &[("n", off.to_string())])),
    ] {
        let b = filter(&t, pg.filter.get() == f);
        let (u, p) = (ui.clone(), pg.clone());
        b.connect_clicked(move |_| {
            p.filter.set(f);
            rebuild(&u, &p);
        });
        pg.filters.append(&b);
    }
    let total: u64 = ui.machines.borrow().iter().map(|m| ui.lib.used_bytes(&m.id)).sum();
    let mut parts = vec![if all == 1 { tr("1 machine").to_string() } else { trf("{n} machines", &[("n", all.to_string())]) }];
    if run > 0 {
        parts.push(trf("{n} running", &[("n", run.to_string())]));
    }
    if paused > 0 {
        parts.push(trf("{n} paused", &[("n", paused.to_string())]));
    }
    parts.push(trf("{s} on disk", &[("s", bytes_label(total))]));
    pg.subtitle.set_text(&parts.join(" · "));
}

fn rebuild(ui: &Rc<Ui>, pg: &Rc<Page>) {
    rebuild_filters(ui, pg);
    let cols = match ui.layout() {
        Layout::Wide => 3,
        Layout::Medium => 2,
        Layout::Narrow => 1,
    };
    pg.grid.set_max_children_per_line(cols);
    pg.grid.set_min_children_per_line(cols);
    while let Some(c) = pg.grid.first_child() {
        pg.grid.remove(&c);
    }
    while let Some(c) = pg.list.first_child() {
        pg.list.remove(&c);
    }
    pg.parts.borrow_mut().clear();
    let ms: Vec<Machine> = ui.machines.borrow().iter().filter(|m| matches(ui, pg.filter.get(), &m.id)).cloned().collect();
    if pg.list_mode.get() {
        if pg.detail.id.borrow().is_none() || !ms.iter().any(|m| Some(&m.id) == pg.detail.id.borrow().as_ref()) {
            *pg.detail.id.borrow_mut() =
                ui.selected.borrow().clone().filter(|s| ms.iter().any(|m| &m.id == s)).or_else(|| ms.first().map(|m| m.id.clone()));
        }
        let anims: Vec<_> = ms.iter().map(|m| animated(&row(ui, pg, m))).collect();
        for a in &anims {
            pg.list.append(a);
        }
        if pg.list.is_mapped() {
            kalango_movimento::cascata(&anims, 8.0);
        }
        build_detail(ui, pg);
        pg.detail.root.set_visible(ui.layout() != Layout::Narrow && !ms.is_empty());
    } else {
        let mut anims = vec![];
        for m in &ms {
            let a = animated(&card(ui, pg, m));
            pg.grid.append(&a);
            anims.push(a);
        }
        if pg.filter.get() == Filter::All {
            let a = animated(&new_card(ui));
            pg.grid.append(&a);
            anims.push(a);
        }
        // only on screen: hidden, the springs never tick and the cards would stay transparent
        if pg.grid.is_mapped() {
            kalango_movimento::cascata(&anims, 8.0);
        }
    }
    refresh(ui, pg);
}

fn new_card(ui: &Rc<Ui>) -> gtk::Widget {
    let b = gtk::Button::new();
    b.add_css_class("ka-tracejado");
    b.add_css_class("ka-cartao-nova");
    let v = vbox(8, "");
    v.set_valign(Align::Center);
    v.set_halign(Align::Center);
    let plus = hbox(0, "ka-mais");
    plus.set_size_request(44, 44);
    plus.set_halign(Align::Center);
    let i = icons::icon("plus", "text", 24);
    i.set_hexpand(true);
    plus.append(&i);
    plus.set_hexpand(false);
    v.append(&plus);
    let t = label(tr("New machine"), "ka-titulo3");
    t.set_halign(Align::Center);
    t.set_margin_top(8);
    v.append(&t);
    let s = label(tr("From an ISO file, a system to download or a copy"), "ka-fraco");
    s.set_halign(Align::Center);
    s.set_justify(gtk::Justification::Center);
    s.set_wrap(true);
    v.append(&s);
    b.set_child(Some(&v));
    b.set_size_request(-1, 316);
    let u = ui.clone();
    b.connect_clicked(move |_| wizard::start(&u, None));
    b.upcast()
}

/// The machine's ⋯ menu.
fn more_menu(ui: &Rc<Ui>, id: &str) -> gtk::MenuButton {
    let mb = gtk::MenuButton::new();
    mb.add_css_class("ka-icone");
    mb.set_child(Some(&icons::icon("dots", "muted", 24)));
    mb.set_valign(Align::Center);
    mb.set_tooltip_text(Some(tr("More")));
    let menu = gio::Menu::new();
    let group = gio::SimpleActionGroup::new();
    let items: Vec<(&str, &str, Box<dyn Fn(&Rc<Ui>, &str)>)> = vec![
        ("abrir", tr("Open the window"), Box::new(|u, id| u.start(id, true))),
        ("snapshot", tr("Take snapshot"), Box::new(|u, id| u.snapshot(id, &default_snapshot_name()))),
        ("ajustes", tr("Settings"), Box::new(settings::open)),
        ("clonar", tr("Make a copy"), Box::new(clone_machine)),
        ("desligar", tr("Turn off now"), Box::new(|u, id| u.turn_off(id))),
        ("apagar", tr("Delete…"), Box::new(super::states::confirm_delete)),
    ];
    for (name, text, f) in items {
        let a = gio::SimpleAction::new(name, None);
        let u = ui.clone();
        let id = id.to_string();
        a.connect_activate(move |_, _| f(&u, &id));
        group.add_action(&a);
        menu.append(Some(text), Some(&format!("m.{name}")));
    }
    mb.insert_action_group("m", Some(&group));
    mb.set_menu_model(Some(&menu));
    mb
}

pub fn default_snapshot_name() -> String {
    let t = glib::DateTime::now_local().ok().and_then(|d| d.format("%d/%m %H:%M").ok()).map(|s| s.to_string()).unwrap_or_default();
    trf("Snapshot {t}", &[("t", t)])
}

pub fn clone_machine(ui: &Rc<Ui>, id: &str) {
    let Some(m) = ui.machine(id) else { return };
    if ui.state(id) != RunState::Off {
        ui.toast(tr("Turn the machine off to copy it."), None);
        return;
    }
    let name = trf("{n} (copy)", &[("n", m.name.clone())]);
    let lib = ui.lib.clone();
    let u = ui.clone();
    ui.set_busy(id, Some(tr("Copying…")));
    let idc = id.to_string();
    background(
        move || lib.clone_machine(&m, &name),
        move |r| {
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

fn thumb_overlay(pic: &gtk::Picture, height: i32) -> (gtk::Overlay, gtk::Box, gtk::Box) {
    let o = gtk::Overlay::new();
    let frame = hbox(0, "ka-tela-miniatura");
    frame.set_overflow(gtk::Overflow::Hidden);
    frame.set_size_request(-1, height);
    pic.set_hexpand(true);
    frame.append(pic);
    o.set_child(Some(&frame));
    let chip = hbox(6, "ka-ao-vivo");
    chip.append(&dot("teal"));
    chip.append(&label(tr("live"), "ka-texto-ao-vivo"));
    chip.set_halign(Align::End);
    chip.set_valign(Align::Start);
    chip.set_margin_top(10);
    chip.set_margin_end(10);
    chip.set_can_target(false);
    o.add_overlay(&chip);
    let veil = hbox(0, "ka-veu-pausa");
    let badge = hbox(0, "ka-selo-pausa");
    badge.set_size_request(44, 44);
    badge.set_halign(Align::Center);
    badge.set_valign(Align::Center);
    badge.set_hexpand(true);
    let pi = icons::icon("pause", "gold", 24);
    pi.set_hexpand(true);
    badge.append(&pi);
    badge.set_hexpand(false);
    veil.append(&badge);
    veil.set_can_target(false);
    o.add_overlay(&veil);
    (o, chip, veil)
}

fn card(ui: &Rc<Ui>, pg: &Rc<Page>, m: &Machine) -> gtk::Widget {
    let k = vbox(0, "ka-cartao ka-cartao-maquina");
    k.set_widget_name(&m.id);
    if ui.selected.borrow().as_deref() == Some(&m.id) {
        k.add_css_class("escolhido");
    }
    let pic = screen_picture();
    let (thumb, chip, veil) = thumb_overlay(&pic, 200);
    k.append(&thumb);
    let name = line(&m.name, "ka-titulo3");
    name.set_margin_top(12);
    name.set_margin_start(4);
    k.append(&name);
    let osr = hbox(8, "");
    osr.set_margin_top(4);
    osr.set_margin_start(4);
    osr.append(&os_logo(&machine_system(m), 20));
    osr.append(&line(
        &format!("{} · {} · {}", if m.os.is_empty() { tr("Unknown system") } else { &m.os }, cpus_label(m.cpus), memory_label(m.memory_mb)),
        "ka-fraco",
    ));
    k.append(&osr);
    let srow = hbox(6, "");
    srow.set_margin_top(10);
    srow.set_margin_start(4);
    let d = dot("dim");
    srow.append(&d);
    let st = label("", "ka-estado");
    srow.append(&st);
    let since = line("", "ka-fraco");
    srow.append(&since);
    let actions = hbox(6, "");
    srow.append(&actions);
    actions.set_valign(Align::Center);
    srow.append(&more_menu(ui, &m.id));
    k.append(&srow);
    let usage = line("", "ka-fraco2");
    usage.set_margin_start(4);
    k.append(&usage);
    // click selects, double click opens the window
    let gc = gtk::GestureClick::new();
    let (u, id) = (ui.clone(), m.id.clone());
    gc.connect_released(move |g, n, _, _| {
        if n >= 2 {
            u.start(&id, true);
        } else if u.selected.borrow().as_deref() != Some(&id) {
            *u.selected.borrow_mut() = Some(id.clone());
            for c in pg_cards(&u) {
                c.remove_css_class("escolhido");
            }
            if let Some(w) = g.widget() {
                w.add_css_class("escolhido");
            }
        }
    });
    k.add_controller(gc);
    pg.parts.borrow_mut().push(Parts {
        id: m.id.clone(),
        root: k.clone().upcast(),
        pic,
        live_chip: chip,
        veil,
        dot: d,
        state: st,
        since,
        usage,
        actions,
        bar: None,
        last_state: Cell::new(None),
    });
    k.upcast()
}

fn pg_cards(ui: &Ui) -> Vec<gtk::Widget> {
    let mut out = vec![];
    let page = ui.stack.child_by_name("maquinas");
    fn walk(w: &gtk::Widget, out: &mut Vec<gtk::Widget>) {
        if w.has_css_class("ka-cartao-maquina") || w.has_css_class("ka-linha-maquina") {
            out.push(w.clone());
        }
        let mut c = w.first_child();
        while let Some(x) = c {
            walk(&x, out);
            c = x.next_sibling();
        }
    }
    if let Some(p) = page {
        walk(&p, &mut out);
    }
    out
}

fn row(ui: &Rc<Ui>, pg: &Rc<Page>, m: &Machine) -> gtk::Widget {
    let r = hbox(0, "ka-linha-maquina");
    if pg.detail.id.borrow().as_deref() == Some(&m.id) {
        r.add_css_class("escolhido");
    }
    let pic = screen_picture();
    let (thumb, chip, veil) = thumb_overlay(&pic, 44);
    thumb.set_size_request(78, 44);
    chip.set_visible(false);
    r.append(&thumb);
    let t = vbox(4, "");
    t.set_size_request(270, -1);
    t.set_margin_start(14);
    t.set_valign(Align::Center);
    t.append(&line(&m.name, "ka-texto-forte"));
    let osr = hbox(6, "");
    osr.append(&os_logo(&machine_system(m), 16));
    osr.append(&line(if m.os.is_empty() { tr("Unknown system") } else { &m.os }, "ka-fraco"));
    t.append(&osr);
    r.append(&t);
    let s = hbox(6, "");
    s.set_size_request(180, -1);
    let d = dot("dim");
    s.append(&d);
    let st = line("", "ka-estado");
    s.append(&st);
    r.append(&s);
    let u = vbox(6, "");
    u.set_size_request(160, -1);
    u.set_valign(Align::Center);
    let usage = label("", "ka-valor");
    u.append(&usage);
    let bar = usage_bar(0.0, "teal");
    bar.set_size_request(120, -1);
    bar.set_halign(Align::Start);
    u.append(&bar);
    r.append(&u);
    let used = label(&bytes_label(ui.lib.used_bytes(&m.id)), "ka-valor");
    used.set_size_request(100, -1);
    r.append(&used);
    let sn = label(&m.snapshots.len().to_string(), "ka-valor");
    sn.set_size_request(40, -1);
    r.append(&sn);
    r.append(&spacer());
    let actions = hbox(6, "");
    r.append(&actions);
    r.append(&more_menu(ui, &m.id));
    let gc = gtk::GestureClick::new();
    let (uu, p, id) = (ui.clone(), pg.clone(), m.id.clone());
    gc.connect_released(move |_, n, _, _| {
        if n >= 2 {
            uu.start(&id, true);
            return;
        }
        *p.detail.id.borrow_mut() = Some(id.clone());
        *uu.selected.borrow_mut() = Some(id.clone());
        for c in pg_cards(&uu) {
            c.remove_css_class("escolhido");
        }
        let mut c = p.list.first_child();
        while let Some(x) = c {
            if let Some(inner) = x.first_child() {
                if inner.widget_name() == id.as_str() {
                    inner.add_css_class("escolhido");
                }
            }
            c = x.next_sibling();
        }
        build_detail(&uu, &p);
    });
    r.add_controller(gc);
    r.set_widget_name(&m.id);
    pg.parts.borrow_mut().push(Parts {
        id: m.id.clone(),
        root: r.clone().upcast(),
        pic,
        live_chip: chip,
        veil,
        dot: d,
        state: st,
        since: label("", ""),
        usage,
        actions,
        bar: Some(bar),
        last_state: Cell::new(None),
    });
    r.upcast()
}

fn set_dot(d: &gtk::Box, token: &str) {
    for c in ["cor-teal", "cor-gold", "cor-blue", "cor-dim", "cor-accent", "cor-red"] {
        d.remove_css_class(c);
    }
    d.add_css_class(&color_class(token));
}

fn set_text_color(l: &gtk::Label, token: &str) {
    for c in ["cor-texto-teal", "cor-texto-gold", "cor-texto-blue", "cor-texto-text2", "cor-texto-accent"] {
        l.remove_css_class(c);
    }
    l.add_css_class(&format!("cor-texto-{}", if token == "dim" { "text2" } else { token }));
}

/// The buttons a card shows for its state (frame: window + pause while running, play when off).
fn fill_actions(ui: &Rc<Ui>, b: &gtk::Box, id: &str, st: RunState) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
    let add = |glyph: &str, tok: &str, tip: &str, class: &str, f: Box<dyn Fn(&Rc<Ui>, &str)>| {
        let x = icon_button(glyph, tok, tip, class);
        let (u, id) = (ui.clone(), id.to_string());
        x.connect_clicked(move |_| f(&u, &id));
        b.append(&x);
    };
    match st {
        RunState::Running => {
            add("window", "text", tr("Show the window"), "ka-fundo", Box::new(vmwin::open));
            add("pause", "text", tr("Pause"), "ka-fundo", Box::new(|u, id| u.pause(id)));
        }
        RunState::Paused => {
            add("window", "text", tr("Show the window"), "ka-fundo", Box::new(vmwin::open));
            add("play", "accent_fg", tr("Continue"), "ka-destaque", Box::new(|u, id| u.resume(id)));
        }
        RunState::Off => add("play", "accent_fg", tr("Start"), "ka-destaque", Box::new(|u, id| u.start(id, true))),
        RunState::Busy => {
            let s = gtk::Spinner::new();
            s.start();
            s.set_size_request(30, 30);
            b.append(&s);
        }
    }
}

fn refresh(ui: &Rc<Ui>, pg: &Rc<Page>) {
    let cpus = ui.host.borrow().cpus;
    for p in pg.parts.borrow().iter() {
        let Some(m) = ui.machine(&p.id) else { continue };
        let st = ui.state(&p.id);
        let (words, tok, since) = state_words(ui, &m);
        set_dot(&p.dot, tok);
        p.state.set_text(&words);
        set_text_color(&p.state, tok);
        p.since.set_text(&if since.is_empty() { String::new() } else { format!("· {since}") });
        let live = ui.live.borrow();
        let l = live.get(&p.id);
        if let Some(t) = l.and_then(|l| l.thumb.clone()) {
            p.pic.set_paintable(Some(&t));
        } else if p.pic.paintable().is_none() {
            if let Ok(t) = gdk::Texture::from_filename(ui.lib.dir(&p.id).join("thumb.png")) {
                p.pic.set_paintable(Some(&t));
            }
        }
        p.live_chip.set_visible(st == RunState::Running && p.bar.is_none());
        p.veil.set_visible(st == RunState::Paused);
        let r = l.map(|l| l.hist.now()).unwrap_or_default();
        match st {
            RunState::Running => {
                p.usage.set_text(&trf(
                    "CPU {c}% · memory {m}",
                    &[("c", format!("{:.0}", r.cpu * 100.0 * cpus as f64 / m.cpus.max(1) as f64)), ("m", bytes_label(r.rss))],
                ));
                if let Some(b) = &p.bar {
                    b.set_fraction((r.cpu * cpus as f64 / m.cpus.max(1) as f64).clamp(0.0, 1.0));
                    b.set_visible(true);
                }
            }
            _ => {
                if p.bar.is_some() {
                    p.usage.set_text("—");
                } else {
                    let n = m.snapshots.len();
                    p.usage.set_text(&format!(
                        "{} · {}",
                        if n == 1 { tr("1 snapshot").to_string() } else { trf("{n} snapshots", &[("n", n.to_string())]) },
                        trf("disk {s}", &[("s", format!("{} GB", m.disks.first().map(|d| d.size_gb).unwrap_or(0)))])
                    ));
                }
                if let Some(b) = &p.bar {
                    b.set_visible(false);
                }
            }
        }
        drop(live);
        if p.last_state.get() != Some(st) {
            p.last_state.set(Some(st));
            fill_actions(ui, &p.actions, &p.id, st);
            if p.bar.is_none() {
                let w = &p.root;
                w.remove_css_class("rodando");
                w.remove_css_class("ligando");
                if st == RunState::Running {
                    w.add_css_class("rodando");
                } else if st == RunState::Busy {
                    w.add_css_class("ligando");
                }
            }
        }
    }
    if pg.list_mode.get() {
        update_detail(ui, pg);
    }
    suggestion(ui, pg);
    rebuild_filters_counts_only(ui, pg);
}

/// Updates the filter counts without rebuilding the cards.
fn rebuild_filters_counts_only(ui: &Rc<Ui>, pg: &Rc<Page>) {
    let (all, run, paused, off) = counts(ui);
    let texts = [
        trf("All · {n}", &[("n", all.to_string())]),
        trf("Running · {n}", &[("n", run.to_string())]),
        trf("Paused · {n}", &[("n", paused.to_string())]),
        trf("Off · {n}", &[("n", off.to_string())]),
    ];
    let mut c = pg.filters.first_child();
    let mut i = 0;
    while let Some(b) = c {
        if let Some(l) = b.downcast_ref::<gtk::Button>().and_then(|b| b.child()).and_downcast::<gtk::Label>() {
            if let Some(t) = texts.get(i) {
                l.set_text(t);
            }
        }
        i += 1;
        c = b.next_sibling();
    }
}

/// "The machine is using 92 % of its memory": shown when a running machine's process holds more than 90 % of what it
/// was given for a while.
fn suggestion(ui: &Rc<Ui>, pg: &Rc<Page>) {
    let mut found = None;
    for m in ui.machines.borrow().iter() {
        if pg.dismissed.borrow().contains(&m.id) {
            continue;
        }
        let live = ui.live.borrow();
        let Some(l) = live.get(&m.id) else { continue };
        if l.state() != RunState::Running || l.hist.points.len() < 30 {
            continue;
        }
        let given = m.memory_mb as f64 * 1024.0 * 1024.0;
        let recent: Vec<f64> = l.hist.series(30, |r| r.rss as f64 / given);
        if recent.iter().all(|f| *f > 0.9) {
            let pct = (recent.last().copied().unwrap_or(0.0) * 100.0).min(100.0);
            found = Some((m.id.clone(), m.name.clone(), pct, m.memory_mb));
            break;
        }
    }
    match found {
        Some((id, name, pct, mb)) => {
            let more = (mb * 3 / 2).min(ui.host.borrow().memory_mb / 2).max(mb);
            pg.suggestion_text.0.set_text(&trf("{n} is using {p}% of its memory", &[("n", name), ("p", format!("{pct:.0}"))]));
            pg.suggestion_text
                .1
                .set_text(&trf("Give it {m} at the next shutdown? Nothing changes without your approval.", &[("m", memory_label(more))]));
            *pg.suggestion_for.borrow_mut() = Some(id);
            if !pg.suggestion.is_visible() {
                pg.suggestion.set_visible(true);
            }
        }
        None => pg.suggestion.set_visible(false),
    }
}

// ---------------------------------------------------------------- detail (list mode)

fn build_detail(ui: &Rc<Ui>, pg: &Rc<Page>) {
    let root = &pg.detail.root;
    while let Some(c) = root.first_child() {
        root.remove(&c);
    }
    let Some(id) = pg.detail.id.borrow().clone() else { return };
    let Some(m) = ui.machine(&id) else { return };
    let v = vbox(0, "ka-detalhe-dentro");
    let pic = screen_picture();
    pic.set_widget_name("detalhe-tela");
    let (thumb, chip, veil) = thumb_overlay(&pic, 243);
    chip.set_widget_name("detalhe-chip");
    veil.set_widget_name("detalhe-veu");
    v.append(&thumb);
    let nr = hbox(8, "");
    nr.set_margin_top(16);
    nr.append(&os_logo(&machine_system(&m), 24));
    nr.append(&line(&m.name, "ka-titulo2"));
    v.append(&nr);
    let srow = hbox(6, "");
    srow.set_margin_top(6);
    let d = dot("dim");
    d.set_widget_name("detalhe-ponto");
    srow.append(&d);
    let st = line("", "ka-estado");
    st.set_widget_name("detalhe-estado");
    srow.append(&st);
    v.append(&srow);
    let btns = hbox(8, "");
    btns.set_margin_top(14);
    btns.set_widget_name("detalhe-botoes");
    v.append(&btns);
    let s1 = separator();
    s1.set_margin_top(16);
    s1.set_margin_bottom(14);
    v.append(&s1);
    v.append(&caps(tr("Resources")));
    let disk_actual = m.disks.first().and_then(|d| crate::library::disk_info(&ui.lib.disk_path(&m, d)).ok()).map(|i| i.actual_size).unwrap_or(0);
    for (g, a, b, key, tok) in [
        ("cpu", tr("Processor"), trf("{n} of {t} cores", &[("n", m.cpus.to_string()), ("t", ui.host.borrow().cpus.to_string())]), "cpu", "teal"),
        ("memory", tr("Memory"), memory_label(m.memory_mb), "mem", "gold"),
        ("disk", tr("Disk"), trf("{n} GB qcow2", &[("n", m.disks.first().map(|d| d.size_gb).unwrap_or(0).to_string())]), "disk", "teal"),
        (
            "network",
            tr("Network"),
            match m.network {
                crate::model::NetworkMode::Nat if m.forwards.is_empty() => tr("NAT").to_string(),
                crate::model::NetworkMode::Nat => trf("NAT · {n} ports", &[("n", m.forwards.len().to_string())]),
                crate::model::NetworkMode::InternetOnly => tr("Internet only").to_string(),
                crate::model::NetworkMode::None => tr("No network").to_string(),
            },
            "net",
            "teal",
        ),
    ] {
        let r = hbox(10, "");
        r.set_margin_top(12);
        let i = icons::icon(g, "muted", 24);
        r.append(&i);
        let t = vbox(2, "");
        t.set_hexpand(true);
        t.append(&label(a, "ka-texto-medio"));
        t.append(&label(&b, "ka-fraco2"));
        r.append(&t);
        let rv = vbox(6, "");
        rv.set_size_request(118, -1);
        let val = label("", "ka-valor");
        val.set_xalign(1.0);
        val.set_widget_name(&format!("detalhe-{key}"));
        rv.append(&val);
        let bar = usage_bar(0.0, tok);
        bar.set_widget_name(&format!("detalhe-barra-{key}"));
        rv.append(&bar);
        r.append(&rv);
        v.append(&r);
        if key == "disk" {
            val.set_text(&trf("{s} used", &[("s", bytes_label(disk_actual))]));
            let total = m.disks.first().map(|d| d.size_gb).unwrap_or(1).max(1) as f64 * 1073741824.0;
            bar.set_fraction(disk_actual as f64 / total);
        }
    }
    let s2 = separator();
    s2.set_margin_top(16);
    s2.set_margin_bottom(14);
    v.append(&s2);
    let sh = hbox(0, "");
    sh.append(&caps(tr("Snapshots")));
    sh.append(&spacer());
    let all = link(tr("See all"));
    let (u, idc) = (ui.clone(), id.clone());
    all.connect_clicked(move |_| vmwin::open_snapshots(&u, &idc));
    sh.append(&all);
    v.append(&sh);
    v.append(&snapshot_strip(&m));
    let s3 = separator();
    s3.set_margin_top(14);
    s3.set_margin_bottom(12);
    v.append(&s3);
    let fr = hbox(8, "");
    let fi = icons::icon("folder", "muted", 24);
    fr.append(&fi);
    let n = m.shared.len();
    fr.append(&line(
        &format!(
            "{} · {}",
            if n == 1 { tr("1 shared folder").to_string() } else { trf("{n} shared folders", &[("n", n.to_string())]) },
            if m.clipboard { tr("clipboard on") } else { tr("clipboard off") }
        ),
        "ka-texto2",
    ));
    v.append(&fr);
    root.append(&v);
    update_detail(ui, pg);
}

/// The last snapshots in a row of dots, the current one in accent.
fn snapshot_strip(m: &Machine) -> gtk::Widget {
    let o = gtk::Overlay::new();
    o.set_margin_top(14);
    let lineb = hbox(0, "ka-linha-tempo");
    lineb.set_valign(Align::Start);
    lineb.set_margin_top(5);
    lineb.set_margin_start(6);
    lineb.set_margin_end(6);
    o.set_child(Some(&lineb));
    let row = hbox(0, "");
    row.set_homogeneous(true);
    let mut items: Vec<(String, String, bool)> =
        m.snapshot_timeline().iter().take(3).rev().map(|s| (s.name.clone(), when(s.created), false)).collect();
    items.push((tr("Now").to_string(), String::new(), true));
    for (n, w, now) in items {
        let c = vbox(4, "");
        let d = dot(if now { "accent" } else { "text2" });
        d.add_css_class("ka-ponto-grande");
        d.set_halign(Align::Start);
        c.append(&d);
        let l = line(&n, if now { "ka-texto-ponto-atual" } else { "ka-texto-ponto" });
        l.set_margin_top(6);
        c.append(&l);
        if !w.is_empty() {
            c.append(&label(&w, "ka-fraco2"));
        }
        row.append(&c);
    }
    o.add_overlay(&row);
    o.set_measure_overlay(&row, true);
    o.upcast()
}

fn find_named(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    let mut c = root.first_child();
    while let Some(x) = c {
        if let Some(f) = find_named(&x, name) {
            return Some(f);
        }
        c = x.next_sibling();
    }
    None
}

fn update_detail(ui: &Rc<Ui>, pg: &Rc<Page>) {
    let Some(id) = pg.detail.id.borrow().clone() else { return };
    let Some(m) = ui.machine(&id) else { return };
    let root: gtk::Widget = pg.detail.root.clone().upcast();
    let st = ui.state(&id);
    let (words, tok, since) = state_words(ui, &m);
    let live = ui.live.borrow();
    let l = live.get(&id);
    if let Some(p) = find_named(&root, "detalhe-tela").and_downcast::<gtk::Picture>() {
        if let Some(t) = l.and_then(|l| l.thumb.clone()) {
            p.set_paintable(Some(&t));
        } else if p.paintable().is_none() {
            if let Ok(t) = gdk::Texture::from_filename(ui.lib.dir(&id).join("thumb.png")) {
                p.set_paintable(Some(&t));
            }
        }
    }
    if let Some(c) = find_named(&root, "detalhe-chip") {
        c.set_visible(st == RunState::Running);
    }
    if let Some(c) = find_named(&root, "detalhe-veu") {
        c.set_visible(st == RunState::Paused);
    }
    if let Some(d) = find_named(&root, "detalhe-ponto").and_downcast::<gtk::Box>() {
        set_dot(&d, tok);
    }
    if let Some(s) = find_named(&root, "detalhe-estado").and_downcast::<gtk::Label>() {
        let mut t = words.clone();
        if !since.is_empty() {
            t.push_str(&format!(" · {since}"));
        }
        if let Some(ip) = l.and_then(|l| l.ip.clone()) {
            t.push_str(&format!(" · {ip}"));
        }
        s.set_text(&t);
        set_text_color(&s, tok);
    }
    let r = l.map(|l| l.hist.now()).unwrap_or_default();
    let cpus = ui.host.borrow().cpus as f64;
    let on = matches!(st, RunState::Running | RunState::Paused);
    let set = |key: &str, text: String, frac: f64| {
        if let Some(v) = find_named(&root, &format!("detalhe-{key}")).and_downcast::<gtk::Label>() {
            v.set_text(&text);
        }
        if let Some(b) = find_named(&root, &format!("detalhe-barra-{key}")).and_downcast::<gtk::ProgressBar>() {
            b.set_fraction(frac.clamp(0.0, 1.0));
        }
    };
    if on {
        let c = r.cpu * cpus / m.cpus.max(1) as f64;
        set("cpu", format!("CPU {:.0}%", c * 100.0), c);
        set("mem", trf("{s} in use", &[("s", bytes_label(r.rss))]), r.rss as f64 / (m.memory_mb as f64 * 1048576.0));
        match r.net_rx_per_s {
            Some(rx) => set("net", format!("↓ {}", rate_label(rx)), (rx / 10_485_760.0).min(1.0)),
            None => set("net", "—".into(), 0.0),
        }
    } else {
        set("cpu", "—".into(), 0.0);
        set("mem", "—".into(), 0.0);
        set("net", "—".into(), 0.0);
    }
    drop(live);
    if let Some(b) = find_named(&root, "detalhe-botoes").and_downcast::<gtk::Box>() {
        let key = format!("{st:?}");
        if b.widget_name() != key.as_str() || b.first_child().is_none() {
            b.set_widget_name(&key);
            while let Some(c) = b.first_child() {
                b.remove(&c);
            }
            let add = |glyph: &str, text: &str, tok: &str, class: &str, f: Box<dyn Fn(&Rc<Ui>, &str)>| {
                let x = tool_button(glyph, text, tok, false);
                x.add_css_class(class);
                let (u, id) = (ui.clone(), id.clone());
                x.connect_clicked(move |_| f(&u, &id));
                b.append(&x);
            };
            match st {
                RunState::Off => {
                    add("play", tr("Start"), "accent_fg", "ka-destaque", Box::new(|u, id| u.start(id, true)));
                    add("snapshot", tr("Snapshot"), "text", "ka-fundo", Box::new(|u, id| u.snapshot(id, &default_snapshot_name())));
                    add("gear", tr("Settings"), "text", "ka-fundo", Box::new(settings::open));
                }
                RunState::Busy => {}
                _ => {
                    add("window", tr("Show"), "accent_fg", "ka-destaque", Box::new(vmwin::open));
                    if st == RunState::Paused {
                        add("play", tr("Continue"), "text", "ka-fundo", Box::new(|u, id| u.resume(id)));
                    } else {
                        add("pause", tr("Pause"), "text", "ka-fundo", Box::new(|u, id| u.pause(id)));
                    }
                    add("snapshot", tr("Snapshot"), "text", "ka-fundo", Box::new(|u, id| u.snapshot(id, &default_snapshot_name())));
                    add("power", tr("Shut down"), "text", "ka-fundo", Box::new(|u, id| u.shutdown(id)));
                }
            }
        }
    }
}
