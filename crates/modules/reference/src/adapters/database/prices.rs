//! What contracts and indices closed at.

use std::collections::HashMap;

use jiff::civil::Date;
use kernel::{Exchange, Segment};
use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::StoreError;
use super::contracts::read_known;
use crate::domain::changes::{Named, recognise};
use crate::domain::closing::{ClosingLine, ClosingPrices, IndexLine};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosesStored {
    pub stored: usize,
    /// Lines for contracts that no contract file has named.
    pub unknown: usize,
}

/// Replaces the closing prices of `date`.
pub async fn store_closing_prices(
    db: &mut PgConnection,
    segment: Segment,
    date: Date,
    lines: &[ClosingLine],
) -> Result<ClosesStored, StoreError> {
    let stored = read_known(db, segment, date).await?;
    let named: Vec<Named> =
        lines.iter().map(|l| Named { identity: &l.identity, token: l.token, isin: l.isin.as_deref() }).collect();
    let found: Vec<(i64, &ClosingLine)> = recognise(&stored.known, &named)
        .into_iter()
        .zip(lines)
        .filter_map(|(at, line)| Some((stored.known[at?].id, line)))
        .collect();
    sqlx::query(
        "DELETE FROM reference.daily_close d USING reference.contract c
         WHERE d.trade_date = $2::date AND c.id = d.contract_id AND c.segment = $1::reference.segment",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .execute(&mut *db)
    .await?;
    let prices = || found.iter().map(|(_, line)| &line.prices);
    sqlx::query(
        "INSERT INTO reference.daily_close
             (trade_date, contract_id, close, previous_close, settlement, underlying_price, open_interest)
         SELECT $1::date, n.*
         FROM unnest($2::bigint[], $3::numeric[], $4::numeric[], $5::numeric[], $6::numeric[], $7::bigint[]) n",
    )
    .bind(date.to_string())
    .bind(found.iter().map(|(id, _)| *id).collect::<Vec<_>>())
    .bind(prices().map(|p| p.close).collect::<Vec<_>>())
    .bind(prices().map(|p| p.previous_close).collect::<Vec<_>>())
    .bind(prices().map(|p| p.settlement).collect::<Vec<_>>())
    .bind(prices().map(|p| p.underlying).collect::<Vec<_>>())
    .bind(prices().map(|p| p.open_interest).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;
    Ok(ClosesStored { stored: found.len(), unknown: lines.len() - found.len() })
}

/// Replaces the closing values of an exchange's indices on `date`.
pub async fn store_index_closes(
    db: &mut PgConnection,
    exchange: Exchange,
    date: Date,
    lines: &[IndexLine],
) -> Result<(), StoreError> {
    sqlx::query("DELETE FROM reference.index_close WHERE trade_date = $1::date AND exchange = $2::reference.exchange")
        .bind(date.to_string())
        .bind(exchange.code())
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO reference.index_close (trade_date, exchange, name, close)
         SELECT $1::date, $2::reference.exchange, n.* FROM unnest($3::text[], $4::numeric[]) n",
    )
    .bind(date.to_string())
    .bind(exchange.code())
    .bind(lines.iter().map(|l| l.name.as_str()).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| l.close).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// By contract. Those without a closing price are left out.
pub async fn closing_prices(
    db: &mut PgConnection,
    segment: Segment,
    date: Date,
) -> Result<HashMap<i64, Decimal>, sqlx::Error> {
    let rows: Vec<(i64, Decimal)> = sqlx::query_as(
        "SELECT d.contract_id, d.close FROM reference.daily_close d JOIN reference.contract c ON c.id = d.contract_id
         WHERE d.trade_date = $2::date AND c.segment = $1::reference.segment AND d.close IS NOT NULL",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Everything the exchange's file of `date` said, by contract.
pub async fn closings_of(
    db: &mut PgConnection,
    segment: Segment,
    date: Date,
) -> Result<HashMap<i64, ClosingPrices>, sqlx::Error> {
    type Row = (i64, Option<Decimal>, Option<Decimal>, Option<Decimal>, Option<Decimal>, Option<i64>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT d.contract_id, d.close, d.previous_close, d.settlement, d.underlying_price, d.open_interest
         FROM reference.daily_close d JOIN reference.contract c ON c.id = d.contract_id
         WHERE d.trade_date = $2::date AND c.segment = $1::reference.segment",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .fetch_all(db)
    .await?;
    let prices = |(contract, close, previous_close, settlement, underlying, open_interest)| {
        (contract, ClosingPrices { close, previous_close, settlement, underlying, open_interest })
    };
    Ok(rows.into_iter().map(prices).collect())
}

/// Another text means that the closing prices of `date` were stored again. There is none without prices.
pub async fn closings_version(
    db: &mut PgConnection,
    segment: Segment,
    date: Date,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT max(d.created_at)::text FROM reference.daily_close d JOIN reference.contract c ON c.id = d.contract_id
         WHERE d.trade_date = $2::date AND c.segment = $1::reference.segment",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .fetch_one(db)
    .await
}

pub async fn has_closing_prices(db: &mut PgConnection, segment: Segment, date: Date) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM reference.daily_close d JOIN reference.contract c ON c.id = d.contract_id
                        WHERE d.trade_date = $2::date AND c.segment = $1::reference.segment)",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .fetch_one(db)
    .await
}

pub async fn has_index_closes(db: &mut PgConnection, exchange: Exchange, date: Date) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM reference.index_close
                        WHERE trade_date = $1::date AND exchange = $2::reference.exchange)",
    )
    .bind(date.to_string())
    .bind(exchange.code())
    .fetch_one(db)
    .await
}

/// Forgets what the indices closed at before `day`, and says how many values they were.
pub async fn delete_index_closes_before(db: &mut PgConnection, day: Date) -> Result<u64, sqlx::Error> {
    let gone = sqlx::query("DELETE FROM reference.index_close WHERE trade_date < $1::date")
        .bind(day.to_string())
        .execute(db)
        .await?;
    Ok(gone.rows_affected())
}
