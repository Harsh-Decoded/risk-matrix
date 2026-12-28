//! What is known about one contract at one moment.

use jiff::Timestamp;
use rust_decimal::Decimal;

/// Nothing here is ever zero for "not known". Which of these prices a position is valued at is not decided here.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Quote {
    /// The last traded price. It can be days old, see `traded_today`.
    pub last: Option<Decimal>,
    pub traded_today: bool,
    /// Today's, once the exchange has announced it.
    pub official_close: Option<Decimal>,
    /// When the last trade was heard of.
    pub changed_at: Option<Timestamp>,
    /// Only for options that were asked for.
    pub greeks: Option<Greeks>,
    /// Why there are none, for an option that was asked for.
    pub no_greeks: Option<NoGreeks>,
}

/// For one unit of an option.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Greeks {
    /// 0.12 is 12% a year.
    pub volatility: f64,
    pub volatility_from: VolatilityFrom,
    /// Otherwise they are measured against its price at yesterday's close.
    pub underlying_traded_today: bool,
    pub delta: f64,
    pub gamma: f64,
    /// For one calendar day.
    pub theta: f64,
    /// For one point of volatility.
    pub vega: f64,
    /// What the option is worth at this volatility. Before the expiry never less than one price step.
    pub theoretical: Decimal,
}

/// Where a volatility comes from, the best source first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolatilityFrom {
    /// The option's own last trade today.
    LastTrade,
    /// The option's price at yesterday's close.
    YesterdaysClose,
    /// The strikes of the same expiry that are nearest to the price of the underlying.
    AtTheMoney,
    /// The option has expired and has none.
    Expired,
}

impl VolatilityFrom {
    pub fn words(self) -> &'static str {
        match self {
            Self::LastTrade => "last trade",
            Self::YesterdaysClose => "yesterday's close",
            Self::AtTheMoney => "at the money",
            Self::Expired => "expired",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NoGreeks {
    NoUnderlyingPrice,
    NoVolatility,
}

impl NoGreeks {
    pub fn words(self) -> &'static str {
        match self {
            Self::NoUnderlyingPrice => "the underlying has no price",
            Self::NoVolatility => "no price of this expiry explains a volatility",
        }
    }
}
