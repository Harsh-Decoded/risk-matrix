//! The morning after: what became of the positions of the last day, and whether the broker says the same.

use std::collections::{BTreeMap, HashMap};

use jiff::ToSpan;
use jiff::civil::Date;
use kernel::Segment;
use reference::{Calendar, Ratio};
use sqlx::PgConnection;

use crate::adapters::{closings, database};
use crate::domain::comparison::{CASH, Comparison, compare};
use crate::domain::ending::{EndOfDay, Endings, Settlement};
use crate::domain::expected::{Actions, Expected, expect, missing_trades};

/// The segments with the trading day before a day. Each has its own, because their holidays differ.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Before {
    /// What was held at the end is known.
    pub closed: Vec<(Segment, Date)>,
    /// Not closed, so nobody knows what was held at the end. The day waits for its prices, or it was never loaded.
    pub open: Vec<(Segment, Date)>,
}

/// A segment that has had no contracts for a month is not in it: it is no longer used, or not yet.
pub async fn before(db: &mut PgConnection, calendar: &Calendar, day: Date) -> Result<Before, sqlx::Error> {
    let mut out = Before::default();
    let days = Segment::ALL.map(|segment| (segment, calendar.previous_trading_day(segment, day)));
    let mut in_use = in_use(db, day).await?;
    for (segment, last) in days {
        if closings::closed_segments(db, last).await?.contains(&segment) {
            out.closed.push((segment, last));
        } else if in_use.remove(&segment).is_some_and(|first| first <= last) {
            out.open.push((segment, last));
        }
    }
    Ok(out)
}

/// The segments that had contracts within the month before `day`, with the first such day.
async fn in_use(db: &mut PgConnection, day: Date) -> Result<HashMap<Segment, Date>, sqlx::Error> {
    let mut loaded = reference::days_with_contracts(db, (day.saturating_sub(1.month()), day)).await?;
    // the first day has the last word
    loaded.reverse();
    Ok(loaded.into_iter().collect())
}

/// `None` when nothing was closed.
async fn end_of(db: &mut PgConnection, segments: &[(Segment, Date)]) -> Result<Option<EndOfDay>, sqlx::Error> {
    let Some(newest) = segments.iter().map(|(_, day)| *day).max() else { return Ok(None) };
    let snapshot = reference::read_snapshot(db, newest).await?;
    let (mut prices, mut positions) = (HashMap::new(), Vec::new());
    let mut by_day: BTreeMap<Date, Vec<Segment>> = BTreeMap::new();
    for (segment, day) in segments {
        prices.extend(reference::closings_of(db, *segment, *day).await?);
        by_day.entry(*day).or_default().push(*segment);
    }
    for (day, of_day) in by_day {
        let held = closings::closed_positions(db, day, None).await?;
        positions.extend(held.into_iter().filter(|(segment, _)| of_day.contains(segment)));
    }
    Ok(Some(EndOfDay { snapshot, closings: prices, positions }))
}

/// What company actions changed between the end of each segment and `day`.
async fn actions(
    db: &mut PgConnection,
    end: &EndOfDay,
    segments: &[(Segment, Date)],
    day: Date,
) -> Result<Actions, sqlx::Error> {
    let mut out = Actions::default();
    let changes = reference::contract_changes(db, day).await?;
    for (segment, last) in segments {
        if CASH.contains(segment) {
            for of in reference::company_actions(db, *last, day).await? {
                let ratio = out.shares.entry((*segment, of.underlying)).or_insert(Ratio::ONE);
                *ratio = ratio.times(of.action.meaning().shares);
            }
            continue;
        }
        let held = end.positions.iter().filter(|(s, _)| s == segment).map(|(_, p)| p.contract);
        out.contracts.extend(held.filter_map(|contract| Some((contract, changes.since(*last, contract)?))));
    }
    Ok(out)
}

/// What became of the positions whose contract ended on a day.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settled {
    pub all: Vec<Settlement>,
    /// Segments that traded on the day and are not closed, so nobody knows yet what ended in them.
    pub open: Vec<Segment>,
}

pub async fn settlements(db: &mut PgConnection, day: Date) -> Result<Settled, sqlx::Error> {
    let calendar = reference::calendar(db).await?;
    let closed: Vec<_> = closings::closed_segments(db, day).await?.into_iter().map(|s| (s, day)).collect();
    let in_use = in_use(db, day).await?;
    let is_open = |segment: &Segment| {
        let trades = calendar.hours(*segment, day).is_some() && in_use.contains_key(segment);
        // shares do not end
        trades && !CASH.contains(segment) && !closed.contains(&(*segment, day))
    };
    let open = Segment::ALL.into_iter().filter(is_open).collect();
    let all = match end_of(db, &closed).await? {
        Some(end) => Endings::new(&end).settlements(|segment| calendar.next_trading_day(segment, day)),
        None => Vec::new(),
    };
    Ok(Settled { all, open })
}

/// With what `day` should open by our own count. `None` when nothing before it is closed. What was missing on the day
/// before is missing still, and is among what nobody knows.
pub async fn expected_opening(
    db: &mut PgConnection,
    day: Date,
    before: &Before,
) -> Result<Option<Expected>, sqlx::Error> {
    let Some(end) = end_of(db, &before.closed).await? else { return Ok(None) };
    let mut booked = Vec::new();
    let mut days: Vec<Date> = before.closed.iter().map(|(_, day)| *day).collect();
    days.sort_unstable();
    days.dedup();
    let newest = days.last().copied();
    for of in days {
        let all = database::read_opening(db, of).await?.map(|o| o.booked).unwrap_or_default();
        booked.extend(all.into_iter().filter(|b| match b.segment {
            Some(segment) => before.closed.contains(&(segment, of)),
            // nobody knows whose day it was, so it counts with the newest
            None => Some(of) == newest,
        }));
    }
    let mut lacks = Vec::new();
    if let Some(newest) = newest {
        lacks.extend(database::opening_left_out(db, newest).await?);
    }
    for (segment, of) in &before.closed {
        lacks.extend(missing_trades(&end, *of, &trades::gaps_of(db, *of, *segment).await?));
    }
    let actions = actions(db, &end, &before.closed, day).await?;
    let mut expected = expect(&end, booked, &actions, |_| day);
    expected.lacks(lacks);
    Ok(Some(expected))
}

/// How the broker's file for `day` differs from our own count. `None` when one of the two is not there.
pub async fn compare_opening(
    db: &mut PgConnection,
    day: Date,
    before: &Before,
) -> Result<Option<Comparison>, sqlx::Error> {
    let Some(broker) = database::read_opening(db, day).await? else { return Ok(None) };
    let Some(end) = end_of(db, &before.closed).await? else { return Ok(None) };
    let actions = actions(db, &end, &before.closed, day).await?;
    let expected = expect(&end, Vec::new(), &actions, |_| day);
    let mut segments: Vec<Segment> = before.closed.iter().map(|(segment, _)| *segment).collect();
    // the broker does not say on which exchange a share is held, so both have to be known
    if before.open.iter().any(|(segment, _)| CASH.contains(segment)) {
        segments.retain(|segment| !CASH.contains(segment));
    }
    Ok(Some(compare(&expected, &broker, &Endings::new(&end), &segments)))
}
