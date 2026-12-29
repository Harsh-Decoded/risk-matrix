//! The trades of the day. A page has the whole list and asks every few seconds for what changed since.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use access::{Person, Right};
use axum::Json;
use axum::extract::State;
use jiff::Timestamp;
use jiff::civil::Date;
use reference::{Client, ContractName, Identity, Owners, RUPEE, quoted_in};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use trades::{ListedTrade, Side};

use super::{Answer, Asked, Web, newest_day};
use crate::guard::Asker;

/// Of one answer. A page that has not got everything asks for the rest at once.
const MOST_AT_ONCE: i64 = 20_000;

#[derive(Serialize)]
pub struct Trades {
    /// Empty when no day is loaded.
    pub day: Option<Date>,
    /// Names the list that this belongs to. A page sends it back with its next question.
    pub list: String,
    /// This is the start of a list, and what the page had before is not true any more.
    pub is_start: bool,
    /// The change up to which the page knows everything now.
    pub last: i64,
    pub has_more: bool,
    /// Those of these trades.
    pub contracts: Vec<TradedContract>,
    pub trades: Vec<Trade>,
    /// Trades that no longer count.
    pub gone: Vec<i64>,
}

#[derive(Serialize)]
pub struct TradedContract {
    pub id: i64,
    pub segment: String,
    pub underlying: String,
    pub contract: String,
    pub kind: &'static str,
    pub expiry: Option<Date>,
    /// What quantity 1 is worth in rupees at a price of 1. Empty when the price is in another currency.
    pub rupees_per_point: Option<String>,
}

impl TradedContract {
    pub fn new(id: i64, name: &ContractName, multiplier: Option<Decimal>) -> Self {
        let is_in_rupees = quoted_in(name.segment, name.identity.symbol()) == RUPEE;
        Self {
            id,
            segment: name.segment.code().into(),
            underlying: name.underlying.clone(),
            contract: name.identity.to_string(),
            kind: match name.identity {
                Identity::Cash { .. } => "Share",
                Identity::Future { .. } => "Future",
                Identity::Option { .. } => "Option",
            },
            expiry: name.identity.expiry(),
            rupees_per_point: multiplier.filter(|_| is_in_rupees).map(|m| m.to_string()),
        }
    }
}

#[derive(Serialize)]
pub struct Trade {
    pub id: i64,
    pub at: Option<Timestamp>,
    pub source: String,
    /// The code of the client. Empty when the client list has nobody with this trade ID.
    pub client: Option<String>,
    /// Who traded, as the order system says it.
    pub trade_id: String,
    pub contract: i64,
    pub side: &'static str,
    pub quantity: i64,
    pub price: String,
    /// The exchange's number of the trade.
    pub number: Option<String>,
}

impl Trade {
    pub fn new(trade: ListedTrade, client: Option<&Client>) -> Self {
        Self {
            id: trade.id,
            at: trade.at,
            source: trade.source,
            client: client.map(|c| c.code.clone()),
            trade_id: trade.trade_id,
            contract: trade.contract,
            side: match trade.side {
                Side::Buy => "Buy",
                Side::Sell => "Sell",
            },
            quantity: trade.quantity,
            price: trade.price.to_string(),
            number: trade.trade_number,
        }
    }
}

#[derive(Deserialize)]
pub struct Since {
    #[serde(default)]
    list: String,
    #[serde(default)]
    after: i64,
}

pub async fn list(State(web): Web, asker: Asker, Asked(since): Asked<Since>) -> Answer<Trades> {
    let mut db = web.database.acquire().await?;
    let day = newest_day(&mut db).await?;
    let list = name_of(day, reference::data_version(&mut db).await?, &asker.person);
    let is_start = list != since.list;
    let after = if is_start { 0 } else { since.after };
    let last = trades::last_change(&mut db).await?;
    let nothing =
        Trades { day, list, is_start, last, has_more: false, contracts: vec![], trades: vec![], gone: vec![] };
    let Some(day) = day.filter(|_| is_start || last != after) else { return Ok(Json(nothing)) };

    let found = trades::read_trades(&mut db, day, after, MOST_AT_ONCE).await?;
    let has_more = found.len() as i64 == MOST_AT_ONCE;
    // a change that was made after the question for the last one is in the list too
    let reached = found.last().map_or(0, |t| t.change);
    let last = if has_more { reached } else { reached.max(last) };

    let ids: HashSet<i64> = found.iter().map(|t| t.contract).collect();
    let ids: Vec<i64> = ids.into_iter().collect();
    let names = reference::contract_names(&mut db, &ids).await?;
    let clients = reference::read_clients(&mut db).await?;
    let owners = Owners::new(&clients);
    let sees_all = asker.person.may(Right::SeeAllClients);
    let (mut trades, mut gone, mut used) = (Vec::new(), Vec::new(), HashSet::new());
    for trade in found {
        let segment = names.get(&trade.contract).map(|n| n.segment);
        let client = owners.of_trade(&trade.trade_id, segment).map(|at| &clients[at]);
        if !sees_all && !client.is_some_and(|c| asker.person.may_see(&c.code)) {
            continue;
        }
        if trade.counts {
            used.insert(trade.contract);
            trades.push(Trade::new(trade, client));
        } else {
            gone.push(trade.id);
        }
    }
    let multipliers = reference::multipliers(&mut db, &ids, day).await?;
    let contracts = traded(&names, &multipliers, &used);
    Ok(Json(Trades { last, has_more, contracts, trades, gone, ..nothing }))
}

fn traded(
    names: &HashMap<i64, ContractName>,
    multipliers: &HashMap<i64, Decimal>,
    used: &HashSet<i64>,
) -> Vec<TradedContract> {
    let mut out: Vec<TradedContract> = names
        .iter()
        .filter(|(id, _)| used.contains(id))
        .map(|(id, name)| TradedContract::new(*id, name, multipliers.get(id).copied()))
        .collect();
    out.sort_by_key(|c| c.id);
    out
}

/// Another day, another client list and other clients of the user each make another list.
fn name_of(day: Option<Date>, version: i64, person: &Person) -> String {
    let mut hasher = DefaultHasher::new();
    (day.map(|d| d.to_string()), version, person.may(Right::SeeAllClients), &person.clients).hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}
