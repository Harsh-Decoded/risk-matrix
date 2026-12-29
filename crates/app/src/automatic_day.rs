//! Intake's work on the days: loads their files, closes them and cleans up without anybody asking.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use day_cycle::{Automatic, Folders};
use jiff::Timestamp;
use kernel::{Check, State};
use platform::board::Board;
use platform::db::{self, Login};

use crate::settings::Installation;

const PART: &str = "Day cycle";
const EVERY: Duration = Duration::from_secs(5);
/// Longer than the largest days take to load.
const VALID_FOR: Duration = Duration::from_secs(300);

pub fn folders(site: &Installation) -> Folders {
    Folders {
        days: site.paths.share("day-files"),
        downloads: site.paths.downloads(),
        margin_files: site.paths.margin_files(),
        opening: site.paths.settings().join("opening-file.txt"),
    }
}

/// Runs on a thread of its own, because reading a large file takes seconds in which the trades must go on.
pub fn start(site: &Installation, board: Arc<Board>) -> Result<()> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let automatic = Automatic::new(folders(site));
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().context("the day cycle")?;
    let work = move || runtime.block_on(keep_going(automatic, login, board));
    std::thread::Builder::new().name("day-cycle".into()).spawn(work).context("the day cycle")?;
    Ok(())
}

async fn keep_going(mut automatic: Automatic, login: Login, board: Arc<Board>) {
    let pool = db::pool(&login, 1);
    let mut last_problem = String::new();
    loop {
        let result = async { automatic.step(&mut *pool.acquire().await?, Timestamp::now()).await }.await;
        let problem = match result {
            Ok(checks) => {
                board.post(PART, VALID_FOR, checks);
                String::new()
            }
            Err(e) => {
                let detail = format!("the days are not loaded and closed now, the database: {e}");
                board.post(PART, VALID_FOR, vec![Check::new(PART, State::Failed, detail)]);
                e.to_string()
            }
        };
        if !problem.is_empty() && problem != last_problem {
            tracing::warn!(event = "day_cycle.no_database", problem, "the days are not loaded and closed now");
        }
        last_problem = problem;
        tokio::time::sleep(EVERY).await;
    }
}
