//! Our own VNC (RFB 3.8) client for the machine's screen, over the Unix socket QEMU serves (never the network).
//!
//! It asks for 32-bit pixels in the order GDK calls B8G8R8X8, the raw encoding (the socket is local: copying is
//! cheaper than compressing), and the pseudo-encodings QEMU offers: the screen changing size, the pointer's shape,
//! QEMU's extended key events (keys by position, so any keyboard layout works) and the extended clipboard (text
//! copied on either side reaches the other; QEMU relays it to spice-vdagent in the guest).
//!
//! A thread reads the socket and keeps the framebuffer; the window takes the latest frame when it draws. Input goes
//! out through `Sender`.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

const ENC_RAW: i32 = 0;
const ENC_COPYRECT: i32 = 1;
const ENC_CURSOR: i32 = -239;
const ENC_DESKTOP_SIZE: i32 = -223;
const ENC_EXT_KEY: i32 = -258;
const ENC_EXT_CLIPBOARD: i32 = 0xC0A1_E5CEu32 as i32;

const CLIP_TEXT: u32 = 1;
const CLIP_CAPS: u32 = 1 << 24;
const CLIP_REQUEST: u32 = 1 << 25;
const CLIP_PEEK: u32 = 1 << 26;
const CLIP_NOTIFY: u32 = 1 << 27;
const CLIP_PROVIDE: u32 = 1 << 28;

/// The pointer's look as the guest draws it.
#[derive(Clone, Debug, Default)]
pub struct Cursor {
    pub width: u32,
    pub height: u32,
    pub hot_x: u32,
    pub hot_y: u32,
    /// RGBA, straight alpha
    pub rgba: Vec<u8>,
}

#[derive(Default)]
pub struct Shared {
    pub width: u32,
    pub height: u32,
    /// B8G8R8X8, width × height × 4
    pub pixels: Vec<u8>,
    /// bumps on every change of the picture
    pub serial: u64,
    pub cursor: Option<Cursor>,
    pub cursor_serial: u64,
    /// text the guest copied (taken by the window to put on this computer's clipboard)
    pub guest_clipboard: Option<String>,
    /// the guest asked for our clipboard: the window answers with `Sender::provide_text`
    pub clipboard_wanted: bool,
    pub ext_keys: bool,
    pub ext_clipboard: bool,
    /// the desktop name the server gave (RFB ServerInit)
    #[allow(dead_code)]
    pub name: String,
    /// the connection ended (the machine turned off, or an error)
    pub closed: Option<String>,
}

pub struct Session {
    pub shared: Arc<(Mutex<Shared>, Condvar)>,
    pub sender: Sender,
}

/// Sends input to the machine (cheap to clone; writes are serialised).
#[derive(Clone)]
pub struct Sender {
    w: Arc<Mutex<UnixStream>>,
    shared: Arc<(Mutex<Shared>, Condvar)>,
}

