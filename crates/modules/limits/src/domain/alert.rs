//! What a check can find, and the alert that comes of it.

use std::fmt;
use std::sync::Arc;

use jiff::Timestamp;
use kernel::Segment;

use crate::domain::limit::Limited;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    /// Somebody should look.
    Warning,
    /// Something is beyond what is allowed.
    Breach,
}

impl Severity {
    /// Used in the database, and it is also what users read.
    pub fn code(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Breach => "breach",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [Self::Warning, Self::Breach].into_iter().find(|s| s.code() == code)
    }
}

/// What was checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Reason {
    Limit(Limited),
    /// Limits need the client's funds and nobody has entered any.
    FundsMissing,
}

impl Reason {
    /// Used in the database.
    pub fn code(self) -> &'static str {
        match self {
            Self::Limit(limited) => limited.code(),
            Self::FundsMissing => "funds_missing",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        if code == Self::FundsMissing.code() {
            return Some(Self::FundsMissing);
        }
        Limited::from_code(code).map(Self::Limit)
    }
}

/// The part of the client's positions that the alert is about. Written to the database in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum About {
    Everything,
    Segment(Segment),
    /// By its permanent number.
    Underlying(i64),
    /// By its permanent number.
    Contract(i64),
}

impl fmt::Display for About {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Everything => Ok(()),
            Self::Segment(segment) => write!(f, "segment {}", segment.code()),
            Self::Underlying(id) => write!(f, "underlying {id}"),
            Self::Contract(id) => write!(f, "contract {id}"),
        }
    }
}

impl About {
    pub fn read(text: &str) -> Option<Self> {
        if text.is_empty() {
            return Some(Self::Everything);
        }
        let (what, which) = text.split_once(' ')?;
        match what {
            "segment" => which.parse().ok().map(Self::Segment),
            "underlying" => which.parse().ok().map(Self::Underlying),
            "contract" => which.parse().ok().map(Self::Contract),
            _ => None,
        }
    }
}

/// While something holds there is one alert for each of these.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Subject {
    /// The client's code.
    pub who: Arc<str>,
    pub reason: Reason,
    pub about: About,
}

impl Subject {
    /// Stands before all others of a client.
    pub fn first_of(who: &Arc<str>) -> Self {
        Self { who: Arc::clone(who), reason: Reason::Limit(Limited::ALL[0]), about: About::Everything }
    }
}

/// What a check finds wrong at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub subject: Subject,
    pub severity: Severity,
    /// For the desk, with the figures.
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub subject: Subject,
    pub severity: Severity,
    /// The newest figures while it is open.
    pub message: String,
    pub raised_at: Timestamp,
    /// The first time that it was a breach.
    pub breached_at: Option<Timestamp>,
    pub ended_at: Option<Timestamp>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_stands_in_the_database_reads_back() {
        let limits = Limited::ALL.into_iter().map(Reason::Limit);
        for reason in limits.chain([Reason::FundsMissing]) {
            assert_eq!(Reason::from_code(reason.code()), Some(reason));
        }
        for about in [About::Everything, About::Segment(Segment::NseFo), About::Underlying(5), About::Contract(-1)] {
            assert_eq!(About::read(&about.to_string()), Some(about));
        }
        for text in ["segment", "segment X", "contract", "somewhere 5"] {
            assert_eq!(About::read(text), None);
        }
    }
}
