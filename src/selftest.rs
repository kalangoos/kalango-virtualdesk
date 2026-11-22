//! `kalango-virtualdesk --selftest <folder> <image.iso>`: the whole backend against a real QEMU/KVM, in a library
//! inside `<folder>` (never the person's own): create, start from the image, see the screen over VNC, type, pause and
//! continue, snapshot with memory and go back to it, save state and resume, measure, turn off, clone, delete.
//! Prints each step and exits with an error at the first one that fails.

use crate::library::{Host, Library};
use crate::model::{Machine, Snapshot};
use crate::{perf, qemu, vnc};
use std::path::Path;
use std::time::{Duration, Instant};

fn step(name: &str, r: Result<String, String>) -> Result<(), String> {
    match r {
        Ok(s) => {
            println!("ok   {name}{}{s}", if s.is_empty() { "" } else { " — " });
            Ok(())
        }
        Err(e) => {
            println!("FAIL {name} — {e}");
            Err(format!("{name}: {e}"))
        }
    }
}

/// Waits up to `timeout` for the screen to change `n` times and to show something that is not all black.
fn wait_screen(s: &vnc::Session, timeout: Duration) -> Result<String, String> {
    let start = Instant::now();
    let mut serial = 0;
    loop {
        serial = vnc::wait_frame(&s.shared, serial, Duration::from_millis(500));
        let g = s.shared.0.lock().unwrap();
        if let Some(c) = &g.closed {
            return Err(format!("VNC closed: {c}"));
        }
        let lit = g.pixels.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 60).count();
        if lit > 200 {
            return Ok(format!("{}×{}, {lit} lit pixels, frame {}", g.width, g.height, g.serial));
        }
        drop(g);
        if start.elapsed() > timeout {
            return Err("the screen stayed black".into());
        }
    }
}

pub fn run(dir: &Path, iso: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let dir = &std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let iso = &std::fs::canonicalize(iso).map_err(|e| format!("{}: {e}", iso.display()))?;
    let r = steps(dir, iso);
    // whatever happened, no machine of the test is left running
    let lib = Library::at(dir.join("maquinas"));
    for m in lib.list() {
        if qemu::is_running(&lib, &m.id) {
            let _ = qemu::kill(&lib, &m.id);
        }
    }
    r
}

