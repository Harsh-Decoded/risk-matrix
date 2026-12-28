//! Core: prices now; positions, margins and limits as their phases are built.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use rmx_kernel::{Check, State};
use rmx_market_data::{Feeds, Multicast};
use rmx_platform::board::Board;
use rmx_platform::folders::check_writable;
use rmx_platform::main_loop;
use rmx_platform::stop::Stop;

use crate::node::{self, Role};
use crate::settings::Installation;

const CYCLE: Duration = Duration::from_secs(1);
const HANGS_AFTER: Duration = Duration::from_secs(30);

pub async fn run(site: &Installation, stop: Stop) -> Result<()> {
    let board = Arc::new(Board::default());
    let answers = node::start(site, Role::Core, Arc::clone(&board), stop.clone())?;
    let no_feeds = site.feeds.is_empty();
    let mut feeds = Feeds::start(Arc::new(Multicast), site.feeds.clone());
    let state = site.paths.state();
    let step = move || {
        feeds.tend();
        let mut checks = feeds.checks();
        if no_feeds {
            checks.push(Check::new("Prices", State::Warning, "no feed is set up, see deploy/.env.example"));
        }
        checks.push(check_writable("Folder state", &state));
        board.post("Main loop", CYCLE * 10, checks);
    };
    tokio::try_join!(answers, main_loop::run(CYCLE, HANGS_AFTER, stop, step)).map(|_| ()).context("core")
}
