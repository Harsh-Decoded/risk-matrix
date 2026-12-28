//! The tables of users and of the clients given to them.

use jiff::Timestamp;
use sqlx::PgConnection;

use super::{Micros, moment, moments, unexpected};
use crate::domain::right::Role;
use crate::domain::user::User;

#[derive(sqlx::FromRow)]
struct Row {
    id: i32,
    name: String,
    display_name: String,
    role: String,
    is_disabled: bool,
    locked_until: Option<Micros>,
    signed_in_at: Option<Micros>,
    created_at: Micros,
    clients: i64,
    sessions: i64,
    version: i32,
}

fn user(row: Row) -> Result<User, sqlx::Error> {
    Ok(User {
        id: row.id,
        name: row.name,
        display_name: row.display_name,
        role: row.role.parse().map_err(unexpected)?,
        is_disabled: row.is_disabled,
        locked_until: moments(row.locked_until)?,
        signed_in_at: moments(row.signed_in_at)?,
        created_at: moment(row.created_at)?,
        clients: row.clients,
        sessions: row.sessions,
        version: row.version,
    })
}

/// One user, or all of them by name.
async fn read(
    db: &mut PgConnection,
    id: Option<i32>,
    used_after: Timestamp,
    now: Timestamp,
) -> Result<Vec<User>, sqlx::Error> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, name, display_name, role::text, is_disabled, version,
             (extract(epoch FROM locked_until) * 1000000)::bigint AS locked_until,
             (extract(epoch FROM signed_in_at) * 1000000)::bigint AS signed_in_at,
             (extract(epoch FROM created_at) * 1000000)::bigint AS created_at,
             (SELECT count(*) FROM access.user_client c WHERE c.user_id = app_user.id) AS clients,
             (SELECT count(*) FROM access.session s WHERE s.user_id = app_user.id AND s.used_at > $2::timestamptz
                  AND s.ends_at > $3::timestamptz) AS sessions
         FROM access.app_user WHERE $1::integer IS NULL OR id = $1 ORDER BY name",
    )
    .bind(id)
    .bind(used_after.to_string())
    .bind(now.to_string())
    .fetch_all(db)
    .await?;
    rows.into_iter().map(user).collect()
}

pub async fn all(db: &mut PgConnection, used_after: Timestamp, now: Timestamp) -> Result<Vec<User>, sqlx::Error> {
    read(db, None, used_after, now).await
}

/// One user, held until the transaction ends, so that two changes come one after the other.
pub async fn hold(
    db: &mut PgConnection,
    id: i32,
    used_after: Timestamp,
    now: Timestamp,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query("SELECT FROM access.app_user WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *db).await?;
    Ok(read(db, Some(id), used_after, now).await?.pop())
}

pub struct NewRow<'a> {
    pub name: &'a str,
    pub display_name: &'a str,
    pub role: Role,
    pub password_hash: &'a str,
}

/// The number of the new user, or `None` if the name is taken.
pub async fn add(db: &mut PgConnection, new: NewRow<'_>) -> Result<Option<i32>, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO access.app_user (name, display_name, role, password_hash)
         VALUES ($1, $2, $3::access.role, $4) ON CONFLICT (name) DO NOTHING RETURNING id",
    )
    .bind(new.name)
    .bind(new.display_name)
    .bind(new.role.code())
    .bind(new.password_hash)
    .fetch_optional(db)
    .await
}

pub async fn rename(db: &mut PgConnection, id: i32, display_name: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE access.app_user SET display_name = $2, version = version + 1, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(display_name)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn set_role(db: &mut PgConnection, id: i32, role: Role) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE access.app_user SET role = $2::access.role, version = version + 1, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(role.code())
    .execute(db)
    .await?;
    Ok(())
}

/// Also unlocks: who sets a new password wants the user to get in.
pub async fn set_password(db: &mut PgConnection, id: i32, hash: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE access.app_user SET password_hash = $2, wrong_passwords = 0, locked_until = NULL,
             version = version + 1, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(hash)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn set_disabled(db: &mut PgConnection, id: i32, is_disabled: bool) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE access.app_user SET is_disabled = $2, version = version + 1, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(is_disabled)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn unlock(db: &mut PgConnection, id: i32) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE access.app_user SET wrong_passwords = 0, locked_until = NULL, version = version + 1, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn version(db: &mut PgConnection, id: i32) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar("SELECT version FROM access.app_user WHERE id = $1").bind(id).fetch_one(db).await
}

pub async fn clients(db: &mut PgConnection, id: i32) -> Result<Vec<String>, sqlx::Error> {
    // the order of bytes, because the program searches the list in that order
    sqlx::query_scalar("SELECT client FROM access.user_client WHERE user_id = $1 ORDER BY client COLLATE \"C\"")
        .bind(id)
        .fetch_all(db)
        .await
}

pub async fn set_clients(db: &mut PgConnection, id: i32, codes: &[String]) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM access.user_client WHERE user_id = $1 AND client <> ALL ($2)")
        .bind(id)
        .bind(codes)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO access.user_client (user_id, client) SELECT $1, unnest($2::text[]) ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(codes)
    .execute(&mut *db)
    .await?;
    sqlx::query("UPDATE access.app_user SET version = version + 1, updated_at = now() WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// What signing in needs to know of a user.
#[derive(sqlx::FromRow)]
pub struct Credentials {
    pub id: i32,
    pub password_hash: String,
    pub is_disabled: bool,
    pub wrong_passwords: i32,
    locked_until: Option<Micros>,
}

impl Credentials {
    pub fn locked_until(&self) -> Result<Option<Timestamp>, sqlx::Error> {
        moments(self.locked_until)
    }
}

/// Held until the transaction ends, so that tries at the same moment are all counted.
pub async fn credentials(db: &mut PgConnection, name: &str) -> Result<Option<Credentials>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, password_hash, is_disabled, wrong_passwords,
             (extract(epoch FROM locked_until) * 1000000)::bigint AS locked_until
         FROM access.app_user WHERE name = $1 FOR UPDATE",
    )
    .bind(name)
    .fetch_optional(db)
    .await
}

pub async fn count_wrong_password(
    db: &mut PgConnection,
    id: i32,
    wrong: i32,
    locked_until: Option<Timestamp>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE access.app_user SET wrong_passwords = $2, locked_until = $3::timestamptz, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(wrong)
    .bind(locked_until.map(|at| at.to_string()))
    .execute(db)
    .await?;
    Ok(())
}

pub async fn note_sign_in(db: &mut PgConnection, id: i32, now: Timestamp) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE access.app_user SET wrong_passwords = 0, locked_until = NULL, signed_in_at = $2::timestamptz,
             updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(now.to_string())
    .execute(db)
    .await?;
    Ok(())
}