fn steps(dir: &Path, iso: &Path) -> Result<(), String> {
    let lib = Library::at(dir.join("maquinas"));
    let host = Host::detect(&lib);
    step(
        "host",
        Ok(format!("{} CPUs, {} MB, kvm={}, qemu={:?}, ovmf={}", host.cpus, host.memory_mb, host.kvm, host.qemu, host.ovmf_code.is_some())),
    )?;
    let mut m = Machine::new("", "Teste do VirtualDesk");
    m.os = "Alpine".into();
    m.cpus = 2;
    m.memory_mb = 512;
    m.disks[0].size_gb = 2;
    m.cdrom = Some(iso.display().to_string());
    m.boot_cd_first = true;
    m.shared.push(crate::model::SharedFolder { path: dir.display().to_string(), tag: "teste".into(), read_only: true });
    let mut m = lib.create(m)?;
    step("create", Ok(format!("{} in {}", m.id, lib.dir(&m.id).display())))?;
    // the times are part of the result: how long until QEMU runs, and until the machine shows something
    let t0 = Instant::now();
    step("start", qemu::start_or_resume(&lib, &m, &host).map(|n| format!("{} ms {}", t0.elapsed().as_millis(), n.join("; "))))?;
    let paths = qemu::run_paths(&lib, &m.id);
    step("running", qemu::running_pid(&lib, &m.id).map(|p| format!("pid {p}")).ok_or("no process".into()))?;
    let s = vnc::connect(&paths.vnc)?;
    step("vnc", wait_screen(&s, Duration::from_secs(60)).map(|w| format!("{w} · {} ms after start", t0.elapsed().as_millis())))?;
    // boot to the login prompt, log in as root (Alpine's live image has no password) and type something
    std::thread::sleep(Duration::from_secs(25));
    let type_text = |t: &str| {
        for c in t.chars() {
            let (sym, ev, shift) = ascii_key(c);
            if shift {
                s.sender.key(0xffe1, 42, true);
            }
            s.sender.key(sym, ev, true);
            s.sender.key(sym, ev, false);
            if shift {
                s.sender.key(0xffe1, 42, false);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    };
    type_text("root\n");
    std::thread::sleep(Duration::from_secs(2));
    type_text("echo kalango > /root/marca && mkdir -p /mnt/t && mount -t 9p -o trans=virtio teste /mnt/t && ls /mnt/t\n");
    std::thread::sleep(Duration::from_secs(2));
    // the guest agent: network through the NAT, the package from Alpine's mirror, started on its virtio port
    type_text("ip link set eth0 up; udhcpc -i eth0 -q; printf \"https://dl-cdn.alpinelinux.org/alpine/latest-stable/main\\nhttps://dl-cdn.alpinelinux.org/alpine/latest-stable/community\\n\" > /etc/apk/repositories; apk update -q; apk add -q qemu-guest-agent; for p in /sys/class/virtio-ports/*; do [ \"$(cat $p/name)\" = org.qemu.guest_agent.0 ] && qemu-ga -d -m virtio-serial -p /dev/$(basename $p); done\n");
    let t0 = Instant::now();
    while !crate::guest::available(&lib, &m.id) && t0.elapsed() < Duration::from_secs(90) {
        std::thread::sleep(Duration::from_secs(2));
    }
    let agent = crate::guest::available(&lib, &m.id);
    if !agent {
        let _ = qemu::screenshot(&lib, &m.id, &dir.join("falha.png"));
    }
    step(
        "guest agent",
        if agent {
            Ok(format!("answers after {:.0} s, ip {:?}", t0.elapsed().as_secs_f64(), crate::guest::ipv4(&lib, &m.id)))
        } else {
            Err("no answer (network or mirror down?)".into())
        },
    )?;
    step("guest network counters", crate::guest::net_counters(&lib, &m.id).map(|(rx, tx)| format!("rx {rx} tx {tx}")).ok_or("none".into()))?;
    let ext = s.shared.0.lock().unwrap().ext_keys;
    step("keyboard", Ok(format!("extended keys {}", if ext { "on" } else { "off" })))?;
    // pointer
    s.sender.pointer(100, 100, 0);
    let shot = dir.join("tela.png");
    step("screenshot", qemu::screenshot(&lib, &m.id, &shot).map(|_| shot.display().to_string()))?;
    step(
        "pause",
        qemu::pause(&lib, &m.id).and_then(|_| qemu::state(&lib, &m.id).ok_or("no state".into())).and_then(|st| {
            if st == "paused" {
                Ok(st)
            } else {
                Err(st)
            }
        }),
    )?;
    step(
        "continue",
        qemu::resume(&lib, &m.id).and_then(|_| qemu::state(&lib, &m.id).ok_or("no state".into())).and_then(|st| {
            if st == "running" {
                Ok(st)
            } else {
                Err(st)
            }
        }),
    )?;
    // performance
    let pid = qemu::running_pid(&lib, &m.id).unwrap();
    let mut h = perf::History::default();
    for _ in 0..3 {
        h.push(perf::sample(pid).ok_or("no sample")?, host.cpus);
        std::thread::sleep(Duration::from_millis(500));
    }
    let r = h.now();
    step("perf", Ok(format!("cpu {:.1}%, memory {}", r.cpu * 100.0, crate::model::bytes_label(r.rss))))?;
    // snapshot with memory, change something, go back. A mounted 9p folder blocks it (QEMU cannot save that
    // state): first the explanation, then unmount and try again
    let tag = m.next_snapshot_tag();
    match qemu::snapshot_save(&lib, &m, &tag) {
        Err(e)
            if e == crate::i18n::tr("A shared folder is mounted in the machine: unmount it there (or turn the machine off) to keep its memory.") =>
        {
            step("snapshot refused while a folder is mounted", Ok(e))?
        }
        Err(e) => return step("snapshot refused while a folder is mounted", Err(e)),
        Ok(_) => return step("snapshot refused while a folder is mounted", Err("it was not refused".into())),
    }
    type_text("umount /mnt/t\n");
    std::thread::sleep(Duration::from_secs(1));
    let t0 = Instant::now();
    let with_mem = qemu::snapshot_save(&lib, &m, &tag).inspect_err(|e| println!("FAIL snapshot save — {e}"))?;
    m.snapshots.push(Snapshot {
        tag: tag.clone(),
        name: "Antes do teste".into(),
        parent: None,
        created: crate::model::now(),
        with_memory: with_mem,
        description: String::new(),
    });
    m.current_snapshot = Some(tag.clone());
    lib.save(&m)?;
    step("snapshot save", Ok(format!("{tag}, memory {with_mem}, {:.1} s", t0.elapsed().as_secs_f64())))?;
    type_text("rm /root/marca\n");
    std::thread::sleep(Duration::from_secs(1));
    let t0 = Instant::now();
    step("snapshot load", qemu::snapshot_load(&lib, &m, &host, &tag, true).map(|_| format!("{:.1} s", t0.elapsed().as_secs_f64())))?;
    step("running after load", qemu::state(&lib, &m.id).filter(|s| s == "running").ok_or("not running".into()))?;
    // the file removed after the snapshot is back
    let mut back = Err(String::from("no answer"));
    for _ in 0..20 {
        back = crate::qmp::GuestAgent::connect(&paths.qga, Duration::from_secs(3))
            .and_then(|mut g| g.run("/bin/cat", &["/root/marca"], Duration::from_secs(5)));
        if back.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    step(
        "state restored",
        back.and_then(
            |(c, out, _)| if c == 0 && out.trim() == "kalango" { Ok("/root/marca is back".into()) } else { Err(format!("exit {c}: {out}")) },
        ),
    )?;
    let disk = lib.disk_path(&m, &m.disks[0]);
    step("snapshot in disk", Ok(format!("{:?}", qemu::disk_snapshots(&disk))))?;
    // save state and close, then resume
    s.sender.close();
    step("save state and close", qemu::save_state_and_close(&lib, &m).map(|_| String::new()))?;
    m.saved_state = true;
    lib.save(&m)?;
    step("off", if qemu::is_running(&lib, &m.id) { Err("still running".into()) } else { Ok(String::new()) })?;
    step("resume saved state", qemu::start_or_resume(&lib, &m, &host).map(|n| n.join("; ")))?;
    m.saved_state = false;
    lib.save(&m)?;
    let s2 = vnc::connect(&paths.vnc)?;
    step("vnc after resume", wait_screen(&s2, Duration::from_secs(30)))?;
    s2.sender.close();
    step("snapshot delete", qemu::snapshot_delete(&lib, &m, &tag).map(|_| String::new()))?;
    m.forget_snapshot(&tag);
    lib.save(&m)?;
    step("turn off", qemu::kill(&lib, &m.id).map(|_| String::new()))?;
    // offline snapshot and clone
    let tag2 = m.next_snapshot_tag();
    step("offline snapshot", qemu::snapshot_save(&lib, &m, &tag2).map(|mem| format!("memory {mem}")))?;
    step("offline snapshot delete", qemu::snapshot_delete(&lib, &m, &tag2).map(|_| String::new()))?;
    let c = lib.clone_machine(&m, "Cópia do teste")?;
    step("clone", Ok(c.id.clone()))?;
    step("delete clone", lib.delete(&c.id).map(|_| String::new()))?;
    step("used", Ok(crate::model::bytes_label(lib.used_bytes(&m.id))))?;
    println!("all steps passed");
    Ok(())
}

/// Keysym and evdev code of an ASCII character on a US layout (enough to type commands in a test).
pub fn ascii_key(c: char) -> (u32, u32, bool) {
    const ROW: &[(char, u32)] = &[
        ('1', 2),
        ('2', 3),
        ('3', 4),
        ('4', 5),
        ('5', 6),
        ('6', 7),
        ('7', 8),
        ('8', 9),
        ('9', 10),
        ('0', 11),
        ('-', 12),
        ('=', 13),
        ('q', 16),
        ('w', 17),
        ('e', 18),
        ('r', 19),
        ('t', 20),
        ('y', 21),
        ('u', 22),
        ('i', 23),
        ('o', 24),
        ('p', 25),
        ('a', 30),
        ('s', 31),
        ('d', 32),
        ('f', 33),
        ('g', 34),
        ('h', 35),
        ('j', 36),
        ('k', 37),
        ('l', 38),
        (';', 39),
        ('\'', 40),
        ('[', 26),
        (']', 27),
        ('`', 41),
        ('z', 44),
        ('x', 45),
        ('c', 46),
        ('v', 47),
        ('b', 48),
        ('n', 49),
        ('m', 50),
        (',', 51),
        ('.', 52),
        ('/', 53),
        (' ', 57),
    ];
    const SHIFTED: &[(char, char)] = &[
        ('>', '.'),
        ('<', ','),
        ('&', '7'),
        ('|', '\\'),
        ('_', '-'),
        (':', ';'),
        ('"', '\''),
        ('!', '1'),
        ('?', '/'),
        ('$', '4'),
        ('(', '9'),
        (')', '0'),
        ('*', '8'),
        ('+', '='),
        ('{', '['),
        ('}', ']'),
        ('@', '2'),
        ('#', '3'),
        ('%', '5'),
        ('^', '6'),
        ('~', '`'),
    ];
    match c {
        '\n' => (0xff0d, 28, false),
        '\\' => ('\\' as u32, 43, false),
        c if c.is_ascii_uppercase() => {
            let (_, ev, _) = ascii_key(c.to_ascii_lowercase());
            (c as u32, ev, true)
        }
        c => {
            if let Some((_, base)) = SHIFTED.iter().find(|(s, _)| *s == c) {
                let (_, ev, _) = ascii_key(*base);
                return (c as u32, ev, true);
            }
            let ev = ROW.iter().find(|(k, _)| *k == c).map(|(_, e)| *e).unwrap_or(57);
            (c as u32, ev, false)
        }
    }
}

/// `kalango-virtualdesk --testar-ajustes <pasta> <imagem.iso>`: every setting of the Ajustes screen changed through
/// [`crate::settings::apply`] (the same call the window makes) on a real machine, and its effect read back from
/// QEMU (QMP, the monitor, its command line) and from inside the guest (through the guest agent).
pub fn settings(dir: &Path, iso: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let dir = &std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let iso = &std::fs::canonicalize(iso).map_err(|e| e.to_string())?;
    let lib = Library::at(dir.join("maquinas"));
    let host = Host::detect(&lib);
    let share = dir.join("pasta");
    std::fs::create_dir_all(&share).map_err(|e| e.to_string())?;
    std::fs::write(share.join("ola.txt"), "oi\n").map_err(|e| e.to_string())?;
    let mut m = Machine::new("", "Ajustes");
    m.cpus = 2;
    m.memory_mb = 512;
    m.disks[0].size_gb = 2;
    m.cdrom = Some(iso.display().to_string());
    m.boot_cd_first = true;
    m.sound = false;
    m.shared.push(crate::model::SharedFolder { path: share.display().to_string(), tag: "pasta".into(), read_only: false });
    let m = lib.create(m)?;
    let id = m.id.clone();
    let r = settings_steps(&lib, &host, &id, iso).inspect_err(|e| println!("FAIL {e}"));
    if qemu::is_running(&lib, &id) {
        let _ = qemu::kill(&lib, &id);
    }
    r
}

/// Logs in on the live Alpine, starts the network and the guest agent (the live image forgets them at each boot).
pub fn alpine_agent(lib: &Library, id: &str) -> Result<(), String> {
    let s = vnc::connect(&qemu::run_paths(lib, id).vnc)?;
    wait_screen(&s, Duration::from_secs(60))?;
    std::thread::sleep(Duration::from_secs(22));
    let type_text = |t: &str| {
        for c in t.chars() {
            let (sym, ev, shift) = ascii_key(c);
            if shift {
                s.sender.key(0xffe1, 42, true);
            }
            s.sender.key(sym, ev, true);
            s.sender.key(sym, ev, false);
            if shift {
                s.sender.key(0xffe1, 42, false);
            }
            std::thread::sleep(Duration::from_millis(12));
        }
    };
    // the boot may still be printing when we type: try a few times
    for attempt in 0..3 {
        // a fresh login prompt first (a key lost while the boot was still printing leaves a half-typed name, or a
        // password prompt: an empty line clears either)
        type_text("\n");
        std::thread::sleep(Duration::from_secs(4));
        type_text("root\n");
        std::thread::sleep(Duration::from_secs(2));
        type_text("ip link set eth0 up; udhcpc -i eth0 -q; printf \"https://dl-cdn.alpinelinux.org/alpine/latest-stable/main\\nhttps://dl-cdn.alpinelinux.org/alpine/latest-stable/community\\n\" > /etc/apk/repositories; apk update -q; apk add -q qemu-guest-agent; for p in /sys/class/virtio-ports/*; do [ \"$(cat $p/name)\" = org.qemu.guest_agent.0 ] && qemu-ga -d -m virtio-serial -p /dev/$(basename $p); done\n");
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(60) {
            if crate::guest::available(lib, id) {
                s.sender.close();
                return Ok(());
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        let _ = qemu::screenshot(lib, id, &lib.root.join(format!("agente-{attempt}.png")));
    }
    Err("the guest agent did not come up".into())
}

fn guest(lib: &Library, id: &str, cmd: &str) -> Result<(i64, String), String> {
    let mut g = crate::qmp::GuestAgent::connect(&qemu::run_paths(lib, id).qga, Duration::from_secs(5))?;
    let (c, out, err) = g.run("/bin/sh", &["-c", cmd], Duration::from_secs(30))?;
    Ok((c, format!("{out}{err}").trim().to_string()))
}

fn cmdline(lib: &Library, id: &str) -> String {
    qemu::running_pid(lib, id)
        .and_then(|p| std::fs::read(format!("/proc/{p}/cmdline")).ok())
        .map(|b| String::from_utf8_lossy(&b).replace('\0', " "))
        .unwrap_or_default()
}

fn settings_steps(lib: &Library, host: &Host, id: &str, iso: &Path) -> Result<(), String> {
    use crate::settings::{apply, pending, Effect, Setting as S};
    let (now, next) = (Effect::Now, Effect::NextBoot);
    let check = |name: &str, ok: bool, detail: String| step(name, if ok { Ok(detail) } else { Err(detail) });
    step("start", qemu::start_or_resume(lib, &lib.load(id)?, host).map(|n| n.join("; ")))?;
    step("guest agent", alpine_agent(lib, id).map(|_| String::new()))?;
    // live: CD/DVD
    check("CD/DVD eject applies now", apply(lib, host, id, S::Cdrom(None))? == now, String::new())?;
    let blk = qemu::qmp(lib, id)?.execute("query-block", None)?;
    let inserted = |b: &serde_json::Value| {
        b.as_array().and_then(|a| {
            a.iter().find(|d| d["qdev"].as_str().is_some_and(|x| x.contains("cd"))).map(|d| d["inserted"]["file"].as_str().unwrap_or("").to_string())
        })
    };
    check("CD/DVD empty in QEMU", inserted(&blk).as_deref() == Some(""), format!("{:?}", inserted(&blk)))?;
    apply(lib, host, id, S::Cdrom(Some(iso.display().to_string())))?;
    apply(lib, host, id, S::BootCdFirst(true))?;
    let blk = qemu::qmp(lib, id)?.execute("query-block", None)?;
    check("CD/DVD back in QEMU", inserted(&blk).as_deref() == Some(&iso.display().to_string()), format!("{:?}", inserted(&blk)))?;
    // live: clipboard channel
    let has_vdagent = || {
        qemu::qmp(lib, id)
            .and_then(|mut q| q.execute("query-chardev", None))
            .map(|v| v.as_array().is_some_and(|a| a.iter().any(|c| c["label"] == "vdagent0")))
            .unwrap_or(false)
    };
    check("clipboard off applies now", apply(lib, host, id, S::Clipboard(false))? == now, String::new())?;
    check("clipboard channel gone", !has_vdagent(), String::new())?;
    apply(lib, host, id, S::Clipboard(true))?;
    check("clipboard channel back", has_vdagent(), String::new())?;
    // live: forwarded port
    apply(lib, host, id, S::AddForward(crate::model::PortForward { proto: "tcp".into(), host: 22422, guest: 22, label: "SSH".into() }))?;
    let un = qemu::monitor(lib, id, "info usernet")?;
    check("port 22422 forwarded now", un.contains("22422"), String::new())?;
    apply(lib, host, id, S::RemoveForward { proto: "tcp".into(), host: 22422 })?;
    let un = qemu::monitor(lib, id, "info usernet")?;
    check("port 22422 removed now", !un.contains("22422"), String::new())?;
    // live: USB. Passing a device takes it away from this computer (a keyboard, a Wi-Fi adapter…), so a test only
    // uses the one named in KALANGO_VIRTUALDESK_TESTE_USB=vendor:product, never the first it finds.
    match std::env::var("KALANGO_VIRTUALDESK_TESTE_USB").ok().and_then(|v| v.split_once(':').map(|(a, b)| (a.to_string(), b.to_string()))) {
        Some((vendor, product)) => {
            apply(lib, host, id, S::Usb { vendor: vendor.clone(), product: product.clone(), name: String::new(), on: true })?;
            let tree = qemu::monitor(lib, id, "info qtree")?;
            check(
                "USB device attached now",
                tree.contains(&format!("vendorid = {}", u32::from_str_radix(&vendor, 16).unwrap_or(0)))
                    || tree.contains(&format!("usb-{vendor}-{product}")),
                String::new(),
            )?;
            apply(lib, host, id, S::Usb { vendor, product, name: String::new(), on: false })?;
        }
        None => step("USB device attached now", Ok("skipped: set KALANGO_VIRTUALDESK_TESTE_USB to a device that may leave this computer".into()))?,
    }
    // next boot: processors, memory, nested, read-only folder, sound and microphone
    for s in [S::Cpus(3), S::MemoryMb(640), S::Nested(true), S::SharedReadOnly("pasta".into(), true), S::Sound(true), S::Microphone(true)] {
        let what = format!("{s:?}");
        check(&format!("{what} waits for the next start"), apply(lib, host, id, s)? == next, String::new())?;
    }
    let p = pending(lib, &lib.load(id)?);
    check("pending changes listed", p.len() == 5, p.join(", "))?;
    step("restart to apply", qemu::restart_with_new_settings(lib, &lib.load(id)?, host, Duration::from_secs(5)).map(|_| String::new()))?;
    let n = qemu::qmp(lib, id)?.execute("query-cpus-fast", None)?.as_array().map(|a| a.len()).unwrap_or(0);
    check("QEMU has 3 processors", n == 3, n.to_string())?;
    let mem = qemu::qmp(lib, id)?.execute("query-memory-size-summary", None)?["base-memory"].as_u64().unwrap_or(0);
    check("QEMU has 640 MB", mem == 640 << 20, mem.to_string())?;
    let cl = cmdline(lib, id);
    check("nested virtualization on", cl.contains("-cpu host ") && !cl.contains("-vmx"), String::new())?;
    check("folder read only", cl.contains("mount_tag=pasta") && cl.contains("readonly=on"), String::new())?;
    check("sound with microphone", cl.contains("hda-duplex"), String::new())?;
    check("nothing pending after the restart", pending(lib, &lib.load(id)?).is_empty(), String::new())?;
    step("guest agent", alpine_agent(lib, id).map(|_| String::new()))?;
    let (_, nproc) = guest(lib, id, "nproc")?;
    check("the guest sees 3 processors", nproc == "3", nproc)?;
    let (_, memk) = guest(lib, id, "grep MemTotal /proc/meminfo | tr -s ' ' | cut -d' ' -f2")?;
    let mk: u64 = memk.parse().unwrap_or(0);
    check("the guest sees about 640 MB", mk > 500_000 && mk < 660_000, format!("{mk} kB"))?;
    let (c, out) =
        guest(lib, id, "mkdir -p /mnt/p && mount -t 9p -o trans=virtio pasta /mnt/p && cat /mnt/p/ola.txt && touch /mnt/p/novo; echo rc=$?")?;
    check("the folder is read only inside", out.contains("oi") && out.contains("rc=1"), format!("{c}: {out}"))?;
    let _ = guest(lib, id, "umount /mnt/p");
    // next boot: BIOS and no network
    apply(lib, host, id, S::Firmware(crate::model::Firmware::Bios))?;
    apply(lib, host, id, S::Network(crate::model::NetworkMode::None))?;
    step("restart to apply", qemu::restart_with_new_settings(lib, &lib.load(id)?, host, Duration::from_secs(5)).map(|_| String::new()))?;
    let cl = cmdline(lib, id);
    check("BIOS: no UEFI firmware", !cl.contains("pflash"), String::new())?;
    check("no network: restricted", cl.contains("restrict=on"), String::new())?;
    // (the cable unplugged is checked from inside the guest by --testar-rede: QEMU's monitor does not show it)
    let s = vnc::connect(&qemu::run_paths(lib, id).vnc)?;
    step("boots with BIOS", wait_screen(&s, Duration::from_secs(60)))?;
    s.sender.close();
    // off: the disk grows, names are saved
    qemu::kill(lib, id)?;
    apply(lib, host, id, S::GrowDisk { index: 0, gb: 5 })?;
    let m = lib.load(id)?;
    let vs = crate::library::disk_info(&lib.disk_path(&m, &m.disks[0]))?.virtual_size;
    check("the disk grew to 5 GB", vs == 5 << 30, vs.to_string())?;
    apply(lib, host, id, S::Name("Ajustes renomeada".into()))?;
    apply(lib, host, id, S::FullscreenOnStart(true))?;
    let m = lib.load(id)?;
    check("name and full screen saved", m.name == "Ajustes renomeada" && m.fullscreen_on_start, String::new())?;
    println!("all settings checked");
    Ok(())
}

/// `kalango-virtualdesk --testar-integrado <pasta> <imagem.iso>` (inside a Wayland session): a program of a real
/// machine becomes a window of this desktop through waypipe over vsock. Checks the window with `niri msg windows`.
pub fn integrated(dir: &Path, iso: &Path) -> Result<(), String> {
    use crate::integrated as it;
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let dir = &std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let iso = &std::fs::canonicalize(iso).map_err(|e| e.to_string())?;
    let lib = Library::at(dir.join("maquinas"));
    let host = Host::detect(&lib);
    let mut m = Machine::new("", "Integrado");
    m.memory_mb = 768;
    m.disks[0].size_gb = 2;
    m.cdrom = Some(iso.display().to_string());
    m.boot_cd_first = true;
    let m = lib.create(m)?;
    let id = m.id.clone();
    let run = || -> Result<(), String> {
        step("start", qemu::start_or_resume(&lib, &m, &host).map(|n| n.join("; ")))?;
        step("guest agent", alpine_agent(&lib, &id).map(|_| String::new()))?;
        step(
            "vsock plugged",
            it::ensure_vsock(&lib, &id).map(|_| format!("cid {} port {}", it::cid(&it::key(&lib, &id)), it::port(&it::key(&lib, &id)))),
        )?;
        let g = it::guest_side(&lib, &id)?;
        step("guest check", Ok(format!("{g:?}")))?;
        if !g.waypipe {
            let cmd = "apk add -q waypipe foot font-dejavu";
            step("install waypipe in the machine", it::install_guest_waypipe(&lib, &id, cmd).map(|_| cmd.to_string()))?;
        }
        let g = it::guest_side(&lib, &id)?;
        step("guest ready", if g.waypipe && g.vsock { Ok(format!("user {}", g.user)) } else { Err(format!("{g:?}")) })?;
        let client = it::start_client(&lib, &id, "Integrado")?;
        std::thread::sleep(Duration::from_millis(500));
        step("program opened", it::open_program(&lib, &id, &g.user, "foot").map(|_| String::new()))?;
        let niri = std::env::var("KALANGO_NIRI").unwrap_or_else(|_| "niri".into());
        let t0 = Instant::now();
        let mut found = String::new();
        while t0.elapsed() < Duration::from_secs(30) {
            let out = std::process::Command::new(&niri)
                .args(["msg", "windows"])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                .unwrap_or_default();
            if let Some(l) = out.lines().find(|l| l.contains("Title: \"Integrado · ")) {
                found = l.trim().to_string();
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        step("window on this desktop", if found.is_empty() { Err("no window with the machine's title".into()) } else { Ok(found) })?;
        std::thread::sleep(Duration::from_secs(std::env::var("KVD_SEGURAR").ok().and_then(|v| v.parse().ok()).unwrap_or(2)));
        drop(client);
        println!("integrated mode works");
        Ok(())
    };
    let r = run().inspect_err(|e| println!("FAIL {e}"));
    if qemu::is_running(&lib, &id) {
        let _ = qemu::kill(&lib, &id);
    }
    r
}

/// Shared 3D for real: a machine with virgl (virtio-vga-gl drawn off screen by this computer's GPU) boots, its
/// screen still comes over VNC, and the Linux inside sees a virgl card (`--testar-gpu DIR ISO`).
pub fn gpu(dir: &Path, iso: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let dir = &std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let iso = &std::fs::canonicalize(iso).map_err(|e| e.to_string())?;
    let lib = Library::at(dir.join("maquinas"));
    let host = Host::detect(&lib);
    let mut gh = crate::gpu::detect();
    crate::gpu::name_cards(&mut gh);
    for c in &gh.cards {
        println!(
            "info {} {} · driver {} · grupo {:?} {:?} · tela {} · livre p/ passagem: {}",
            c.addr,
            c.name,
            c.driver,
            c.iommu_group,
            c.group_devices,
            c.drives_display,
            crate::gpu::dedicated_unavailable(&gh, c).map(|w| format!("não ({w})")).unwrap_or_else(|| "sim".into())
        );
    }
    println!(
        "info IOMMU {} · linha do kernel pede: {} · virgl {} · venus {} · vfio {}",
        gh.iommu_on, gh.iommu_cmdline, gh.qemu_virgl, gh.qemu_venus, gh.qemu_vfio
    );
    let mut m = Machine::new("", "GPU");
    m.memory_mb = 768;
    m.disks[0].size_gb = 1;
    m.cdrom = Some(iso.display().to_string());
    m.boot_cd_first = true;
    m.sound = false;
    let m = lib.create(m)?;
    let id = m.id.clone();
    let r = (|| -> Result<(), String> {
        step(
            "shared 3D chosen",
            crate::settings::apply(&lib, &host, &id, crate::settings::Setting::Gpu(crate::model::GpuMode::Shared3d, None)).map(|e| format!("{e:?}")),
        )?;
        let m = lib.load(&id)?;
        step("start with virgl", qemu::start(&lib, &m, &host, qemu::StartOptions::default()).map(|n| n.join("; ")))?;
        let line = cmdline(&lib, &id);
        step(
            "virtio-vga-gl + egl-headless",
            if line.contains("virtio-vga-gl") && line.contains("egl-headless") { Ok(String::new()) } else { Err(line.clone()) },
        )?;
        step("agent", alpine_agent(&lib, &id).map(|_| String::new()))?;
        let (_, feats) = guest(&lib, &id, "dmesg | grep -i 'features:' | head -3")?;
        step("the guest sees virgl", if feats.contains("+virgl") { Ok(feats.clone()) } else { Err(feats.clone()) })?;
        let shot = dir.join("tela-virgl.png");
        qemu::screenshot(&lib, &id, &shot)?;
        let size = std::fs::metadata(&shot).map(|m| m.len()).unwrap_or(0);
        step(
            "screen over VNC with virgl",
            if size > 2000 { Ok(format!("{} ({size} bytes)", shot.display())) } else { Err(format!("{size} bytes")) },
        )?;
        // the GPU this machine uses, and how busy it is
        if let Some(c) = gh.cards.iter().find(|c| c.render_node.as_deref() == host.render_node.as_deref()) {
            step("GPU in use", Ok(format!("{} · {}%", c.name, crate::gpu::load(c).map(|l| l.to_string()).unwrap_or_else(|| "?".into()))))?;
        }
        Ok(())
    })()
    .inspect_err(|e| println!("FAIL {e}"));
    if qemu::is_running(&lib, &id) {
        let _ = qemu::kill(&lib, &id);
    }
    if r.is_ok() {
        println!("shared 3D works");
    }
    r
}

/// `kalango-virtualdesk --testar-rede <pasta> <imagem.iso>`: the three network modes on a real machine, probed from
/// inside the guest. A server on this computer (on every address) is reached from the machine with NAT — the control,
/// so the probe is known to work — and refused with "internet only" and with no network; the internet answers with
/// "internet only" (DNS and HTTPS). The machine changes mode by loading the same snapshot with memory, which also
/// checks that the mode never changes the machine's devices.
pub fn network(dir: &Path, iso: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let dir = &std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let iso = &std::fs::canonicalize(iso).map_err(|e| e.to_string())?;
    let lib = Library::at(dir.join("maquinas"));
    let host = Host::detect(&lib);
    step("guard built in", host.netguard.map(|b| format!("{} bytes", b.len())).ok_or_else(|| "no guard in this build".to_string()))?;
    // a server on every address of this computer: what the machine must not reach unless its network is NAT
    let server = std::net::TcpListener::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    let port = server.local_addr().map_err(|e| e.to_string())?.port();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for mut c in server.incoming().flatten() {
            let mut b = [0u8; 1024];
            let _ = c.read(&mut b);
            let _ = c.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 7\r\n\r\nkalango");
        }
    });
    let mut m = Machine::new("", "Rede");
    m.memory_mb = 512;
    m.disks[0].size_gb = 1;
    m.cdrom = Some(iso.display().to_string());
    m.boot_cd_first = true;
    m.sound = false;
    let m = lib.create(m)?;
    let id = m.id.clone();
    let r = network_steps(&lib, &host, &id, port).inspect_err(|e| println!("FAIL {e}"));
    // whatever happened (a step that failed half-way too): every machine of this test's library is turned off and
    // deleted — the machine and any copy made of it
    for m in lib.list() {
        if qemu::is_running(&lib, &m.id) {
            let _ = qemu::kill(&lib, &m.id);
        }
        let _ = lib.delete(&m.id);
    }
    r
}

/// This computer's own IPv4 addresses (not loopback) and its default gateway (the home router).
fn host_lan() -> (Vec<String>, Option<String>) {
    let run = |a: &[&str]| std::process::Command::new("ip").args(a).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let addrs = run(&["-o", "-4", "addr", "show", "scope", "global"])
        .lines()
        .filter_map(|l| l.split_whitespace().skip_while(|w| *w != "inet").nth(1).and_then(|a| a.split('/').next()).map(String::from))
        .collect();
    let gw = run(&["route", "show", "default"]).split_whitespace().skip_while(|w| *w != "via").nth(1).map(String::from);
    (addrs, gw)
}

fn network_steps(lib: &Library, host: &Host, id: &str, port: u16) -> Result<(), String> {
    use crate::model::NetworkMode;
    use crate::settings::{apply, Setting as S};
    let check = |name: &str, ok: bool, detail: String| step(name, if ok { Ok(detail) } else { Err(detail) });
    let (addrs, gw) = host_lan();
    step("this computer", Ok(format!("{} · gateway {}", addrs.join(", "), gw.clone().unwrap_or_default())))?;
    // what the machine tries: this computer as the machine sees it (10.0.2.2 = this computer's 127.0.0.1), each
    // address of this computer, the router, cloud metadata, a private range and 0.0.0.0
    let mut local: Vec<String> = vec![format!("http://10.0.2.2:{port}/")];
    local.extend(addrs.iter().map(|a| format!("http://{a}:{port}/")));
    // (0.0.0.0 never leaves the guest; it is here in case a guest routes it out)
    let others: Vec<String> = gw
        .iter()
        .map(|g| format!("http://{g}/"))
        .chain(["http://169.254.169.254/".to_string(), "http://10.0.0.1/".to_string(), format!("http://0.0.0.0:{port}/")])
        .collect();
    let fetch = |url: &str| -> Result<String, String> {
        guest(lib, id, &format!("timeout 8 wget -q -T 6 -O - '{url}' 2>&1; echo \" rc=$?\"")).map(|(_, o)| o)
    };
    let reached = |out: &str| out.contains("kalango") || out.contains("server returned error") || out.contains("refused");
    let internet = |what: &str| -> Result<(), String> {
        let out = fetch("https://example.com/")?;
        check(&format!("{what}: the internet answers (DNS + HTTPS)"), out.contains("Example Domain"), out.chars().take(80).collect())
    };

    // 1. NAT: the control
    qemu::start(lib, &lib.load(id)?, host, Default::default())?;
    step("guest agent (NAT)", alpine_agent(lib, id).map(|_| String::new()))?;
    for u in &local {
        let out = fetch(u)?;
        check(&format!("NAT reaches {u}"), reached(&out), out.chars().take(80).collect())?;
    }
    internet("NAT")?;
    let tag = lib.load(id)?.next_snapshot_tag();
    let mem = qemu::snapshot_save(lib, &lib.load(id)?, &tag)?;
    check("snapshot with memory", mem, String::new())?;
    let mut mm = lib.load(id)?;
    mm.snapshots.push(Snapshot { tag: tag.clone(), name: "rede".into(), parent: None, created: crate::model::now(), with_memory: true, description: String::new() });
    lib.save(&mm)?;
    qemu::kill(lib, id)?;

    // 2. internet only: the same snapshot, the guard in QEMU
    apply(lib, host, id, S::Network(NetworkMode::InternetOnly))?;
    let t0 = Instant::now();
    qemu::snapshot_load(lib, &lib.load(id)?, host, &tag, true)?;
    step("snapshot loads with internet only", Ok(format!("{} ms", t0.elapsed().as_millis())))?;
    let pid = qemu::running_pid(lib, id).ok_or("not running")?;
    let file = qemu::run_paths(lib, id).dir.join("netguard.so");
    let ino = { use std::os::unix::fs::MetadataExt; std::fs::metadata(&file).map(|m| m.ino()).unwrap_or(0) };
    check("the guard is in QEMU (same file, same bytes)", crate::guard::loaded(pid, &file, ino, host.netguard.unwrap()), pid.to_string())?;
    for u in local.iter().chain(&others) {
        let out = fetch(u)?;
        check(&format!("internet only refuses {u}"), !reached(&out) && out.contains("unreachable"), out.chars().take(80).collect())?;
    }
    internet("internet only")?;
    let log = std::fs::read_to_string(qemu::run_paths(lib, id).dir.join("rede-bloqueada.log")).unwrap_or_default();
    check("refusals are logged", log.lines().count() >= local.len(), format!("{} lines", log.lines().count()))?;
    qemu::kill(lib, id)?;

    // 3. no network: the same snapshot, the cable unplugged and QEMU's network restricted
    apply(lib, host, id, S::Network(NetworkMode::None))?;
    qemu::snapshot_load(lib, &lib.load(id)?, host, &tag, true)?;
    let (_, carrier) = guest(lib, id, "cat /sys/class/net/eth0/carrier")?;
    check("no network: no carrier", carrier == "0", carrier)?;
    let _ = guest(lib, id, "ip link set eth0 up; udhcpc -i eth0 -q -n -t 2 >/dev/null 2>&1");
    for u in local.iter().chain(["https://example.com/".to_string()].iter()) {
        let out = fetch(u)?;
        check(&format!("no network refuses {u}"), !reached(&out) && !out.contains("Example Domain"), out.chars().take(80).collect())?;
    }
    qemu::kill(lib, id)?;

    // 4. "no network" stays after a cold restart (it is the machine's own setting, not only the cable of a session)
    qemu::start(lib, &lib.load(id)?, host, Default::default())?;
    let cl = cmdline(lib, id);
    check("no network after a cold restart: restricted", cl.contains("restrict=on") && lib.load(id)?.network == NetworkMode::None, String::new())?;
    qemu::kill(lib, id)?;

    // 5. fail closed: a guard that does not load into QEMU (here a file that is not a library: the loader skips it and
    // QEMU starts anyway) turns the machine off, and no guard at all does not start it
    apply(lib, host, id, S::Network(NetworkMode::InternetOnly))?;
    let mut h = host.clone();
    h.netguard = Some(b"not a library");
    let r = qemu::start(lib, &lib.load(id)?, &h, Default::default());
    check("a guard that does not load turns the machine off", r.is_err() && !qemu::is_running(lib, id), format!("{r:?}"))?;
    h.netguard = None;
    let r = qemu::start(lib, &lib.load(id)?, &h, Default::default());
    check("no guard: the machine does not start", r.is_err() && !qemu::is_running(lib, id), format!("{r:?}"))?;

    // 6. a template whose sound card has the microphone, with a snapshot with memory: its sandbox copy (no
    // microphone: another sound card) cannot take that memory, so it boots from the snapshot's disk — and runs
    apply(lib, host, id, S::Network(NetworkMode::Nat))?;
    apply(lib, host, id, S::Sound(true))?;
    apply(lib, host, id, S::Microphone(true))?;
    qemu::start(lib, &lib.load(id)?, host, Default::default())?;
    // (the guest booted: a snapshot of a machine still in its firmware is not what a template is)
    let s = vnc::connect(&qemu::run_paths(lib, id).vnc)?;
    step("template with microphone boots", wait_screen(&s, Duration::from_secs(60)))?;
    s.sender.close();
    std::thread::sleep(Duration::from_secs(8));
    let tag = lib.load(id)?.next_snapshot_tag();
    let mem = qemu::snapshot_save(lib, &lib.load(id)?, &tag)?;
    let mut mm = lib.load(id)?;
    mm.snapshots.push(Snapshot { tag: tag.clone(), name: "com microfone".into(), parent: None, created: crate::model::now(), with_memory: mem, description: String::new() });
    lib.save(&mm)?;
    qemu::kill(lib, id)?;
    check("template with microphone: snapshot with memory", mem && qemu::cmdline_of(&lib.load(id)?, lib, host).contains("hda-duplex"), String::new())?;
    let made = crate::tools::run(lib, "vm.clonar", &serde_json::json!({"id": id, "snapshot": tag}))?;
    let copy = made.value["id"].as_str().unwrap_or("").to_string();
    let running = qemu::is_running(lib, &copy);
    let line = cmdline(lib, &copy);
    check(
        "its copy boots from the disk, without the microphone",
        made.value["ligada"] == true && made.value["com_memoria"] == false && running && !line.contains("hda-duplex"),
        made.value.to_string(),
    )?;
    let _ = qemu::kill(lib, &copy);
    let _ = lib.delete(&copy);

    // 7. a snapshot with memory taken by an older VirtualDesk without a sound card (this computer had no audio server
    // then) and no record of it: the machine has sound now, and the snapshot still loads (each card is tried)
    apply(lib, host, id, S::Microphone(false))?;
    let m7 = lib.load(id)?;
    qemu::start(lib, &m7, host, qemu::StartOptions { paused: false, sound_card: Some(qemu::SoundCard::None) })?;
    let s = vnc::connect(&qemu::run_paths(lib, id).vnc)?;
    step("it boots", wait_screen(&s, Duration::from_secs(60)))?;
    s.sender.close();
    std::thread::sleep(Duration::from_secs(8));
    let tag7 = m7.next_snapshot_tag();
    check("old-style snapshot (no sound card)", qemu::snapshot_save(lib, &m7, &tag7)?, String::new())?;
    qemu::kill(lib, id)?;
    let _ = std::fs::remove_file(lib.dir(id).join("placas-de-som.json"));
    let t0 = Instant::now();
    let r = qemu::snapshot_load(lib, &lib.load(id)?, host, &tag7, true);
    let card = std::fs::read_to_string(qemu::run_paths(lib, id).dir.join("placa-de-som")).unwrap_or_default();
    check(
        "it loads with the card it was taken with, found by trying",
        r.is_ok() && qemu::is_running(lib, id) && card == qemu::SoundCard::None.word(),
        format!("{r:?} · {card} · {} ms", t0.elapsed().as_millis()),
    )?;
    check("and that card is now recorded", qemu::recorded_card(lib, id, &tag7) == Some(qemu::SoundCard::None), String::new())?;
    // the same for a saved state ("save state and close") of an older VirtualDesk: resumed with the card that fits
    qemu::save_state_and_close(lib, &lib.load(id)?)?;
    let mut ms = lib.load(id)?;
    ms.saved_state = true;
    lib.save(&ms)?;
    let _ = std::fs::remove_file(lib.dir(id).join("placas-de-som.json"));
    let notes = qemu::start_or_resume(lib, &lib.load(id)?, host)?;
    let card = std::fs::read_to_string(qemu::run_paths(lib, id).dir.join("placa-de-som")).unwrap_or_default();
    check("an older saved state resumes with the card it was saved with", notes.is_empty() && card == qemu::SoundCard::None.word(), format!("{notes:?} · {card}"))?;
    qemu::kill(lib, id)?;
    println!("all network modes checked");
    Ok(())
}

/// `kalango-virtualdesk --testar-baixar <pasta>`: the download of a free system, as the "Sistemas para baixar" page
/// does it (catalog::resolve, then catalog::Download into `<pasta>`): first from a stand-in server on this computer
/// (a good file is kept; a file that does not match the SHA-256 is deleted), then Alpine "virt" (about 70 MB) from its
/// official server, checked against the published SHA-256.
pub fn downloads(dir: &Path) -> Result<(), String> {
    use crate::catalog;
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let dir = &std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
    // the stand-in: one file, HEAD and GET
    let body: Vec<u8> = (0..1_048_576u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    let src = dir.join("origem.iso");
    std::fs::write(&src, &body).map_err(|e| e.to_string())?;
    let good = catalog::sha256_file(&src)?;
    let size = body.len() as u64;
    let server = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let url = format!("http://{}/imagem.iso", server.local_addr().map_err(|e| e.to_string())?);
    std::thread::spawn(move || {
        use std::io::{BufRead, Write};
        for c in server.incoming().flatten() {
            let mut r = std::io::BufReader::new(c.try_clone().unwrap());
            let mut first = String::new();
            let _ = r.read_line(&mut first);
            let mut l = String::new();
            while r.read_line(&mut l).map(|n| n > 2).unwrap_or(false) {
                l.clear();
            }
            let mut w = c;
            let _ = write!(w, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            if first.starts_with("GET") {
                let _ = w.write_all(&body);
            }
        }
    });
    let wait = |mut d: catalog::Download| -> Result<std::path::PathBuf, String> {
        let t0 = Instant::now();
        loop {
            if let Some(r) = d.poll() {
                return r;
            }
            if t0.elapsed() > Duration::from_secs(600) {
                d.cancel();
                return Err("took more than 10 minutes".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    };
    let d = catalog::Download::start(&url, &dir.join("boa.iso"), &good)?;
    step("stand-in: size known before", if d.total == size { Ok(d.total.to_string()) } else { Err(d.total.to_string()) })?;
    let p = wait(d)?;
    step("stand-in: checked and kept", if p.exists() && catalog::sha256_file(&p)? == good { Ok(p.display().to_string()) } else { Err("missing".into()) })?;
    let bad = dir.join("ruim.iso");
    let r = wait(catalog::Download::start(&url, &bad, &"0".repeat(64))?);
    let part_gone = !dir.join("ruim.iso.part").exists() && !bad.exists();
    let verdict = match r {
        Err(e) if part_gone => Ok(e),
        other => Err(format!("{other:?}, part gone: {part_gone}")),
    };
    step("stand-in: a file that does not match is deleted", verdict)?;
    // the real one, small
    let e = catalog::CATALOG.iter().find(|e| e.id == "alpine").ok_or("no alpine in the catalog")?;
    let t0 = Instant::now();
    let (url, file, sha) = catalog::resolve(e)?;
    step("Alpine: found on its server", Ok(format!("{url} · sha256 {}…", &sha[..12])))?;
    let p = wait(catalog::Download::start(&url, &dir.join(&file), &sha)?)?;
    let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
    step("Alpine: downloaded and checked", Ok(format!("{} MB in {:.1} s", size >> 20, t0.elapsed().as_secs_f64())))?;
    println!("downloads checked");
    Ok(())
}

/// `kalango-virtualdesk --testar-copias <pasta> <imagem.iso>`: what a sandbox copy gets of its template, on a real
/// machine. The copy inherits no snapshot (its list is empty and its disk holds none, so going back reaches only its
/// own), and the template's memory goes into a copy only when nothing of the person's was ever in it since the last
/// cold boot: a person's file read through the drive marks every snapshot taken after it — even with the file
/// ejected before the snapshot — and the copy of such a snapshot boots from its disk.
pub fn copies(dir: &Path, iso: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let dir = &std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let iso = &std::fs::canonicalize(iso).map_err(|e| e.to_string())?;
    let lib = Library::at(dir.join("maquinas"));
    let host = Host::detect(&lib);
    let mut m = Machine::new("", "Modelo");
    m.memory_mb = 512;
    m.disks[0].size_gb = 1;
    m.cdrom = Some(iso.display().to_string());
    m.boot_cd_first = true;
    m.sound = false;
    // (the guest agent comes from the internet; the copies have no network)
    m.clipboard = false;
    let m = lib.create(m)?;
    let id = m.id.clone();
    // a file of the person's (made up), which the machine will read through its drive
    let secret = dir.join("senhas.txt");
    // (a drive reads whole 2 KB sectors: a few of them)
    std::fs::write(&secret, "SEGREDO-DE-TESTE-4821\n".repeat(512)).map_err(|e| e.to_string())?;
    let r = copies_steps(&lib, &host, &id, iso, &secret).inspect_err(|e| println!("FAIL {e}"));
    for m in lib.list() {
        if qemu::is_running(&lib, &m.id) {
            let _ = qemu::kill(&lib, &m.id);
        }
        let _ = lib.delete(&m.id);
    }
    r
}

fn copies_steps(lib: &Library, host: &Host, id: &str, iso: &Path, secret: &Path) -> Result<(), String> {
    use crate::settings::{apply, Setting as S};
    let check = |name: &str, ok: bool, detail: String| step(name, if ok { Ok(detail) } else { Err(detail) });
    let take = |name: &str| -> Result<String, String> {
        let tag = lib.load(id)?.next_snapshot_tag();
        let mem = qemu::snapshot_save(lib, &lib.load(id)?, &tag)?;
        let mut mm = lib.load(id)?;
        mm.snapshots.push(Snapshot { tag: tag.clone(), name: name.into(), parent: None, created: crate::model::now(), with_memory: mem, description: String::new() });
        lib.save(&mm)?;
        Ok(tag)
    };
    // a cold boot with the system's disc image: clean
    qemu::start(lib, &lib.load(id)?, host, Default::default())?;
    step("guest agent", alpine_agent(lib, id).map(|_| String::new()))?;
    check("a cold boot with a disc image is clean", !crate::taint::now(lib, id), String::new())?;
    let clean = take("limpo")?;
    check("its snapshot is clean", !crate::taint::tainted(lib, id, &clean), clean.clone())?;
    // the person's file in the drive, read by the machine, then ejected before the snapshot
    apply(lib, host, id, S::Cdrom(Some(secret.display().to_string())))?;
    let (_, read) = guest(lib, id, "for i in 1 2 3 4 5 6; do head -c 64 /dev/sr0 2>/dev/null | grep -q SEGREDO && break; sleep 1; done; head -c 64 /dev/sr0")?;
    check("the machine read the file through its drive", read.contains("SEGREDO-DE-TESTE-4821"), read.chars().take(40).collect())?;
    apply(lib, host, id, S::Cdrom(None))?;
    check("ejected: still marked (it was read)", crate::taint::now(lib, id), String::new())?;
    let marked = take("depois do arquivo")?;
    check("the snapshot taken after it is marked", crate::taint::tainted(lib, id, &marked), marked.clone())?;
    // the template, off; the drive back to the system's image
    qemu::kill(lib, id)?;
    let mut t = lib.load(id)?;
    t.template = true;
    t.cdrom = Some(iso.display().to_string());
    lib.save(&t)?;
    let no_snapshots_in = |c: &str| -> Result<(), String> {
        let cm = lib.load(c)?;
        let on_disk: Vec<String> = cm.disks.iter().flat_map(|d| qemu::disk_snapshots(&lib.disk_path(&cm, d))).collect();
        check(&format!("{c}: no snapshot in its list nor its disk"), cm.snapshots.is_empty() && on_disk.is_empty(), format!("{:?} {on_disk:?}", cm.snapshots.iter().map(|s| &s.tag).collect::<Vec<_>>()))?;
        for tag in [&clean, &marked] {
            let back = crate::tools::run(lib, "vm.snapshot", &serde_json::json!({"id": c, "acao": "voltar", "tag": tag}));
            check(&format!("{c}: going back to the template's {tag} is impossible"), back.is_err(), back.err().unwrap_or_default())?;
        }
        Ok(())
    };
    // the marked snapshot: the copy boots from its disk, never with that memory
    let made = crate::tools::run(lib, "vm.clonar", &serde_json::json!({"id": id, "snapshot": marked, "rede": "nenhuma"}))?;
    let c1 = made.value["id"].as_str().unwrap_or("").to_string();
    check("copy of the marked snapshot: boots from disk", made.value["com_memoria"] == serde_json::json!(false), made.value.to_string())?;
    no_snapshots_in(&c1)?;
    qemu::kill(lib, &c1)?;
    let _ = lib.delete(&c1);
    // the clean snapshot: the memory loads, the drive is empty, and the snapshot is gone from the copy's disk
    let made = crate::tools::run(lib, "vm.clonar", &serde_json::json!({"id": id, "snapshot": clean, "rede": "nenhuma"}))?;
    let c2 = made.value["id"].as_str().unwrap_or("").to_string();
    check("copy of the clean snapshot: loads its memory", made.value["com_memoria"] == serde_json::json!(true), made.value.to_string())?;
    let (code, out) = guest(lib, &c2, "head -c 64 /dev/sr0 2>&1; echo")?;
    check("the copy's drive is empty", !out.contains("SEGREDO") && !out.contains("CD001"), format!("{code} {}", out.trim().chars().take(60).collect::<String>()))?;
    no_snapshots_in(&c2)?;
    // a snapshot the copy takes itself: it can go back to that one
    let own = take_on(lib, &c2)?;
    let back = crate::tools::run(lib, "vm.snapshot", &serde_json::json!({"id": c2, "acao": "voltar", "tag": own}));
    check("the copy goes back to its own snapshot", back.is_ok(), back.err().unwrap_or_default())?;
    qemu::kill(lib, &c2)?;
    let _ = lib.delete(&c2);
    // a snapshot with no mark (an older version's) counts as marked
    let mut v: serde_json::Value = std::fs::read(lib.dir(id).join("memoria-com-dados.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v["snapshots"].as_object_mut().map(|o| o.remove(&clean));
    std::fs::write(lib.dir(id).join("memoria-com-dados.json"), v.to_string()).map_err(|e| e.to_string())?;
    let made = crate::tools::run(lib, "vm.clonar", &serde_json::json!({"id": id, "snapshot": clean, "rede": "nenhuma"}))?;
    let c3 = made.value["id"].as_str().unwrap_or("").to_string();
    check("an unmarked (older) snapshot: boots from disk", made.value["com_memoria"] == serde_json::json!(false), made.value.to_string())?;
    qemu::kill(lib, &c3)?;
    let _ = lib.delete(&c3);
    println!("copies checked");
    Ok(())
}

fn take_on(lib: &Library, id: &str) -> Result<String, String> {
    let tag = lib.load(id)?.next_snapshot_tag();
    let mem = qemu::snapshot_save(lib, &lib.load(id)?, &tag)?;
    let mut mm = lib.load(id)?;
    mm.snapshots.push(Snapshot { tag: tag.clone(), name: "da cópia".into(), parent: None, created: crate::model::now(), with_memory: mem, description: String::new() });
    lib.save(&mm)?;
    Ok(tag)
}

/// `kalango-virtualdesk --preparar-modelo <pasta-das-maquinas> <id>`: (test helper) makes a live Alpine machine a
/// clean sandbox template: its snapshots are dropped, it boots cold from its disc image, its guest agent starts, and
/// one snapshot with memory ("base limpa", clean by taint.rs) is taken.
pub fn prepare_template(dir: &Path, id: &str) -> Result<(), String> {
    let lib = Library::at(dir);
    let host = Host::detect(&lib);
    if qemu::is_running(&lib, id) {
        qemu::kill(&lib, id)?;
    }
    let mut m = lib.load(id)?;
    for d in &m.disks {
        for tag in qemu::disk_snapshots(&lib.disk_path(&m, d)) {
            qemu::delete_disk_snapshot(&lib.disk_path(&m, d), &tag)?;
        }
    }
    m.snapshots.clear();
    m.current_snapshot = None;
    m.saved_state = false;
    // (marking it a template is the person's choice — and what tests check: left as it was)
    // a template's memory goes into copies only with nothing of the person's attached: no clipboard, no shared
    // folder, no USB device, no microphone (taint.rs)
    m.clipboard = false;
    m.microphone = false;
    m.shared.clear();
    m.usb.clear();
    lib.save(&m)?;
    let _ = std::fs::remove_file(lib.dir(id).join("memoria-com-dados.json"));
    let _ = std::fs::remove_file(lib.dir(id).join("discos-dos-snapshots.json"));
    qemu::start(&lib, &m, &host, Default::default())?;
    let r = alpine_agent(&lib, id).and_then(|_| {
        if crate::taint::now(&lib, id) {
            return Err("the template's memory is marked (something of the person's is attached)".into());
        }
        let tag = lib.load(id)?.next_snapshot_tag();
        let mem = qemu::snapshot_save(&lib, &lib.load(id)?, &tag)?;
        let mut mm = lib.load(id)?;
        mm.snapshots.push(Snapshot { tag: tag.clone(), name: "base limpa".into(), parent: None, created: crate::model::now(), with_memory: mem, description: String::new() });
        lib.save(&mm)?;
        println!("template {id}: snapshot {tag} (memory {mem}, clean)");
        Ok(())
    });
    let _ = qemu::kill(&lib, id);
    r
}
