//! The command that loads a trading day by hand.

use std::process::ExitCode;
use std::time::{Duration, Instant};

use anyhow::{Context, Error, Result, ensure};
use day_cycle::{Folders, LoadError, Places, SegmentClosing, read_layout};
use jiff::civil::Date;
use kernel::{State, ist};
use platform::db;
use positions::Closing;
use reference::in_words;

use crate::automatic_day::folders;
use crate::settings::Installation;

/// Intake loads by itself, and a person who runs the command in that moment has nothing to do but wait too.
const WAITS_FOR: Duration = Duration::from_secs(120);
const ASKS_EVERY: Duration = Duration::from_millis(200);

pub async fn run(site: &Installation, day: Date, accept_doubtful: bool) -> Result<ExitCode> {
    let Folders { days: folder, margin_files, opening } = folders(site);
    let opening = read_layout(&opening).map_err(Error::msg)?;
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let pool = db::pool(&login, 1);
    let check = db::check(&pool).await;
    ensure!(check.state == State::Ok, "the database {}", check.detail);
    let mut db = pool.acquire().await.context("connecting to the database")?;
    let places = Places { folder: &folder, margin_files: &margin_files, opening: opening.as_ref() };
    let report = patiently(async || day_cycle::load_day(&mut db, &places, day, accept_doubtful).await).await?;
    print!("{report}");
    let closed = patiently(async || day_cycle::close_days(&mut db, ist::now().date()).await).await?;
    print!("{}", closings(&closed));
    Ok(if report.is_good() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

async fn patiently<T>(mut work: impl AsyncFnMut() -> Result<T, LoadError>) -> Result<T, LoadError> {
    let since = Instant::now();
    loop {
        match work().await {
            Err(LoadError::Busy) if since.elapsed() < WAITS_FOR => tokio::time::sleep(ASKS_EVERY).await,
            result => return result,
        }
    }
}

/// The days that ended with this load. One that waits is named by the status page when it is overdue.
fn closings(all: &[SegmentClosing]) -> String {
    let closed = |c: &SegmentClosing| {
        let Closing::Done { positions, clients, incomplete } = c.closing else { return None };
        let doubt = if incomplete > 0 { format!(", {incomplete} of them incomplete") } else { String::new() };
        let (segment, day) = (c.segment.label(), in_words(c.day));
        Some(format!("  {segment:<14}{day}: {positions} positions of {clients} clients{doubt}\n"))
    };
    let lines: String = all.iter().filter_map(closed).collect();
    if lines.is_empty() { lines } else { format!("\nDays that are closed now, see day-results\n{lines}") }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use kernel::Segment;

    use super::*;

    #[tokio::test]
    async fn a_load_waits_while_another_one_runs() {
        let mut busy = 2;
        let mut work = async || {
            busy -= 1;
            if busy >= 0 { Err(LoadError::Busy) } else { Ok("loaded") }
        };
        assert_eq!(patiently(&mut work).await.unwrap(), "loaded");
    }

    #[test]
    fn a_load_names_the_days_it_closed_and_no_others() {
        let one = |segment, closing| SegmentClosing { day: date(2026, 12, 28), segment, closing };
        let done = Closing::Done { positions: 12, clients: 5, incomplete: 1 };
        let text = closings(&[one(Segment::NseFo, done), one(Segment::Mcx, Closing::WaitsForPrices)]);
        let expected = "\nDays that are closed now, see day-results
  NSE F&O       28 Dec 2026: 12 positions of 5 clients, 1 of them incomplete\n";
        assert_eq!(text, expected);
        assert_eq!(closings(&[one(Segment::Mcx, Closing::Unchanged)]), "");
    }
}
