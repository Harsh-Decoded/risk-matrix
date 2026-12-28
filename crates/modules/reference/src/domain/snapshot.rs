//! The finished day as the calculations see it: read once, never changed, replaced as a whole.

use std::collections::HashMap;

use jiff::civil::Date;
use kernel::{Check, Segment, State};

use crate::domain::calendar::Calendar;
use crate::domain::client::{BrokerAccount, Client};
use crate::domain::closing::ClosingPrices;
use crate::domain::contract::{Identity, Terms};
use crate::domain::funds::Funds;
use crate::domain::underlyings::Underlying;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DayState {
    Closed,
    /// No contracts, so nothing of the segment can be calculated.
    NotReady,
    /// Contracts, but something else is missing.
    ReadyWithGaps,
    Ready,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contract {
    pub id: i64,
    pub identity: Identity,
    pub terms: Terms,
    pub underlying_id: i64,
    /// Of the trading day before. `None` when the exchange's file did not have the contract.
    pub closing: Option<ClosingPrices>,
}

/// The contracts of one segment on one day.
#[derive(Debug)]
pub struct SegmentDay {
    pub date: Date,
    pub state: DayState,
    contracts: Vec<Contract>,
    by_token: HashMap<i64, usize>,
}

impl SegmentDay {
    pub fn new(date: Date, state: DayState, contracts: Vec<Contract>) -> Self {
        let by_token = contracts.iter().enumerate().map(|(at, c)| (c.terms.token, at)).collect();
        Self { date, state, contracts, by_token }
    }

    pub fn contracts(&self) -> &[Contract] {
        &self.contracts
    }

    pub fn by_token(&self, token: i64) -> Option<&Contract> {
        self.by_token.get(&token).map(|at| &self.contracts[*at])
    }
}

#[derive(Debug, Default)]
pub struct Snapshot {
    /// Of the data it was read from.
    pub version: i64,
    pub calendar: Calendar,
    /// The latest day of each segment that has contracts.
    pub days: HashMap<Segment, SegmentDay>,
    pub underlyings: HashMap<i64, Underlying>,
    pub clients: Vec<Client>,
    pub broker_accounts: Vec<BrokerAccount>,
    pub funds: Funds,
    /// What others call a symbol of the exchange, such as an index.
    pub other_names: HashMap<(Segment, String), String>,
}

impl Snapshot {
    /// The state of every segment in words. `today` is the date in India.
    pub fn checks(&self, today: Date) -> Vec<Check> {
        let mut out: Vec<Check> = Segment::ALL
            .into_iter()
            .map(|segment| {
                let (state, detail) = self.describe(segment, today);
                Check::new(format!("{segment} day"), state, detail)
            })
            .collect();
        out.push(match self.clients.len() {
            0 => Check::new("Clients", State::Warning, "no client is entered yet"),
            n => Check::new("Clients", State::Ok, format!("{n} clients")),
        });
        out
    }

    fn describe(&self, segment: Segment, today: Date) -> (State, String) {
        let closed = self.calendar.closed(segment, today);
        let Some(day) = self.days.get(&segment) else {
            return (State::Warning, "no trading day is loaded yet".into());
        };
        let loaded = format!("{}, {} contracts", in_words(day.date), day.contracts.len());
        if day.date >= today {
            return match day.state {
                DayState::Ready => (State::Ok, loaded),
                _ => (State::Warning, format!("{loaded}, something is missing")),
            };
        }
        match closed {
            Some(reason) => (State::Ok, format!("closed today ({reason}), last day {loaded}")),
            None => (State::Warning, format!("today is not loaded, last day {loaded}")),
        }
    }
}

/// `29 Dec 2026`
pub fn in_words(date: Date) -> String {
    date.strftime("%d %b %Y").to_string()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::Decimal;

    use super::*;

    fn snapshot(state: DayState) -> Snapshot {
        let contract = Contract {
            id: 1,
            identity: Identity::Future { symbol: "NIFTY".into(), expiry: date(2026, 12, 29) },
            terms: Terms {
                token: 55,
                name: None,
                lot_size: 65,
                multiplier: Decimal::ONE,
                tick_size: None,
                units: Decimal::ONE,
                asset_code: None,
            },
            underlying_id: 1,
            closing: None,
        };
        let day = SegmentDay::new(date(2026, 12, 24), state, vec![contract]);
        Snapshot { days: HashMap::from([(Segment::NseFo, day)]), ..Snapshot::default() }
    }

    fn fo(s: &Snapshot, today: Date) -> (State, String) {
        s.describe(Segment::NseFo, today)
    }

    #[test]
    fn a_contract_is_found_by_its_token_of_the_day() {
        let s = snapshot(DayState::Ready);
        let day = &s.days[&Segment::NseFo];
        assert_eq!(day.by_token(55).map(|c| c.id), Some(1));
        assert!(day.by_token(56).is_none());
    }

    #[test]
    fn a_day_that_is_missing_or_has_gaps_does_not_look_fine() {
        let thursday = date(2026, 12, 24);
        assert_eq!(fo(&snapshot(DayState::Ready), thursday), (State::Ok, "24 Dec 2026, 1 contracts".into()));
        assert_eq!(fo(&snapshot(DayState::ReadyWithGaps), thursday).0, State::Warning);
        let monday = fo(&snapshot(DayState::Ready), date(2026, 12, 28));
        assert_eq!(monday, (State::Warning, "today is not loaded, last day 24 Dec 2026, 1 contracts".into()));
        assert_eq!(fo(&Snapshot::default(), thursday).0, State::Warning);
    }

    #[test]
    fn on_a_closed_day_the_last_day_is_enough() {
        let (state, detail) = fo(&snapshot(DayState::Ready), date(2026, 12, 26));
        assert_eq!((state, detail.as_str()), (State::Ok, "closed today (weekend), last day 24 Dec 2026, 1 contracts"));
    }
}
