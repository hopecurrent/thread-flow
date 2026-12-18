// SPDX-License-Identifier: LicenseRef-Proprietary
//! This device's local time: how far it stands from UTC at a moment, as the
//! device's own setting reads it (`design/seams/system.md`, "The local
//! time"). The library reads it on each system: the zone database on Unix,
//! the system's own call on Windows (`chrono`'s `Local`).

use chrono::{DateTime, Local, Offset, Utc};
use std::time::SystemTime;

/// How many seconds this device's local time is ahead of UTC at `at`,
/// behind when negative, as the device is set at that moment, summer time
/// counted.
#[must_use]
pub fn local_offset(at: SystemTime) -> i32 {
    let at: DateTime<Utc> = at.into();
    at.with_timezone(&Local).offset().fix().local_minus_utc()
}

#[cfg(test)]
mod tests {
    use super::local_offset;
    use std::time::SystemTime;

    #[test]
    fn the_offset_is_within_a_day() {
        let offset = local_offset(SystemTime::now());
        assert!((-14 * 3600..=14 * 3600).contains(&offset), "{offset}");
    }
}
