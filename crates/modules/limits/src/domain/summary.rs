//! How the limits stand, for the status page.

use std::collections::HashSet;

use jiff::civil::Date;
use kernel::{Check, State};
use reference::{Funds, Snapshot, in_words};

use crate::domain::alert::{Area, Severity};
use crate::domain::limit::Limits;
use crate::domain::open_interest::{DeltaOpenInterest, MarketWide};
use crate::domain::rule::Rules;
use crate::domain::tracker::Tracker;

pub fn of_limits(limits: &Limits, rules: &Rules, snapshot: &Snapshot) -> Check {
    if limits.is_empty() {
        let (state, detail) = match rules.is_empty() {
            true => (
                State::Warning,
                "none are entered, and no rules, so only the checks that need no entry look for anything",
            ),
            false => (State::Ok, "none are entered, the rules of the desk are in use"),
        };
        return Check::new("Limits", state, detail);
    }
    let clients: HashSet<&str> = snapshot.clients.iter().map(|c| c.code.as_str()).collect();
    let accounts: HashSet<&str> = snapshot.broker_accounts.iter().map(|a| a.code.as_str()).collect();
    let unknown = limits.unknown(|c| clients.contains(c), |a| accounts.contains(a));
    match unknown.first() {
        None => Check::new("Limits", State::Ok, format!("{} limits", limits.len())),
        Some(first) => {
            let detail = format!("{} are for somebody who is not in the client list, first {first}", unknown.len());
            Check::new("Limits", State::Warning, detail)
        }
    }
}

pub fn of_funds(funds: &Funds, day: Date) -> Check {
    let (state, detail) = match funds.of {
        None => (State::Warning, "none are entered, so nobody's margin and loss can be checked".to_string()),
        Some(of) if of < day => {
            (State::Warning, format!("those of {} are in use, because the day has none yet", in_words(of)))
        }
        Some(of) => (State::Ok, format!("{}, {} clients", in_words(of), funds.by_client.len())),
    };
    Check::new("Funds", state, detail)
}

/// `previous` is the trading day before, whose end the newest lists are of.
pub fn of_delta_open_interest(lists: &DeltaOpenInterest, previous: Date) -> Check {
    const NAME: &str = "Delta open interest";
    let detail = match lists.of {
        None => "no list of the exchange is loaded, so what goes by it is not checked".to_string(),
        Some(of) if of < previous => format!("that of {} is in use, because there is no newer list", in_words(of)),
        Some(of) if lists.unknown > 0 => {
            format!("{}; {} lines are of clients or stocks that nobody knows", in_words(of), lists.unknown)
        }
        Some(of) => {
            return Check::new(NAME, State::Ok, format!("{}, {} clients", in_words(of), lists.clients.len()));
        }
    };
    Check::new(NAME, State::Warning, detail)
}

pub fn of_rules(rules: &Rules) -> Check {
    match rules.unknown.first() {
        None => Check::new("Rules", State::Ok, format!("{} rules", rules.len())),
        Some(first) => {
            let detail = format!("they name {} things that nobody knows, first {first}", rules.unknown.len());
            Check::new("Rules", State::Warning, detail)
        }
    }
}

/// `previous` is the trading day before, whose end the newest limits are of.
pub fn of_market_wide_limits(limits: &MarketWide, previous: Date) -> Check {
    let (state, detail) = match limits.of {
        None => (State::Warning, "none are loaded, so the rules on shares of them are not checked".to_string()),
        Some(of) if of < previous => {
            (State::Warning, format!("those of {} are in use, because there are no newer ones", in_words(of)))
        }
        Some(of) => (State::Ok, format!("{}, {} stocks", in_words(of), limits.limits.len())),
    };
    Check::new("Market-wide limits", state, detail)
}

