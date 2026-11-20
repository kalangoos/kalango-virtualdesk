//! Desempenho (frame "Desempenho"): the running machines' processor, memory, disk and network, measured every second
//! on their QEMU processes; one big chart for the chosen machine and a sparkline for each.

use super::widgets::*;
use super::{theme, Change, RunState, Ui};
use crate::i18n::{tr, trf};
use crate::model::bytes_label;
use crate::perf::rate_label;
use gtk::prelude::*;
use gtk::Align;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type Series = Rc<RefCell<Vec<f64>>>;

struct Page {
    sub: gtk::Label,
    tiles: Vec<(gtk::Label, gtk::Label, gtk::DrawingArea, Series)>,
    chart: gtk::DrawingArea,
    chart_cpu: Series,
    chart_mem: Series,
    chart_title: gtk::Label,
    chart_sub: gtk::Label,
    now: gtk::Label,
    list: gtk::Box,
    tips: gtk::Box,
    chosen: RefCell<Option<String>>,
    window: Cell<usize>,
    list_key: RefCell<String>,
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
    h.append(&seg);
    col.append(&h);
    let trow = hbox(16, "");
    trow.set_homogeneous(true);
    trow.set_margin_top(20);
    let mut tiles = vec![];
    for (t, tok) in [(tr("Processor"), "teal"), (tr("Memory"), "gold"), (tr("Disk"), "blue"), (tr("Network"), "purple")] {
        let k = vbox(4, "ka-cartao ka-tile-desempenho");
        k.append(&caps(t));
        let v = label("—", "ka-grande");
        v.set_margin_top(6);
        k.append(&v);
        let s = line("", "ka-fraco2");
        k.append(&s);
        let (da, data) = sparkline(34, tok, true);
        da.set_margin_top(10);
        k.append(&da);
        trow.append(&k);
        tiles.push((v, s, da, data));
    }
    col.append(&trow);
    let row = hbox(16, "");
    row.set_margin_top(16);
    row.set_vexpand(true);
    let big = vbox(0, "ka-cartao ka-grafico");
    big.set_hexpand(true);
    let bh = hbox(8, "");
    let bt = vbox(4, "");
    bt.set_hexpand(true);
    let chart_title = label("", "ka-titulo3");
    let chart_sub = label("", "ka-fraco");
    bt.append(&chart_title);
    bt.append(&chart_sub);
    bh.append(&bt);
    for (t, tok) in [(tr("Processor"), "teal"), (tr("Memory"), "gold")] {
        bh.append(&dot(tok));
        let l = label(t, "ka-texto2");
        l.set_margin_end(8);
        bh.append(&l);
    }
    big.append(&bh);
    let chart = gtk::DrawingArea::new();
    chart.set_vexpand(true);
    chart.set_content_height(300);
    chart.set_margin_top(20);
    big.append(&chart);
    let now = label("", "ka-texto2");
    now.set_margin_top(14);
    big.append(&now);
    row.append(&big);
    let right = vbox(0, "ka-cartao ka-por-maquina");
    right.set_size_request(440, -1);
    right.append(&caps(tr("Per machine")));
    let list = vbox(8, "");
    list.set_margin_top(12);
    right.append(&list);
    let tips = vbox(8, "");
    tips.set_margin_top(16);
    right.append(&tips);
    row.append(&right);
    col.append(&row);
    let chart_cpu: Series = Rc::new(RefCell::new(vec![]));
    let chart_mem: Series = Rc::new(RefCell::new(vec![]));
    {
        let (c, m) = (chart_cpu.clone(), chart_mem.clone());
        chart.set_draw_func(move |_, cr, w, h| {
            let (w, h) = (w as f64, h as f64 - 20.0);
            for i in 0..5 {
                let y = (h * i as f64 / 4.0).round() + 0.5;
                theme::source(cr, "border", 1.0);
                cr.set_line_width(1.0);
                cr.move_to(0.0, y);
                cr.line_to(w, y);
                let _ = cr.stroke();
                theme::source(cr, "dim", 1.0);
                cr.set_font_size(10.0);
                cr.move_to(0.0, y + 12.0);
                let _ = cr.show_text(&format!("{}%", 100 - i * 25));
            }
            for (data, tok, area) in [(c.borrow(), "teal", true), (m.borrow(), "gold", false)] {
                if data.len() < 2 {
                    continue;
                }
                let pt = |i: usize, v: f64| (w * i as f64 / (data.len() - 1) as f64, h * (1.0 - v.clamp(0.0, 1.0)));
                if area {
                    cr.move_to(0.0, h);
                    for (i, v) in data.iter().enumerate() {
                        let (x, y) = pt(i, *v);
                        cr.line_to(x, y);
                    }
                    cr.line_to(w, h);
                    cr.close_path();
                    theme::source(cr, tok, 0.14);
                    let _ = cr.fill();
                }
                for (i, v) in data.iter().enumerate() {
                    let (x, y) = pt(i, *v);
                    if i == 0 {
                        cr.move_to(x, y)
                    } else {
                        cr.line_to(x, y)
                    }
                }
                theme::source(cr, tok, 1.0);
                cr.set_line_width(1.5);
                let _ = cr.stroke();
            }
        });
    }
    let p = Rc::new(Page {
        sub,
        tiles,
        chart,
        chart_cpu,
        chart_mem,
        chart_title,
        chart_sub,
        now,
        list,
        tips,
        chosen: RefCell::new(None),
        window: Cell::new(60),
        list_key: RefCell::new(String::new()),
    });
    for (i, b) in btns.iter().enumerate() {
        let (u, p2) = (ui.clone(), p.clone());
        b.connect_clicked(move |_| {
            p2.window.set([60, 600, 3600][i]);
            update(&u, &p2);
        });
    }
    {
        let p2 = p.clone();
        ui.on_change(move |u, c| {
            if u.page() == "desempenho" && matches!(c, Change::Live | Change::Machines) {
                update(u, &p2);
            }
        });
        let p3 = p.clone();
        ui.on_page(move |u, page| {
            if page == "desempenho" {
                update(u, &p3);
            }
        });
    }
    let sc = gtk::ScrolledWindow::new();
    sc.set_hscrollbar_policy(gtk::PolicyType::Never);
    sc.set_child(Some(&col));
    sc.upcast()
}

