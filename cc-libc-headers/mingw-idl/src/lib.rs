//! The headers of mingw-w64 that widl generated from IDL, such as `objidl.h`,
//! `d3d11.h` and the Windows Runtime's `windows.*.h`. They are more than half
//! of mingw-w64's headers, and are kept apart from `cc-libc-headers-mingw`,
//! which returns their directory with its own, to keep each crate well under
//! crates.io's size limit.
//!
//! # The paths are only valid while building
//!
//! The paths this crate returns are inside its own source, wherever Cargo
//! unpacked it, such as `~/.cargo/registry/src`. They are for build scripts,
//! which run where that source is. A program shouldn't use them at run time
//! or keep them in its binary: it may run on another machine, or after the
//! source is gone.

use std::path::{Path, PathBuf};

const INCLUDE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/include");

/// The directories that hold the headers that widl generated, in the order
/// to search them, or `None` if mingw-w64 doesn't support `arch`.
///
/// `arch` is a Rust architecture name, as in `CARGO_CFG_TARGET_ARCH`.
pub fn include_dirs(arch: &str) -> Option<Vec<PathBuf>> {
    match arch {
        "x86" | "x86_64" | "aarch64" | "arm" => {}
        _ => return None,
    }
    Some(vec![Path::new(INCLUDE).join("any-windows-idl")])
}

/// Where the headers come from: the git repository they were generated from
/// and the ref, then the commit it resolved to if the ref isn't one,
/// separated by spaces.
pub fn source() -> &'static str {
    include_str!("../SOURCES.txt").trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirs() {
        let dirs = include_dirs("x86_64").unwrap();
        assert_eq!(dirs.len(), 1);
        assert!(dirs[0].join("objidl.h").is_file());
        assert_eq!(include_dirs("riscv64"), None);
    }
}
