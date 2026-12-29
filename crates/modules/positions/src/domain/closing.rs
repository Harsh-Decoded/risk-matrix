//! What everybody held at the end of a day and what the day brought, from what is stored: the opening positions, the
//! trades and the closing prices.

use std::collections::{HashMap, HashSet};
use std::ops::AddAssign;
use std::sync::Arc;

use kernel::Segment;
use reference::{ClientStatus, ClosingPrices, Contract, Identity, Snapshot};
use rust_decimal::Decimal;
use trades::{Gaps, TradeChange};

use crate::domain::live::{Live, PositionView};
use crate::domain::opening::Opening;
use crate::domain::price::{ValuationPrice, ended_at, previous_price};

/// As many as the database keeps.
const DECIMALS: u32 = 6;

/// In rupees.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Gains {
    pub day: Decimal,
    /// Of the day's trades alone.
    pub trades: Decimal,
    /// Since the start of the month.
    pub month: Decimal,
}

impl AddAssign for Gains {
    fn add_assign(&mut self, other: Self) {
        self.day += other.day;
        self.trades += other.trades;
        self.month += other.month;
    }
}

/// One contract of one client at the end of a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedPosition {
    pub client: String,
    pub contract: i64,
    /// Below zero when sold.
    pub quantity: i64,
    /// On this day.
    pub bought: i64,
    pub sold: i64,
    /// Since the start of the month less what was received, in the currency of the contract.
    pub paid: Decimal,
    /// `None` when nobody knows the end price.
    pub price: Option<Decimal>,
    /// `None` when the end price, the price it started from or the rate of its currency is not known.
    pub gains: Option<Gains>,
}

/// The sums of a client in one segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedClient {
    pub client: String,
    pub gains: Gains,
    /// False when a price, a trade or an opening position is known to be missing.
    pub is_complete: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClosedSegment {
    /// By client and contract.
    pub positions: Vec<ClosedPosition>,
    pub clients: Vec<ClosedClient>,
}

/// `trades` and `gaps` are those of the day, and `closings` the closing prices of the segment on it.
pub fn close(
    snapshot: &Arc<Snapshot>,
    segment: Segment,
    opening: &Opening,
    trades: &[TradeChange],
    gaps: &Gaps,
    closings: &HashMap<i64, ClosingPrices>,
) -> ClosedSegment {
    let mut live = Live::new(Arc::clone(snapshot), opening, trades, gaps, None);
    live.revalue_at(|contract| end_price(contract, closings.get(&contract.id)));
    let book = Arc::clone(live.book());
    let has_every_source = book.missing_sources.is_empty();
    let mut out = ClosedSegment::default();
    for client in &book.clients {
        let views = live.positions_of(&client.client);
        let positions = views.iter().filter(|v| v.segment == segment).filter_map(|v| closed(&client.client, v));
        let positions: Vec<ClosedPosition> = positions.collect();
        // somebody without a position has no result, unless it could be that one is missing
        if positions.is_empty() && client.complete && has_every_source {
            continue;
        }
        let mut gains = Gains::default();
        positions.iter().filter_map(|p| p.gains).for_each(|g| gains += g);
        // under a code that nobody has stands something that belongs to somebody else
        let is_known = client.complete && !client.pending && has_every_source;
        let is_complete = is_known && positions.iter().all(|p| p.gains.is_some());
        out.clients.push(ClosedClient { client: client.client.to_string(), gains, is_complete });
        out.positions.extend(positions);
    }
    if !has_every_source {
        // nobody knows whose trades are missing, so nobody's day is complete
        let seen: HashSet<&str> = book.clients.iter().map(|c| &*c.client).collect();
        let others = snapshot.clients.iter().filter(|c| c.status != ClientStatus::Closed && !seen.contains(&*c.code));
        out.clients.extend(others.map(|c| ClosedClient {
            client: c.code.clone(),
            gains: Gains::default(),
            is_complete: false,
        }));
        out.clients.sort_unstable_by(|a, b| a.client.cmp(&b.client));
    }
    out
}

/// The price from which the next day's MTM starts, so that the results of the days add up. A share that nobody traded
/// keeps the price it started with.
fn end_price(contract: &Contract, closing: Option<&ClosingPrices>) -> Option<ValuationPrice> {
    let is_share = matches!(contract.identity, Identity::Cash { .. });
    let before = || previous_price(contract).filter(|_| is_share);
    closing.and_then(|closing| ended_at(&contract.identity, closing)).or_else(before)
}

