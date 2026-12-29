//! Who trades or holds positions without being in the client list.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use jiff::Timestamp;
use reference::Owners;
use serde::Serialize;

use crate::requests::{Answer, Web, newest_day};

#[derive(Default, Serialize)]
pub struct Unknown {
    /// The trade ID of an order system, or the name in the opening file.
    pub id: String,
    pub segments: BTreeSet<&'static str>,
    pub trades: i64,
    pub last_trade_at: Option<Timestamp>,
    pub sources: BTreeSet<String>,
    /// Lines of the opening file.
    pub positions: i64,
}

#[derive(Serialize)]
pub struct UnknownTraders {
    pub unknown: Vec<Unknown>,
}

pub async fn unknown(State(web): Web) -> Answer<UnknownTraders> {
    let mut db = web.database.acquire().await?;
    let Some(day) = newest_day(&mut db).await? else { return Ok(Json(UnknownTraders { unknown: vec![] })) };
    let clients = reference::read_clients(&mut db).await?;
    let everywhere = clients.iter().flat_map(|c| c.trade_ids.iter().filter(|t| t.segment.is_none()).map(|t| &t.id));
    let known: Vec<String> = clients.iter().map(|c| &c.code).chain(everywhere).cloned().collect();
    let owners = Owners::new(&clients);
    let traded = trades::traded_under(&mut db, day, &known).await?;
    let contracts: BTreeSet<i64> = traded.iter().map(|t| t.contract).collect();
    let names = reference::contract_names(&mut db, &contracts.into_iter().collect::<Vec<_>>()).await?;

    let mut found: BTreeMap<String, Unknown> = BTreeMap::new();
    for t in traded {
        let segment = names.get(&t.contract).map(|name| name.segment);
        if owners.of_trade(&t.trade_id, segment).is_some() {
            continue;
        }
        let one = found.entry(t.trade_id).or_default();
        one.segments.extend(segment.map(kernel::Segment::code));
        one.sources.extend(t.sources);
        one.trades += t.trades;
        one.last_trade_at = one.last_trade_at.max(t.last_at);
    }
    for (name, positions) in positions::opening_names(&mut db, day).await? {
        if owners.everybody_under(&name).is_empty() {
            found.entry(name).or_default().positions += positions;
        }
    }
    let unknown = found.into_iter().map(|(id, one)| Unknown { id, ..one }).collect();
    Ok(Json(UnknownTraders { unknown }))
}
