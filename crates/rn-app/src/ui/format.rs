//! Sizes and times the way Explorer shows them.

use std::time::SystemTime;

use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

/// Kilobytes, rounded up and grouped in threes.
pub(super) fn size_text(bytes: u64) -> String {
    let digits = bytes.div_ceil(1024).to_string();
    let mut grouped = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("{grouped} KB")
}

fn local(time: Timestamp, pattern: &str) -> Option<String> {
    let local = ZonedDateTime::new(time, TimeZone::system());
    jiff::fmt::strtime::format(pattern, &local).ok()
}

/// A file time, to the minute.
pub(super) fn file_time(time: Option<SystemTime>) -> String {
    time.and_then(|t| Timestamp::try_from(t).ok())
        .and_then(|t| local(t, "%Y-%m-%d %H:%M"))
        .unwrap_or_default()
}

/// The way dates are written in names.
pub(super) fn today() -> String {
    local(Timestamp::now(), "%Y%m%d").unwrap_or_default()
}

/// When a batch ran, to the second.
pub(super) fn batch_time(created_ms: u64) -> String {
    i64::try_from(created_ms)
        .ok()
        .and_then(|ms| Timestamp::from_millisecond(ms).ok())
        .and_then(|t| local(t, "%Y-%m-%d %H:%M:%S"))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_round_up_and_group() {
        assert_eq!(size_text(0), "0 KB");
        assert_eq!(size_text(1), "1 KB");
        assert_eq!(size_text(1024), "1 KB");
        assert_eq!(size_text(1025), "2 KB");
        assert_eq!(size_text(1024 * 1234), "1,234 KB");
        assert_eq!(size_text(1024 * 1_234_567), "1,234,567 KB");
    }
}
