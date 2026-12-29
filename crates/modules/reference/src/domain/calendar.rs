//! Which days a segment trades on.

use std::collections::{HashMap, HashSet};

use jiff::civil::{Date, Weekday};
use kernel::Segment;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Closure {
    Full,
    /// MCX trades in two sessions, and a holiday can close only one of them.
    Morning,
    Evening,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holiday {
    pub segment: Segment,
    pub date: Date,
    pub closure: Closure,
    pub occasion: String,
}

#[derive(Debug, Default)]
pub struct Calendar {
    closures: HashMap<(Segment, Date), (Closure, String)>,
    /// Years for which a segment's holiday list is known.
    years: HashSet<(Segment, i16)>,
}

impl Calendar {
    pub fn new(holidays: impl IntoIterator<Item = Holiday>) -> Self {
        let mut out = Self::default();
        for h in holidays {
            out.years.insert((h.segment, h.date.year()));
            out.closures.insert((h.segment, h.date), (h.closure, h.occasion));
        }
        out
    }

    /// Every day of the holiday lists, in order.
    pub fn holidays(&self) -> Vec<Holiday> {
        let mut out: Vec<Holiday> = self
            .closures
            .iter()
            .map(|((segment, date), (closure, occasion))| Holiday {
                segment: *segment,
                date: *date,
                closure: *closure,
                occasion: occasion.clone(),
            })
            .collect();
        out.sort_by_key(|h| (h.date, h.segment));
        out
    }

    /// Why the segment does not trade at all on `date`. `None` when it does.
    pub fn closed(&self, segment: Segment, date: Date) -> Option<&str> {
        if matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday) {
            return Some("weekend");
        }
        match self.closures.get(&(segment, date)) {
            Some((Closure::Full, occasion)) => Some(occasion),
            _ => None,
        }
    }

    pub(super) fn closure(&self, segment: Segment, date: Date) -> Option<Closure> {
        self.closures.get(&(segment, date)).map(|(closure, _)| *closure)
    }

    /// The last day before `date` on which the segment traded.
    pub fn previous_trading_day(&self, segment: Segment, date: Date) -> Date {
        self.next_open(segment, date, Date::yesterday)
    }

    pub fn next_trading_day(&self, segment: Segment, date: Date) -> Date {
        self.next_open(segment, date, Date::tomorrow)
    }

    fn next_open(&self, segment: Segment, date: Date, step: fn(Date) -> Result<Date, jiff::Error>) -> Date {
        let mut day = date;
        loop {
            // both ends of the calendar are thousands of years away
            day = step(day).expect("a day before and after");
            if self.closed(segment, day).is_none() {
                return day;
            }
        }
    }

    /// Without the year's list every weekday counts as open, which is wrong about a dozen times a year.
    pub fn knows_year(&self, segment: Segment, date: Date) -> bool {
        self.years.contains(&(segment, date.year()))
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn holiday(segment: Segment, day: Date, closure: Closure) -> Holiday {
        Holiday { segment, date: day, closure, occasion: "Christmas".into() }
    }

    fn calendar() -> Calendar {
        Calendar::new([
            holiday(Segment::NseFo, date(2026, 12, 25), Closure::Full),
            holiday(Segment::Mcx, date(2026, 12, 25), Closure::Morning),
        ])
    }

    #[test]
    fn each_segment_has_its_own_holidays() {
        let c = calendar();
        assert_eq!(c.closed(Segment::NseFo, date(2026, 12, 25)), Some("Christmas"));
        assert_eq!(c.closed(Segment::NseCash, date(2026, 12, 25)), None);
    }

    #[test]
    fn the_holidays_are_listed_by_day_and_segment() {
        let days: Vec<_> = calendar().holidays().into_iter().map(|h| (h.date, h.segment, h.closure)).collect();
        let christmas = date(2026, 12, 25);
        assert_eq!(days, [(christmas, Segment::NseFo, Closure::Full), (christmas, Segment::Mcx, Closure::Morning)]);
    }

    #[test]
    fn a_half_day_is_a_trading_day() {
        assert_eq!(calendar().closed(Segment::Mcx, date(2026, 12, 25)), None);
    }

    #[test]
    fn weekends_are_closed_and_weekdays_open() {
        let c = Calendar::default();
        assert_eq!(c.closed(Segment::NseFo, date(2026, 12, 26)), Some("weekend"));
        assert_eq!(c.closed(Segment::NseFo, date(2026, 12, 27)), Some("weekend"));
        assert_eq!(c.closed(Segment::NseFo, date(2026, 12, 28)), None);
    }

    #[test]
    fn closing_prices_come_from_the_trading_day_before_across_a_holiday_a_weekend_and_a_year() {
        let c = calendar();
        assert_eq!(c.previous_trading_day(Segment::NseFo, date(2026, 12, 28)), date(2026, 12, 24));
        assert_eq!(c.previous_trading_day(Segment::Mcx, date(2026, 12, 28)), date(2026, 12, 25));
        assert_eq!(c.previous_trading_day(Segment::Mcx, date(2027, 1, 1)), date(2026, 12, 31));
        assert_eq!(c.next_trading_day(Segment::NseFo, date(2026, 12, 24)), date(2026, 12, 28));
    }

    #[test]
    fn a_year_without_a_list_is_noticed() {
        let c = calendar();
        assert!(c.knows_year(Segment::NseFo, date(2026, 1, 1)));
        assert!(!c.knows_year(Segment::NseFo, date(2027, 1, 1)));
        assert!(!c.knows_year(Segment::BseFo, date(2026, 1, 1)));
    }
}
