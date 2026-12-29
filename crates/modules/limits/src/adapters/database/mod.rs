//! The module's tables in PostgreSQL.

mod alerts;
mod bans;
mod index_options;
mod limits;
mod open_interest;
mod rules;

pub use alerts::*;
pub use bans::*;
pub use index_options::*;
pub use limits::*;
pub use open_interest::*;
pub use rules::*;

use sqlx::PgConnection;

/// Something stands in the database that this program cannot have written.
fn unexpected(what: &str, text: &str) -> sqlx::Error {
    sqlx::Error::Decode(format!("the database has {text:?} for {what}").into())
}

/// Numbers that rise with every change: of the limits and what is compared with them, and of the banned stocks.
pub async fn list_versions(db: &mut PgConnection) -> Result<(i64, i64), sqlx::Error> {
    sqlx::query_as("SELECT version, bans FROM limits.list_version").fetch_one(db).await
}

async fn raise_ban_version(db: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE limits.list_version SET bans = bans + 1, updated_at = now()").execute(db).await?;
    Ok(())
}

async fn raise_version(db: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE limits.list_version SET version = version + 1, updated_at = now()").execute(db).await?;
    Ok(())
}
