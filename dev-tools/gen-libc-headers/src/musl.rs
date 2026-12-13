//! musl's headers: `make install-headers` for each architecture.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::dedupe::{dedupe, headers_under};
use crate::{copy, run_command, Out};

/// musl's `ARCH` -> the directory Zig names after the target.
const ARCHES: &[(&str, &str)] = &[
    ("arm", "arm-linux-musl"),
    ("aarch64", "aarch64-linux-musl"),
    ("loongarch64", "loongarch64-linux-musl"),
    ("m68k", "m68k-linux-musl"),
    ("mips", "mips-linux-musl"),
    ("mips64", "mips64-linux-musl"),
    ("mipsn32", "mips64-linux-muslabin32"),
    ("powerpc", "powerpc-linux-musl"),
    ("powerpc64", "powerpc64-linux-musl"),
    ("riscv32", "riscv32-linux-musl"),
    ("riscv64", "riscv64-linux-musl"),
    ("s390x", "s390x-linux-musl"),
    ("i386", "x86-linux-musl"),
    ("x86_64", "x86_64-linux-musl"),
    ("x32", "x86_64-linux-muslx32"),
];

pub(crate) fn generate(src: &Path, out: &Out, work: &Path, jobs: usize) {
    let mut targets = Vec::new();
    let install = work.join("musl-headers");
    for (arch, dest) in ARCHES {
        // `obj/include/bits/alltypes.h` is generated for one `ARCH`, and
        // make would keep it for the next one.
        let _ = fs::remove_dir_all(src.join("obj"));
        let _ = fs::remove_dir_all(&install);
        run_command(
            Command::new("make")
                .arg(format!("-j{jobs}"))
                .arg(format!("ARCH={arch}"))
                .arg("prefix=/usr")
                .arg(format!("DESTDIR={}", install.display()))
                .arg("install-headers")
                .current_dir(src),
        );
        targets.push((
            dest.to_string(),
            headers_under(&install.join("usr/include")),
        ));
    }
    let _ = fs::remove_dir_all(src.join("obj"));
    let _ = fs::remove_dir_all(&install);
    dedupe(&targets, &out.include, "generic-musl", false);
    copy(&src.join("COPYRIGHT"), &out.licenses.join("COPYRIGHT"));
}
