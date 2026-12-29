//! One look at the positions: what every client whose figures changed has over a limit.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use jiff::civil::Date;
use kernel::{Check, Segment};
use market_data::Market;
use positions::{Book, Kind, Live, PositionView, TotalOf, Totals};
use reference::{ClientStatus, Funds, Snapshot};
use rust_decimal::Decimal;

use crate::application::index_options::IndexOptions;
use crate::application::margins::MarginsInUse;
use crate::application::rule_figures::Known;
use crate::domain::client::{Checked, ClientFigures, HeldPosition, OfUnderlying, Sums, check};
use crate::domain::limit::{Limited, Limits};
use crate::domain::open_interest::{DeltaOpenInterest, MarketWide};
use crate::domain::rule::Rules;
use crate::domain::rule::figure::Figure;
use crate::domain::summary;
use crate::domain::unusual::{self, Standing};

/// What the checks go by besides the positions.
pub struct Basis {
    pub snapshot: Arc<Snapshot>,
    pub day: Date,
    pub limits: Limits,
    pub rules: Rules,
    pub funds: Funds,
    pub delta_open_interest: DeltaOpenInterest,
    pub market_wide: MarketWide,
    /// The codes of clients who are none any more.
    pub closed: HashSet<String>,
    pub index_options: IndexOptions,
    pub versions: Versions,
}

impl Basis {
    /// How the lists stand, for the status page.
    pub fn checks(&self) -> Vec<Check> {
        let mut out = vec![summary::of_limits(&self.limits, &self.rules, &self.snapshot)];
        out.extend((!self.rules.is_empty()).then(|| summary::of_rules(&self.rules)));
        let need_funds = self.limits.need_funds() || self.rules.need(Figure::needs_funds);
        out.extend(need_funds.then(|| summary::of_funds(&self.funds, self.day)));
        let previous = self.snapshot.calendar.previous_trading_day(Segment::NseFo, self.day);
        if self.limits.need(Limited::DeltaOpenInterest) || self.rules.need(Figure::needs_delta_open_interest) {
            out.push(summary::of_delta_open_interest(&self.delta_open_interest, previous));
        }
        if self.rules.need(Figure::needs_market_wide_limits) {
            out.push(summary::of_market_wide_limits(&self.market_wide, previous));
        }
        out
    }

    pub fn closed(snapshot: &Snapshot) -> HashSet<String> {
        snapshot.clients.iter().filter(|c| c.status == ClientStatus::Closed).map(|c| c.code.clone()).collect()
    }
}

/// Each rises when something in the database changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Versions {
    /// The limits and what is compared with them.
    pub lists: i64,
    pub bans: i64,
    pub funds: i64,
}

/// What one look at the positions found.
pub struct Round {
    pub clients: Vec<(Arc<str>, Checked)>,
    /// All clients, when all were checked.
    pub everybody: Option<HashSet<Arc<str>>>,
    pub seen: Seen,
}

/// What a look went by, so that the next one knows what is new. The default makes everything new.
#[derive(Clone, Default)]
pub struct Seen {
    /// The positions' count of changes.
    pub changes: u64,
    pub margins: MarginsInUse,
    /// Whose positions are not all known.
    pub incomplete: HashSet<Arc<str>>,
}

