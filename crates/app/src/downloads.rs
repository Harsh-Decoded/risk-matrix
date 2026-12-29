//! Intake fetches the files of the exchanges by itself.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use day_cycle::{DownloadPlaces, Downloads, Secured};
use jiff::Timestamp;
use kernel::{Check, State};
use platform::board::Board;
use platform::db::{self, Login, PgPool};

use crate::settings::Installation;

const PART: &str = "Downloads";
const EVERY: Duration = Duration::from_secs(30);
/// A round waits half a minute at most for the sites, and never for a file that takes longer.
const VALID_FOR: Duration = Duration::from_secs(5 * 60);
/// The certificates that the system believes. The image brings them.
const ROOTS: &str = "/etc/ssl/certs/ca-certificates.crt";

/// Runs on a thread of its own, because a slow site must hold up neither the trades nor the load of a day.
pub fn start(site: &Installation, board: Arc<Board>) -> Result<()> {
    if !site.downloads {
        let detail = "switched off in the settings, so every file is placed by hand";
        board.post(PART, Duration::MAX, vec![Check::new(PART, State::Ok, detail)]);
        return Ok(());
    }
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let downloads = site.paths.downloads();
    let (own, kept) = (site.paths.settings().join("certificates"), downloads.join("certificates"));
    let secured = match Secured::new(Path::new(ROOTS), &own, &kept) {
        Ok(secured) => secured,
        // trades are read and days are loaded without the downloads too
        Err(problem) => {
            tracing::error!(event = "download.not_started", problem, "nothing is fetched");
            let detail = format!("nothing is fetched, so every file is placed by hand: {problem}");
            board.post(PART, Duration::MAX, vec![Check::new(PART, State::Failed, detail)]);
            return Ok(());
        }
    };
    let places = DownloadPlaces {
        by_hand: site.paths.share("day-files"),
        downloads,
        nse_login: site.paths.secret("nse_member"),
        mcx_login: site.paths.secret("mcx_member"),
    };
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().context("the downloads")?;
    let work = move || runtime.block_on(keep_going(Downloads::new(places, secured), login, board));
    std::thread::Builder::new().name("downloads".into()).spawn(work).context("the downloads")?;
    Ok(())
}

async fn keep_going(mut downloads: Downloads, login: Login, board: Arc<Board>) {
    let pool = db::pool(&login, 1);
    loop {
        let check = step(&mut downloads, &pool).await.unwrap_or_else(|problem| {
            // the part of the day cycle logs that the database is away
            Check::new(PART, State::Failed, format!("nothing is fetched now: {problem}"))
        });
        board.post(PART, VALID_FOR, vec![check]);
        tokio::time::sleep(EVERY).await;
    }
}

async fn step(downloads: &mut Downloads, pool: &PgPool) -> Result<Check> {
    let now = Timestamp::now();
    let mut db = pool.acquire().await?;
    let calendar = reference::calendar(&mut db).await?;
    let verdicts = day_cycle::verdicts(&mut db, &calendar, &day_cycle::days_to_load(&calendar, now)).await?;
    drop(db);
    Ok(downloads.step(&calendar, &verdicts, now).await?)
}

#[cfg(test)]
mod tests {
    use platform::folders::FolderList;
    use platform::logging::Logging;
    use platform::paths::Paths;

    use super::*;

    #[test]
    fn a_file_that_is_no_certificate_does_not_stop_intake() {
        let root = std::env::temp_dir().join(format!("downloads-test-{}", std::process::id()));
        let paths = Paths::new(&root);
        std::fs::create_dir_all(paths.settings().join("certificates")).unwrap();
        std::fs::create_dir_all(root.join("run/secrets")).unwrap();
        std::fs::write(paths.secret("db_app_password"), root.to_string_lossy().as_bytes()).unwrap();
        std::fs::write(paths.settings().join("certificates/page.crt"), "<html>").unwrap();
        let site = Installation {
            paths,
            // a folder without a socket in it, so nobody is asked for anything
            database_host: root.to_string_lossy().into_owned(),
            logging: Logging::default(),
            feeds: vec![],
            folders: FolderList::default(),
            web_address: std::net::Ipv4Addr::LOCALHOST.into(),
            web_port: 0,
            downloads: true,
        };
        let started = start(&site, Arc::default());
        std::fs::remove_dir_all(&root).unwrap();
        assert!(started.is_ok(), "{started:?}");
    }
}
