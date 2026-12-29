//! A trade as the rest of the system sees it.

use jiff::civil::Date;
use kernel::Segment;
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
    /// Who traded, as the order system says it. Which client that is follows from the client list.
    pub trade_id: String,
    pub side: Side,
    /// Counted as the exchange counts it, and above zero.
    pub quantity: i64,
    pub price: Decimal,
    pub standing: Standing,
}

/// A trade of the exchange with a buyer and a seller among ours, by the IDs that the order systems have for them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnTrade {
    pub contract: i64,
    /// The exchange's.
    pub number: String,
    pub buyer: String,
    pub seller: String,
}

/// A line whose contract is not known yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingLine {
    /// `None` when nobody knows any more which source it came from.
    pub segment: Option<Segment>,
    pub trade_id: String,
}

/// What is known to be missing among the trades of a day.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gaps {
    pub waiting: Vec<WaitingLine>,
    /// The sources whose trades cannot be read although their segment has opened. Nobody can say whose trades those are.
    pub sources: Vec<String>,
}
