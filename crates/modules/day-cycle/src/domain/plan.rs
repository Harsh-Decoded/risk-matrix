//! When the program does what, without anybody asking.

use std::collections::BTreeSet;

use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use kernel::{Segment, ist};
use reference::Calendar;

/// A file that is still being written keeps changing.
const SETTLED_AFTER: SignedDuration = SignedDuration::from_secs(10);

/// After a fault, such as a database that is away.
pub const TRY_AGAIN_AFTER: SignedDuration = SignedDuration::from_secs(60);

/// Whether it is this long since `last`. It is too when that is still to come, because the clock was ahead then and nobody
/// would wait until it is that late again.
pub fn is_over(last: Timestamp, wait: SignedDuration, now: Timestamp) -> bool {
    now < last || now.duration_since(last) >= wait
}

/// Old rows are deleted while nobody trades and nobody waits for a load.
const CLEAN_UP_HOURS: std::ops::Range<i8> = 1..6;

/// The days whose files are of use at `now`, the earlier first: today while any segment trades on it, and for every
/// segment whose day is over its next one.
pub fn days_to_load(calendar: &Calendar, now: Timestamp) -> Vec<Date> {
    let today = ist::from_utc(now).date();
    let mut days = BTreeSet::new();
    for segment in Segment::ALL {
        let hours = calendar.hours(segment, today);
        if hours.is_some() {
            days.insert(today);
        }
        if hours.is_none_or(|h| h.close <= now) {
            days.insert(calendar.next_trading_day(segment, today));
        }
    }
    days.into_iter().collect()
}

/// The trading days that have ended and whose files can still be corrected, the earlier first.
pub fn days_to_look_back(calendar: &Calendar, now: Timestamp) -> Vec<Date> {
    let today = ist::from_utc(now).date();
    let of = |segment| calendar.still_corrected(segment, today);
    Segment::ALL.into_iter().flat_map(of).collect::<BTreeSet<_>>().into_iter().collect()
}

pub fn is_time_to_clean_up(now: Timestamp) -> bool {
    CLEAN_UP_HOURS.contains(&ist::from_utc(now).hour())
}

/// Something that is looked at again and again, and counts once it has stopped changing.
#[derive(Debug)]
pub struct Settling<T> {
    seen: Option<(T, Timestamp)>,
}

impl<T> Default for Settling<T> {
    fn default() -> Self {
        Self { seen: None }
    }
}

impl<T: PartialEq> Settling<T> {
    /// What is there now, or `None` while it has not been the same for long enough.
    pub fn look(&mut self, now: Timestamp, found: T) -> Option<&T> {
        match &self.seen {
            // since a time that is still to come, it has not been the same for any time that counts
            Some((before, since)) if *before == found && *since <= now => {}
            _ => self.seen = Some((found, now)),
        }
        let (found, since) = self.seen.as_ref()?;
        (now.duration_since(*since) >= SETTLED_AFTER).then_some(found)
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reference::{Closure, Holiday};

    use super::*;

    const TUESDAY: Date = date(2026, 12, 29);
    const WEDNESDAY: Date = date(2026, 12, 30);
    const THURSDAY: Date = date(2026, 12, 31);

    #[test]
    fn r1_today_is_loaded_and_from_the_first_close_on_the_next_day_too() {
        let calendar = Calendar::default();
        assert_eq!(days_to_load(&calendar, ist::at(TUESDAY, 0, 5)), [TUESDAY]);
        assert_eq!(days_to_load(&calendar, ist::at(TUESDAY, 15, 29)), [TUESDAY]);
        assert_eq!(days_to_load(&calendar, ist::at(TUESDAY, 15, 30)), [TUESDAY, WEDNESDAY]);
        assert_eq!(days_to_load(&calendar, ist::at(date(2026, 12, 27), 12, 0)), [date(2026, 12, 28)], "a Sunday");
    }

    #[test]
    fn r1_a_segment_with_a_holiday_gets_its_own_next_day() {
        let holiday = |segment| Holiday { segment, date: WEDNESDAY, closure: Closure::Full, occasion: "x".into() };
        let calendar = Calendar::new([Segment::NseCash, Segment::NseFo].map(holiday));
        assert_eq!(days_to_load(&calendar, ist::at(TUESDAY, 15, 45)), [TUESDAY, WEDNESDAY, THURSDAY]);
        assert_eq!(days_to_load(&calendar, ist::at(WEDNESDAY, 10, 0)), [WEDNESDAY, THURSDAY], "MCX trades on it");
    }

    #[test]
    fn r12_the_files_of_the_last_three_trading_days_of_every_segment_are_looked_at() {
        let friday = date(2026, 12, 25);
        let holiday = |segment| Holiday { segment, date: friday, closure: Closure::Full, occasion: "x".into() };
        let calendar = Calendar::new([Segment::NseCash, Segment::NseFo].map(holiday));
        let monday = date(2026, 12, 28);
        let expected = [date(2026, 12, 24), friday, monday, TUESDAY];
        assert_eq!(days_to_look_back(&calendar, ist::at(WEDNESDAY, 10, 0)), expected, "MCX traded on Friday");
        assert_eq!(days_to_look_back(&Calendar::default(), ist::at(date(2026, 12, 27), 10, 0)).len(), 3, "a Sunday");
    }

    #[test]
    fn r2_a_file_counts_ten_seconds_after_its_last_change() {
        let at = |second| ist::at(TUESDAY, 8, 0) + SignedDuration::from_secs(second);
        let mut settling = Settling::default();
        assert_eq!(settling.look(at(0), 1), None);
        assert_eq!(settling.look(at(9), 1), None);
        assert_eq!(settling.look(at(10), 1), Some(&1));
        assert_eq!(settling.look(at(11), 2), None);
        assert_eq!(settling.look(at(20), 2), None);
        assert_eq!(settling.look(at(21), 2), Some(&2));
    }

    #[test]
    fn r28_the_clean_up_waits_for_the_night() {
        for (hour, expected) in [(0, false), (1, true), (5, true), (6, false), (12, false)] {
            assert_eq!(is_time_to_clean_up(ist::at(TUESDAY, hour, 0)), expected, "{hour}");
        }
    }
}
