//! The tables of saved settings and layouts.

use std::collections::BTreeMap;

use serde_json::Value;
use sqlx::PgConnection;

use super::{Micros, moment, unexpected};
use crate::domain::saved::{Layout, NewLayout};

pub async fn preferences(db: &mut PgConnection, user: i32) -> Result<BTreeMap<String, Value>, sqlx::Error> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT key, value::text FROM access.preference WHERE user_id = $1")
            .bind(user)
            .fetch_all(db)
            .await?;
    rows.into_iter().map(|(key, value)| Ok((key, value.parse().map_err(unexpected)?))).collect()
}

pub async fn save_preference(db: &mut PgConnection, user: i32, key: &str, value: &Value) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO access.preference (user_id, key, value) VALUES ($1, $2, $3::jsonb)
         ON CONFLICT (user_id, key) DO UPDATE SET value = excluded.value, updated_at = now()",
    )
    .bind(user)
    .bind(key)
    .bind(value.to_string())
    .execute(db)
    .await?;
    Ok(())
}

pub async fn remove_preference(db: &mut PgConnection, user: i32, key: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM access.preference WHERE user_id = $1 AND key = $2")
        .bind(user)
        .bind(key)
        .execute(db)
        .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i32,
    table_name: String,
    name: String,
    owner_id: i32,
    owner: String,
    is_shared: bool,
    is_for_everyone: bool,
    body: String,
    updated_at: Micros,
    updated_by: String,
}

fn layout(row: Row) -> Result<Layout, sqlx::Error> {
    Ok(Layout {
        id: row.id,
        table: row.table_name,
        name: row.name,
        owner_id: row.owner_id,
        owner: row.owner,
        is_shared: row.is_shared,
        is_for_everyone: row.is_for_everyone,
        body: row.body.parse().map_err(unexpected)?,
        updated_at: moment(row.updated_at)?,
        updated_by: row.updated_by,
    })
}

/// The user's own layouts of a table and the shared ones.
pub async fn layouts(db: &mut PgConnection, user: i32, table: &str) -> Result<Vec<Layout>, sqlx::Error> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT l.id, l.table_name, l.name, l.owner_id, u.display_name AS owner, l.is_shared, l.is_for_everyone,
             l.body::text AS body, (extract(epoch FROM l.updated_at) * 1000000)::bigint AS updated_at, l.updated_by
         FROM access.layout l JOIN access.app_user u ON u.id = l.owner_id
         WHERE l.table_name = $2 AND (l.owner_id = $1 OR l.is_shared) ORDER BY l.name, l.id",
    )
    .bind(user)
    .bind(table)
    .fetch_all(db)
    .await?;
    rows.into_iter().map(layout).collect()
}

/// One layout, held until the transaction ends.
pub async fn hold_layout(db: &mut PgConnection, id: i32) -> Result<Option<Layout>, sqlx::Error> {
    let row: Option<Row> = sqlx::query_as(
        "SELECT l.id, l.table_name, l.name, l.owner_id, u.display_name AS owner, l.is_shared, l.is_for_everyone,
             l.body::text AS body, (extract(epoch FROM l.updated_at) * 1000000)::bigint AS updated_at, l.updated_by
         FROM access.layout l JOIN access.app_user u ON u.id = l.owner_id
         WHERE l.id = $1 FOR UPDATE OF l",
    )
    .bind(id)
    .fetch_optional(db)
    .await?;
    row.map(layout).transpose()
}

/// Only one layout of a table is the one for everybody, so the earlier one makes room.
async fn make_room(db: &mut PgConnection, new: &NewLayout) -> Result<(), sqlx::Error> {
    if new.is_for_everyone {
        sqlx::query("UPDATE access.layout SET is_for_everyone = false, updated_at = now() WHERE table_name = $1 AND is_for_everyone")
            .bind(&new.table)
            .execute(db)
            .await?;
    }
    Ok(())
}

/// The number of the new layout, or `None` if its owner already has one with this name.
pub async fn add_layout(
    db: &mut PgConnection,
    owner: i32,
    by: &str,
    new: &NewLayout,
) -> Result<Option<i32>, sqlx::Error> {
    make_room(db, new).await?;
    sqlx::query_scalar(
        "INSERT INTO access.layout (table_name, name, owner_id, is_shared, is_for_everyone, body, updated_by)
         VALUES ($1, $2, $3, $4, $5, $6::jsonb, $7) ON CONFLICT (owner_id, table_name, name) DO NOTHING RETURNING id",
    )
    .bind(&new.table)
    .bind(&new.name)
    .bind(owner)
    .bind(new.is_shared)
    .bind(new.is_for_everyone)
    .bind(new.body.to_string())
    .bind(by)
    .fetch_optional(db)
    .await
}

/// False if the owner already has another layout with this name.
pub async fn change_layout(
    db: &mut PgConnection,
    old: &Layout,
    by: &str,
    new: &NewLayout,
) -> Result<bool, sqlx::Error> {
    make_room(db, new).await?;
    let done = sqlx::query(
        "UPDATE access.layout SET name = $2, is_shared = $3, is_for_everyone = $4, body = $5::jsonb, updated_by = $6,
             updated_at = now()
         WHERE id = $1 AND NOT EXISTS (SELECT FROM access.layout other
             WHERE other.owner_id = $7 AND other.table_name = $8 AND other.name = $2 AND other.id <> $1)",
    )
    .bind(old.id)
    .bind(&new.name)
    .bind(new.is_shared)
    .bind(new.is_for_everyone)
    .bind(new.body.to_string())
    .bind(by)
    .bind(old.owner_id)
    .bind(&old.table)
    .execute(&mut *db)
    .await?;
    if !new.is_shared {
        // who chose it does not see it any more
        sqlx::query("DELETE FROM access.chosen_layout WHERE layout_id = $1 AND user_id <> $2")
            .bind(old.id)
            .bind(old.owner_id)
            .execute(db)
            .await?;
    }
    Ok(done.rows_affected() == 1)
}

pub async fn remove_layout(db: &mut PgConnection, id: i32) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM access.layout WHERE id = $1").bind(id).execute(db).await?;
    Ok(())
}

pub async fn chosen_layout(db: &mut PgConnection, user: i32, table: &str) -> Result<Option<i32>, sqlx::Error> {
    sqlx::query_scalar("SELECT layout_id FROM access.chosen_layout WHERE user_id = $1 AND table_name = $2")
        .bind(user)
        .bind(table)
        .fetch_optional(db)
        .await
}

pub async fn choose_layout(
    db: &mut PgConnection,
    user: i32,
    table: &str,
    layout: Option<i32>,
) -> Result<(), sqlx::Error> {
    let Some(layout) = layout else {
        sqlx::query("DELETE FROM access.chosen_layout WHERE user_id = $1 AND table_name = $2")
            .bind(user)
            .bind(table)
            .execute(db)
            .await?;
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO access.chosen_layout (user_id, table_name, layout_id) VALUES ($1, $2, $3)
         ON CONFLICT (user_id, table_name) DO UPDATE SET layout_id = excluded.layout_id, updated_at = now()",
    )
    .bind(user)
    .bind(table)
    .bind(layout)
    .execute(db)
    .await?;
    Ok(())
}
