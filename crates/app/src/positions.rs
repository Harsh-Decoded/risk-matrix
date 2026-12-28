//! Core's work on positions: keeps them up to date, and says on the status page how they stand.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use jiff::Timestamp;
use market_data::CurrentMarket;
use platform::board::Board;
use platform::db;
use positions::{Keeper, Positions};

use crate::settings::Installation;

const PART: &str = "Positions";
/// A new trade shall show in the figures within two seconds. Intake needs up to one of them.
const EVERY: Duration = Duration::from_millis(500);
/// Longer than a whole day of trades takes to read.
const VALID_FOR: Duration = Duration::from_secs(60);

pub fn watch(site: &Installation, board: Arc<Board>, market: CurrentMarket) -> Result<Arc<Positions>> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let mut keeper = Keeper::new(db::pool(&login, 1));
    let positions = keeper.positions();
    tokio::spawn(async move {
        loop {
            let newest = market.borrow().clone();
            let checks = keeper.step(newest.as_ref(), Timestamp::now()).await;
            board.post(PART, VALID_FOR, checks);
            tokio::time::sleep(EVERY).await;
        }
    });
    Ok(positions)
}
