//! Holidays, the state of each trading day, and the number that tells the programs there is something newer.

use std::collections::{BTreeSet, HashMap};

use jiff::civil::Date;
use kernel::Segment;
use sqlx::PgConnection;

use super::codes::{self, Code};
use super::contracts::undo_day;
use super::{StoreError, to_date};
use crate::domain::calendar::{Calendar, Closure, Holiday};
use crate::domain::snapshot::DayState;

/// Replaces everything known about the years and segments in the list.
pub async fn store_holidays(db: &mut PgConnection, holidays: &[Holiday]) -> Result<(), StoreError> {
    let years: BTreeSet<(Segment, i16)> = holidays.iter().map(|h| (h.segment, h.date.year())).collect();
    for (segment, year) in years {
        sqlx::query(
            "DELETE FROM reference.market_calendar
             WHERE segment = $1::reference.segment AND extract(year FROM date) = $2",
        )
        .bind(segment.code())
        .bind(i32::from(year))
        .execute(&mut *db)
        .await?;
    }
    sqlx::query(
        "INSERT INTO reference.market_calendar (segment, date, closure, occasion)
         SELECT * FROM unnest($1::text[]::reference.segment[], $2::text[]::date[], $3::text[]::reference.closure[],
                              $4::text[])",
    )
    .bind(holidays.iter().map(|h| h.segment.code()).collect::<Vec<_>>())
    .bind(holidays.iter().map(|h| h.date.to_string()).collect::<Vec<_>>())
    .bind(holidays.iter().map(|h| h.closure.code()).collect::<Vec<_>>())
    .bind(holidays.iter().map(|h| h.occasion.as_str()).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;
    Ok(())
}

pub async fn calendar(db: &mut PgConnection) -> Result<Calendar, sqlx::Error> {
    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT segment::text, date::text, closure::text, occasion FROM reference.market_calendar ORDER BY date",
    )
    .fetch_all(db)
    .await?;
    let mut holidays = Vec::with_capacity(rows.len());
    for (segment, date, closure, occasion) in rows {
        let (segment, date) = (codes::segment(&segment)?, to_date(&date)?);
        holidays.push(Holiday { segment, date, closure: Closure::from_code(&closure)?, occasion });
    }
    Ok(Calendar::new(holidays))
}

/// The segment does not trade on `date`. What was loaded for it before anyone knew is taken back.
pub async fn close_day(db: &mut PgConnection, segment: Segment, date: Date) -> Result<(), StoreError> {
    undo_day(db, segment, date).await?;
    set_state(db, segment, date, DayState::Closed).await?;
    Ok(())
}

pub(super) async fn set_state(
    db: &mut PgConnection,
    segment: Segment,
    date: Date,
    state: DayState,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO reference.trading_day (segment, date, state)
         VALUES ($1::reference.segment, $2::date, $3::reference.day_state)
         ON CONFLICT (segment, date) DO UPDATE SET state = excluded.state, updated_at = now()
         WHERE trading_day.state <> excluded.state",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .bind(state.code())
    .execute(db)
    .await?;
    Ok(())
}

/// The last step of a load. Until it is done, the running programs keep what they have.
pub async fn finish_day(db: &mut PgConnection, date: Date, states: &[(Segment, DayState)]) -> Result<(), StoreError> {
    for (segment, state) in states {
        set_state(db, *segment, date, *state).await?;
    }
    raise_data_version(db).await?;
    Ok(())
}

/// Tells the running programs that there is something newer. Until the transaction ends, everybody else who does the
/// same waits here, so whoever changes a list by hand begins with it.
pub async fn raise_data_version(db: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE reference.data_version SET version = version + 1, updated_at = now()").execute(db).await?;
    Ok(())
}

/// The state of every segment that a load has judged for `date`.
pub async fn states_of(db: &mut PgConnection, date: Date) -> Result<HashMap<Segment, DayState>, sqlx::Error> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT segment::text, state::text FROM reference.trading_day WHERE date = $1::date")
            .bind(date.to_string())
            .fetch_all(db)
            .await?;
    rows.iter().map(|(segment, state)| Ok((codes::segment(segment)?, DayState::from_code(state)?))).collect()
}

/// Whether the contracts of `date` are loaded.
pub async fn has_contracts(db: &mut PgConnection, segment: Segment, date: Date) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM reference.trading_day WHERE segment = $1::reference.segment AND date = $2::date
                        AND state IN ('ready', 'ready_with_gaps'))",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .fetch_one(db)
    .await
}

/// The latest day up to `today` that is loaded for any segment.
pub async fn newest_day(db: &mut PgConnection, today: Date) -> Result<Option<Date>, sqlx::Error> {
    let date: Option<String> = sqlx::query_scalar(
        "SELECT max(date)::text FROM reference.trading_day
         WHERE state IN ('ready', 'ready_with_gaps') AND date <= $1::date",
    )
    .bind(today.to_string())
    .fetch_one(db)
    .await?;
    date.as_deref().map(to_date).transpose()
}

/// Grows with every finished load and every change of the client list.
pub async fn data_version(db: &mut PgConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT version FROM reference.data_version").fetch_one(db).await
}
