//! The "internet only" guard (`netguard/`), built into this program by `build.rs`. At each start it is written into the
//! machine's runtime folder (only this user can open it), read back and compared byte for byte, given to QEMU with
//! `LD_PRELOAD`, and checked again in QEMU's memory map (the same file, the same inode, the same bytes): a library
//! swapped on disk — anywhere — never stands in for it.

use std::path::{Path, PathBuf};

/// The guard's bytes.
pub static BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libkalango_netguard.so"));

/// Writes the guard into `dir` and checks what is there. Returns its path and inode.
pub fn place(dir: &Path, bytes: &[u8]) -> Result<(PathBuf, u64), String> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let p = dir.join("netguard.so");
    let _ = std::fs::remove_file(&p);
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o500).open(&p).map_err(|e| e.to_string())?;
        f.write_all(bytes).map_err(|e| e.to_string())?;
    }
    if !same(&p, bytes) {
        return Err("the guard written is not the one built into VirtualDesk".into());
    }
    let ino = std::fs::metadata(&p).map_err(|e| e.to_string())?.ino();
    Ok((p, ino))
}

/// Whether the file holds exactly these bytes.
pub fn same(p: &Path, bytes: &[u8]) -> bool {
    std::fs::read(p).is_ok_and(|b| b == bytes)
}

/// Whether QEMU (`pid`) has this very file (path and inode) mapped, and it still holds the guard's bytes.
pub fn loaded(pid: i32, p: &Path, ino: u64, bytes: &[u8]) -> bool {
    let Ok(maps) = std::fs::read_to_string(format!("/proc/{pid}/maps")) else { return false };
    let path = p.to_string_lossy();
    let mapped = maps.lines().any(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        f.len() >= 6 && f[5..].join(" ") == path && f[4].parse::<u64>().ok() == Some(ino)
    });
    mapped && same(p, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guard_is_built_in() {
        assert!(BYTES.len() > 10_000 && BYTES.starts_with(b"\x7fELF"), "an ELF shared library");
    }

    #[test]
    fn a_swapped_guard_is_not_trusted() {
        let d = std::env::temp_dir().join(format!("kvd-guarda-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (p, ino) = place(&d, BYTES).unwrap();
        assert!(same(&p, BYTES));
        // swapped after the check: another file, other bytes
        std::fs::remove_file(&p).unwrap();
        std::fs::write(&p, b"\x7fELF not ours").unwrap();
        assert!(!same(&p, BYTES));
        let me = std::process::id() as i32;
        assert!(!loaded(me, &p, ino, BYTES), "not mapped here, and not the same bytes");
        // placing again replaces whatever was there
        let (p2, _) = place(&d, BYTES).unwrap();
        assert!(same(&p2, BYTES));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_mapped_file_is_found_by_path_and_inode() {
        use std::os::unix::fs::MetadataExt;
        // this test's own executable is mapped in its process
        let exe = std::fs::read_link("/proc/self/exe").unwrap();
        let ino = std::fs::metadata(&exe).unwrap().ino();
        let bytes = std::fs::read(&exe).unwrap();
        let me = std::process::id() as i32;
        assert!(loaded(me, &exe, ino, &bytes));
        assert!(!loaded(me, &exe, ino + 1, &bytes), "another inode at that path is not it");
    }
}
