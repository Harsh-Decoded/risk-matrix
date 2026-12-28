//! The command that reads a recorded session of an exchange line and compares it with that day's closing prices.

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, ensure};
use kernel::{Segment, State, ist};
use market_data::{ExchangeFormats, Market, PacketFormats, PcapFile};
use platform::db;
use reference::{in_words, read_snapshot};

use crate::core::mcx_list;
use crate::settings::Installation;
use crate::show_prices::contract_in_words;

pub async fn run(site: &Installation, segment: Segment, file: &Path) -> Result<ExitCode> {
    let cannot_be_read = |reason| anyhow!("{} cannot be read: {reason}", file.display());
    let mut recording = PcapFile::open(file).map_err(cannot_be_read)?;
    let started = recording.started().map_err(cannot_be_read)?;
    let day = ist::from_utc(started).date();

    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let pool = db::pool(&login, 1);
    let check = db::check(&pool).await;
    ensure!(check.state == State::Ok, "the database {}", check.detail);
    let mut db = pool.acquire().await.context("connecting to the database")?;
    let snapshot = Arc::new(read_snapshot(&mut db, day).await?);
    let loaded = snapshot.days.get(&segment).filter(|d| d.date == day);
    ensure!(loaded.is_some(), "the {segment} contracts of {} are not loaded", in_words(day));
    let closes = reference::closing_prices(&mut db, segment, day).await?;
    ensure!(
        !closes.is_empty(),
        "the {segment} closing prices of {} are not loaded: they come with the next trading day",
        in_words(day)
    );

    let market = Market::new(Arc::clone(&snapshot));
    let mut reader = ExchangeFormats::new(mcx_list(site)).reader(segment).map_err(|reason| anyhow!(reason))?;
    let report = market_data::check_recording(segment, &mut recording, &mut *reader, &market, &closes);
    let name = |id| {
        let contract = loaded.and_then(|d| d.contracts().iter().find(|c| c.id == id));
        contract.map_or_else(String::new, |c| {
            let expiry = c.identity.expiry().map_or_else(String::new, |day| format!(" {}", in_words(day)));
            format!("{}{expiry} {}", c.identity.symbol(), contract_in_words(&c.identity))
        })
    };
    print!("{segment}\n{}", report.in_words(name));
    Ok(if report.is_good() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}
