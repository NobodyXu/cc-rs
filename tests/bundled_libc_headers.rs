//! The `bundled-libc-headers` feature.

#![allow(missing_docs)]
#![cfg(all(feature = "bundled-libc-headers", not(windows)))]

use crate::support::Test;

mod support;

fn include_dir(name: &str) -> String {
    let krate = if name.ends_with("-windows-any") {
        "mingw"
    } else if name.ends_with("-windows-idl") {
        "mingw-idl"
    } else if name.ends_with("-linux-any") {
        "linux"
    } else if name.contains("musl") {
        "musl"
    } else if name.contains("glibc") || name.ends_with("-linux-gnu") {
        "glibc"
    } else {
        "wasi"
    };
    format!(
        "{}/cc-libc-headers/{krate}/include/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[test]
fn clang_cross_compiles_with_bundled_musl_headers() {
    let test = Test::clang();
    test.gcc()
        .compiler(test.td.path().join("clang"))
        .target("aarch64-unknown-linux-musl")
        .host("x86_64-unknown-linux-gnu")
        .file("foo.c")
        .compile("foo");

    let cmd = test.cmd(0);
    cmd.must_have("--target=aarch64-unknown-linux-musl")
        .must_have("-nostdlibinc")
        .must_have_in_order(
            &include_dir("aarch64-linux-musl"),
            &include_dir("generic-musl"),
        )
        .must_have_in_order(
            &include_dir("generic-musl"),
            &include_dir("aarch64-linux-any"),
        )
        .must_have_in_order(
            &include_dir("aarch64-linux-any"),
            &include_dir("any-linux-any"),
        )
        .must_not_have("-D__GLIBC_MINOR__=17");
}

#[test]
fn clang_is_the_fallback_cross_compiler() {
    let test = Test::clang();
    test.gcc()
        .target("aarch64-unknown-linux-musl")
        .host("x86_64-unknown-linux-gnu")
        .file("foo.c")
        .compile("foo");

    test.cmd(0).must_run("clang").must_have("-nostdlibinc");
}

#[test]
fn mingw() {
    let test = Test::clang();
    test.gcc()
        .compiler(test.td.path().join("clang"))
        .target("x86_64-pc-windows-gnu")
        .host("x86_64-unknown-linux-gnu")
        // Not a MinGW `ar` that may be installed.
        .archiver(test.td.path().join("ar"))
        .file("foo.c")
        .compile("foo");
    test.cmd(0)
        .must_have("-nostdlibinc")
        .must_have(include_dir("any-windows-any"))
        .must_have(include_dir("any-windows-idl"))
        .must_have("-D__MSVCRT_VERSION__=0x700");
    drop(test);

    let test = Test::clang();
    test.gcc()
        .compiler(test.td.path().join("clang"))
        .target("aarch64-pc-windows-gnullvm")
        .host("x86_64-unknown-linux-gnu")
        .archiver(test.td.path().join("ar"))
        .file("foo.c")
        .compile("foo");
    test.cmd(0).must_have("-D__MSVCRT_VERSION__=0xE00");
}

#[test]
fn glibc_version() {
    let test = Test::clang();
    test.gcc()
        .compiler(test.td.path().join("clang"))
        .target("aarch64-unknown-linux-gnu")
        .host("x86_64-unknown-linux-gnu")
        .file("foo.c")
        .compile("foo");
    test.cmd(0)
        .must_have(include_dir("aarch64-linux-gnu"))
        .must_have(include_dir("generic-glibc"))
        .must_have("-D__GLIBC_MINOR__=17");
    // Only one `Test` can hold the environment lock at a time.
    drop(test);

    let mut test = Test::clang();
    test.env.set("CC_GLIBC_VERSION", "2.28");
    test.gcc()
        .compiler(test.td.path().join("clang"))
        .target("aarch64-unknown-linux-gnu")
        .host("x86_64-unknown-linux-gnu")
        .file("foo.c")
        .compile("foo");
    test.cmd(0).must_have("-D__GLIBC_MINOR__=28");
}

#[test]
fn not_for_native_builds() {
    let test = Test::clang();
    test.gcc()
        .compiler(test.td.path().join("clang"))
        .target("x86_64-unknown-linux-musl")
        .host("x86_64-unknown-linux-musl")
        .file("foo.c")
        .compile("foo");

    test.cmd(0).must_not_have("-nostdlibinc");
}

#[test]
fn env_var_decides() {
    let mut test = Test::clang();
    test.env.set("CC_BUNDLED_LIBC_HEADERS", "0");
    test.gcc()
        .compiler(test.td.path().join("clang"))
        .target("aarch64-unknown-linux-musl")
        .host("x86_64-unknown-linux-gnu")
        .file("foo.c")
        .compile("foo");
    test.cmd(0).must_not_have("-nostdlibinc");
    // Only one `Test` can hold the environment lock at a time.
    drop(test);

    let mut test = Test::clang();
    test.env.set("CC_BUNDLED_LIBC_HEADERS", "1");
    test.gcc()
        .compiler(test.td.path().join("clang"))
        .target("x86_64-unknown-linux-musl")
        .host("x86_64-unknown-linux-musl")
        .env("CC_SHIM_STDOUT_FOR_INCLUDE_DIRS", SEARCH_LIST)
        .file("foo.c")
        .compile("foo");
    // For the host, the system's headers stay after the libc ones.
    test.cmd(0)
        .must_have("-nostdlibinc")
        .must_have_in_order(&include_dir("any-linux-any"), "/usr/local/include")
        .must_have_in_order("/usr/local/include", "/usr/include");
}

/// What `cc -E -v` prints for a GCC 13, with directories that don't exist.
const SEARCH_LIST: &str = "\
#include \"...\" search starts here:
#include <...> search starts here:
 /usr/lib/gcc/x86_64-linux-gnu/13/include
 /usr/local/include
 /usr/lib/gcc/x86_64-linux-gnu/13/include-fixed
 /usr/include
End of search list.
";

#[test]
fn gcc_when_asked() {
    let mut test = Test::gnu();
    test.env.set("CC_BUNDLED_LIBC_HEADERS", "1");
    test.gcc()
        .compiler(test.td.path().join("cc"))
        .target("x86_64-unknown-linux-gnu")
        .host("x86_64-unknown-linux-gnu")
        .env("CC_SHIM_STDOUT_FOR_INCLUDE_DIRS", SEARCH_LIST)
        .file("foo.c")
        .compile("foo");
    // GCC's own headers first, then the libc ones, then the system's.
    test.cmd(0)
        .must_have("-nostdinc")
        .must_not_have("-nostdlibinc")
        .must_have_in_order(
            "/usr/lib/gcc/x86_64-linux-gnu/13/include",
            "/usr/lib/gcc/x86_64-linux-gnu/13/include-fixed",
        )
        .must_have_in_order(
            "/usr/lib/gcc/x86_64-linux-gnu/13/include-fixed",
            &include_dir("x86-linux-gnu"),
        )
        .must_have_in_order(&include_dir("any-linux-any"), "/usr/local/include")
        .must_have_in_order("/usr/local/include", "/usr/include")
        .must_have("-D__GLIBC_MINOR__=17");
    drop(test);

    // When cross compiling, the system's headers are for another target.
    let mut test = Test::gnu();
    test.env.set("CC_BUNDLED_LIBC_HEADERS", "1");
    test.gcc()
        .compiler(test.td.path().join("cc"))
        .target("aarch64-unknown-linux-musl")
        .host("x86_64-unknown-linux-gnu")
        .env("CC_SHIM_STDOUT_FOR_INCLUDE_DIRS", SEARCH_LIST)
        .file("foo.c")
        .compile("foo");
    test.cmd(0)
        .must_have("-nostdinc")
        .must_have(include_dir("aarch64-linux-musl"))
        .must_have("/usr/lib/gcc/x86_64-linux-gnu/13/include")
        .must_not_have("/usr/include");
    drop(test);

    // Without GCC's own directories, the headers can't be used.
    let mut test = Test::gnu();
    test.env.set("CC_BUNDLED_LIBC_HEADERS", "1");
    test.gcc()
        .compiler(test.td.path().join("cc"))
        .target("x86_64-unknown-linux-gnu")
        .host("x86_64-unknown-linux-gnu")
        .file("foo.c")
        .compile("foo");
    test.cmd(0).must_not_have("-nostdinc");
}

#[test]
fn not_for_gcc_by_default() {
    let test = Test::gnu();
    test.gcc()
        .target("aarch64-unknown-linux-musl")
        .host("x86_64-unknown-linux-gnu")
        .compiler(test.td.path().join("cc"))
        .file("foo.c")
        .compile("foo");

    test.cmd(0).must_not_have("-nostdlibinc");
}

#[test]
fn wasi_sysroot_wins() {
    let mut test = Test::clang();
    test.env.set("WASI_SYSROOT", test.td.path());
    test.gcc()
        .compiler(test.td.path().join("clang"))
        .target("wasm32-wasip1")
        .host("x86_64-unknown-linux-gnu")
        .file("foo.c")
        .compile("foo");

    test.cmd(0).must_not_have("-nostdlibinc");
}

#[test]
fn wasi_headers_per_target() {
    let test = Test::clang();
    test.gcc()
        .compiler(test.td.path().join("clang"))
        .target("wasm32-wasip2")
        .host("x86_64-unknown-linux-gnu")
        .file("foo.c")
        .compile("foo");
    test.cmd(0)
        .must_have("-nostdlibinc")
        .must_have_in_order(&include_dir("wasm32-wasip2"), &include_dir("generic-wasi"))
        .must_not_have(include_dir("generic-musl"));
}
