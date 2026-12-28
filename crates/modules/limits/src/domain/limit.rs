//! The limits that the desk sets, and which of them counts for a client.

use std::collections::HashMap;

use kernel::Segment;
use rust_decimal::Decimal;

/// Below this share of a limit nobody needs a warning, unless the desk says otherwise.
pub const USUAL_WARNING: Decimal = Decimal::from_parts(80, 0, 0, false, 0);

/// Codes of clients and broker accounts.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Scope {
    Client(String),
    BrokerAccount(String),
    Everyone,
}

/// What a figure and its limit are counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    PercentOfFunds,
    Rupees,
    /// As the exchange counts it: shares, lots or contracts.
    Quantity,
}

/// A figure that can have a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Limited {
    /// In % of the funds.
    MarginUsed,
    /// Of the day, in % of the funds.
    Loss,
    /// What all positions are worth, bought and sold added up.
    GrossExposure,
    /// Bought less sold, whichever is more.
    NetExposure,
    /// The open quantity of one contract.
    Position,
    /// The open quantities of one underlying's futures and options added up.
    OpenInterest,
    /// The same in futures, as the clearing corporation counts it.
    DeltaOpenInterest,
}

impl Limited {
    pub const ALL: [Self; 7] = [
        Self::MarginUsed,
        Self::Loss,
        Self::GrossExposure,
        Self::NetExposure,
        Self::Position,
        Self::OpenInterest,
        Self::DeltaOpenInterest,
    ];

    /// Used in the database.
    pub fn code(self) -> &'static str {
        match self {
            Self::MarginUsed => "margin_used",
            Self::Loss => "loss",
            Self::GrossExposure => "gross_exposure",
            Self::NetExposure => "net_exposure",
            Self::Position => "position",
            Self::OpenInterest => "open_interest",
            Self::DeltaOpenInterest => "delta_open_interest",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.code() == code)
    }

    /// The field of a line that sets this limit.
    pub fn field(self) -> &'static str {
        match self {
            Self::MarginUsed => "margin_used_percent",
            Self::Loss => "loss_percent",
            other => other.code(),
        }
    }

    /// For the desk.
    pub fn name(self) -> &'static str {
        match self {
            Self::MarginUsed => "Margin used",
            Self::Loss => "Loss of the day",
            Self::GrossExposure => "Gross exposure",
            Self::NetExposure => "Net exposure",
            Self::Position => "Position in one contract",
            Self::OpenInterest => "Open interest in one underlying",
            Self::DeltaOpenInterest => "Delta open interest in one underlying",
        }
    }

    pub fn unit(self) -> Unit {
        match self {
            Self::MarginUsed | Self::Loss => Unit::PercentOfFunds,
            Self::GrossExposure | Self::NetExposure => Unit::Rupees,
            Self::Position | Self::OpenInterest | Self::DeltaOpenInterest => Unit::Quantity,
        }
    }

    /// Whether one segment alone can have such a limit.
    pub fn is_for_segments(self) -> bool {
        matches!(self, Self::Loss | Self::GrossExposure | Self::NetExposure | Self::Position)
    }

    pub fn needs_funds(self) -> bool {
        self.unit() == Unit::PercentOfFunds
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limit {
    pub scope: Scope,
    /// `None` for all segments together.
    pub segment: Option<Segment>,
    pub limited: Limited,
    /// In %, rupees or contracts, as the figure is.
    pub amount: Decimal,
    /// The share of the limit in % from which there is a warning. Zero for none.
    pub warn_percent: Decimal,
}

/// All limits, by whom they are for.
#[derive(Debug, Clone, Default)]
pub struct Limits {
    clients: HashMap<String, Vec<Limit>>,
    accounts: HashMap<String, Vec<Limit>>,
    everyone: Vec<Limit>,
}

impl Limits {
    pub fn new(limits: impl IntoIterator<Item = Limit>) -> Self {
        let mut out = Self::default();
        for limit in limits {
            let list = match &limit.scope {
                Scope::Client(code) => out.clients.entry(code.clone()).or_default(),
                Scope::BrokerAccount(code) => out.accounts.entry(code.clone()).or_default(),
                Scope::Everyone => &mut out.everyone,
            };
            list.push(limit);
        }
        out
    }

    pub fn len(&self) -> usize {
        self.clients.values().chain(self.accounts.values()).map(Vec::len).sum::<usize>() + self.everyone.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn need_funds(&self) -> bool {
        let lists = self.clients.values().chain(self.accounts.values()).chain([&self.everyone]);
        lists.flatten().any(|l| l.limited.needs_funds())
    }

    /// Whether anybody has a limit on it.
    pub fn need(&self, limited: Limited) -> bool {
        let lists = self.clients.values().chain(self.accounts.values()).chain([&self.everyone]);
        lists.flatten().any(|l| l.limited == limited)
    }

    pub fn of_client<'a>(&'a self, client: &str, account: Option<&str>) -> ClientLimits<'a> {
        let own = self.clients.get(client).map_or(&[][..], Vec::as_slice);
        let of_account = account.and_then(|a| self.accounts.get(a)).map_or(&[][..], Vec::as_slice);
        ClientLimits([own, of_account, &self.everyone])
    }

    /// Codes that have a limit and that `is_known` does not know, each with what it should be.
    pub fn unknown(&self, is_client: impl Fn(&str) -> bool, is_account: impl Fn(&str) -> bool) -> Vec<String> {
        let clients = self.clients.keys().filter(|c| !is_client(c)).map(|c| format!("client {c}"));
        let accounts = self.accounts.keys().filter(|a| !is_account(a)).map(|a| format!("broker account {a}"));
        let mut out: Vec<String> = clients.chain(accounts).collect();
        out.sort_unstable();
        out
    }
}

