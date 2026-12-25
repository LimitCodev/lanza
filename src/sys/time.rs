//! The two clocks: of the day, and the one that only goes forward.

use super::call::clock;
pub use core::time::Duration;

/// Nanoseconds since 1970, or before it: a file's time can be anything.
#[derive(Clone, Copy)]
pub struct SystemTime(i128);

pub const UNIX_EPOCH: SystemTime = SystemTime(0);

/// The other time was later.
#[derive(Debug)]
pub struct SystemTimeError(());

impl SystemTime {
    pub(super) fn new(secs: i64, nanos: u32) -> Self {
        SystemTime(i128::from(secs) * 1_000_000_000 + i128::from(nanos))
    }

    pub fn now() -> Self {
        SystemTime(clock(0).as_nanos() as i128)
    }

    pub fn duration_since(&self, t: SystemTime) -> Result<Duration, SystemTimeError> {
        let n = u128::try_from(self.0 - t.0).map_err(|_| SystemTimeError(()))?;
        Ok(Duration::new((n / 1_000_000_000) as u64, (n % 1_000_000_000) as u32))
    }

    pub fn elapsed(&self) -> Result<Duration, SystemTimeError> {
        Self::now().duration_since(*self)
    }
}

pub struct Instant(Duration);

impl Instant {
    pub fn now() -> Self {
        Instant(clock(1))
    }

    pub fn elapsed(&self) -> Duration {
        clock(1).saturating_sub(self.0)
    }
}
