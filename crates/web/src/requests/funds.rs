//! What the clients have with the broker, and what the broker adds for a day.

use std::collections::HashMap;

use access::{Action, Entry};
use axum::Json;
use axum::extract::State;
use jiff::civil::Date;
use reference::files::table::decimal;
use rust_decimal::{Decimal, dec};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{Answer, DONE, Done, Sent, Web, newest_day};
use crate::guard::Asker;
use crate::problem::Problem;

/// More rupees than any client has, and what the database can hold.
const LARGEST: Decimal = dec!(1_000_000_000_000_000);

#[derive(Serialize)]
pub struct Funds {
    /// The day that the amounts are for. Empty when no day is loaded.
    pub day: Option<Date>,
    /// The day of the list that is in use.
    pub list_of: Option<Date>,
    pub clients: Vec<ClientFunds>,
}

/// Amounts are decimal texts in rupees.
#[derive(Serialize)]
pub struct ClientFunds {
    pub code: String,
    pub name: String,
    /// Empty when nobody has entered any funds.
    pub ledger: Option<String>,
    pub ad_hoc: Option<String>,
    /// The ad hoc amount that somebody set on the page, in place of the one in the list.
    pub by_hand: Option<String>,
}

fn text(amount: Decimal) -> String {
    amount.normalize().to_string()
}

pub async fn list(State(web): Web) -> Answer<Funds> {
    let mut db = web.database.acquire().await?;
    let Some(day) = newest_day(&mut db).await? else {
        return Ok(Json(Funds { day: None, list_of: None, clients: Vec::new() }));
    };
    let funds = reference::read_funds(&mut db, day).await?;
    let by_hand: HashMap<String, Decimal> = reference::read_ad_hoc_funds(&mut db, day).await?.into_iter().collect();
    let line = |(code, name): (String, String)| {
        let of = funds.by_client.get(&code);
        ClientFunds {
            ledger: of.map(|f| text(f.ledger)),
            ad_hoc: of.map(|f| text(f.ad_hoc)),
            by_hand: by_hand.get(&code).copied().map(text),
            code,
            name,
        }
    };
    let clients = reference::all_client_names(&mut db).await?.into_iter().map(line).collect();
    Ok(Json(Funds { day: Some(day), list_of: funds.of, clients }))
}

#[derive(Deserialize)]
pub struct Change {
    client: String,
    /// As the screen had it.
    day: Date,
    was: Option<String>,
    /// Without it, the amount of the list counts again.
    now: Option<String>,
}

pub async fn change(State(web): Web, asker: Asker, Sent(change): Sent<Change>) -> Answer<Done> {
    let amount = |text: &Option<String>| match text.as_deref().map(decimal) {
        None => Ok(None),
        Some(None) => Err("It is not a number."),
        Some(Some(amount)) if amount.abs() > LARGEST => Err("It is too large."),
        Some(Some(amount)) if amount.normalize().scale() > 2 => Err("It has more than two decimal places."),
        Some(amount) => Ok(amount),
    };
    let amount = |text| amount(text).map_err(|reason| Problem::unusable_field("ad_hoc", reason));
    let (was, now) = (amount(&change.was)?, amount(&change.now)?);
    let mut tx = web.database.begin().await?;
    if newest_day(&mut tx).await? != Some(change.day) {
        return Err(Problem::changed_meanwhile());
    }
    if !reference::change_ad_hoc_funds(&mut tx, change.day, &change.client, was, now).await? {
        return Err(Problem::changed_meanwhile());
    }
    let words = |amount: Option<Decimal>| amount.map_or("as in the list".to_string(), text);
    let entry = Entry::new(Action::AdHocFundsSet, change.client)
        .change(json!({ "Ad hoc funds": words(was) }), json!({ "Ad hoc funds": words(now), "Day": change.day }));
    access::record(&mut tx, &asker.doer, entry).await?;
    tx.commit().await?;
    Ok(DONE)
}
