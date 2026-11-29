//! Regenerates the headers of the `cc-libc-headers-*` crates from the libcs'
//! own sources.
//!
//! ```text
//! cargo run -p gen-libc-headers -- [--latest] [--only FAMILY,...] [--ref SOURCE=REF]
//! ```
//!
//! Each source is fetched with git at the commit that the crates'
//! `SOURCES.txt` records, so that running this again gives the same headers,
//! or with `--latest`, at its newest release, see [`source::SOURCES`], or
//! with `--ref`, at that one. Each family has its own module that says how
//! its headers are made:
//!
//! - [`musl`]: `make install-headers` for each architecture.
//! - [`linux`]: `make headers` for each architecture, which needs a host C
//!   compiler and `make`.
//! - [`wasi`]: wasi-libc's `sysroot_inc` target, built with `cmake`, for
//!   each WASI target, which needs `cmake`, `ninja` and a Clang that can
//!   target WebAssembly (`$CLANG`, or `clang`).
//! - [`mingw`]: mingw-w64's `mingw-w64-headers` `make install`, once, as the
//!   headers are the same for every architecture. The ones that widl
//!   generated from IDL, more than half of them, go to the `mingw-idl` crate,
//!   to keep each crate well under crates.io's size limit; both are
//!   regenerated together.
//! - [`glibc`]: copied from Zig.
//!
//! Headers that several targets share are kept once, the way Zig's
//! `tools/process_headers.zig` and `tools/update-linux-headers.zig` do it,
//! see [`dedupe`]: for each header, the version most targets have goes to the
//! family's generic directory, such as `generic-musl` or `any-linux-any`, and
//! the other versions to the target's own directory. For musl and Linux, the
//! result is the same as Zig's `lib/libc/include` for the same releases. WASI
//! keeps one directory per target on top of `generic-wasi`, without musl's
//! headers under it, unlike Zig, and `generic-wasi` only has the headers that
//! every WASI target has.
//!
//! Each family goes to its crate's directory, such as `cc-libc-headers/musl/`:
//! the headers to `include/`, the licenses to `LICENSES/`, and the source and
//! the commit it resolved to to `SOURCES.txt`.
//!
//! The sources are fetched at the same time, then the families are generated
//! at the same time, in a temporary directory.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

mod dedupe;
mod glibc;
mod linux;
mod mingw;
mod musl;
mod source;
mod wasi;

/// A crate's directory, and which source it comes from.
struct Family {
    name: &'static str,
    source: &'static str,
}

const FAMILIES: &[Family] = &[
    Family {
        name: "musl",
        source: "musl",
    },
    Family {
        name: "linux",
        source: "linux",
    },
    Family {
        name: "wasi",
        source: "wasi-libc",
    },
    Family {
        name: "mingw",
        source: "mingw-w64",
    },
    Family {
        name: "mingw-idl",
        source: "mingw-w64",
    },
    Family {
        name: "glibc",
        source: "zig",
    },
];

/// Families that one generator makes together, so regenerating one
/// regenerates the others.
const TOGETHER: &[&[&str]] = &[&["mingw", "mingw-idl"]];

/// Where the crates are.
const HERE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../cc-libc-headers");

/// Where a family's headers and licenses are generated to.
struct Out {
    include: PathBuf,
    licenses: PathBuf,
}

/// Regenerates the headers of the `cc-libc-headers-*` crates from the libcs'
/// own sources, see the crate's documentation.
#[derive(clap::Parser)]
#[command(version = None)]
pub struct Args {
    /// The families to regenerate (default: all of them).
    #[arg(long, value_name = "FAMILY,...", value_delimiter = ',', value_parser = FAMILY_NAMES)]
    only: Vec<String>,
    /// Fetch each source's newest release instead of the one `SOURCES.txt`
    /// records.
    #[arg(long)]
    latest: bool,
    /// Fetch this tag, branch or commit of a source instead of the one
    /// `SOURCES.txt` records, as SOURCE=REF.
    #[arg(long = "ref", value_name = "SOURCE=REF", value_parser = source_and_ref)]
    git_ref: Vec<(String, String)>,
}

const FAMILY_NAMES: [&str; 6] = ["musl", "linux", "wasi", "mingw", "mingw-idl", "glibc"];

