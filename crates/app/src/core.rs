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
use tonic::service::Routes;

use crate::node::{self, Role};
use crate::settings::Installation;
use crate::{day, limits, margins, positions, show_positions, show_prices};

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
    let services = Routes::new(rpc::prices::server(show_prices::source(market.clone())))
        .add_service(rpc::positions::server(show_positions::source(Arc::clone(&positions))));
    // Fails when another core answers. Nothing may be written before that.
    let answers = node::start(site, Role::Core, Arc::clone(&board), services, stop.clone())?;
    margins::watch(site, Arc::clone(&board), market.clone())?;
    limits::watch(site, Arc::clone(&board), positions)?;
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
    tokio::try_join!(answers, main_loop::run(CYCLE, HANGS_AFTER, stop, step)).map(|_| ()).context("core")
}
