//! Core's work on limits: checks every client whose figures changed, and says on the status page how the limits stand.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use jiff::Timestamp;
use limits::{Keeper, ReportedTrades, Sources};
use market_data::CurrentMarket;
use platform::board::Board;
use platform::db;
use positions::Positions;
use tokio::sync::watch;

use crate::live_margins::CurrentMargins;
use crate::settings::Installation;

const PART: &str = "Limits";
/// As often as the positions take in new prices.
const EVERY: Duration = Duration::from_millis(500);
const VALID_FOR: Duration = Duration::from_secs(60);
/// One for the checks, and one to read what is known of the banned stocks.
const POOL: u32 = 2;

/// Nothing is checked or written before `run`.
pub fn keeper(
    site: &Installation,
    positions: Arc<Positions>,
    market: CurrentMarket,
    margins: CurrentMargins,
    own_trades: watch::Receiver<Option<Arc<ReportedTrades>>>,
) -> Result<Keeper> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let sources = Sources { positions, market, margins, own_trades, margin_files: site.paths.margin_files() };
    Ok(Keeper::new(db::pool(&login, POOL), sources))
}

pub fn run(mut keeper: Keeper, board: Arc<Board>) {
    tokio::spawn(async move {
        loop {
            let checks = keeper.step(Timestamp::now()).await;
            board.post(PART, VALID_FOR, checks);
            tokio::time::sleep(EVERY).await;
        }
    });
}