fn rd<R: Read>(r: &mut R, n: usize) -> std::io::Result<Vec<u8>> {
    let mut b = vec![0u8; n];
    r.read_exact(&mut b)?;
    Ok(b)
}
fn u8_<R: Read>(r: &mut R) -> std::io::Result<u8> {
    Ok(rd(r, 1)?[0])
}
fn u16_<R: Read>(r: &mut R) -> std::io::Result<u16> {
    let b = rd(r, 2)?;
    Ok(u16::from_be_bytes([b[0], b[1]]))
}
fn u32_<R: Read>(r: &mut R) -> std::io::Result<u32> {
    let b = rd(r, 4)?;
    Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// The handshake: version, no authentication (the socket is only ours), shared session, server's size and name.
fn handshake(s: &mut UnixStream) -> Result<(u32, u32, String), String> {
    let e = |e: std::io::Error| e.to_string();
    let ver = rd(s, 12).map_err(e)?;
    if !ver.starts_with(b"RFB ") {
        return Err("not a VNC server".into());
    }
    s.write_all(b"RFB 003.008\n").map_err(e)?;
    let n = u8_(s).map_err(e)?;
    if n == 0 {
        let len = u32_(s).map_err(e)? as usize;
        return Err(String::from_utf8_lossy(&rd(s, len).map_err(e)?).to_string());
    }
    let types = rd(s, n as usize).map_err(e)?;
    if !types.contains(&1) {
        return Err("the VNC server asks for a password".into());
    }
    s.write_all(&[1]).map_err(e)?;
    if u32_(s).map_err(e)? != 0 {
        return Err("VNC security failed".into());
    }
    s.write_all(&[1]).map_err(e)?; // shared
    let w = u16_(s).map_err(e)? as u32;
    let h = u16_(s).map_err(e)? as u32;
    let _pf = rd(s, 16).map_err(e)?;
    let nl = u32_(s).map_err(e)? as usize;
    let name = String::from_utf8_lossy(&rd(s, nl).map_err(e)?).to_string();
    Ok((w, h, name))
}

fn set_pixel_format() -> Vec<u8> {
    // 32 bpp, depth 24, little endian, true colour, 255 max, red at bit 16, green 8, blue 0 → bytes B G R X
    let mut m = vec![0u8, 0, 0, 0];
    m.extend_from_slice(&[32, 24, 0, 1]);
    m.extend_from_slice(&255u16.to_be_bytes());
    m.extend_from_slice(&255u16.to_be_bytes());
    m.extend_from_slice(&255u16.to_be_bytes());
    m.extend_from_slice(&[16, 8, 0, 0, 0, 0]);
    m
}

fn set_encodings() -> Vec<u8> {
    let encs = [ENC_RAW, ENC_COPYRECT, ENC_DESKTOP_SIZE, ENC_CURSOR, ENC_EXT_KEY, ENC_EXT_CLIPBOARD];
    let mut m = vec![2u8, 0];
    m.extend_from_slice(&(encs.len() as u16).to_be_bytes());
    for e in encs {
        m.extend_from_slice(&e.to_be_bytes());
    }
    m
}

fn update_request(incremental: bool, w: u32, h: u32) -> Vec<u8> {
    let mut m = vec![3u8, incremental as u8, 0, 0, 0, 0];
    m.extend_from_slice(&(w as u16).to_be_bytes());
    m.extend_from_slice(&(h as u16).to_be_bytes());
    m
}

/// Connects to a machine's screen and starts the reading thread.
pub fn connect(path: &Path) -> Result<Session, String> {
    let mut s = UnixStream::connect(path).map_err(|e| format!("{}: {e}", path.display()))?;
    s.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let (w, h, name) = handshake(&mut s)?;
    s.set_read_timeout(None).ok();
    let mut out = set_pixel_format();
    out.extend(set_encodings());
    out.extend(update_request(false, w, h));
    s.write_all(&out).map_err(|e| e.to_string())?;
    let shared =
        Arc::new((Mutex::new(Shared { width: w, height: h, pixels: vec![0; (w * h * 4) as usize], name, ..Default::default() }), Condvar::new()));
    let writer = Arc::new(Mutex::new(s.try_clone().map_err(|e| e.to_string())?));
    let sender = Sender { w: writer.clone(), shared: shared.clone() };
    let sh = shared.clone();
    std::thread::Builder::new()
        .name("vnc".into())
        .spawn(move || {
            let r = read_loop(s, &sh, &writer);
            let (m, cv) = &*sh;
            let mut g = m.lock().unwrap();
            g.closed = Some(match r {
                Ok(()) => String::new(),
                Err(e) => e,
            });
            cv.notify_all();
        })
        .map_err(|e| e.to_string())?;
    Ok(Session { shared, sender })
}

fn read_loop(s: UnixStream, sh: &Arc<(Mutex<Shared>, Condvar)>, writer: &Arc<Mutex<UnixStream>>) -> Result<(), String> {
    let mut r = std::io::BufReader::with_capacity(1 << 20, s);
    let e = |e: std::io::Error| if e.kind() == std::io::ErrorKind::UnexpectedEof { "closed".to_string() } else { e.to_string() };
    loop {
        let t = match u8_(&mut r) {
            Ok(t) => t,
            Err(err) if err.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(err) => return Err(err.to_string()),
        };
        match t {
            0 => {
                let _pad = u8_(&mut r).map_err(e)?;
                let n = u16_(&mut r).map_err(e)?;
                let mut changed = false;
                for _ in 0..n {
                    let x = u16_(&mut r).map_err(e)? as u32;
                    let y = u16_(&mut r).map_err(e)? as u32;
                    let w = u16_(&mut r).map_err(e)? as u32;
                    let h = u16_(&mut r).map_err(e)? as u32;
                    let enc = u32_(&mut r).map_err(e)? as i32;
                    match enc {
                        ENC_RAW => {
                            let data = rd(&mut r, (w * h * 4) as usize).map_err(e)?;
                            let (m, _) = &**sh;
                            let mut g = m.lock().unwrap();
                            blit(&mut g, x, y, w, h, &data);
                            changed = true;
                        }
                        ENC_COPYRECT => {
                            let sx = u16_(&mut r).map_err(e)? as u32;
                            let sy = u16_(&mut r).map_err(e)? as u32;
                            let (m, _) = &**sh;
                            let mut g = m.lock().unwrap();
                            copy_rect(&mut g, sx, sy, x, y, w, h);
                            changed = true;
                        }
                        ENC_DESKTOP_SIZE => {
                            let (m, _) = &**sh;
                            let mut g = m.lock().unwrap();
                            g.width = w;
                            g.height = h;
                            g.pixels = vec![0; (w * h * 4) as usize];
                            changed = true;
                        }
                        ENC_CURSOR => {
                            let pix = rd(&mut r, (w * h * 4) as usize).map_err(e)?;
                            let mask = rd(&mut r, (w.div_ceil(8) * h) as usize).map_err(e)?;
                            let (m, _) = &**sh;
                            let mut g = m.lock().unwrap();
                            g.cursor = Some(decode_cursor(w, h, x, y, &pix, &mask));
                            g.cursor_serial += 1;
                        }
                        ENC_EXT_KEY => {
                            sh.0.lock().unwrap().ext_keys = true;
                        }
                        other => return Err(format!("VNC: unexpected encoding {other}")),
                    }
                }
                {
                    let (m, cv) = &**sh;
                    let mut g = m.lock().unwrap();
                    if changed {
                        g.serial += 1;
                    }
                    let (w, h) = (g.width, g.height);
                    drop(g);
                    cv.notify_all();
                    writer.lock().unwrap().write_all(&update_request(true, w, h)).map_err(|x| x.to_string())?;
                }
            }
            1 => {
                // colour map: never with true colour, but skip it if it comes
                let _ = rd(&mut r, 3).map_err(e)?;
                let n = u16_(&mut r).map_err(e)?;
                let _ = rd(&mut r, n as usize * 6).map_err(e)?;
            }
            2 => {} // bell
            3 => {
                let _ = rd(&mut r, 3).map_err(e)?;
                let len = u32_(&mut r).map_err(e)? as i32;
                if len >= 0 {
                    // classic cut text (Latin-1)
                    let b = rd(&mut r, len as usize).map_err(e)?;
                    let text: String = b.iter().map(|&c| c as char).collect();
                    sh.0.lock().unwrap().guest_clipboard = Some(text);
                } else {
                    let payload = rd(&mut r, (-len) as usize).map_err(e)?;
                    handle_ext_clipboard(&payload, sh, writer)?;
                }
            }
            150 => {
                // end of continuous updates (QEMU extension): nothing to do
            }
            other => return Err(format!("VNC: unknown message {other}")),
        }
    }
}

fn blit(g: &mut Shared, x: u32, y: u32, w: u32, h: u32, data: &[u8]) {
    let fw = g.width;
    if x + w > fw || y + h > g.height {
        return;
    }
    for row in 0..h {
        let src = (row * w * 4) as usize;
        let dst = (((y + row) * fw + x) * 4) as usize;
        g.pixels[dst..dst + (w * 4) as usize].copy_from_slice(&data[src..src + (w * 4) as usize]);
    }
}

fn copy_rect(g: &mut Shared, sx: u32, sy: u32, x: u32, y: u32, w: u32, h: u32) {
    let fw = g.width;
    if sx + w > fw || x + w > fw || sy + h > g.height || y + h > g.height {
        return;
    }
    let rows: Vec<u32> = if sy < y { (0..h).rev().collect() } else { (0..h).collect() };
    for row in rows {
        let s = (((sy + row) * fw + sx) * 4) as usize;
        let d = (((y + row) * fw + x) * 4) as usize;
        g.pixels.copy_within(s..s + (w * 4) as usize, d);
    }
}

fn decode_cursor(w: u32, h: u32, hx: u32, hy: u32, pix: &[u8], mask: &[u8]) -> Cursor {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    let stride = w.div_ceil(8);
    for yy in 0..h {
        for xx in 0..w {
            let i = ((yy * w + xx) * 4) as usize;
            let on = mask[(yy * stride + xx / 8) as usize] & (0x80 >> (xx % 8)) != 0;
            rgba.extend_from_slice(&[pix[i + 2], pix[i + 1], pix[i], if on { 255 } else { 0 }]);
        }
    }
    Cursor { width: w, height: h, hot_x: hx, hot_y: hy, rgba }
}

fn clip_msg(flags: u32, data: &[u8]) -> Vec<u8> {
    let mut m = vec![6u8, 0, 0, 0];
    m.extend_from_slice(&(-((4 + data.len()) as i32)).to_be_bytes());
    m.extend_from_slice(&flags.to_be_bytes());
    m.extend_from_slice(data);
    m
}

/// Text for a Provide message: zlib( u32 size, text, NUL ).
pub fn clip_pack(text: &str) -> Vec<u8> {
    use flate2::write::ZlibEncoder;
    let mut raw = Vec::with_capacity(text.len() + 5);
    let body: Vec<u8> = text.replace('\n', "\r\n").into_bytes();
    raw.extend_from_slice(&((body.len() + 1) as u32).to_be_bytes());
    raw.extend_from_slice(&body);
    raw.push(0);
    let mut z = ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    let _ = z.write_all(&raw);
    z.finish().unwrap_or_default()
}

pub fn clip_unpack(z: &[u8]) -> Option<String> {
    use flate2::read::ZlibDecoder;
    let mut raw = vec![];
    ZlibDecoder::new(z).read_to_end(&mut raw).ok()?;
    if raw.len() < 4 {
        return None;
    }
    let n = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
    let body = raw.get(4..4 + n)?;
    let body = body.strip_suffix(&[0]).unwrap_or(body);
    Some(String::from_utf8_lossy(body).replace("\r\n", "\n"))
}

fn handle_ext_clipboard(p: &[u8], sh: &Arc<(Mutex<Shared>, Condvar)>, writer: &Arc<Mutex<UnixStream>>) -> Result<(), String> {
    if p.len() < 4 {
        return Ok(());
    }
    let flags = u32::from_be_bytes([p[0], p[1], p[2], p[3]]);
    let mut w = writer.lock().unwrap();
    if flags & CLIP_CAPS != 0 {
        sh.0.lock().unwrap().ext_clipboard = true;
        // our capabilities: text, up to 10 MB, every action
        let mut d = vec![];
        d.extend_from_slice(&(10u32 << 20).to_be_bytes());
        w.write_all(&clip_msg(CLIP_CAPS | CLIP_TEXT | CLIP_REQUEST | CLIP_PEEK | CLIP_NOTIFY | CLIP_PROVIDE, &d)).map_err(|e| e.to_string())?;
    }
    if flags & CLIP_NOTIFY != 0 && flags & CLIP_TEXT != 0 {
        // the guest copied text: ask for it
        w.write_all(&clip_msg(CLIP_REQUEST | CLIP_TEXT, &[])).map_err(|e| e.to_string())?;
    }
    if flags & CLIP_PROVIDE != 0 && flags & CLIP_TEXT != 0 {
        if let Some(t) = clip_unpack(&p[4..]) {
            sh.0.lock().unwrap().guest_clipboard = Some(t);
        }
    }
    if flags & (CLIP_REQUEST | CLIP_PEEK) != 0 {
        sh.0.lock().unwrap().clipboard_wanted = true;
    }
    Ok(())
}

impl Sender {
    fn send(&self, b: &[u8]) {
        let _ = self.w.lock().unwrap().write_all(b);
    }

    /// The pointer at (x, y) in the machine's pixels, with the buttons held (1 left, 2 middle, 4 right, 8/16 wheel).
    pub fn pointer(&self, x: u32, y: u32, buttons: u8) {
        let mut m = vec![5u8, buttons];
        m.extend_from_slice(&(x.min(65535) as u16).to_be_bytes());
        m.extend_from_slice(&(y.min(65535) as u16).to_be_bytes());
        self.send(&m);
    }

    /// A wheel step: up (true) or down, as a press and release of button 4 or 5.
    pub fn wheel(&self, x: u32, y: u32, buttons: u8, up: bool) {
        let b = if up { 8 } else { 16 };
        self.pointer(x, y, buttons | b);
        self.pointer(x, y, buttons);
    }

    /// A key, by keysym and by position (evdev keycode, as GDK reports minus 8). The position is used when QEMU
    /// accepted extended key events, so the guest's layout decides the character.
    pub fn key(&self, keysym: u32, evdev: u32, down: bool) {
        let ext = self.shared.0.lock().unwrap().ext_keys;
        let xt = evdev_to_xt(evdev);
        if ext && xt != 0 {
            let mut m = vec![255u8, 0];
            m.extend_from_slice(&(down as u16).to_be_bytes());
            m.extend_from_slice(&keysym.to_be_bytes());
            m.extend_from_slice(&xt.to_be_bytes());
            self.send(&m);
        } else {
            let mut m = vec![4u8, down as u8, 0, 0];
            m.extend_from_slice(&keysym.to_be_bytes());
            self.send(&m);
        }
    }

    /// Ctrl+Alt+Delete (and others) as a sequence of positions.
    pub fn combo(&self, keys: &[(u32, u32)]) {
        for (sym, ev) in keys {
            self.key(*sym, *ev, true);
        }
        for (sym, ev) in keys.iter().rev() {
            self.key(*sym, *ev, false);
        }
    }

    /// Tells the guest this computer's clipboard has new text (it asks for it when it wants it).
    pub fn notify_text(&self) {
        if self.shared.0.lock().unwrap().ext_clipboard {
            self.send(&clip_msg(CLIP_NOTIFY | CLIP_TEXT, &[]));
        }
    }

    /// Gives the guest our clipboard's text (after it asked).
    pub fn provide_text(&self, text: &str) {
        let ext = {
            let mut g = self.shared.0.lock().unwrap();
            g.clipboard_wanted = false;
            g.ext_clipboard
        };
        if ext {
            self.send(&clip_msg(CLIP_PROVIDE | CLIP_TEXT, &clip_pack(text)));
        } else {
            // the classic message, Latin-1 only
            let b: Vec<u8> = text.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect();
            let mut m = vec![6u8, 0, 0, 0];
            m.extend_from_slice(&(b.len() as u32).to_be_bytes());
            m.extend_from_slice(&b);
            self.send(&m);
        }
    }

    pub fn close(&self) {
        let _ = self.w.lock().unwrap().shutdown(std::net::Shutdown::Both);
    }
}

/// Linux evdev keycodes to XT scancodes as QEMU's extended key event wants them (two-byte E0 codes have the top bit
/// of the second byte set). Codes 1–88 are the same in both.
pub fn evdev_to_xt(c: u32) -> u32 {
    match c {
        1..=83 | 86..=88 => c,
        89 => 0x73,  // RO (ABNT2 "/?")
        121 => 0x7e, // KPCOMMA (ABNT2 keypad ".")
        96 => 0x9c,  // KPENTER
        97 => 0x9d,  // RIGHTCTRL
        98 => 0xb5,  // KPSLASH
        99 => 0xb7,  // SYSRQ
        100 => 0xb8, // RIGHTALT
        102 => 0xc7, // HOME
        103 => 0xc8, // UP
        104 => 0xc9, // PAGEUP
        105 => 0xcb, // LEFT
        106 => 0xcd, // RIGHT
        107 => 0xcf, // END
        108 => 0xd0, // DOWN
        109 => 0xd1, // PAGEDOWN
        110 => 0xd2, // INSERT
        111 => 0xd3, // DELETE
        113 => 0xa0, // MUTE
        114 => 0xae, // VOLUMEDOWN
        115 => 0xb0, // VOLUMEUP
        119 => 0xc6, // PAUSE
        125 => 0xdb, // LEFTMETA
        126 => 0xdc, // RIGHTMETA
        127 => 0xdd, // COMPOSE (menu)
        _ => 0,
    }
}

/// Evdev codes of keys the toolbar sends.
pub mod keys {
    pub const CTRL: (u32, u32) = (0xffe3, 29);
    pub const ALT: (u32, u32) = (0xffe9, 56);
    pub const DELETE: (u32, u32) = (0xffff, 111);
    pub const BACKSPACE: (u32, u32) = (0xff08, 14);
    pub const META: (u32, u32) = (0xffeb, 125);
    pub const PRINT: (u32, u32) = (0xff61, 99);
    pub const F: [(u32, u32); 12] = [
        (0xffbe, 59),
        (0xffbf, 60),
        (0xffc0, 61),
        (0xffc1, 62),
        (0xffc2, 63),
        (0xffc3, 64),
        (0xffc4, 65),
        (0xffc5, 66),
        (0xffc6, 67),
        (0xffc7, 68),
        (0xffc8, 87),
        (0xffc9, 88),
    ];
}

/// Waits until the screen changed after `serial` (or `timeout`); the new serial.
pub fn wait_frame(shared: &Arc<(Mutex<Shared>, Condvar)>, serial: u64, timeout: Duration) -> u64 {
    let (m, cv) = &**shared;
    let g = m.lock().unwrap();
    let (g, _) = cv.wait_timeout_while(g, timeout, |s| s.serial <= serial && s.closed.is_none()).unwrap();
    g.serial
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_text_round_trips() {
        let z = clip_pack("olá\nmundo");
        assert_eq!(clip_unpack(&z).as_deref(), Some("olá\nmundo"));
    }

    #[test]
    fn messages_have_the_right_shape() {
        assert_eq!(set_pixel_format().len(), 20);
        let e = set_encodings();
        assert_eq!(e.len(), 4 + 4 * 6);
        assert_eq!(&e[e.len() - 4..], &0xC0A1_E5CEu32.to_be_bytes());
        let c = clip_msg(CLIP_NOTIFY | CLIP_TEXT, &[]);
        assert_eq!(c.len(), 12);
        assert_eq!(i32::from_be_bytes([c[4], c[5], c[6], c[7]]), -4);
    }

    #[test]
    fn keys_map_to_xt() {
        assert_eq!(evdev_to_xt(1), 1); // Esc
        assert_eq!(evdev_to_xt(30), 0x1e); // A
        assert_eq!(evdev_to_xt(103), 0xc8); // Up
        assert_eq!(evdev_to_xt(89), 0x73); // ABNT2 /
        assert_eq!(evdev_to_xt(500), 0);
    }

    #[test]
    fn copy_rect_overlapping() {
        let mut g = Shared { width: 4, height: 4, pixels: (0..64).collect(), ..Default::default() };
        copy_rect(&mut g, 0, 0, 0, 1, 4, 2);
        assert_eq!(&g.pixels[16..32], &(0..16).collect::<Vec<u8>>()[..]);
        assert_eq!(&g.pixels[32..48], &(16..32).collect::<Vec<u8>>()[..]);
    }

    #[test]
    fn cursor_mask_becomes_alpha() {
        let pix = vec![10, 20, 30, 0, 1, 2, 3, 0];
        let c = decode_cursor(2, 1, 0, 0, &pix, &[0b1000_0000]);
        assert_eq!(c.rgba, vec![30, 20, 10, 255, 3, 2, 1, 0]);
    }
}

/// Writes RGBA pixels as a PNG (no extra crate: zlib from flate2 and a CRC table).
pub fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    use std::io::Write;
    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for b in data {
            c ^= *b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend(crc(&body).to_be_bytes());
    }
    if rgba.len() < (w * h * 4) as usize {
        return Err("short frame".into());
    }
    let mut raw = Vec::with_capacity(((w * 4 + 1) * h) as usize);
    for row in rgba.chunks((w * 4) as usize).take(h as usize) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(&raw).map_err(|e| e.to_string())?;
    let data = z.finish().map_err(|e| e.to_string())?;
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = vec![];
    ihdr.extend(w.to_be_bytes());
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &data);
    chunk(&mut out, b"IEND", &[]);
    std::fs::write(path, out).map_err(|e| e.to_string())
}

