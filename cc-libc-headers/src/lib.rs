//! libc headers for cross compiling C code with Clang and no target sysroot,
//! the way `zig cc` does: the headers of musl, glibc and the Linux kernel for
//! Linux targets, of wasi-libc for WASI targets, and of mingw-w64 for
//! `*-windows-gnu` targets.
//!
//! [`Headers::find`] gives the header directories of a target and the Clang
//! or GCC arguments that use them, for build tools such as `cc`, `bindgen` or
//! a `CFLAGS` handed to `cmake`. Nothing in the headers needs Clang, but only
//! Clang can compile for any target with one binary; GCC can use them for the
//! target it was built for. The headers themselves are in the
//! `cc-libc-headers-*` crates, one per libc, which the features `glibc`,
//! `musl`, `wasi` and `mingw` (all on by default) bring in.
//!
//! This crate reads no environment variables and prints nothing for Cargo:
//! the caller describes the target and the compiler, passes the glibc
//! release, decides when to use the headers, as [`use_by_default`] suggests,
//! and hands [`Headers::compiler_args`] a [`Command`] that runs the compiler
//! the way the caller runs it, with its environment.
//!
//! # GCC
//!
//! A GCC compiles for the one target it was built for, with that target's
//! own headers, libgcc and assembler, so a cross compiling GCC such as
//! `aarch64-linux-gnu-gcc` is a toolchain of its own and normally comes with
//! its libc's headers. The headers here then only help with a GCC without
//! them, or to pick an older glibc API, which is why [`use_by_default`] never
//! picks them for GCC.
//!
//! # What the headers cover
//!
//! | libc | Release | Targets |
//! |---|---|---|
//! | musl | 1.2.5, the one Rust links | `*-linux-musl*` |
//! | glibc | 2.17 to 2.42, picked with `__GLIBC_MINOR__` | `*-linux-gnu*` |
//! | Linux kernel (UAPI) | 6.17 | both of the above |
//! | wasi-libc | wasi-sdk 34, the one Rust links | `wasm32-wasip1`, `wasm32-wasip1-threads`, `wasm32-wasip2`, `wasm32-wasip3` |
//! | mingw-w64 | 14.0.0, for `msvcrt.dll` or the UCRT, picked with `__MSVCRT_VERSION__` | `*-windows-gnu`, `*-windows-gnullvm` |
//!
//! The headers are for compiling C. The C++ standard library's are not here.
//!
//! # Linking
//!
//! Linking still needs the target's libc and a linker for the target:
//!
//! - WASI: Rust brings both, except for `wasm32-wasip3`.
//! - musl: Rust brings the libc. A linker for the host's architecture can
//!   link for the same architecture; for another one, use Rust's with
//!   `-Clinker=rust-lld -Clink-self-contained=yes`.
//! - glibc: Rust doesn't bring it, so linking needs a sysroot for the target.
//! - mingw-w64: Rust only brings `crt2.o` and `dllcrt2.o`, so linking needs a
//!   MinGW toolchain for the rest of the C runtime and the import libraries,
//!   such as `x86_64-w64-mingw32-gcc` or llvm-mingw.
//!
//! # Compiling for the host
//!
//! The headers work when compiling for the host too, as in `zig cc`, for
//! example to only use the API of an older glibc than the system's, or
//! without the system's libc headers installed. The system's include
//! directories then still come after the libc headers, so that the headers
//! of the libraries installed on the system are found: see
//! [`Headers::compiler_args`].
//!
//! The headers only pick the API. Which glibc a program needs to run is up
//! to the `libc.so` it links with: one linked with the system's glibc 2.34
//! needs 2.34 for `__libc_start_main`, whatever the headers say. `zig cc`
//! links with a stub `libc.so` of the glibc release it was asked for; this
//! crate has none.
//!
//! # The paths are only valid while building
//!
//! The directories are inside the `cc-libc-headers-*` crates' own source,
//! wherever Cargo unpacked it, such as `~/.cargo/registry/src`. They are for
//! build scripts, which run where that source is. A program shouldn't use
//! them at run time or keep them in its binary: it may run on another
//! machine, or after the source is gone.

