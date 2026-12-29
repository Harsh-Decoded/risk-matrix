//! The client list.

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

/// Those that the user may see.
pub async fn names(State(web): Web, asker: Asker) -> Answer<ClientNames> {
    let mut db = web.database.acquire().await?;
    let names = if asker.person.may(Right::SeeAllClients) {
        reference::all_client_names(&mut db).await?
    } else {
        reference::client_names(&mut db, &asker.person.clients).await?
    };
    Ok(Json(ClientNames { clients: names.into_iter().map(|(code, name)| ClientName { code, name }).collect() }))
}
