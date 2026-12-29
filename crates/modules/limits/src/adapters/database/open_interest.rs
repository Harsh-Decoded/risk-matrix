//! What the clearing corporation counts as open, for the whole market and for each client.

use jiff::civil::Date;
use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::bans::read_day;
use super::{raise_ban_version, raise_version, unexpected};
use crate::domain::open_interest::{DeltaLine, MarketLine, Member};

/// Puts the figures of the end of `day` in place of those from before.
pub async fn store_open_interest(db: &mut PgConnection, day: Date, lines: &[MarketLine]) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM limits.open_interest WHERE trading_day = $1::date")
        .bind(day.to_string())
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO limits.open_interest (trading_day, symbol, quantity, market_wide_limit)
         SELECT $1::date, n.* FROM unnest($2::text[], $3::bigint[], $4::bigint[]) n",
    )
    .bind(day.to_string())
    .bind(lines.iter().map(|l| l.symbol.as_str()).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| l.quantity).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| l.market_wide_limit).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;
    // rules look at shares of the market-wide limits
    raise_version(db).await?;
    raise_ban_version(db).await
}

/// Those of the newest day before `day`, with that day.
pub async fn read_open_interest(
    db: &mut PgConnection,
    day: Date,
) -> Result<Option<(Date, Vec<MarketLine>)>, sqlx::Error> {
    let rows: Vec<(String, String, i64, i64)> = sqlx::query_as(
        "SELECT trading_day::text, symbol, quantity, market_wide_limit FROM limits.open_interest
         WHERE trading_day = (SELECT max(trading_day) FROM limits.open_interest WHERE trading_day < $1::date)
         ORDER BY symbol",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    let Some(of) = rows.first().map(|r| read_day(&r.0)).transpose()? else { return Ok(None) };
    let line = |(_, symbol, quantity, market_wide_limit)| MarketLine { symbol, quantity, market_wide_limit };
    Ok(Some((of, rows.into_iter().map(line).collect())))
}

/// Puts the list that a member got for `day` in place of the one from before.
pub async fn store_delta_open_interest(
    db: &mut PgConnection,
    day: Date,
    member: Member,
    lines: &[DeltaLine],
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM limits.delta_open_interest WHERE trading_day = $1::date AND member = $2::limits.member")
        .bind(day.to_string())
        .bind(member.code())
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO limits.delta_open_interest (trading_day, member, trade_id, symbol, quantity)
         SELECT $1::date, $2::limits.member, n.* FROM unnest($3::text[], $4::text[], $5::numeric[]) n",
    )
    .bind(day.to_string())
    .bind(member.code())
    .bind(lines.iter().map(|l| l.trade_id.as_str()).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| l.symbol.as_str()).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| l.quantity).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;
    raise_version(db).await
}

/// The lists of the newest day up to `day` that has one, with that day.
pub async fn read_delta_open_interest(
    db: &mut PgConnection,
    day: Date,
) -> Result<Option<(Date, Vec<(Member, DeltaLine)>)>, sqlx::Error> {
    let rows: Vec<(String, String, String, String, Decimal)> = sqlx::query_as(
        "SELECT trading_day::text, member::text, trade_id, symbol, quantity FROM limits.delta_open_interest
         WHERE trading_day = (SELECT max(trading_day) FROM limits.delta_open_interest WHERE trading_day <= $1::date)",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    let Some(of) = rows.first().map(|r| read_day(&r.0)).transpose()? else { return Ok(None) };
    let line = |(_, member, trade_id, symbol, quantity): (String, String, String, String, Decimal)| {
        let member = Member::from_code(&member).ok_or_else(|| unexpected("a member", &member))?;
        Ok((member, DeltaLine { trade_id, symbol, quantity }))
    };
    Ok(Some((of, rows.into_iter().map(line).collect::<Result<_, sqlx::Error>>()?)))
}

/// Forgets what the clearing corporation counted before `day`, and says how many lines they were.
pub async fn delete_delta_open_interest_before(db: &mut PgConnection, day: Date) -> Result<u64, sqlx::Error> {
    let gone = sqlx::query("DELETE FROM limits.delta_open_interest WHERE trading_day < $1::date")
        .bind(day.to_string())
        .execute(db)
        .await?;
    Ok(gone.rows_affected())
}
