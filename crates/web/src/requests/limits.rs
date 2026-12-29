//! The limits of the clients: who has which, and a change of one line.

use access::{Action, Entry};
use axum::Json;
use axum::extract::State;
use kernel::Segment;
use limits::{LimitLine, Limited, Unit};
use rust_decimal::Decimal;
use serde_json::{Map, Value};

use super::entered::{self, Change, Fields, Lines, field_of, scope_fields, text};
use super::{Answer, DONE, Done, Sent, Web};
use crate::guard::Asker;

pub fn fields(line: &LimitLine) -> Fields {
    let place =
        [("segment", line.segment.map(|s| s.code().to_string())), ("warn_percent", Some(text(line.warn_percent)))];
    let amounts = line.amounts.iter().map(|(limited, amount)| (limited.field(), Some(text(*amount))));
    entered::fields(scope_fields(&line.scope).into_iter().chain(place).chain(amounts))
}

pub async fn list(State(web): Web) -> Answer<Lines> {
    let mut db = web.database.acquire().await?;
    Ok(Json(Lines { lines: limits::read_limits(&mut db).await?.iter().map(fields).collect() }))
}

pub async fn change(State(web): Web, asker: Asker, Sent(change): Sent<Change>) -> Answer<Done> {
    let change = change.read(|fields| LimitLine::read(field_of(fields)))?;
    let action = if change.now.is_some() { Action::LimitsSet } else { Action::LimitsRemoved };
    let whom = whom(change.line());
    let entry = Entry {
        before: change.was.as_ref().map(for_the_record),
        after: change.now.as_ref().map(for_the_record),
        ..Entry::new(action, whom.clone())
    };
    let mut tx = web.database.begin().await?;
    let outcome = limits::change_limits(&mut tx, change.was.as_ref(), change.now.as_ref()).await?;
    entered::done(outcome, || format!("There is a line for {whom} already. Change that one."))?;
    access::record(&mut tx, &asker.doer, entry).await?;
    tx.commit().await?;
    Ok(DONE)
}

/// `C001, NSE F&O`
fn whom(line: &LimitLine) -> String {
    let who = entered::whom(&line.scope);
    line.segment.map_or(who.clone(), |segment: Segment| format!("{who}, {segment}"))
}

fn for_the_record(line: &LimitLine) -> Value {
    let amount = |(limited, amount): &(Limited, Decimal)| {
        let unit = if limited.unit() == Unit::PercentOfFunds { " % of the funds" } else { "" };
        (limited.name().to_string(), Value::from(format!("{}{unit}", text(*amount))))
    };
    let mut out: Map<String, Value> = line.amounts.iter().map(amount).collect();
    out.insert("For".into(), whom(line).into());
    out.insert("Warning from".into(), format!("{} % of the limit", text(line.warn_percent)).into());
    out.into()
}
