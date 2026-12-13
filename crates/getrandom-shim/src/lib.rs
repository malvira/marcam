//! A stand-in for `getrandom` 0.2 (patched in by the workspace manifest).
//!
//! It asks `getrandom` 0.4, which the workspace patches too (crates/getrandom04-shim): natively
//! the operating system's source; in WebAssembly (wasm32-unknown-unknown) a stream the page seeds
//! from `crypto.getRandomValues` (the module's `ms_seed`), so the module imports nothing.
//! SolidCraft's document crate uses it only to make new object ids unique; never as secrets.

use core::fmt;
use core::num::NonZeroU32;

/// An error, as getrandom 0.2's.
#[derive(Copy, Clone, Eq, PartialEq)]
pub struct Error(NonZeroU32);

impl Error {
    pub const UNSUPPORTED: Error = Error(match NonZeroU32::new(0x1_0000) {
        Some(n) => n,
        None => unreachable!(),
    });
    pub const CUSTOM_START: u32 = (1 << 31) + (1 << 30);
    pub const INTERNAL_START: u32 = 1 << 31;
    pub fn code(self) -> NonZeroU32 {
        self.0
    }
    pub fn raw_os_error(self) -> Option<i32> {
        None
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "getrandom error {}", self.0)
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "getrandom error {}", self.0)
    }
}
impl std::error::Error for Error {}

impl From<NonZeroU32> for Error {
    fn from(code: NonZeroU32) -> Self {
        Error(code)
    }
}

/// Fill `dest` with random bytes.
pub fn getrandom(dest: &mut [u8]) -> Result<(), Error> {
    next::fill(dest).map_err(|_| Error::UNSUPPORTED)
}

/// Seed the stream (WebAssembly; natively nothing to do).
pub fn seed(bytes: &[u8]) {
    next::seed(bytes);
}
