//! Core: the trading day and prices now; positions, margins and limits as their phases are built.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use jiff::Timestamp;
use kernel::{Check, State};
use market_data::{ExchangeFormats, Feeds, Multicast};
use platform::board::Board;
use platform::folders::check_writable;
use platform::main_loop;
use platform::stop::Stop;

use crate::day;
use crate::node::{self, Role};
use crate::settings::Installation;

const CYCLE: Duration = Duration::from_secs(1);
const HANGS_AFTER: Duration = Duration::from_secs(30);
/// Keeps the name that MCX publishes it under.
const MCX_LIST: &str = "mcx/MDIFastTemplates-1.1.xml";

pub async fn run(site: &Installation, stop: Stop) -> Result<()> {
    let board = Arc::new(Board::default());
    let answers = node::start(site, Role::Core, Arc::clone(&board), stop.clone())?;
    let market = day::watch(site, Arc::clone(&board))?;
    let no_feeds = site.feeds.is_empty();
    let formats = ExchangeFormats::new(site.paths.settings().join(MCX_LIST));
    let mut feeds = Feeds::start(Arc::new(Multicast), Arc::new(formats), site.feeds.clone(), market.clone());
    let state = site.paths.state();
    let step = move || {
        feeds.tend();
        let mut checks = feeds.checks();
        let newest = market.borrow().clone();
        checks.extend(newest.and_then(|m| m.renew_greeks(Timestamp::now()).check()));
        if no_feeds {
            checks.push(Check::new("Prices", State::Warning, "no feed is set up, see infra/.env.example"));
        }
        checks.push(check_writable("Folder state", &state));
        board.post("Main loop", CYCLE * 10, checks);
    };
    tokio::try_join!(answers, main_loop::run(CYCLE, HANGS_AFTER, stop, step)).map(|_| ()).context("core")
}
