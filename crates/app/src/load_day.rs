//! The command that loads a trading day by hand.

use std::process::ExitCode;

use anyhow::{Context, Result, ensure};
use jiff::civil::Date;
use kernel::State;
use platform::db;

use crate::settings::Installation;

/// Where the files of the days lie, among the folders that other machines fill.
const FOLDER: &str = "day-files";

pub async fn run(site: &Installation, day: Date, accept_doubtful: bool) -> Result<ExitCode> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let pool = db::pool(&login, 1);
    let check = db::check(&pool).await;
    ensure!(check.state == State::Ok, "the database {}", check.detail);
    let folder = site.paths.share(FOLDER);
    let mut db = pool.acquire().await.context("connecting to the database")?;
    let report = day_cycle::load_day(&mut db, &folder, &site.paths.margin_files(), day, accept_doubtful).await?;
    print!("{report}");
    Ok(if report.is_good() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}
