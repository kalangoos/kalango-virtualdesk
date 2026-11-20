//! The machine's screen inside our window: the VNC frames drawn in a picture that keeps the proportion, and the
//! keyboard, pointer, wheel and clipboard sent to the machine. Ctrl+Alt gives the keyboard back to this computer.

use crate::vnc;
use gtk::glib::translate::IntoGlib;
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub struct Display {
    pub picture: gtk::Picture,
    session: RefCell<Option<vnc::Session>>,
    serial: Cell<u64>,
    cursor_serial: Cell<u64>,
    buttons: Cell<u8>,
    last_pos: Cell<(u32, u32)>,
    ctrl: Cell<bool>,
    alt: Cell<bool>,
    /// keys held in the machine (released when the keyboard is let go)
    held: RefCell<Vec<(u32, u32)>>,
    /// what we last put on this computer's clipboard (so it is not sent back)
    ours: RefCell<Option<String>>,
    pub clipboard_on: Cell<bool>,
    on_release: RefCell<Option<Box<dyn Fn()>>>,
    on_closed: RefCell<Option<Box<dyn Fn(String)>>>,
    on_capture: RefCell<Option<Box<dyn Fn()>>>,
    pub size: Cell<(u32, u32)>,
}

impl Display {
    pub fn new() -> Rc<Display> {
        let p = gtk::Picture::new();
        p.set_content_fit(gtk::ContentFit::Contain);
        p.set_can_shrink(true);
        p.set_focusable(true);
        p.set_hexpand(true);
        p.set_vexpand(true);
        p.add_css_class("ka-tela-maquina");
        let d = Rc::new(Display {
            picture: p,
            session: RefCell::new(None),
            serial: Cell::new(0),
            cursor_serial: Cell::new(0),
            buttons: Cell::new(0),
            last_pos: Cell::new((0, 0)),
            ctrl: Cell::new(false),
            alt: Cell::new(false),
            held: RefCell::new(vec![]),
            ours: RefCell::new(None),
            clipboard_on: Cell::new(true),
            on_release: RefCell::new(None),
            on_closed: RefCell::new(None),
            on_capture: RefCell::new(None),
            size: Cell::new((0, 0)),
        });
        d.input();
        d.ticks();
        d
    }

    pub fn on_release(&self, f: impl Fn() + 'static) {
        *self.on_release.borrow_mut() = Some(Box::new(f));
    }

    pub fn on_capture(&self, f: impl Fn() + 'static) {
        *self.on_capture.borrow_mut() = Some(Box::new(f));
    }

    pub fn on_closed(&self, f: impl Fn(String) + 'static) {
        *self.on_closed.borrow_mut() = Some(Box::new(f));
    }

    pub fn connected(&self) -> bool {
        self.session.borrow().as_ref().is_some_and(|s| s.shared.0.lock().unwrap().closed.is_none())
    }

    /// Connects to the machine's VNC socket.
    pub fn connect(&self, path: &std::path::Path) -> Result<(), String> {
        self.disconnect();
        let s = vnc::connect(path)?;
        *self.session.borrow_mut() = Some(s);
        self.serial.set(0);
        Ok(())
    }

    pub fn disconnect(&self) {
        if let Some(s) = self.session.borrow_mut().take() {
            s.sender.close();
        }
    }

    pub fn sender(&self) -> Option<vnc::Sender> {
        self.session.borrow().as_ref().map(|s| s.sender.clone())
    }

    /// The picture where the frame is drawn: (offset x, offset y, scale).
    fn mapping(&self) -> Option<(f64, f64, f64)> {
        let (fw, fh) = self.size.get();
        if fw == 0 || fh == 0 {
            return None;
        }
        let (w, h) = (self.picture.width() as f64, self.picture.height() as f64);
        let s = (w / fw as f64).min(h / fh as f64);
        Some(((w - fw as f64 * s) / 2.0, (h - fh as f64 * s) / 2.0, s))
    }

    fn to_guest(&self, x: f64, y: f64) -> Option<(u32, u32)> {
        let (ox, oy, s) = self.mapping()?;
        let (fw, fh) = self.size.get();
        let gx = ((x - ox) / s).clamp(0.0, fw as f64 - 1.0);
        let gy = ((y - oy) / s).clamp(0.0, fh as f64 - 1.0);
        Some((gx as u32, gy as u32))
    }

