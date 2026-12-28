//! What clients have with the broker.

use std::collections::HashMap;

use jiff::civil::Date;
use rust_decimal::Decimal;

/// In rupees. Above zero is the client's money, below zero what the client owes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClientFunds {
    pub ledger: Decimal,
    /// Added by the broker by hand, on top of the ledger.
    pub ad_hoc: Decimal,
}

impl ClientFunds {
    pub fn total(&self) -> Decimal {
        self.ledger + self.ad_hoc
    }
}

/// A line of the list that the desk loads with the day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FundsLine {
    /// The client's code.
    pub client: String,
    pub funds: ClientFunds,
}

/// The newest list. Until a day has its own it is that of an earlier day.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Funds {
    /// The trading day of the list. `None` when there never was one.
    pub of: Option<Date>,
    pub by_client: HashMap<String, ClientFunds>,
}
