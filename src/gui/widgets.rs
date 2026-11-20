//! Building blocks shared by the screens, after the Design System's components (classes in assets/css/base.css).

use super::{icons, theme};
use gtk::prelude::*;
use gtk::{glib, Align, Orientation};
use kalango_movimento as mov;

pub fn bx(o: Orientation, spacing: i32, class: &str) -> gtk::Box {
    let b = gtk::Box::new(o, spacing);
    for c in class.split_whitespace() {
        b.add_css_class(c);
    }
    b
}

pub fn hbox(spacing: i32, class: &str) -> gtk::Box {
    bx(Orientation::Horizontal, spacing, class)
}

pub fn vbox(spacing: i32, class: &str) -> gtk::Box {
    bx(Orientation::Vertical, spacing, class)
}

/// A left-aligned label (class names separated by spaces).
pub fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    for c in class.split_whitespace() {
        l.add_css_class(c);
    }
    l
}

/// A label that wraps inside its column.
pub fn para(text: &str, class: &str) -> gtk::Label {
    let l = label(text, class);
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    l.set_max_width_chars(1);
    l.set_hexpand(true);
    l
}

/// A label cut with "…" when there is no room.
pub fn line(text: &str, class: &str) -> gtk::Label {
    let l = label(text, class);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.set_max_width_chars(1);
    l.set_hexpand(true);
    l
}

/// Section caption ("RECURSOS").
pub fn caps(text: &str) -> gtk::Label {
    label(&text.to_uppercase(), "ka-caps")
}

pub fn spacer() -> gtk::Box {
    let b = gtk::Box::new(Orientation::Horizontal, 0);
    b.set_hexpand(true);
    b
}

pub fn separator() -> gtk::Box {
    let b = hbox(0, "ka-linha-div");
    b.set_hexpand(true);
    b
}

/// The Design System's Botão: "primario", "secundario", "plano", "perigo".
pub fn button(text: &str, kind: &str) -> gtk::Button {
    let b = gtk::Button::new();
    b.add_css_class("ka-botao");
    b.add_css_class(&format!("ka-{kind}"));
    let l = gtk::Label::new(Some(text));
    b.set_child(Some(&l));
    b.set_valign(Align::Center);
    b
}

/// A toolbar button: glyph (24 px box) and label, maybe a chevron.
pub fn tool_button(glyph: &str, text: &str, token: &str, chevron: bool) -> gtk::Button {
    let b = gtk::Button::new();
    b.add_css_class("ka-ferramenta");
    let row = hbox(3, "");
    row.append(&icons::icon(glyph, token, 24));
    let l = gtk::Label::new(Some(text));
    row.append(&l);
    if chevron {
        let c = icons::icon("chevdown", "muted", 24);
        c.set_margin_start(2);
        row.append(&c);
        b.add_css_class("com-seta");
    }
    b.set_child(Some(&row));
    b.set_valign(Align::Center);
    b
}

/// Changes a toolbar button's glyph and label.
pub fn set_tool(b: &gtk::Button, glyph: &str, text: &str, token: &str) {
    if let Some(row) = b.child().and_downcast::<gtk::Box>() {
        if let Some(img) = row.first_child().and_downcast::<gtk::Image>() {
            icons::set(&img, glyph, token, 24);
        }
        if let Some(l) = row.first_child().and_then(|c| c.next_sibling()).and_downcast::<gtk::Label>() {
            l.set_text(text);
        }
    }
}

/// A square glyph button (30 px): "", "ka-fundo" (control fill) or "ka-destaque" (accent).
pub fn icon_button(glyph: &str, token: &str, tip: &str, class: &str) -> gtk::Button {
    let b = gtk::Button::new();
    b.add_css_class("ka-icone");
    for c in class.split_whitespace() {
        b.add_css_class(c);
    }
    b.set_child(Some(&icons::icon(glyph, token, 24)));
    if !tip.is_empty() {
        b.set_tooltip_text(Some(tip));
    }
    b.set_valign(Align::Center);
    b
}

