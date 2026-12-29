//! When the segments trade, and the moment at which a contract ends. The only place that knows these times.
//!
//! They are the hours since 7 December 2026, when the exchanges began to close shares with an auction.

use jiff::Timestamp;
use jiff::civil::{Date, Weekday};
use kernel::{Segment, ist};

use crate::domain::calendar::{Calendar, Closure};
use crate::domain::contract::Identity;

/// The time in which prices move all the time. Auctions before and after it are not part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hours {
    pub open: Timestamp,
    pub close: Timestamp,
}

impl Hours {
    pub fn contain(&self, moment: Timestamp) -> bool {
        self.open <= moment && moment < self.close
    }
}

/// Hours and minutes in India.
type Clock = (i8, i8);

/// No exchange trades earlier on a day: the auctions for the opening prices begin then.
const FIRST_TRADES: Clock = (9, 0);

const MCX_EVENING: Clock = (17, 0);
const MCX_LATE_FARM_GOODS: Clock = (21, 0);
/// Farm goods that also trade abroad. The other farm goods end when the evening begins.
const LATE_FARM_GOODS: [&str; 6] = ["COTTON", "COTTONCNDY", "COTTONOIL", "KAPAS", "CPO", "RBDPMOLEIN"];
const FARM_GOODS: [&str; 4] = ["CARDAMOM", "CASTORSEED", "MENTHAOIL", "BLACKPEPPER"];

/// Until this moment the lines of the exchanges repeat what was true the evening before.
pub fn first_trades(date: Date) -> Timestamp {
    moment(date, FIRST_TRADES)
}

impl Calendar {
    /// `None` when the segment does not trade on `date`.
    pub fn hours(&self, segment: Segment, date: Date) -> Option<Hours> {
        if self.closed(segment, date).is_some() {
            return None;
        }
        if let Some((open, close)) = self.session(segment, date) {
            return Some(Hours {
                open: ist::to_utc(date.to_datetime(open)),
                close: ist::to_utc(date.to_datetime(close)),
            });
        }
        let (mut open, mut close) = usual(segment, date);
        match self.closure(segment, date) {
            Some(Closure::Morning) => open = MCX_EVENING,
            Some(Closure::Evening) => close = MCX_EVENING,
            Some(Closure::Full) | None => {}
        }
        Some(Hours { open: moment(date, open), close: moment(date, close) })
    }

    /// The moment from which a contract is worth its final value. `None` for what never expires.
    pub fn expiry_moment(&self, segment: Segment, identity: &Identity) -> Option<Timestamp> {
        let date = identity.expiry()?;
        let end = match segment {
            // the final price is the average of the last half hour before this
            Segment::NseFo | Segment::BseFo => (15, 30),
            Segment::NseCurrency => (12, 30),
            Segment::Mcx if FARM_GOODS.contains(&identity.symbol()) => MCX_EVENING,
            Segment::Mcx if LATE_FARM_GOODS.contains(&identity.symbol()) => MCX_LATE_FARM_GOODS,
            Segment::Mcx | Segment::NseCash | Segment::BseCash => usual(segment, date).1,
        };
        let end = if self.closure(segment, date) == Some(Closure::Evening) { end.min(MCX_EVENING) } else { end };
        Some(moment(date, end))
    }
}

fn moment(date: Date, (hour, minute): Clock) -> Timestamp {
    ist::at(date, hour, minute)
}

fn usual(segment: Segment, date: Date) -> (Clock, Clock) {
    match segment {
        Segment::NseCash | Segment::BseCash => ((9, 15), (15, 30)),
        Segment::NseFo | Segment::BseFo => ((9, 15), (15, 45)),
        Segment::NseCurrency => ((9, 0), (17, 0)),
        // MCX closes with the American exchanges
        Segment::Mcx if summer_time_in_america(date) => ((9, 0), (23, 30)),
        Segment::Mcx => ((9, 0), (23, 55)),
    }
}

