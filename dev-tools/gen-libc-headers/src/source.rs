//! The sources the headers come from, and fetching them with git.

use std::path::Path;
use std::process::Command;

use crate::run_command;

/// A git repository that headers are generated from.
pub(crate) struct Source {
    /// The name of its `--<name>-*` options.
    pub(crate) name: &'static str,
    /// Where to fetch it from, for a crate without a `SOURCES.txt`.
    pub(crate) url: &'static str,
    /// The tag, branch or commit to fetch, for a crate without a
    /// `SOURCES.txt`.
    pub(crate) git_ref: &'static str,
    /// Where `--latest` fetches it from.
    pub(crate) latest_url: &'static str,
    /// What `--latest` fetches.
    pub(crate) latest: Latest,
    /// The paths it needs, for a sparse checkout, or none for all of it.
    pub(crate) sparse: &'static [&'static str],
}

/// What `--latest` fetches.
pub(crate) enum Latest {
    /// The newest tag that is `prefix` and then `numbers` numbers separated
    /// by dots, ordered by those numbers.
    Tag {
        prefix: &'static str,
        numbers: usize,
    },
    /// The default branch.
    Head,
}

pub(crate) const SOURCES: &[Source] = &[
    Source {
        name: "musl",
        // A GitHub mirror of git://git.musl-libc.org/musl.
        url: "https://github.com/ifduyue/musl",
        git_ref: "v1.2.5",
        latest_url: "https://github.com/ifduyue/musl",
        latest: Latest::Tag {
            prefix: "v",
            numbers: 3,
        },
        sparse: &[],
    },
    Source {
        name: "linux",
        url: "https://github.com/torvalds/linux",
        git_ref: "v6.17",
        latest_url: "https://github.com/torvalds/linux",
        // Releases, not release candidates.
        latest: Latest::Tag {
            prefix: "v",
            numbers: 2,
        },
        sparse: &[
            "/*",
            "!/*/",
            "/scripts/",
            "/include/uapi/",
            "/include/linux/compiler*.h",
            "/usr/",
            "/tools/include/",
            "/LICENSES/preferred/GPL-2.0",
            "/LICENSES/exceptions/Linux-syscall-note",
            "/arch/*/include/uapi/",
            "/arch/*/include/asm/Kbuild",
            "/arch/*/Makefile",
            "/arch/*/Kbuild",
            "/arch/*/Kbuild.platforms",
            "/arch/*/*/Platform",
            "/arch/*/entry/syscalls/",
            "/arch/*/kernel/syscalls/",
            "/arch/*/kernel/Makefile.syscalls",
            "/arch/*/tools/",
        ],
    },
    Source {
        name: "wasi-libc",
        // The wasi-libc of the wasi-sdk that Rust takes the WASI targets'
        // self-contained `libc.a` from, see
        // `src/ci/docker/host-x86_64/dist-various-2`.
        url: "https://github.com/WebAssembly/wasi-libc",
        git_ref: "wasi-sdk-34",
        latest_url: "https://github.com/WebAssembly/wasi-libc",
        latest: Latest::Tag {
            prefix: "wasi-sdk-",
            numbers: 1,
        },
        sparse: &[],
    },
    Source {
        name: "mingw-w64",
        // A GitHub mirror of https://git.code.sf.net/p/mingw-w64/mingw-w64.
        url: "https://github.com/mingw-w64/mingw-w64",
        git_ref: "v14.0.0",
        latest_url: "https://github.com/mingw-w64/mingw-w64",
        latest: Latest::Tag {
            prefix: "v",
            numbers: 3,
        },
        sparse: &["/*", "!/*/", "/mingw-w64-headers/"],
    },
    Source {
        name: "zig",
        // Zig moved to https://codeberg.org/ziglang/zig; this is the last
        // commit of its GitHub mirror.
        url: "https://github.com/ziglang/zig",
        git_ref: "738d2be9d6b6ef3ff3559130c05159ef53336224",
        // Zig has no glibc release of its own, so its glibc headers follow
        // its development branch.
        latest_url: "https://codeberg.org/ziglang/zig",
        latest: Latest::Head,
        sparse: &[
            "/lib/libc/include/generic-glibc/",
            "/lib/libc/include/*-linux-gnu/",
            "/lib/libc/glibc/LICENSES",
        ],
    },
];

