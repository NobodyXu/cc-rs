# cc-libc-headers

libc headers that let a plain Clang cross compile C code without a sysroot
for the target, the way `zig cc` does: for Linux (musl and glibc), WASI and
`*-windows-gnu` (mingw-w64). [`cc`](https://docs.rs/cc) uses them
with its `bundled-libc-headers` feature; other build tools can use this crate
directly:

```rust
// In a build script, from Cargo's `TARGET` and `CARGO_CFG_TARGET_*`.
if let Some(mut headers) = cc_libc_headers::Headers::find(&target, &arch, &os, &env, &abi) {
    headers.set_glibc_minor(28); // Only matters for glibc targets.
    clang_args.extend(headers.clang_args());
}
```

That is for Clang when cross compiling. With GCC, or when compiling for the
host, `Headers::compiler_args` also needs a `Command` that runs the compiler,
to list its include directories with `-E -v`.

This crate reads no environment variables and prints nothing for Cargo: the
caller describes the target and the compiler, passes the glibc release and
the `Command`, with the environment it runs the compiler with, and decides
when to use the headers. The paths point into the header crates' source, so they are only
valid while building, in build scripts. The headers are in one crate per
libc, which the features `glibc`, `musl`, `wasi` and `mingw` (all on by
default) bring in:

| Crate | Headers | Version | From | Targets | Size |
|---|---|---|---|---|---|
| [`cc-libc-headers-linux`](linux) | Linux UAPI | 6.17 | Linux | the two below | 8.0 MB |
| [`cc-libc-headers-musl`](musl) | musl | 1.2.5 | musl | `*-linux-musl*` | 1.1 MB |
| [`cc-libc-headers-glibc`](glibc) | glibc | 2.42, and older releases through `__GLIBC_MINOR__` | Zig | `*-linux-gnu*` | 3.2 MB |
| [`cc-libc-headers-wasi`](wasi) | wasi-libc | wasi-sdk 34 | wasi-libc | `wasm32-wasip1`, `wasm32-wasip1-threads`, `wasm32-wasip2`, `wasm32-wasip3` | 0.6 MB |
| [`cc-libc-headers-mingw`](mingw) | mingw-w64, with the Windows API | 14.0.0, for `msvcrt.dll` or the UCRT through `__MSVCRT_VERSION__` | mingw-w64 | `*-windows-gnu`, `*-windows-gnullvm` | 32 MB |
| [`cc-libc-headers-mingw-idl`](mingw-idl) | mingw-w64's headers generated from IDL, such as `objidl.h`, `d3d11.h` and `windows.*.h` | the same | mingw-w64 | the one above | 53 MB |

mingw-w64's headers are split in two, to keep each crate well under
crates.io's 10 MiB limit for a packaged crate, and `cc-libc-headers-mingw`
depends on `cc-libc-headers-mingw-idl` and returns its directory too, the way
the musl and glibc crates do with the Linux one.

Each of them also has `include_dirs`, for the directories a target uses,
and `source`, for where its headers come from.

The headers are laid out the way Zig's `lib/libc/include` is: the headers
that several targets share are kept once, in the family's `generic-*` or
`any-*` directory. The glibc headers are Zig's, which hide each symbol behind
the glibc release that added it.

## Updating

Every week, the `Update bundled libc headers` workflow runs
`cargo run -p gen-libc-headers -- --latest`, which takes the newest release of musl, Linux,
wasi-libc and mingw-w64 and Zig's development branch for glibc, and opens a pull request if
any header changed. Before merging it, check that Rust links the same musl
and wasi-sdk releases.

By hand:

```sh
cargo run -p gen-libc-headers                      # again from the commits in SOURCES.txt
cargo run -p gen-libc-headers -- --latest          # from the newest releases
cargo run -p gen-libc-headers -- --ref musl=v1.2.6 # from another release
```

It fetches each source with git, generates the headers of every target with
the source's own build (which needs `make`, a host C compiler, `cmake`,
`ninja` and a Clang that can target WebAssembly), keeps one copy of the
shared ones, and writes each crate's `include/`, `LICENSES/` and
`SOURCES.txt`. `--only` limits it to some of the crates.

## License

Each crate's headers keep their libc's license, in its `LICENSES/`:

- Linux UAPI: GPL-2.0 WITH Linux-syscall-note.
- musl: MIT.
- glibc: LGPL-2.1-or-later, with some files under other permissive licenses.
- wasi-libc: Apache-2.0 WITH LLVM-exception, Apache-2.0 or MIT.
- mingw-w64: ZPL-2.1, with some files in the public domain or under LGPL or
  BSD licenses, as they say.

The code in each crate's `src`, and this crate, is MIT OR Apache-2.0, like
`cc`.
