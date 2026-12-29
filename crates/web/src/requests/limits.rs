//! The limits of the clients: who has which, and a change of one line.

use std::collections::BTreeMap;

use access::{Action, Entry};
use axum::Json;
use axum::extract::State;
use kernel::Segment;
use limits::{LimitChange, LimitLine, Limited, Scope, Unit};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{Answer, DONE, Done, Sent, Web};
use crate::guard::Asker;
use crate::problem::Problem;

/// What stands in the fields of a line, by the names that the list of the desk has too. An empty field is left out.
pub type Fields = BTreeMap<String, String>;

#[derive(Serialize)]
pub struct Limits {
    pub lines: Vec<Fields>,
}

pub fn fields(line: &LimitLine) -> Fields {
    let (client, account) = match &line.scope {
        Scope::Client(code) => (Some(code.clone()), None),
        Scope::BrokerAccount(code) => (None, Some(code.clone())),
        Scope::Everyone => (None, None),
    };
    let text = |number: Decimal| number.normalize().to_string();
    let whom = [
        ("client", client),
        ("broker_account", account),
        ("segment", line.segment.map(|s| s.code().to_string())),
        ("warn_percent", Some(text(line.warn_percent))),
    ];
    let amounts = line.amounts.iter().map(|(limited, amount)| (limited.field(), Some(text(*amount))));
    whom.into_iter().chain(amounts).filter_map(|(field, text)| Some((field.to_string(), text?))).collect()
}

fn read(fields: &Fields) -> Result<LimitLine, Problem> {
    LimitLine::read(|name| fields.get(name).map(String::as_str)).map_err(Problem::from)
}

pub async fn list(State(web): Web) -> Answer<Limits> {
    let mut db = web.database.acquire().await?;
    Ok(Json(Limits { lines: limits::read_limits(&mut db).await?.iter().map(fields).collect() }))
}

/// Without `was` the line is new, without `now` it goes away.
#[derive(Deserialize)]
pub struct Change {
    /// As the screen had it.
    was: Option<Fields>,
    now: Option<Fields>,
}

pub async fn change(State(web): Web, asker: Asker, Sent(change): Sent<Change>) -> Answer<Done> {
    let was = change.was.as_ref().map(read).transpose()?;
    let now = change.now.as_ref().map(read).transpose()?;
    let Some(line) = now.as_ref().or(was.as_ref()) else {
        return Err(Problem::unusable("There is nothing to change."));
    };
    let action = if now.is_some() { Action::LimitsSet } else { Action::LimitsRemoved };
    let entry = Entry {
        before: was.as_ref().map(for_the_record),
        after: now.as_ref().map(for_the_record),
        ..Entry::new(action, whom(line))
    };
    let mut tx = web.database.begin().await?;
    match limits::change_limits(&mut tx, was.as_ref(), now.as_ref()).await? {
        LimitChange::Done => {}
        LimitChange::NotAsSeen => return Err(Problem::changed_meanwhile()),
        LimitChange::IsTaken => {
            let message = format!("There is a line for {} already. Change that one.", whom(line));
            return Err(Problem::unusable(message));
        }
    }
    access::record(&mut tx, &asker.doer, entry).await?;
    tx.commit().await?;
    Ok(DONE)
}

/// `C001, NSE F&O`
fn whom(line: &LimitLine) -> String {
    let who = match &line.scope {
        Scope::Client(code) => code.clone(),
        Scope::BrokerAccount(code) => format!("broker account {code}"),
        Scope::Everyone => "everyone".into(),
    };
    line.segment.map_or(who.clone(), |segment: Segment| format!("{who}, {segment}"))
}

fn for_the_record(line: &LimitLine) -> Value {
    let amount = |(limited, amount): &(Limited, Decimal)| {
        let unit = if limited.unit() == Unit::PercentOfFunds { " % of the funds" } else { "" };
        (limited.name().to_string(), Value::from(format!("{}{unit}", amount.normalize())))
    };
    let mut out: Map<String, Value> = line.amounts.iter().map(amount).collect();
    out.insert("For".into(), whom(line).into());
    out.insert("Warning from".into(), format!("{} % of the limit", line.warn_percent.normalize()).into());
    out.into()
}
