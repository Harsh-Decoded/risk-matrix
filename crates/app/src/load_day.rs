//! The command that loads a trading day by hand.

use std::io;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, Result, bail, ensure};
use day_cycle::Places;
use jiff::civil::Date;
use kernel::State;
use platform::db;
use positions::Layout;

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
    Ok(if report.is_good() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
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
