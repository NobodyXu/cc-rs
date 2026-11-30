//! The Linux kernel's UAPI headers, the ones `make headers` installs, for
//! cross compiling C code with Clang and no target sysroot. `cc` uses them,
//! together with `cc-libc-headers-musl` or `cc-libc-headers-glibc`, when
//! its `bundled-libc-headers` feature is enabled.
//!
//! The headers that several architectures share are kept once, in the layout
//! of Zig's `lib/libc/include`.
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

/// The directories that hold the UAPI headers of Linux on `arch`, in the
/// order to search them, or `None` if there are none for `arch`.
///
/// `arch` is a Rust architecture name, as in `CARGO_CFG_TARGET_ARCH`.
pub fn include_dirs(arch: &str) -> Option<Vec<PathBuf>> {
    // The architectures that share one set of headers, named as in Zig.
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
    let dir = include.join(format!("{family}-linux-any"));
    if !dir.is_dir() {
        return None;
    }
    Some(vec![dir, include.join("any-linux-any")])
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
        let names = |arch| {
            include_dirs(arch).map(|dirs| {
                dirs.iter()
                    .map(|dir| dir.file_name().unwrap().to_str().unwrap().to_string())
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(
            names("aarch64").unwrap(),
            ["aarch64-linux-any", "any-linux-any"]
        );
        assert_eq!(names("x86_64").unwrap(), ["x86-linux-any", "any-linux-any"]);
        assert_eq!(
            names("riscv64").unwrap(),
            ["riscv-linux-any", "any-linux-any"]
        );
        assert_eq!(
            names("mips64r6").unwrap(),
            ["mips-linux-any", "any-linux-any"]
        );
        assert_eq!(names("wasm32"), None);
        for dir in include_dirs("x86_64").unwrap() {
            assert!(dir.is_dir(), "{}", dir.display());
        }
    }
}
