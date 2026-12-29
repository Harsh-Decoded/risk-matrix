//! What an exchange says about a contract, in one form for all segments.

use std::fmt;

use jiff::civil::Date;
use kernel::Segment;
use rust_decimal::Decimal;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnderlyingKind {
    Index,
    Share,
    Commodity,
    Currency,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Call,
    Put,
}

/// What a contract is. This does not change from day to day, except that the exchange may rename a share.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Identity {
    /// NSE lists one share in several series, each a contract of its own. BSE's groups are not part of the identity,
    /// because shares move between them.
    Cash {
        symbol: String,
        series: Option<String>,
    },
    Future {
        symbol: String,
        expiry: Date,
    },
    Option {
        symbol: String,
        expiry: Date,
        strike: Decimal,
        side: Side,
    },
}

impl Identity {
    pub fn symbol(&self) -> &str {
        match self {
            Self::Cash { symbol, .. } | Self::Future { symbol, .. } | Self::Option { symbol, .. } => symbol,
        }
    }

    /// The same contract under another symbol.
    pub fn with_symbol(&self, symbol: &str) -> Self {
        let mut out = self.clone();
        match &mut out {
            Self::Cash { symbol: s, .. } | Self::Future { symbol: s, .. } | Self::Option { symbol: s, .. } => {
                *s = symbol.into();
            }
        }
        out
    }

    pub fn series(&self) -> Option<&str> {
        match self {
            Self::Cash { series, .. } => series.as_deref(),
            _ => None,
        }
    }

    pub fn expiry(&self) -> Option<Date> {
        match self {
            Self::Cash { .. } => None,
            Self::Future { expiry, .. } | Self::Option { expiry, .. } => Some(*expiry),
        }
    }
}

/// `ONE BE`, `INDEX 29 Dec 2026 future`, `INDEX 29 Dec 2026 25000 call`
impl fmt::Display for Identity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let day = |expiry: &Date| expiry.strftime("%d %b %Y");
        match self {
            Self::Cash { symbol, series: None } => write!(f, "{symbol}"),
            Self::Cash { symbol, series: Some(series) } => write!(f, "{symbol} {series}"),
            Self::Future { symbol, expiry } => write!(f, "{symbol} {} future", day(expiry)),
            Self::Option { symbol, expiry, strike, side } => {
                let side = match side {
                    Side::Call => "call",
                    Side::Put => "put",
                };
                write!(f, "{symbol} {} {} {side}", day(expiry), strike.normalize())
            }
        }
    }
}

pub const RUPEE: &str = "INR";

/// The currency of a contract's prices. Everything is in rupees but a few pairs: `EURUSD` is quoted in `USD`.
pub fn quoted_in(segment: Segment, symbol: &str) -> &str {
    let is_pair =
        segment == Segment::NseCurrency && symbol.len() == 6 && symbol.bytes().all(|b| b.is_ascii_uppercase());
    match if is_pair { &symbol[3..] } else { RUPEE } {
        currency @ ("USD" | "EUR" | "GBP" | "JPY") => currency,
        // the exchange lists interest rate futures beside the pairs, and those are in rupees
        _ => RUPEE,
    }
}

/// What the exchange may change from one day to the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Terms {
    /// The exchange's number for the contract on this day.
    pub token: i64,
    /// The company, or the exchange's own name for a future or an option.
    pub name: Option<String>,
    /// The quantity of one lot, counted as the exchange counts quantities: shares on NSE and BSE, lots on MCX,
    /// contracts in currency.
    pub lot_size: i64,
    /// What quantity 1 gains when the price rises by 1. So a gain is price change × quantity × multiplier everywhere.
    pub multiplier: Decimal,
    pub tick_size: Option<Decimal>,
    /// How many trading units quantity 1 is, such as 30 for a lot of 30 kg on MCX. Some order systems count them.
    pub units: Decimal,
    /// BSE's other name for the symbol of a future or an option, which some order systems write.
    pub asset_code: Option<String>,
}

/// How a contract file names what a contract depends on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnderlyingName {
    /// A share, known by its ISIN. The symbol stands in for the few that have none.
    Share {
        isin: Option<String>,
        symbol: String,
    },
    /// The share with this token in the cash segment of the same exchange.
    ShareByToken {
        token: Option<i64>,
        symbol: String,
    },
    Other {
        kind: UnderlyingKind,
        symbol: String,
    },
}

/// One usable line of a contract file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractLine {
    pub identity: Identity,
    pub terms: Terms,
    pub underlying: UnderlyingName,
}

impl ContractLine {
    pub fn isin(&self) -> Option<&str> {
        match &self.underlying {
            UnderlyingName::Share { isin, .. } => isin.as_deref(),
            _ => None,
        }
    }
}