/// A text link ("Ver todos", "+ Adicionar pasta").
pub fn link(text: &str) -> gtk::Button {
    let b = gtk::Button::new();
    b.add_css_class("ka-link-botao");
    b.set_child(Some(&label(text, "")));
    b.set_halign(Align::Start);
    b.set_valign(Align::Center);
    b
}

pub fn color_class(token: &str) -> String {
    format!("cor-{}", token.trim_start_matches("cor/").trim_start_matches("k_"))
}

/// A small tinted chip.
pub fn chip(text: &str, token: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("ka-chip");
    l.add_css_class(&color_class(token));
    l.set_valign(Align::Center);
    l
}

/// A status dot.
pub fn dot(token: &str) -> gtk::Box {
    let d = hbox(0, "ka-ponto");
    d.add_css_class(&color_class(token));
    d.set_valign(Align::Center);
    d.set_halign(Align::Center);
    d
}

/// A coloured tile with a glyph (the source cards, the empty states).
pub fn tile(glyph: &str, token: &str, size: i32) -> gtk::Box {
    let t = hbox(0, "ka-tile");
    t.add_css_class(&color_class(token));
    t.set_size_request(size, size);
    t.set_halign(Align::Start);
    t.set_valign(Align::Start);
    let i = icons::icon(glyph, token, 24);
    i.set_hexpand(true);
    t.append(&i);
    // a fixed square: the child's expand must not make the tile grow
    t.set_hexpand(false);
    t
}

/// A tile with a letter (systems in the catalog have no logos here).
pub fn letter_tile(letter: &str, token: &str, size: i32) -> gtk::Box {
    let t = hbox(0, "ka-tile");
    t.add_css_class(&color_class(token));
    t.set_size_request(size, size);
    t.set_valign(Align::Center);
    let l = gtk::Label::new(Some(letter));
    l.add_css_class(&format!("cor-texto-{}", token));
    l.add_css_class(if size >= 48 { "ka-letra-grande" } else { "ka-letra" });
    l.set_hexpand(true);
    t.append(&l);
    t.set_hexpand(false);
    t.set_halign(Align::Start);
    t
}

/// The Design System's Filtro (chips that choose what a list shows).
pub fn filter(text: &str, active: bool) -> gtk::Button {
    let b = gtk::Button::new();
    b.add_css_class("ka-filtro");
    if active {
        b.add_css_class("ativo");
    }
    b.set_child(Some(&gtk::Label::new(Some(text))));
    b.set_valign(Align::Center);
    b
}

/// The Design System's Segmentado: returns the box and its buttons.
pub fn segmented(options: &[&str], active: usize) -> (gtk::Box, Vec<gtk::Button>) {
    let b = hbox(2, "ka-segmentado");
    b.set_valign(Align::Center);
    let mut v = vec![];
    for (i, o) in options.iter().enumerate() {
        let x = gtk::Button::new();
        x.set_child(Some(&gtk::Label::new(Some(o))));
        if i == active {
            x.add_css_class("ativo");
        }
        x.set_hexpand(true);
        b.append(&x);
        v.push(x);
    }
    for x in &v {
        let all = v.clone();
        x.connect_clicked(move |me| {
            for o in &all {
                o.remove_css_class("ativo");
            }
            me.add_css_class("ativo");
        });
    }
    (b, v)
}

/// The Design System's Seletor (a drop-down list).
pub fn select(options: &[String], active: usize) -> gtk::DropDown {
    let strs: Vec<&str> = options.iter().map(String::as_str).collect();
    let d = gtk::DropDown::from_strings(&strs);
    d.add_css_class("ka-seletor");
    d.set_selected(active as u32);
    d.set_valign(Align::Center);
    d
}

/// The Design System's Campo de texto: label, field (with a glyph), help.
pub fn field(label_text: &str, value: &str, help: &str, glyph: Option<&str>) -> (gtk::Box, gtk::Entry, gtk::Label) {
    let b = vbox(5, "");
    b.append(&label(label_text, "ka-rotulo"));
    let e = gtk::Entry::new();
    e.add_css_class("ka-campo");
    e.set_text(value);
    if let Some(g) = glyph {
        e.set_primary_icon_paintable(icons::texture(g, "muted", 24).as_ref());
    }
    b.append(&e);
    let h = label(help, "ka-ajuda");
    h.set_visible(!help.is_empty());
    b.append(&h);
    (b, e, h)
}

