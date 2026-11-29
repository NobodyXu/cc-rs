//! The Linux kernel's UAPI headers: `make headers` for each architecture.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::dedupe::{dedupe, headers_under};
use crate::{copy, run_command, Out};

/// Linux's `ARCH` -> the architecture family Zig names the directory after.
const ARCHES: &[(&str, &str)] = &[
    ("arc", "arc"),
    ("arm", "arm"),
    ("arm64", "aarch64"),
    ("csky", "csky"),
    ("hexagon", "hexagon"),
    ("m68k", "m68k"),
    ("loongarch", "loongarch"),
    ("mips", "mips"),
    ("powerpc", "powerpc"),
    ("riscv", "riscv"),
    ("s390", "s390x"),
    ("sparc", "sparc"),
    ("x86", "x86"),
    ("xtensa", "xtensa"),
];

/// Headers whose names differ only in case from another one, which Zig drops
/// so that the headers can be checked out on case-insensitive file systems.
const CASE_CONFLICTS: &[&str] = &[
    "linux/netfilter/xt_CONNMARK.h",
    "linux/netfilter/xt_DSCP.h",
    "linux/netfilter/xt_MARK.h",
    "linux/netfilter/xt_RATEEST.h",
    "linux/netfilter/xt_TCPMSS.h",
    "linux/netfilter_ipv4/ipt_ECN.h",
    "linux/netfilter_ipv4/ipt_TTL.h",
    "linux/netfilter_ipv6/ip6t_HL.h",
];

pub(crate) fn generate(src: &Path, out: &Out, jobs: usize) {
    let mut targets = Vec::new();
    for (arch, family) in ARCHES {
        // Out-of-tree builds (`O=`) miss the wrappers that the UAPI `Kbuild`
        // files list as `mandatory-y`, so build in the tree and clean it up.
        clean(src);
        run_command(
            Command::new("make")
                .arg(format!("-j{jobs}"))
                .arg(format!("ARCH={arch}"))
                .arg("headers")
                .current_dir(src),
        );
        targets.push((
            format!("{family}-linux-any"),
            headers_under(&src.join("usr/include")),
        ));
    }
    clean(src);
    dedupe(&targets, &out.include, "any-linux-any", false);
    for rel in CASE_CONFLICTS {
        fs::remove_file(out.include.join("any-linux-any").join(rel))
            .unwrap_or_else(|e| panic!("failed to remove {rel}: {e}"));
    }
    copy(
        &src.join("LICENSES/preferred/GPL-2.0"),
        &out.licenses.join("GPL-2.0"),
    );
    copy(
        &src.join("LICENSES/exceptions/Linux-syscall-note"),
        &out.licenses.join("Linux-syscall-note"),
    );
}

fn clean(src: &Path) {
    run_command(
        Command::new("git")
            .args(["clean", "-fdxq"])
            .current_dir(src),
    );
}
