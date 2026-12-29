//! What browsers ask: sign-in, the requests of the screens, and the files of the screens. The modules do the work; here
//! stands who may ask, how a question looks and how an answer looks.

pub mod certificate;
mod files;
mod guard;
mod listener;
mod live;
mod problem;
mod requests;
mod router;
#[cfg(test)]
mod tests;

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use access::Access;
use anyhow::{Context, Result};
use axum::Router;
use axum::extract::connect_info::Connected;
use axum::middleware::from_fn_with_state;
use axum::serve::{IncomingStream, Listener};
use platform::stop::Stop;
use sqlx::PgPool;
use tokio::net::TcpListener;

pub use crate::certificate::Certificate;
use crate::listener::{Peer, SafeListener};
use crate::live::Live;

/// Open requests may end after the stop signal, but not for ever.
const STOP_WITHIN: Duration = Duration::from_secs(10);

pub struct Setup {
    pub database: PgPool,
    pub port: u16,
    /// Without one the pages are not encrypted, which is only good enough on the server itself.
    pub certificate: Option<Certificate>,
    /// Folder with the built screens.
    pub screens: PathBuf,
    /// Where the live figures come from.
    pub core: rpc::Connection,
    /// The programs whose state the page Health shows, by name.
    pub programs: Vec<(&'static str, rpc::Connection)>,
}

/// What every request can use.
pub(crate) struct Shared {
    pub database: PgPool,
    pub access: Access,
    /// Knows the margins as they stand now.
    pub core: rpc::Connection,
    pub programs: Vec<(&'static str, rpc::Connection)>,
    pub live: Arc<Live>,
    pub is_https: bool,
}

pub async fn run(setup: Setup, stop: Stop) -> Result<()> {
    let address = SocketAddr::from((Ipv4Addr::UNSPECIFIED, setup.port));
    let listener = TcpListener::bind(address).await.with_context(|| format!("opening port {}", setup.port))?;
    let live = Arc::<Live>::default();
    tokio::spawn(Arc::clone(&live).follow(setup.core.clone()));
    let shared = Arc::new(Shared {
        access: Access::new(setup.database.clone()),
        core: setup.core,
        database: setup.database,
        programs: setup.programs,
        live,
        is_https: setup.certificate.is_some(),
    });
    let router = router(shared, setup.screens);
    match setup.certificate {
        Some(certificate) => serve(SafeListener::new(listener, certificate), router, stop).await,
        None => serve(listener, router, stop).await,
    }
}

/// Everything a browser can ask for.
pub(crate) fn router(shared: Arc<Shared>, screens: PathBuf) -> Router {
    let is_https = shared.is_https;
    let all = requests::all(shared).into_router().merge(files::router(screens));
    all.layer(from_fn_with_state(is_https, guard::safe_headers)).layer(rpc::Traced)
}

async fn serve<L>(listener: L, router: Router, stop: Stop) -> Result<()>
where
    L: Listener,
    L::Addr: std::fmt::Debug,
    Peer: for<'a> Connected<IncomingStream<'a, L>>,
{
    let service = router.into_make_service_with_connect_info::<Peer>();
    let server = axum::serve(listener, service).with_graceful_shutdown(stop.clone().wait()).into_future();
    tokio::pin!(server);
    tokio::select! {
        ended = &mut server => return ended.context("serving the screens"),
        () = stop.wait() => {}
    }
    // a browser that keeps a connection open must not keep the program from stopping
    let _ = tokio::time::timeout(STOP_WITHIN, server).await;
    Ok(())
}
