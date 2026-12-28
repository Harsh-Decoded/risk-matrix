//! How long a burst of prices takes. For the real figure: cargo test --release -p positions --test speed -- --nocapture

use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::civil::date;
use kernel::{Segment, ist};
use market_data::{Greeks, Mark, Market, News, Quote, VolatilityFrom};
use positions::{Live, Opening, OpeningLine, TotalOf};
use reference::{Client, ClientStatus, ClosingPrices, Contract, DayState, Identity, SegmentDay, Side, Snapshot, Terms};
use rust_decimal::Decimal;
use trades::Gaps;

const CLIENTS: i64 = 500;
const CONTRACTS: i64 = 5_000;
const POSITIONS: i64 = 50_000;

fn quote(price: i64) -> Quote {
    let greeks = Greeks {
        volatility: 0.12,
        volatility_from: VolatilityFrom::LastTrade,
        underlying_traded_today: true,
        delta: 0.4312,
        gamma: 0.0021,
        theta: -3.71,
        vega: 7.93,
        theoretical: Decimal::new(price, 2),
    };
    Quote { last: Some(Decimal::new(price, 2)), traded_today: true, greeks: Some(greeks), ..Quote::default() }
}

#[test]
fn a4_one_price_in_twenty_reaches_every_total_of_50_000_positions_within_50_milliseconds() {
    let (day, expiry) = (date(2026, 12, 29), date(2027, 1, 27));
    let contracts = (0..CONTRACTS).map(|id| Contract {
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
        closing: Some(ClosingPrices { settlement: Some(Decimal::new(10_000, 2)), ..ClosingPrices::default() }),
    });
    let clients = (0..CLIENTS).map(|c| Client {
        code: format!("C{c}"),
        name: String::new(),
        status: ClientStatus::Open,
        pan: None,
        broker_account: Some(format!("B{}", c % 5)),
        trade_ids: vec![],
    });
    let days = [(Segment::NseFo, SegmentDay::new(day, DayState::Ready, contracts.collect()))].into();
    let snapshot = Arc::new(Snapshot { version: 1, days, clients: clients.collect(), ..Snapshot::default() });
    let lines = (0..POSITIONS).map(|at| OpeningLine {
        client: format!("C{}", at % CLIENTS),
        contract: (at / CLIENTS * 47 + at % CLIENTS * 10) % CONTRACTS,
        quantity: 75,
        cost: Decimal::new(712_345, 2),
    });
    let opening = Opening { day, lines: lines.collect(), booked: vec![], unrecognised: vec![] };
    let started = Instant::now();
    let mut live = Live::new(Arc::clone(&snapshot), &opening, &[], &Gaps::default(), None);
    println!("{} positions built in {:?}", live.len(), started.elapsed());
    assert_eq!(live.len(), POSITIONS as usize);

    let market = Market::made_up(snapshot, (0..CONTRACTS).map(|id| (id, quote(10_000 + id))));
    let started = Instant::now();
    live.revalue(&market);
    println!("every price: {:?}", started.elapsed());

    let mut longest = Duration::ZERO;
    for round in 0..20 {
        for id in (round..CONTRACTS).step_by(20) {
            let price = Decimal::new(9_000 + id + round, 2);
            let news = News::Trade { token: id, price, mark: Mark::Quantity(round + 1) };
            market.take(Segment::NseFo, &news, ist::at(day, 10, 0));
        }
        let started = Instant::now();
        assert_eq!(live.revalue(&market), POSITIONS as usize / 20);
        longest = longest.max(started.elapsed());
    }
    println!("one price in twenty: {longest:?} at most");
    let started = Instant::now();
    assert_eq!(live.recount(CLIENTS as usize), [], "the totals are exact");
    println!("counting everything again: {:?}", started.elapsed());
    assert!(live.total(&TotalOf::Client("C0".into())).is_some());
    if !cfg!(debug_assertions) {
        assert!(longest < Duration::from_millis(50), "{longest:?}");
    }
}