use std::{
    error,
    ffi::{OsStr, OsString},
    fmt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// A libc that this crate has headers for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Libc {
    /// musl, for `*-linux-musl*` targets.
    Musl,
    /// glibc, for `*-linux-gnu*` targets.
    Glibc,
    /// wasi-libc, for `wasm32-wasip*` targets.
    Wasi,
    /// mingw-w64, for `*-windows-gnu` and `*-windows-gnullvm` targets.
    Mingw,
}

/// A compiler that can use the headers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Compiler {
    /// Clang, which compiles for any target.
    Clang,
    /// GCC, which compiles for the target it was built for.
    Gcc,
}

/// Why [`Headers::compiler_args`] has no arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The glibc version isn't one such as `2.28`.
    GlibcVersion,
    /// The compiler's own include directories, which GCC needs, aren't in
    /// what it printed, or it didn't run.
    CompilerDirs,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Error::GlibcVersion => "not a glibc version such as 2.28",
            Error::CompilerDirs => "could not find the compiler's own include directories",
        })
    }
}

impl error::Error for Error {}

/// The arguments that make a compiler print the directories it searches for
/// `#include <...>` to stderr, for [`parse_search_list`].
const SEARCH_LIST_ARGS: [&str; 5] = ["-E", "-v", "-x", "c", "-"];

/// Whether [`Headers::compiler_args`] needs the compiler's search list:
/// always for GCC, whose own headers `-nostdinc` drops, and for Clang only
/// when compiling for the host, to keep the system's headers.
fn needs_search_list(compiler: Compiler, for_host: bool) -> bool {
    compiler == Compiler::Gcc || for_host
}

/// Runs `probe` with [`SEARCH_LIST_ARGS`] and an empty stdin, and returns the
/// directories it searches, in order, or none if it didn't run.
fn search_list(probe: &mut Command) -> Vec<PathBuf> {
    probe
        .args(SEARCH_LIST_ARGS)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    match probe.output() {
        Ok(output) => parse_search_list(&String::from_utf8_lossy(&output.stderr)),
        Err(_) => Vec::new(),
    }
}

/// The directories in the stderr of a compiler run with
/// [`SEARCH_LIST_ARGS`], in the order it searches them.
fn parse_search_list(stderr: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut in_list = false;
    for line in stderr.lines() {
        if line.starts_with("#include <...>") {
            in_list = true;
        } else if line.starts_with("End of search list") {
            break;
        } else if in_list {
            dirs.push(PathBuf::from(line.trim()));
        }
    }
    dirs
}

/// The headers of one target.
#[derive(Clone, Debug)]
pub struct Headers {
    libc: Libc,
    dirs: Vec<PathBuf>,
    glibc_minor: Option<u32>,
    msvcrt_version: Option<u32>,
}

