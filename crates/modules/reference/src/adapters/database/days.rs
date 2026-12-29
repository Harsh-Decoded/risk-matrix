//! Holidays, the state of each trading day, and the number that tells the programs there is something newer.

use std::collections::{BTreeSet, HashMap};

use jiff::civil::Date;
use kernel::Segment;
use sqlx::PgConnection;

use super::codes::{self, Code};
use super::contracts::undo_day;
use super::{StoreError, to_date, unexpected};
use crate::domain::calendar::{Calendar, Closure, Holiday, SpecialSession};
use crate::domain::entered_sessions::{SessionChange, SessionLine, judge};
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
    .fetch_all(&mut *db)
    .await?;
    let mut holidays = Vec::with_capacity(rows.len());
    for (segment, date, closure, occasion) in rows {
        let (segment, date) = (codes::segment(&segment)?, to_date(&date)?);
        holidays.push(Holiday { segment, date, closure: Closure::from_code(&closure)?, occasion });
    }
    Ok(Calendar::new(holidays).with_sessions(special_sessions(db).await?))
}

/// By date.
pub async fn special_sessions(db: &mut PgConnection) -> Result<Vec<SpecialSession>, sqlx::Error> {
    let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT segment::text, date::text, opens::text, closes::text, occasion FROM reference.special_session
         ORDER BY date, segment",
    )
    .fetch_all(db)
    .await?;
    let session = |(segment, date, open, close, occasion): (String, String, String, String, String)| {
        let time = |text: &str| text.parse().map_err(|_| unexpected("a time", text));
        let (open, close) = (time(&open)?, time(&close)?);
        Ok(SpecialSession { segment: codes::segment(&segment)?, date: to_date(&date)?, open, close, occasion })
    };
    rows.into_iter().map(session).collect()
}

/// Replaces the whole list.
pub async fn store_special_sessions(db: &mut PgConnection, sessions: &[SpecialSession]) -> Result<(), StoreError> {
    sqlx::query("DELETE FROM reference.special_session").execute(&mut *db).await?;
    for session in sessions {
        save_special_session(db, session).await?;
    }
    Ok(())
}

/// Adds a session, or gives the one that the segment has on this day other hours. It counts from the next load on.
pub async fn save_special_session(db: &mut PgConnection, session: &SpecialSession) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO reference.special_session (segment, date, opens, closes, occasion)
         VALUES ($1::reference.segment, $2::date, $3::time, $4::time, $5)
         ON CONFLICT (segment, date) DO UPDATE SET opens = excluded.opens, closes = excluded.closes,
             occasion = excluded.occasion, updated_at = now()",
    )
    .bind(session.segment.code())
    .bind(session.date.to_string())
    .bind(session.open.to_string())
    .bind(session.close.to_string())
    .bind(&session.occasion)
    .execute(db)
    .await?;
    Ok(())
}

/// Whether there was one.
pub async fn remove_special_session(db: &mut PgConnection, segment: Segment, date: Date) -> Result<bool, sqlx::Error> {
    let removed =
        sqlx::query("DELETE FROM reference.special_session WHERE segment = $1::reference.segment AND date = $2::date")
            .bind(segment.code())
            .bind(date.to_string())
            .execute(db)
            .await?;
    Ok(removed.rows_affected() > 0)
}

/// Puts one line of the desk in the place of another. Without `was` it is new, without `now` it goes away.
pub async fn change_special_sessions(
    db: &mut PgConnection,
    was: Option<&SessionLine>,
    now: Option<&SessionLine>,
) -> Result<SessionChange, sqlx::Error> {
    // two people who change sessions at the same time come one after the other
    sqlx::query("LOCK TABLE reference.special_session IN SHARE ROW EXCLUSIVE MODE").execute(&mut *db).await?;
    let change = judge(&special_sessions(db).await?, was, now);
    if change == SessionChange::Done {
        for gone in was.into_iter().flat_map(SessionLine::sessions) {
            remove_special_session(db, gone.segment, gone.date).await?;
        }
        for new in now.into_iter().flat_map(SessionLine::sessions) {
            save_special_session(db, &new).await?;
        }
        raise_data_version(db).await?;
    }
    Ok(change)
}

/// The segment does not trade on `date`. What was loaded for it before anyone knew is taken back.
pub async fn close_day(db: &mut PgConnection, segment: Segment, date: Date) -> Result<(), StoreError> {
    if has_contracts(db, segment, date).await? {
        undo_day(db, segment, date).await?;
        tell_later(db).await?;
    }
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
    sqlx::query("UPDATE reference.data_version SET version = version + 1, is_behind = false, updated_at = now()")
        .execute(db)
        .await?;
    Ok(())
}

/// Says that something was stored which the running programs hear of at the end of the load, or of the next one when this
/// one breaks off.
pub async fn tell_later(db: &mut PgConnection) -> Result<(), sqlx::Error> {
    // also when it says so already, so that nobody raises the version before this is stored
    sqlx::query("UPDATE reference.data_version SET is_behind = true, updated_at = now()").execute(db).await?;
    Ok(())
}

/// Whether something was stored that the running programs have not been told of.
pub async fn is_untold(db: &mut PgConnection) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT is_behind FROM reference.data_version").fetch_one(db).await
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

/// Which segments have the contracts of which days, from `first` to `last`.
pub async fn days_with_contracts(
    db: &mut PgConnection,
    (first, last): (Date, Date),
) -> Result<Vec<(Segment, Date)>, sqlx::Error> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT segment::text, date::text FROM reference.trading_day
         WHERE date BETWEEN $1::date AND $2::date AND state IN ('ready', 'ready_with_gaps') ORDER BY date",
    )
    .bind(first.to_string())
    .bind(last.to_string())
    .fetch_all(db)
    .await?;
    rows.iter().map(|(segment, day)| Ok((codes::segment(segment)?, to_date(day)?))).collect()
}

/// The first and the last day of which each segment has the contracts. Without those that have none yet.
pub async fn loaded_so_far(db: &mut PgConnection) -> Result<HashMap<Segment, (Date, Date)>, sqlx::Error> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT segment::text, min(date)::text, max(date)::text FROM reference.trading_day
         WHERE state IN ('ready', 'ready_with_gaps') GROUP BY segment",
    )
    .fetch_all(db)
    .await?;
    rows.iter()
        .map(|(segment, first, last)| Ok((codes::segment(segment)?, (to_date(first)?, to_date(last)?))))
        .collect()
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

/// Grows with every finished load, and with every change of the client list and of the special sessions.
pub async fn data_version(db: &mut PgConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT version FROM reference.data_version").fetch_one(db).await
}
