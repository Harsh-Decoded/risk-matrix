//! Closes a day of a segment, and closes it again when something of the day has changed.

use std::sync::Arc;

use jiff::civil::Date;
use kernel::Segment;
use reference::Snapshot;
use sqlx::PgConnection;
use tokio::task::spawn_blocking;

use crate::adapters::{closings, database};
use crate::domain::closing::close;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    Done {
        positions: usize,
        clients: usize,
        /// Clients of whom something is missing.
        incomplete: usize,
    },
    /// The day is closed, and its result is still the same.
    Unchanged,
    WaitsForPrices,
    WaitsForOpening,
    /// The day has ended without the contracts of the segment, although earlier days have them. It cannot be closed any more.
    NeverLoaded,
}

/// Whether a segment has to be closed, before anybody reads a whole day for it. `Err` says why not. `data` is the version
/// of the reference data, from before the contracts of any day were read: a correction can change the price that a day
/// starts from, the terms of a contract, or whose trades stand under an ID.
pub async fn is_due(
    db: &mut PgConnection,
    day: Date,
    segment: Segment,
    data: i64,
) -> Result<Result<Due, Closing>, sqlx::Error> {
    let Some(prices) = reference::closings_version(db, segment, day).await? else {
        return Ok(Err(Closing::WaitsForPrices));
    };
    let Some(opening) = database::opening_load(db, day).await? else { return Ok(Err(Closing::WaitsForOpening)) };
    let trades = trades::version_of(db, day, segment).await?;
    let made_from = format!("opening {opening}, trades {trades}, prices {prices}, data {data}");
    if closings::made_from(db, day, segment).await?.as_ref() == Some(&made_from) {
        return Ok(Err(Closing::Unchanged));
    }
    Ok(Ok(Due { day, segment, made_from }))
}

/// A segment that has to be closed. Its text was made before anything else is read, so a change in the meantime is found
/// the next time.
#[derive(Debug)]
pub struct Due {
    day: Date,
    segment: Segment,
    made_from: String,
}

/// `snapshot` is that of the day.
pub async fn close_segment(db: &mut PgConnection, snapshot: &Arc<Snapshot>, due: Due) -> Result<Closing, sqlx::Error> {
    let Due { day, segment, made_from } = due;
    let Some(opening) = database::read_opening(db, day).await? else { return Ok(Closing::WaitsForOpening) };
    let trades = trades::trades_of(db, day).await?;
    let gaps = trades::gaps_of(db, day, segment).await?;
    let prices = reference::closings_of(db, segment, day).await?;
    let snapshot = Arc::clone(snapshot);
    let work = move || close(&snapshot, segment, &opening, &trades, &gaps, &prices);
    let closed = spawn_blocking(work).await.map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    if closings::made_from(db, day, segment).await?.is_some() && closings::read(db, day, segment).await? == closed {
        closings::confirm(db, day, segment, &made_from).await?;
        return Ok(Closing::Unchanged);
    }
    closings::store(db, day, segment, &made_from, &closed).await?;
    Ok(Closing::Done {
        positions: closed.positions.len(),
        clients: closed.clients.len(),
        incomplete: closed.clients.iter().filter(|c| !c.is_complete).count(),
    })
}