impl Headers {
    /// The headers of a target, or `None` if there are none for it, or its
    /// libc's feature is off.
    ///
    /// The target is described the way Cargo describes it to build scripts:
    /// `target` as in `TARGET`, such as `aarch64-unknown-linux-musl`, and
    /// `arch`, `os`, `env` and `abi` as in `CARGO_CFG_TARGET_ARCH`,
    /// `CARGO_CFG_TARGET_OS`, `CARGO_CFG_TARGET_ENV` and
    /// `CARGO_CFG_TARGET_ABI`.
    #[cfg_attr(
        not(all(
            feature = "glibc",
            feature = "musl",
            feature = "wasi",
            feature = "mingw"
        )),
        allow(unused_variables)
    )]
    #[cfg_attr(
        not(any(
            feature = "glibc",
            feature = "musl",
            feature = "wasi",
            feature = "mingw"
        )),
        allow(unreachable_code)
    )]
    pub fn find(target: &str, arch: &str, os: &str, env: &str, abi: &str) -> Option<Self> {
        let (libc, dirs) = match (os, env) {
            #[cfg(feature = "musl")]
            ("linux", "musl") => (Libc::Musl, cc_libc_headers_musl::include_dirs(arch, abi)?),
            #[cfg(feature = "glibc")]
            ("linux", "gnu") => (Libc::Glibc, cc_libc_headers_glibc::include_dirs(arch)?),
            #[cfg(feature = "wasi")]
            ("wasi", _) => (Libc::Wasi, cc_libc_headers_wasi::include_dirs(target)?),
            #[cfg(feature = "mingw")]
            ("windows", "gnu") => (Libc::Mingw, cc_libc_headers_mingw::include_dirs(arch)?),
            _ => return None,
        };
        let glibc_minor = if libc == Libc::Glibc {
            Some(default_glibc_minor(arch))
        } else {
            None
        };
        // The C runtime that the target's MinGW links: `msvcrt.dll` for
        // `*-windows-gnu`, as in the MinGW that Rust is built with, and the
        // UCRT for `*-windows-gnullvm`, as in llvm-mingw.
        let msvcrt_version = match (libc, abi) {
            (Libc::Mingw, "") => Some(0x700),
            (Libc::Mingw, _) => Some(0xE00),
            _ => None,
        };
        Some(Self {
            libc,
            dirs,
            glibc_minor,
            msvcrt_version,
        })
    }

    /// The target's libc.
    pub fn libc(&self) -> Libc {
        self.libc
    }

    /// The directories that hold the headers, in the order to search them.
    pub fn include_dirs(&self) -> &[PathBuf] {
        &self.dirs
    }

    /// For glibc, the 2.x release whose API the headers expose, as
    /// `__GLIBC_MINOR__`.
    ///
    /// It starts as 2.17, the oldest glibc any Rust target supports, or the
    /// first release with the target's architecture, such as 2.29 for
    /// `riscv64`.
    pub fn glibc_minor(&self) -> Option<u32> {
        self.glibc_minor
    }

    /// Use the API of glibc 2.`minor`, such as 28 for glibc 2.28, from 17 to
    /// the release of the headers. This does nothing for other libcs.
    pub fn set_glibc_minor(&mut self, minor: u32) {
        if self.libc == Libc::Glibc {
            self.glibc_minor = Some(minor);
        }
    }

    /// The arguments that make Clang use these headers instead of the
    /// target's own, when cross compiling, and the glibc release is already
    /// set: the part of [`Headers::compiler_args`] that needs no compiler.
    pub fn clang_args(&self) -> Vec<OsString> {
        let mut args = Vec::with_capacity(2 + 2 * self.dirs.len());
        args.push(OsString::from("-nostdlibinc"));
        self.push_args(&mut args, &[]);
        args
    }

    /// The arguments that make `compiler` use these headers instead of its
    /// own libc's.
    ///
    /// `glibc_version`, such as `2.28`, picks the glibc release on glibc
    /// targets, see [`Headers::set_glibc_minor`]; it is ignored on others.
    /// `for_host` says whether the compiler compiles for the host.
    ///
    /// `probe` runs the compiler the way the caller runs it, with its
    /// environment and, for Clang, `--target`, but no other arguments. For
    /// GCC, or Clang for the host, this runs it once with `-E -v` to list the
    /// directories it searches for `#include <...>`, and sorts them into its
    /// own and the system's:
    ///
    /// - Clang: `-nostdlibinc` drops the system's directories but keeps
    ///   Clang's own headers, such as `stddef.h` and the intrinsics.
    /// - GCC has no `-nostdlibinc`, so `-nostdinc` drops all of its
    ///   directories, and `-isystem` adds back its own: the first in the
    ///   search list, its `include`, and those next to it, like
    ///   `include-fixed`.
    ///
    /// Then `-idirafter` puts the libc headers after them, in the order a
    /// native toolchain uses, and when `for_host`, the system's directories
    /// from the search list after those: the headers of the libraries
    /// installed on the system. When cross compiling, the system's
    /// directories are for another target, so they are left out. For glibc,
    /// `-D__GLIBC_MINOR__` picks the release, which the headers need, and for
    /// mingw-w64, `-D__MSVCRT_VERSION__` the C runtime: `msvcrt.dll` for
    /// `*-windows-gnu` and the UCRT for `*-windows-gnullvm`.
    pub fn compiler_args(
        &mut self,
        compiler: Compiler,
        glibc_version: Option<&OsStr>,
        for_host: bool,
        probe: &mut Command,
    ) -> Result<Vec<OsString>, Error> {
        if self.libc == Libc::Glibc {
            if let Some(version) = glibc_version {
                match version.to_str().and_then(parse_glibc_version) {
                    Some(minor) => self.set_glibc_minor(minor),
                    None => return Err(Error::GlibcVersion),
                }
            }
        }
        let search_list = if needs_search_list(compiler, for_host) {
            search_list(probe)
        } else {
            Vec::new()
        };
        self.args(compiler, &search_list, for_host)
            .ok_or(Error::CompilerDirs)
    }

    /// [`Headers::compiler_args`] with the compiler's search list, or `None`
    /// if it lacks GCC's own directories.
    fn args(
        &self,
        compiler: Compiler,
        search_list: &[PathBuf],
        for_host: bool,
    ) -> Option<Vec<OsString>> {
        let mut own: Vec<&Path> = Vec::new();
        let mut system: Vec<&Path> = Vec::new();
        for dir in search_list {
            let is_own = match compiler {
                Compiler::Clang => dir.join("__stddef_max_align_t.h").is_file(),
                Compiler::Gcc => match own.first() {
                    Some(first) => dir.parent() == first.parent(),
                    None => true,
                },
            };
            if is_own {
                own.push(dir);
            } else if for_host {
                system.push(dir);
            }
        }

        let mut args = Vec::with_capacity(2 + 2 * (own.len() + self.dirs.len() + system.len()));
        match compiler {
            Compiler::Clang => args.push(OsString::from("-nostdlibinc")),
            Compiler::Gcc => {
                if own.is_empty() {
                    return None;
                }
                args.push(OsString::from("-nostdinc"));
                for dir in &own {
                    args.push(OsString::from("-isystem"));
                    args.push(OsString::from(dir));
                }
            }
        }
        self.push_args(&mut args, &system);
        Some(args)
    }

    fn push_args(&self, args: &mut Vec<OsString>, system: &[&Path]) {
        for dir in &self.dirs {
            args.push(OsString::from("-idirafter"));
            args.push(OsString::from(dir));
        }
        for dir in system {
            args.push(OsString::from("-idirafter"));
            args.push(OsString::from(dir));
        }
        if let Some(minor) = self.glibc_minor {
            args.push(OsString::from(format!("-D__GLIBC_MINOR__={minor}")));
        }
        if let Some(version) = self.msvcrt_version {
            args.push(OsString::from(format!("-D__MSVCRT_VERSION__={version:#X}")));
        }
    }
}

