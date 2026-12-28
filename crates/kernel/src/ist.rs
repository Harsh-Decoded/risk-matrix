//! India time. Containers run on UTC, so every date and clock time a user or an exchange means goes through here.

use jiff::civil::{Date, DateTime};
use jiff::tz::{Offset, TimeZone};
use jiff::{Timestamp, ZonedDateTime};

/// India has one offset and no daylight saving, so no time-zone database is needed.
fn india() -> TimeZone {
    Offset::from_seconds(5 * 3600 + 1800).expect("within a day").to_time_zone()
}

pub fn now() -> ZonedDateTime {
    from_utc(Timestamp::now())
}

pub fn from_utc(at: Timestamp) -> ZonedDateTime {
    at.to_zoned_datetime(india())
}

/// The moment at which clocks in India show this time on this day.
pub fn at(date: Date, hour: i8, minute: i8) -> Timestamp {
    to_utc(date.at(hour, minute, 0, 0))
}

/// The same for a date and a time in one.
pub fn to_utc(there: DateTime) -> Timestamp {
    there.to_zoned_datetime(india()).expect("India's clocks never jump").timestamp()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn a_quarter_past_nine_in_india_is_a_quarter_to_four_in_utc() {
        assert_eq!(at(date(2026, 12, 29), 9, 15).to_string(), "2026-12-29T03:45:00Z");
    }

    #[test]
    fn a_late_utc_evening_is_the_next_day_in_india() {
        let at = Timestamp::from_second(1_798_484_400).unwrap();
        assert_eq!(at.to_string(), "2026-12-28T19:00:00Z");
        assert_eq!(from_utc(at).strftime("%Y-%m-%dT%H:%M:%S%.3f%:z").to_string(), "2026-12-29T00:30:00.000+05:30");
    }
}
