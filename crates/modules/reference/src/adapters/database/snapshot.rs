//! Reads the finished day for the calculations.

use std::collections::HashMap;

use jiff::civil::Date;
use kernel::Segment;
use rust_decimal::Decimal;
use sqlx::{Connection, PgConnection};

use super::clients::read_clients;
use super::codes::{self, Code};
use super::contracts::{ContractRow, read_underlyings};
use super::other_names::read_other_names;
use super::{days, to_date};
use crate::domain::closing::ClosingPrices;
use crate::domain::contract::Terms;
use crate::domain::snapshot::{Contract, DayState, SegmentDay, Snapshot};

/// The latest loaded day of each segment, up to `today`. All of it is read at one moment, so a load that ends
/// meanwhile cannot mix two days.
pub async fn read_snapshot(db: &mut PgConnection, today: Date) -> Result<Snapshot, sqlx::Error> {
    let mut tx = db.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY").execute(&mut *tx).await?;
    let version = days::data_version(&mut tx).await?;
    let calendar = days::calendar(&mut tx).await?;
    let latest: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT DISTINCT ON (segment) segment::text, date::text, state::text FROM reference.trading_day
         WHERE state IN ('ready', 'ready_with_gaps') AND date <= $1::date ORDER BY segment, date DESC",
    )
    .bind(today.to_string())
    .fetch_all(&mut *tx)
    .await?;
    let mut segments = HashMap::new();
    for (segment, date, state) in latest {
        let (segment, date, state) = (codes::segment(&segment)?, to_date(&date)?, DayState::from_code(&state)?);
        let closes_of = calendar.previous_trading_day(segment, date);
        segments
            .insert(segment, SegmentDay::new(date, state, read_contracts(&mut tx, segment, date, closes_of).await?));
    }
    let underlyings = read_underlyings(&mut tx).await?.into_iter().collect();
    let clients = read_clients(&mut tx).await?;
    let other_names = read_other_names(&mut tx).await?;
    tx.commit().await?;
    Ok(Snapshot { version, calendar, days: segments, underlyings, clients, other_names })
}

async fn read_contracts(
    db: &mut PgConnection,
    segment: Segment,
    date: Date,
    closes_of: Date,
) -> Result<Vec<Contract>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        contract: ContractRow,
        token: i64,
        name: Option<String>,
        lot_size: i64,
        multiplier: Decimal,
        tick_size: Option<Decimal>,
        units: Decimal,
        asset_code: Option<String>,
        has_closing: bool,
        close: Option<Decimal>,
        previous_close: Option<Decimal>,
        settlement: Option<Decimal>,
        underlying_price: Option<Decimal>,
        open_interest: Option<i64>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT c.id, c.kind::text, c.underlying_id, c.symbol, c.series, c.expiry::text, c.strike, c.side::text,
                v.token, v.name, v.lot_size, v.multiplier, v.tick_size, v.units, v.asset_code,
                p.contract_id IS NOT NULL AS has_closing, p.close, p.previous_close, p.settlement, p.underlying_price, p.open_interest
         FROM reference.contract_version v
         JOIN reference.contract c ON c.id = v.contract_id
         LEFT JOIN reference.daily_close p ON p.contract_id = c.id AND p.trade_date = $3::date
         WHERE v.segment = $1::reference.segment AND v.first_day <= $2::date
               AND (v.last_day IS NULL OR v.last_day >= $2::date)",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .bind(closes_of.to_string())
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|mut r| {
            Ok(Contract {
                id: r.contract.id,
                underlying_id: r.contract.underlying_id,
                identity: r.contract.identity()?,
                terms: Terms {
                    token: r.token,
                    name: r.name,
                    lot_size: r.lot_size,
                    multiplier: r.multiplier,
                    tick_size: r.tick_size,
                    units: r.units,
                    asset_code: r.asset_code,
                },
                closing: r.has_closing.then_some(ClosingPrices {
                    close: r.close,
                    previous_close: r.previous_close,
                    settlement: r.settlement,
                    underlying: r.underlying_price,
                    open_interest: r.open_interest,
                }),
            })
        })
        .collect()
}
