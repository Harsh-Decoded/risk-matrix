//! Trades with the desk's own clients on both sides. The exchanges ask about them, because nobody else took a risk in one.

use std::collections::BTreeMap;
use std::sync::Arc;

use jiff::civil::Date;

use crate::domain::alert::{About, Finding, Reason, Severity, Subject};
use crate::domain::client::Checked;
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

/// All of a day up to now, in the order in which they came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnTrades {
    pub day: Date,
    pub trades: Vec<OwnTrade>,
}

struct Seen<'a> {
    count: usize,
    last: &'a OwnTrade,
}

impl OwnTrades {
    /// By client. There is one alert for all such trades of a client in one contract.
    pub fn check(&self) -> BTreeMap<Arc<str>, Checked> {
        let mut seen: BTreeMap<(&Arc<str>, Reason, i64), Seen<'_>> = BTreeMap::new();
        for trade in &self.trades {
            let of_one = [(&trade.buyer, Reason::SelfTrade)];
            let of_two = [(&trade.buyer, Reason::CrossTrade), (&trade.seller, Reason::CrossTrade)];
            let sides = if trade.buyer == trade.seller { &of_one[..] } else { &of_two[..] };
            for (who, reason) in sides {
                let seen = seen.entry((who, *reason, trade.contract)).or_insert(Seen { count: 0, last: trade });
                (seen.count, seen.last) = (seen.count + 1, trade);
            }
        }
        let mut out: BTreeMap<Arc<str>, Checked> = BTreeMap::new();
        for ((who, reason, contract), seen) in seen {
            let subject = Subject { who: Arc::clone(who), reason, about: About::Contract(contract) };
            let (severity, message) = (Severity::Warning, message(who, &seen));
            let finding = Finding { subject, severity, is_pressing: false, message };
            out.entry(Arc::clone(who)).or_default().findings.push(finding);
        }
        out
    }
}

fn message(who: &Arc<str>, seen: &Seen<'_>) -> String {
    let OwnTrade { contract_name, number, buyer, seller, .. } = seen.last;
    let (count, last) = (times(seen.count), format!("last in trade {number}"));
    if buyer == seller {
        format!("{contract_name}: bought and sold in the same trade {count}, {last}")
    } else if who == buyer {
        format!("{contract_name}: traded with another client of ours {count}, {last}, bought from {seller}")
    } else {
        format!("{contract_name}: traded with another client of ours {count}, {last}, sold to {buyer}")
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn r31_both_sides_of_a_trade_are_named_once_for_each_client_and_contract() {
        let trade = |contract, number: &str, buyer: &str, seller: &str| OwnTrade {
            contract,
            contract_name: format!("NSE F&O ACME {contract}").into(),
            number: number.into(),
            buyer: buyer.into(),
            seller: seller.into(),
        };
        let trades = vec![
            trade(1, "11", "C1", "C1"),
            trade(1, "12", "C1", "C2"),
            trade(1, "13", "C1", "C1"),
            trade(2, "14", "C2", "C1"),
        ];
        let found = OwnTrades { day: date(2026, 12, 29), trades }.check();
        let all: Vec<_> = found.values().flat_map(|c| &c.findings).collect();
        let messages: Vec<_> = all.iter().map(|f| (&*f.subject.who, f.subject.reason, f.message.as_str())).collect();
        let (own, cross) = (Reason::SelfTrade, Reason::CrossTrade);
        let expected = [
            ("C1", own, "NSE F&O ACME 1: bought and sold in the same trade 2 times, last in trade 13"),
            ("C1", cross, "NSE F&O ACME 1: traded with another client of ours once, last in trade 12, bought from C2"),
            ("C1", cross, "NSE F&O ACME 2: traded with another client of ours once, last in trade 14, sold to C2"),
            ("C2", cross, "NSE F&O ACME 1: traded with another client of ours once, last in trade 12, sold to C1"),
            ("C2", cross, "NSE F&O ACME 2: traded with another client of ours once, last in trade 14, bought from C1"),
        ];
        assert_eq!(messages, expected);
        assert!(all.iter().all(|f| f.severity == Severity::Warning));
    }
}