/// Parses `SOURCE=REF`, where `SOURCE` is one of the sources.
fn source_and_ref(arg: &str) -> Result<(String, String), String> {
    let Some((name, value)) = arg.split_once('=') else {
        return Err("expected SOURCE=REF".to_string());
    };
    if !source::SOURCES.iter().any(|source| source.name == name) {
        let mut names = Vec::new();
        for source in source::SOURCES {
            names.push(source.name);
        }
        return Err(format!("{name:?} isn't a source, of {}", names.join(", ")));
    }
    Ok((name.to_string(), value.to_string()))
}

/// The ref `--ref` gives for source `name`, if any.
fn given<'a>(args: &'a Args, name: &str) -> Option<&'a str> {
    for (source, git_ref) in &args.git_ref {
        if source == name {
            return Some(git_ref);
        }
    }
    None
}

/// The url, ref and commit that the `SOURCES.txt` of a crate made from
/// source `name` records, or the defaults in `SOURCES` and no commit.
fn recorded(name: &str) -> (String, String, Option<String>) {
    for family in FAMILIES {
        let path = Path::new(HERE).join(family.name).join("SOURCES.txt");
        if family.source != name || !path.is_file() {
            continue;
        }
        let text = fs::read_to_string(&path).expect("failed to read SOURCES.txt");
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.len() == 2 || words.len() == 3 {
            return (
                words[0].to_string(),
                words[1].to_string(),
                Some(words[words.len() - 1].to_string()),
            );
        }
    }
    let source = source::find(name);
    (source.url.to_string(), source.git_ref.to_string(), None)
}

/// Fetches `source` as the options say to `work`, and returns where it is
/// and where it came from, for `SOURCES.txt`.
fn fetch(source: &source::Source, args: &Args, work: &Path) -> (PathBuf, String) {
    let src = work.join(source.name);
    let (mut url, mut git_ref, mut commit) = recorded(source.name);
    if args.latest {
        url = source.latest_url.to_string();
        git_ref = source::latest_ref(source);
        commit = None;
    }
    if let Some(picked) = given(args, source.name) {
        git_ref = picked.to_string();
        commit = None;
    }
    // Fetch the recorded commit, as a branch moves, but keep the ref's name
    // in `SOURCES.txt`.
    source::fetch(source, &url, commit.as_deref().unwrap_or(&git_ref), &src);
    let mut origin = format!("{url} {git_ref}");
    let commit = source::commit_of(&src);
    if !origin.ends_with(&commit) {
        origin.push(' ');
        origin.push_str(&commit);
    }
    (src, origin)
}

