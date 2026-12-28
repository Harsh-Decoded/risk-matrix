//! Which stocks are banned, and the bases of those who hold them.

use std::sync::Arc;

use jiff::civil::Date;
use sqlx::{Connection, PgConnection};

use super::{raise_ban_version, unexpected};
use crate::domain::ban::ByClient;

/// Puts the exchange's list of a day in place of the one from before.
pub async fn store_ban_list(db: &mut PgConnection, day: Date, symbols: &[String]) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO limits.ban_list (trading_day, symbols) VALUES ($1::date, $2)
         ON CONFLICT (trading_day) DO UPDATE SET symbols = excluded.symbols, updated_at = now()",
    )
    .bind(day.to_string())
    .bind(symbols)
    .execute(&mut *db)
    .await?;
    raise_ban_version(db).await
}

/// The exchange's lists from `first` to `last`, the newest first.
pub async fn ban_lists(
    db: &mut PgConnection,
    first: Date,
    last: Date,
) -> Result<Vec<(Date, Vec<String>)>, sqlx::Error> {
    let rows: Vec<(String, Vec<String>)> = sqlx::query_as(
        "SELECT trading_day::text, symbols FROM limits.ban_list
         WHERE trading_day BETWEEN $1::date AND $2::date ORDER BY trading_day DESC",
    )
    .bind(first.to_string())
    .bind(last.to_string())
    .fetch_all(db)
    .await?;
    rows.into_iter().map(|(day, symbols)| Ok((read_day(&day)?, symbols))).collect()
}

/// The newest list up to `day`.
pub async fn newest_ban_list(db: &mut PgConnection, day: Date) -> Result<Option<(Date, Vec<String>)>, sqlx::Error> {
    let row: Option<(String, Vec<String>)> = sqlx::query_as(
        "SELECT trading_day::text, symbols FROM limits.ban_list WHERE trading_day <= $1::date
         ORDER BY trading_day DESC LIMIT 1",
    )
    .bind(day.to_string())
    .fetch_optional(db)
    .await?;
    row.map(|(day, symbols)| Ok((read_day(&day)?, symbols))).transpose()
}

/// Puts the desk's own list in place of the one from before.
pub async fn store_own_bans(db: &mut PgConnection, symbols: &[String]) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM limits.own_ban WHERE symbol <> ALL ($1)").bind(symbols).execute(&mut *db).await?;
    sqlx::query("INSERT INTO limits.own_ban (symbol) SELECT unnest($1::text[]) ON CONFLICT DO NOTHING")
        .bind(symbols)
        .execute(&mut *db)
        .await?;
    raise_ban_version(db).await
}

/// Bans a stock for the desk's own clients. False when it was banned before.
pub async fn save_own_ban(db: &mut PgConnection, symbol: &str) -> Result<bool, sqlx::Error> {
    let done = sqlx::query("INSERT INTO limits.own_ban (symbol) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(symbol)
        .execute(&mut *db)
        .await?;
    raise_ban_version(db).await?;
    Ok(done.rows_affected() > 0)
}

/// False when the desk had not banned it.
pub async fn remove_own_ban(db: &mut PgConnection, symbol: &str) -> Result<bool, sqlx::Error> {
    let done = sqlx::query("DELETE FROM limits.own_ban WHERE symbol = $1").bind(symbol).execute(&mut *db).await?;
    raise_ban_version(db).await?;
    Ok(done.rows_affected() > 0)
}

/// Sorted by symbol.
pub async fn read_own_bans(db: &mut PgConnection) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT symbol FROM limits.own_ban ORDER BY symbol").fetch_all(db).await
}

/// What may be held in a banned stock on a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBase {
    pub day: Date,
    pub symbol: String,
    pub base: ByClient,
}

/// Puts the bases of a day in place of those from before.
pub async fn store_ban_bases(db: &mut PgConnection, day: Date, bases: &[StoredBase]) -> Result<(), sqlx::Error> {
    let mut tx = db.begin().await?;
    sqlx::query("DELETE FROM limits.ban_base WHERE trading_day = $1::date AND symbol <> ALL ($2)")
        .bind(day.to_string())
        .bind(bases.iter().map(|b| b.symbol.as_str()).collect::<Vec<_>>())
        .execute(&mut *tx)
        .await?;
    for base in bases {
        store_ban_base(&mut tx, base).await?;
    }
    tx.commit().await
}

async fn store_ban_base(db: &mut PgConnection, stored: &StoredBase) -> Result<(), sqlx::Error> {
    let lines = || stored.base.iter().flat_map(|(client, held)| held.iter().map(move |(c, q)| (client, *c, *q)));
    sqlx::query(
        "INSERT INTO limits.ban_base (trading_day, symbol, clients, contracts, quantities) VALUES ($1::date, $2, $3, $4, $5)
         ON CONFLICT (trading_day, symbol) DO UPDATE
         SET clients = excluded.clients, contracts = excluded.contracts, quantities = excluded.quantities,
             updated_at = now()",
    )
    .bind(stored.day.to_string())
    .bind(&stored.symbol)
    .bind(lines().map(|(client, ..)| client.to_string()).collect::<Vec<_>>())
    .bind(lines().map(|(_, contract, _)| contract).collect::<Vec<_>>())
    .bind(lines().map(|(.., quantity)| quantity).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}

/// The newest base of every stock from before `day`, however old it is.
pub async fn bases_before(db: &mut PgConnection, day: Date) -> Result<Vec<StoredBase>, sqlx::Error> {
    type Row = (String, String, Vec<String>, Vec<i64>, Vec<i64>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT DISTINCT ON (symbol) trading_day::text, symbol, clients, contracts, quantities
         FROM limits.ban_base WHERE trading_day < $1::date ORDER BY symbol, trading_day DESC",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    let to_base = |(day, symbol, clients, contracts, quantities): Row| {
        let mut base = ByClient::new();
        for ((client, contract), quantity) in clients.into_iter().zip(contracts).zip(quantities) {
            base.entry(Arc::from(client)).or_default().insert(contract, quantity);
        }
        Ok(StoredBase { day: read_day(&day)?, symbol, base })
    };
    rows.into_iter().map(to_base).collect()
}

pub(super) fn read_day(text: &str) -> Result<Date, sqlx::Error> {
    text.parse().map_err(|_| unexpected("a day", text))
}
