//! Keeps the finished day in memory together with its prices, and changes to a newer one in a single step.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{Check, State, ist};
use market_data::{CurrentMarket, Kept, Market};
use platform::board::Board;
use platform::db::{self, PgConnection, PgPool};
use reference::Snapshot;
use tokio::sync::watch;
use tokio::task::spawn_blocking;

use crate::settings::Installation;

const PART: &str = "Trading day";
/// Also the time in which every feed has noticed a newer day.
const EVERY: Duration = Duration::from_secs(2);
/// Longer than the largest day takes to read.
const VALID_FOR: Duration = Duration::from_secs(60);

/// Prices go into the market that is returned here, and everybody reads them there. The first one starts with `saved`.
pub fn watch(site: &Installation, board: Arc<Board>, mut saved: Option<Kept>) -> Result<CurrentMarket> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let pool = db::pool(&login, 1);
    let (newest, market) = watch::channel(None);
    tokio::spawn(async move {
        let mut held: Option<Held> = None;
        let mut before: Option<Arc<Market>> = None;
        let mut last_problem = String::new();
        loop {
            if let (Some(old), Some(new)) = (before.take(), &held) {
                // whatever the feeds still gave to the old one while the new one took over
                new.market.take_back(&old.keep());
            }
            let today = ist::now().date();
            let problem = match newer(&pool, today, held.as_ref(), &mut saved).await {
                Ok(None) => String::new(),
                Ok(Some(market)) => {
                    let day = market.day();
                    let contracts: usize = day.days.values().map(|d| d.contracts().len()).sum();
                    tracing::info!(
                        event = "day.in_memory",
                        data_version = day.version,
                        contracts,
                        "the trading day is in memory"
                    );
                    newest.send_replace(Some(Arc::clone(&market)));
                    before = held.replace(Held { today, market }).map(|h| h.market);
                    String::new()
                }
                Err(e) => format!("{e:#}"),
            };
            if !problem.is_empty() && problem != last_problem {
                tracing::warn!(event = "day.not_readable", "the trading day cannot be read: {problem}");
            }
            board.post(PART, VALID_FOR, checks(held.as_ref(), today, !problem.is_empty()));
            last_problem = problem;
            tokio::time::sleep(EVERY).await;
        }
    });
    Ok(market)
}

/// What was read, and the date it was read for: at midnight another day can be the current one.
struct Held {
    today: Date,
    market: Arc<Market>,
}

/// The day as it stands in the database, when that is not what is held already. It starts with today's prices so far,
/// and with Greeks for the same options.
async fn newer(
    pool: &PgPool,
    today: Date,
    held: Option<&Held>,
    saved: &mut Option<Kept>,
) -> Result<Option<Arc<Market>>> {
    let mut db = pool.acquire().await?;
    let version = reference::data_version(&mut db).await?;
    if held.is_some_and(|h| h.today == today && h.market.day().version == version) {
        return Ok(None);
    }
    let snapshot = Arc::new(reference::read_snapshot(&mut db, today).await?);
    let (old, saved) = (held.map(|h| Arc::clone(&h.market)), saved.take());
    Ok(Some(spawn_blocking(move || Arc::new(following(old.as_deref(), saved, snapshot))).await?))
}

fn following(old: Option<&Market>, saved: Option<Kept>, day: Arc<Snapshot>) -> Market {
    let new = Market::new(day);
    if let Some(saved) = saved {
        new.take_back(&saved);
    }
    if let Some(old) = old {
        new.take_back(&old.keep());
        new.want_greeks(old.wanted());
        new.renew_greeks(Timestamp::now());
    }
    new
}

fn checks(held: Option<&Held>, today: Date, cannot_be_read: bool) -> Vec<Check> {
    let mut out = held.map(|h| h.market.day().checks(today)).unwrap_or_default();
    match (cannot_be_read, held) {
        (true, Some(_)) => out.push(Check::new(PART, State::Warning, "cannot be read now, the last one stays in use")),
        (true, None) => out.push(Check::new(PART, State::Warning, "cannot be read from the database")),
        (false, _) => {}
    }
    out
}

/// For the commands about a day: the one that was asked for, or the newest loaded one up to today.
pub async fn or_newest(day: Option<Date>, db: &mut PgConnection) -> Result<Date> {
    if let Some(day) = day {
        return Ok(day);
    }
    let newest = reference::read_snapshot(db, ist::now().date()).await?;
    newest.days.values().map(|d| d.date).max().context("no trading day is loaded")
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn a_day_that_cannot_be_read_again_stays_in_use_and_says_so() {
        let today = date(2026, 12, 29);
        let held = Held { today, market: Arc::new(Market::new(Arc::default())) };
        let good = checks(Some(&held), today, false);
        let bad = checks(Some(&held), today, true);
        assert_eq!(bad[..good.len()], good);
        assert_eq!(bad.last().unwrap().state, State::Warning);
        assert_eq!(checks(None, today, true).len(), 1);
    }
}