fn update(ui: &Rc<Ui>, p: &Rc<Page>) {
    let ms = ui.machines.borrow().clone();
    let on: Vec<_> = ms.iter().filter(|m| matches!(ui.state(&m.id), RunState::Running | RunState::Paused)).cloned().collect();
    let host = ui.host.borrow().clone();
    p.sub.set_text(&if on.is_empty() {
        tr("No machine running").to_string()
    } else {
        trf("{n} running · measured every second, straight from each one's process", &[("n", on.len().to_string())])
    });
    let n = p.window.get();
    let live = ui.live.borrow();
    // totals
    let mut cpu = vec![0.0; n];
    let mut mem = vec![0.0; n];
    let mut disk = vec![0.0; n];
    let mut net = vec![0.0; n];
    let (mut c_now, mut m_now, mut r_now, mut w_now, mut rx_now, mut tx_now, mut reserved) = (0.0, 0u64, 0.0, 0.0, 0.0, 0.0, 0u64);
    for m in &on {
        reserved += m.memory_mb;
        if let Some(l) = live.get(&m.id) {
            for (i, v) in l.hist.series(n, |r| r.cpu).iter().enumerate() {
                cpu[i] += v;
            }
            for (i, v) in l.hist.series(n, |r| r.rss as f64 / (host.memory_mb.max(1) as f64 * 1048576.0)).iter().enumerate() {
                mem[i] += v;
            }
            for (i, v) in l.hist.series(n, |r| (r.read_per_s + r.write_per_s) / 104_857_600.0).iter().enumerate() {
                disk[i] += v;
            }
            for (i, v) in l.hist.series(n, |r| r.net_rx_per_s.unwrap_or(0.0) / 10_485_760.0).iter().enumerate() {
                net[i] += v;
            }
            let r = l.hist.now();
            c_now += r.cpu;
            m_now += r.rss;
            r_now += r.read_per_s;
            w_now += r.write_per_s;
            rx_now += r.net_rx_per_s.unwrap_or(0.0);
            tx_now += r.net_tx_per_s.unwrap_or(0.0);
        }
    }
    let vals = [
        (format!("{:.0}%", c_now * 100.0), trf("of the {n} CPUs of this computer", &[("n", host.cpus.to_string())]), cpu),
        (
            bytes_label(m_now),
            trf(
                "of {r} reserved · {t} in all",
                &[("r", crate::model::memory_label(reserved)), ("t", crate::model::memory_label(host.memory_mb / 1024 * 1024))],
            ),
            mem,
        ),
        (rate_label(r_now + w_now), trf("read {r} · write {w}", &[("r", rate_label(r_now)), ("w", rate_label(w_now))]), disk),
        (
            rate_label(rx_now + tx_now),
            if rx_now + tx_now > 0.0 {
                trf("receiving {r} · sending {t}", &[("r", rate_label(rx_now)), ("t", rate_label(tx_now))])
            } else {
                tr("measured by the guest agent").to_string()
            },
            net,
        ),
    ];
    for ((v, s, da, data), (a, b, series)) in p.tiles.iter().zip(vals) {
        v.set_text(&a);
        s.set_text(&b);
        *data.borrow_mut() = series;
        da.queue_draw();
    }
    // the chosen machine
    if p.chosen.borrow().as_ref().is_none_or(|c| !on.iter().any(|m| &m.id == c)) {
        *p.chosen.borrow_mut() = on.first().map(|m| m.id.clone());
    }
    let chosen = p.chosen.borrow().clone();
    match chosen.as_ref().and_then(|c| ui.machine(c)) {
        Some(m) => {
            p.chart_title.set_text(&m.name);
            let since = live.get(&m.id).and_then(|l| l.since).map(super::library_page::ago).unwrap_or_default();
            p.chart_sub.set_text(&format!(
                "{} · {} · {} · {}",
                m.os,
                super::library_page::cpus_label(m.cpus),
                crate::model::memory_label(m.memory_mb),
                since
            ));
            if let Some(l) = live.get(&m.id) {
                let mc = m.cpus.max(1) as f64 / host.cpus.max(1) as f64;
                *p.chart_cpu.borrow_mut() = l.hist.series(n, |r| r.cpu / mc);
                *p.chart_mem.borrow_mut() = l.hist.series(n, |r| r.rss as f64 / (m.memory_mb as f64 * 1048576.0));
                let r = l.hist.now();
                let gpu = super::gpu_page::usage_text(ui, &m).map(|g| format!(" · {g}")).unwrap_or_default();
                p.now.set_text(
                    &(trf(
                        "Now: CPU {c}% · memory {m} of {t} · disk {d} · network ↓ {n}",
                        &[
                            ("c", format!("{:.0}", r.cpu / mc * 100.0)),
                            ("m", bytes_label(r.rss)),
                            ("t", crate::model::memory_label(m.memory_mb)),
                            ("d", rate_label(r.read_per_s + r.write_per_s)),
                            ("n", r.net_rx_per_s.map(rate_label).unwrap_or_else(|| "—".into())),
                        ],
                    ) + &gpu),
                );
            }
        }
        None => {
            p.chart_title.set_text(tr("No machine running"));
            p.chart_sub.set_text(tr("Start a machine to see its processor and memory here."));
            p.chart_cpu.borrow_mut().clear();
            p.chart_mem.borrow_mut().clear();
            p.now.set_text("");
        }
    }
    p.chart.queue_draw();
    // per machine list: rebuilt when the set changes, values updated in place
    let key = format!("{:?}|{:?}", on.iter().map(|m| m.id.clone()).collect::<Vec<_>>(), chosen);
    if *p.list_key.borrow() != key {
        *p.list_key.borrow_mut() = key;
        while let Some(c) = p.list.first_child() {
            p.list.remove(&c);
        }
        for m in &on {
            let r = vbox(6, "ka-linha-desempenho");
            if chosen.as_deref() == Some(&m.id) {
                r.add_css_class("escolhido");
            }
            let h = hbox(6, "");
            h.append(&dot(if ui.state(&m.id) == RunState::Paused { "gold" } else { "teal" }));
            h.append(&line(&m.name, "ka-texto-forte"));
            r.append(&h);
            let s = label("", "ka-fraco");
            s.set_widget_name(&format!("v-{}", m.id));
            r.append(&s);
            let (da, data) = sparkline(24, "teal", false);
            da.set_widget_name(&format!("g-{}", m.id));
            unsafe {
                da.set_data("serie", data);
            }
            r.append(&da);
            let gc = gtk::GestureClick::new();
            let (u, p2, id) = (ui.clone(), p.clone(), m.id.clone());
            gc.connect_released(move |_, _, _, _| {
                *p2.chosen.borrow_mut() = Some(id.clone());
                update(&u, &p2);
            });
            r.add_controller(gc);
            p.list.append(&r);
        }
        if on.is_empty() {
            p.list.append(&label(tr("Nothing running now."), "ka-fraco"));
        }
    }
    let mut c = p.list.first_child();
    while let Some(row) = c {
        let mut x = row.first_child();
        while let Some(w) = x {
            let name = w.widget_name().to_string();
            if let Some(id) = name.strip_prefix("v-") {
                if let (Some(l), Some(m)) = (live.get(id), ui.machine(id)) {
                    let r = l.hist.now();
                    let st = if ui.state(id) == RunState::Paused {
                        tr("paused").to_string()
                    } else {
                        format!("CPU {:.0}%", r.cpu * host.cpus as f64 / m.cpus.max(1) as f64 * 100.0)
                    };
                    if let Some(lb) = w.downcast_ref::<gtk::Label>() {
                        lb.set_text(&format!("{st} · {}", bytes_label(r.rss)));
                    }
                }
            }
            if let Some(id) = name.strip_prefix("g-") {
                if let (Some(l), Some(m)) = (live.get(id), ui.machine(id)) {
                    let mc = m.cpus.max(1) as f64 / host.cpus.max(1) as f64;
                    unsafe {
                        if let Some(d) = w.data::<Series>("serie") {
                            *d.as_ref().borrow_mut() = l.hist.series(n.min(120), |r| r.cpu / mc);
                        }
                    }
                    w.queue_draw();
                }
            }
            x = w.next_sibling();
        }
        c = row.next_sibling();
    }
    drop(live);
    // tips: a paused machine holding memory
    while let Some(c) = p.tips.first_child() {
        p.tips.remove(&c);
    }
    if let Some(m) = on.iter().find(|m| ui.state(&m.id) == RunState::Paused) {
        p.tips.append(&separator());
        p.tips.append(&caps(tr("Tips")));
        let (n, a, _) = notice(
            "atencao",
            &trf(
                "{n} is paused and holds {m}. Saving its state and closing gives the memory back; it continues where it stopped.",
                &[("n", m.name.clone()), ("m", crate::model::memory_label(m.memory_mb))],
            ),
            Some(tr("Save state and close")),
        );
        if let Some(a) = a {
            let (u, id) = (ui.clone(), m.id.clone());
            a.connect_clicked(move |_| u.save_state(&id));
        }
        p.tips.append(&n);
    }
    let _ = Align::Start;
}
