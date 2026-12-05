//! Places `memory.x` on the linker search path so `link.x` from `cortex-m-rt` can include it.

use std::{env, fs, path::PathBuf};

/// Copies `memory.x` into `OUT_DIR` and tells the linker to search there.
///
/// # Panics
///
/// Panics if `OUT_DIR` is unset or the linker script cannot be copied.
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    fs::copy("memory.x", out.join("memory.x")).expect("memory.x is copyable");

    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed=memory.x");
}
