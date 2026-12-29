//! Closes the days that have ended, each segment by itself.

use std::sync::Arc;

use jiff::civil::Date;
use kernel::Segment;
use positions::Closing;
use reference::read_snapshot;
use sqlx::PgConnection;

use crate::adapters::lock;
use crate::application::load::LoadError;

/// A correction can reach a day this many trading days later.
const DAYS_BACK: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentClosing {
    pub day: Date,
    pub segment: Segment,
    pub closing: Closing,
}

/// Closes what has ended and has its closing prices, and closes again what has changed since. `today` is the last day
/// that is looked at. Days that were never loaded are not in the result.
pub async fn close_days(db: &mut PgConnection, today: Date) -> Result<Vec<SegmentClosing>, LoadError> {
    if !lock::take(db).await? {
        return Err(LoadError::Busy);
    }
    let result = close(db, today).await;
    lock::give_back(db).await;
    Ok(result?)
}

async fn close(db: &mut PgConnection, today: Date) -> Result<Vec<SegmentClosing>, sqlx::Error> {
    let calendar = reference::calendar(db).await?;
    let mut all = Vec::new();
    for segment in Segment::ALL {
        let last = calendar.closed(segment, today).is_none().then_some(today);
        let before = std::iter::successors(Some(calendar.previous_trading_day(segment, today)), |day| {
            Some(calendar.previous_trading_day(segment, *day))
        });
        all.extend(last.into_iter().chain(before).take(DAYS_BACK).map(|day| (day, segment)));
    }
    // an earlier day first, and the segments of one day together because they share what is read for it
    all.sort_by_key(|(day, _)| *day);
    let mut out = Vec::new();
    let mut snapshot = None;
    for (day, segment) in all {
        if !reference::has_contracts(db, segment, day).await? {
            continue;
        }
        let closing = match positions::is_due(db, day, segment).await? {
            Err(closing) => closing,
            Ok(due) => {
                let of_day = match snapshot.take() {
                    Some((of, held)) if of == day => held,
                    _ => Arc::new(read_snapshot(db, day).await?),
                };
                let closing = positions::close_segment(db, &of_day, due).await?;
                snapshot = Some((day, of_day));
                closing
            }
        };
        out.push(SegmentClosing { day, segment, closing });
    }
    Ok(out)
}
