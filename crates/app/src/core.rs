//! Core: prices now; positions, margins and limits as their phases are built.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use rmx_kernel::{Check, State};
use rmx_market_data::{Feeds, Multicast};
use rmx_platform::board::Board;
use rmx_platform::folders::check_writable;
use rmx_platform::stop::Stop;
use rmx_platform::watchdog;

use crate::node::{self, Role};
use crate::settings::Installation;

const CYCLE: Duration = Duration::from_secs(1);
const HANGS_AFTER: Duration = Duration::from_secs(30);

pub async fn run(site: &Installation, stop: Stop) -> Result<()> {
    let board = Arc::new(Board::default());
    let answers = node::start(site, Role::Core, Arc::clone(&board), stop.clone())?;
    let addresses = site.feeds.clone();
    let state = site.paths.state();
    let main_loop = thread::Builder::new().name("main-loop".into()).spawn(move || {
        let heart = watchdog::watch(HANGS_AFTER, watchdog::end_process);
        let no_feeds = addresses.is_empty();
        let mut feeds = Feeds::start(Arc::new(Multicast), addresses);
        while !stop.requested() {
            feeds.tend();
            let mut checks = feeds.checks();
            if no_feeds {
                checks.push(Check::new("Prices", State::Warning, "no feed is set up, see deploy/.env.example"));
            }
            checks.push(check_writable("Folder state", &state));
            board.post("Main loop", CYCLE * 10, checks);
            heart.beat();
            thread::sleep(CYCLE);
        }
    })?;
    let answered = answers.await;
    let looped = tokio::task::spawn_blocking(move || main_loop.join()).await?;
    looped.map_err(|_| anyhow::anyhow!("the main loop crashed")).and(answered).context("core")
}