/// One frame of a machine's screen through its VNC socket, as a PNG (for GL cards, where QEMU's screendump has no
/// surface).
pub fn grab_png(sock: &Path, to: &Path) -> Result<(), String> {
    let s = connect(sock)?;
    let mut serial = 0;
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        serial = wait_frame(&s.shared, serial, Duration::from_millis(500));
        let g = s.shared.0.lock().unwrap();
        if serial > 0 && !g.pixels.is_empty() {
            // B8G8R8X8 → RGBA
            let rgba: Vec<u8> = g.pixels.chunks(4).flat_map(|p| [p[2], p[1], p[0], 255]).collect();
            let r = write_png(to, g.width, g.height, &rgba);
            drop(g);
            s.sender.close();
            return r;
        }
    }
    s.sender.close();
    Err("no frame".into())
}

#[cfg(test)]
mod png_tests {
    #[test]
    fn a_png_gdk_can_read() {
        let p = std::env::temp_dir().join(format!("kvd-png-{}.png", std::process::id()));
        super::write_png(&p, 2, 1, &[255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
        let b = std::fs::read(&p).unwrap();
        assert_eq!(&b[1..4], b"PNG");
        let t = gtk::gdk::Texture::from_filename(&p).expect("valid PNG");
        assert_eq!((gtk::prelude::TextureExt::width(&t), gtk::prelude::TextureExt::height(&t)), (2, 1));
        let _ = std::fs::remove_file(&p);
    }
}
