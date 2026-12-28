//! The audit record. Entries are added in the transaction of the change they are about.

use serde_json::Value;
use sqlx::PgConnection;

use super::{Micros, moment, unexpected};
use crate::domain::audit::{Doer, Entry, Recorded, Wanted};

/// Adds an entry. When this fails, the change must fail too: give it the transaction of the change.
pub async fn record(db: &mut PgConnection, doer: &Doer, entry: Entry) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO access.audit_entry (user_name, address, action, subject, before, after, trace_id)
         VALUES ($1, $2, $3, $4, $5::jsonb, $6::jsonb, $7)",
    )
    .bind(&doer.user)
    .bind(doer.address.map(|address| address.to_string()))
    .bind(entry.action.code())
    .bind(entry.subject)
    .bind(entry.before.map(|value| value.to_string()))
    .bind(entry.after.map(|value| value.to_string()))
    .bind(&doer.trace_id)
    .execute(db)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    at: Micros,
    user_name: Option<String>,
    address: Option<String>,
    action: String,
    subject: String,
    before: Option<String>,
    after: Option<String>,
    trace_id: Option<String>,
}

pub async fn read(db: &mut PgConnection, wanted: &Wanted) -> Result<Vec<Recorded>, sqlx::Error> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, (extract(epoch FROM created_at) * 1000000)::bigint AS at, user_name, address, action, subject,
             before::text, after::text, trace_id
         FROM access.audit_entry
         WHERE ($1::text IS NULL OR user_name = $1)
             AND ($2::text IS NULL OR action = $2 OR (right($2, 1) = '.' AND starts_with(action, $2)))
             AND ($3::text IS NULL OR created_at >= $3::timestamptz)
             AND ($4::text IS NULL OR created_at < $4::timestamptz)
             AND ($5::bigint IS NULL OR id < $5)
         ORDER BY id DESC LIMIT $6",
    )
    .bind(&wanted.user)
    .bind(&wanted.action)
    .bind(wanted.from.map(|at| at.to_string()))
    .bind(wanted.until.map(|at| at.to_string()))
    .bind(wanted.before_id)
    .bind(wanted.limit)
    .fetch_all(db)
    .await?;
    rows.into_iter().map(recorded).collect()
}

fn recorded(row: Row) -> Result<Recorded, sqlx::Error> {
    let value = |text: Option<String>| text.map(|t| t.parse::<Value>().map_err(unexpected)).transpose();
    Ok(Recorded {
        id: row.id,
        at: moment(row.at)?,
        user: row.user_name,
        address: row.address,
        action: row.action,
        subject: row.subject,
        before: value(row.before)?,
        after: value(row.after)?,
        trace_id: row.trace_id,
    })
}

/// The users and the actions that stand in the record, for the lists to choose from.
pub async fn choices(db: &mut PgConnection) -> Result<(Vec<String>, Vec<String>), sqlx::Error> {
    let users = sqlx::query_scalar(
        "SELECT DISTINCT user_name FROM access.audit_entry WHERE user_name IS NOT NULL ORDER BY user_name",
    )
    .fetch_all(&mut *db)
    .await?;
    let actions =
        sqlx::query_scalar("SELECT DISTINCT action FROM access.audit_entry ORDER BY action").fetch_all(db).await?;
    Ok((users, actions))
}
