//! What the clearing corporation counts as open: of a stock over all exchanges, and of each client. Everything counts in
//! futures, an option at its delta.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use jiff::civil::Date;
use kernel::Segment;
use reference::Snapshot;
use rust_decimal::{Decimal, dec};

/// From this share of its market-wide limit a stock is close to a ban, which begins above 95 %.
const NEAR: Decimal = dec!(90);

/// One stock at the end of a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketLine {
    pub symbol: String,
    pub quantity: i64,
    /// Above zero.
    pub market_wide_limit: i64,
}

impl MarketLine {
    /// In % of the market-wide limit.
    pub fn share(&self) -> Decimal {
        Decimal::from(self.quantity) * Decimal::ONE_HUNDRED / Decimal::from(self.market_wide_limit)
    }

    pub fn is_near_a_ban(&self) -> bool {
        self.share() >= NEAR
    }
}

/// The most that the whole market may hold.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarketWide {
    /// The day that the limits are of.
    pub of: Option<Date>,
    /// By underlying. An index has none.
    pub limits: HashMap<i64, Decimal>,
}

impl MarketWide {
    /// `underlyings` has the underlying of each symbol.
    pub fn new(of: Date, lines: &[MarketLine], underlyings: &HashMap<&str, i64>) -> Self {
        let limit = |line: &MarketLine| Some((*underlyings.get(&*line.symbol)?, Decimal::from(line.market_wide_limit)));
        Self { of: Some(of), limits: lines.iter().filter_map(limit).collect() }
    }
}

/// Who got a list of clients.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Member {
    Clearing,
    Trading,
}

impl Member {
    /// Used in the database.
    pub fn code(self) -> &'static str {
        match self {
            Self::Clearing => "clearing",
            Self::Trading => "trading",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [Self::Clearing, Self::Trading].into_iter().find(|m| m.code() == code)
    }
}

/// One client in one underlying.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeltaLine {
    pub trade_id: String,
    pub symbol: String,
    /// Below zero when sold.
    pub quantity: Decimal,
}

/// The delta open interest of every client.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeltaOpenInterest {
    /// The day that the lists are of.
    pub of: Option<Date>,
    /// By client, then by underlying.
    pub clients: HashMap<Arc<str>, BTreeMap<i64, Decimal>>,
    /// Lines of clients or underlyings that nobody knows.
    pub unknown: usize,
}

impl DeltaOpenInterest {
    /// `underlyings` has the underlying of each symbol. The clearing member's figure counts before the trading member's.
    pub fn new(of: Date, lines: &[(Member, DeltaLine)], snapshot: &Snapshot, underlyings: &HashMap<&str, i64>) -> Self {
        let mut owners: HashMap<&str, &str> = HashMap::new();
        for client in &snapshot.clients {
            owners.entry(&client.code).or_insert(&client.code);
        }
        // a trade ID counts before a code, and one for this segment alone before one for all
        for segment in [None, Some(Segment::NseFo)] {
            for client in &snapshot.clients {
                for id in client.trade_ids.iter().filter(|id| id.segment == segment) {
                    owners.insert(&id.id, &client.code);
                }
            }
        }
        let mut out = Self { of: Some(of), ..Self::default() };
        let mut sums: HashMap<(&str, i64), [Option<Decimal>; 2]> = HashMap::new();
        for (member, line) in lines {
            let (Some(client), Some(underlying)) =
                (owners.get(line.trade_id.as_str()), underlyings.get(line.symbol.as_str()))
            else {
                out.unknown += 1;
                continue;
            };
            let place = usize::from(*member == Member::Trading);
            *sums.entry((client, *underlying)).or_default()[place].get_or_insert_default() += line.quantity;
        }
        for ((client, underlying), [clearing, trading]) in sums {
            let Some(quantity) = clearing.or(trading) else { continue };
            out.clients.entry(client.into()).or_default().insert(underlying, quantity);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reference::{Client, ClientStatus, TradeId};

    use super::*;

    #[test]
    fn r23_a_stock_is_near_a_ban_from_90_percent() {
        let of = |quantity| MarketLine { symbol: "ALPHA".into(), quantity, market_wide_limit: 1000 };
        assert_eq!((of(899).is_near_a_ban(), of(900).is_near_a_ban(), of(955).share()), (false, true, dec!(95.5)));
    }

    #[test]
    fn r24_the_clearing_members_figure_counts_before_the_trading_members() {
        let client = |code: &str, ids: Vec<TradeId>| Client {
            code: code.into(),
            name: String::new(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: None,
            trade_ids: ids,
        };
        let in_futures = TradeId { id: "X9".into(), segment: Some(Segment::NseFo) };
        let clients = vec![client("C1", vec![TradeId::everywhere("X1"), in_futures]), client("C2", vec![])];
        let snapshot = Snapshot { clients, ..Snapshot::default() };
        let line = |member, id: &str, symbol: &str, quantity| {
            (member, DeltaLine { trade_id: id.into(), symbol: symbol.into(), quantity })
        };
        let lines = [
            line(Member::Trading, "X1", "ALPHA", dec!(5)),
            line(Member::Clearing, "X1", "ALPHA", dec!(70)),
            line(Member::Clearing, "X9", "ALPHA", dec!(-20)),
            line(Member::Trading, "C2", "ALPHA", dec!(-3)),
            line(Member::Trading, "C3", "ALPHA", dec!(1)),
            line(Member::Trading, "C2", "BETA", dec!(1)),
        ];
        let all = DeltaOpenInterest::new(date(2026, 12, 29), &lines, &snapshot, &HashMap::from([("ALPHA", 7)]));
        assert_eq!(all.clients[&Arc::from("C1")], BTreeMap::from([(7, dec!(50))]));
        assert_eq!(all.clients[&Arc::from("C2")], BTreeMap::from([(7, dec!(-3))]));
        assert_eq!(all.unknown, 2);
    }
}