/// The Design System's Aviso em linha: kind "info", "atencao", "erro", "sucesso".
pub fn notice(kind: &str, text: &str, action: Option<&str>) -> (gtk::Box, Option<gtk::Button>, gtk::Label) {
    let b = hbox(10, "ka-aviso-linha");
    b.add_css_class(kind);
    let (glyph, tok) = match kind {
        "atencao" => ("alert", "gold"),
        "erro" => ("alert", "red"),
        "sucesso" => ("check", "teal"),
        _ => ("info", "blue"),
    };
    let i = icons::icon(glyph, tok, 24);
    b.append(&i);
    let l = para(text, "ka-aviso-texto");
    b.append(&l);
    let a = action.map(|t| {
        let x = gtk::Button::new();
        x.add_css_class("ka-aviso-acao");
        x.set_child(Some(&gtk::Label::new(Some(t))));
        x.set_valign(Align::Center);
        b.append(&x);
        x
    });
    (b, a, l)
}

/// A row of a settings group: title (+ subtitle), and the control at the right.
pub fn setting_row(title: &str, sub: &str, glyph: Option<&str>, control: Option<&gtk::Widget>) -> gtk::Box {
    let r = hbox(12, "ka-linha-ajuste");
    if let Some(g) = glyph {
        let i = icons::icon(g, "muted", 24);
        r.append(&i);
    }
    let t = vbox(2, "");
    t.set_valign(Align::Center);
    t.set_hexpand(true);
    t.append(&line(title, "ka-texto-medio"));
    if !sub.is_empty() {
        t.append(&line(sub, "ka-fraco2"));
    }
    r.append(&t);
    if let Some(c) = control {
        c.set_valign(Align::Center);
        r.append(c);
    }
    r
}

/// A settings group (titled card).
pub fn group(title: &str) -> gtk::Box {
    let g = vbox(0, "ka-grupo");
    let c = caps(title);
    c.set_margin_bottom(10);
    g.append(&c);
    g
}

/// Adds rows to a group with the hairlines between them.
pub fn group_add(g: &gtk::Box, row: &impl IsA<gtk::Widget>) {
    if g.last_child().is_some_and(|w| !w.has_css_class("ka-caps")) {
        let s = separator();
        s.set_margin_top(10);
        s.set_margin_bottom(10);
        g.append(&s);
    }
    g.append(row);
}

/// A progress bar in a token colour (usage bars).
pub fn usage_bar(frac: f64, token: &str) -> gtk::ProgressBar {
    let p = gtk::ProgressBar::new();
    p.add_css_class("ka-barra-uso");
    p.add_css_class(&color_class(token));
    p.set_fraction(frac.clamp(0.0, 1.0));
    p.set_valign(Align::Center);
    p
}

/// A small chart of a series (0..1), drawn in a token colour, with a soft area under it.
pub fn sparkline(height: i32, token: &'static str, area: bool) -> (gtk::DrawingArea, std::rc::Rc<std::cell::RefCell<Vec<f64>>>) {
    let data = std::rc::Rc::new(std::cell::RefCell::new(Vec::<f64>::new()));
    let da = gtk::DrawingArea::new();
    da.set_content_height(height);
    da.set_hexpand(true);
    let d = data.clone();
    da.set_draw_func(move |_, cr, w, h| {
        let v = d.borrow();
        if v.len() < 2 {
            return;
        }
        let (w, h) = (w as f64, h as f64 - 2.0);
        let pt = |i: usize, y: f64| (w * i as f64 / (v.len() - 1) as f64, 1.0 + h * (1.0 - y.clamp(0.0, 1.0)));
        if area {
            cr.move_to(0.0, h + 1.0);
            for (i, y) in v.iter().enumerate() {
                let (x, y) = pt(i, *y);
                cr.line_to(x, y);
            }
            cr.line_to(w, h + 1.0);
            cr.close_path();
            theme::source(cr, token, 0.14);
            let _ = cr.fill();
        }
        for (i, y) in v.iter().enumerate() {
            let (x, y) = pt(i, *y);
            if i == 0 {
                cr.move_to(x, y);
            } else {
                cr.line_to(x, y);
            }
        }
        theme::source(cr, token, 1.0);
        cr.set_line_width(1.5);
        cr.set_line_join(gtk::cairo::LineJoin::Round);
        let _ = cr.stroke();
    });
    (da, data)
}

