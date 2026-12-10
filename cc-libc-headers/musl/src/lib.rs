//! musl's headers, for cross compiling C code with Clang and no target
//! sysroot. `cc` uses them when its `bundled-libc-headers` feature is
//! enabled.
//!
//! The headers that several architectures share are kept once, in the layout
//! of Zig's `lib/libc/include`. The Linux kernel headers they include come
//! from `cc-libc-headers-linux`.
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

/// The directories that hold the headers of musl on Linux on `arch`, with
/// the Linux kernel's after them, in the order to search them, or `None` if
/// there are none for `arch`.
///
/// `arch` and `abi` are Rust names, as in `CARGO_CFG_TARGET_ARCH` and
/// `CARGO_CFG_TARGET_ABI`.
pub fn include_dirs(arch: &str, abi: &str) -> Option<Vec<PathBuf>> {
    // Named as in Zig.
    let name = match (arch, abi) {
        ("x86_64", "x32") => "x86_64-linux-muslx32".to_string(),
        ("mips32r6", _) => "mips-linux-musl".to_string(),
        ("mips64r6", _) => "mips64-linux-musl".to_string(),
        (arch, _) => format!("{arch}-linux-musl"),
    };
    let include = Path::new(INCLUDE);
    let dir = include.join(name);
    if !dir.is_dir() {
        return None;
    }
    let mut dirs = vec![dir, include.join("generic-musl")];
    dirs.append(&mut cc_libc_headers_linux::include_dirs(arch)?);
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

    fn names(arch: &str, abi: &str) -> Option<Vec<String>> {
        include_dirs(arch, abi).map(|dirs| {
            dirs.iter()
                .map(|dir| dir.file_name().unwrap().to_str().unwrap().to_string())
                .collect()
        })
    }

    #[test]
    fn dirs() {
        assert_eq!(
            names("aarch64", "").unwrap(),
            [
                "aarch64-linux-musl",
                "generic-musl",
                "aarch64-linux-any",
                "any-linux-any"
            ],
        );
        assert_eq!(
            names("mips64", "abi64").unwrap(),
            [
                "mips64-linux-musl",
                "generic-musl",
                "mips-linux-any",
                "any-linux-any"
            ],
        );
        assert_eq!(names("x86", "").unwrap()[0], "x86-linux-musl");
        assert_eq!(names("x86_64", "x32").unwrap()[0], "x86_64-linux-muslx32");
        assert_eq!(names("csky", "abiv2"), None);
    }
}
