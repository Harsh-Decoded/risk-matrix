//! The client list and the broker accounts.

use access::Right;
use axum::Json;
use axum::extract::State;
use serde::Serialize;

use super::{Answer, Web};
use crate::guard::Asker;

#[derive(Serialize)]
pub struct ClientNames {
    pub clients: Vec<ClientName>,
}

#[derive(Serialize)]
pub struct ClientName {
    pub code: String,
    pub name: String,
}

impl From<(String, String)> for ClientName {
    fn from((code, name): (String, String)) -> Self {
        Self { code, name }
    }
}

/// Those that the user may see.
pub async fn names(State(web): Web, asker: Asker) -> Answer<ClientNames> {
    let mut db = web.database.acquire().await?;
    let names = if asker.person.may(Right::SeeAllClients) {
        reference::all_client_names(&mut db).await?
    } else {
        reference::client_names(&mut db, &asker.person.clients).await?
    };
    Ok(Json(ClientNames { clients: names.into_iter().map(ClientName::from).collect() }))
}

#[derive(Serialize)]
pub struct BrokerAccountNames {
    pub accounts: Vec<ClientName>,
}

pub async fn broker_accounts(State(web): Web) -> Answer<BrokerAccountNames> {
    let names = reference::broker_account_names(&mut *web.database.acquire().await?).await?;
    Ok(Json(BrokerAccountNames { accounts: names.into_iter().map(ClientName::from).collect() }))
}