/// How many are open, and how many clients cannot be checked in full.
pub fn of_alerts(tracker: &Tracker) -> Vec<Check> {
    let breaches = tracker.open().filter(|a| a.severity == Severity::Breach).count();
    let warnings = tracker.open().count() - breaches;
    // what a client does is no fault of the system, so the state is good whatever is open
    let mut out =
        vec![Check::new("Alerts", State::Ok, format!("{breaches} breaches and {warnings} warnings are open"))];
    let unsure = tracker.unsure(Area::Client);
    if unsure > 0 {
        let detail = format!(
            "{unsure} clients have a position, a price, a delta, a margin or funds missing, so a broken limit or rule can go unseen"
        );
        out.push(Check::new("Checks of limits", State::Warning, detail));
    }
    let unsure = tracker.unsure(Area::Bans);
    if unsure > 0 {
        let detail = format!("{unsure} clients have a position or a delta missing, so more can be held than allowed");
        out.push(Check::new("Checks of banned stocks", State::Warning, detail));
    }
    let unsure = tracker.unsure(Area::IndexOptions).max(tracker.unsure(Area::IndexOptionsAtTheEnd));
    if unsure > 0 {
        let detail = format!(
            "{unsure} clients have a position, a delta or the value of the index missing, so more can be held than allowed"
        );
        out.push(Check::new("Checks of index options", State::Warning, detail));
    }
    out
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reference::{Client, ClientFunds, ClientStatus};
    use rust_decimal::dec;

    use super::*;
    use crate::domain::limit::{Limit, Limited, Scope, USUAL_WARNING};
    use crate::domain::rule::Rule;
    use crate::domain::rule::line::RuleLine;

    const DAY: Date = date(2026, 12, 29);

    fn snapshot() -> Snapshot {
        let client = Client {
            code: "C1".into(),
            name: "One".into(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: None,
            trade_ids: vec![],
        };
        Snapshot { clients: vec![client], ..Snapshot::default() }
    }

    fn limits(of: &[(&str, Limited)]) -> Limits {
        Limits::new(of.iter().map(|(code, limited)| Limit {
            scope: Scope::Client(code.to_string()),
            segment: None,
            limited: *limited,
            amount: dec!(10),
            warn_percent: USUAL_WARNING,
        }))
    }

    #[test]
    fn r2_the_status_page_names_the_date_of_old_funds() {
        let of = |day| Funds { of: Some(day), by_client: [("C1".to_string(), ClientFunds::default())].into() };
        let old = of_funds(&of(date(2026, 12, 28)), DAY);
        assert_eq!((old.state, old.detail.contains("28 Dec 2026")), (State::Warning, true));
        assert_eq!(of_funds(&of(DAY), DAY).state, State::Ok);
        assert_eq!(of_funds(&Funds::default(), DAY).state, State::Warning);
    }

    #[test]
    fn e1_the_status_page_names_a_limit_for_nobody_we_know() {
        let of = |limits: &Limits| of_limits(limits, &Rules::default(), &snapshot());
        let check = of(&limits(&[("C1", Limited::NetExposure), ("C7", Limited::NetExposure)]));
        assert_eq!((check.state, check.detail.contains("client C7")), (State::Warning, true));
        assert_eq!(of(&limits(&[("C1", Limited::NetExposure)])).state, State::Ok);
        assert_eq!(of(&Limits::default()).state, State::Warning);
    }

    #[test]
    fn e1_without_limits_the_status_page_says_what_is_still_checked() {
        let fields = [("name", "One"), ("figure", "mtm"), ("condition", "< 0")];
        let line = RuleLine::read(|name| fields.iter().find(|(f, _)| *f == name).map(|(_, text)| *text)).unwrap();
        let rules = Rules::new(vec![Rule { id: 1, line }], &snapshot());
        let check = of_limits(&Limits::default(), &rules, &snapshot());
        assert_eq!((check.state, check.detail.contains("the rules of the desk are in use")), (State::Ok, true));
        assert_eq!(of_limits(&Limits::default(), &Rules::default(), &snapshot()).state, State::Warning);
    }

    #[test]
    fn r24_the_status_page_says_when_the_list_is_missing_or_old() {
        let state = |of, unknown| {
            let lists = DeltaOpenInterest { of, unknown, ..DeltaOpenInterest::default() };
            of_delta_open_interest(&lists, date(2026, 12, 28)).state
        };
        assert_eq!(state(None, 0), State::Warning);
        assert_eq!(state(Some(date(2026, 12, 24)), 0), State::Warning);
        assert_eq!([state(Some(date(2026, 12, 28)), 0), state(Some(DAY), 0)], [State::Ok; 2]);
        assert_eq!(state(Some(DAY), 2), State::Warning);
    }
}
