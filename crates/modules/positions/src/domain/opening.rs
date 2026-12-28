//! What the clients brought into the day, from the broker's file.

use jiff::civil::Date;
use rust_decimal::Decimal;

/// One contract of one client since the start of the month. Amounts are in rupees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningLine {
    /// As the file names the client.
    pub client: String,
    pub contract: i64,
    pub bought: i64,
    pub sold: i64,
    pub bought_amount: Decimal,
    pub sold_amount: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    /// The day it opens. Trades from this day on come on top.
    pub day: Date,
    /// Rises when the file is loaded again.
    pub load: u64,
    pub lines: Vec<OpeningLine>,
    /// What a client gained this month in contracts that are flat or gone.
    pub booked: Vec<(String, Decimal)>,
    /// The client of every line whose contract nobody recognised.
    pub unrecognised: Vec<String>,
}
