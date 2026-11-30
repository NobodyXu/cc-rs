//! glibc's headers, copied from Zig. Building glibc's headers needs a cross
//! compiler for every architecture, and Zig's copies carry its patches that
//! hide each symbol behind the glibc release that added it
//! (`__GLIBC_MINOR__`), which `cc` relies on.

use std::path::Path;

use crate::{copy, copy_dir, Out};

pub(crate) fn generate(src: &Path, out: &Out) {
    let include = src.join("lib/libc/include");
    for name in crate::names_in(&include) {
        if name == "generic-glibc" || name.ends_with("-linux-gnu") {
            copy_dir(&include.join(&name), &out.include.join(&name));
        }
    }
    copy(
        &src.join("lib/libc/glibc/LICENSES"),
        &out.licenses.join("LICENSES"),
    );
}
