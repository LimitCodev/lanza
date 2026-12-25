//! When a package was installed and when a file last changed.

use crate::sys::prelude::*;
use crate::sys::{
    fs::{self, Metadata},
    os::unix::fs::MetadataExt as _,
    path::Path,
};

/// Seconds and nanoseconds.
pub type Time = (i64, i64);
/// The longest an installation is taken to last, in seconds; the files of one that took longer are read.
const LONGEST: i64 = 600;
/// When a package was installed: from its first file to its last.
#[derive(Clone, Copy, Debug)]
pub struct Installed {
    from: Time,
    to: Time,
}

impl Installed {
    /// One that began at `from` and ended at `to`. `None` when that is too long: its record was touched since.
    pub fn new(from: Time, to: Time) -> Option<Self> {
        (from <= to && to.0 - from.0 <= LONGEST).then_some(Installed { from, to })
    }

    /// One of which only the end is known, for package managers that write their record right after the last file. What came
    /// into place before that is read; the less, the shorter this is, and the fewer files prepared before pass for its own.
    pub fn just_before(to: Time, secs: i64) -> Self {
        Installed { from: (to.0 - secs, to.1), to }
    }

    /// Whether it began after the last change of a file.
    pub fn after(&self, m: &Metadata) -> bool {
        changed(m) < self.from
    }

    /// Whether the last change of a file was its installation. One that someone writes to gets both times at once, and so
    /// does every one on a file system without ctime; one that a package brings has the mtime of its making.
    pub fn vouches_for(&self, m: &Metadata) -> bool {
        let c = changed(m);
        (self.from..=self.to).contains(&c) && c != (m.mtime(), m.mtime_nsec())
    }
}

/// When a package manager wrote its record `p`: `None` when a copy put it there, which leaves it an older mtime.
pub fn written(p: &Path) -> Option<Time> {
    let m = fs::symlink_metadata(p).ok()?;
    (m.ctime().abs_diff(m.mtime()) <= 2).then_some(changed(&m))
}

pub fn changed(m: &Metadata) -> Time {
    (m.ctime(), m.ctime_nsec())
}

/// `2026-12-25T13:04:59Z`.
pub fn date(t: i64) -> String {
    let (days, s) = (t.div_euclid(86400), t.rem_euclid(86400));
    // Days from 1 March of year 0, in eras of 400 years: leap days come last.
    let z = days + 719_468;
    let (era, d) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let y = (d - d / 1460 + d / 36524 - d / 146_096) / 365;
    let d = d - (365 * y + y / 4 - y / 100);
    let m = (5 * d + 2) / 153;
    let (day, month) = (d - (153 * m + 2) / 5 + 1, if m < 10 { m + 3 } else { m - 9 });
    let year = y + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}
