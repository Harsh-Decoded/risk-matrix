use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Exchange {
    Nse,
    Bse,
    Mcx,
}

impl Exchange {
    /// Used in files and the database, and it is also what users call the exchange.
    pub fn code(self) -> &'static str {
        match self {
            Self::Nse => "NSE",
            Self::Bse => "BSE",
            Self::Mcx => "MCX",
        }
    }
}

/// A part of an exchange with its own contracts, prices and hours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Segment {
    NseCash,
    NseFo,
    NseCurrency,
    BseCash,
    BseFo,
    Mcx,
}

#[derive(Debug, PartialEq, thiserror::Error)]
#[error("unknown segment {0:?}")]
pub struct UnknownSegment(String);

impl Segment {
    pub const ALL: [Segment; 6] =
        [Self::NseCash, Self::NseFo, Self::NseCurrency, Self::BseCash, Self::BseFo, Self::Mcx];

    /// The short code used in settings, files and the database.
    pub fn code(self) -> &'static str {
        match self {
            Self::NseCash => "NSECM",
            Self::NseFo => "NSEFO",
            Self::NseCurrency => "NSECD",
            Self::BseCash => "BSECM",
            Self::BseFo => "BSEFO",
            Self::Mcx => "MCX",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::NseCash => "NSE cash",
            Self::NseFo => "NSE F&O",
            Self::NseCurrency => "NSE currency",
            Self::BseCash => "BSE cash",
            Self::BseFo => "BSE F&O",
            Self::Mcx => "MCX",
        }
    }

    pub fn exchange(self) -> Exchange {
        match self {
            Self::NseCash | Self::NseFo | Self::NseCurrency => Exchange::Nse,
            Self::BseCash | Self::BseFo => Exchange::Bse,
            Self::Mcx => Exchange::Mcx,
        }
    }
}

impl fmt::Display for Segment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl FromStr for Segment {
    type Err = UnknownSegment;

    fn from_str(code: &str) -> Result<Self, UnknownSegment> {
        Self::ALL.into_iter().find(|s| s.code() == code).ok_or_else(|| UnknownSegment(code.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_reads_back() {
        for s in Segment::ALL {
            assert_eq!(s.code().parse(), Ok(s));
        }
        assert!("NSE".parse::<Segment>().is_err());
    }
}
