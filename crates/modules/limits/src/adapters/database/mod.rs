//! The module's tables in PostgreSQL.

mod alerts;
mod bans;
mod index_options;
mod limits;
mod open_interest;
mod rules;
mod scenarios;

pub use alerts::*;
pub use bans::*;
pub use index_options::*;
pub use limits::*;
pub use open_interest::*;
pub use rules::*;
pub use scenarios::*;

use sqlx::PgConnection;

/// Something stands in the database that this program cannot have written.
fn unexpected(what: &str, text: &str) -> sqlx::Error {
    sqlx::Error::Decode(format!("the database has {text:?} for {what}").into())
}

/// What came of a change that somebody made on a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitChange {
    Done,
    /// The line is not as the person saw it any more. Nothing was changed.
    NotAsSeen,
    /// There is a line for the same already. Nothing was changed.
    IsTaken,
    /// There are as many as there may be. Nothing was changed.
    TooMany,
}

impl LimitChange {
    /// Whether `now` can take the place of `was` among `lines`.
    fn check<T: PartialEq>(lines: &[T], was: Option<&T>, now: Option<&T>, same_place: impl Fn(&T, &T) -> bool) -> Self {
        let is_moved = |now: &T| was.is_none_or(|was| !same_place(was, now));
        if was.is_some_and(|was| !lines.contains(was)) {
            Self::NotAsSeen
        } else if now.is_some_and(|now| is_moved(now) && lines.iter().any(|line| same_place(line, now))) {
            Self::IsTaken
        } else {
            Self::Done
        }
    }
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
