//! A stand-in for `getrandom` 0.4 (patched in by the workspace manifest).
//!
//! Natively it is the operating system's source, through `getrandom` 0.3 (the same functions). In
//! WebAssembly (wasm32-unknown-unknown) the module imports
//! nothing: the page seeds it once with bytes from `crypto.getRandomValues` through the module's
//! `ms_seed` export (crates/marcam-step), and the bytes asked for come from a SplitMix64 stream
//! over that seed. SolidCraft's design reader uses them for hash seeds, zip's temporary names and
//! new object ids, never as secrets. (`getrandom` 0.2, crates/getrandom-shim, reads this one.)

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub use os::{fill, fill_uninit, u32, u64, Error};

/// Seed the stream (WebAssembly; natively nothing to do).
pub fn seed(bytes: &[u8]) {
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    seeded::seed(bytes);
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    let _ = bytes;
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub use seeded::{fill, fill_uninit, u32, u64, Error};

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod seeded {
    use core::fmt;
    use core::mem::MaybeUninit;
    use std::cell::Cell;

    pub type RawOsError = i32;

    /// An error, as getrandom 0.4's (the seeded stream never fails).
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Error(u32);

    impl Error {
        pub const UNSUPPORTED: Error = Error(0);
        pub const ERRNO_NOT_POSITIVE: Error = Error(1);
        pub const UNEXPECTED: Error = Error(2);
        pub fn raw_os_error(self) -> Option<RawOsError> {
            None
        }
        pub const fn new_custom(n: u16) -> Error {
            Error(0x1_0000 + n as u32)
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
    impl From<Error> for std::io::Error {
        fn from(e: Error) -> Self {
            std::io::Error::other(e)
        }
    }

    thread_local! {
        static STATE: Cell<u64> = const { Cell::new(0x9E37_79B9_7F4A_7C15) };
    }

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

    fn next() -> u64 {
        STATE.with(|s| {
            let x = s.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
            s.set(x);
            mix(x)
        })
    }

    /// Fill `dest` with bytes of the seeded stream.
    pub fn fill(dest: &mut [u8]) -> Result<(), Error> {
        for c in dest.chunks_mut(8) {
            let w = next().to_le_bytes();
            c.copy_from_slice(&w[..c.len()]);
        }
        Ok(())
    }

    pub fn fill_uninit(dest: &mut [MaybeUninit<u8>]) -> Result<&mut [u8], Error> {
        for b in dest.iter_mut() {
            b.write(0);
        }
        // SAFETY: every byte was written just above.
        let bytes = unsafe { &mut *(dest as *mut [MaybeUninit<u8>] as *mut [u8]) };
        fill(bytes)?;
        Ok(bytes)
    }

    pub fn u32() -> Result<u32, Error> {
        Ok(next() as u32)
    }

    pub fn u64() -> Result<u64, Error> {
        Ok(next())
    }
}
