//! The table of sessions.

use jiff::Timestamp;
use sqlx::PgConnection;

use super::secrets::TokenHash;
use super::{Micros, moment, unexpected};
use crate::domain::user::Person;

pub struct Session {
    pub person: Person,
    pub used_at: Timestamp,
    pub last_end: Timestamp,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i32,
    name: String,
    display_name: String,
    role: String,
    used_at: Micros,
    ends_at: Micros,
}

/// The session with its user as they are now. A disabled user has none.
pub async fn find(db: &mut PgConnection, token: &TokenHash) -> Result<Option<Session>, sqlx::Error> {
    let row: Option<Row> = sqlx::query_as(
        "SELECT u.id, u.name, u.display_name, u.role::text,
             (extract(epoch FROM s.used_at) * 1000000)::bigint AS used_at,
             (extract(epoch FROM s.ends_at) * 1000000)::bigint AS ends_at
         FROM access.session s JOIN access.app_user u ON u.id = s.user_id
         WHERE s.token_hash = $1 AND NOT u.is_disabled",
    )
    .bind(&token.0[..])
    .fetch_optional(&mut *db)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let clients = super::users::clients(db, row.id).await?;
    let role = row.role.parse().map_err(unexpected)?;
    Ok(Some(Session {
        person: Person { id: row.id, name: row.name, display_name: row.display_name, role, clients },
        used_at: moment(row.used_at)?,
        last_end: moment(row.ends_at)?,
    }))
}

pub async fn start(
    db: &mut PgConnection,
    token: &TokenHash,
    user: i32,
    now: Timestamp,
    last_end: Timestamp,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO access.session (token_hash, user_id, used_at, ends_at)
         VALUES ($1, $2, $3::timestamptz, $4::timestamptz)",
    )
    .bind(&token.0[..])
    .bind(user)
    .bind(now.to_string())
    .bind(last_end.to_string())
    .execute(db)
    .await?;
    Ok(())
}

pub async fn note_use(db: &mut PgConnection, token: &TokenHash, now: Timestamp) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE access.session SET used_at = $2::timestamptz, updated_at = now() WHERE token_hash = $1")
        .bind(&token.0[..])
        .bind(now.to_string())
        .execute(db)
        .await?;
    Ok(())
}

pub async fn end(db: &mut PgConnection, token: &TokenHash) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM access.session WHERE token_hash = $1").bind(&token.0[..]).execute(db).await?;
    Ok(())
}

pub async fn end_all_of(db: &mut PgConnection, user: i32) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM access.session WHERE user_id = $1").bind(user).execute(db).await?;
    Ok(())
}

/// Removes the sessions that ended by themselves. Nobody asks for them again.
pub async fn forget_ended(db: &mut PgConnection, used_before: Timestamp, now: Timestamp) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM access.session WHERE used_at <= $1::timestamptz OR ends_at <= $2::timestamptz")
        .bind(used_before.to_string())
        .bind(now.to_string())
        .execute(db)
        .await?;
    Ok(())
}
