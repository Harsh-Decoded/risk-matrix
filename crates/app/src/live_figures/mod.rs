//! Core's answer to a program that shows live figures: everything once, and then every second what changed.

mod teller;
mod wire;

use std::sync::Arc;
use std::time::Duration;

use ::limits::Standing;
use anyhow::Result;
use jiff::Timestamp;
use market_data::CurrentMarket;
use platform::db::{self, PgPool};
use positions::{Live, Positions};
use reference::Funds;
use rpc::live::LiveSource;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep};

use self::teller::{News, Picture, Teller};
use crate::live_margins::CurrentMargins;
use crate::settings::Installation;

/// A figure on a screen shall follow its price within two seconds. The positions need half of one.
const EVERY: Duration = Duration::from_secs(1);
/// So that the other side knows a quiet market from a program that hangs.
const SAY_SOMETHING_AFTER: Duration = Duration::from_secs(5);

pub type CurrentStanding = watch::Receiver<Option<Arc<Standing>>>;

#[derive(Clone)]
pub struct Sources {
    pub positions: Arc<Positions>,
    pub market: CurrentMarket,
    pub margins: CurrentMargins,
    pub standing: CurrentStanding,
    pub funds: watch::Receiver<Arc<Funds>>,
}

pub fn source(sources: Sources) -> LiveSource {
    Arc::new(move |updates| {
        tokio::spawn(tell(sources.clone(), updates));
    })
}

async fn tell(sources: Sources, updates: mpsc::Sender<rpc::live::Update>) {
    let mut teller = Teller::default();
    let mut said = Instant::now();
    loop {
        let news = look(&mut teller, &sources, Timestamp::now());
        if news.is_new || said.elapsed() >= SAY_SOMETHING_AFTER {
            if updates.send(news.update).await.is_err() {
                return;
            }
            said = Instant::now();
        }
        tokio::select! {
            () = updates.closed() => return,
            () = sleep(EVERY) => {}
        }
    }
}

fn look(teller: &mut Teller, sources: &Sources, now: Timestamp) -> News {
    let (market, margins) = (sources.market.borrow().clone(), sources.margins.borrow().clone());
    let (standing, funds) = (sources.standing.borrow().clone(), Arc::clone(&sources.funds.borrow()));
    let look = |live: &Live| {
        let picture = Picture {
            live,
            market: market.as_deref(),
            margins: margins.as_deref(),
            standing: standing.as_deref(),
            funds: &funds,
        };
        teller.next(&picture, now)
    };
    match sources.positions.read(look) {
        Some(news) => news,
        None => teller.nothing(now),
    }
}

/// Keeps what the clients have with the broker as the database has it.
pub fn watch_funds(site: &Installation, positions: Arc<Positions>) -> Result<watch::Receiver<Arc<Funds>>> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let pool = db::pool(&login, 1);
    let (newest, funds) = watch::channel(Arc::default());
    tokio::spawn(async move {
        let mut seen = None;
        loop {
            if let Err(problem) = follow(&pool, &positions, &mut seen, &newest).await {
                // the limits read the same database and say on the status page that they cannot
                tracing::debug!(event = "funds.not_read", "the last funds stay in use: {problem}");
            }
            sleep(EVERY).await;
        }
    });
    Ok(funds)
}

async fn follow(
    pool: &PgPool,
    positions: &Positions,
    seen: &mut Option<(jiff::civil::Date, i64)>,
    newest: &watch::Sender<Arc<Funds>>,
) -> Result<()> {
    let Some(day) = positions.read(|live| live.day()) else { return Ok(()) };
    let mut db = pool.acquire().await?;
    let now = (day, reference::funds_version(&mut db).await?);
    if *seen != Some(now) {
        newest.send_replace(Arc::new(reference::read_funds(&mut db, day).await?));
        *seen = Some(now);
    }
    Ok(())
}
