//! Closes the days that have ended, each segment by itself.

use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::Segment;
use positions::Closing;
use reference::read_snapshot;
use sqlx::PgConnection;

use crate::adapters::{lock, runs};
use crate::application::load::LoadError;
use crate::domain::run::{Job, Run, RunResult};

/// A closed day is looked at once more on this many trading days after it. That is one more than the files of a day are
/// looked at, because they have the closing prices of the day before it.
const DAYS_BACK: usize = 4;
/// A day that was never closed is tried and named for a month, because its result is missing in that of the month.
const OPEN_DAYS_BACK: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentClosing {
    pub day: Date,
    pub segment: Segment,
    pub closing: Closing,
}

/// Closes what has ended and has its closing prices, and closes again what has changed since. `today` is the last day
/// that is looked at.
pub async fn close_days(db: &mut PgConnection, today: Date) -> Result<Vec<SegmentClosing>, LoadError> {
    if !lock::take(db).await? {
        return Err(LoadError::Busy);
    }
    let result = close(db, today).await;
    lock::give_back(db).await;
    Ok(result?)
}

async fn close(db: &mut PgConnection, today: Date) -> Result<Vec<SegmentClosing>, sqlx::Error> {
    let started = Timestamp::now();
    let calendar = reference::calendar(db).await?;
    let data = reference::data_version(db).await?;
    let mut all = Vec::new();
    for segment in Segment::ALL {
        let last = calendar.closed(segment, today).is_none().then_some(today);
        let before = std::iter::successors(Some(calendar.previous_trading_day(segment, today)), |day| {
            Some(calendar.previous_trading_day(segment, *day))
        });
        let days = last.map(|day| (0, day)).into_iter().chain((1..=OPEN_DAYS_BACK).zip(before));
        all.extend(days.map(|(back, day)| (day, segment, back > DAYS_BACK)));
    }
    // an earlier day first, and the segments of one day together because they share what is read for it
    all.sort_by_key(|(day, ..)| *day);
    let first = all.first().map_or(today, |(day, ..)| *day);
    let loaded = reference::days_with_contracts(db, (first, today)).await?;
    let mut out = Vec::new();
    let mut snapshot = None;
    for (day, segment, is_old) in all {
        if !loaded.contains(&(segment, day)) {
            // before its first day a segment is not used, and today can still be loaded
            if day < today && loaded.iter().any(|(of, loaded)| *of == segment && *loaded < day) {
                out.push(SegmentClosing { day, segment, closing: Closing::NeverLoaded });
            }
            continue;
        }
        if is_old && positions::closed_segments(db, day).await?.contains(&segment) {
            continue;
        }
        let closing = match positions::is_due(db, day, segment, data).await? {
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
    record(db, started, &out).await?;
    Ok(out)
}

/// One entry for each day of which a segment was closed.
async fn record(db: &mut PgConnection, started: Timestamp, all: &[SegmentClosing]) -> Result<(), sqlx::Error> {
    for of_day in all.chunk_by(|a, b| a.day == b.day) {
        let day = of_day[0].day;
        let mut result = RunResult::Fine;
        let one = |c: &SegmentClosing| {
            let Closing::Done { positions, clients, incomplete } = c.closing else { return None };
            let doubt = if incomplete > 0 { format!(", {incomplete} of them incomplete") } else { String::new() };
            Some((format!("{}: {positions} positions of {clients} clients{doubt}", c.segment.label()), incomplete > 0))
        };
        let done: Vec<(String, bool)> = of_day.iter().filter_map(one).collect();
        if done.is_empty() {
            continue;
        }
        if done.iter().any(|(_, in_doubt)| *in_doubt) {
            result = RunResult::Look;
        }
        let summary = done.into_iter().map(|(text, _)| text).collect::<Vec<_>>().join("; ");
        tracing::info!(event = "day.closed", day = %day, summary, "a day was closed");
        let run = Run { job: Job::Close, day: Some(day), started, ended: Timestamp::now(), result, summary };
        runs::add(db, &run).await?;
    }
    Ok(())
}
