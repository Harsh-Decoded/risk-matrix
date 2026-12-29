//! Reads what a history is made of.

use std::collections::BTreeMap;

use jiff::ToSpan;
use jiff::civil::Date;
use reference::ClientFunds;
use sqlx::PgConnection;

use crate::domain::history::{self, FundsOfDay, History, Sources, margins_from, year_of};

/// What every one of these clients, or everybody, gained and needed on the trading days from the first to the last.
pub async fn history(
    db: &mut PgConnection,
    (first, last): (Date, Date),
    clients: Option<&[String]>,
) -> Result<History, sqlx::Error> {
    let calendar = reference::calendar(db).await?;
    let (results_of, margins_of) = ((year_of(first), last), (margins_from(first), last));
    let mut funds = BTreeMap::new();
    for day in margins_of.0.series(1.day()).take_while(|day| *day <= last) {
        if kernel::Segment::ALL.into_iter().any(|s| calendar.closed(s, day).is_none()) {
            let of_day = reference::read_funds(db, day).await?;
            let is_old = of_day.of != Some(day);
            let by_client = of_day.by_client.into_iter().map(|(client, f)| (client, ClientFunds::total(&f))).collect();
            funds.insert(day, FundsOfDay { by_client, is_old });
        }
    }
    let sources = Sources {
        calendar,
        since: positions::oldest_closed(db).await?,
        closed: positions::day_totals(db, results_of, clients).await?,
        results: positions::client_totals(db, results_of, clients).await?,
        margins: margin::day_margins(db, margins_of, clients).await?,
        sampled: margin::sampled_days(db, margins_of).await?,
        funds,
    };
    Ok(history::history((first, last), sources))
}
