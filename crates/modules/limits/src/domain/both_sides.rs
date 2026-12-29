//! Trades with the desk's own clients on both sides. The exchanges ask about them, because nobody else took a risk in one.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::domain::alert::{About, Finding, Reason, Severity, Subject};
use crate::domain::client::Checked;
use crate::domain::holders::Holders;
use crate::domain::words::times;

/// One trade of the exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnTrade {
    /// The permanent number of the contract.
    pub contract: i64,
    /// With its segment, for the desk.
    pub contract_name: Arc<str>,
    /// The exchange's number.
    pub number: String,
    /// The codes of the clients.
    pub buyer: Arc<str>,
    pub seller: Arc<str>,
}

/// How often it happened, and the last time.
struct Seen<'a> {
    count: usize,
    last: &'a OwnTrade,
}

/// By client, from all trades of a day in the order in which they came. There is one alert for all of a client in one
/// contract. `holders` says who counts as one for the exchange.
pub fn check(trades: &[OwnTrade], holders: &Holders) -> BTreeMap<Arc<str>, Checked> {
    let mut seen: BTreeMap<(&Arc<str>, Reason, i64), Seen<'_>> = BTreeMap::new();
    for trade in trades {
        let is_one = holders.of(&trade.buyer) == holders.of(&trade.seller);
        let reason = if is_one { Reason::SelfTrade } else { Reason::CrossTrade };
        let sides = if trade.buyer == trade.seller { &[&trade.buyer][..] } else { &[&trade.buyer, &trade.seller] };
        for who in sides {
            let seen = seen.entry((who, reason, trade.contract)).or_insert(Seen { count: 0, last: trade });
            (seen.count, seen.last) = (seen.count + 1, trade);
        }
    }
    let mut out: BTreeMap<Arc<str>, Checked> = BTreeMap::new();
    for ((who, reason, contract), seen) in seen {
        let subject = Subject { who: Arc::clone(who), reason, about: About::Contract(contract) };
        let message = message(who, reason, &seen);
        let finding = Finding { subject, severity: Severity::Warning, is_pressing: false, message };
        out.entry(Arc::clone(who)).or_default().findings.push(finding);
    }
    out
}

fn message(who: &Arc<str>, reason: Reason, seen: &Seen<'_>) -> String {
    let OwnTrade { contract_name, number, buyer, seller, .. } = seen.last;
    let count = times(seen.count);
    let other = match (buyer == seller, who == buyer) {
        (true, _) => String::new(),
        (false, true) => format!(", bought from {seller}"),
        (false, false) => format!(", sold to {buyer}"),
    };
    match reason {
        Reason::SelfTrade if other.is_empty() => {
            format!("{contract_name}: on both sides of a trade {count}, last in trade {number}")
        }
        Reason::SelfTrade => {
            format!(
                "{contract_name}: on both sides of a trade {count}, last in trade {number}{other} of the same broker account"
            )
        }
        _ => format!("{contract_name}: traded with another client of ours {count}, last in trade {number}{other}"),
    }
}

#[cfg(test)]
mod tests {
    use reference::{Client, ClientStatus, Snapshot};

    use super::*;

    /// C1 and C4 trade under one broker account.
    fn found(trades: &[(i64, &str, &str, &str)]) -> Vec<(String, Reason, String)> {
        let client = |code: &str| Client {
            code: code.into(),
            name: String::new(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: ["C1", "C4"].contains(&code).then(|| "B1".into()),
            trade_ids: vec![],
        };
        let clients = ["C1", "C2", "C4"].map(client).to_vec();
        let holders = Holders::new(&Snapshot { clients, ..Snapshot::default() });
        let trade = |(contract, number, buyer, seller): &(i64, &str, &str, &str)| OwnTrade {
            contract: *contract,
            contract_name: format!("NSE F&O ACME {contract}").into(),
            number: number.to_string(),
            buyer: (*buyer).into(),
            seller: (*seller).into(),
        };
        let trades: Vec<_> = trades.iter().map(trade).collect();
        let findings = check(&trades, &holders).into_values().flat_map(|c| c.findings);
        findings.map(|f| (f.subject.who.to_string(), f.subject.reason, f.message)).collect()
    }

    #[test]
    fn r31_both_sides_of_a_trade_are_named_once_for_each_client_and_contract() {
        let found = found(&[(1, "12", "C1", "C2"), (1, "13", "C1", "C2"), (2, "14", "C2", "C1")]);
        let line = |who: &str, message: &str| (who.to_string(), Reason::CrossTrade, message.to_string());
        let expected = [
            line("C1", "NSE F&O ACME 1: traded with another client of ours 2 times, last in trade 13, bought from C2"),
            line("C1", "NSE F&O ACME 2: traded with another client of ours once, last in trade 14, sold to C2"),
            line("C2", "NSE F&O ACME 1: traded with another client of ours 2 times, last in trade 13, sold to C1"),
            line("C2", "NSE F&O ACME 2: traded with another client of ours once, last in trade 14, bought from C1"),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn r31_a_client_and_the_others_of_its_broker_account_are_one_for_the_exchange() {
        let line = |who: &str, message: &str| (who.to_string(), Reason::SelfTrade, message.to_string());
        let alone = [line("C1", "NSE F&O ACME 1: on both sides of a trade once, last in trade 11")];
        assert_eq!(found(&[(1, "11", "C1", "C1")]), alone);
        let together = [
            line(
                "C1",
                "NSE F&O ACME 1: on both sides of a trade 2 times, last in trade 12, sold to C4 of the same broker account",
            ),
            line(
                "C4",
                "NSE F&O ACME 1: on both sides of a trade once, last in trade 12, bought from C1 of the same broker account",
            ),
        ];
        assert_eq!(found(&[(1, "11", "C1", "C1"), (1, "12", "C4", "C1")]), together);
    }
}
