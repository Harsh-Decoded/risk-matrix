//! Core's look for trades with our own clients on both sides.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use jiff::civil::Date;
use kernel::{Check, State};
use limits::{ReportedTrade, ReportedTrades};
use platform::board::Board;
use platform::db;
use positions::Positions;
use tokio::sync::watch;
use trades::OwnTrades;

use crate::settings::Installation;

const PART: &str = "Trades between clients";
/// Nobody can prevent such a trade any more when it is seen here, so there is no hurry.
const EVERY: Duration = Duration::from_secs(2);
const VALID_FOR: Duration = Duration::from_secs(60);

pub fn watch(
    site: &Installation,
    board: Arc<Board>,
    positions: Arc<Positions>,
) -> Result<watch::Receiver<Option<Arc<ReportedTrades>>>> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let mut own = OwnTrades::new(db::pool(&login, 1));
    let (newest, trades) = watch::channel(None);
    tokio::spawn(async move {
        loop {
            let check = match positions.read(|live| live.day()) {
                Some(day) => step(&mut own, day, &newest).await,
                None => Check::new(PART, State::Waiting, "they wait for the positions"),
            };
            board.post(PART, VALID_FOR, vec![check]);
            tokio::time::sleep(EVERY).await;
        }
    });
    Ok(trades)
}

async fn step(own: &mut OwnTrades, day: Date, newest: &watch::Sender<Option<Arc<ReportedTrades>>>) -> Check {
    match own.step(day).await {
        Ok(true) => {
            let reported = |t: &trades::OwnTrade| ReportedTrade {
                contract: t.contract,
                number: t.number.clone(),
                buyer: t.buyer.clone(),
                seller: t.seller.clone(),
            };
            let trades = own.found().iter().map(reported).collect();
            newest.send_replace(Some(Arc::new(ReportedTrades { day, trades })));
        }
        Ok(false) => {}
        Err(e) => {
            return Check::new(PART, State::Warning, format!("the database cannot be read, so new ones wait: {e}"));
        }
    }
    let found = own.found().len();
    match own.without_number() {
        0 => Check::new(PART, State::Ok, format!("{found} today")),
        unknown => {
            let detail = format!(
                "{found} today; {unknown} trades have no number of the exchange, so nobody can see who was on the other side"
            );
            Check::new(PART, State::Warning, detail)
        }
    }
}
