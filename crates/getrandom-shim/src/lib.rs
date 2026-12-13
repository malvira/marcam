//! A stand-in for `getrandom` 0.2 (patched in by the workspace manifest).
//!
//! Natively it is the operating system's source (`getrandom` 0.4). In WebAssembly
//! (wasm32-unknown-unknown) the module imports nothing: the page seeds it once with bytes from
//! `crypto.getRandomValues` through the module's `ms_seed` export (crates/marcam-step), and the
//! bytes asked for come from a SplitMix64 stream over that seed. SolidCraft's document crate uses
//! them only to make new object ids unique; they are never used as secrets.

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
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub fn getrandom(dest: &mut [u8]) -> Result<(), Error> {
    os::fill(dest).map_err(|_| Error::UNSUPPORTED)
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod seeded {
    use std::cell::Cell;
    thread_local! {
        static STATE: Cell<u64> = const { Cell::new(0x9E37_79B9_7F4A_7C15) };
    }
    /// Mix `bytes` into the stream (the page's `crypto.getRandomValues`).
    pub fn seed(bytes: &[u8]) {
        STATE.with(|s| {
            let mut x = s.get();
            for c in bytes.chunks(8) {
                let mut w = [0u8; 8];
                w[..c.len()].copy_from_slice(c);
                x = mix(x ^ u64::from_le_bytes(w));
            }
            s.set(x);
        });
    }
    fn mix(mut z: u64) -> u64 {
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn fill(dest: &mut [u8]) {
        STATE.with(|s| {
            for c in dest.chunks_mut(8) {
                let x = s.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
                s.set(x);
                let w = mix(x).to_le_bytes();
                c.copy_from_slice(&w[..c.len()]);
            }
        });
    }
}

/// Fill `dest` with bytes of the seeded stream (see the crate's documentation).
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub fn getrandom(dest: &mut [u8]) -> Result<(), Error> {
    seeded::fill(dest);
    Ok(())
}

/// Seed the stream (WebAssembly; natively nothing to do).
pub fn seed(bytes: &[u8]) {
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    seeded::seed(bytes);
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    let _ = bytes;
}
