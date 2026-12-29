//! Names for screens that show codes and numbers.

use std::collections::HashMap;

use jiff::civil::Date;
use kernel::Segment;
use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::codes::{self, Code};
use super::contracts::ContractRow;
use crate::domain::contract::{Identity, UnderlyingKind};

/// Code and name of each of these clients that the list has, by code.
pub async fn client_names(db: &mut PgConnection, codes: &[String]) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT code, name FROM reference.client WHERE code = ANY ($1) ORDER BY code")
        .bind(codes)
        .fetch_all(db)
        .await
}

/// Code and name of every client, by code.
pub async fn all_client_names(db: &mut PgConnection) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT code, name FROM reference.client ORDER BY code").fetch_all(db).await
}

/// Code and name of every broker account, by code.
pub async fn broker_account_names(db: &mut PgConnection) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT code, name FROM reference.broker_account ORDER BY code").fetch_all(db).await
}

/// Symbols by permanent number.
pub async fn underlying_names(db: &mut PgConnection, ids: &[i64]) -> Result<HashMap<i64, String>, sqlx::Error> {
    let rows: Vec<(i64, String)> = sqlx::query_as("SELECT id, symbol FROM reference.underlying WHERE id = ANY ($1)")
        .bind(ids)
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().collect())
}

/// Those of `symbols` that something trades or has traded in.
pub async fn underlyings_among(db: &mut PgConnection, symbols: &[String]) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT DISTINCT symbol FROM reference.underlying WHERE symbol = ANY ($1)")
        .bind(symbols)
        .fetch_all(db)
        .await
}

/// Something with futures or options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradedUnderlying {
    pub symbol: String,
    pub kind: UnderlyingKind,
    /// Where they trade.
    pub segments: Vec<Segment>,
}

/// Everything that has futures or options on `day` or later, by symbol.
pub async fn traded_underlyings(db: &mut PgConnection, day: Date) -> Result<Vec<TradedUnderlying>, sqlx::Error> {
    let rows: Vec<(String, String, Vec<String>)> = sqlx::query_as(
        "SELECT u.symbol, u.kind::text, array_agg(DISTINCT c.segment::text)
         FROM reference.contract c JOIN reference.underlying u ON u.id = c.underlying_id
         WHERE c.expiry >= $1::date GROUP BY u.id ORDER BY u.symbol",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    let underlying = |(symbol, kind, segments): (String, String, Vec<String>)| {
        let segments = segments.iter().map(|s| codes::segment(s)).collect::<Result<_, _>>()?;
        Ok(TradedUnderlying { symbol, kind: UnderlyingKind::from_code(&kind)?, segments })
    };
    rows.into_iter().map(underlying).collect()
}

/// How a contract is shown, whether it is still traded or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractName {
    pub segment: Segment,
    pub underlying: String,
    pub identity: Identity,
}

/// By permanent number.
pub async fn contract_names(db: &mut PgConnection, ids: &[i64]) -> Result<HashMap<i64, ContractName>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        contract: ContractRow,
        segment: String,
        underlying: String,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT c.id, c.kind::text, c.underlying_id, c.symbol, c.series, c.expiry::text, c.strike, c.side::text,
                c.segment::text, u.symbol AS underlying
         FROM reference.contract c JOIN reference.underlying u ON u.id = c.underlying_id WHERE c.id = ANY ($1)",
    )
    .bind(ids)
    .fetch_all(db)
    .await?;
    let name = |mut row: Row| {
        let (id, identity) = (row.contract.id, row.contract.identity()?);
        Ok((id, ContractName { segment: codes::segment(&row.segment)?, underlying: row.underlying, identity }))
    };
    rows.into_iter().map(name).collect()
}

/// What quantity 1 of each contract gained on that day when its price rose by 1, by permanent number.
pub async fn multipliers(db: &mut PgConnection, ids: &[i64], day: Date) -> Result<HashMap<i64, Decimal>, sqlx::Error> {
    let rows: Vec<(i64, Decimal)> = sqlx::query_as(
        "SELECT DISTINCT ON (contract_id) contract_id, multiplier FROM reference.contract_version
         WHERE contract_id = ANY ($1) AND first_day <= $2::date ORDER BY contract_id, first_day DESC",
    )
    .bind(ids)
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|(id, m)| (id, m.normalize())).collect())
}
