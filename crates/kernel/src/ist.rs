//! India time. Containers run on UTC, so every date and clock time a user or an exchange means goes through here.

use chrono::{DateTime, FixedOffset, Utc};

/// India has one offset and no daylight saving, so no time-zone database is needed.
pub const IST: FixedOffset = match FixedOffset::east_opt(5 * 3600 + 1800) {
    Some(offset) => offset,
    None => panic!("a valid offset"),
};

pub fn now() -> DateTime<FixedOffset> {
    from_utc(Utc::now())
}

pub fn from_utc(at: DateTime<Utc>) -> DateTime<FixedOffset> {
    at.with_timezone(&IST)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_utc_evening_is_the_next_day_in_india() {
        let at = DateTime::from_timestamp(1_798_484_400, 0).unwrap();
        assert_eq!(at.to_rfc3339(), "2026-12-28T19:00:00+00:00");
        assert_eq!(from_utc(at).to_rfc3339(), "2026-12-29T00:30:00+05:30");
    }
}
