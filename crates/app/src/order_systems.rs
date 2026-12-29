//! Intake's work on trades: one follower for each file that the desk's settings name.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{Check, State, ist};
use platform::board::Board;
use platform::db::{self, Login, PgPool};
use reference::Finder;
use tokio::sync::{OnceCell, watch};
use tokio::task::spawn_blocking;
use tokio::time::sleep;
use trades::{Follower, LateReader, Source, forget_other_files, sources};

use crate::settings::Installation;

const SETTINGS: &str = "oms-sources.txt";
const PART: &str = "OMS sources";
const CONTRACTS: &str = "Contracts for trades";
const EARLIER: &str = "Trades of earlier days";

/// A new trade shall show in the figures within two seconds, and this is the first part of the way.
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// A whole day's file that is read again takes a few seconds.
const LOOK_VALID_FOR: Duration = Duration::from_secs(60);
/// An order system seldom corrects a day that has ended.
const LOOK_BACK_EVERY: Duration = Duration::from_secs(60);
const LOOK_BACK_VALID_FOR: Duration = Duration::from_secs(300);
const EVERY: Duration = Duration::from_secs(2);
const VALID_FOR: Duration = Duration::from_secs(60);

type Newest = watch::Receiver<Option<Arc<Finder>>>;

pub fn follow(site: &Installation, board: Arc<Board>) -> Result<()> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let (newest, contracts) = watch::channel(None);
    tokio::spawn(keep_contracts(db::pool(&login, 1), newest, Arc::clone(&board)));
    let settings = site.paths.settings().join(SETTINGS);
    tokio::spawn(follow_all(settings, site.paths.shares(), login, contracts, board));
    Ok(())
}

async fn follow_all(settings: PathBuf, shares: PathBuf, login: Login, contracts: Newest, board: Arc<Board>) {
    let (text, found) = loop {
        match read_settings(&settings) {
            Ok(found) => break found,
            Err(check) => board.post(PART, VALID_FOR, vec![check]),
        }
        sleep(EVERY).await;
    };
    let pool = db::pool(&login, found.len() as u32 + 2);
    for source in &found {
        let follower = Follower::new(source.clone(), shares.clone(), pool.clone());
        tokio::spawn(follow_one(follower, contracts.clone(), Arc::clone(&board)));
    }
    let late = found.iter().map(|source| Follower::new(source.clone(), shares.clone(), pool.clone()));
    let late: Vec<LateReader> = late.filter_map(LateReader::new).collect();
    if !late.is_empty() {
        tokio::spawn(look_back(late, pool.clone(), contracts.clone(), Arc::clone(&board)));
    }
    let mut cleaned = None;
    loop {
        let finder = contracts.borrow().clone();
        let mut check = is_unchanged(&settings, &text, found.len());
        if let Some(finder) = finder.filter(|f| cleaned != Some(f.day().version)) {
            match forget_other_files(&pool, &found, &finder).await {
                Ok(forgotten) => {
                    cleaned = Some(finder.day().version);
                    for file in forgotten {
                        tracing::warn!(
                            event = "oms_file.forgotten",
                            file,
                            "no source names this file any more, its trades do not count"
                        );
                    }
                }
                Err(e) => check = Check::new(PART, State::Warning, format!("files without a source still count: {e}")),
            }
        }
        board.post(PART, VALID_FOR, vec![check]);
        sleep(EVERY).await;
    }
}

async fn follow_one(mut follower: Follower, contracts: Newest, board: Arc<Board>) {
    let name = follower.name();
    loop {
        let finder = contracts.borrow().clone();
        let step = follower.step(finder.as_ref(), Timestamp::now()).await;
        board.post(&name, LOOK_VALID_FOR, vec![step.check]);
        if !step.more {
            sleep(LOOK_EVERY).await;
        }
    }
}

/// Reads what comes late into the files of the last trading days.
async fn look_back(mut late: Vec<LateReader>, pool: PgPool, contracts: Newest, board: Arc<Board>) {
    loop {
        let newest = contracts.borrow().clone();
        if let Some(newest) = newest {
            let problems = look_once(&mut late, &pool, &newest).await;
            let check = match problems.is_empty() {
                true => Check::new(EARLIER, State::Ok, "every change in their files is read"),
                false => Check::new(EARLIER, State::Warning, problems.join("; ")),
            };
            board.post(EARLIER, LOOK_BACK_VALID_FOR, vec![check]);
        }
        sleep(LOOK_BACK_EVERY).await;
    }
}

