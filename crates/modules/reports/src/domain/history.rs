//! What every client gained and needed, day by day.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use jiff::ToSpan;
use jiff::civil::{Date, date};
use kernel::Segment;
use margin::{DayMargin, Highest};
use positions::{ClientTotal, DayTotal};
use reference::Calendar;
use rust_decimal::Decimal;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    /// The first closed day since the start of the financial year. No sum has anything from before it.
    pub since: Option<Date>,
    /// The trading days from the first closed one on, in order.
    pub days: Vec<HistoryDay>,
    /// By day and client, of every client who held something or needed a margin.
    pub lines: Vec<HistoryLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryDay {
    pub day: Date,
    /// Segments that traded and are not closed. What was gained in them is in no result.
    pub missing: Vec<Segment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryLine {
    pub day: Date,
    pub client: String,
    /// `None` when no segment of the day is closed.
    pub results: Option<Results>,
    /// The highest margin of the day, whenever it was. `None` when there was none.
    pub peak: Option<Highest>,
    /// What the client had with the broker. `None` when nobody has entered it.
    pub funds: Option<Decimal>,
    pub short: Short,
    pub short_days: ShortDays,
}

/// In rupees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Results {
    /// MTM of the day.
    pub day: Decimal,
    /// The part of it from the trades of the day.
    pub trades: Decimal,
    /// Since the first of the month.
    pub month: Decimal,
    /// Since the 1st of April.
    pub year: Decimal,
    /// Otherwise a segment of the day is not closed, or a price, a trade or an opening position is missing.
    pub day_is_complete: bool,
    pub month_is_complete: bool,
    pub year_is_complete: bool,
}

/// What the funds did not cover of the highest margin at the moments of the day at which the clearing corporations look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Short {
    No,
    By(Decimal),
    /// The margin or the funds are not known.
    Unknown,
}

/// The exchanges punish short days harder when there are many in a row or in one month.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShortDays {
    /// Trading days in a row that were short, up to this one.
    pub in_a_row: u32,
    pub in_month: u32,
    /// Days of the month of which nobody knows. They are in neither count, and end no row.
    pub unknown_in_month: u32,
}

/// What a history is made of. Results reach back to the start of the financial year, margins and funds to `margins_from`.
pub struct Sources {
    pub calendar: Calendar,
    pub closed: Vec<DayTotal>,
    pub results: Vec<ClientTotal>,
    pub margins: Vec<DayMargin>,
    /// Days on which the margins were kept at every moment.
    pub sampled: BTreeSet<Date>,
    pub funds: BTreeMap<Date, HashMap<String, Decimal>>,
}

/// The first day of the financial year.
pub fn year_of(day: Date) -> Date {
    let year = if day.month() < 4 { day.year() - 1 } else { day.year() };
    date(year, 4, 1)
}

/// How far back margins are read for the count of short days in a row: a whole month before the one of `first`.
pub fn margins_from(first: Date) -> Date {
    first.first_of_month().saturating_sub(1.month())
}

pub fn history((first, last): (Date, Date), sources: Sources) -> History {
    let Sources { calendar, closed, results, margins, sampled, funds } = sources;
    let closed: BTreeMap<Date, Vec<Segment>> = closed.into_iter().map(|c| (c.day, c.segments)).collect();
    let days = trading_days(&calendar, &closed, (year_of(first).min(margins_from(first)), last));

    let mut clients: BTreeMap<String, Kept> = BTreeMap::new();
    for result in results {
        clients.entry(result.client.clone()).or_default().results.insert(result.day, result);
    }
    for margin in margins {
        clients.entry(margin.client.clone()).or_default().margins.insert(margin.day, margin);
    }
    let mut lines = Vec::new();
    for (client, kept) in &clients {
        let mut so_far = SoFar::default();
        for day in &days {
            let funds = funds.get(&day.day).and_then(|of| of.get(client)).copied();
            let line = so_far.with(day, client, kept, funds, sampled.contains(&day.day));
            lines.extend(line.filter(|_| day.day >= first));
        }
    }
    lines.sort_by_key(|line| line.day);
    let days = days.into_iter().filter(|d| d.is_counted && d.day >= first);
    History {
        since: closed.keys().next().copied(),
        days: days.map(|d| HistoryDay { day: d.day, missing: d.missing }).collect(),
        lines,
    }
}

