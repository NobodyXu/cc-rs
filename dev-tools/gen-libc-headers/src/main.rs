//! See the crate's documentation.

#![allow(missing_docs)]

use clap::Parser as _;

fn main() {
    gen_libc_headers::run(&gen_libc_headers::Args::parse());
}
