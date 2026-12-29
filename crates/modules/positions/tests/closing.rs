//! How long a full day takes to close, in a real PostgreSQL. For the real figure:
//! cargo test --release -p positions --test closing -- --include-ignored --nocapture

use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::civil::{Date, date};
use kernel::Segment::NseFo;
use positions::{Closing, Opened, OpenedBy, OpeningLine, client_days, close_segment, is_due, store_opening};
use reference::{
    ClosingLine, ClosingPrices, ContractLine, DayState, Identity, Side, Terms, UnderlyingKind, UnderlyingName,
    finish_day, read_snapshot, store_closing_prices, store_contracts,
};
use rust_decimal::{Decimal, dec};
use sqlx::PgPool;

const DAY: Date = date(2026, 12, 29);
const BEFORE: Date = date(2026, 12, 28);
const CONTRACTS: i64 = 5_000;
const CLIENTS: i64 = 500;
const POSITIONS: i64 = 50_000;

fn identity(at: i64) -> Identity {
    let (symbol, expiry) = ("INDEX".to_string(), date(2027, 1, 27));
    Identity::Option { symbol, expiry, strike: (at + 1).into(), side: Side::Call }
}

fn closes(date: Date, price: Decimal) -> Vec<ClosingLine> {
    let prices = ClosingPrices { close: Some(price), settlement: Some(price), ..ClosingPrices::default() };
    let line = |at| ClosingLine { date, identity: identity(at), token: at + 1, isin: None, prices: prices.clone() };
    (0..CONTRACTS).map(line).collect()
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a3_50_000_positions_are_closed_within_ten_seconds(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    let contract = |at| ContractLine {
        identity: identity(at),
        terms: Terms {
            token: at + 1,
            name: None,
            lot_size: 1,
            multiplier: Decimal::ONE,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        },
        underlying: UnderlyingName::Other { kind: UnderlyingKind::Index, symbol: "INDEX".into() },
    };
    sqlx::query(
        "INSERT INTO reference.client (code, name, status, pan)
         SELECT 'C' || to_char(n, 'FM000'), '', 'open', 'AAAAA' || to_char(n, 'FM0000') || 'A'
         FROM generate_series(0, $1 - 1) n",
    )
    .bind(CLIENTS)
    .execute(&mut *db)
    .await
    .unwrap();
    store_contracts(&mut db, NseFo, DAY, &(0..CONTRACTS).map(contract).collect::<Vec<_>>()).await.unwrap();
    store_closing_prices(&mut db, NseFo, BEFORE, &closes(BEFORE, dec!(100))).await.unwrap();
    store_closing_prices(&mut db, NseFo, DAY, &closes(DAY, dec!(101.05))).await.unwrap();
    finish_day(&mut db, DAY, &[(NseFo, DayState::Ready)]).await.unwrap();
    let day = Arc::new(read_snapshot(&mut db, DAY).await.unwrap());
    let ids: Vec<i64> = day.days[&NseFo].contracts().iter().map(|c| c.id).collect();
    let lines = (0..POSITIONS).map(|at| OpeningLine {
        client: format!("C{:03}", at % CLIENTS),
        contract: ids[((at / CLIENTS * 47 + at % CLIENTS * 10) % CONTRACTS) as usize],
        quantity: 75,
        cost: dec!(7123.45),
    });
    store_opening(&mut db, DAY, OpenedBy::Broker, &Opened { lines: lines.collect(), ..Opened::default() })
        .await
        .unwrap();

    let started = Instant::now();
    let due = is_due(&mut db, DAY, NseFo, day.version).await.unwrap().unwrap();
    let closing = close_segment(&mut db, &day, due).await.unwrap();
    let took = started.elapsed();
    println!("{POSITIONS} positions closed in {took:?}");
    assert_eq!(closing, Closing::Done { positions: 50_000, clients: 500, incomplete: 0 });
    let first = &client_days(&mut db, (DAY, DAY), Some(&["C000".into()])).await.unwrap()[0].result.gains;
    assert_eq!((first.day, first.month), (dec!(7875), dec!(100) * (dec!(7578.75) - dec!(7123.45))));
    // the program as it is shipped is several times faster than that of the tests
    let limit = Duration::from_secs(if cfg!(debug_assertions) { 30 } else { 10 });
    assert!(took < limit, "{took:?}");
}
