//! Checks every client whose figures changed, keeps the open alerts, and writes what changes in them.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{Check, Segment, State};
use margin::Margins;
use market_data::CurrentMarket;
use positions::{Live, Positions};
use reference::Snapshot;
use sqlx::{Connection, PgConnection, PgPool};
use tokio::sync::watch;
use tokio::task::spawn_blocking;

use crate::adapters::database::{self, StoredBase};
use crate::application::ban_watch::BanWatch;
use crate::application::bans::{BanRound, BanStanding};
use crate::application::both_sides::{self, ReportedTrades};
use crate::application::index_options::{IndexOptions, IndexPosition, IndexRound, Windows};
use crate::application::margins::MarginsInUse;
use crate::application::round::{Basis, Seen, Versions, check_changed};
use crate::domain::alert::{Alert, Area};
use crate::domain::client::{Checked, Usage};
use crate::domain::index_options::limits::IndexLimits;
use crate::domain::limit::Limits;
use crate::domain::limit_line::LimitLine;
use crate::domain::open_interest::{DeltaOpenInterest, MarketWide};
use crate::domain::rule::Rules;
use crate::domain::summary;
use crate::domain::tracker::Tracker;

/// How the limits of the day stand, for everybody who shows them.
#[derive(Debug)]
pub struct Standing {
    pub day: Date,
    /// By the client's code: every limit that applies. The same `Arc` stays while nothing in it changed.
    pub usage: BTreeMap<Arc<str>, Arc<Vec<Usage>>>,
    /// Those that are open, sorted by client.
    pub alerts: Vec<Alert>,
    /// `None` while the files about them are read for the first time.
    pub bans: Option<Arc<BanStanding>>,
    /// What everybody holds in the options of each index.
    pub index_options: Vec<IndexPosition>,
}

/// Where everything comes from that is not in the module's own tables.
pub struct Sources {
    pub positions: Arc<Positions>,
    pub market: CurrentMarket,
    pub margins: watch::Receiver<Option<Arc<Margins>>>,
    /// Trades with both sides among ours. `None` until those of the day are read.
    pub own_trades: watch::Receiver<Option<Arc<ReportedTrades>>>,
    /// The folder with the SPAN files.
    pub margin_files: PathBuf,
}

pub struct Keeper {
    db: PgPool,
    sources: Sources,
    standing: watch::Sender<Option<Arc<Standing>>>,
    basis: Option<Arc<Basis>>,
    /// What the last checks went by.
    seen: Seen,
    tracker: Tracker,
    /// Alerts that the database does not have as they are now.
    to_store: ToStore,
    bans: BanWatch,
    bases: Bases,
    /// Of the options on indices.
    windows: Windows,
    /// The trades that were looked at last, with the clients they belonged to.
    own_trades: Option<(Arc<ReportedTrades>, Arc<Snapshot>)>,
}

/// What may be held in the banned stocks today.
#[derive(Default)]
struct Bases {
    /// `None` until the first look of the day.
    known: Option<Vec<StoredBase>>,
    are_stored: bool,
}

impl Bases {
    async fn store(&mut self, db: &mut PgConnection, day: Date) -> Result<(), sqlx::Error> {
        if let Some(bases) = self.known.as_ref().filter(|_| !self.are_stored) {
            database::store_ban_bases(db, day, bases).await?;
            self.are_stored = true;
        }
        Ok(())
    }
}

impl Keeper {
    pub fn new(db: PgPool, sources: Sources) -> Self {
        Self {
            bans: BanWatch::new(db.clone(), sources.margin_files.clone()),
            bases: Bases::default(),
            db,
            sources,
            standing: watch::Sender::new(None),
            basis: None,
            seen: Seen::default(),
            tracker: Tracker::default(),
            to_store: BTreeMap::new(),
            windows: Windows::default(),
            own_trades: None,
        }
    }

