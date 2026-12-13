//! wasi-libc's headers, for cross compiling C code with Clang and no WASI
//! sysroot. `cc` uses them when its `bundled-libc-headers` feature is
//! enabled.
//!
//! The headers are those of the wasi-libc that Rust's WASI targets bring
//! their `libc.a` from. The ones that every WASI target shares are kept once.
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

/// The targets with headers, by their Rust and Clang name.
const TARGETS: &[&str] = &[
    "wasm32-wasip1",
    "wasm32-wasip1-threads",
    "wasm32-wasip2",
    "wasm32-wasip3",
];

/// The directories that hold the headers of `target`, in the order to
/// search them, or `None` if there are none for `target`.
///
/// `target` is a Rust target name, such as `wasm32-wasip2`, as in Cargo's
/// `TARGET`.
pub fn include_dirs(target: &str) -> Option<Vec<PathBuf>> {
    let mut known = false;
    for name in TARGETS {
        known |= *name == target;
    }
    if !known {
        return None;
    }
    let include = Path::new(INCLUDE);
    let mut dirs = Vec::new();
    // A target has no directory of its own if it has no headers of its own.
    let own = include.join(target);
    if own.is_dir() {
        dirs.push(own);
    }
    dirs.push(include.join("generic-wasi"));
    Some(dirs)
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
        let names = |target| {
            include_dirs(target).map(|dirs| {
                dirs.iter()
                    .map(|dir| dir.file_name().unwrap().to_str().unwrap().to_string())
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(names("wasm32-wasip1").unwrap(), ["generic-wasi"]);
        assert_eq!(
            names("wasm32-wasip2").unwrap(),
            ["wasm32-wasip2", "generic-wasi"],
        );
        assert_eq!(names("wasm32-unknown-unknown"), None);
    }
}
