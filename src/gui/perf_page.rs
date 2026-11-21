//! Desempenho (frame 31 "Desempenho (redesenho)"): first, each machine in plain words ("O Estúdio está sem memória");
//! then how much of this computer each machine takes; then live charts — processor, memory (used, with a thin line for
//! what it was given), GPU, disk and network — one line per machine in the machine's colour (the same on every
//! screen), with units and the time window; and what the agent suggests, one click each.
//!
//! Everything is measured every second on each machine's QEMU process (perf.rs); this computer's own use comes from
//! /proc/stat and /proc/meminfo.

use super::widgets::*;
use super::{theme, Change, RunState, Ui};
use crate::i18n::{tr, trf};
use crate::model::{bytes_label, memory_label, Machine};
use crate::perf::rate_label;
use gtk::prelude::*;
use gtk::Align;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

/// The data of one chart: per series (colour token, values 0..1 of the scale, reserved level 0..1), the scale labels.
#[derive(Default)]
struct ChartData {
    series: Vec<(&'static str, Vec<f64>, Option<f64>)>,
    scale: [String; 3],
}

struct Chart {
    root: gtk::Box,
    value: gtk::Label,
    unit: gtk::Label,
    area: gtk::DrawingArea,
    data: Rc<RefCell<ChartData>>,
    ticks: Vec<gtk::Label>,
    scale: Vec<gtk::Label>,
}

fn chart(title: &str) -> Chart {
    let root = vbox(2, "ka-cartao ka-grafico");
    root.append(&caps(title));
    let value = label("—", "ka-grande");
    value.set_margin_top(4);
    root.append(&value);
    let unit = line("", "ka-fraco2");
    root.append(&unit);
    let data: Rc<RefCell<ChartData>> = Rc::default();
    let area = gtk::DrawingArea::new();
    area.set_content_height(120);
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_margin_top(12);
    let d = data.clone();
    area.set_draw_func(move |_, cr, width, height| {
        let d = d.borrow();
        let left = 0.0;
        let (gw, gh) = (width as f64 - left, height as f64 - 2.0);
        // the grid (its scale is the labels at the left)
        for i in 0..3 {
            let y = 1.0 + gh * i as f64 / 2.0;
            theme::source(cr, "border", 1.0);
            cr.rectangle(left, y.round(), gw, 1.0);
            let _ = cr.fill();
        }
        for (tok, v, reserved) in &d.series {
            if let Some(r) = reserved {
                let y = 1.0 + gh * (1.0 - r.clamp(0.0, 1.0));
                theme::source(cr, tok, 0.5);
                cr.set_line_width(1.0);
                cr.move_to(left, y);
                cr.line_to(left + gw, y);
                let _ = cr.stroke();
            }
            if v.len() < 2 {
                continue;
            }
            for (i, y) in v.iter().enumerate() {
                let x = left + gw * i as f64 / (v.len() - 1) as f64;
                let y = 1.0 + gh * (1.0 - y.clamp(0.0, 1.0));
                if i == 0 {
                    cr.move_to(x, y);
                } else {
                    cr.line_to(x, y);
                }
            }
            theme::source(cr, tok, 1.0);
            cr.set_line_width(1.5);
            cr.set_line_join(gtk::cairo::LineJoin::Round);
            let _ = cr.stroke();
        }
    });
    let plot = hbox(8, "");
    plot.set_vexpand(true);
    let sc = vbox(0, "");
    sc.set_size_request(36, -1);
    sc.set_margin_top(12);
    let mut scale = vec![];
    for (i, a) in [Align::Start, Align::Center, Align::End].into_iter().enumerate() {
        let l = label("", "ka-escala");
        l.set_xalign(0.0);
        l.set_valign(a);
        l.set_vexpand(i == 1);
        sc.append(&l);
        scale.push(l);
    }
    plot.append(&sc);
    plot.append(&area);
    root.append(&plot);
    let tr_row = hbox(0, "");
    tr_row.set_margin_start(44);
    let mut ticks = vec![];
    for (i, a) in [Align::Start, Align::Center, Align::End].into_iter().enumerate() {
        let l = label("", "ka-escala");
        l.set_halign(a);
        l.set_hexpand(true);
        if i == 1 {
            l.set_xalign(0.5);
        }
        tr_row.append(&l);
        ticks.push(l);
    }
    root.append(&tr_row);
    Chart { root, value, unit, area, data, ticks, scale }
}

struct Page {
    sub: gtk::Label,
    summaries: gtk::FlowBox,
    summary_key: RefCell<String>,
    share_legend: gtk::Box,
    share_cpu: (gtk::Box, gtk::Label),
    share_mem: (gtk::Box, gtk::Label),
    legend: gtk::Box,
    cpu: Chart,
    mem: Chart,
    gpu: Chart,
    disk: Chart,
    net: Chart,
    tips: gtk::Box,
    tips_key: RefCell<String>,
    window: Cell<usize>,
    host_prev: Cell<Option<(u64, u64)>>,
    host_cpu: Cell<f64>,
    gpu_hist: RefCell<VecDeque<f64>>,
    gpu_busy: Cell<bool>,
}

pub fn page(ui: &Rc<Ui>) -> gtk::Widget {
    let col = vbox(0, "ka-pagina");
    let h = hbox(8, "");
    let t = vbox(4, "");
    t.set_hexpand(true);
    t.append(&label(tr("Performance"), "ka-titulo"));
    let sub = label("", "ka-fraco");
    t.append(&sub);
    h.append(&t);
    let (seg, btns) = segmented(&[tr("1 minute"), tr("10 minutes"), tr("1 hour")], 0);
    seg.set_size_request(300, -1);
    seg.set_valign(Align::Start);
    h.append(&seg);
    col.append(&h);

    // 1 · each machine in plain words
    let summaries = gtk::FlowBox::new();
    summaries.set_selection_mode(gtk::SelectionMode::None);
    summaries.set_homogeneous(true);
    summaries.set_min_children_per_line(1);
    summaries.set_max_children_per_line(3);
    summaries.set_column_spacing(16);
    summaries.set_row_spacing(16);
    summaries.set_margin_top(20);
    col.append(&summaries);

    // 2 · how much of this computer each machine takes
    let share = vbox(10, "ka-cartao ka-cartao-parte");
    share.set_margin_top(16);
    let sh = hbox(8, "");
    let c = caps(tr("How much of this computer each machine takes"));
    c.set_hexpand(true);
    c.set_xalign(0.0);
    sh.append(&c);
    let share_legend = hbox(16, "");
    sh.append(&share_legend);
    share.append(&sh);
    let bar_row = |title: &str| {
        let r = hbox(16, "");
        let t = vbox(1, "");
        t.set_size_request(170, -1);
        t.set_hexpand(false);
        t.append(&line(title, "ka-texto-forte"));
        let s = line("", "ka-fraco2");
        t.append(&s);
        r.append(&t);
        let bar = hbox(0, "ka-trilho-parte");
        bar.set_hexpand(true);
        bar.set_valign(Align::Center);
        r.append(&bar);
        share.append(&r);
        (bar, s)
    };
    let share_cpu = bar_row(tr("Processor"));
    let share_mem = bar_row(tr("Memory"));
    col.append(&share);

    // 3 · the charts
    let legend = hbox(16, "");
    legend.set_margin_top(18);
    col.append(&legend);
    let grid = gtk::Grid::new();
    grid.set_column_spacing(16);
    grid.set_row_spacing(16);
    grid.set_column_homogeneous(true);
    grid.set_margin_top(10);
    let (cpu, mem, gpu, disk, net) = (chart(tr("Processor")), chart(tr("Memory")), chart(tr("GPU")), chart(tr("Disk")), chart(tr("Network")));
    grid.attach(&cpu.root, 0, 0, 1, 1);
    grid.attach(&mem.root, 1, 0, 1, 1);
    grid.attach(&gpu.root, 2, 0, 1, 1);
    grid.attach(&disk.root, 0, 1, 1, 1);
    grid.attach(&net.root, 1, 1, 1, 1);
    // 4 · what the agent suggests
    let tips = vbox(0, "ka-cartao ka-sugestoes-agente");
    grid.attach(&tips, 2, 1, 1, 1);
    col.append(&grid);

    let p = Rc::new(Page {
        sub,
        summaries,
        summary_key: RefCell::new(String::new()),
        share_legend,
        share_cpu,
        share_mem,
        legend,
        cpu,
        mem,
        gpu,
        disk,
        net,
        tips,
        tips_key: RefCell::new(String::new()),
        window: Cell::new(60),
        host_prev: Cell::new(None),
        host_cpu: Cell::new(0.0),
        gpu_hist: RefCell::new(VecDeque::new()),
        gpu_busy: Cell::new(false),
    });
    for (i, b) in btns.iter().enumerate() {
        let (u, p2, all) = (ui.clone(), p.clone(), btns.clone());
        b.connect_clicked(move |_| {
            p2.window.set([60, 600, 3600][i]);
            for (j, x) in all.iter().enumerate() {
                if i == j {
                    x.add_css_class("ativo");
                } else {
                    x.remove_css_class("ativo");
                }
            }
            update(&u, &p2);
        });
    }
    {
        let p2 = p.clone();
        ui.on_change(move |u, c| {
            if matches!(c, Change::Live | Change::Machines) && u.page() == "desempenho" {
                update(u, &p2);
            }
        });
        let p3 = p.clone();
        ui.on_page(move |u, page| {
            if page == "desempenho" {
                p3.summary_key.borrow_mut().clear();
                p3.tips_key.borrow_mut().clear();
                update(u, &p3);
            }
        });
    }
    let sc = gtk::ScrolledWindow::new();
    sc.set_hscrollbar_policy(gtk::PolicyType::Never);
    sc.set_child(Some(&col));
    sc.upcast()
}

/// One machine in plain words: (title, details, alert). Pure, tested.
pub fn in_words(
    name: &str,
    state: RunState,
    cpu_of_its_own: f64,
    mem_used: u64,
    mem_given_mb: u64,
    full_for_s: usize,
    idle_for_s: usize,
) -> (String, String, bool) {
    let given = mem_given_mb as f64 * 1048576.0;
    let used = trf("{u} of {g}", &[("u", bytes_label(mem_used.min(given as u64))), ("g", memory_label(mem_given_mb))]);
    match state {
        RunState::Paused => (
            trf("{n} is paused", &[("n", name.to_string())]),
            trf("holds {m} of this computer's memory · it continues where it stopped", &[("m", memory_label(mem_given_mb))]),
            false,
        ),
        _ if full_for_s >= 30 => (
            trf("{n} is out of memory", &[("n", name.to_string())]),
            trf("{u} for {t} · it may be using its disk as memory", &[("u", used), ("t", duration(full_for_s))]),
            true,
        ),
        _ if cpu_of_its_own >= 0.3 => (
            trf("{n} is working", &[("n", name.to_string())]),
            trf("CPU {c}% of its processors · memory {u}", &[("c", format!("{:.0}", cpu_of_its_own * 100.0)), ("u", used)]),
            false,
        ),
        _ => (
            trf("{n} is calm", &[("n", name.to_string())]),
            if idle_for_s >= 600 {
                trf(
                    "CPU {c}% · memory {u} · nothing happening for {t}",
                    &[("c", format!("{:.0}", cpu_of_its_own * 100.0)), ("u", used), ("t", duration(idle_for_s))],
                )
            } else {
                trf("CPU {c}% · memory {u}", &[("c", format!("{:.0}", cpu_of_its_own * 100.0)), ("u", used)])
            },
            false,
        ),
    }
}

fn duration(s: usize) -> String {
    if s >= 3600 {
        trf("{n} h", &[("n", (s / 3600).to_string())])
    } else if s >= 60 {
        trf("{n} min", &[("n", (s / 60).to_string())])
    } else {
        trf("{n} s", &[("n", s.to_string())])
    }
}

/// How long the last samples kept a condition true (in seconds, one sample per second).
fn streak(v: &[f64], f: impl Fn(f64) -> bool) -> usize {
    v.iter().rev().take_while(|x| f(**x)).count()
}

/// Averages a series down to at most `max` points (an hour of seconds would be too fine to draw).
fn shrink(v: Vec<f64>, max: usize) -> Vec<f64> {
    if v.len() <= max {
        return v;
    }
    let k = v.len().div_ceil(max);
    v.chunks(k).map(|c| c.iter().sum::<f64>() / c.len() as f64).collect()
}

/// A tidy top for a chart's scale: 1, 2, 5 × 10ⁿ.
fn nice(x: f64) -> f64 {
    if x <= 0.0 {
        return 1.0;
    }
    let p = 10f64.powf(x.log10().floor());
    for m in [1.0, 2.0, 5.0, 10.0] {
        if x <= m * p {
            return m * p;
        }
    }
    10.0 * p
}

/// This computer's processor use since the last call (all its processors, 0..1) and its memory in use.
fn host_now(p: &Page) -> (f64, u64, u64) {
    if let Ok(s) = std::fs::read_to_string("/proc/stat") {
        if let Some(l) = s.lines().next() {
            let v: Vec<u64> = l.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
            let idle = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
            let total: u64 = v.iter().take(8).sum();
            if let Some((pt, pi)) = p.host_prev.get() {
                let (dt, di) = (total.saturating_sub(pt), idle.saturating_sub(pi));
                if dt > 0 {
                    p.host_cpu.set(1.0 - di as f64 / dt as f64);
                }
            }
            p.host_prev.set(Some((total, idle)));
        }
    }
    let mi = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let kv = |k: &str| {
        mi.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) * 1024
    };
    (p.host_cpu.get(), kv("MemTotal:").saturating_sub(kv("MemAvailable:")), kv("MemTotal:"))
}