/// Whether a build tool should use the headers with `compiler` when nobody
/// said: with Clang when cross compiling, and the target has no sysroot of
/// its own, such as one from `WASI_SYSROOT`.
///
/// The system's headers are for the host, so a Clang without a sysroot has
/// none for the target. When compiling for the host, the system's headers
/// match the libraries the program links with, so they are the safer choice
/// unless the caller asks for these, for example to only use the API of an
/// older glibc than the system's. A GCC has its target's headers, see
/// [GCC](crate#gcc).
pub fn use_by_default(compiler: Compiler, cross_compiling: bool, target_has_sysroot: bool) -> bool {
    compiler == Compiler::Clang && cross_compiling && !target_has_sysroot
}

/// The minor version of a glibc version such as `2.28`, or `None` if it isn't
/// one.
fn parse_glibc_version(version: &str) -> Option<u32> {
    let minor = version.trim().strip_prefix("2.")?;
    // Allow a patch version, as in `2.28.1`, which doesn't change the API.
    let minor = match minor.find('.') {
        Some(end) => &minor[..end],
        None => minor,
    };
    minor.parse().ok()
}

fn default_glibc_minor(arch: &str) -> u32 {
    match arch {
        "riscv64" => 29,
        "csky" => 29,
        "arc" => 32,
        "riscv32" => 33,
        "loongarch64" => 36,
        _ => 17,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(
        feature = "glibc",
        feature = "musl",
        feature = "wasi",
        feature = "mingw"
    ))]
    fn names(headers: &Headers) -> Vec<String> {
        let mut names = Vec::new();
        for dir in headers.include_dirs() {
            names.push(dir.file_name().unwrap().to_str().unwrap().to_string());
        }
        names
    }

    #[test]
    #[cfg(feature = "musl")]
    fn musl() {
        let headers =
            Headers::find("x86_64-unknown-linux-musl", "x86_64", "linux", "musl", "").unwrap();
        assert_eq!(headers.libc(), Libc::Musl);
        assert_eq!(
            names(&headers),
            [
                "x86_64-linux-musl",
                "generic-musl",
                "x86-linux-any",
                "any-linux-any"
            ],
        );
        assert_eq!(headers.glibc_minor(), None);
        let args = headers.clang_args();
        assert_eq!(args.len(), 9);
        assert_eq!(args[0], "-nostdlibinc");
        assert_eq!(args[1], "-idirafter");
        // Upstream musl has no Hexagon port.
        assert!(
            Headers::find("hexagon-unknown-linux-musl", "hexagon", "linux", "musl", "").is_none()
        );
    }

    #[test]
    #[cfg(feature = "glibc")]
    fn glibc() {
        let mut headers =
            Headers::find("riscv64gc-unknown-linux-gnu", "riscv64", "linux", "gnu", "").unwrap();
        assert_eq!(headers.libc(), Libc::Glibc);
        assert_eq!(
            names(&headers),
            [
                "riscv-linux-gnu",
                "generic-glibc",
                "riscv-linux-any",
                "any-linux-any"
            ],
        );
        assert_eq!(headers.glibc_minor(), Some(29));
        // Clang cross compiling doesn't run the compiler.
        let mut probe = Command::new("not-a-compiler");
        let args = headers
            .compiler_args(Compiler::Clang, Some(OsStr::new("2.35")), false, &mut probe)
            .unwrap();
        assert_eq!(headers.glibc_minor(), Some(35));
        assert_eq!(args, headers.clang_args());
        assert_eq!(args[0], "-nostdlibinc");
        assert_eq!(args[args.len() - 1], "-D__GLIBC_MINOR__=35");
        assert_eq!(
            headers.compiler_args(Compiler::Clang, Some(OsStr::new("2.x")), false, &mut probe),
            Err(Error::GlibcVersion)
        );
        // GCC needs its own directories.
        assert_eq!(
            headers.compiler_args(Compiler::Gcc, None, false, &mut probe),
            Err(Error::CompilerDirs)
        );
    }

    #[test]
    #[cfg(all(feature = "glibc", unix))]
    fn runs_the_probe() {
        let mut headers =
            Headers::find("x86_64-unknown-linux-gnu", "x86_64", "linux", "gnu", "").unwrap();
        // A compiler that prints its search list; `sh -c` ignores the
        // arguments after the script.
        let mut probe = Command::new("sh");
        probe.args(["-c", "printf '%s\\n' '#include <...> search starts here:' ' /gcc/include' ' /usr/include' 'End of search list.' >&2"]);
        let args = headers
            .compiler_args(Compiler::Gcc, None, true, &mut probe)
            .unwrap();
        assert_eq!(args[..3], ["-nostdinc", "-isystem", "/gcc/include"]);
        assert_eq!(
            args[args.len() - 3..],
            ["-idirafter", "/usr/include", "-D__GLIBC_MINOR__=17"]
        );
    }

    #[test]
    #[cfg(feature = "glibc")]
    fn sorts_the_search_list() {
        let stderr = "\
ignoring nonexistent directory \"/usr/local/include/riscv64-linux-gnu\"
#include \"...\" search starts here:
#include <...> search starts here:
 /usr/lib/gcc/riscv64-linux-gnu/13/include
 /usr/local/include
 /usr/lib/gcc/riscv64-linux-gnu/13/include-fixed
 /usr/include
End of search list.
";
        let list = parse_search_list(stderr);
        assert_eq!(list.len(), 4);
        assert!(needs_search_list(Compiler::Gcc, false));
        assert!(!needs_search_list(Compiler::Clang, false));
        assert!(needs_search_list(Compiler::Clang, true));

        let headers =
            Headers::find("riscv64gc-unknown-linux-gnu", "riscv64", "linux", "gnu", "").unwrap();
        let n = 2 * headers.include_dirs().len();
        // GCC for the host: its own, the libc headers, then the system's.
        let args = headers.args(Compiler::Gcc, &list, true).unwrap();
        assert_eq!(args[0], "-nostdinc");
        assert_eq!(
            args[1..5],
            [
                "-isystem",
                "/usr/lib/gcc/riscv64-linux-gnu/13/include",
                "-isystem",
                "/usr/lib/gcc/riscv64-linux-gnu/13/include-fixed"
            ]
        );
        assert_eq!(args[5..5 + n], headers.clang_args()[1..1 + n]);
        assert_eq!(
            args[5 + n..args.len() - 1],
            [
                "-idirafter",
                "/usr/local/include",
                "-idirafter",
                "/usr/include"
            ]
        );
        // Cross compiling: not the system's.
        let args = headers.args(Compiler::Gcc, &list, false).unwrap();
        assert_eq!(args.len(), 5 + n + 1);
        // GCC's own directories are needed.
        assert!(headers.args(Compiler::Gcc, &[], false).is_none());
        // Clang keeps its own directories with `-nostdlibinc`, and these
        // aren't Clang's.
        let args = headers.args(Compiler::Clang, &list, true).unwrap();
        assert_eq!(args[0], "-nostdlibinc");
        assert_eq!(args.len(), 1 + n + 8 + 1);
        assert_eq!(
            headers.args(Compiler::Clang, &[], false).unwrap(),
            headers.clang_args()
        );
    }

    #[test]
    #[cfg(feature = "wasi")]
    fn wasi() {
        let headers = Headers::find("wasm32-wasip1-threads", "wasm32", "wasi", "p1", "").unwrap();
        assert_eq!(headers.libc(), Libc::Wasi);
        assert_eq!(names(&headers), ["generic-wasi"]);
        let mut headers = Headers::find("wasm32-wasip2", "wasm32", "wasi", "p2", "").unwrap();
        assert_eq!(names(&headers), ["wasm32-wasip2", "generic-wasi"]);
        headers.set_glibc_minor(28);
        assert_eq!(headers.glibc_minor(), None);
    }

    #[test]
    #[cfg(feature = "mingw")]
    fn mingw() {
        let headers =
            Headers::find("x86_64-pc-windows-gnu", "x86_64", "windows", "gnu", "").unwrap();
        assert_eq!(headers.libc(), Libc::Mingw);
        assert_eq!(names(&headers), ["any-windows-any", "any-windows-idl"]);
        let args = headers.clang_args();
        assert_eq!(args[args.len() - 1], "-D__MSVCRT_VERSION__=0x700");
        let headers = Headers::find(
            "aarch64-pc-windows-gnullvm",
            "aarch64",
            "windows",
            "gnu",
            "llvm",
        )
        .unwrap();
        let args = headers.clang_args();
        assert_eq!(args[args.len() - 1], "-D__MSVCRT_VERSION__=0xE00");
    }

    #[test]
    fn unsupported() {
        assert!(Headers::find("wasm32-unknown-unknown", "wasm32", "unknown", "", "").is_none());
        assert!(Headers::find("x86_64-pc-windows-msvc", "x86_64", "windows", "msvc", "").is_none());
        assert!(
            Headers::find("aarch64-unknown-linux-ohos", "aarch64", "linux", "ohos", "").is_none()
        );
    }

    #[test]
    fn default() {
        assert!(use_by_default(Compiler::Clang, true, false));
        assert!(!use_by_default(Compiler::Clang, true, true));
        assert!(!use_by_default(Compiler::Clang, false, false));
        assert!(!use_by_default(Compiler::Gcc, true, false));
    }

    #[test]
    fn glibc_version() {
        assert_eq!(parse_glibc_version("2.28"), Some(28));
        assert_eq!(parse_glibc_version(" 2.17.1 "), Some(17));
        assert_eq!(parse_glibc_version("3.0"), None);
        assert_eq!(parse_glibc_version("2"), None);
        assert_eq!(parse_glibc_version("2.x"), None);
    }
}
