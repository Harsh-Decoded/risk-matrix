//! How long somebody stays signed in.

use jiff::{SignedDuration, Timestamp, ToSpan};
use kernel::ist;

const UNUSED_FOR: SignedDuration = SignedDuration::from_mins(60);
/// No exchange trades at this hour, so nobody is signed out in the middle of their work.
const NIGHT_HOUR: i8 = 5;

/// When a session that starts now ends even if it is in use.
pub fn last_end(now: Timestamp) -> Timestamp {
    let today = ist::from_utc(now).date();
    let this_morning = ist::at(today, NIGHT_HOUR, 0);
    if now < this_morning { this_morning } else { ist::at(today.saturating_add(1.day()), NIGHT_HOUR, 0) }
}

/// When it ends if nobody uses it any more.
pub fn ends(used_at: Timestamp, last_end: Timestamp) -> Timestamp {
    last_end.min(used_at + UNUSED_FOR)
}

/// Who used their session last at this moment or before is not signed in any more.
pub fn unused_since(now: Timestamp) -> Timestamp {
    now - UNUSED_FOR
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn s7_a_session_ends_an_hour_after_its_last_use() {
        let morning = ist::at(date(2026, 12, 28), 9, 0);
        let end = last_end(morning);
        assert_eq!(ends(morning, end), ist::at(date(2026, 12, 28), 10, 0));
        let evening = ist::at(date(2026, 12, 28), 23, 30);
        assert_eq!(ends(evening, end), ist::at(date(2026, 12, 29), 0, 30));
    }

    #[test]
    fn s7_a_session_never_lasts_past_five_in_the_morning() {
        let five = ist::at(date(2026, 12, 29), 5, 0);
        assert_eq!(last_end(ist::at(date(2026, 12, 28), 9, 0)), five);
        assert_eq!(last_end(ist::at(date(2026, 12, 29), 4, 59)), five);
        assert_eq!(last_end(five), ist::at(date(2026, 12, 30), 5, 0));
        assert_eq!(ends(ist::at(date(2026, 12, 29), 4, 30), five), five);
    }
}