    /// `None` until the first checks of the day.
    pub fn standing(&self) -> watch::Receiver<Option<Arc<Standing>>> {
        self.standing.subscribe()
    }

    /// Checks what changed since the last call. Says how the limits stand.
    pub async fn step(&mut self, now: Timestamp) -> Vec<Check> {
        let Some((snapshot, day)) = self.sources.positions.read(|live| (Arc::clone(live.snapshot()), live.day()))
        else {
            self.seen = Seen::default();
            self.standing.send_if_modified(|held| held.take().is_some());
            return vec![Check::new("Limits", State::Waiting, "they wait for the positions")];
        };
        let not_read = self.follow(&snapshot, day, now).await.err();
        let Some(basis) = self.basis.clone().filter(|b| b.day == day) else {
            let why = not_read.map(|e| e.to_string()).unwrap_or_default();
            let detail = format!("the database cannot be read, so nobody is checked: {why}");
            return vec![Check::new("Limits", State::Warning, detail)];
        };
        self.bans.follow(&basis.snapshot, day, basis.versions.bans).await;
        let found = self.check(&basis, now).await;
        let not_written = self.store(day).await.err();
        let mut checks = basis.checks();
        checks.extend(summary::of_alerts(&self.tracker));
        checks.extend(found);
        checks.extend(self.bans.check(day));
        checks.extend(not_read.map(|e| {
            let detail = format!("the database cannot be read, so the last ones stay in use: {e}");
            Check::new("Newer limits", State::Warning, detail)
        }));
        checks.extend(not_written.map(|e| {
            let detail = format!("{} wait, because the database cannot be written: {e}", self.to_store.len());
            Check::new("Alerts to store", State::Warning, detail)
        }));
        checks
    }

    /// Reads the limits and the funds again when they changed, and the open alerts at the start of a day.
    async fn follow(&mut self, snapshot: &Arc<Snapshot>, day: Date, now: Timestamp) -> Result<(), sqlx::Error> {
        let mut db = self.db.acquire().await?;
        // before the lists themselves: a change in between is then read once more and not missed
        let (lists, bans) = database::list_versions(&mut db).await?;
        let versions = Versions { lists, bans, funds: reference::funds_version(&mut db).await? };
        let is_same = |b: &Arc<Basis>| Arc::ptr_eq(&b.snapshot, snapshot) && (b.day, b.versions) == (day, versions);
        if self.basis.as_ref().is_some_and(is_same) {
            return Ok(());
        }
        let limits = Limits::new(database::read_limits(&mut db).await?.iter().flat_map(LimitLine::limits));
        let rules = Rules::new(database::read_rules(&mut db).await?, snapshot);
        let funds = reference::read_funds(&mut db, day).await?;
        let market_wide = match database::read_open_interest(&mut db, day).await? {
            Some((of, lines)) => MarketWide::new(of, &lines, &symbols(snapshot)),
            None => MarketWide::default(),
        };
        let delta_open_interest = match database::read_delta_open_interest(&mut db, day).await? {
            Some((of, lines)) => DeltaOpenInterest::new(of, &lines, snapshot, &symbols(snapshot)),
            None => DeltaOpenInterest::default(),
        };
        let index_limits = IndexLimits(database::read_index_limits(&mut db).await?);
        let volatility = database::read_volatility(&mut db, day).await?;
        let index_options = IndexOptions::new(snapshot, day, index_limits, volatility);
        if self.basis.as_ref().is_none_or(|b| b.day != day) {
            // what is left of the day before has to be in the database before its alerts are ended there
            if let Some(before) = &self.basis {
                write(&mut db, before.day, &mut self.to_store).await?;
                self.bases.store(&mut db, before.day).await?;
            }
            database::end_alerts_before(&mut db, day, now).await?;
            let alerts = database::read_alerts(&mut db, day).await?;
            let open = alerts.into_iter().map(|a| a.alert).filter(|a| a.ended_at.is_none());
            self.tracker = Tracker::resume(open, database::last_alert_number(&mut db).await?);
            self.standing.send_replace(None);
            self.bases = Bases::default();
            self.windows = Windows::default();
            self.own_trades = None;
        }
        let (count, of_rules) = (limits.len(), rules.len());
        tracing::info!(event = "limits.in_memory", %day, limits = count, rules = of_rules, "the limits are in memory");
        self.basis = Some(Arc::new(Basis {
            closed: Basis::closed(snapshot),
            snapshot: Arc::clone(snapshot),
            day,
            limits,
            rules,
            funds,
            delta_open_interest,
            market_wide,
            index_options,
            versions,
        }));
        self.seen = Seen::default();
        Ok(())
    }

