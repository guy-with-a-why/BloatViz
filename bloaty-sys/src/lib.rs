//! # Bloaty McBloatface, now available from Rust!
//!
//! This crate provides low-level bindings to
//! [Bloaty McBloatface](https://github.com/google/bloaty), allowing you to see
//! the size taken up by symbols in binaries.
//!
//! Rather than using [`std::process::Command`] to spawn a child process, this
//! crate statically links the Bloaty library, meaning that users do not need
//! to have Bloaty installed on their system for this to work.
//!
//! Due to technical limitations (Rust <-> C++ binding are _hard_), we only
//! provide a wrapper around `int main(..)` from Bloaty, and capture the output[^1].
//! This means that input binaries must exist on the filesystem, and the behaviour
//! of Bloaty cannot be configured beyond what can be done from its CLI.
//!
//! [^1]: There are some locations within Bloaty's source that write directly to
//! stdout/stderr: notably, Bloaty emits errors directly to stderr if it cannot
//! read the input file\[s\], or on early-exiting arguments (i.e. `--help`, `--version`
//! and `--list-sources`).

mod args;
mod error;
mod ffi;

pub use args::*;
pub use error::*;