/// Checks the clients of whom something changed since `before`. The positions may have gone on to the next day since the
/// basis was read, and then there is nothing to check.
pub fn check_changed(
    live: &Live,
    basis: &Basis,
    before: &Seen,
    margins: MarginsInUse,
    market: Option<&Market>,
) -> Option<Round> {
    if live.day() != basis.day {
        return None;
    }
    let book = live.book();
    let incomplete = book.clients.iter().map(|c| &c.client).filter(|c| !has_all_positions(book, c));
    let now = Seen { changes: live.changes(), margins, incomplete: incomplete.cloned().collect() };
    // other positions were put in place of those that were counted before
    let is_all_new = now.changes < before.changes || now.margins.differ_for_everybody(&before.margins);
    let seen = if is_all_new { 0 } else { before.changes };
    let moved: HashSet<&Arc<str>> = live.changed_since(seen).map(|(client, _)| client).collect();
    let is_new = |client: &Arc<str>| {
        moved.contains(client)
            || now.margins.differ_for(client, &before.margins)
            || now.incomplete.contains(client) != before.incomplete.contains(client)
    };
    let (mut clients, mut are_all) = (Vec::new(), true);
    for (client, account) in live.changed_since(0) {
        if !is_new(client) {
            are_all = false;
            continue;
        }
        let account = account.map(|a| &**a);
        let (limits, rules) = (basis.limits.of_client(client, account), basis.rules.of_client(client, account));
        let positions = held_or_traded(live, client);
        let figures = figures(live, basis, client, &positions, &now);
        let mut checked = check(&figures, &limits, rules.iter().any(|r| r.rule.line.figure.needs_funds()));
        let known = Known {
            live,
            figures: &figures,
            positions: &positions,
            margins: &now.margins,
            market_wide: &basis.market_wide,
        };
        known.check(&rules, &mut checked);
        let as_seen: Vec<_> = positions.iter().map(|p| as_seen(p, market)).collect();
        unusual::check(client, standing(live, basis, client), &as_seen, &mut checked);
        if figures.misses_positions {
            checked.unsure.extend(unusual::REASONS);
        }
        clients.push((Arc::clone(client), checked));
    }
    let everybody = are_all.then(|| clients.iter().map(|(who, _)| Arc::clone(who)).collect());
    Some(Round { clients, everybody, seen: now })
}

/// Whether every trade and every opening line of a client is in the positions. While an order system cannot be read,
/// nobody's are certain.
pub fn has_all_positions(book: &Book, client: &str) -> bool {
    book.missing_sources.is_empty() && book.client(client).is_none_or(|c| c.complete)
}

/// A trade that was taken back leaves an empty position behind.
pub fn held_or_traded<'a>(live: &'a Live, client: &str) -> Vec<PositionView<'a>> {
    let mut positions = live.positions_of(client);
    positions.retain(|p| (p.holding.carried, p.holding.bought, p.holding.sold) != (0, 0, 0));
    positions
}

fn standing(live: &Live, basis: &Basis, client: &str) -> Standing {
    if live.client(client).is_some_and(|c| c.pending) {
        Standing::Unknown
    } else if basis.closed.contains(client) {
        Standing::Closed
    } else {
        Standing::Client
    }
}

fn as_seen<'a>(view: &PositionView<'a>, market: Option<&Market>) -> unusual::Seen<'a> {
    let (contract, holding) = (view.contract, view.holding);
    let is_sold_option = Kind::of(&contract.identity) == Kind::Option && holding.net() < 0;
    let price = || {
        let of_today = market.and_then(|m| m.spot(contract.underlying_id));
        of_today.or_else(|| contract.closing.as_ref()?.underlying)
    };
    unusual::Seen {
        held: HeldPosition { contract, segment: view.segment, net: holding.net() },
        bought: holding.bought,
        sold: holding.sold,
        // only a sold option is measured by them, and there can be many positions
        average: is_sold_option.then(|| view.average()).flatten(),
        underlying: is_sold_option.then(price).flatten(),
        rupees: view.rupees_per_unit,
    }
}

