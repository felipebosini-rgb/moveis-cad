//! The clock, everywhere the engine runs. On a computer it is the standard library's. In a browser tab
//! (WebAssembly, the /try page) the standard clock isn't there (asking it stops the engine), so the page lends its
//! own: `performance.now()` for timing and `Date.now()` for the date, imported from the "sketchcraft" module.

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub use std::time::Instant;

/// Now, as a date (for stamps and "saved a minute ago").
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub fn system_now() -> std::time::SystemTime {
    std::time::SystemTime::now()
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod web {
    use std::ops::{Add, AddAssign, Sub, SubAssign};
    use std::time::Duration;

    #[link(wasm_import_module = "sketchcraft")]
    extern "C" {
        /// milliseconds since the page started (performance.now())
        fn now_ms() -> f64;
        /// milliseconds since 1970 (Date.now())
        fn epoch_ms() -> f64;
    }

    /// A moment, for measuring how long something takes (like `std::time::Instant`).
    #[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
    pub struct Instant(f64);

    impl Eq for Instant {}
    impl Ord for Instant {
        fn cmp(&self, other: &Self) -> std::cmp::Ordering {
            self.0.total_cmp(&other.0)
        }
    }
    impl std::hash::Hash for Instant {
        fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
            self.0.to_bits().hash(h)
        }
    }

    impl Instant {
        pub fn now() -> Instant {
            // SAFETY: a plain number from the page, no memory shared
            Instant(unsafe { now_ms() })
        }
        pub fn duration_since(&self, earlier: Instant) -> Duration {
            self.saturating_duration_since(earlier)
        }
        pub fn saturating_duration_since(&self, earlier: Instant) -> Duration {
            Duration::from_secs_f64(((self.0 - earlier.0) / 1000.0).max(0.0))
        }
        pub fn checked_duration_since(&self, earlier: Instant) -> Option<Duration> {
            (self.0 >= earlier.0).then(|| self.saturating_duration_since(earlier))
        }
        pub fn elapsed(&self) -> Duration {
            Instant::now().saturating_duration_since(*self)
        }
        pub fn checked_add(&self, d: Duration) -> Option<Instant> {
            Some(Instant(self.0 + d.as_secs_f64() * 1000.0))
        }
        pub fn checked_sub(&self, d: Duration) -> Option<Instant> {
            Some(Instant(self.0 - d.as_secs_f64() * 1000.0))
        }
    }
    impl Add<Duration> for Instant {
        type Output = Instant;
        fn add(self, d: Duration) -> Instant {
            Instant(self.0 + d.as_secs_f64() * 1000.0)
        }
    }
    impl AddAssign<Duration> for Instant {
        fn add_assign(&mut self, d: Duration) {
            *self = *self + d;
        }
    }
    impl Sub<Duration> for Instant {
        type Output = Instant;
        fn sub(self, d: Duration) -> Instant {
            Instant(self.0 - d.as_secs_f64() * 1000.0)
        }
    }
    impl SubAssign<Duration> for Instant {
        fn sub_assign(&mut self, d: Duration) {
            *self = *self - d;
        }
    }
    impl Sub<Instant> for Instant {
        type Output = Duration;
        fn sub(self, o: Instant) -> Duration {
            self.saturating_duration_since(o)
        }
    }

    pub fn system_now() -> std::time::SystemTime {
        // SAFETY: as above
        std::time::UNIX_EPOCH + Duration::from_secs_f64(unsafe { epoch_ms() }.max(0.0) / 1000.0)
    }
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub use web::{system_now, Instant};