struct TradingDay {
    day: Date,
    is_closed: bool,
    /// Whether anything of it should be there: the first closed day and all after it.
    is_counted: bool,
    missing: Vec<Segment>,
}

fn trading_days(
    calendar: &Calendar,
    closed: &BTreeMap<Date, Vec<Segment>>,
    (first, last): (Date, Date),
) -> Vec<TradingDay> {
    let since = closed.keys().next();
    let one = |day: Date| {
        let traded: Vec<Segment> = Segment::ALL.into_iter().filter(|s| calendar.closed(*s, day).is_none()).collect();
        let of_day = closed.get(&day);
        let is_missing = |segment: &Segment| of_day.is_none_or(|closed| !closed.contains(segment));
        (!traded.is_empty()).then(|| TradingDay {
            day,
            is_closed: of_day.is_some(),
            is_counted: since.is_some_and(|since| day >= *since),
            missing: traded.into_iter().filter(is_missing).collect(),
        })
    };
    first.series(1.day()).take_while(|day| *day <= last).filter_map(one).collect()
}

/// What is known of a client.
#[derive(Default)]
struct Kept {
    results: BTreeMap<Date, ClientTotal>,
    margins: BTreeMap<Date, DayMargin>,
}

/// What has come together for a client up to a day.
#[derive(Default)]
struct SoFar {
    month: Sum,
    year: Sum,
    short: ShortDays,
    /// The month that `short` counts in.
    short_in: Option<Date>,
}

/// A sum that begins again with every month or year.
#[derive(Default)]
struct Sum {
    since: Option<Date>,
    amount: Decimal,
    is_incomplete: bool,
}

impl Sum {
    fn add(&mut self, since: Date, amount: Decimal, is_complete: bool) {
        if self.since != Some(since) {
            *self = Self { since: Some(since), ..Self::default() };
        }
        self.amount += amount;
        self.is_incomplete |= !is_complete;
    }
}

impl SoFar {
    /// Goes on to the next day. Gives its line, when the client had anything on it.
    fn with(
        &mut self,
        day: &TradingDay,
        client: &str,
        kept: &Kept,
        funds: Option<Decimal>,
        is_sampled: bool,
    ) -> Option<HistoryLine> {
        let (result, margin) = (kept.results.get(&day.day), kept.margins.get(&day.day));
        let mtm = result.map_or(Decimal::ZERO, |r| r.mtm);
        let is_complete = !day.is_counted || day.missing.is_empty() && result.is_none_or(|r| r.is_complete);
        self.month.add(day.day.first_of_month(), mtm, is_complete);
        self.year.add(year_of(day.day), mtm, is_complete);
        let short = short(margin.and_then(|m| m.at_moments), funds, is_sampled);
        self.count(day.day.first_of_month(), short);

        (result.is_some() || margin.is_some()).then(|| HistoryLine {
            day: day.day,
            client: client.to_string(),
            results: day.is_closed.then(|| Results {
                day: mtm,
                trades: result.map_or(Decimal::ZERO, |r| r.trades),
                month: self.month.amount,
                year: self.year.amount,
                day_is_complete: is_complete,
                month_is_complete: !self.month.is_incomplete,
                year_is_complete: !self.year.is_incomplete,
            }),
            peak: margin.and_then(|m| m.peak),
            funds,
            short,
            short_days: self.short,
        })
    }

    fn count(&mut self, month: Date, short: Short) {
        if self.short_in != Some(month) {
            self.short_in = Some(month);
            self.short = ShortDays { in_a_row: self.short.in_a_row, ..ShortDays::default() };
        }
        match short {
            Short::By(_) => {
                self.short.in_a_row += 1;
                self.short.in_month += 1;
            }
            Short::No => self.short.in_a_row = 0,
            Short::Unknown => self.short.unknown_in_month += 1,
        }
    }
}