/// The limits that can count for one client, the closest first.
#[derive(Debug, Clone, Copy)]
pub struct ClientLimits<'a>([&'a [Limit]; 3]);

impl<'a> ClientLimits<'a> {
    /// The limit on a total: of one segment, or with `None` of all together.
    pub fn on_total(&self, limited: Limited, segment: Option<Segment>) -> Option<&'a Limit> {
        self.0.iter().find_map(|limits| limits.iter().find(|l| l.limited == limited && l.segment == segment))
    }

    /// The limit on a single position. One for its segment counts before one for all, if both are equally close.
    pub fn on_position(&self, segment: Segment) -> Option<&'a Limit> {
        let of = |limits: &'a [Limit], segment| {
            limits.iter().find(move |l| l.limited == Limited::Position && l.segment == segment)
        };
        self.0.iter().find_map(|limits| of(limits, Some(segment)).or_else(|| of(limits, None)))
    }

    pub fn have(&self, limited: Limited) -> bool {
        self.0.iter().flat_map(|limits| limits.iter()).any(|l| l.limited == limited)
    }

    pub fn need_funds(&self) -> bool {
        self.0.iter().flat_map(|limits| limits.iter()).any(|l| l.limited.needs_funds())
    }
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;

    fn limit(scope: Scope, segment: Option<Segment>, limited: Limited, amount: Decimal) -> Limit {
        Limit { scope, segment, limited, amount, warn_percent: USUAL_WARNING }
    }

    #[test]
    fn r3_the_closest_limit_that_sets_a_figure_counts() {
        let (client, account) = (Scope::Client("C1".into()), Scope::BrokerAccount("B1".into()));
        let limits = Limits::new([
            limit(Scope::Everyone, None, Limited::Loss, dec!(30)),
            limit(Scope::Everyone, None, Limited::MarginUsed, dec!(90)),
            limit(account, None, Limited::Loss, dec!(20)),
            limit(client, None, Limited::GrossExposure, dec!(5)),
        ]);
        let amount = |client: &str, account: Option<&str>, limited| {
            limits.of_client(client, account).on_total(limited, None).map(|l| l.amount)
        };
        assert_eq!(amount("C1", Some("B1"), Limited::GrossExposure), Some(dec!(5)));
        // the client's own line says nothing about losses
        assert_eq!(amount("C1", Some("B1"), Limited::Loss), Some(dec!(20)));
        assert_eq!(amount("C1", Some("B1"), Limited::MarginUsed), Some(dec!(90)));
        assert_eq!(amount("C2", None, Limited::Loss), Some(dec!(30)));
        assert_eq!(amount("C2", None, Limited::NetExposure), None);
        // a client and a broker account can have the same code
        assert_eq!(amount("B1", None, Limited::Loss), Some(dec!(30)));
        assert_eq!(limits.len(), 4);
    }

    #[test]
    fn r4_totals_and_segments_have_their_own_limits_and_a_position_looks_at_both() {
        let of = |scope: Scope, segment, limited, amount| limit(scope, segment, limited, amount);
        let client = || Scope::Client("C1".into());
        let limits = Limits::new([
            of(Scope::Everyone, None, Limited::Loss, dec!(10)),
            of(Scope::Everyone, Some(Segment::Mcx), Limited::Loss, dec!(5)),
            of(Scope::Everyone, Some(Segment::NseFo), Limited::Position, dec!(100)),
            of(client(), None, Limited::Position, dec!(700)),
            of(client(), Some(Segment::Mcx), Limited::Position, dec!(7)),
        ]);
        let own = limits.of_client("C1", None);
        assert_eq!(own.on_total(Limited::Loss, None).unwrap().amount, dec!(10));
        assert_eq!(own.on_total(Limited::Loss, Some(Segment::Mcx)).unwrap().amount, dec!(5));
        assert!(own.on_total(Limited::Loss, Some(Segment::NseFo)).is_none());
        assert_eq!(own.on_position(Segment::Mcx).unwrap().amount, dec!(7));
        // the client's own limit for all segments is closer than everyone's for this one
        assert_eq!(own.on_position(Segment::NseFo).unwrap().amount, dec!(700));
        assert_eq!(limits.of_client("C2", None).on_position(Segment::NseFo).unwrap().amount, dec!(100));
        assert!(limits.of_client("C2", None).on_position(Segment::Mcx).is_none());
    }

    #[test]
    fn e1_a_limit_for_nobody_we_know_is_named() {
        let limits = Limits::new([
            limit(Scope::Client("C9".into()), None, Limited::Loss, dec!(1)),
            limit(Scope::Client("C1".into()), None, Limited::Loss, dec!(1)),
            limit(Scope::BrokerAccount("B9".into()), None, Limited::Loss, dec!(1)),
        ]);
        assert_eq!(limits.unknown(|c| c == "C1", |_| false), ["broker account B9", "client C9"]);
    }

    #[test]
    fn every_code_reads_back() {
        assert!(Limited::ALL.into_iter().all(|l| Limited::from_code(l.code()) == Some(l)));
    }
}