    fn input(self: &Rc<Self>) {
        let p = &self.picture;
        let motion = gtk::EventControllerMotion::new();
        let d = Rc::downgrade(self);
        motion.connect_motion(move |_, x, y| {
            let Some(d) = d.upgrade() else { return };
            if let (Some(snd), Some((gx, gy))) = (d.sender(), d.to_guest(x, y)) {
                d.last_pos.set((gx, gy));
                snd.pointer(gx, gy, d.buttons.get());
            }
        });
        p.add_controller(motion);
        let click = gtk::GestureClick::new();
        click.set_button(0);
        let d = Rc::downgrade(self);
        click.connect_pressed(move |g, _, x, y| {
            let Some(d) = d.upgrade() else { return };
            if !d.picture.has_focus() {
                d.picture.grab_focus();
                if let Some(f) = d.on_capture.borrow().as_ref() {
                    f();
                }
            }
            let bit = match g.current_button() {
                1 => 1,
                2 => 2,
                3 => 4,
                _ => 0,
            };
            d.buttons.set(d.buttons.get() | bit);
            if let (Some(snd), Some((gx, gy))) = (d.sender(), d.to_guest(x, y)) {
                snd.pointer(gx, gy, d.buttons.get());
            }
        });
        let d = Rc::downgrade(self);
        click.connect_released(move |g, _, x, y| {
            let Some(d) = d.upgrade() else { return };
            let bit = match g.current_button() {
                1 => 1,
                2 => 2,
                3 => 4,
                _ => 0,
            };
            d.buttons.set(d.buttons.get() & !bit);
            if let (Some(snd), Some((gx, gy))) = (d.sender(), d.to_guest(x, y)) {
                snd.pointer(gx, gy, d.buttons.get());
            }
        });
        p.add_controller(click);
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE);
        let d = Rc::downgrade(self);
        scroll.connect_scroll(move |_, _, dy| {
            let Some(d) = d.upgrade() else { return glib::Propagation::Proceed };
            if let Some(snd) = d.sender() {
                let (x, y) = d.last_pos.get();
                for _ in 0..(dy.abs().round().max(1.0) as u32) {
                    snd.wheel(x, y, d.buttons.get(), dy < 0.0);
                }
            }
            glib::Propagation::Stop
        });
        p.add_controller(scroll);
        let keys = gtk::EventControllerKey::new();
        let d = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, keyval, keycode, _| {
            let Some(d) = d.upgrade() else { return glib::Propagation::Proceed };
            let sym = keyval.into_glib();
            let ev = keycode.saturating_sub(8);
            match keyval {
                gdk::Key::Control_L | gdk::Key::Control_R => d.ctrl.set(true),
                gdk::Key::Alt_L | gdk::Key::Alt_R | gdk::Key::ISO_Level3_Shift => d.alt.set(true),
                _ => {}
            }
            if d.ctrl.get()
                && d.alt.get()
                && matches!(keyval, gdk::Key::Control_L | gdk::Key::Control_R | gdk::Key::Alt_L | gdk::Key::Alt_R | gdk::Key::ISO_Level3_Shift)
            {
                d.release();
                return glib::Propagation::Stop;
            }
            if let Some(s) = d.sender() {
                s.key(sym, ev, true);
                d.held.borrow_mut().push((sym, ev));
            }
            glib::Propagation::Stop
        });
        let d = Rc::downgrade(self);
        keys.connect_key_released(move |_, keyval, keycode, _| {
            let Some(d) = d.upgrade() else { return };
            match keyval {
                gdk::Key::Control_L | gdk::Key::Control_R => d.ctrl.set(false),
                gdk::Key::Alt_L | gdk::Key::Alt_R | gdk::Key::ISO_Level3_Shift => d.alt.set(false),
                _ => {}
            }
            let ev = keycode.saturating_sub(8);
            if let Some(s) = d.sender() {
                s.key(keyval.into_glib(), ev, false);
            }
            d.held.borrow_mut().retain(|(_, e)| *e != ev);
        });
        p.add_controller(keys);
        // focus leaves the picture: whatever is held is let go in the machine
        let focus = gtk::EventControllerFocus::new();
        let d = Rc::downgrade(self);
        focus.connect_leave(move |_| {
            if let Some(d) = d.upgrade() {
                d.let_go_keys();
            }
        });
        p.add_controller(focus);
        // this computer's clipboard changed: tell the machine there is new text
        if let Some(disp) = gdk::Display::default() {
            let clip = disp.clipboard();
            let d = Rc::downgrade(self);
            clip.connect_changed(move |c| {
                let Some(d) = d.upgrade() else { return };
                if !d.clipboard_on.get() || c.is_local() {
                    return;
                }
                if let Some(s) = d.sender() {
                    s.notify_text();
                }
            });
        }
    }

    fn let_go_keys(&self) {
        let held = std::mem::take(&mut *self.held.borrow_mut());
        if let Some(s) = self.sender() {
            for (sym, ev) in held.iter().rev() {
                s.key(*sym, *ev, false);
            }
        }
        self.ctrl.set(false);
        self.alt.set(false);
    }

    /// Gives the keyboard back to this computer (Ctrl+Alt).
    pub fn release(&self) {
        self.let_go_keys();
        if let Some(r) = self.picture.root() {
            gtk::prelude::GtkWindowExt::set_focus(r.downcast_ref::<gtk::Window>().unwrap(), None::<&gtk::Widget>);
        }
        if let Some(f) = self.on_release.borrow().as_ref() {
            f();
        }
    }

    /// Takes the newest frame, the pointer's shape and the clipboard on every frame of the window.
    fn ticks(self: &Rc<Self>) {
        let d = Rc::downgrade(self);
        self.picture.add_tick_callback(move |p, _| {
            let Some(d) = d.upgrade() else { return glib::ControlFlow::Break };
            let shared = d.session.borrow().as_ref().map(|s| s.shared.clone());
            let Some(shared) = shared else { return glib::ControlFlow::Continue };
            let mut texture = None;
            let mut cursor = None;
            let guest_clip;
            let mut wanted = false;
            let mut closed = None;
            {
                let mut g = shared.0.lock().unwrap();
                if g.serial != d.serial.get() && g.width > 0 {
                    d.serial.set(g.serial);
                    d.size.set((g.width, g.height));
                    let bytes = glib::Bytes::from(&g.pixels[..]);
                    texture =
                        Some(gdk::MemoryTexture::new(g.width as i32, g.height as i32, gdk::MemoryFormat::B8g8r8x8, &bytes, (g.width * 4) as usize));
                }
                if g.cursor_serial != d.cursor_serial.get() {
                    d.cursor_serial.set(g.cursor_serial);
                    cursor = g.cursor.clone();
                }
                guest_clip = g.guest_clipboard.take();
                if g.clipboard_wanted {
                    wanted = true;
                    g.clipboard_wanted = false;
                }
                if let Some(c) = g.closed.take() {
                    closed = Some(c);
                }
            }
            if let Some(t) = texture {
                p.set_paintable(Some(&t));
            }
            if let Some(c) = cursor {
                if c.width > 0 && c.height > 0 {
                    let bytes = glib::Bytes::from(&c.rgba[..]);
                    let tex = gdk::MemoryTexture::new(c.width as i32, c.height as i32, gdk::MemoryFormat::R8g8b8a8, &bytes, (c.width * 4) as usize);
                    // the guest draws at its own size: scale the hotspot with the picture
                    let cur = gdk::Cursor::from_texture(&tex, c.hot_x as i32, c.hot_y as i32, None);
                    p.set_cursor(Some(&cur));
                } else {
                    p.set_cursor_from_name(Some("none"));
                }
            }
            if d.clipboard_on.get() {
                if let (Some(text), Some(disp)) = (guest_clip, gdk::Display::default()) {
                    *d.ours.borrow_mut() = Some(text.clone());
                    disp.clipboard().set_text(&text);
                }
                if wanted {
                    if let (Some(disp), Some(snd)) = (gdk::Display::default(), d.sender()) {
                        disp.clipboard().read_text_async(None::<&gtk::gio::Cancellable>, move |r| {
                            if let Ok(Some(t)) = r {
                                snd.provide_text(&t);
                            }
                        });
                    }
                }
            }
            if let Some(c) = closed {
                *d.session.borrow_mut() = None;
                if let Some(f) = d.on_closed.borrow().as_ref() {
                    f(c);
                }
            }
            glib::ControlFlow::Continue
        });
    }
}
