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
    step("start", qemu::start_or_resume(&lib, &m, &host).map(|n| n.join("; ")))?;
    let paths = qemu::run_paths(&lib, &m.id);
    step("running", qemu::running_pid(&lib, &m.id).map(|p| format!("pid {p}")).ok_or("no process".into()))?;
    let s = vnc::connect(&paths.vnc)?;
    step("vnc", wait_screen(&s, Duration::from_secs(60)))?;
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