/// `None` for what a trade that was taken back left behind.
fn closed(client: &str, view: &PositionView<'_>) -> Option<ClosedPosition> {
    let (holding, figures) = (view.holding, view.figures);
    let paid = view.paid().round_dp(DECIMALS);
    if holding.is_empty() && paid.is_zero() {
        return None;
    }
    let gains = figures.money.filter(|_| !figures.in_doubt).map(|m| Gains {
        day: m.day_mtm.round_dp(DECIMALS),
        trades: m.trades_mtm.round_dp(DECIMALS),
        month: m.month_mtm.round_dp(DECIMALS),
    });
    Some(ClosedPosition {
        client: client.into(),
        contract: view.contract.id,
        quantity: holding.net(),
        bought: holding.bought,
        sold: holding.sold,
        paid,
        price: view.mark.price.map(|p| p.price),
        gains,
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Date, date};
    use reference::{Client, ClientStatus, DayState, SegmentDay, Side as OptionSide, Terms, TradeId};
    use rust_decimal::dec;
    use trades::{Side, Standing, WaitingLine};

    use super::*;
    use crate::domain::opening::OpeningLine;

    const DAY: Date = date(2026, 12, 29);
    const FUTURE: i64 = 1;
    const OPTION: i64 = 2;
    const SHARE: i64 = 3;

    fn contract(id: i64, identity: Identity, start: Option<Decimal>) -> Contract {
        let closing = start.map(|p| ClosingPrices { close: Some(p), settlement: Some(p), ..Default::default() });
        let terms = Terms {
            token: id,
            name: None,
            lot_size: 1,
            multiplier: Decimal::ONE,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        };
        Contract { id, identity, terms, underlying_id: 1, closing }
    }

    fn snapshot() -> Arc<Snapshot> {
        starting_at(dec!(200))
    }

    /// The future starts the day at this price.
    fn starting_at(price: Decimal) -> Arc<Snapshot> {
        let symbol = || "INDEX".to_string();
        let option = Identity::Option { symbol: symbol(), expiry: DAY, strike: dec!(100), side: OptionSide::Call };
        let derivatives = vec![
            contract(FUTURE, Identity::Future { symbol: symbol(), expiry: date(2027, 1, 27) }, Some(price)),
            contract(OPTION, option, Some(dec!(12))),
        ];
        let share = Identity::Cash { symbol: "SHARE".into(), series: Some("EQ".into()) };
        let day = |contracts| SegmentDay::new(DAY, DayState::Ready, contracts);
        let client = |code: &str| Client {
            code: code.into(),
            name: String::new(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: None,
            trade_ids: vec![TradeId::everywhere(&format!("{code}-id"))],
        };
        Arc::new(Snapshot {
            days: [
                (Segment::NseFo, day(derivatives)),
                (Segment::NseCash, day(vec![contract(SHARE, share, Some(dec!(50)))])),
            ]
            .into(),
            clients: vec![client("C1"), client("C2")],
            ..Snapshot::default()
        })
    }

    fn opening(lines: &[(&str, i64, i64, Decimal)]) -> Opening {
        let line = |(client, contract, quantity, cost): &(&str, i64, i64, Decimal)| OpeningLine {
            client: client.to_string(),
            contract: *contract,
            quantity: *quantity,
            cost: *cost,
        };
        Opening { day: DAY, lines: lines.iter().map(line).collect(), booked: vec![], unrecognised: vec![] }
    }

    fn trade(id: i64, contract: i64, side: Side, quantity: i64, price: Decimal) -> TradeChange {
        let (day, trade_id) = (DAY, "C1-id".to_string());
        TradeChange { number: id, id, day, contract, trade_id, side, quantity, price, standing: Standing::Counts }
    }

    fn prices(all: &[(i64, Decimal, Decimal)]) -> HashMap<i64, ClosingPrices> {
        let one = |(id, close, settlement): &(i64, Decimal, Decimal)| {
            (*id, ClosingPrices { close: Some(*close), settlement: Some(*settlement), ..Default::default() })
        };
        all.iter().map(one).collect()
    }

    #[test]
    fn r10_a_future_ends_at_its_settlement_price_and_the_result_is_that_of_the_whole_day() {
        let opening = opening(&[("C1", FUTURE, 10, dec!(1900))]);
        let trades = [trade(1, FUTURE, Side::Sell, 4, dec!(207))];
        let prices = prices(&[(FUTURE, dec!(209), dec!(210))]);
        let out = close(&snapshot(), Segment::NseFo, &opening, &trades, &Gaps::default(), &prices);
        let gains = Gains { day: dec!(88), trades: dec!(-12), month: dec!(188) };
        let expected = ClosedPosition {
            client: "C1".into(),
            contract: FUTURE,
            quantity: 6,
            bought: 0,
            sold: 4,
            paid: dec!(1072),
            price: Some(dec!(210)),
            gains: Some(gains),
        };
        assert_eq!(out.positions, [expected]);
        assert_eq!(out.clients, [ClosedClient { client: "C1".into(), gains, is_complete: true }]);
    }

    #[test]
    fn r8_a_segment_is_closed_without_the_others() {
        let opening = opening(&[("C1", FUTURE, 10, dec!(1900)), ("C2", SHARE, 5, dec!(250))]);
        let prices = prices(&[(SHARE, dec!(51), dec!(51))]);
        let out = close(&snapshot(), Segment::NseCash, &opening, &[], &Gaps::default(), &prices);
        assert_eq!(out.positions.iter().map(|p| (p.client.as_str(), p.contract)).collect::<Vec<_>>(), [("C2", SHARE)]);
        assert_eq!(out.clients.len(), 1);
    }

    #[test]
    fn r13_without_an_end_price_there_is_no_result_and_the_client_is_incomplete() {
        let opening = opening(&[("C1", FUTURE, 10, dec!(1900)), ("C1", OPTION, 5, dec!(50))]);
        let prices = prices(&[(OPTION, dec!(15), dec!(15))]);
        let out = close(&snapshot(), Segment::NseFo, &opening, &[], &Gaps::default(), &prices);
        assert_eq!((out.positions[0].price, out.positions[0].gains), (None, None));
        let gains = Gains { day: dec!(15), trades: dec!(0), month: dec!(25) };
        assert_eq!(out.clients, [ClosedClient { client: "C1".into(), gains, is_complete: false }]);
    }

    #[test]
    fn r13_a_share_that_nobody_traded_ends_where_it_started() {
        let opening = opening(&[("C1", SHARE, 5, dec!(240))]);
        let out = close(&snapshot(), Segment::NseCash, &opening, &[], &Gaps::default(), &HashMap::new());
        assert_eq!(out.positions[0].price, Some(dec!(50)));
        assert_eq!(out.positions[0].gains, Some(Gains { month: dec!(10), ..Gains::default() }));
        assert!(out.clients[0].is_complete);
    }

    #[test]
    fn r13_a_line_that_waits_for_its_contract_makes_its_client_incomplete() {
        let opening = opening(&[("C1", SHARE, 5, dec!(250)), ("C2", SHARE, 5, dec!(250))]);
        let gaps = Gaps { waiting: vec![WaitingLine { segment: None, trade_id: "C2-id".into() }], sources: vec![] };
        let prices = prices(&[(SHARE, dec!(51), dec!(51))]);
        let out = close(&snapshot(), Segment::NseCash, &opening, &[], &gaps, &prices);
        assert_eq!(out.clients.iter().map(|c| c.is_complete).collect::<Vec<_>>(), [true, false]);
        let gaps = Gaps { waiting: vec![], sources: vec!["one".into()] };
        let out = close(&snapshot(), Segment::NseCash, &opening, &[], &gaps, &prices);
        assert!(out.clients.iter().all(|c| !c.is_complete), "nobody knows whose trades are missing");
    }

    #[test]
    fn r13_a_client_without_a_position_is_incomplete_when_one_may_be_missing() {
        let of_the_day = |opening: &Opening, gaps: &Gaps| {
            let out = close(&snapshot(), Segment::NseCash, opening, &[], gaps, &prices(&[(SHARE, dec!(51), dec!(51))]));
            out.clients.into_iter().map(|c| (c.client, c.gains.day, c.is_complete)).collect::<Vec<_>>()
        };
        let incomplete = |code: &str| (code.to_string(), dec!(0), false);
        let nothing = opening(&[]);
        assert_eq!(of_the_day(&nothing, &Gaps::default()), []);
        let waiting = vec![WaitingLine { segment: None, trade_id: "C2-id".into() }];
        assert_eq!(of_the_day(&nothing, &Gaps { waiting, sources: vec![] }), [incomplete("C2")]);
        let sources = Gaps { waiting: vec![], sources: vec!["one".into()] };
        assert_eq!(of_the_day(&nothing, &sources), [incomplete("C1"), incomplete("C2")]);
    }

    #[test]
    fn r13_positions_under_a_code_that_nobody_has_are_incomplete() {
        let opening = opening(&[("C1", SHARE, 5, dec!(250)), ("NEW", SHARE, 5, dec!(250))]);
        let prices = prices(&[(SHARE, dec!(51), dec!(51))]);
        let out = close(&snapshot(), Segment::NseCash, &opening, &[], &Gaps::default(), &prices);
        let complete: Vec<_> = out.clients.iter().map(|c| (c.client.as_str(), c.is_complete)).collect();
        assert_eq!(complete, [("C1", true), ("NEW", false)]);
    }

    #[test]
    fn a2_the_results_of_the_days_add_up_to_the_month() {
        let first = opening(&[("C1", FUTURE, 10, dec!(2000))]);
        let trades = [trade(1, FUTURE, Side::Buy, 3, dec!(203.35)), trade(2, FUTURE, Side::Sell, 20, dec!(204.05))];
        let ends = prices(&[(FUTURE, dec!(0), dec!(201.7))]);
        let day_1 = close(&snapshot(), Segment::NseFo, &first, &trades, &Gaps::default(), &ends);

        let held = &day_1.positions[0];
        let second = opening(&[("C1", FUTURE, held.quantity, held.paid)]);
        let trades = [trade(3, FUTURE, Side::Buy, 7, dec!(199.95))];
        let ends = prices(&[(FUTURE, dec!(0), dec!(198.4))]);
        let day_2 = close(&starting_at(dec!(201.7)), Segment::NseFo, &second, &trades, &Gaps::default(), &ends);
        let (one, two) = (day_1.clients[0].gains, day_2.clients[0].gains);
        assert_eq!(one.day + two.day, two.month);
        assert_eq!(day_2.positions[0].quantity, 0);
    }
}
