//! The limits of the desk on index options, and the volatilities that their deltas go by.

use jiff::civil::Date;
use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::bans::read_day;
use super::limits::{codes, scope};
use super::{LimitChange, raise_version};
use crate::application::index_options::Volatility;
use crate::domain::index_options::limits::IndexLimitLine;
use crate::domain::limit::Scope;

/// Puts this list in the place of the earlier one.
pub async fn store_index_limits(db: &mut PgConnection, lines: &[IndexLimitLine]) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM limits.index_limit").execute(&mut *db).await?;
    insert(db, lines).await?;
    raise_version(db).await
}

/// Puts this line in the place of the one that there is for the same.
pub async fn save_index_limits(db: &mut PgConnection, line: &IndexLimitLine) -> Result<(), sqlx::Error> {
    delete(db, &line.scope, line.index.as_deref()).await?;
    insert(db, std::slice::from_ref(line)).await?;
    raise_version(db).await
}

/// False when there was no such line.
pub async fn remove_index_limits(
    db: &mut PgConnection,
    scope: &Scope,
    index: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let was_there = delete(db, scope, index).await?;
    raise_version(db).await?;
    Ok(was_there)
}

/// Puts `now` in the place of `was`, if that is still there as somebody saw it. Without `was` the line is new, without
/// `now` it goes away.
pub async fn change_index_limits(
    db: &mut PgConnection,
    was: Option<&IndexLimitLine>,
    now: Option<&IndexLimitLine>,
) -> Result<LimitChange, sqlx::Error> {
    // until this one is through, another change waits here
    raise_version(db).await?;
    let same_place = |a: &IndexLimitLine, b: &IndexLimitLine| a.scope == b.scope && a.index == b.index;
    let change = LimitChange::check(&read_index_limits(db).await?, was, now, same_place);
    if change != LimitChange::Done {
        return Ok(change);
    }
    if let Some(was) = was {
        delete(db, &was.scope, was.index.as_deref()).await?;
    }
    if let Some(now) = now {
        insert(db, std::slice::from_ref(now)).await?;
    }
    Ok(change)
}

async fn delete(db: &mut PgConnection, scope: &Scope, index: Option<&str>) -> Result<bool, sqlx::Error> {
    let (client, account) = codes(scope);
    let done = sqlx::query(
        "DELETE FROM limits.index_limit WHERE client IS NOT DISTINCT FROM $1
         AND broker_account IS NOT DISTINCT FROM $2 AND index_symbol IS NOT DISTINCT FROM $3",
    )
    .bind(client)
    .bind(account)
    .bind(index)
    .execute(db)
    .await?;
    Ok(done.rows_affected() > 0)
}

async fn insert(db: &mut PgConnection, lines: &[IndexLimitLine]) -> Result<(), sqlx::Error> {
    let crores = |at: usize| lines.iter().map(|l| l.crores[at]).collect::<Vec<_>>();
    sqlx::query(
        "INSERT INTO limits.index_limit (client, broker_account, index_symbol, net_crore, gross_crore,
                                         end_of_day_net_crore, end_of_day_gross_crore)
         SELECT * FROM unnest($1::text[], $2::text[], $3::text[], $4::numeric[], $5::numeric[], $6::numeric[],
                              $7::numeric[])",
    )
    .bind(lines.iter().map(|l| codes(&l.scope).0).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| codes(&l.scope).1).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| l.index.as_deref()).collect::<Vec<_>>())
    .bind(crores(0))
    .bind(crores(1))
    .bind(crores(2))
    .bind(crores(3))
    .execute(db)
    .await?;
    Ok(())
}

/// Sorted by whom they are for and then by index, the lines for all of them first.
pub async fn read_index_limits(db: &mut PgConnection) -> Result<Vec<IndexLimitLine>, sqlx::Error> {
    type Row = (Option<String>, Option<String>, Option<String>, [Option<Decimal>; 4]);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT client, broker_account, index_symbol,
                ARRAY[net_crore, gross_crore, end_of_day_net_crore, end_of_day_gross_crore]
         FROM limits.index_limit",
    )
    .fetch_all(db)
    .await?;
    let line = |(client, account, index, crores): Row| IndexLimitLine {
        scope: scope(client, account),
        index,
        crores: crores.map(|crore| crore.map(|c| c.normalize())),
    };
    let mut lines: Vec<IndexLimitLine> = rows.into_iter().map(line).collect();
    lines.sort_by(|a, b| (&a.scope, &a.index).cmp(&(&b.scope, &b.index)));
    Ok(lines)
}

/// Puts the volatilities of the end of `day` in place of those from before.
pub async fn store_volatility(
    db: &mut PgConnection,
    day: Date,
    by_symbol: &[(String, f64)],
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM limits.volatility WHERE trading_day = $1::date")
        .bind(day.to_string())
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO limits.volatility (trading_day, symbol, per_year)
         SELECT $1::date, n.* FROM unnest($2::text[], $3::float8[]) n",
    )
    .bind(day.to_string())
    .bind(by_symbol.iter().map(|(symbol, _)| symbol.as_str()).collect::<Vec<_>>())
    .bind(by_symbol.iter().map(|(_, per_year)| *per_year).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;
    raise_version(db).await
}

/// Those of the newest day before `day`.
pub async fn read_volatility(db: &mut PgConnection, day: Date) -> Result<Volatility, sqlx::Error> {
    let rows: Vec<(String, String, f64)> = sqlx::query_as(
        "SELECT trading_day::text, symbol, per_year FROM limits.volatility
         WHERE trading_day = (SELECT max(trading_day) FROM limits.volatility WHERE trading_day < $1::date)",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    let of = rows.first().map(|r| read_day(&r.0)).transpose()?;
    Ok(Volatility { of, by_symbol: rows.into_iter().map(|(_, symbol, per_year)| (symbol, per_year)).collect() })
}
