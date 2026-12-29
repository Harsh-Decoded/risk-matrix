//! What a check can find, and the alert that comes of it.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use jiff::Timestamp;
use kernel::Segment;

use crate::domain::index_options::limits::{IndexLook, IndexSide};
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
    /// Futures or options in a stock that is banned. It is a breach when somebody adds to them.
    Banned,
    /// Somebody added to them on the trading day before.
    AddedInBan,
    /// The options of one index are worth more than the exchanges or the desk allow.
    IndexOptions(IndexSide, IndexLook),
    /// A rule of the desk, by its permanent number.
    Rule(i64),
    /// A share of which every purchase has to be paid for and every sale delivered.
    TradeForTrade,
    /// An option was sold for less than whoever has it gets for exercising it.
    SoldBelowWorth,
    /// Trades came in under an ID that belongs to no client.
    UnknownClient,
    /// Somebody who is no client any more has positions or trades.
    ClosedClient,
    /// The same client was on both sides of a trade.
    SelfTrade,
    /// Two clients were.
    CrossTrade,
}

/// Checks that run together. What one of them does not find any more says nothing about the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Area {
    /// Client by client.
    Client,
    /// Stocks in the ban period, by tax number.
    Bans,
    /// Options of an index while the exchanges look at random moments, by tax number.
    IndexOptions,
    /// What is left of them when the day ends.
    IndexOptionsAtTheEnd,
    /// Trades with the desk's own clients on both sides.
    BothSides,
}

impl Reason {
    /// Used in the database.
    pub fn code(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Rule(id) => return Cow::Owned(format!("rule {id}")),
            Self::Limit(limited) => limited.code(),
            Self::FundsMissing => "funds_missing",
            Self::Banned => "banned",
            Self::AddedInBan => "added_in_ban",
            Self::IndexOptions(IndexSide::Net, IndexLook::DuringTheDay) => "index_net",
            Self::IndexOptions(IndexSide::Long, IndexLook::DuringTheDay) => "index_long",
            Self::IndexOptions(IndexSide::Short, IndexLook::DuringTheDay) => "index_short",
            Self::IndexOptions(IndexSide::Net, IndexLook::EndOfDay) => "index_net_at_the_end",
            Self::IndexOptions(IndexSide::Long, IndexLook::EndOfDay) => "index_long_at_the_end",
            Self::IndexOptions(IndexSide::Short, IndexLook::EndOfDay) => "index_short_at_the_end",
            Self::TradeForTrade => "trade_for_trade",
            Self::SoldBelowWorth => "sold_below_worth",
            Self::UnknownClient => "unknown_client",
            Self::ClosedClient => "closed_client",
            Self::SelfTrade => "self_trade",
            Self::CrossTrade => "cross_trade",
        })
    }

    /// All but the limits and the rules of the desk.
    fn others() -> impl Iterator<Item = Self> {
        let looks = [IndexLook::DuringTheDay, IndexLook::EndOfDay];
        let of_index = looks.into_iter().flat_map(|look| IndexSide::ALL.map(|side| Self::IndexOptions(side, look)));
        let single = [
            Self::FundsMissing,
            Self::Banned,
            Self::AddedInBan,
            Self::TradeForTrade,
            Self::SoldBelowWorth,
            Self::UnknownClient,
            Self::ClosedClient,
            Self::SelfTrade,
            Self::CrossTrade,
        ];
        single.into_iter().chain(of_index)
    }

    pub fn from_code(code: &str) -> Option<Self> {
        if let Some(id) = code.strip_prefix("rule ") {
            return id.parse().ok().map(Self::Rule);
        }
        let other = Self::others().find(|r| r.code() == code);
        other.or_else(|| Limited::from_code(code).map(Self::Limit))
    }

    pub fn area(self) -> Area {
        match self {
            Self::Limit(_) | Self::FundsMissing | Self::Rule(_) => Area::Client,
            Self::TradeForTrade | Self::SoldBelowWorth | Self::UnknownClient | Self::ClosedClient => Area::Client,
            Self::SelfTrade | Self::CrossTrade => Area::BothSides,
            Self::Banned | Self::AddedInBan => Area::Bans,
            Self::IndexOptions(_, IndexLook::DuringTheDay) => Area::IndexOptions,
            Self::IndexOptions(_, IndexLook::EndOfDay) => Area::IndexOptionsAtTheEnd,
        }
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
    /// The code of the client, or of the broker account whose clients count as one.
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
    /// Worse than others of its severity, so that the desk hears of it although the alert was open before.
    pub is_pressing: bool,
    /// For the desk, with the figures.
    pub message: String,
}

impl Finding {
    /// When this rises, an alert is news again.
    pub fn weight(&self) -> (Severity, bool) {
        (self.severity, self.is_pressing)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    /// Never changes, and no other alert of any day has it.
    pub number: i64,
    pub subject: Subject,
    pub severity: Severity,
    /// The newest figures while it is open.
    pub message: String,
    pub raised_at: Timestamp,
    /// The first time that it was a breach.
    pub breached_at: Option<Timestamp>,
    pub ended_at: Option<Timestamp>,
}

/// That a user has seen an alert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Acknowledgement {
    pub at: Timestamp,
    /// The name of the user.
    pub by: String,
    pub comment: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAlert {
    pub alert: Alert,
    pub acknowledged: Option<Acknowledgement>,
}

impl StoredAlert {
    /// Whether nobody has seen it as bad as it is. A warning that somebody saw and that is a breach now is news again.
    pub fn is_unseen(&self) -> bool {
        self.acknowledged.as_ref().is_none_or(|seen| self.alert.breached_at.is_some_and(|breached| breached > seen.at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_warning_that_somebody_saw_is_news_again_when_it_becomes_a_breach() {
        let at = |second: i64| Timestamp::from_second(1_798_000_000 + second).unwrap();
        let who = Subject { who: "C1".into(), reason: Reason::FundsMissing, about: About::Everything };
        let alert = |breached_at| Alert {
            number: 1,
            subject: who.clone(),
            severity: Severity::Warning,
            message: String::new(),
            raised_at: at(0),
            breached_at,
            ended_at: None,
        };
        let seen = Some(Acknowledgement { at: at(10), by: "somebody".into(), comment: String::new() });
        let unseen = |breached_at, acknowledged| StoredAlert { alert: alert(breached_at), acknowledged }.is_unseen();
        assert!(unseen(None, None));
        assert!(!unseen(None, seen.clone()));
        assert!(!unseen(Some(at(5)), seen.clone()));
        assert!(unseen(Some(at(20)), seen));
    }

    #[test]
    fn what_stands_in_the_database_reads_back() {
        let limits = Limited::ALL.into_iter().map(Reason::Limit);
        for reason in limits.chain(Reason::others()).chain([Reason::Rule(12)]) {
            assert_eq!(Reason::from_code(&reason.code()), Some(reason));
        }
        for about in [About::Everything, About::Segment(Segment::NseFo), About::Underlying(5), About::Contract(-1)] {
            assert_eq!(About::read(&about.to_string()), Some(about));
        }
        for text in ["segment", "segment X", "contract", "somewhere 5"] {
            assert_eq!(About::read(text), None);
        }
    }
}
