//! glibc's headers, for cross compiling C code with Clang and no target
//! sysroot. `cc` uses them when its `bundled-libc-headers` feature is
//! enabled.
//!
//! These are Zig's copies of the headers of the latest glibc, which Zig
//! patched to hide each function behind the glibc release that added it:
//! compile with `-D__GLIBC_MINOR__=<minor>`, such as `-D__GLIBC_MINOR__=17`,
//! for the API of glibc 2.17. The Linux kernel headers they include come from
//! `cc-libc-headers-linux`.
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

/// The directories that hold the headers of glibc on Linux on `arch`, with
/// the Linux kernel's after them, in the order to search them, or `None` if
/// there are none for `arch`.
///
/// `arch` is a Rust architecture name, as in `CARGO_CFG_TARGET_ARCH`.
pub fn include_dirs(arch: &str) -> Option<Vec<PathBuf>> {
    // The architectures that share one set of headers, named as in Zig, the
    // same as for the Linux headers.
    let family = match arch {
        "loongarch32" | "loongarch64" => "loongarch",
        "mips" | "mips32r6" | "mips64" | "mips64r6" => "mips",
        "powerpc" | "powerpc64" => "powerpc",
        "riscv32" | "riscv64" => "riscv",
        "sparc" | "sparc64" => "sparc",
        "x86" | "x86_64" => "x86",
        arch => arch,
    };
    let include = Path::new(INCLUDE);
    let dir = include.join(format!("{family}-linux-gnu"));
    if !dir.is_dir() {
        return None;
    }
    let mut dirs = vec![dir, include.join("generic-glibc")];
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

    #[test]
    fn dirs() {
        let names: Vec<_> = include_dirs("riscv64")
            .unwrap()
            .iter()
            .map(|dir| dir.file_name().unwrap().to_str().unwrap().to_string())
            .collect();
        assert_eq!(
            names,
            [
                "riscv-linux-gnu",
                "generic-glibc",
                "riscv-linux-any",
                "any-linux-any"
            ],
        );
        assert_eq!(include_dirs("hexagon"), None);
    }
}