/// From the second Sunday in March to the first Sunday in November.
fn summer_time_in_america(date: Date) -> bool {
    let sunday = |month: i8, nth: i8| {
        let first = Date::constant(date.year(), month, 1);
        first.nth_weekday_of_month(nth, Weekday::Sunday).expect("every month has two Sundays")
    };
    sunday(3, 2) <= date && date < sunday(11, 1)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;
    use crate::domain::calendar::Holiday;
    use crate::domain::contract::Side;

    const TUESDAY: Date = Date::constant(2026, 12, 29);

    fn clock(at: Timestamp) -> String {
        ist::from_utc(at).strftime("%d %H:%M").to_string()
    }

    fn hours(calendar: &Calendar, segment: Segment, day: Date) -> Option<(String, String)> {
        calendar.hours(segment, day).map(|h| (clock(h.open), clock(h.close)))
    }

    fn as_text(open: &str, close: &str) -> Option<(String, String)> {
        Some((open.into(), close.into()))
    }

    #[test]
    fn each_segment_has_its_own_hours() {
        let c = Calendar::default();
        assert_eq!(hours(&c, Segment::NseCash, TUESDAY), as_text("29 09:15", "29 15:30"));
        assert_eq!(hours(&c, Segment::BseFo, TUESDAY), as_text("29 09:15", "29 15:45"));
        assert_eq!(hours(&c, Segment::NseCurrency, TUESDAY), as_text("29 09:00", "29 17:00"));
        assert_eq!(hours(&c, Segment::NseFo, date(2026, 12, 27)), None, "a Sunday");
    }

    #[test]
    fn mcx_closes_later_while_america_is_on_winter_time() {
        let c = Calendar::default();
        let close = |day| hours(&c, Segment::Mcx, day).unwrap().1;
        assert_eq!(close(date(2026, 10, 30)), "30 23:30");
        assert_eq!(close(date(2026, 11, 2)), "02 23:55");
        assert_eq!(close(date(2027, 3, 12)), "12 23:55");
        assert_eq!(close(date(2027, 3, 15)), "15 23:30");
    }

    #[test]
    fn a_half_day_of_mcx_has_half_the_hours() {
        let half = |closure| {
            let holiday = Holiday { segment: Segment::Mcx, date: TUESDAY, closure, occasion: "x".into() };
            hours(&Calendar::new([holiday]), Segment::Mcx, TUESDAY)
        };
        assert_eq!(half(Closure::Morning), as_text("29 17:00", "29 23:55"));
        assert_eq!(half(Closure::Evening), as_text("29 09:00", "29 17:00"));
        assert_eq!(half(Closure::Full), None);
    }

    #[test]
    fn contracts_end_when_their_exchange_fixes_the_final_price() {
        let c = Calendar::default();
        let option = |symbol: &str| Identity::Option {
            symbol: symbol.into(),
            expiry: TUESDAY,
            strike: dec!(24000),
            side: Side::Call,
        };
        let end = |segment, symbol| clock(c.expiry_moment(segment, &option(symbol)).unwrap());
        assert_eq!(end(Segment::NseFo, "NIFTY"), "29 15:30");
        assert_eq!(end(Segment::BseFo, "SENSEX"), "29 15:30");
        assert_eq!(end(Segment::NseCurrency, "USDINR"), "29 12:30");
        assert_eq!(end(Segment::Mcx, "GOLD"), "29 23:55");
        assert_eq!(end(Segment::Mcx, "KAPAS"), "29 21:00");
        assert_eq!(end(Segment::Mcx, "MENTHAOIL"), "29 17:00");
        let share = Identity::Cash { symbol: "RELIANCE".into(), series: None };
        assert_eq!(c.expiry_moment(Segment::NseCash, &share), None);
    }

    #[test]
    fn a_contract_cannot_end_after_its_exchange_has_closed() {
        let evening = Holiday { segment: Segment::Mcx, date: TUESDAY, closure: Closure::Evening, occasion: "x".into() };
        let gold = Identity::Future { symbol: "GOLD".into(), expiry: TUESDAY };
        assert_eq!(clock(Calendar::new([evening]).expiry_moment(Segment::Mcx, &gold).unwrap()), "29 17:00");
    }
}