    /// Says how the banned stocks and the options on indices stand.
    async fn check(&mut self, basis: &Arc<Basis>, now: Timestamp) -> Vec<Check> {
        let (day, positions) = (basis.day, Arc::clone(&self.sources.positions));
        let basis = Arc::clone(basis);
        let before = std::mem::take(&mut self.seen);
        let margins = MarginsInUse::new(self.sources.margins.borrow().clone(), day, now);
        let own_trades = self.new_own_trades(&basis);
        let trades = own_trades.as_ref().map(|(trades, _)| Arc::clone(trades));
        let bans = self.bans.bans(day).cloned();
        let (market, windows) = (self.sources.market.borrow().clone(), self.windows.clone());
        let look = move |live: &Live| {
            let round = check_changed(live, &basis, &before, margins, market.as_deref())?;
            let of_index = basis.index_options.look(live, market.as_deref(), now, windows);
            Some((round, bans.map(|b| b.look(live)), of_index, trades.map(|t| both_sides::look(live, &t))))
        };
        // a check that panics must not end quietly
        let work = move || positions.read(look).flatten();
        let Some((round, of_bans, of_index, of_trades)) =
            spawn_blocking(work).await.expect("the limits can be checked")
        else {
            return Vec::new();
        };
        self.seen = round.seen;
        let held = self.standing.borrow().clone();
        let mut usage = held.as_ref().map(|h| h.usage.clone()).unwrap_or_default();
        if let Some(everybody) = &round.everybody {
            usage.retain(|who, _| everybody.contains(who));
        }
        let mut news = Vec::new();
        for (who, mut checked) in round.clients {
            let uses = std::mem::take(&mut checked.usage);
            if usage.get(&who).is_none_or(|held| **held != uses) {
                usage.insert(Arc::clone(&who), Arc::new(uses));
            }
            news.extend(self.tracker.see(Area::Client, &who, checked, now));
        }
        if let Some(everybody) = round.everybody {
            // whose code is gone holds nothing any more
            let gone = self.tracker.who_has(Area::Client).filter(|who| !everybody.contains(*who)).cloned();
            for who in gone.collect::<Vec<_>>() {
                self.tracker.see(Area::Client, &who, Checked::default(), now);
            }
        }
        let mut checks = Vec::new();
        let bans = match of_bans {
            Some(round) => Some(self.take_bans(round, now, &mut news, &mut checks)),
            None => held.and_then(|h| h.bans.clone()),
        };
        let index_options = self.take_index_options(of_index, now, &mut news, &mut checks);
        if let Some(found) = of_trades {
            news.extend(self.take(Area::BothSides, found, now));
            self.own_trades = own_trades;
        }
        news.iter().for_each(tell);
        let changed = self.tracker.settle(now);
        changed.iter().for_each(tell);
        for alert in news.into_iter().chain(changed) {
            self.to_store.insert(alert.number, alert);
        }
        let alerts = self.tracker.open().cloned().collect();
        self.standing.send_replace(Some(Arc::new(Standing { day, usage, alerts, bans, index_options })));
        checks
    }

