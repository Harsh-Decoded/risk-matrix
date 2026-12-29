//! Core: the trading day, prices, positions, margins and limits.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use jiff::Timestamp;
use kernel::{Check, State};
use market_data::{ExchangeFormats, Feeds, Multicast, PriceStore, SavedPrices, Saving};
use platform::board::Board;
use platform::folders::check_writable;
use platform::main_loop;
use platform::stop::Stop;
use tokio::sync::watch;
use tonic::service::Routes;

use crate::live_margins::Sources;
use crate::node::{self, Role};
use crate::settings::Installation;
use crate::{
    day, limits, live_figures, live_margins, margins, own_trades, positions, scenario_gains, show_margins,
    show_positions, show_prices,
};

const CYCLE: Duration = Duration::from_secs(1);
const HANGS_AFTER: Duration = Duration::from_secs(30);

/// MCX's list of messages keeps the name that MCX publishes it under.
pub fn mcx_list(site: &Installation) -> PathBuf {
    site.paths.settings().join("mcx/MDIFastTemplates-1.1.xml")
}

pub async fn run(site: &Installation, stop: Stop) -> Result<()> {
    let board = Arc::new(Board::default());
    let state = site.paths.state();
    let store = Arc::new(SavedPrices::new(&state));
    let (saved, not_restored) = match store.load() {
        Ok(saved) => (saved, None),
        Err(e) => {
            tracing::warn!(event = "prices.not_restored", "the prices from before the restart cannot be read: {e}");
            let detail = format!("those from before the restart cannot be read: {e}");
            (None, Some(Check::new("Saved prices", State::Warning, detail)))
        }
    };
    let market = day::watch(site, Arc::clone(&board), saved)?;
    let positions = positions::watch(site, Arc::clone(&board), market.clone())?;
    let (newest_margins, margins) = watch::channel(None);
    let own_trades = own_trades::watch(site, Arc::clone(&board), Arc::clone(&positions))?;
    let limits = limits::keeper(site, Arc::clone(&positions), market.clone(), margins.clone(), own_trades)?;
    let live = live_figures::Sources {
        positions: Arc::clone(&positions),
        market: market.clone(),
        margins: margins.clone(),
        standing: limits.standing(),
        funds: live_figures::watch_funds(site, Arc::clone(&positions))?,
    };
    let bases = margins::watch(site, Arc::clone(&board), market.clone())?;
    let sources = Sources { bases, market: market.clone(), book: positions.book() };
    let about_margins = show_margins::Answers { margins, sources: sources.clone() };
    let services = Routes::new(rpc::prices::server(show_prices::Answers(market.clone())))
        .add_service(rpc::positions::server(show_positions::source(Arc::clone(&positions))))
        .add_service(rpc::margins::server(about_margins))
        .add_service(rpc::scenarios::server(scenario_gains::source(Arc::clone(&positions), market.clone())))
        .add_service(rpc::live::server(live_figures::source(live)));
    // Fails when another core answers. Nothing may be written before that.
    let answers = node::start(site, Role::Core, Arc::clone(&board), services, stop.clone())?;
    let margins_saved = live_margins::start(site, Arc::clone(&board), sources, newest_margins, stop.clone())?;
    limits::run(limits, Arc::clone(&board));
    let saving = Saving::start(store, market.clone()).context("saving prices")?;
    let no_feeds = site.feeds.is_empty();
    let formats = ExchangeFormats::new(mcx_list(site));
    let mut feeds = Feeds::start(Arc::new(Multicast), Arc::new(formats), site.feeds.clone(), market.clone());
    let step = move || {
        feeds.tend();
        let mut checks = feeds.checks();
        let newest = market.borrow().clone();
        checks.extend(newest.and_then(|m| m.renew_greeks(Timestamp::now()).check()));
        if no_feeds {
            checks.push(Check::new("Prices", State::Warning, "no feed is set up, see infra/.env.example"));
        }
        checks.push(saving.check());
        checks.extend(not_restored.clone());
        checks.push(check_writable("Folder state", &state));
        board.post("Main loop", CYCLE * 10, checks);
    };
    tokio::try_join!(answers, main_loop::run(CYCLE, HANGS_AFTER, stop, step)).context("core")?;
    margins_saved.await.context("saving the last margins")
}
