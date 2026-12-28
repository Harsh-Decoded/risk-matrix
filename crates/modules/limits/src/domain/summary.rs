//! How the limits stand, for the status page.

use std::collections::HashSet;

use jiff::civil::Date;
use kernel::{Check, State};
use reference::{Snapshot, in_words};

use crate::domain::alert::Severity;
use crate::domain::limit::Limits;
use crate::domain::tracker::Tracker;

pub fn checks(limits: &Limits, snapshot: &Snapshot, day: Date, tracker: &Tracker) -> Vec<Check> {
    let mut out = vec![of_limits(limits, snapshot)];
    out.extend(limits.need_funds().then(|| of_funds(snapshot, day)));
    out.push(of_alerts(tracker));
    let unsure = tracker.unsure();
    if unsure > 0 {
        let detail = format!("{unsure} clients have a margin or funds missing, so a broken limit can go unseen");
        out.push(Check::new("Checks of limits", State::Warning, detail));
    }
    out
}

fn of_limits(limits: &Limits, snapshot: &Snapshot) -> Check {
    if limits.is_empty() {
        return Check::new("Limits", State::Warning, "none are entered, so nobody is checked");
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

fn of_funds(snapshot: &Snapshot, day: Date) -> Check {
    let funds = &snapshot.funds;
    let (state, detail) = match funds.of {
        None => (State::Warning, "none are entered, so nobody's margin and loss can be checked".to_string()),
        Some(of) if of < day => {
            (State::Warning, format!("those of {} are in use, because the day has none yet", in_words(of)))
        }
        Some(of) => (State::Ok, format!("{}, {} clients", in_words(of), funds.by_client.len())),
    };
    Check::new("Funds", state, detail)
}

/// What a client does is no fault of the system, so the state is good whatever is open.
fn of_alerts(tracker: &Tracker) -> Check {
    let breaches = tracker.open().filter(|a| a.severity == Severity::Breach).count();
    let warnings = tracker.open().count() - breaches;
    Check::new("Alerts", State::Ok, format!("{breaches} breaches and {warnings} warnings are open"))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reference::{Client, ClientFunds, ClientStatus, Funds};
    use rust_decimal::dec;

    use super::*;
    use crate::domain::limit::{Limit, Limited, Scope, USUAL_WARNING};

    const DAY: Date = date(2026, 12, 29);

    fn snapshot(funds: Funds) -> Snapshot {
        let client = Client {
            code: "C1".into(),
            name: "One".into(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: None,
            trade_ids: vec![],
        };
        Snapshot { clients: vec![client], funds, ..Snapshot::default() }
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

    fn lines(limits: &Limits, funds: Funds) -> Vec<(String, State, String)> {
        let checks = checks(limits, &snapshot(funds), DAY, &Tracker::default());
        checks.into_iter().map(|c| (c.name, c.state, c.detail)).collect()
    }

    #[test]
    fn r2_the_status_page_names_the_date_of_old_funds() {
        let of = |day| Funds { of: Some(day), by_client: [("C1".to_string(), ClientFunds::default())].into() };
        let limits = limits(&[("C1", Limited::Loss)]);
        let old = lines(&limits, of(date(2026, 12, 28)));
        assert_eq!((&old[1].1, old[1].2.contains("28 Dec 2026")), (&State::Warning, true));
        assert_eq!(lines(&limits, of(DAY))[1].1, State::Ok);
        assert_eq!(lines(&limits, Funds::default())[1].1, State::Warning);
    }

    #[test]
    fn e1_the_status_page_names_a_limit_for_nobody_we_know() {
        let all = lines(&limits(&[("C1", Limited::NetExposure), ("C7", Limited::NetExposure)]), Funds::default());
        assert_eq!((all[0].1, all[0].2.contains("client C7"), all.len()), (State::Warning, true, 2));
        assert_eq!(lines(&Limits::default(), Funds::default())[0].1, State::Warning);
    }
}