pub fn figures<'a>(
    live: &'a Live,
    basis: &'a Basis,
    client: &Arc<str>,
    views: &[PositionView<'a>],
    now: &Seen,
) -> ClientFigures<'a> {
    let sums = |of: TotalOf| live.total(&of).map(sums).unwrap_or_default();
    let mut segments: BTreeMap<Segment, Sums> = BTreeMap::new();
    let mut open_interest: BTreeMap<i64, Decimal> = BTreeMap::new();
    let mut positions = Vec::new();
    for view in views {
        let (contract, segment, net) = (view.contract, view.segment, view.holding.net());
        segments.entry(segment).or_insert_with(|| sums(TotalOf::Segment(Arc::clone(client), segment)));
        if Kind::of(&contract.identity) != Kind::Share {
            *open_interest.entry(contract.underlying_id).or_default() += Decimal::from(net.unsigned_abs());
        }
        positions.push(HeldPosition { contract, segment, net });
    }
    let symbol = |id| live.snapshot().underlyings.get(&id).map_or("?", |u| u.symbol.as_str());
    let of_underlying = |(id, quantity)| OfUnderlying { id, symbol: symbol(id), quantity };
    let of_exchange = basis.delta_open_interest.clients.get(client);
    ClientFigures {
        client: Arc::clone(client),
        funds: basis.funds.by_client.get(&**client).map(|f| f.total()),
        misses_positions: now.incomplete.contains(client),
        margin: now.margins.of_client(client, !positions.is_empty()),
        total: sums(TotalOf::Client(Arc::clone(client))),
        segments: segments.into_iter().collect(),
        positions,
        open_interest: open_interest.into_iter().map(of_underlying).collect(),
        delta_open_interest: of_exchange.into_iter().flatten().map(|(id, q)| of_underlying((*id, *q))).collect(),
    }
}

fn sums(totals: &Totals) -> Sums {
    let money = &totals.money;
    Sums {
        day_mtm: money.day_mtm,
        gross_exposure: money.exposure,
        net_exposure: money.value,
        in_doubt: totals.in_doubt > 0,
    }
}

