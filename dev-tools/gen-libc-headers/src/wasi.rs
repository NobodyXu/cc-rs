//! wasi-libc's headers: its `sysroot_inc` target, built with `cmake`, for each WASI target.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::dedupe::{dedupe, headers_under};
use crate::{copy, run_command, Out};

const TARGETS: &[&str] = &[
    "wasm32-wasip1",
    "wasm32-wasip1-threads",
    "wasm32-wasip2",
    "wasm32-wasip3",
];

pub(crate) fn generate(src: &Path, out: &Out, work: &Path, jobs: usize) {
    // A Clang that can target WebAssembly; Apple's can't.
    #[allow(clippy::disallowed_methods)]
    let clang = std::env::var("CLANG").unwrap_or_else(|_| "clang".to_string());
    let mut targets = Vec::new();
    for target in TARGETS {
        let build = work.join(format!("wasi-libc-build-{target}"));
        let _ = fs::remove_dir_all(&build);
        run_command(
            Command::new("cmake")
                .arg("-S")
                .arg(src)
                .arg("-B")
                .arg(&build)
                .args(["-G", "Ninja"])
                .arg(format!("-DCMAKE_C_COMPILER={clang}"))
                .arg(format!("-DTARGET_TRIPLE={target}"))
                // Only the headers are built, so skip what building the library
                // needs: compiler-rt's builtins, which CMake would download, and
                // `-fdefer-ts`, which only Clang 22 and later have.
                .arg("-DBUILTINS_LIB=/dev/null")
                .arg("-DHAVE_FDEFER_TS=1"),
        );
        run_command(
            Command::new("ninja")
                .arg(format!("-j{jobs}"))
                .arg("-C")
                .arg(&build)
                .arg("sysroot_inc"),
        );
        targets.push((
            target.to_string(),
            headers_under(&build.join("sysroot/include").join(target)),
        ));
    }
    // `netdb.h` is only in WASI 0.2 and later, so only the headers every
    // target has are generic.
    dedupe(&targets, &out.include, "generic-wasi", true);
    for name in crate::names_in(src) {
        if name.starts_with("LICENSE") {
            copy(&src.join(&name), &out.licenses.join(&name));
        }
    }
}
