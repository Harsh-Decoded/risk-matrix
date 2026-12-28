//! Keeps what the margins follow from in memory, and changes to newer margin files in a single step.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use kernel::{Check, State};
use margin::{Bases, Choices};
use market_data::CurrentMarket;
use platform::board::Board;
use platform::db::{self, PgPool};
use reference::Snapshot;
use tokio::sync::watch;
use tokio::task::spawn_blocking;
use tokio::time::Instant;

use crate::settings::Installation;

const PART: &str = "Margin files";
const EVERY: Duration = Duration::from_secs(2);
/// Longer than the largest files take to read.
const VALID_FOR: Duration = Duration::from_secs(120);
/// Reading takes seconds, so files that cannot be read are not tried all the time.
const AGAIN_AFTER_A_FAILURE: Duration = Duration::from_secs(60);

/// `None` until the first day is loaded.
pub type CurrentBases = watch::Receiver<Option<Arc<Bases>>>;

/// A load of a day ends with a newer day in the market, also when only margin files are new.
pub fn watch(site: &Installation, board: Arc<Board>, mut market: CurrentMarket) -> Result<CurrentBases> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let pool = db::pool(&login, 1);
    let folder = site.paths.margin_files();
    let (newest, bases) = watch::channel(None);
    tokio::spawn(async move {
        let mut held: Option<(Arc<Snapshot>, Arc<Bases>)> = None;
        let mut read_at = Instant::now();
        loop {
            let day = market.borrow_and_update().as_ref().map(|m| Arc::clone(m.day()));
            let is_same = |day: &Arc<Snapshot>| held.as_ref().is_some_and(|(of, _)| Arc::ptr_eq(of, day));
            let is_unread = held.as_ref().is_some_and(|(_, bases)| bases.has_unread_files());
            let try_again = is_unread && read_at.elapsed() >= AGAIN_AFTER_A_FAILURE;
            let mut problem = None;
            if let Some(day) = day.filter(|day| !is_same(day) || try_again) {
                let result = read(&pool, folder.clone(), Arc::clone(&day)).await;
                read_at = Instant::now();
                match result {
                    // every margin is calculated again with other files, so the same ones are not passed on
                    Ok(bases) if is_same(&day) && held.as_ref().is_some_and(|(_, b)| b.checks() == bases.checks()) => {}
                    Ok(bases) => {
                        tracing::info!(
                            event = "margin_files.in_memory",
                            data_version = day.version,
                            "the margin files are in memory"
                        );
                        newest.send_replace(Some(Arc::clone(&bases)));
                        held = Some((day, bases));
                    }
                    Err(e) => {
                        tracing::warn!(event = "margin_files.not_readable", "the margin files cannot be read: {e:#}");
                        problem =
                            Some(Check::new(PART, State::Warning, "cannot be read now, the last ones stay in use"));
                    }
                }
            }
            let mut checks = held.as_ref().map(|(_, bases)| bases.checks()).unwrap_or_default();
            checks.extend(problem);
            board.post(PART, VALID_FOR, checks);
            tokio::time::sleep(EVERY).await;
        }
    });
    Ok(bases)
}

async fn read(pool: &PgPool, folder: std::path::PathBuf, day: Arc<Snapshot>) -> Result<Arc<Bases>> {
    let choices = Choices::read(&mut *pool.acquire().await?, &day).await?;
    Ok(spawn_blocking(move || Arc::new(choices.load(&folder, &day))).await?)
}
