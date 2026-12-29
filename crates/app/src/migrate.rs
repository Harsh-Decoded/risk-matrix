use std::time::Duration;

use anyhow::Result;
use platform::db;

use crate::settings::Installation;

const TRIES: u32 = 20;
const PAUSE: Duration = Duration::from_secs(3);

/// The database may still be starting, so a failure is tried again for a minute before it counts.
pub async fn run(site: &Installation) -> Result<()> {
    let owner = db::owner_login(&site.database_host, &site.paths.secret("db_owner_password"))?;
    let app = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let backup = db::backup_login(&site.database_host, &site.paths.secret("db_backup_password"))?;
    let mut tried = 1;
    loop {
        match db::migrate(&owner, &app, &backup).await {
            Ok(version) => {
                tracing::info!(event = "database.up_to_date", schema_version = version, "the database is up to date");
                return Ok(());
            }
            Err(e) if tried < TRIES && db::is_connection_problem(&e) => {
                tracing::warn!(event = "database.not_reachable", tried, "the database is not reachable yet: {e:#}");
                tried += 1;
                tokio::time::sleep(PAUSE).await;
            }
            Err(e) => return Err(e),
        }
    }
}
