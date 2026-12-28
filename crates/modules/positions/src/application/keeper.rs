//! Keeps the positions of the day in memory: what it opened with, every trade since, and the prices.

use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{Check, State, ist};
use market_data::Market;
use sqlx::{Connection, PgPool};
use tokio::sync::watch;
use tokio::task::spawn_blocking;

use crate::adapters::database;
use crate::domain::book::Book;
use crate::domain::live::{Live, TotalOf};
use crate::domain::summary;

/// Every total is added up again once in this time.
const RECOUNT_EVERY: Duration = Duration::from_secs(60);

/// The positions, for everybody who reads them. There are none before the opening file of the day is loaded.
pub struct Positions {
    live: RwLock<Option<Live>>,
    book: watch::Sender<Option<Arc<Book>>>,
}

impl Positions {
    /// `look` holds up the next prices, so it should only copy what it needs.
    pub fn read<T>(&self, look: impl FnOnce(&Live) -> T) -> Option<T> {
        self.live.read().unwrap_or_else(PoisonError::into_inner).as_ref().map(look)
    }

    /// Who holds what. Every change of a quantity gives a new book.
    pub fn book(&self) -> watch::Receiver<Option<Arc<Book>>> {
        self.book.subscribe()
    }

    fn change<T>(&self, change: impl FnOnce(&mut Live) -> T) -> Option<T> {
        self.live.write().unwrap_or_else(PoisonError::into_inner).as_mut().map(change)
    }

    fn replace(&self, live: Option<Live>) {
        *self.live.write().unwrap_or_else(PoisonError::into_inner) = live;
    }

    fn publish(&self) {
        let newest = self.read(|live| Arc::clone(live.book()));
        self.book.send_if_modified(|held| {
            let is_same = match (&*held, &newest) {
                (Some(held), Some(newest)) => Arc::ptr_eq(held, newest),
                (held, newest) => held.is_none() && newest.is_none(),
            };
            *held = newest;
            !is_same
        });
    }
}

/// What the positions in memory were made from.
struct Basis {
    market: Arc<Market>,
    day: Date,
    /// Of the opening file.
    load: Option<i64>,
    /// The last change of a trade that is in them.
    change: i64,
}

pub struct Keeper {
    db: PgPool,
    positions: Arc<Positions>,
    basis: Option<Basis>,
    /// Options whose Greeks were asked for.
    options: Vec<i64>,
    recounted: Option<Timestamp>,
    /// The last time that a total was wrong.
    fault: Option<Check>,
}

impl Keeper {
    pub fn new(db: PgPool) -> Self {
        let positions = Arc::new(Positions { live: RwLock::default(), book: watch::Sender::new(None) });
        Self { db, positions, basis: None, options: Vec::new(), recounted: None, fault: None }
    }

    pub fn positions(&self) -> Arc<Positions> {
        Arc::clone(&self.positions)
    }

    /// Takes in what is new in the database and in the prices. Says how the positions stand.
    pub async fn step(&mut self, market: Option<&Arc<Market>>, now: Timestamp) -> Vec<Check> {
        let day = market.and_then(|m| Some((m, m.day().days.values().map(|d| d.date).max()?)));
        let Some((market, day)) = day else {
            return vec![Check::new("Positions", State::Waiting, "they wait for the first trading day")];
        };
        let problem = self.follow(market, day).await.err();
        self.revalue(now).await;
        let mut checks = match (&self.basis, self.positions.read(summary::checks)) {
            (_, Some(checks)) => checks,
            (Some(basis), None) => vec![summary::no_opening(basis.day)],
            (None, None) => vec![],
        };
        checks.extend(self.fault.clone());
        checks.extend(problem.map(|e| {
            let detail = format!("the database cannot be read, so new trades and files wait: {e}");
            Check::new("Trades for positions", State::Warning, detail)
        }));
        checks
    }

    /// Reads what the database has beyond what is in memory. A newer day, or a newer opening file, starts from anew.
    async fn follow(&mut self, market: &Arc<Market>, day: Date) -> Result<(), sqlx::Error> {
        let mut db = self.db.acquire().await?;
        let mut tx = db.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY").execute(&mut *tx).await?;
        let load = database::opening_load(&mut tx, day).await?;
        let change = trades::last_change(&mut tx).await?;
        let same = self.basis.as_mut().filter(|b| Arc::ptr_eq(&b.market, market) && (b.day, b.load) == (day, load));
        if let Some(basis) = same {
            if basis.change != change && load.is_some() {
                let new = trades::changes(&mut tx, day, basis.change).await?;
                let waiting = trades::waiting(&mut tx, day).await?;
                self.positions.change(|live| live.apply(&new, &waiting));
                self.positions.publish();
            }
            basis.change = change;
            return Ok(());
        }
        let live = match database::read_opening(&mut tx, day).await? {
            None => None,
            Some(opening) => {
                let trades = trades::changes(&mut tx, day, 0).await?;
                let waiting = trades::waiting(&mut tx, day).await?;
                let (positions, market) = (Arc::clone(&self.positions), Arc::clone(market));
                let build = move || {
                    let before = positions.live.read().unwrap_or_else(PoisonError::into_inner);
                    let mut live = Live::new(Arc::clone(market.day()), &opening, &trades, &waiting, before.as_ref());
                    live.revalue(&market);
                    live
                };
                Some(spawn_blocking(build).await.map_err(|e| sqlx::Error::Protocol(e.to_string()))?)
            }
        };
        tracing::info!(
            event = "positions.in_memory",
            %day,
            positions = live.as_ref().map_or(0, Live::len),
            trades = live.as_ref().map_or(0, Live::trades),
            "the positions were made anew"
        );
        self.positions.replace(live);
        self.positions.publish();
        self.basis = Some(Basis { market: Arc::clone(market), day, load, change });
        (self.options, self.fault) = (Vec::new(), None);
        Ok(())
    }

    /// Takes in new prices, and once in a while adds up everything again.
    async fn revalue(&mut self, now: Timestamp) {
        let Some(basis) = &self.basis else { return };
        let recount = self.recounted.is_none_or(|at| now.duration_since(at).unsigned_abs() >= RECOUNT_EVERY);
        let (positions, market) = (Arc::clone(&self.positions), Arc::clone(&basis.market));
        let work = move || {
            positions.change(|live| {
                live.revalue(&market);
                let wrong = if recount { live.recount(usize::MAX) } else { Vec::new() };
                (live.options(), wrong)
            })
        };
        // a calculation that panics must not end quietly
        let Some((options, wrong)) = spawn_blocking(work).await.expect("the positions can be calculated") else {
            return;
        };
        if options != self.options {
            basis.market.want_greeks(options.iter().copied());
            self.options = options;
        }
        if recount {
            self.recounted = Some(now);
        }
        if let Some(first) = wrong.first() {
            tracing::error!(event = "totals.wrong", totals = wrong.len(), first = name(first), "totals were corrected");
            let at = ist::from_utc(now).strftime("%H:%M:%S");
            let detail = format!("at {at} {} were wrong and were corrected, first {}", wrong.len(), name(first));
            self.fault = Some(Check::new("Totals", State::Warning, detail));
        }
    }
}

fn name(of: &TotalOf) -> String {
    match of {
        TotalOf::Client(c) | TotalOf::Segment(c, _) | TotalOf::Kind(c, _) | TotalOf::Underlying(c, _) => {
            format!("one of client {c}")
        }
        TotalOf::BrokerAccount(account) => format!("that of broker account {account}"),
    }
}
