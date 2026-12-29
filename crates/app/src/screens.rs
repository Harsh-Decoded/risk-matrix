//! Web: the screens and everything they ask for.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, ensure};
use jiff::Timestamp;
use platform::board::Board;
use platform::db;
use platform::stop::Stop;
use rpc::channel;
use tonic::service::Routes;
use web::{Certificate, Setup};

use crate::node::{self, Role};
use crate::settings::Installation;

/// Enough for the risk desk and the back office at once.
const CONNECTIONS: u32 = 10;

const CERTIFICATE_EVERY: Duration = Duration::from_secs(600);

pub async fn run(site: &Installation, stop: Stop) -> Result<()> {
    let certificate = Certificate::read(&site.paths.https())?;
    ensure!(
        certificate.is_some() || site.web_address.is_loopback(),
        "APP_WEB_ADDRESS={} opens the pages to other computers, and without a certificate their passwords could be read \
         on the way: make one with infra/certificate.sh, or leave APP_WEB_ADDRESS empty",
        site.web_address
    );
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let board = Arc::new(Board::default());
    if let Some(certificate) = certificate.clone() {
        tokio::spawn(watch(certificate, board.clone()));
    }
    let setup = Setup {
        database: db::pool(&login, CONNECTIONS),
        port: site.web_port,
        certificate,
        screens: site.paths.screens(),
        core: channel(site.paths.socket(Role::Core.name())),
        programs: Role::ALL.map(|role| (role.name(), channel(site.paths.socket(role.name())))).into(),
    };
    let answers = node::start(site, Role::Web, board, Routes::default(), stop.clone())?;
    tokio::try_join!(web::run(setup, stop), answers).map(|_| ())
}

async fn watch(certificate: Certificate, board: Arc<Board>) {
    loop {
        board.post("Certificate of the pages", 2 * CERTIFICATE_EVERY, vec![certificate.check(Timestamp::now())]);
        tokio::time::sleep(CERTIFICATE_EVERY).await;
    }
}
