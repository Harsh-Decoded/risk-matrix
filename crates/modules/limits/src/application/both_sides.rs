//! Turns the trades with both sides among ours into alerts of the clients they belong to.

use std::collections::BTreeMap;
use std::sync::Arc;

use jiff::civil::Date;
use positions::Live;

use crate::domain::both_sides::{OwnTrade, check};
use crate::domain::client::Checked;
use crate::domain::holders::Holders;

/// A trade of the exchange, by the IDs that the order systems have for its two sides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportedTrade {
    /// The permanent number of the contract.
    pub contract: i64,
    /// The exchange's.
    pub number: String,
    pub buyer: String,
    pub seller: String,
}

/// All of a day up to now, in the order in which they came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportedTrades {
    pub day: Date,
    pub trades: Vec<ReportedTrade>,
}

pub fn look(live: &Live, reported: &ReportedTrades) -> BTreeMap<Arc<str>, Checked> {
    // the positions name somebody unknown by the ID, and here the trade can be there first
    let client = |id: &str, contract| live.client_under(id, contract).cloned().unwrap_or_else(|| id.into());
    let mut names: BTreeMap<i64, Arc<str>> = BTreeMap::new();
    let mut own_trade = |trade: &ReportedTrade| {
        let name = || match live.contract_of_the_day(trade.contract) {
            Some((segment, contract)) => format!("{segment} {}", contract.identity).into(),
            None => "a contract that the day does not have".into(),
        };
        OwnTrade {
            contract: trade.contract,
            contract_name: Arc::clone(names.entry(trade.contract).or_insert_with(name)),
            number: trade.number.clone(),
            buyer: client(&trade.buyer, trade.contract),
            seller: client(&trade.seller, trade.contract),
        }
    };
    let trades: Vec<OwnTrade> = reported.trades.iter().map(&mut own_trade).collect();
    check(&trades, &Holders::new(live.snapshot()))
}