/// Gives what went wrong.
async fn look_once(late: &mut [LateReader], pool: &PgPool, newest: &Finder) -> Vec<String> {
    let days: BTreeSet<Date> = late.iter().flat_map(|reader| reader.days(newest)).collect();
    let mut problems = Vec::new();
    for day in days {
        // the contracts of a day take much memory, so only one of them is held at a time
        let of_day = OnceCell::new();
        let contracts = async || of_day.get_or_try_init(|| contracts_of(pool, day)).await.cloned();
        for reader in late.iter_mut().filter(|reader| reader.days(newest).contains(&day)) {
            match reader.read(day, newest.day().version, contracts, Timestamp::now()).await {
                Ok(true) => tracing::info!(
                    event = "oms_file.late",
                    source = reader.source().name,
                    day = %day,
                    "trades of a day that has ended are new or different"
                ),
                Ok(false) => {}
                Err(problem) => problems.push(problem),
            }
        }
    }
    problems
}

/// The error is what the status page shows until the file can be used.
fn read_settings(path: &Path) -> Result<(String, Vec<Source>), Check> {
    let text = std::fs::read_to_string(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => {
            Check::new(PART, State::Warning, format!("none is set up: there is no settings/{SETTINGS}"))
        }
        _ => Check::new(PART, State::Failed, format!("settings/{SETTINGS} cannot be read: {e}")),
    })?;
    let found = sources(&text).map_err(|problems| {
        let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
        Check::new(PART, State::Failed, format!("settings/{SETTINGS}, {}", problems.join("; ")))
    })?;
    if found.is_empty() {
        return Err(Check::new(PART, State::Warning, format!("settings/{SETTINGS} names none")));
    }
    Ok((text, found))
}

/// New settings do not work by themselves, because trades of a file that is no longer named stop counting.
fn is_unchanged(path: &Path, in_use: &str, sources: usize) -> Check {
    match std::fs::read_to_string(path) {
        Ok(text) if text == in_use => Check::new(PART, State::Ok, format!("{sources} set up")),
        _ => {
            let detail = format!("settings/{SETTINGS} has changed: restart intake to use it");
            Check::new(PART, State::Warning, detail)
        }
    }
}

/// Keeps the contracts of the newest loaded day in memory.
async fn keep_contracts(pool: PgPool, newest: watch::Sender<Option<Arc<Finder>>>, board: Arc<Board>) {
    let mut held: Option<(Date, i64)> = None;
    loop {
        let today = ist::now().date();
        let check = match newer(&pool, today, held).await {
            Ok(finder) => {
                if let Some(finder) = finder {
                    held = Some((today, finder.day().version));
                    newest.send_replace(Some(finder));
                }
                let contracts: usize =
                    newest.borrow().as_ref().map_or(0, |f| f.day().days.values().map(|d| d.contracts().len()).sum());
                Check::new(CONTRACTS, State::Ok, format!("{contracts} in memory"))
            }
            Err(e) => {
                let stay = if held.is_some() { ", those of the last load stay in use" } else { "" };
                Check::new(CONTRACTS, State::Warning, format!("cannot be read from the database{stay}: {e:#}"))
            }
        };
        board.post(CONTRACTS, VALID_FOR, vec![check]);
        sleep(EVERY).await;
    }
}

/// At midnight another day can be the current one, although nothing was loaded.
async fn newer(pool: &PgPool, today: Date, held: Option<(Date, i64)>) -> Result<Option<Arc<Finder>>> {
    let mut db = pool.acquire().await?;
    let version = reference::data_version(&mut db).await?;
    if held == Some((today, version)) {
        return Ok(None);
    }
    drop(db);
    Ok(Some(contracts_of(pool, today).await?))
}

async fn contracts_of(pool: &PgPool, day: Date) -> Result<Arc<Finder>> {
    let snapshot = Arc::new(reference::read_snapshot(&mut *pool.acquire().await?, day).await?);
    Ok(spawn_blocking(move || Arc::new(Finder::new(snapshot))).await?)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn settings_that_cannot_be_used_say_why() {
        let folder = std::env::temp_dir().join(format!("oms-settings-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(SETTINGS);
        let problem = || read_settings(&path).unwrap_err();
        assert_eq!(
            (problem().state, problem().detail.as_str()),
            (State::Warning, "none is set up: there is no settings/oms-sources.txt")
        );
        fs::write(&path, "# nothing yet\n").unwrap();
        assert_eq!(problem().detail, "settings/oms-sources.txt names none");
        fs::write(&path, "[One]\nsegment = NSE\n").unwrap();
        assert_eq!(problem().state, State::Failed);
        assert!(problem().detail.contains("line 2: "), "{}", problem().detail);
    }

    #[test]
    fn a_change_of_the_settings_asks_for_a_restart() {
        let path = std::env::temp_dir().join(format!("oms-settings-{}.txt", std::process::id()));
        fs::write(&path, "a").unwrap();
        assert_eq!(is_unchanged(&path, "a", 2), Check::new(PART, State::Ok, "2 set up"));
        fs::write(&path, "b").unwrap();
        assert_eq!(is_unchanged(&path, "a", 2).state, State::Warning);
    }
}
