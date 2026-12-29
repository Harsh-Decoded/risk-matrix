//! The limits that the desk enters.

use kernel::Segment;
use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::{raise_version, unexpected};
use crate::domain::limit::{Limit, Limited, Scope};
use crate::domain::limit_line::LimitLine;

/// Puts this list in the place of the earlier one.
pub async fn store_limits(db: &mut PgConnection, lines: &[LimitLine]) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM limits.client_limit").execute(&mut *db).await?;
    insert(db, lines).await?;
    raise_version(db).await
}

/// Puts this line in the place of the one that there is for the same.
pub async fn save_limits(db: &mut PgConnection, line: &LimitLine) -> Result<(), sqlx::Error> {
    delete(db, &line.scope, line.segment).await?;
    insert(db, std::slice::from_ref(line)).await?;
    raise_version(db).await
}

/// False when there was no such line.
pub async fn remove_limits(
    db: &mut PgConnection,
    scope: &Scope,
    segment: Option<Segment>,
) -> Result<bool, sqlx::Error> {
    let was_there = delete(db, scope, segment).await?;
    raise_version(db).await?;
    Ok(was_there)
}

pub(super) fn codes(scope: &Scope) -> (Option<&str>, Option<&str>) {
    match scope {
        Scope::Client(code) => (Some(code), None),
        Scope::BrokerAccount(code) => (None, Some(code)),
        Scope::Everyone => (None, None),
    }
}

pub(super) fn scope(client: Option<String>, account: Option<String>) -> Scope {
    match (client, account) {
        (Some(code), _) => Scope::Client(code),
        (None, Some(code)) => Scope::BrokerAccount(code),
        (None, None) => Scope::Everyone,
    }
}

async fn delete(db: &mut PgConnection, scope: &Scope, segment: Option<Segment>) -> Result<bool, sqlx::Error> {
    let (client, account) = codes(scope);
    let done = sqlx::query(
        "DELETE FROM limits.client_limit WHERE client IS NOT DISTINCT FROM $1
         AND broker_account IS NOT DISTINCT FROM $2 AND segment IS NOT DISTINCT FROM $3",
    )
    .bind(client)
    .bind(account)
    .bind(segment.map(Segment::code))
    .execute(db)
    .await?;
    Ok(done.rows_affected() > 0)
}

async fn insert(db: &mut PgConnection, lines: &[LimitLine]) -> Result<(), sqlx::Error> {
    let limits: Vec<Limit> = lines.iter().flat_map(LimitLine::limits).collect();
    sqlx::query(
        "INSERT INTO limits.client_limit (client, broker_account, segment, limited, amount, warn_percent)
         SELECT * FROM unnest($1::text[], $2::text[], $3::text[], $4::text[]::limits.limited[], $5::numeric[],
                              $6::numeric[])",
    )
    .bind(limits.iter().map(|l| codes(&l.scope).0).collect::<Vec<_>>())
    .bind(limits.iter().map(|l| codes(&l.scope).1).collect::<Vec<_>>())
    .bind(limits.iter().map(|l| l.segment.map(Segment::code)).collect::<Vec<_>>())
    .bind(limits.iter().map(|l| l.limited.code()).collect::<Vec<_>>())
    .bind(limits.iter().map(|l| l.amount).collect::<Vec<_>>())
    .bind(limits.iter().map(|l| l.warn_percent).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}

/// All lines, sorted by whom they are for.
pub async fn read_limits(db: &mut PgConnection) -> Result<Vec<LimitLine>, sqlx::Error> {
    type Row = (Option<String>, Option<String>, Option<String>, String, Decimal, Decimal);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT client, broker_account, segment, limited::text, amount, warn_percent FROM limits.client_limit",
    )
    .fetch_all(db)
    .await?;
    let limits = rows.into_iter().map(|(client, account, segment, limited, amount, warn_percent)| {
        let scope = scope(client, account);
        let segment = segment.map(|s| s.parse().map_err(|_| unexpected("a segment", &s))).transpose()?;
        let limited = Limited::from_code(&limited).ok_or_else(|| unexpected("a limited figure", &limited))?;
        Ok(Limit { scope, segment, limited, amount, warn_percent })
    });
    Ok(LimitLine::of(limits.collect::<Result<Vec<_>, sqlx::Error>>()?))
}

/// What came of a change that somebody made on a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitChange {
    Done,
    /// The line is not as the person saw it any more. Nothing was changed.
    NotAsSeen,
    /// There is a line for the same already. Nothing was changed.
    IsTaken,
}

/// Puts `now` in the place of `was`, if that is still there as somebody saw it. Without `was` the line is new, without
/// `now` it goes away.
pub async fn change_limits(
    db: &mut PgConnection,
    was: Option<&LimitLine>,
    now: Option<&LimitLine>,
) -> Result<LimitChange, sqlx::Error> {
    // until this one is through, another change waits here
    raise_version(db).await?;
    let lines = read_limits(db).await?;
    if was.is_some_and(|was| !lines.contains(was)) {
        return Ok(LimitChange::NotAsSeen);
    }
    let same_place = |a: &LimitLine, b: &LimitLine| a.scope == b.scope && a.segment == b.segment;
    let is_moved = |now: &LimitLine| was.is_none_or(|was| !same_place(was, now));
    if now.is_some_and(|now| is_moved(now) && lines.iter().any(|line| same_place(line, now))) {
        return Ok(LimitChange::IsTaken);
    }
    if let Some(was) = was {
        delete(db, &was.scope, was.segment).await?;
    }
    if let Some(now) = now {
        insert(db, std::slice::from_ref(now)).await?;
    }
    Ok(LimitChange::Done)
}
