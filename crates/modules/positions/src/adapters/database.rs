//! The opening positions in PostgreSQL.

use jiff::civil::Date;
use kernel::Segment;
use rust_decimal::Decimal;
use sqlx::PgConnection;

use crate::domain::matching::{LeftOut, Opened};
use crate::domain::opening::{Booked, Opening, OpeningLine};

/// Whose count a day opened with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenedBy {
    Broker,
    /// Our own closing positions, because the broker's file did not come.
    Own,
}

/// Takes the place of what was stored for the day before, and says whether anything is different. The caller has a
/// transaction open.
pub async fn store_opening(
    db: &mut PgConnection,
    day: Date,
    by: OpenedBy,
    opened: &Opened,
) -> Result<bool, sqlx::Error> {
    if opened_by(db, day).await? == Some(by)
        && let Some(stored) = read_opening(db, day).await?
    {
        let is_same = stored.lines == opened.lines && stored.booked == opened.booked;
        if is_same && opening_left_out(db, day).await? == opened.left_out {
            return Ok(false);
        }
    }
    let day = day.to_string();
    sqlx::query("DELETE FROM positions.opening WHERE trading_day = $1::date").bind(&day).execute(&mut *db).await?;
    sqlx::query("INSERT INTO positions.opening (trading_day, is_own) VALUES ($1::date, $2)")
        .bind(&day)
        .bind(by == OpenedBy::Own)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO positions.opening_line (trading_day, client, contract_id, quantity, cost)
         SELECT $1::date, n.* FROM unnest($2::text[], $3::bigint[], $4::bigint[], $5::numeric[]) n",
    )
    .bind(&day)
    .bind(opened.lines.iter().map(|l| l.client.as_str()).collect::<Vec<_>>())
    .bind(opened.lines.iter().map(|l| l.contract).collect::<Vec<_>>())
    .bind(opened.lines.iter().map(|l| l.quantity).collect::<Vec<_>>())
    .bind(opened.lines.iter().map(|l| l.cost).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "INSERT INTO positions.opening_booked (trading_day, client, segment, contract, amount)
         SELECT $1::date, n.* FROM unnest($2::text[], $3::text[], $4::text[], $5::numeric[]) n",
    )
    .bind(&day)
    .bind(opened.booked.iter().map(|b| b.client.as_str()).collect::<Vec<_>>())
    .bind(opened.booked.iter().map(|b| b.segment.map(Segment::code)).collect::<Vec<_>>())
    .bind(opened.booked.iter().map(|b| b.contract.as_str()).collect::<Vec<_>>())
    .bind(opened.booked.iter().map(|b| b.amount).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "INSERT INTO positions.opening_left_out (trading_day, line, client, contract, reason)
         SELECT $1::date, n.* FROM unnest($2::bigint[], $3::text[], $4::text[], $5::text[]) n",
    )
    .bind(&day)
    .bind(opened.left_out.iter().map(|l| l.line.cast_signed()).collect::<Vec<_>>())
    .bind(opened.left_out.iter().map(|l| l.client.as_str()).collect::<Vec<_>>())
    .bind(opened.left_out.iter().map(|l| l.contract.as_str()).collect::<Vec<_>>())
    .bind(opened.left_out.iter().map(|l| l.reason.as_str()).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(true)
}

/// `None` when nothing has opened `day` yet.
pub async fn opened_by(db: &mut PgConnection, day: Date) -> Result<Option<OpenedBy>, sqlx::Error> {
    let is_own: Option<bool> = sqlx::query_scalar("SELECT is_own FROM positions.opening WHERE trading_day = $1::date")
        .bind(day.to_string())
        .fetch_optional(db)
        .await?;
    Ok(is_own.map(|is_own| if is_own { OpenedBy::Own } else { OpenedBy::Broker }))
}

/// Which file opens `day`. Another number means another file.
pub async fn opening_load(db: &mut PgConnection, day: Date) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar("SELECT load_number FROM positions.opening WHERE trading_day = $1::date")
        .bind(day.to_string())
        .fetch_optional(db)
        .await
}

/// The caller reads all of it at one moment.
pub async fn read_opening(db: &mut PgConnection, day: Date) -> Result<Option<Opening>, sqlx::Error> {
    if opening_load(db, day).await?.is_none() {
        return Ok(None);
    }
    let of = day.to_string();
    let lines: Vec<(String, i64, i64, Decimal)> = sqlx::query_as(
        "SELECT client, contract_id, quantity, cost FROM positions.opening_line
         WHERE trading_day = $1::date ORDER BY client COLLATE \"C\", contract_id",
    )
    .bind(&of)
    .fetch_all(&mut *db)
    .await?;
    let booked: Vec<(String, Option<String>, String, Decimal)> = sqlx::query_as(
        "SELECT client, segment, contract, amount FROM positions.opening_booked
         WHERE trading_day = $1::date ORDER BY client COLLATE \"C\", contract COLLATE \"C\"",
    )
    .bind(&of)
    .fetch_all(&mut *db)
    .await?;
    let unrecognised =
        sqlx::query_scalar("SELECT client FROM positions.opening_left_out WHERE trading_day = $1::date ORDER BY line")
            .bind(&of)
            .fetch_all(&mut *db)
            .await?;
    let line = |(client, contract, quantity, cost)| OpeningLine { client, contract, quantity, cost };
    let gain = |(client, segment, contract, amount): (_, Option<String>, _, _)| {
        let segment = segment.map(|code| code.parse()).transpose().map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        Ok(Booked { client, segment, contract, amount })
    };
    Ok(Some(Opening {
        day,
        lines: lines.into_iter().map(line).collect(),
        booked: booked.into_iter().map(gain).collect::<Result<_, sqlx::Error>>()?,
        unrecognised,
    }))
}

/// Whom the opening file of `day` names, and with how many positions.
pub async fn opening_names(db: &mut PgConnection, day: Date) -> Result<Vec<(String, i64)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT client, count(*) FROM positions.opening_line WHERE trading_day = $1::date GROUP BY client ORDER BY client",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await
}

/// The lines of the broker's file that did not become a position.
pub async fn opening_left_out(db: &mut PgConnection, day: Date) -> Result<Vec<LeftOut>, sqlx::Error> {
    let rows: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT line, client, contract, reason FROM positions.opening_left_out
         WHERE trading_day = $1::date ORDER BY line",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    let left_out = |(line, client, contract, reason): (i64, _, _, _)| LeftOut {
        line: line.unsigned_abs(),
        client,
        contract,
        reason,
    };
    Ok(rows.into_iter().map(left_out).collect())
}

/// Forgets the lines without a position of the opening files before `day`, and says how many they were.
pub async fn delete_left_out_before(db: &mut PgConnection, day: Date) -> Result<u64, sqlx::Error> {
    let gone = sqlx::query("DELETE FROM positions.opening_left_out WHERE trading_day < $1::date")
        .bind(day.to_string())
        .execute(db)
        .await?;
    Ok(gone.rows_affected())
}
