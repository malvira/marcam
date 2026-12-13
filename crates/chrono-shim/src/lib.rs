//! A stand-in for `chrono` (patched in by the workspace manifest): the real crate, re-exported;
//! in WebAssembly without its clock (`Utc::now` and local time), which would import the browser's
//! `Date` through wasm-bindgen. See Cargo.toml.

pub use real::*;
