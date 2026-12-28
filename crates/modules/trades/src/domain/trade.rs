//! A trade as the rest of the system sees it.

use jiff::civil::Date;
use rust_decimal::Decimal;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Buy,
    Sell,
}

/// Every line of a file is kept. This says what it is good for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Standing {
    Counts,
    /// Another source reported the same trade first.
    Repeat,
    /// The file was written again and no longer has it.
    Replaced,
}

/// A trade that is new, or whose standing changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeChange {
    /// Every change has the next number, over all trades.
    pub number: i64,
    /// Of the trade. It stays the same from change to change.
    pub id: i64,
    pub day: Date,
    pub contract: i64,
    /// Who traded, in the words of the order system. Which client that is follows from the client list.
    pub trade_id: String,
    pub side: Side,
    /// Counted as the exchange counts it, and above zero.
    pub quantity: i64,
    pub price: Decimal,
    pub standing: Standing,
}
