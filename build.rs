//! Builds the "internet only" guard (the `netguard` crate of this workspace, a shared library) and puts it inside this
//! program (`src/guard.rs`): VirtualDesk writes it into the machine's own runtime folder at each start and checks it
//! byte for byte, so no library file on disk (one an agent or another program could swap) is ever trusted.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=netguard/src");
    println!("cargo:rerun-if-changed=netguard/Cargo.toml");
    // its own target folder: the outer build holds a lock on the workspace's
    let target = out.join("netguard-target");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut cmd = Command::new(cargo);
    cmd.args(["build", "--release", "--locked", "-p", "kalango-netguard", "--target-dir"]).arg(&target).current_dir(&root);
    // what the outer build set for itself is not for this one
    for k in ["CARGO_TARGET_DIR", "CARGO_ENCODED_RUSTFLAGS", "RUSTFLAGS", "CARGO_MAKEFLAGS", "CARGO_BUILD_TARGET", "CARGO_PROFILE_RELEASE_DEBUG"] {
        cmd.env_remove(k);
    }
    let st = cmd.status().expect("cargo did not run for the netguard");
    assert!(st.success(), "building the netguard failed");
    let so = target.join("release/libkalango_netguard.so");
    std::fs::copy(&so, out.join("libkalango_netguard.so")).expect("the netguard library");
}
