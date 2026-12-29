//! The command that loads a trading day by hand.

use std::io;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, Result, bail, ensure};
use day_cycle::{Places, SegmentClosing};
use jiff::civil::Date;
use kernel::{State, ist};
use platform::db;
use positions::{Closing, Layout};
use reference::in_words;

use crate::settings::Installation;

/// Where the files of the days lie, among the folders that other machines fill.
const FOLDER: &str = "day-files";
const OPENING: &str = "opening-file.txt";

pub async fn run(site: &Installation, day: Date, accept_doubtful: bool) -> Result<ExitCode> {
    let opening = opening_file(&site.paths.settings().join(OPENING))?;
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let pool = db::pool(&login, 1);
    let check = db::check(&pool).await;
    ensure!(check.state == State::Ok, "the database {}", check.detail);
    let folder = site.paths.share(FOLDER);
    let mut db = pool.acquire().await.context("connecting to the database")?;
    let margin_files = site.paths.margin_files();
    let places = Places { folder: &folder, margin_files: &margin_files, opening: opening.as_ref() };
    let report = day_cycle::load_day(&mut db, &places, day, accept_doubtful).await?;
    print!("{report}");
    print!("{}", closings(&day_cycle::close_days(&mut db, ist::now().date()).await?));
    Ok(if report.is_good() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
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

/// How the broker writes the opening positions. `None` when the desk has not said it yet.
fn opening_file(settings: &Path) -> Result<Option<Layout>> {
    let text = match std::fs::read_to_string(settings) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", settings.display())),
    };
    match Layout::read(&text) {
        Ok(layout) => Ok(Some(layout)),
        Err(problems) => {
            let all: Vec<String> = problems.iter().map(|p| format!("\n  {p}")).collect();
            bail!("{} cannot be used:{}", settings.display(), all.concat())
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use kernel::Segment;

    use super::*;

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
