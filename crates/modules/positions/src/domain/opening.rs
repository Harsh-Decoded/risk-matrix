//! What the clients brought into the day, from the broker's file.

use jiff::civil::Date;
use kernel::Segment;
use rust_decimal::Decimal;

/// One contract of one client. A line without a quantity stays: its gain belongs to the month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningLine {
    /// As the file names the client.
    pub client: String,
    pub contract: i64,
    /// Negative when sold.
    pub quantity: i64,
    /// What was paid for it since the start of the month, less what was received. In the currency of the contract.
    pub cost: Decimal,
}

/// What a client gained this month in a contract that has expired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Booked {
    pub client: String,
    /// Empty when nobody knows the contract any more.
    pub segment: Option<Segment>,
    /// In words, because the contract is no longer listed.
    pub contract: String,
    /// In rupees.
    pub amount: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    /// The day it opens. Trades from this day on come on top.
    pub day: Date,
    pub lines: Vec<OpeningLine>,
    pub booked: Vec<Booked>,
    /// The client of every line whose contract nobody recognised.
    pub unrecognised: Vec<String>,
}
