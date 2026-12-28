//! What a message of an exchange says about prices, in one form for all exchanges.

use reference::Identity;
use rust_decimal::Decimal;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum News {
    /// The last trade of a contract. Exchanges repeat it whenever anything else about the contract changes.
    Trade {
        /// The exchange's number for the contract on this day.
        token: i64,
        price: Decimal,
        mark: Mark,
    },
    /// The exchange has fixed today's closing price.
    Close { contract: ContractName, price: Decimal },
    Index {
        /// Not the exchange's name for the index, but the symbol of its futures and options.
        symbol: String,
        value: Decimal,
    },
}

/// Some messages carry a contract's number of the day, others say what the contract is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContractName {
    Token(i64),
    Identity(Identity),
}

/// Tells an older trade from a newer one, and one of today from one of last week.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// When the trade took place, in nanoseconds since 1970 in UTC.
    Time(i64),
    /// How much was traded today so far, where the exchange gives no time.
    Quantity(i64),
}

impl Mark {
    /// An exchange gives the same kind of mark all day, so two marks of one contract can be compared.
    pub fn number(self) -> i64 {
        match self {
            Self::Time(n) | Self::Quantity(n) => n,
        }
    }
}

/// Everything that was read from one packet.
#[derive(Debug, Default)]
pub struct Reading {
    pub news: Vec<News>,
    /// Messages that are damaged or shorter than their kind has to be.
    pub unreadable: u64,
    /// Messages of a kind that nothing is read from, known or not.
    pub unused: u64,
}

impl Reading {
    pub fn clear(&mut self) {
        self.news.clear();
        (self.unreadable, self.unused) = (0, 0);
    }
}
