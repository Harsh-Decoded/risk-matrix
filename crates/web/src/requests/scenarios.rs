//! What the desk is afraid of, and what positions would gain if it came true now.

use access::{Action, Entry, Right};
use axum::Json;
use axum::extract::State;
use limits::Scenario;
use rpc::scenarios::{self, FindGainsRequest};
use serde::Serialize;
use serde_json::{Map, Value};

use super::entered::{self, Change, Fields, Lines, field_of, text};
use super::{Answer, DONE, Done, Sent, Web};
use crate::guard::Asker;
use crate::problem::Problem;

pub fn fields(of: &Scenario) -> Fields {
    entered::fields([
        ("name", Some(of.name.clone())),
        ("price", Some(text(of.usual.price))),
        ("volatility", Some(text(of.usual.volatility))),
        ("own", Some(of.own_as_text()).filter(|own| !own.is_empty())),
        ("counts", Some(if of.counts { "yes" } else { "no" }.into())),
    ])
}

pub async fn list(State(web): Web) -> Answer<Lines> {
    let all = limits::read_scenarios(&mut *web.database.acquire().await?).await?;
    Ok(Json(Lines { lines: all.iter().map(fields).collect() }))
}

pub async fn change(State(web): Web, asker: Asker, Sent(change): Sent<Change>) -> Answer<Done> {
    let change = change.read(|fields| Scenario::read(field_of(fields)))?;
    let action = if change.now.is_some() { Action::ScenarioSet } else { Action::ScenarioRemoved };
    let name = change.line().name.clone();
    let entry = Entry {
        before: change.was.as_ref().map(for_the_record),
        after: change.now.as_ref().map(for_the_record),
        ..Entry::new(action, name.clone())
    };
    let mut tx = web.database.begin().await?;
    if let Some(now) = &change.now {
        let wanted: Vec<String> = now.own.keys().cloned().collect();
        let known = reference::underlyings_among(&mut tx, &wanted).await?;
        // a symbol with a slip in it would move like all others, and nobody would notice
        if let Some(symbol) = wanted.iter().find(|symbol| !known.contains(symbol)) {
            return Err(Problem::unusable_field("own", format!("Nothing trades in {symbol}.")));
        }
    }
    let outcome = limits::change_scenario(&mut tx, change.was.as_ref(), change.now.as_ref()).await?;
    entered::done(outcome, || format!("There is a scenario {name} already. Change that one, or take another name."))?;
    access::record(&mut tx, &asker.doer, entry).await?;
    tx.commit().await?;
    Ok(DONE)
}

fn for_the_record(of: &Scenario) -> Value {
    let percent = |number| Value::from(format!("{}%", text(number)));
    let mut out: Map<String, Value> = [
        ("Price".to_string(), percent(of.usual.price)),
        ("Volatility".into(), percent(of.usual.volatility)),
        ("In the worst case".into(), if of.counts { "yes" } else { "no" }.into()),
    ]
    .into_iter()
    .collect();
    if !of.own.is_empty() {
        out.insert("Own moves".into(), of.own_as_text().into());
    }
    out.into()
}

#[derive(Serialize)]
pub struct ScenarioGains {
    pub day: String,
    pub scenarios: Vec<Fields>,
    /// Of every contract that a client whom the asker may see holds.
    pub contracts: Vec<ContractGains>,
}

#[derive(Serialize)]
pub struct ContractGains {
    pub contract: i64,
    /// In rupees for quantity 1, in the order of the scenarios. Empty when its price, its volatility or the rate of its
    /// currency is missing.
    pub gains: Option<Vec<f64>>,
}

pub async fn gains(State(web): Web, asker: Asker) -> Answer<ScenarioGains> {
    let all = limits::read_scenarios(&mut *web.database.acquire().await?).await?;
    let clients = (!asker.person.may(Right::SeeAllClients)).then_some(&asker.person.clients);
    let request = FindGainsRequest {
        scenarios: all.iter().map(to_send).collect(),
        of_everybody: clients.is_none(),
        clients: clients.cloned().unwrap_or_default(),
    };
    let found = rpc::scenarios::find_gains(web.core.clone(), request).await?;
    let gains = |of: scenarios::ContractGains| ContractGains {
        contract: of.contract,
        gains: of.is_known.then(|| of.gains.into_iter().map(shorter).collect()),
    };
    Ok(Json(ScenarioGains {
        day: found.day,
        scenarios: all.iter().map(fields).collect(),
        contracts: found.all.into_iter().map(gains).collect(),
    }))
}

fn to_send(of: &Scenario) -> scenarios::Scenario {
    let shocks = of.shocks();
    let shock = |price, volatility| scenarios::Shock { price, volatility };
    scenarios::Scenario {
        usual: Some(shock(shocks.usual.price, shocks.usual.volatility)),
        own: shocks.own.into_iter().map(|(symbol, own)| (symbol, shock(own.price, own.volatility))).collect(),
    }
}

/// A millionth of a rupee is exact enough for any quantity, and all digits would make the answer three times as long.
fn shorter(rupees: f64) -> f64 {
    (rupees * 1e6).round() / 1e6
}