    /// `None` when there is nothing in them that was not looked at.
    fn new_own_trades(&self, basis: &Basis) -> Option<(Arc<ReportedTrades>, Arc<Snapshot>)> {
        let newest = self.sources.own_trades.borrow().clone().filter(|t| t.day == basis.day)?;
        let is_seen = |(trades, of): &(Arc<ReportedTrades>, Arc<Snapshot>)| {
            Arc::ptr_eq(trades, &newest) && Arc::ptr_eq(of, &basis.snapshot)
        };
        let is_new = !self.own_trades.as_ref().is_some_and(is_seen);
        is_new.then(|| (newest, Arc::clone(&basis.snapshot)))
    }

    fn take_bans(
        &mut self,
        round: BanRound,
        now: Timestamp,
        news: &mut Vec<Alert>,
        checks: &mut Vec<Check>,
    ) -> Arc<BanStanding> {
        news.extend(self.take(Area::Bans, round.holders, now));
        checks.extend(round.checks);
        if self.bases.known.as_ref() != Some(&round.bases) {
            self.bases = Bases { known: Some(round.bases), are_stored: false };
        }
        Arc::new(round.standing)
    }

    fn take_index_options(
        &mut self,
        round: IndexRound,
        now: Timestamp,
        news: &mut Vec<Alert>,
        checks: &mut Vec<Check>,
    ) -> Vec<IndexPosition> {
        let areas = [(Area::IndexOptions, round.during_the_day), (Area::IndexOptionsAtTheEnd, round.at_the_end)];
        for (area, holders) in areas {
            match holders {
                Some(holders) => news.extend(self.take(area, holders, now)),
                None => self.tracker.forget_unsure(area),
            }
        }
        checks.extend(round.checks);
        self.windows = round.windows;
        round.positions
    }

    /// Takes in what the checks of an area found about everybody. Gives the alerts that are new or have become worse.
    fn take(&mut self, area: Area, holders: BTreeMap<Arc<str>, Checked>, now: Timestamp) -> Vec<Alert> {
        // who is sure again and has no alert is not among the holders
        self.tracker.forget_unsure(area);
        let gone = self.tracker.who_has(area).filter(|who| !holders.contains_key(*who)).cloned();
        for who in gone.collect::<Vec<_>>() {
            self.tracker.see(area, &who, Checked::default(), now);
        }
        holders.into_iter().flat_map(|(who, checked)| self.tracker.see(area, &who, checked, now)).collect()
    }

    async fn store(&mut self, day: Date) -> Result<(), sqlx::Error> {
        if self.to_store.is_empty() && (self.bases.are_stored || self.bases.known.is_none()) {
            return Ok(());
        }
        let mut db = self.db.acquire().await?;
        write(&mut db, day, &mut self.to_store).await?;
        self.bases.store(&mut db, day).await
    }
}

/// The underlying of each symbol that has futures or options at NSE.
fn symbols(snapshot: &Snapshot) -> HashMap<&str, i64> {
    let contracts = snapshot.days.get(&Segment::NseFo).into_iter().flat_map(|d| d.contracts());
    contracts.map(|c| (c.identity.symbol(), c.underlying_id)).collect()
}

/// By their numbers.
type ToStore = BTreeMap<i64, Alert>;

async fn write(db: &mut PgConnection, day: Date, alerts: &mut ToStore) -> Result<(), sqlx::Error> {
    if !alerts.is_empty() {
        let mut tx = db.begin().await?;
        database::store_alerts(&mut tx, day, &alerts.values().cloned().collect::<Vec<_>>()).await?;
        tx.commit().await?;
        alerts.clear();
    }
    Ok(())
}

fn tell(alert: &Alert) {
    let (who, reason, about) = (&alert.subject.who, &*alert.subject.reason.code(), alert.subject.about.to_string());
    let severity = alert.severity.code();
    match alert.ended_at {
        Some(_) => tracing::info!(event = "alert.ended", client = %who, reason, about, "{}", alert.message),
        None => tracing::info!(event = "alert.changed", client = %who, reason, about, severity, "{}", alert.message),
    }
}
