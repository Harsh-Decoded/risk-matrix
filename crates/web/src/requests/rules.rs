//! The desk's own rules, and a change of one of them.

use std::collections::HashSet;

use access::{Action, Entry};
use axum::Json;
use axum::extract::State;
use limits::RuleLine;
use serde_json::{Map, Value};
use sqlx::PgConnection;

use super::entered::{self, Change, Fields, Lines, field_of};
use super::{Answer, DONE, Done, Sent, Web};
use crate::guard::Asker;
use crate::problem::Problem;

pub fn fields(line: &RuleLine) -> Fields {
    let list = |codes: &[String]| Some(codes.join(" ")).filter(|text| !text.is_empty());
    entered::fields([
        ("name", Some(line.name.clone())),
        ("figure", Some(line.figure.code())),
        ("condition", Some(line.condition.to_string())),
        ("severity", Some(line.severity.code().to_string())),
        ("clients", list(&line.clients)),
        ("broker_accounts", list(&line.broker_accounts)),
        ("underlyings", list(&line.underlyings)),
        ("message", Some(line.message.clone()).filter(|text| !text.is_empty())),
    ])
}

pub async fn list(State(web): Web) -> Answer<Lines> {
    let mut db = web.database.acquire().await?;
    let rules = limits::read_rules(&mut db).await?;
    Ok(Json(Lines { lines: rules.iter().map(|rule| fields(&rule.line)).collect() }))
}

pub async fn change(State(web): Web, asker: Asker, Sent(change): Sent<Change>) -> Answer<Done> {
    let change = change.read(|fields| RuleLine::read(field_of(fields)))?;
    let action = if change.now.is_some() { Action::RuleSet } else { Action::RuleRemoved };
    let name = change.line().name.clone();
    let entry = Entry {
        before: change.was.as_ref().map(for_the_record),
        after: change.now.as_ref().map(for_the_record),
        ..Entry::new(action, name.clone())
    };
    let mut tx = web.database.begin().await?;
    if let Some(now) = &change.now {
        names_exist(&mut tx, now).await?;
    }
    let outcome = limits::change_rule(&mut tx, change.was.as_ref(), change.now.as_ref()).await?;
    entered::done(outcome, || format!("There is a rule {name} already. Change that one, or take another name."))?;
    access::record(&mut tx, &asker.doer, entry).await?;
    tx.commit().await?;
    Ok(DONE)
}

/// A code with a slip in it would make a rule that never warns.
async fn names_exist(db: &mut PgConnection, line: &RuleLine) -> Result<(), Problem> {
    let first = |wanted: &[String], known: HashSet<String>| wanted.iter().find(|w| !known.contains(*w)).cloned();
    let codes = |list: Vec<(String, String)>| list.into_iter().map(|(code, _)| code).collect();
    if let Some(code) = first(&line.clients, codes(reference::client_names(db, &line.clients).await?)) {
        return Err(Problem::unusable_field("clients", format!("There is no client {code}.")));
    }
    if let Some(code) = first(&line.broker_accounts, codes(reference::broker_account_names(db).await?)) {
        return Err(Problem::unusable_field("broker_accounts", format!("There is no broker account {code}.")));
    }
    let symbols = reference::underlyings_among(db, &line.underlyings).await?;
    if let Some(symbol) = first(&line.underlyings, symbols.into_iter().collect()) {
        return Err(Problem::unusable_field("underlyings", format!("Nothing trades in {symbol}.")));
    }
    Ok(())
}

fn for_the_record(line: &RuleLine) -> Value {
    let list = |name: &str, codes: &[String], without: &str| {
        (name.to_string(), Value::from(if codes.is_empty() { without.to_string() } else { codes.join(", ") }))
    };
    let mut out: Map<String, Value> = [
        ("Figure".to_string(), Value::from(line.figure.name())),
        ("Condition".into(), line.condition.to_string().into()),
        ("Severity".into(), line.severity.code().into()),
        list("Clients", &line.clients, if line.broker_accounts.is_empty() { "everyone" } else { "none" }),
        list("Broker accounts", &line.broker_accounts, if line.clients.is_empty() { "everyone" } else { "none" }),
        list("Underlyings", &line.underlyings, "all"),
    ]
    .into_iter()
    .collect();
    if !line.message.is_empty() {
        out.insert("Message".into(), line.message.clone().into());
    }
    out.into()
}
