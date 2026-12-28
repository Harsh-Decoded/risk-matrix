//! One look at the positions: what every client whose figures changed has over a limit.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use jiff::civil::Date;
use kernel::Segment;
use positions::{Kind, Live, TotalOf, Totals};
use reference::{Funds, Snapshot};

use crate::application::margins::MarginsInUse;
use crate::domain::client::{Checked, ClientFigures, HeldPosition, OfUnderlying, Sums, check};
use crate::domain::limit::Limits;

/// What the checks go by besides the positions.
pub struct Basis {
    pub snapshot: Arc<Snapshot>,
    pub day: Date,
    pub limits: Limits,
    pub funds: Funds,
    /// The versions of the limits and of the funds.
    pub versions: (i64, i64),
}

/// What one look at the positions found.
pub struct Round {
    /// The positions' count of changes when they were looked at.
    pub changes: u64,
    pub clients: Vec<(Arc<str>, Checked)>,
    /// All clients, when all were checked.
    pub everybody: Option<HashSet<Arc<str>>>,
}

/// Checks the clients whose figures changed after the count of changes was `seen`, all of them when it is zero, and those
/// with another margin than before. The positions may have gone on to the next day since the basis was read.
pub fn check_changed(
    live: &Live,
    basis: &Basis,
    seen: u64,
    (before, margins): (&MarginsInUse, &MarginsInUse),
) -> Option<Round> {
    if live.day() != basis.day {
        return None;
    }
    let changes = live.changes();
    // other positions were put in place of those that were counted before
    let seen = if changes < seen || margins.differ_for_everybody(before) { 0 } else { seen };
    let moved: HashSet<&Arc<str>> = live.changed_since(seen).map(|(client, _)| client).collect();
    let is_new = |client: &Arc<str>| moved.contains(client) || margins.differ_for(client, before);
    let checked = live.changed_since(0).filter(|(client, _)| is_new(client)).map(|(client, account)| {
        let figures = figures(live, basis, client, margins);
        let limits = basis.limits.of_client(client, account.map(|a| &**a));
        (Arc::clone(client), check(&figures, &limits))
    });
    let clients: Vec<_> = checked.collect();
    let everybody = (seen == 0).then(|| clients.iter().map(|(who, _)| Arc::clone(who)).collect());
    Some(Round { changes, clients, everybody })
}

fn figures<'a>(live: &'a Live, basis: &'a Basis, client: &Arc<str>, margins: &MarginsInUse) -> ClientFigures<'a> {
    let sums = |of: TotalOf| live.total(&of).map(sums).unwrap_or_default();
    let mut segments: BTreeMap<Segment, Sums> = BTreeMap::new();
    let mut open_interest: BTreeMap<i64, i64> = BTreeMap::new();
    let mut positions = Vec::new();
    for view in live.positions_of(client) {
        let holding = view.holding;
        if (holding.carried, holding.bought, holding.sold) == (0, 0, 0) {
            continue;
        }
        let (contract, segment, net) = (view.contract, view.segment, holding.net());
        segments.entry(segment).or_insert_with(|| sums(TotalOf::Segment(Arc::clone(client), segment)));
        if Kind::of(&contract.identity) != Kind::Share {
            *open_interest.entry(contract.underlying_id).or_default() += net.saturating_abs();
        }
        positions.push(HeldPosition { contract, segment, net });
    }
    let symbol = |id| live.snapshot().underlyings.get(&id).map_or("?", |u| u.symbol.as_str());
    ClientFigures {
        client: Arc::clone(client),
        funds: basis.funds.by_client.get(&**client).map(|f| f.total()),
        margin: margins.of_client(client, !positions.is_empty()),
        total: sums(TotalOf::Client(Arc::clone(client))),
        segments: segments.into_iter().collect(),
        positions,
        open_interest: open_interest
            .into_iter()
            .map(|(id, quantity)| OfUnderlying { id, symbol: symbol(id), quantity })
            .collect(),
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
mod tests {
    use std::time::{Duration, Instant};

    use jiff::civil::date;
    use kernel::ist;
    use market_data::{Greeks, Mark, Market, News, Quote, VolatilityFrom};
    use positions::{Opening, OpeningLine};
    use reference::{
        Client, ClientFunds, ClientStatus, ClosingPrices, Contract, DayState, Identity, SegmentDay, Side, Terms,
    };
    use rust_decimal::{Decimal, dec};

    use super::*;
    use crate::domain::limit::{Limit, Limited, Scope};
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
        (live, market, Basis { snapshot, day: DAY, limits: Limits::new(limits), funds, versions: (1, 1) })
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

    fn look(live: &Live, basis: &Basis, seen: u64) -> Option<Round> {
        let margins = MarginsInUse::default();
        check_changed(live, basis, seen, (&margins, &margins))
    }

    fn codes(round: &Round) -> Vec<&str> {
        round.clients.iter().map(|(who, _)| &**who).collect()
    }

    #[test]
    fn only_a_client_whose_figures_changed_is_checked_again() {
        // C0 holds the contracts 0 and 47, C1 the contracts 10 and 57
        let (mut live, market, mut basis) = desk(2, 100, 4);
        live.revalue(&market);
        let first = look(&live, &basis, 0).unwrap();
        assert_eq!((codes(&first), first.everybody.as_ref().unwrap().len()), (vec!["C0", "C1"], 2));
        live.revalue(&market);
        let nothing = look(&live, &basis, first.changes).unwrap();
        assert!(nothing.clients.is_empty() && nothing.everybody.is_none());
        price(&market, 57, dec!(20), 1);
        live.revalue(&market);
        let second = look(&live, &basis, first.changes).unwrap();
        assert_eq!(codes(&second), ["C1"]);
        assert_eq!(second.clients[0].1.findings.len(), 1);
        basis.day = DAY.tomorrow().unwrap();
        assert!(look(&live, &basis, 0).is_none(), "the positions are of another day");
    }

    #[test]
    fn e3_one_position_without_a_price_puts_the_sum_in_doubt() {
        let doubtful = |in_doubt| sums(&Totals { in_doubt, ..Totals::default() }).in_doubt;
        assert_eq!((doubtful(0), doubtful(1)), (false, true));
    }

    /// For the real figure: cargo test --release -p limits --lib within -- --nocapture
    #[test]
    fn a3_one_price_in_twenty_is_revalued_and_checked_for_50_000_positions_within_50_milliseconds() {
        let contracts = 5_000;
        let (mut live, market, basis) = desk(500, contracts, 50_000);
        live.revalue(&market);
        let now = ist::at(DAY, 10, 0);
        let (mut tracker, mut seen) = (Tracker::default(), 0);
        let (mut longest, mut alerts) = (Duration::ZERO, 0);
        for round in 0..20 {
            for id in (round..contracts).step_by(20) {
                price(&market, id, Decimal::new(4_000 + id + round, 2), round + 1);
            }
            let started = Instant::now();
            assert_eq!(live.revalue(&market), 50_000 / 20);
            let found = look(&live, &basis, seen).unwrap();
            seen = found.changes;
            assert!(found.clients.len() > 100);
            for (who, checked) in found.clients {
                alerts += tracker.see(&who, checked, now).len();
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
