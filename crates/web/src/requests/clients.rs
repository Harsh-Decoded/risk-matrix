//! The client list.

use axum::Json;
use axum::extract::State;
use serde::Serialize;

use super::{Answer, Web};

#[derive(Serialize)]
pub struct ClientNames {
    pub clients: Vec<ClientName>,
}

#[derive(Serialize)]
pub struct ClientName {
    pub code: String,
    pub name: String,
}

pub async fn names(State(web): Web) -> Answer<ClientNames> {
    let names = reference::all_client_names(&mut *web.database.acquire().await?).await?;
    Ok(Json(ClientNames { clients: names.into_iter().map(|(code, name)| ClientName { code, name }).collect() }))
}
