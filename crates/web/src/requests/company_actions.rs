//! What companies do with their shares, and what became of the futures and options on them.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use jiff::ToSpan;
use jiff::civil::Date;
use kernel::ist;
use reference::{ActionOf, Change, ContractName, contract_names};
use serde::Serialize;

use super::{Answer, Web};

/// What was longer ago is in the prices and positions already.
const DAYS_BACK: i64 = 30;
/// Exchanges name them some weeks before.
const DAYS_AHEAD: i64 = 60;

#[derive(Serialize)]
pub struct CompanyActions {
    pub first: Date,
    pub last: Date,
    /// The last ex-date that any list names. Empty while no list was loaded.
    pub reach: Option<Date>,
    /// The earlier first.
    pub actions: Vec<ActionLine>,
    pub changes: Vec<ContractChange>,
}

#[derive(Serialize)]
pub struct ActionLine {
    /// The first day on which the share trades without it.
    pub ex_date: Date,
    pub symbol: String,
    pub underlying_id: i64,
    /// The text of the exchange.
    pub purpose: String,
    /// What was understood of it, in words.
    pub taken_as: String,
    /// Otherwise it is a dividend, which leaves quantities as they are.
    pub changes_share: bool,
    /// Only a person can say what it does.
    pub is_unclear: bool,
}

impl From<ActionOf> for ActionLine {
    fn from(ActionOf { underlying, action }: ActionOf) -> Self {
        let meaning = action.meaning();
        Self {
            ex_date: action.ex_date,
            symbol: action.symbol,
            underlying_id: underlying,
            purpose: action.purpose,
            taken_as: meaning.to_string(),
            changes_share: meaning.changes_share(),
            is_unclear: meaning.is_unclear,
        }
    }
}

/// A future or an option that became another over the night before `day`, or got another lot.
#[derive(Serialize)]
pub struct ContractChange {
    pub day: Date,
    pub segment: Option<&'static str>,
    pub contract_id: i64,
    pub contract: Option<String>,
    pub became_id: i64,
    pub became: Option<String>,
    pub lot_before: i64,
    pub lot_after: i64,
    /// Taken off the strike of an option, or off the price of a future. Empty when nothing was.
    pub lowered: Option<String>,
}

impl ContractChange {
    pub fn new(day: Date, of: Change, names: &HashMap<i64, ContractName>) -> Self {
        let name = |id: i64| names.get(&id).map(|n| n.identity.to_string());
        Self {
            day,
            segment: names.get(&of.contract).map(|n| n.segment.code()),
            contract_id: of.contract,
            contract: name(of.contract),
            became_id: of.became,
            became: name(of.became),
            lot_before: of.lot_before,
            lot_after: of.lot_after,
            lowered: (!of.lowered.is_zero()).then(|| of.lowered.normalize().to_string()),
        }
    }
}

pub async fn list(State(web): Web) -> Answer<CompanyActions> {
    let mut db = web.database.acquire().await?;
    let today = ist::now().date();
    let (first, last) = (today.saturating_sub(DAYS_BACK.days()), today.saturating_add(DAYS_AHEAD.days()));
    let day_before = first.saturating_sub(1.day());
    let actions = reference::company_actions(&mut db, day_before, last).await?;
    let changes = reference::changed_overnight(&mut db, (first, last)).await?;
    let ids: Vec<i64> = changes.iter().flat_map(|(_, c)| [c.contract, c.became]).collect();
    let names = contract_names(&mut db, &ids).await?;
    Ok(Json(CompanyActions {
        first,
        last,
        reach: reference::company_actions_reach(&mut db).await?,
        actions: actions.into_iter().map(ActionLine::from).collect(),
        changes: changes.into_iter().map(|(day, change)| ContractChange::new(day, change, &names)).collect(),
    }))
}
