//! Web: a status page now. The screens, sign-in and HTTPS come with phase 6; until then the port is published to the
//! server itself only (see the Compose file).

mod page;

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::Router;
use axum::extract::State;
use axum::response::Html;
use axum::routing::get;
use platform::board::Board;
use platform::stop::Stop;
use tokio::net::TcpListener;
use tonic::service::Routes;

use crate::node::{self, Role};
use crate::settings::Installation;
use crate::status;

pub async fn run(site: &Installation, stop: Stop) -> Result<()> {
    let address = SocketAddr::from((Ipv4Addr::UNSPECIFIED, site.web_port));
    let listener = TcpListener::bind(address).await.with_context(|| format!("opening port {}", site.web_port))?;
    let answers = node::start(site, Role::Web, Arc::new(Board::default()), Routes::default(), stop.clone())?;
    let router = Router::new().route("/", get(show_status)).with_state(Arc::new(site.clone())).layer(rpc::Traced);
    let pages = async {
        axum::serve(listener, router).with_graceful_shutdown(stop.wait()).await.context("serving the web pages")
    };
    tokio::try_join!(pages, answers).map(|_| ())
}

async fn show_status(State(site): State<Arc<Installation>>) -> Html<String> {
    Html(page::render(&status::ask(&site, &Role::ALL).await))
}
