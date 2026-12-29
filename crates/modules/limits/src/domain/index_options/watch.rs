//! The exchanges look at positions at random moments. Who is over a limit then is looked at again 15 minutes later, and
//! being over both times is a breach. Nobody is told the moments, so every minute can be the first or the second look.

use jiff::Timestamp;

/// Between the two looks.
const MINUTES: i64 = 15;

/// Where a position stands against one limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Within,
    /// Over it. Still over at `until`, it can count as a breach.
    Over {
        since: Timestamp,
        until: Timestamp,
    },
    /// Over it, and both looks can have seen that since this moment.
    LikelyBreach {
        since: Timestamp,
    },
    /// Within it again. Until `until` a look can still be the second one.
    Back {
        until: Timestamp,
        breach: Option<Timestamp>,
    },
}

impl State {
    /// From `last_look` to `end` being over once is enough, so nobody has longer than that.
    pub fn before_the_last_look(self, last_look: Timestamp, end: Timestamp) -> Self {
        match self {
            Self::Over { since, until } => Self::Over { since, until: until.min(last_look) },
            Self::Back { until, breach } if until >= last_look => Self::Back { until: end, breach },
            other => other,
        }
    }
}

/// In which of the last minutes a position was over a limit.
#[derive(Debug, Clone, Copy, Default)]
pub struct Window {
    /// The lowest bit is for `minute`, the next one for the minute before it, and so on.
    over: u16,
    /// Counted from 1970.
    minute: i64,
    is_over: bool,
    /// The minute from which both looks can have seen it.
    breach: Option<i64>,
}

impl Window {
    /// Takes in how it is now. Without a second look, being over once is enough.
    pub fn see(&mut self, now: Timestamp, is_over: bool, has_second_look: bool) -> State {
        let minute = now.as_second().div_euclid(60);
        let passed = u32::try_from(minute - self.minute).unwrap_or(u32::MAX);
        self.over = self.over.checked_shl(passed).unwrap_or(0) | u16::from(is_over);
        (self.minute, self.is_over) = (minute, is_over);
        if self.over == 0 {
            self.breach = None;
        }
        if is_over && (!has_second_look || self.over >> MINUTES == 1) {
            self.breach.get_or_insert(minute);
        }
        self.state()
    }

    fn state(&self) -> State {
        let moment = |minute: i64| Timestamp::from_second(minute * 60).unwrap_or(Timestamp::MAX);
        if self.over == 0 {
            return State::Within;
        }
        let breach = self.breach.map(moment);
        let first = self.minute - i64::from(self.over.ilog2());
        let last = self.minute - i64::from(self.over.trailing_zeros());
        match breach {
            _ if !self.is_over => State::Back { until: moment(last + MINUTES), breach },
            Some(since) => State::LikelyBreach { since },
            None => State::Over { since: moment(first), until: moment(first + MINUTES) },
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use kernel::ist;

    use super::*;

    fn at(hour: i8, minute: i8) -> Timestamp {
        ist::at(date(2026, 12, 29), hour, minute)
    }

    /// Looks once in each of these minutes after 10:00.
    fn last(minutes: &[(i8, bool)]) -> State {
        let mut window = Window::default();
        let looks = minutes.iter().map(|(minute, is_over)| window.see(at(10, *minute), *is_over, true));
        looks.last().unwrap()
    }

    #[test]
    fn r26_over_a_limit_starts_15_minutes_in_which_it_can_be_cured() {
        assert_eq!(last(&[(0, false)]), State::Within);
        assert_eq!(last(&[(0, false), (3, true)]), State::Over { since: at(10, 3), until: at(10, 18) });
        assert_eq!(last(&[(3, true), (17, true)]), State::Over { since: at(10, 3), until: at(10, 18) });
        assert_eq!(last(&[(3, true), (18, true)]), State::LikelyBreach { since: at(10, 18) });
        assert_eq!(last(&[(3, true), (18, true), (19, true)]), State::LikelyBreach { since: at(10, 18) });
    }

    #[test]
    fn r26_only_a_look_15_minutes_after_the_first_one_makes_a_breach() {
        // within at 10:18, and over again when no look can be the second one of 10:03
        let state = last(&[(3, true), (4, false), (18, false), (20, true)]);
        assert_eq!(state, State::Over { since: at(10, 20), until: at(10, 35) });
        assert_eq!(last(&[(3, true), (4, false), (18, true)]), State::LikelyBreach { since: at(10, 18) });
    }

    #[test]
    fn r26_back_within_a_limit_the_second_look_can_still_come() {
        assert_eq!(last(&[(3, true), (5, true), (6, false)]), State::Back { until: at(10, 20), breach: None });
        assert_eq!(last(&[(5, true), (20, false)]), State::Back { until: at(10, 20), breach: None });
        assert_eq!(last(&[(5, true), (21, false)]), State::Within);
        let after_a_breach = last(&[(3, true), (18, true), (19, false)]);
        assert_eq!(after_a_breach, State::Back { until: at(10, 33), breach: Some(at(10, 18)) });
        assert_eq!(
            last(&[(3, true), (18, true), (34, false), (35, true)]),
            State::Over { since: at(10, 35), until: at(10, 50) }
        );
    }

    #[test]
    fn r26_the_last_look_of_the_day_has_no_second_one() {
        let mut window = Window::default();
        assert_eq!(window.see(at(14, 50), true, false), State::LikelyBreach { since: at(14, 50) });
    }

    #[test]
    fn r26_nobody_has_longer_than_until_the_last_look() {
        let named = |state: State| state.before_the_last_look(at(14, 45), at(15, 30));
        let over = |since, until| State::Over { since, until };
        assert_eq!(named(over(at(14, 35), at(14, 50))), over(at(14, 35), at(14, 45)));
        assert_eq!(named(over(at(14, 20), at(14, 35))), over(at(14, 20), at(14, 35)));
        let back = |until| State::Back { until, breach: None };
        assert_eq!(named(back(at(14, 44))), back(at(14, 44)));
        assert_eq!(named(back(at(14, 55))), back(at(15, 30)));
        assert_eq!(named(State::Within), State::Within);
    }

    #[test]
    fn two_looks_in_one_minute_are_one_minute() {
        let mut window = Window::default();
        window.see(at(10, 0), true, true);
        let within = window.see(at(10, 0) + jiff::SignedDuration::from_secs(30), false, true);
        assert_eq!(within, State::Back { until: at(10, 15), breach: None });
    }
}
