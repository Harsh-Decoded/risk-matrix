//! The connection of a command that a person runs.

use anyhow::{Context, Result, ensure};
use kernel::State;
use platform::db::{self, PoolConnection};

use crate::settings::Installation;

/// Says in words what is wrong when the database is away.
pub async fn connect(site: &Installation) -> Result<PoolConnection> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let pool = db::pool(&login, 1);
    let check = db::check(&pool).await;
    ensure!(check.state == State::Ok, "the database {}", check.detail);
    pool.acquire().await.context("connecting to the database")
}