/// The source named `name`.
pub(crate) fn find(name: &str) -> &'static Source {
    for source in SOURCES {
        if source.name == name {
            return source;
        }
    }
    panic!("no source named {name}");
}

/// Checks out `git_ref` of `url` at `dest`, sparsely if `source` says so.
/// Only the files that are checked out are downloaded.
pub(crate) fn fetch(source: &Source, url: &str, git_ref: &str, dest: &Path) {
    run_command(Command::new("git").args(["init", "-q"]).arg(dest));
    run_command(git(dest).args(["remote", "add", "origin", url]));
    run_command(git(dest).args([
        "fetch",
        "-q",
        "--depth=1",
        "--filter=blob:none",
        "origin",
        git_ref,
    ]));
    if !source.sparse.is_empty() {
        run_command(
            git(dest)
                .args(["sparse-checkout", "set", "--no-cone"])
                .args(source.sparse),
        );
    }
    run_command(git(dest).args([
        "-c",
        "advice.detachedHead=false",
        "checkout",
        "-q",
        "FETCH_HEAD",
    ]));
}

fn git(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir);
    cmd
}

/// The commit checked out at `dir`, or `unknown`.
pub(crate) fn commit_of(dir: &Path) -> String {
    match git(dir).args(["rev-parse", "HEAD"]).output() {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        _ => "unknown".to_string(),
    }
}

/// What `--latest` fetches of `source`: its newest release tag, or `HEAD`.
pub(crate) fn latest_ref(source: &Source) -> String {
    let (prefix, numbers) = match source.latest {
        Latest::Tag { prefix, numbers } => (prefix, numbers),
        Latest::Head => return "HEAD".to_string(),
    };
    let out = Command::new("git")
        .args(["ls-remote", "--tags", "--refs", source.latest_url])
        .output()
        .expect("failed to run git");
    if !out.status.success() {
        crate::fail(&format!("git ls-remote {} failed", source.latest_url));
    }
    let mut best: Option<(Vec<u64>, String)> = None;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some((_, name)) = line.split_once('\t') else {
            continue;
        };
        let tag = name.strip_prefix("refs/tags/").unwrap_or(name);
        let Some(version) = version(tag, prefix, numbers) else {
            continue;
        };
        let newer = match &best {
            Some((newest, _)) => version > *newest,
            None => true,
        };
        if newer {
            best = Some((version, tag.to_string()));
        }
    }
    match best {
        Some((_, tag)) => tag,
        None => crate::fail(&format!("no tag of {} is a release", source.latest_url)),
    }
}

/// The numbers of `tag`, if it is `prefix` and then `numbers` numbers
/// separated by dots.
fn version(tag: &str, prefix: &str, numbers: usize) -> Option<Vec<u64>> {
    let mut version = Vec::new();
    for part in tag.strip_prefix(prefix)?.split('.') {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        version.push(part.parse().ok()?);
    }
    (version.len() == numbers).then_some(version)
}

#[cfg(test)]
mod tests {
    use super::version;

    #[test]
    fn versions() {
        assert_eq!(version("v6.17", "v", 2), Some(vec![6, 17]));
        assert_eq!(version("v6.17-rc1", "v", 2), None);
        assert_eq!(version("v2.6.39", "v", 2), None);
        assert_eq!(version("v1.2.5", "v", 3), Some(vec![1, 2, 5]));
        assert_eq!(version("wasi-sdk-34", "wasi-sdk-", 1), Some(vec![34]));
        assert_eq!(version("wasi-sdk-34.0", "wasi-sdk-", 1), None);
        assert_eq!(version("v1..2", "v", 3), None);
    }
}