/// Regenerates the families `args` names.
pub fn run(args: &Args) {
    let mut families: Vec<&str> = Vec::new();
    for name in &args.only {
        families.push(name);
    }
    if families.is_empty() {
        families.extend(FAMILY_NAMES);
    }
    for together in TOGETHER {
        if together.iter().any(|name| families.contains(name)) {
            for name in *together {
                if !families.contains(name) {
                    families.push(name);
                }
            }
        }
    }
    // Where to fetch and build. It is kept when something fails, to look at,
    // as that exits without dropping it.
    let work = tempfile::Builder::new()
        .prefix("gen-libc-headers-")
        .tempdir()
        .expect("failed to create the work directory");
    eprintln!("working in {}", work.path().display());
    let work = work.path();

    // Fetch each source once, all at the same time.
    let mut needed = Vec::new();
    for source in source::SOURCES {
        let used = families.iter().any(|name| {
            FAMILIES
                .iter()
                .any(|family| family.name == *name && family.source == source.name)
        });
        if used {
            needed.push(source);
        }
    }
    let sources: Vec<(&str, PathBuf, String)> = thread::scope(|scope| {
        let mut handles = Vec::new();
        for source in needed {
            handles.push((source.name, scope.spawn(|| fetch(source, args, work))));
        }
        let mut sources = Vec::new();
        for (name, handle) in handles {
            let (src, origin) = handle.join().expect("a fetch panicked");
            sources.push((name, src, origin));
        }
        sources
    });
    let source_of = |family: &str| -> (&Path, &str) {
        let name = FAMILIES
            .iter()
            .find(|f| f.name == family)
            .expect("a known family")
            .source;
        let (_, src, origin) = sources
            .iter()
            .find(|(source, _, _)| *source == name)
            .expect("a fetched source");
        (src, origin)
    };

    // Generate into a fresh directory, then swap the families in, so that a
    // failure leaves the crates as they were.
    let out_of = |family: &str| {
        let out = work.join("out").join(family);
        Out {
            include: out.join("include"),
            licenses: out.join("LICENSES"),
        }
    };
    for family in &families {
        let out = out_of(family);
        let _ = fs::remove_dir_all(out.include.parent().expect("a family directory"));
        fs::create_dir_all(&out.include).expect("failed to create the output directory");
        fs::create_dir_all(&out.licenses).expect("failed to create the output directory");
    }
    // The families are independent, each in its own source and build
    // directories, so generate them all at the same time, each build with as
    // many jobs as there are CPUs: `cargo run` gives its program no
    // jobserver, only build scripts and `rustc` get one.
    let jobs = thread::available_parallelism().map_or(1, |n| n.get());
    thread::scope(|scope| {
        for family in &families {
            let (src, _) = source_of(family);
            let out = out_of(family);
            scope.spawn(move || match *family {
                "musl" => musl::generate(src, &out, work, jobs),
                "linux" => linux::generate(src, &out, jobs),
                "wasi" => wasi::generate(src, &out, work, jobs),
                "mingw" => mingw::generate(src, &out, &out_of("mingw-idl"), work, jobs),
                "mingw-idl" => {} // By `mingw`.
                "glibc" => glibc::generate(src, &out),
                _ => unreachable!(),
            });
        }
    });

    for family in &families {
        let out = out_of(family);
        let krate = Path::new(HERE).join(family);
        for (from, name) in [(&out.include, "include"), (&out.licenses, "LICENSES")] {
            let to = krate.join(name);
            let _ = fs::remove_dir_all(&to);
            copy_dir(from, &to);
        }
        let (_, origin) = source_of(family);
        fs::write(krate.join("SOURCES.txt"), format!("{origin}\n"))
            .expect("failed to write SOURCES.txt");
        let (count, size) = count(&krate.join("include"));
        eprintln!(
            "{family}/include: {count} headers, {:.1} MB",
            size as f64 / 1e6
        );
    }
}

/// Prints `cmd` and runs it, without its stdout, and fails if it does.
fn run_command(cmd: &mut Command) {
    eprintln!("+ {cmd:?}");
    let status = cmd
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap_or_else(|e| fail(&format!("failed to run {:?}: {e}", cmd.get_program())));
    if !status.success() {
        fail(&format!("{:?} failed: {status}", cmd.get_program()));
    }
}

fn fail(message: &str) -> ! {
    eprintln!("error: {message}");
    std::process::exit(1)
}

fn copy(from: &Path, to: &Path) {
    fs::copy(from, to)
        .unwrap_or_else(|e| panic!("failed to copy {} to {}: {e}", from.display(), to.display()));
}

/// Copies the directory `from` to `to`, which doesn't exist yet.
fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap_or_else(|e| panic!("failed to create {}: {e}", to.display()));
    for name in names_in(from) {
        let path = from.join(&name);
        if path.is_dir() {
            copy_dir(&path, &to.join(&name));
        } else {
            copy(&path, &to.join(&name));
        }
    }
}

/// The names of the entries of `dir`, sorted.
fn names_in(dir: &Path) -> Vec<String> {
    let entries =
        fs::read_dir(dir).unwrap_or_else(|e| panic!("failed to read {}: {e}", dir.display()));
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.expect("failed to read a directory entry");
        names.push(
            entry
                .file_name()
                .to_str()
                .expect("a UTF-8 file name")
                .to_string(),
        );
    }
    names.sort();
    names
}

/// `path` relative to `root`, with `/` separators.
fn relative(path: &Path, root: &Path) -> String {
    let rel = path.strip_prefix(root).expect("a path under its root");
    let mut out = String::new();
    for part in rel.iter() {
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(part.to_str().expect("a UTF-8 file name"));
    }
    out
}

/// How many files are under `dir`, and their size.
fn count(dir: &Path) -> (usize, u64) {
    let mut count = 0;
    let mut size = 0;
    for name in names_in(dir) {
        let path = dir.join(name);
        if path.is_dir() {
            let (c, s) = self::count(&path);
            count += c;
            size += s;
        } else {
            count += 1;
            size += fs::metadata(&path).expect("failed to stat a file").len();
        }
    }
    (count, size)
}