#[cfg(test)]
impl Basis {
    /// Without anything entered.
    pub fn empty(snapshot: &Arc<Snapshot>, day: Date) -> Self {
        let limits = crate::domain::index_options::limits::IndexLimits::default();
        Self {
            snapshot: Arc::clone(snapshot),
            day,
            limits: Limits::default(),
            rules: Rules::default(),
            funds: Funds::default(),
            delta_open_interest: DeltaOpenInterest::default(),
            market_wide: MarketWide::default(),
            closed: HashSet::new(),
            index_options: IndexOptions::new(snapshot, day, limits, Default::default()),
            versions: Versions::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use jiff::civil::date;
    use kernel::ist;
    use market_data::{Greeks, Mark, Market, News, Quote, VolatilityFrom};
    use positions::{Opening, OpeningLine};
    use reference::{
        Client, ClientFunds, ClientStatus, ClosingPrices, Contract, DayState, Identity, SegmentDay, Side, Terms,
    };
    use rust_decimal::dec;

    use super::*;
    use crate::domain::alert::Area;
    use crate::domain::limit::{Limit, Limited, Scope};
    use crate::domain::rule::Rule;
    use crate::domain::rule::line::RuleLine;
    use crate::domain::tracker::Tracker;

    const DAY: Date = date(2026, 12, 29);

    /// One option per id, and every client holds the same number of them.
    fn desk(clients: i64, contracts: i64, positions: i64) -> (Live, Market, Basis) {
        let expiry = date(2027, 1, 27);
        let of_id = |id: i64| Contract {
            id,
            identity: Identity::Option { symbol: "INDEX".into(), expiry, strike: id.into(), side: Side::Call },
            terms: Terms {
                token: id,
                name: None,
                lot_size: 1,
                multiplier: Decimal::ONE,
                tick_size: None,
                units: Decimal::ONE,
                asset_code: None,
            },
            underlying_id: id % 200,
            closing: Some(ClosingPrices { settlement: Some(dec!(100)), ..ClosingPrices::default() }),
        };
        let client = |c: i64| Client {
            code: format!("C{c}"),
            name: String::new(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: Some(format!("B{}", c % 5)),
            trade_ids: vec![],
        };
        let day = SegmentDay::new(DAY, DayState::Ready, (0..contracts).map(of_id).collect());
        let funds = ClientFunds { ledger: dec!(100000), ad_hoc: dec!(0) };
        let snapshot = Arc::new(Snapshot {
            version: 1,
            days: [(Segment::NseFo, day)].into(),
            clients: (0..clients).map(client).collect(),
            ..Snapshot::default()
        });
        let line = |at: i64| OpeningLine {
            client: format!("C{}", at % clients),
            contract: (at / clients * 47 + at % clients * 10) % contracts,
            quantity: 75,
            cost: dec!(7123.45),
        };
        let lines = (0..positions).map(line).collect();
        let opening = Opening { day: DAY, lines, booked: vec![], unrecognised: vec![] };
        let live = Live::new(Arc::clone(&snapshot), &opening, &[], &Default::default(), None);
        let market = Market::made_up(Arc::clone(&snapshot), (0..contracts).map(|id| (id, quote(dec!(99.99)))));
        let limit =
            |limited, amount| Limit { scope: Scope::Everyone, segment: None, limited, amount, warn_percent: dec!(80) };
        let limits = [
            limit(Limited::Loss, dec!(5)),
            limit(Limited::GrossExposure, dec!(1000000)),
            limit(Limited::Position, dec!(1000)),
            limit(Limited::OpenInterest, dec!(100000)),
        ];
        let funds = Funds { of: Some(DAY), by_client: (0..clients).map(|c| (format!("C{c}"), funds)).collect() };
        (live, market, Basis { limits: Limits::new(limits), funds, ..Basis::empty(&snapshot, DAY) })
    }

    fn quote(price: Decimal) -> Quote {
        let greeks = Greeks {
            volatility: 0.12,
            volatility_from: VolatilityFrom::LastTrade,
            underlying_traded_today: true,
            delta: 0.4312,
            gamma: 0.0021,
            theta: -3.71,
            vega: 7.93,
            theoretical: price,
        };
        Quote { last: Some(price), traded_today: true, greeks: Some(greeks), ..Quote::default() }
    }

    fn price(market: &Market, token: i64, price: Decimal, total: i64) {
        let news = News::Trade { token, price, mark: Mark::Quantity(total) };
        market.take(Segment::NseFo, &news, ist::at(DAY, 10, 0));
    }

    fn look(live: &Live, basis: &Basis, before: &Seen) -> Option<Round> {
        check_changed(live, basis, before, MarginsInUse::default(), None)
    }

    fn codes(round: &Round) -> Vec<&str> {
        round.clients.iter().map(|(who, _)| &**who).collect()
    }

    #[test]
    fn only_a_client_whose_figures_changed_is_checked_again() {
        // C0 holds the contracts 0 and 47, C1 the contracts 10 and 57
        let (mut live, market, mut basis) = desk(2, 100, 4);
        live.revalue(&market);
        let first = look(&live, &basis, &Seen::default()).unwrap();
        assert_eq!((codes(&first), first.everybody.as_ref().unwrap().len()), (vec!["C0", "C1"], 2));
        live.revalue(&market);
        let nothing = look(&live, &basis, &first.seen).unwrap();
        assert!(nothing.clients.is_empty() && nothing.everybody.is_none());
        price(&market, 57, dec!(20), 1);
        live.revalue(&market);
        let second = look(&live, &basis, &first.seen).unwrap();
        assert_eq!(codes(&second), ["C1"]);
        assert_eq!(second.clients[0].1.findings.len(), 1);
        basis.day = DAY.tomorrow().unwrap();
        assert!(look(&live, &basis, &Seen::default()).is_none(), "the positions are of another day");
    }

    #[test]
    fn r12_other_opening_positions_show_who_is_no_longer_there() {
        let (_, _, basis) = desk(2, 100, 4);
        let with = |codes: &[&str], before| {
            let line = |code: &&str| OpeningLine { client: code.to_string(), contract: 1, quantity: 75, cost: dec!(0) };
            let lines = codes.iter().map(line).collect();
            let opening = Opening { day: DAY, lines, booked: vec![], unrecognised: vec![] };
            Live::new(Arc::clone(&basis.snapshot), &opening, &[], &Default::default(), before)
        };
        let wrong = with(&["C0", "X9"], None);
        let first = look(&wrong, &basis, &Seen::default()).unwrap();
        assert_eq!(codes(&first), ["C0", "C1", "X9"]);
        let right = with(&["C0"], Some(&wrong));
        let everybody = look(&right, &basis, &first.seen).unwrap().everybody.unwrap();
        assert_eq!((everybody.len(), everybody.contains("X9")), (2, false));
    }

    #[test]
    fn e3_who_missed_a_trade_is_checked_again_when_it_is_there() {
        let (live, _, basis) = desk(2, 100, 4);
        let mut seen = look(&live, &basis, &Seen::default()).unwrap().seen;
        assert!(look(&live, &basis, &seen).unwrap().clients.is_empty());
        seen.incomplete.insert("C1".into());
        assert_eq!(codes(&look(&live, &basis, &seen).unwrap()), ["C1"]);
    }

    #[test]
    fn e3_while_an_order_system_cannot_be_read_nobody_s_positions_are_certain() {
        let mut book = Book::from_holdings(1, [("C1", vec![])]);
        assert!(has_all_positions(&book, "C1") && has_all_positions(&book, "C2"));
        book.missing_sources.push("One".into());
        assert!(!has_all_positions(&book, "C1") && !has_all_positions(&book, "C2"));
    }

    #[test]
    fn e3_one_position_without_a_price_puts_the_sum_in_doubt() {
        let doubtful = |in_doubt| sums(&Totals { in_doubt, ..Totals::default() }).in_doubt;
        assert_eq!((doubtful(0), doubtful(1)), (false, true));
    }

    fn rule(figure: &'static str, condition: &'static str) -> Rule {
        let field = |name: &str| match name {
            "name" | "figure" => Some(figure),
            "condition" => Some(condition),
            _ => None,
        };
        Rule { id: 1, line: RuleLine::read(field).unwrap() }
    }

    /// For the real figure: cargo test --release -p limits --lib within -- --nocapture
    #[test]
    fn a3_one_price_in_twenty_is_revalued_and_checked_for_50_000_positions_within_50_milliseconds() {
        let contracts = 5_000;
        let (mut live, market, mut basis) = desk(500, contracts, 50_000);
        live.revalue(&market);
        let rules = [
            ("mtm", "< -500000"),
            ("loss_percent", "> 50"),
            ("options_cost", "< -10000000"),
            ("underlying_delta", "> 5000 or < -5000"),
            ("position_mtm", "< -100000"),
        ];
        basis.rules = Rules::new(rules.map(|(figure, condition)| rule(figure, condition)).into(), &basis.snapshot);
        let now = ist::at(DAY, 10, 0);
        let (mut tracker, mut seen) = (Tracker::default(), Seen::default());
        let (mut longest, mut alerts) = (Duration::ZERO, 0);
        for round in 0..20 {
            for id in (round..contracts).step_by(20) {
                price(&market, id, Decimal::new(4_000 + id + round, 2), round + 1);
            }
            let started = Instant::now();
            assert_eq!(live.revalue(&market), 50_000 / 20);
            let found = look(&live, &basis, &seen).unwrap();
            seen = found.seen;
            assert!(found.clients.len() > 100);
            for (who, checked) in found.clients {
                alerts += tracker.see(Area::Client, &who, checked, now).len();
            }
            tracker.settle(now);
            longest = longest.max(started.elapsed());
        }
        println!("one price in twenty, with the checks: {longest:?} at most, {alerts} alerts");
        assert!(alerts > 0);
        if !cfg!(debug_assertions) {
            assert!(longest < Duration::from_millis(50), "{longest:?}");
        }
    }
}
