//! Web: the screens and everything they ask for.

use std::sync::Arc;

use anyhow::{Result, ensure};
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

pub async fn run(site: &Installation, stop: Stop) -> Result<()> {
    let certificate = Certificate::read(&site.paths.https())?;
    ensure!(
        certificate.is_some() || site.web_address.is_loopback(),
        "APP_WEB_ADDRESS={} opens the pages to other computers, and without a certificate their passwords could be read \
         on the way: make one with infra/certificate.sh, or leave APP_WEB_ADDRESS empty",
        site.web_address
    );
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let setup = Setup {
        database: db::pool(&login, CONNECTIONS),
        port: site.web_port,
        certificate,
        screens: site.paths.screens(),
        core: channel(site.paths.socket(Role::Core.name())),
        programs: Role::ALL.map(|role| (role.name(), channel(site.paths.socket(role.name())))).into(),
    };
    let answers = node::start(site, Role::Web, Arc::new(Board::default()), Routes::default(), stop.clone())?;
    tokio::try_join!(web::run(setup, stop), answers).map(|_| ())
}
