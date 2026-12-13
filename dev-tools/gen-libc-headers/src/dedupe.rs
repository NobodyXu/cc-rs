//! Keeping one copy of the headers that several targets share.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

/// The headers of one target: each one's path, relative to the include
/// directory and with `/` separators, and its contents.
pub(crate) type Headers = BTreeMap<String, Vec<u8>>;

/// Reads the headers under `root`.
pub(crate) fn headers_under(root: &Path) -> Headers {
    let mut headers = Headers::new();
    walk(root, root, &mut headers);
    headers
}

fn walk(root: &Path, dir: &Path, headers: &mut Headers) {
    let entries =
        fs::read_dir(dir).unwrap_or_else(|e| panic!("failed to read {}: {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("failed to read a directory entry").path();
        if path.is_dir() {
            walk(root, &path, headers);
        } else if path.extension().is_some_and(|ext| ext == "h") && path.is_file() {
            let rel = crate::relative(&path, root);
            headers.insert(rel, fs::read(&path).expect("failed to read a header"));
        }
    }
}

/// A target's directory and its version of a header.
type Version<'a> = (&'a str, &'a [u8]);

/// Writes the headers of `targets`, each to its directory under `out`, but
/// the version that the most targets share to `generic` instead.
///
/// A port of Zig's `tools/process_headers.zig`, including its choice between
/// versions that as many targets have: the last target's wins. Like Zig, this
/// trims whitespace at both ends of each file.
///
/// Zig also moves to `generic` the headers that only some targets have, so
/// the others see them too. With `everywhere`, only the headers that every
/// target has go there.
pub(crate) fn dedupe(targets: &[(String, Headers)], out: &Path, generic: &str, everywhere: bool) {
    // How many targets have each version of each header.
    let mut hits: HashMap<(&str, &[u8]), usize> = HashMap::new();
    // For each header, which version each target has.
    let mut paths: Vec<(&str, Vec<Version<'_>>)> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for (dest, headers) in targets {
        for (rel, data) in headers {
            let data = trim(data);
            *hits.entry((rel, data)).or_insert(0) += 1;
            let i = match index.get(rel.as_str()) {
                Some(&i) => i,
                None => {
                    index.insert(rel, paths.len());
                    paths.push((rel, Vec::new()));
                    paths.len() - 1
                }
            };
            paths[i].1.push((dest, data));
        }
    }

    for (rel, by_dest) in &paths {
        let mut best = by_dest[0].1;
        for &(_, data) in by_dest {
            if hits[&(*rel, data)] >= hits[&(*rel, best)] {
                best = data;
            }
        }
        let is_generic = hits[&(*rel, best)] > 1 && (!everywhere || by_dest.len() == targets.len());
        if is_generic {
            write(&out.join(generic).join(rel), best);
        }
        for &(dest, data) in by_dest {
            if !(is_generic && data == best) {
                write(&out.join(dest).join(rel), data);
            }
        }
    }
}

fn trim(data: &[u8]) -> &[u8] {
    let is_space = |b: &u8| matches!(b, b' ' | b'\r' | b'\n' | b'\t');
    let start = data.iter().position(|b| !is_space(b)).unwrap_or(data.len());
    let end = data
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |i| i + 1);
    &data[start..end]
}

fn write(path: &Path, data: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("failed to create a directory");
    }
    fs::write(path, data).unwrap_or_else(|e| panic!("failed to write {}: {e}", path.display()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(name: &str, headers: &[(&str, &str)]) -> (String, Headers) {
        let mut map = Headers::new();
        for (rel, data) in headers {
            map.insert(rel.to_string(), data.as_bytes().to_vec());
        }
        (name.to_string(), map)
    }

    fn files(dir: &Path) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (rel, data) in headers_under(dir) {
            out.push((rel, String::from_utf8(data).unwrap()));
        }
        out
    }

    #[test]
    fn shared_and_own() {
        let targets = [
            target(
                "a",
                &[
                    ("same.h", "x"),
                    ("own.h", "a"),
                    ("ties.h", "1\n"),
                    ("one.h", "1"),
                ],
            ),
            target("b", &[("same.h", "x\n"), ("own.h", "b"), ("ties.h", "1")]),
            target("c", &[("same.h", "  x"), ("some.h", "c"), ("ties.h", "2")]),
            target("d", &[("same.h", "x"), ("some.h", "c"), ("ties.h", "2")]),
        ];
        let s = |rel: &str, data: &str| (rel.to_string(), data.to_string());

        let out = tempdir();
        dedupe(&targets, out.path(), "generic", false);
        assert_eq!(
            files(out.path()),
            [
                s("a/one.h", "1"),
                s("a/own.h", "a"),
                s("a/ties.h", "1"),
                s("b/own.h", "b"),
                s("b/ties.h", "1"),
                s("generic/same.h", "x"),
                // Only some targets have it, but it is shared, so it is
                // generic, and the others see it too.
                s("generic/some.h", "c"),
                // Zig's choice between versions as many targets have: the
                // last target's.
                s("generic/ties.h", "2"),
            ]
        );

        let out = tempdir();
        dedupe(&targets, out.path(), "generic", true);
        assert_eq!(
            files(out.path()),
            [
                s("a/one.h", "1"),
                s("a/own.h", "a"),
                s("a/ties.h", "1"),
                s("b/own.h", "b"),
                s("b/ties.h", "1"),
                s("c/some.h", "c"),
                s("d/some.h", "c"),
                s("generic/same.h", "x"),
                s("generic/ties.h", "2"),
            ]
        );
    }

    fn tempdir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }
}