/// Wraps a widget in the springs' animator.
pub fn animated(w: &impl IsA<gtk::Widget>) -> mov::Animavel {
    mov::Animavel::new(w)
}

/// A machine's picture (its screen, or a placeholder): fills the box, corners of 4 px.
pub fn screen_picture() -> gtk::Picture {
    let p = gtk::Picture::new();
    p.set_content_fit(gtk::ContentFit::Cover);
    p.add_css_class("ka-miniatura");
    p.set_overflow(gtk::Overflow::Hidden);
    p.set_can_shrink(true);
    p
}

/// Runs `work` on a worker thread and then `done` on the main thread with its result.
pub fn background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(T) + 'static) {
    glib::spawn_future_local(async move {
        if let Ok(r) = gtk::gio::spawn_blocking(work).await {
            done(r);
        }
    });
}

thread_local! {
    static LOGO_CACHE: std::cell::RefCell<std::collections::HashMap<(String, i32), gtk::gdk::Texture>> = std::cell::RefCell::new(Default::default());
}

fn logo_texture(id: &str, px: i32) -> Option<gtk::gdk::Texture> {
    if let Some(t) = LOGO_CACHE.with(|c| c.borrow().get(&(id.to_string(), px)).cloned()) {
        return Some(t);
    }
    let raw = crate::oslogo::bytes(id);
    let bytes = if raw.starts_with(b"<svg") {
        // drawn at twice the size it is shown, for sharp HiDPI screens
        String::from_utf8_lossy(raw).replacen("width=\"24\" height=\"24\"", &format!("width=\"{}\" height=\"{}\"", px * 2, px * 2), 1).into_bytes()
    } else {
        raw.to_vec()
    };
    let t = gtk::gdk::Texture::from_bytes(&glib::Bytes::from_owned(bytes)).ok()?;
    LOGO_CACHE.with(|c| c.borrow_mut().insert((id.to_string(), px), t.clone()));
    Some(t)
}

/// A system's mark on a neutral light tile (cor/knob with a cor/border line), so its brand colour reads in both
/// themes. `system` is a name, a file name or a volume label; without a mark it is the KalangoOS symbol.
pub fn os_logo(system: &str, size: i32) -> gtk::Box {
    let id = crate::oslogo::os_id(system);
    let t = hbox(0, "ka-logo");
    if size < 40 {
        t.add_css_class("pequeno");
    }
    t.set_size_request(size, size);
    t.set_hexpand(false);
    t.set_vexpand(false);
    t.set_halign(Align::Start);
    t.set_valign(Align::Center);
    let inner = (size as f64 * if id == "kalangoos" { 0.78 } else { 0.6 }).round() as i32;
    let img = gtk::Image::from_paintable(logo_texture(id, inner).as_ref());
    img.set_pixel_size(inner);
    img.set_size_request(inner, inner);
    img.set_halign(Align::Center);
    img.set_valign(Align::Center);
    img.set_hexpand(true);
    img.set_vexpand(true);
    t.append(&img);
    t.set_tooltip_text(Some(system));
    t
}

/// What a machine runs, for its mark: the name it was given, else its installation image's name or label.
pub fn machine_system(m: &crate::model::Machine) -> String {
    if !m.os.trim().is_empty() && crate::oslogo::os_id(&m.os) != "kalangoos" {
        return m.os.clone();
    }
    if let Some(iso) = &m.cdrom {
        let p = std::path::Path::new(iso);
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if crate::oslogo::os_id(&name) != "kalangoos" {
            return name;
        }
        if let Some(l) = crate::oslogo::iso_label(p) {
            return l;
        }
    }
    m.os.clone()
}