fn set_share(bar: &gtk::Box, parts: &[(&'static str, f64, String)]) {
    while let Some(c) = bar.first_child() {
        bar.remove(&c);
    }
    let width = bar.width().max(400) as f64;
    for (tok, frac, lab) in parts {
        let w = (frac.clamp(0.0, 1.0) * width).round() as i32;
        if w < 1 {
            continue;
        }
        let seg = hbox(0, "ka-parte");
        seg.add_css_class(&color_class(tok));
        seg.set_size_request(w, 14);
        seg.set_hexpand(false);
        seg.set_tooltip_text(Some(lab));
        bar.append(&seg);
    }
    let rest = hbox(0, "ka-parte-livre");
    rest.set_hexpand(true);
    rest.set_size_request(-1, 14);
    bar.append(&rest);
}

fn update(ui: &Rc<Ui>, p: &Rc<Page>) {
    let ms = ui.machines.borrow().clone();
    let on: Vec<Machine> = ms.iter().filter(|m| matches!(ui.state(&m.id), RunState::Running | RunState::Paused)).cloned().collect();
    let host = ui.host.borrow().clone();
    let n = p.window.get();
    let win = match n {
        60 => tr("1 minute"),
        600 => tr("10 minutes"),
        _ => tr("1 hour"),
    };
    p.sub.set_text(&if on.is_empty() {
        tr("No machine running").to_string()
    } else {
        on_label(on.len())
    });
    let live = ui.live.borrow();
    let given = |m: &Machine| m.memory_mb as f64 * 1048576.0;

    // 1 · in words
    let mut words = vec![];
    for m in &on {
        let Some(l) = live.get(&m.id) else { continue };
        let mc = m.cpus.max(1) as f64 / host.cpus.max(1) as f64;
        let mem = l.hist.series(600, |r| r.rss as f64 / given(m));
        let cpu = l.hist.series(600, |r| r.cpu / mc);
        let (t, s, alert) = in_words(
            &m.name,
            ui.state(&m.id),
            l.hist.now().cpu / mc,
            l.hist.now().rss,
            m.memory_mb,
            streak(&mem, |x| x > 0.95),
            streak(&cpu, |x| x < 0.02),
        );
        words.push((m.clone(), t, s, alert));
    }
    let key = words.iter().map(|w| format!("{}{}{}", w.0.id, w.1, w.3)).collect::<String>();
    if *p.summary_key.borrow() != key {
        *p.summary_key.borrow_mut() = key;
        while let Some(c) = p.summaries.first_child() {
            p.summaries.remove(&c);
        }
        for (m, t, _, alert) in &words {
            let k = hbox(12, "ka-cartao ka-resumo-maquina");
            if *alert {
                k.add_css_class("alerta");
            }
            let lg = gtk::Overlay::new();
            lg.set_child(Some(&os_logo(&machine_system(m), 28)));
            let d = dot(machine_color(ui, &m.id));
            d.add_css_class("ka-ponto-logo");
            d.set_halign(Align::End);
            d.set_valign(Align::End);
            lg.add_overlay(&d);
            lg.set_valign(Align::Start);
            k.append(&lg);
            let v = vbox(3, "");
            v.set_hexpand(true);
            v.append(&line(t, "ka-texto-forte"));
            let s = para("", "ka-fraco2");
            s.set_widget_name(&format!("resumo-{}", m.id));
            v.append(&s);
            if *alert {
                let more = (m.memory_mb + 4096).min(host.memory_mb.saturating_sub(2048).max(m.memory_mb));
                let r = hbox(10, "");
                r.set_margin_top(6);
                let b = button(&trf("Give it {m} more", &[("m", memory_label(more - m.memory_mb))]), "secundario");
                let (u, id) = (ui.clone(), m.id.clone());
                b.connect_clicked(move |_| give_memory(&u, &id, more));
                r.append(&b);
                r.append(&label(tr("at the next start · asks first"), "ka-fraco2"));
                v.append(&r);
            }
            k.append(&v);
            p.summaries.insert(&k, -1);
        }
    }
    for (m, _, s, _) in &words {
        let mut c = p.summaries.first_child();
        while let Some(w) = c {
            if let Some(l) = find_label(&w, &format!("resumo-{}", m.id)) {
                l.set_text(s);
            }
            c = w.next_sibling();
        }
    }

    // 2 · shares of this computer
    let (host_cpu, host_mem, host_total) = host_now(p);
    let total = host_total.max(1) as f64;
    let mut cpu_parts = vec![];
    let mut mem_parts = vec![];
    let (mut vm_cpu, mut vm_mem) = (0.0, 0u64);
    for m in &on {
        let Some(l) = live.get(&m.id) else { continue };
        let r = l.hist.now();
        let short = m.name.split_whitespace().next().unwrap_or(&m.name).to_string();
        cpu_parts.push((machine_color(ui, &m.id), r.cpu, format!("{short} · {:.1} CPUs", r.cpu * host.cpus as f64)));
        mem_parts.push((machine_color(ui, &m.id), r.rss as f64 / total, format!("{short} · {}", bytes_label(r.rss))));
        vm_cpu += r.cpu;
        vm_mem += r.rss;
    }
    let own_cpu = (host_cpu - vm_cpu).max(0.0);
    let own_mem = host_mem.saturating_sub(vm_mem);
    cpu_parts.push(("dim", own_cpu, format!("{} · {:.1} CPUs", tr("this computer itself"), own_cpu * host.cpus as f64)));
    mem_parts.push(("dim", own_mem as f64 / total, format!("{} · {}", tr("this computer itself"), bytes_label(own_mem))));
    set_share(&p.share_cpu.0, &cpu_parts);
    set_share(&p.share_mem.0, &mem_parts);
    p.share_cpu.1.set_text(&trf("{n} CPUs · {u} in use", &[("n", host.cpus.to_string()), ("u", format!("{:.0}%", host_cpu * 100.0))]));
    p.share_mem.1.set_text(&trf("{t} · {u} in use", &[("t", bytes_label(host_total)), ("u", bytes_label(host_mem))]));
    let legend_key: Vec<String> = on.iter().map(|m| m.id.clone()).collect();
    if p.legend.widget_name() != legend_key.join(",") {
        p.legend.set_widget_name(&legend_key.join(","));
        for b in [&p.legend, &p.share_legend] {
            while let Some(c) = b.first_child() {
                b.remove(&c);
            }
        }
        for m in &on {
            for (b, name) in [(&p.legend, m.name.clone()), (&p.share_legend, m.name.split_whitespace().next().unwrap_or(&m.name).to_string())] {
                let r = hbox(6, "");
                let d = dot(machine_color(ui, &m.id));
                d.set_valign(Align::Center);
                r.append(&d);
                r.append(&label(&name, "ka-texto2"));
                b.append(&r);
            }
        }
        for (tok, t) in [("dim", tr("this computer itself")), ("control", tr("free"))] {
            let r = hbox(6, "");
            let d = dot(tok);
            d.set_valign(Align::Center);
            r.append(&d);
            r.append(&label(t, "ka-texto2"));
            p.share_legend.append(&r);
        }
        if !on.is_empty() {
            let note = label(tr("thin line: the memory given to the machine"), "ka-fraco2");
            note.set_margin_start(24);
            p.legend.append(&note);
        }
    }

    // 3 · the charts
    let points = 120;
    let ticks = |c: &Chart| {
        let (a, b) = match n {
            60 => ("−60 s", "−30 s"),
            600 => ("−10 min", "−5 min"),
            _ => ("−1 h", "−30 min"),
        };
        c.ticks[0].set_text(a);
        c.ticks[1].set_text(b);
        c.ticks[2].set_text(tr("now"));
    };
    // processor: share of the whole computer
    let mut s = vec![];
    for m in &on {
        if let Some(l) = live.get(&m.id) {
            s.push((machine_color(ui, &m.id), shrink(l.hist.series(n, |r| r.cpu), points), None));
        }
    }
    p.cpu.value.set_text(&format!("{:.0}%", vm_cpu * 100.0));
    p.cpu.unit.set_text(&trf("% of this computer's {n} CPUs · {w}", &[("n", host.cpus.to_string()), ("w", win.to_string())]));
    *p.cpu.data.borrow_mut() = ChartData { series: s, scale: ["100%".into(), "50%".into(), "0%".into()] };
    // memory: used and given, on a scale that fits the biggest
    // (in GiB steps, so the scale reads 1 GB, 2 GB, 5 GB…)
    let gib = 1024.0 * 1048576.0;
    let top = nice(on.iter().map(given).fold(1.0, f64::max) * 1.05 / gib) * gib;
    let mut s = vec![];
    let mut reserved = 0u64;
    for m in &on {
        if let Some(l) = live.get(&m.id) {
            reserved += m.memory_mb;
            s.push((machine_color(ui, &m.id), shrink(l.hist.series(n, |r| r.rss as f64 / top), points), Some(given(m) / top)));
        }
    }
    p.mem.value.set_text(&bytes_label(vm_mem));
    p.mem.unit.set_text(&trf(
        "in use · of {r} given ({t} in this computer) · {w}",
        &[("r", memory_label(reserved)), ("t", bytes_label(host_total)), ("w", win.to_string())],
    ));
    *p.mem.data.borrow_mut() = ChartData { series: s, scale: [bytes_label(top as u64), bytes_label((top / 2.0) as u64), "0".into()] };
    // disk and network: the busiest decides the scale
    let rate_chart = |c: &Chart, f: &dyn Fn(&crate::perf::Rates) -> f64, what: &str| {
        let raw: Vec<(&'static str, Vec<f64>)> =
            on.iter().filter_map(|m| live.get(&m.id).map(|l| (machine_color(ui, &m.id), l.hist.series(n, |r| f(r))))).collect();
        let max = nice(raw.iter().flat_map(|(_, v)| v.iter().copied()).fold(1024.0 * 1024.0, f64::max));
        let now: f64 = on.iter().filter_map(|m| live.get(&m.id).map(|l| f(&l.hist.now()))).sum();
        c.value.set_text(&rate_label(now));
        c.unit.set_text(&format!("{what} · {win}"));
        *c.data.borrow_mut() = ChartData {
            series: raw.into_iter().map(|(t, v)| (t, shrink(v.into_iter().map(|x| x / max).collect(), points), None)).collect(),
            scale: [rate_label(max), rate_label(max / 2.0), "0".into()],
        };
    };
    rate_chart(&p.disk, &|r| r.read_per_s + r.write_per_s, tr("read + write"));
    rate_chart(&p.net, &|r| r.net_rx_per_s.unwrap_or(0.0) + r.net_tx_per_s.unwrap_or(0.0), tr("received + sent (needs the machine's agent)"));
    // GPU: the card the machines with 3D use
    let with_gpu: Vec<&Machine> = on.iter().filter(|m| m.gpu != crate::model::GpuMode::Basic).collect();
    if let (Some(first), Some(h)) = (with_gpu.first(), super::gpu_page::host()) {
        let card = h.cards.iter().find(|c| c.render_node.is_some() && c.render_node == host.render_node).or(h.cards.first()).cloned();
        if let Some(card) = card {
            if !p.gpu_busy.replace(true) {
                let p2 = p.clone();
                let c2 = card.clone();
                background(
                    move || crate::gpu::load(&c2),
                    move |v| {
                        let mut hist = p2.gpu_hist.borrow_mut();
                        hist.push_back(v.unwrap_or(0) as f64 / 100.0);
                        while hist.len() > 3600 {
                            hist.pop_front();
                        }
                        p2.gpu_busy.set(false);
                    },
                );
            }
            let hist = p.gpu_hist.borrow();
            let v: Vec<f64> = hist.iter().rev().take(n).rev().copied().collect();
            p.gpu.value.set_text(&format!("{:.0}%", v.last().copied().unwrap_or(0.0) * 100.0));
            let names = with_gpu.iter().map(|m| m.name.clone()).collect::<Vec<_>>().join(", ");
            p.gpu.unit.set_text(&trf(
                "{g} · used by {m} · {w}",
                &[
                    ("g", card.name.split('[').nth(1).map(|s| s.trim_end_matches(']').to_string()).unwrap_or(card.name.clone())),
                    ("m", names),
                    ("w", win.to_string()),
                ],
            ));
            *p.gpu.data.borrow_mut() = ChartData {
                series: vec![(machine_color(ui, &first.id), shrink(v, points), None)],
                scale: ["100%".into(), "50%".into(), "0%".into()],
            };
        }
    } else {
        if super::gpu_page::host().is_none() {
            super::gpu_page::detect_later(|| {});
        }
        p.gpu.value.set_text("—");
        p.gpu.unit.set_text(tr("no machine uses this computer's GPU (Settings › Video and GPU)"));
        *p.gpu.data.borrow_mut() = ChartData { series: vec![], scale: ["100%".into(), "50%".into(), "0%".into()] };
    }
    for c in [&p.cpu, &p.mem, &p.gpu, &p.disk, &p.net] {
        ticks(c);
        for (l, t) in c.scale.iter().zip(c.data.borrow().scale.iter()) {
            l.set_text(t);
        }
        c.area.queue_draw();
    }

    // 4 · suggestions from the numbers, one click each
    let mut tips: Vec<(String, String, Option<(String, Box<dyn Fn()>)>)> = vec![];
    for (m, _, _, alert) in &words {
        if *alert {
            let more = (m.memory_mb + 4096).min(host.memory_mb.saturating_sub(2048).max(m.memory_mb));
            let (u, id) = (ui.clone(), m.id.clone());
            tips.push((
                trf("Give {m} more to {n}", &[("m", memory_label(more - m.memory_mb)), ("n", m.name.clone())]),
                tr("it has been at its memory limit · applies at the next start").to_string(),
                Some((tr("Apply").to_string(), Box::new(move || give_memory(&u, &id, more)))),
            ));
        }
    }
    for m in &on {
        if ui.state(&m.id) == RunState::Paused {
            let (u, id) = (ui.clone(), m.id.clone());
            tips.push((
                trf("Save {n}'s state and close it", &[("n", m.name.clone())]),
                trf("gives {m} back to this computer · it continues where it stopped", &[("m", memory_label(m.memory_mb))]),
                Some((tr("Save and close").to_string(), Box::new(move || u.save_state(&id)))),
            ));
        } else if let Some(l) = live.get(&m.id) {
            let mc = m.cpus.max(1) as f64 / host.cpus.max(1) as f64;
            let idle = streak(&l.hist.series(3600, |r| r.cpu / mc), |x| x < 0.02);
            if idle >= 600 {
                let (u, id) = (ui.clone(), m.id.clone());
                tips.push((
                    trf("{n} has been idle for {t}", &[("n", m.name.clone()), ("t", duration(idle))]),
                    trf("pausing it gives back its processors; its {m} stay reserved", &[("m", memory_label(m.memory_mb))]),
                    Some((tr("Pause").to_string(), Box::new(move || u.pause(&id)))),
                ));
            }
        }
    }
    let key = tips.iter().map(|t| t.0.clone()).collect::<Vec<_>>().join("|");
    if *p.tips_key.borrow() != key {
        *p.tips_key.borrow_mut() = key;
        while let Some(c) = p.tips.first_child() {
            p.tips.remove(&c);
        }
        let h = hbox(8, "");
        h.append(&super::icons::icon("spark", "accent", 24));
        h.append(&label(&tr("What the agent suggests").to_uppercase(), "ka-caps-acento"));
        p.tips.append(&h);
        if tips.is_empty() {
            let l = para(tr("Nothing to suggest now: the machines fit this computer."), "ka-fraco");
            l.set_margin_top(12);
            p.tips.append(&l);
        }
        for (i, (t, s, act)) in tips.into_iter().enumerate() {
            if i > 0 {
                let sep = separator();
                sep.set_margin_top(10);
                p.tips.append(&sep);
            }
            let r = hbox(12, "");
            r.set_margin_top(10);
            let v = vbox(2, "");
            v.set_hexpand(true);
            v.append(&para(&t, "ka-texto-forte"));
            v.append(&para(&s, "ka-fraco2"));
            r.append(&v);
            if let Some((lab, f)) = act {
                let b = button(&lab, "secundario");
                b.set_valign(Align::Center);
                b.connect_clicked(move |_| f());
                r.append(&b);
            }
            p.tips.append(&r);
        }
    }
}

fn find_label(w: &gtk::Widget, name: &str) -> Option<gtk::Label> {
    if w.widget_name() == name {
        return w.clone().downcast().ok();
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        if let Some(l) = find_label(&x, name) {
            return Some(l);
        }
        c = x.next_sibling();
    }
    None
}

/// More memory at the next start, after the person says yes.
fn give_memory(ui: &Rc<Ui>, id: &str, mb: u64) {
    let Some(m) = ui.machine(id) else { return };
    let idc = id.to_string();
    super::states::dialog(
        ui,
        &trf("Give {n} {m} of memory?", &[("n", m.name.clone()), ("m", memory_label(mb))]),
        &trf(
            "Now {a}. It applies at the next start of the machine; this computer has {t}.",
            &[("a", memory_label(m.memory_mb)), ("t", memory_label(ui.host.borrow().memory_mb))],
        ),
        tr("Cancel"),
        tr("Give it"),
        false,
        move |u| {
            let host = u.host.borrow().clone();
            match crate::settings::apply(&u.lib, &host, &idc, crate::settings::Setting::MemoryMb(mb)) {
                Ok(_) => {
                    *u.machines.borrow_mut() = u.lib.list();
                    u.changed(Change::Machines);
                    u.toast(tr("Saved: the machine gets the memory at its next start."), None);
                }
                Err(e) => u.toast(&e, None),
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machines_in_plain_words() {
        let gb = 1u64 << 30;
        let (t, _, alert) = in_words("Estúdio", RunState::Running, 0.1, 12 * gb, 12 * 1024, 600, 0);
        assert!(alert && !t.is_empty());
        let (_, _, alert) = in_words("Estúdio", RunState::Running, 0.1, 12 * gb, 12 * 1024, 5, 0);
        assert!(!alert, "a moment at the limit is not an alarm");
        let (t1, _, _) = in_words("Lab", RunState::Running, 0.7, gb, 8192, 0, 0);
        let (t2, _, _) = in_words("Lab", RunState::Running, 0.01, gb, 8192, 0, 0);
        assert_ne!(t1, t2, "working and calm read differently");
        let (t3, s3, _) = in_words("Lab", RunState::Paused, 0.0, gb, 8192, 0, 0);
        assert!(!t3.is_empty() && s3.contains("8 GB"), "{s3}");
    }

    #[test]
    fn charts_get_tidy_scales_and_few_points() {
        assert_eq!(nice(3.2), 5.0);
        assert_eq!(nice(17.0), 20.0);
        assert_eq!(nice(1000.0), 1000.0);
        assert_eq!(shrink((0..3600).map(|x| x as f64).collect(), 120).len(), 120);
        assert_eq!(streak(&[0.0, 1.0, 1.0, 1.0], |x| x > 0.5), 3);
    }
}

/// The page's subtitle for `n` machines on (n ≥ 1).
pub fn on_label(n: usize) -> String {
    if n == 1 {
        tr("1 machine on · measured every second, straight from its process").to_string()
    } else {
        trf("{n} machines on · measured every second, straight from each one's process", &[("n", n.to_string())])
    }
}

#[cfg(test)]
mod plural_tests {
    #[test]
    fn one_machine_is_singular() {
        assert!(super::on_label(1).starts_with("1 machine on ·"), "{}", super::on_label(1));
        assert!(super::on_label(2).starts_with("2 machines on ·"));
        let pt = crate::i18n::catalog(Some("pt_BR"));
        assert!(pt["1 machine on · measured every second, straight from its process"].starts_with("1 máquina ligada ·"));
    }
}
