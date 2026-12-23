//! UTC timestamps from `std::time`, without a date crate.

use std::time::{SystemTime, UNIX_EPOCH};

/// `2026-12-22T10:11:12.345Z`
pub(crate) fn timestamp(at: SystemTime) -> String {
    let (y, mo, d, h, mi, s, ms) = split(at);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{ms:03}Z")
}

/// `20261222T101112345Z`, safe in file names and sorting by time.
pub(crate) fn file_stamp(at: SystemTime) -> String {
    let (y, mo, d, h, mi, s, ms) = split(at);
    format!("{y:04}{mo:02}{d:02}T{h:02}{mi:02}{s:02}{ms:03}Z")
}

/// Times before 1970 are clamped to 1970.
fn split(at: SystemTime) -> (u64, u64, u64, u64, u64, u64, u32) {
    let since = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = since.as_secs();
    let (y, mo, d) = civil_from_days(secs / 86_400);
    let rest = secs % 86_400;
    (
        y,
        mo,
        d,
        rest / 3600,
        rest / 60 % 60,
        rest % 60,
        since.subsec_millis(),
    )
}

/// Days since 1970-01-01 to (year, month, day) in the Gregorian calendar.
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    // Count from 0000-03-01 so that the leap day ends each cycle.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(secs: u64, ms: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(secs * 1000 + ms)
    }

    #[test]
    fn formats_known_instants() {
        assert_eq!(timestamp(at(0, 0)), "1970-01-01T00:00:00.000Z");
        assert_eq!(timestamp(at(951_782_400, 7)), "2000-02-29T00:00:00.007Z");
        assert_eq!(
            timestamp(at(1_735_689_599, 999)),
            "2024-12-31T23:59:59.999Z"
        );
        assert_eq!(timestamp(at(4_107_542_400, 0)), "2100-03-01T00:00:00.000Z");
    }

    #[test]
    fn file_stamp_is_compact() {
        assert_eq!(file_stamp(at(1_735_689_599, 5)), "20241231T235959005Z");
    }
}