/// `highest` is `None` for a client who held nothing that needs a margin at any of the moments.
fn short(highest: Option<Highest>, funds: Option<Decimal>, is_sampled: bool) -> Short {
    let nothing = Highest { margin: Decimal::ZERO, is_complete: true };
    let Highest { margin, is_complete } = highest.unwrap_or(nothing);
    let is_complete = is_complete && is_sampled;
    // funds below zero are a debt, and cover as little as none
    let over = funds.map(|funds| margin - funds.max(Decimal::ZERO));
    match over {
        Some(over) if over > Decimal::ZERO => Short::By(over),
        Some(_) if is_complete => Short::No,
        None if is_complete && margin.is_zero() => Short::No,
        _ => Short::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;

    const MONDAY: Date = date(2026, 12, 28);
    const TUESDAY: Date = date(2026, 12, 29);

    fn total(day: Date, client: &str, mtm: i64) -> ClientTotal {
        let mtm = Decimal::from(mtm);
        ClientTotal { day, client: client.into(), mtm, trades: Decimal::ONE, is_complete: true }
    }

    fn margin(day: Date, client: &str, margin: i64) -> DayMargin {
        let highest = |margin: i64| Some(Highest { margin: Decimal::from(margin), is_complete: true });
        DayMargin { day, client: client.into(), peak: highest(margin + 10), at_moments: highest(margin) }
    }

    /// Every weekday from the first to the last is closed, and its margins were kept. C1 has 100 rupees on each.
    fn days(first: Date, last: Date) -> Sources {
        let calendar = Calendar::default();
        let open: Vec<Date> = first
            .series(1.day())
            .take_while(|day| *day <= last)
            .filter(|day| calendar.closed(Segment::NseCash, *day).is_none())
            .collect();
        let closed =
            |day: &Date| DayTotal { day: *day, segments: Segment::ALL.to_vec(), mtm: Decimal::ZERO, is_complete: true };
        Sources {
            closed: open.iter().map(closed).collect(),
            results: vec![],
            margins: vec![],
            sampled: open.iter().copied().collect(),
            funds: open.iter().map(|day| (*day, HashMap::from([("C1".to_string(), dec!(100))]))).collect(),
            calendar,
        }
    }

    fn results(line: &HistoryLine) -> Results {
        line.results.unwrap()
    }

    #[test]
    fn r34_results_add_up_since_the_month_and_the_financial_year_began() {
        let mut sources = days(date(2027, 3, 1), date(2027, 4, 2));
        for (day, mtm) in
            [(date(2027, 3, 1), 5), (date(2027, 3, 31), 7), (date(2027, 4, 1), 11), (date(2027, 4, 2), -1)]
        {
            sources.results.push(total(day, "C1", mtm));
        }
        let history = history((date(2027, 3, 31), date(2027, 4, 2)), sources);
        let sums: Vec<_> = history
            .lines
            .iter()
            .map(results)
            .map(|r| [r.day, r.trades, r.month, r.year].map(|n| n.to_string()))
            .collect();
        assert_eq!(sums, [["7", "1", "12", "12"], ["11", "1", "11", "11"], ["-1", "1", "10", "10"]]);
        assert!(
            history.lines.iter().map(results).all(|r| r.day_is_complete && r.month_is_complete && r.year_is_complete)
        );
        assert_eq!((history.since, history.days.len()), (Some(date(2027, 3, 1)), 3));
        assert_eq!([date(2027, 3, 31), date(2027, 4, 1)].map(year_of), [date(2026, 4, 1), date(2027, 4, 1)]);
    }

    #[test]
    fn r35_a_sum_over_a_day_that_is_not_closed_is_marked_and_so_is_every_later_one() {
        let mut sources = days(date(2026, 11, 26), TUESDAY);
        // MCX of the last day of November, and all of a day in December
        sources
            .closed
            .iter_mut()
            .find(|c| c.day == date(2026, 11, 30))
            .unwrap()
            .segments
            .retain(|s| *s != Segment::Mcx);
        sources.closed.retain(|c| c.day != date(2026, 12, 2));
        let is_complete = |r: Results| [r.day_is_complete, r.month_is_complete, r.year_is_complete];
        for day in [date(2026, 11, 27), date(2026, 11, 30), date(2026, 12, 1), date(2026, 12, 2), date(2026, 12, 3)] {
            sources.margins.push(margin(day, "C1", 0));
            if day != date(2026, 12, 2) {
                sources.results.push(total(day, "C1", 1));
            }
        }
        let history = history((date(2026, 11, 27), date(2026, 12, 3)), sources);
        let marks: Vec<_> = history.lines.iter().map(|l| l.results.map(is_complete)).collect();
        let fine = [
            // nothing is missing before the first day that was ever closed
            Some([true, true, true]),
            Some([false, false, false]),
            Some([true, true, false]),
            None,
            Some([true, false, false]),
        ];
        assert_eq!(marks, fine);
        let missing: Vec<_> = history.days.iter().map(|d| (d.day.day(), d.missing.len())).collect();
        assert_eq!(missing, [(27, 0), (30, 1), (1, 0), (2, 6), (3, 0)]);
    }

    #[test]
    fn r35_a_client_of_whom_something_is_missing_has_no_complete_sum() {
        let mut sources = days(MONDAY, TUESDAY);
        sources.results = vec![total(MONDAY, "C1", 1), total(TUESDAY, "C1", 1), total(MONDAY, "C2", 1)];
        sources.results[0].is_complete = false;
        let history = history((MONDAY, TUESDAY), sources);
        let marks: Vec<_> = history
            .lines
            .iter()
            .map(|l| (l.client.as_str(), l.day, results(l).day_is_complete, results(l).month_is_complete))
            .collect();
        assert_eq!(marks, [("C1", MONDAY, false, false), ("C2", MONDAY, true, true), ("C1", TUESDAY, true, false)]);
    }

    #[test]
    fn r36_a_day_is_short_by_what_the_funds_do_not_cover_at_a_moment() {
        let highest = |margin, is_complete| Some(Highest { margin, is_complete });
        assert_eq!(short(highest(dec!(150), true), Some(dec!(100)), true), Short::By(dec!(50)));
        assert_eq!(
            short(highest(dec!(150), false), Some(dec!(-20)), true),
            Short::By(dec!(150)),
            "a debt covers nothing"
        );
        assert_eq!(short(highest(dec!(100), true), Some(dec!(100)), true), Short::No);
        assert_eq!(short(None, None, true), Short::No, "nothing was held");
        assert_eq!(short(highest(dec!(0), true), None, true), Short::No);
        assert_eq!(short(highest(dec!(90), false), Some(dec!(100)), true), Short::Unknown, "it was more than that");
        assert_eq!(short(highest(dec!(90), true), None, true), Short::Unknown);
        assert_eq!(short(None, Some(dec!(100)), false), Short::Unknown, "a moment was missed");
        assert_eq!(short(highest(dec!(90), true), Some(dec!(100)), false), Short::Unknown);
        assert_eq!(short(highest(dec!(150), true), Some(dec!(100)), false), Short::By(dec!(50)), "it was so already");
    }

    #[test]
    fn r37_short_days_are_counted_in_a_row_over_the_month_and_in_the_month() {
        let mut sources = days(date(2026, 11, 2), date(2026, 12, 8));
        let short_on =
            [date(2026, 11, 27), date(2026, 11, 30), date(2026, 12, 1), date(2026, 12, 3), date(2026, 12, 7)];
        for day in sources.sampled.clone() {
            sources.margins.push(margin(day, "C1", if short_on.contains(&day) { 101 } else { 100 }));
        }
        // on that day a moment was missed
        sources.sampled.remove(&date(2026, 12, 2));
        let history = history((date(2026, 11, 30), date(2026, 12, 8)), sources);
        let counts: Vec<_> = history
            .lines
            .iter()
            .map(|l| (l.day.day(), l.short_days.in_a_row, l.short_days.in_month, l.short_days.unknown_in_month))
            .collect();
        assert_eq!(
            counts,
            [(30, 2, 2, 0), (1, 3, 1, 0), (2, 3, 1, 1), (3, 4, 2, 1), (4, 0, 2, 1), (7, 1, 3, 1), (8, 0, 3, 1)]
        );
        assert_eq!(history.lines[0].peak.unwrap().margin, dec!(111));
    }

    #[test]
    fn a_history_without_a_closed_day_has_margins_only() {
        let mut sources = days(MONDAY, TUESDAY);
        sources.closed.clear();
        sources.margins.push(margin(TUESDAY, "C1", 120));
        let history = history((MONDAY, TUESDAY), sources);
        assert_eq!((history.since, history.days.len(), history.lines.len()), (None, 0, 1));
        assert_eq!((history.lines[0].results, history.lines[0].short), (None, Short::By(dec!(20))));
    }
}
