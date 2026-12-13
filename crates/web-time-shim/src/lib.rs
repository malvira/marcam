//! A stand-in for the `web-time` crate (patched in by the workspace manifest).
//!
//! Natively it is `std::time`. In WebAssembly (wasm32-unknown-unknown, where `std::time::Instant`
//! panics) the clock stands still: `Instant::now()` is always the same instant, so every
//! duration measured is zero. SolidCraft's kernel only uses it to time itself for its profiler,
//! which the STEP import never reads; in exchange the module imports nothing from JavaScript.
//! `SystemTime::now()` there is the time the page gave last (`set_now`, from the module's
//! `ms_seed`), else 1970-01-01: SolidCraft's design reader (through `pgp`) reads the wall clock
//! only to date signatures.

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub use std::time::{Duration, Instant, SystemTime, SystemTimeError, UNIX_EPOCH};

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod still {
    use std::ops::{Add, AddAssign, Sub, SubAssign};
    pub use std::time::Duration;
    pub(crate) use super::wall::NOW_MS;
    pub use super::wall::{SystemTime, SystemTimeError, UNIX_EPOCH};

    /// An instant of a clock that stands still (see the crate's documentation).
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct Instant(Duration);

    impl Instant {
        pub fn now() -> Instant {
            Instant(Duration::ZERO)
        }
        pub fn elapsed(&self) -> Duration {
            Instant::now().saturating_duration_since(*self)
        }
        pub fn duration_since(&self, earlier: Instant) -> Duration {
            self.saturating_duration_since(earlier)
        }
        pub fn checked_duration_since(&self, earlier: Instant) -> Option<Duration> {
            self.0.checked_sub(earlier.0)
        }
        pub fn saturating_duration_since(&self, earlier: Instant) -> Duration {
            self.0.saturating_sub(earlier.0)
        }
        pub fn checked_add(&self, d: Duration) -> Option<Instant> {
            self.0.checked_add(d).map(Instant)
        }
        pub fn checked_sub(&self, d: Duration) -> Option<Instant> {
            self.0.checked_sub(d).map(Instant)
        }
    }
    impl Add<Duration> for Instant {
        type Output = Instant;
        fn add(self, d: Duration) -> Instant {
            Instant(self.0 + d)
        }
    }
    impl AddAssign<Duration> for Instant {
        fn add_assign(&mut self, d: Duration) {
            self.0 += d;
        }
    }
    impl Sub<Duration> for Instant {
        type Output = Instant;
        fn sub(self, d: Duration) -> Instant {
            Instant(self.0.saturating_sub(d))
        }
    }
    impl SubAssign<Duration> for Instant {
        fn sub_assign(&mut self, d: Duration) {
            self.0 = self.0.saturating_sub(d);
        }
    }
    impl Sub<Instant> for Instant {
        type Output = Duration;
        fn sub(self, other: Instant) -> Duration {
            self.saturating_duration_since(other)
        }
    }
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub use still::{Duration, Instant, SystemTime, SystemTimeError, UNIX_EPOCH};

/// Set the wall clock `SystemTime::now()` reads, in milliseconds since 1970 (WebAssembly only;
/// natively the operating system's clock is used and this does nothing).
#[allow(unused_variables)]
pub fn set_now(ms: u64) {
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    still::NOW_MS.store(ms, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod wall {
    use std::ops::{Add, AddAssign, Sub, SubAssign};
    use std::time::Duration;

    pub(crate) static NOW_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    /// A wall-clock time: how long after 1970-01-01 (see the crate's documentation).
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct SystemTime(Duration);

    pub const UNIX_EPOCH: SystemTime = SystemTime(Duration::ZERO);

    /// How far a later time was past the one asked about.
    #[derive(Clone, Debug)]
    pub struct SystemTimeError(Duration);

    impl SystemTimeError {
        pub fn duration(&self) -> Duration {
            self.0
        }
    }
    impl std::fmt::Display for SystemTimeError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "second time provided was later than self")
        }
    }
    impl std::error::Error for SystemTimeError {}

    impl SystemTime {
        pub const UNIX_EPOCH: SystemTime = UNIX_EPOCH;
        pub fn now() -> SystemTime {
            SystemTime(Duration::from_millis(
                NOW_MS.load(std::sync::atomic::Ordering::Relaxed),
            ))
        }
        pub fn duration_since(&self, earlier: SystemTime) -> Result<Duration, SystemTimeError> {
            self.0
                .checked_sub(earlier.0)
                .ok_or_else(|| SystemTimeError(earlier.0 - self.0))
        }
        pub fn elapsed(&self) -> Result<Duration, SystemTimeError> {
            SystemTime::now().duration_since(*self)
        }
        pub fn checked_add(&self, d: Duration) -> Option<SystemTime> {
            self.0.checked_add(d).map(SystemTime)
        }
        pub fn checked_sub(&self, d: Duration) -> Option<SystemTime> {
            self.0.checked_sub(d).map(SystemTime)
        }
    }
    impl Add<Duration> for SystemTime {
        type Output = SystemTime;
        fn add(self, d: Duration) -> SystemTime {
            SystemTime(self.0 + d)
        }
    }
    impl AddAssign<Duration> for SystemTime {
        fn add_assign(&mut self, d: Duration) {
            self.0 += d;
        }
    }
    impl Sub<Duration> for SystemTime {
        type Output = SystemTime;
        fn sub(self, d: Duration) -> SystemTime {
            SystemTime(self.0.saturating_sub(d))
        }
    }
    impl SubAssign<Duration> for SystemTime {
        fn sub_assign(&mut self, d: Duration) {
            self.0 = self.0.saturating_sub(d);
        }
    }
}
