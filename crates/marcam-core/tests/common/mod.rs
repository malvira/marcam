//! What the test binaries share (`tests/<binary>/main.rs` each take this file in as `common`).
#![allow(dead_code)]

use std::path::PathBuf;

/// The repository's root (the examples and `tests/fixtures` are read from it).
pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
