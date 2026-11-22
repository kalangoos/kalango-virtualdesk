//! Whether a machine's memory may hold something of the person's: a file that is not a disc image in its drive, a
//! shared folder, a file copied in, the clipboard, the microphone, a USB device — at any moment since it last booted
//! cold. A snapshot with memory taken while that is so is marked; such memory never goes into a sandbox copy, which
//! boots from the snapshot's disk instead. A snapshot with no mark (taken by an older version) counts as marked.
//! Kept in `memoria-com-dados.json` in the machine's folder: `{"agora": bool, "snapshots": {"tag": bool}}`.

use crate::library::Library;
use crate::model::Machine;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn file(lib: &Library, id: &str) -> PathBuf {
    lib.dir(id).join("memoria-com-dados.json")
}

fn read(lib: &Library, id: &str) -> Value {
    std::fs::read(file(lib, id)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| json!({}))
}

fn write(lib: &Library, id: &str, v: &Value) {
    if lib.dir(id).is_dir() {
        let _ = std::fs::write(file(lib, id), v.to_string());
    }
}

/// What the machine has of the person's attached as it starts (its settings).
pub fn attached(m: &Machine) -> bool {
    !m.shared.is_empty()
        || !m.usb.is_empty()
        || m.clipboard
        || m.microphone
        || m.cdrom.as_deref().is_some_and(|c| !c.is_empty() && !crate::tools::is_disc_image(Path::new(c)))
}

/// A cold boot: the memory starts empty, with only what is attached now.
pub fn cold_boot(lib: &Library, m: &Machine) {
    let mut v = read(lib, &m.id);
    v["agora"] = json!(attached(m));
    write(lib, &m.id, &v);
}

/// Something of the person's reached the running machine (a file copied in, a device or disc put in, the clipboard).
pub fn mark(lib: &Library, id: &str) {
    let mut v = read(lib, id);
    v["agora"] = json!(true);
    write(lib, id, &v);
}

/// Whether the running machine's memory may hold something of the person's (unknown counts as yes).
pub fn now(lib: &Library, id: &str) -> bool {
    read(lib, id)["agora"].as_bool() != Some(false)
}

/// A snapshot with memory was taken: it carries the running machine's mark.
pub fn record(lib: &Library, id: &str, tag: &str) {
    let mut v = read(lib, id);
    let t = v["agora"].as_bool() != Some(false);
    v["snapshots"][tag] = json!(t);
    write(lib, id, &v);
}

/// A snapshot with memory was loaded: the memory is that snapshot's, plus whatever is attached now.
pub fn loaded(lib: &Library, m: &Machine, tag: &str) {
    let mut v = read(lib, &m.id);
    v["agora"] = json!(tainted(lib, &m.id, tag) || attached(m));
    write(lib, &m.id, &v);
}

/// Whether a snapshot's memory may hold something of the person's (no mark: yes).
pub fn tainted(lib: &Library, id: &str, tag: &str) -> bool {
    read(lib, id)["snapshots"][tag].as_bool() != Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anything_of_the_person_s_since_the_cold_boot_marks_the_memory() {
        let d = std::env::temp_dir().join(format!("kvd-taint-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let lib = Library::at(d.join("maquinas"));
        let mut m = Machine::new("m", "m");
        (m.clipboard, m.microphone) = (false, false);
        lib.save(&m).unwrap();
        // nothing recorded: counts as marked
        assert!(now(&lib, "m") && tainted(&lib, "m", "s1"));
        cold_boot(&lib, &m);
        assert!(!now(&lib, "m"), "a cold boot with nothing attached is clean");
        record(&lib, "m", "s1");
        assert!(!tainted(&lib, "m", "s1"));
        // a file copied in (or a device, a disc, the clipboard): every later snapshot is marked, even once it is gone
        mark(&lib, "m");
        record(&lib, "m", "s2");
        assert!(tainted(&lib, "m", "s2") && !tainted(&lib, "m", "s1"));
        // loading the clean one: its memory, clean again; loading the marked one: marked
        loaded(&lib, &m, "s1");
        assert!(!now(&lib, "m"));
        loaded(&lib, &m, "s2");
        assert!(now(&lib, "m"));
        // attached at boot: a shared folder, or a file that is not a disc image in the drive
        m.shared.push(crate::model::SharedFolder { path: "/home/x/Documentos".into(), tag: "docs".into(), read_only: true });
        cold_boot(&lib, &m);
        assert!(now(&lib, "m"));
        m.shared.clear();
        m.cdrom = Some(d.join("senhas.txt").display().to_string());
        std::fs::write(d.join("senhas.txt"), "x").unwrap();
        assert!(attached(&m));
        m.cdrom = None;
        cold_boot(&lib, &m);
        assert!(!now(&lib, "m"), "the next cold boot without it starts clean");
        // and loading clean memory with something attached now is marked
        m.clipboard = true;
        loaded(&lib, &m, "s1");
        assert!(now(&lib, "m"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
