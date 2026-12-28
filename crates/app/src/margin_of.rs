//! The command that shows the margin of any list of positions step by step.

use std::collections::BTreeMap;
use std::io::Read;
use std::process::ExitCode;

use anyhow::{Context, Result, bail, ensure};
use kernel::ist;
use margin::{Choices, ClosingPrices, ListedPosition, On, explain};
use platform::db;
use reference::Snapshot;

use crate::settings::Installation;

pub async fn run(site: &Installation, tomorrow: bool, first_file: bool) -> Result<ExitCode> {
    let mut list = Vec::new();
    std::io::stdin().read_to_end(&mut list).context("reading the list")?;
    let lines = margin::position_list(&list).context("the list of positions")?;
    let bad: Vec<_> = lines.bad.reasons().map(|(why, c)| format!("line {}: {why}", c.first_line)).collect();
    ensure!(bad.is_empty(), "the list of positions: {}", bad.join("; "));

    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let pool = db::pool(&login, 1);
    let mut db = pool.acquire().await.context("connecting to the database")?;
    let day = reference::read_snapshot(&mut db, ist::now().date()).await?;
    // a contract can stand in the list twice
    let mut positions: BTreeMap<i64, i64> = BTreeMap::new();
    for position in &lines.good {
        *positions.entry(find(&day, position)?).or_default() += position.quantity;
    }
    let bases = Choices::read(&mut db, &day).await?.load(&site.paths.margin_files(), &day);
    let basis = if first_file { &bases.first } else { &bases.newest };
    let on = if tomorrow { On::Tomorrow } else { On::Today };
    let margin = margin::margin(basis, on, positions, &ClosingPrices::new(&day));
    print!("{}", explain(&margin, basis, on, &day));
    Ok(if margin.missing.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// The number of the contract.
fn find(day: &Snapshot, position: &ListedPosition) -> Result<i64> {
    let ListedPosition { segment, identity, .. } = position;
    let contracts = day.days.get(segment).map(|d| d.contracts()).unwrap_or_default();
    match contracts.iter().find(|c| c.identity == *identity) {
        Some(contract) => Ok(contract.id),
        None => bail!("{segment} has no such contract today: {}", margin::name(identity)),
    }
}
