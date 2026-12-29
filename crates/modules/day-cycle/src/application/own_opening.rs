//! Opens a day from our own closing positions when the broker's file does not come.

use std::collections::HashSet;

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::Segment;
use positions::{Before, Opened, OpenedBy};
use reference::{contract_names, in_words};
use sqlx::{Connection, PgConnection};

use crate::adapters::{lock, runs};
use crate::application::load::LoadError;
use crate::domain::run::{Job, Run, RunResult};

/// Says what was done. The broker's file takes the place of this opening when it is loaded.
pub async fn open_from_own(db: &mut PgConnection, day: Date) -> Result<String, LoadError> {
    if !lock::take(db).await? {
        return Err(LoadError::Busy);
    }
    let result = open(db, day).await;
    lock::give_back(db).await;
    result
}

/// What our own positions open `day` with now. `None` when no day before it is closed.
async fn work_out(db: &mut PgConnection, day: Date, before: &Before) -> Result<Option<Opened>, sqlx::Error> {
    let Some(expected) = positions::expected_opening(db, day, before).await? else { return Ok(None) };
    let snapshot = reference::read_snapshot(db, day).await?;
    let listed: HashSet<i64> = snapshot.days.values().flat_map(|d| d.contracts()).map(|c| c.id).collect();
    let gone: Vec<i64> = expected.lines.iter().map(|l| l.contract).filter(|id| !listed.contains(id)).collect();
    let names = contract_names(db, &gone).await?;
    let name = |id| names.get(&id).map_or_else(String::new, |n| n.identity.to_string());
    Ok(Some(expected.into_opening(|id| listed.contains(&id), name)))
}

/// For how many clients the opening of `day` from our own positions would be another one by now, because the day before
/// or the contracts have changed since.
pub async fn out_of_date(db: &mut PgConnection, day: Date, before: &Before) -> Result<usize, sqlx::Error> {
    let Some(now) = work_out(db, day, before).await? else { return Ok(0) };
    let Some(stored) = positions::read_opening(db, day).await? else { return Ok(0) };
    let left_out = positions::opening_left_out(db, day).await?;
    let stored = Opened { lines: stored.lines, booked: stored.booked, left_out, taken_as: vec![] };
    Ok(now.clients_that_differ(&stored))
}

async fn open(db: &mut PgConnection, day: Date) -> Result<String, LoadError> {
    let started = Timestamp::now();
    if positions::opened_by(db, day).await? == Some(OpenedBy::Broker) {
        return Err(LoadError::NotPossible(format!("the broker's file has opened {} already", in_words(day))));
    }
    let calendar = reference::calendar(db).await?;
    let before = positions::before(db, &calendar, day).await?;
    if !before.open.is_empty() {
        let one = |(segment, day): &(Segment, Date)| format!("{} of {}", segment.label(), in_words(*day));
        let all: Vec<String> = before.open.iter().map(one).collect();
        let verb = if all.len() == 1 { "is" } else { "are" };
        return Err(LoadError::NotPossible(format!(
            "{} {verb} not closed, so nobody knows what is held",
            all.join(", ")
        )));
    }
    let nothing = || LoadError::NotPossible(format!("no trading day before {} is closed", in_words(day)));
    let opened = work_out(db, day, &before).await?.ok_or_else(nothing)?;
    let held = opened.lines.iter().filter(|l| l.quantity != 0).count();
    let mut clients: Vec<&str> = opened.lines.iter().map(|l| l.client.as_str()).collect();
    clients.dedup();
    let mut summary = format!(
        "opened from our own positions, without the broker's file: {held} positions of {} clients",
        clients.len()
    );
    let mut result = RunResult::Fine;
    if !opened.left_out.is_empty() {
        summary += &format!(", {} left out, see left-out", opened.left_out.len());
        result = RunResult::Look;
    }
    let mut tx = db.begin().await?;
    if positions::store_opening(&mut tx, day, OpenedBy::Own, &opened).await? {
        tracing::warn!(event = "day.opened_from_own", day = %day, summary, "a day was opened without the broker's file");
        let run = Run { job: Job::OpenFromOwn, day: Some(day), started, ended: Timestamp::now(), result, summary };
        runs::add(&mut tx, &run).await?;
        tx.commit().await?;
        return Ok(run.summary);
    }
    Ok(format!("{} was opened from our own positions before, and nothing has changed", in_words(day)))
}
