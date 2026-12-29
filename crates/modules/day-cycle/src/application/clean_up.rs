//! Deletes what nobody reads any more. What the law may ask for is not among it.

use std::io;
use std::path::Path;

use jiff::civil::Date;
use jiff::{Timestamp, ToSpan};
use kernel::Segment;
use sqlx::PgConnection;

use crate::adapters::folder::{self, FoundFile};
use crate::adapters::{journal, runs};
use crate::application::load::LoadError;
use crate::domain::input::{Input, STANDING};
use crate::domain::run::{Job, Run, RunResult};

const DAYS_FOR_LINES_WITHOUT_A_TRADE: i64 = 30;
/// The backup takes a kept file that is gone earlier for lost: DAYS_OF_KEPT_FILES in infra/backup/backup.sh.
const DAYS_FOR_THE_REST: i64 = 90;

/// Every step is complete by itself, so a stop in between leaves the rest for the next night.
pub async fn clean_up(
    db: &mut PgConnection,
    margin_files: &Path,
    downloads: &Path,
    today: Date,
) -> Result<Run, LoadError> {
    let started = Timestamp::now();
    let lines_from = today.saturating_sub(DAYS_FOR_LINES_WITHOUT_A_TRADE.days());
    let from = today.saturating_sub(DAYS_FOR_THE_REST.days());
    let standing = STANDING.map(|input| input.code());
    let gone = [
        ("lines of order files without a trade", trades::delete_left_out_before(db, lines_from).await?),
        ("lines of opening files without a contract", positions::delete_left_out_before(db, from).await?),
        ("closing values of indices", reference::delete_index_closes_before(db, from).await?),
        ("lines of open interest", limits::delete_delta_open_interest_before(db, from).await?),
        ("margin files", margin::day_files::delete_before(db, margin_files, from).await?),
        ("downloads", delete_downloads(downloads, from)?),
        ("entries about files", journal::delete_before(db, from, &standing).await?),
        ("reports and requests", runs::delete_before(db, from).await?),
    ];
    let gone: Vec<String> = gone.iter().filter(|(_, n)| *n > 0).map(|(what, n)| format!("{n} {what}")).collect();
    let summary =
        if gone.is_empty() { "nothing was old enough".to_string() } else { format!("deleted: {}", gone.join(", ")) };
    let run = Run { job: Job::CleanUp, day: None, started, ended: Timestamp::now(), result: RunResult::Fine, summary };
    runs::add(db, &run).await?;
    Ok(run)
}

/// What was fetched for days before `day`. BSE's and MCX's contracts stay, because these exchanges keep only the newest.
fn delete_downloads(downloads: &Path, day: Date) -> Result<u64, LoadError> {
    let problem = |problem| LoadError::Folder { folder: downloads.display().to_string(), problem };
    let entries = match std::fs::read_dir(downloads) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        entries => entries.map_err(problem)?,
    };
    let mut gone = 0;
    for entry in entries {
        let folder = entry.map_err(problem)?.path();
        let of: Option<Date> = folder.file_name().and_then(|n| n.to_str()?.parse().ok());
        if of.is_some_and(|of| of < day) {
            gone += folder::delete(&folder, |file| !is_only_copy(file)).map_err(problem)?;
        }
    }
    Ok(gone)
}

fn is_only_copy(file: &FoundFile) -> bool {
    use Segment::{BseCash, BseFo, Mcx};
    matches!(file.input, Some((Input::Contracts(BseCash | BseFo | Mcx), _)))
}
