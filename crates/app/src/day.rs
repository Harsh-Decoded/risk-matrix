//! Keeps the finished day in memory, and changes to a newer one in a single step.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use jiff::civil::Date;
use kernel::{Check, State, ist};
use platform::board::Board;
use platform::db::{self, PgPool};
use reference::Snapshot;

use crate::settings::Installation;

const PART: &str = "Trading day";
const EVERY: Duration = Duration::from_secs(2);
/// Longer than the largest day takes to read.
const VALID_FOR: Duration = Duration::from_secs(60);

pub fn watch(site: &Installation, board: Arc<Board>) -> Result<()> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let pool = db::pool(&login, 1);
    tokio::spawn(async move {
        let mut held: Option<Held> = None;
        let mut last_problem = String::new();
        loop {
            let today = ist::now().date();
            let problem = match newer(&pool, today, held.as_ref()).await {
                Ok(None) => String::new(),
                Ok(Some(snapshot)) => {
                    let contracts: usize = snapshot.days.values().map(|d| d.contracts().len()).sum();
                    tracing::info!(version = snapshot.version, contracts, "the trading day is in memory");
                    held = Some(Held { today, snapshot });
                    String::new()
                }
                Err(e) => format!("{e:#}"),
            };
            if !problem.is_empty() && problem != last_problem {
                tracing::warn!("the trading day cannot be read: {problem}");
            }
            board.post(PART, VALID_FOR, checks(held.as_ref(), today, !problem.is_empty()));
            last_problem = problem;
            tokio::time::sleep(EVERY).await;
        }
    });
    Ok(())
}

/// What was read, and the date it was read for: at midnight another day can be the current one.
struct Held {
    today: Date,
    snapshot: Snapshot,
}

/// The day as it stands in the database, when that is not what is held already.
async fn newer(pool: &PgPool, today: Date, held: Option<&Held>) -> Result<Option<Snapshot>> {
    let mut db = pool.acquire().await?;
    let version = reference::data_version(&mut db).await?;
    if held.is_some_and(|h| h.today == today && h.snapshot.version == version) {
        return Ok(None);
    }
    Ok(Some(reference::read_snapshot(&mut db, today).await?))
}

fn checks(held: Option<&Held>, today: Date, cannot_be_read: bool) -> Vec<Check> {
    let mut out = held.map(|h| h.snapshot.checks(today)).unwrap_or_default();
    match (cannot_be_read, held) {
        (true, Some(_)) => out.push(Check::new(PART, State::Warning, "cannot be read now, the last one stays in use")),
        (true, None) => out.push(Check::new(PART, State::Warning, "cannot be read from the database")),
        (false, _) => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn a_day_that_cannot_be_read_again_stays_in_use_and_says_so() {
        let today = date(2026, 12, 29);
        let held = Held { today, snapshot: Snapshot::default() };
        let good = checks(Some(&held), today, false);
        let bad = checks(Some(&held), today, true);
        assert_eq!(bad[..good.len()], good);
        assert_eq!(bad.last().unwrap().state, State::Warning);
        assert_eq!(checks(None, today, true).len(), 1);
    }
}
