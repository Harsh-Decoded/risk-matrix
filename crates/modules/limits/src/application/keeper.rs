//! Checks every client whose figures changed, keeps the open alerts, and writes what changes in them.

use std::collections::BTreeMap;
use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{Check, State};
use margin::Margins;
use positions::Positions;
use reference::Snapshot;
use sqlx::{Connection, PgPool};
use tokio::sync::watch;
use tokio::task::spawn_blocking;

use crate::adapters::database;
use crate::application::margins::MarginsInUse;
use crate::application::round::{Basis, check_changed};
use crate::domain::alert::Alert;
use crate::domain::client::{Checked, Usage};
use crate::domain::limit::Limits;
use crate::domain::limit_line::LimitLine;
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
}

pub struct Keeper {
    db: PgPool,
    positions: Arc<Positions>,
    margins: watch::Receiver<Option<Arc<Margins>>>,
    standing: watch::Sender<Option<Arc<Standing>>>,
    basis: Option<Arc<Basis>>,
    /// The positions' count of changes at the last checks.
    seen: u64,
    /// The margins at the last checks.
    compared: MarginsInUse,
    tracker: Tracker,
    /// Alerts that the database does not have as they are now.
    to_store: ToStore,
}

impl Keeper {
    pub fn new(db: PgPool, positions: Arc<Positions>, margins: watch::Receiver<Option<Arc<Margins>>>) -> Self {
        Self {
            db,
            positions,
            margins,
            standing: watch::Sender::new(None),
            basis: None,
            seen: 0,
            compared: MarginsInUse::default(),
            tracker: Tracker::default(),
            to_store: BTreeMap::new(),
        }
    }

    /// `None` until the first checks of the day.
    pub fn standing(&self) -> watch::Receiver<Option<Arc<Standing>>> {
        self.standing.subscribe()
    }

    /// Checks what changed since the last call. Says how the limits stand.
    pub async fn step(&mut self, now: Timestamp) -> Vec<Check> {
        let Some((snapshot, day)) = self.positions.read(|live| (Arc::clone(live.snapshot()), live.day())) else {
            self.seen = 0;
            self.standing.send_if_modified(|held| held.take().is_some());
            return vec![Check::new("Limits", State::Waiting, "they wait for the positions")];
        };
        let not_read = self.follow(&snapshot, day, now).await.err();
        let Some(basis) = self.basis.clone().filter(|b| b.day == day) else {
            let why = not_read.map(|e| e.to_string()).unwrap_or_default();
            let detail = format!("the database cannot be read, so nobody is checked: {why}");
            return vec![Check::new("Limits", State::Warning, detail)];
        };
        self.check(&basis, now).await;
        let not_written = self.store(day).await.err();
        let mut checks = summary::checks(&basis.limits, &basis.funds, &basis.snapshot, day, &self.tracker);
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
        let versions = (database::list_version(&mut db).await?, reference::funds_version(&mut db).await?);
        let is_same = |b: &Arc<Basis>| Arc::ptr_eq(&b.snapshot, snapshot) && (b.day, b.versions) == (day, versions);
        if self.basis.as_ref().is_some_and(is_same) {
            return Ok(());
        }
        let limits = Limits::new(database::read_limits(&mut db).await?.iter().flat_map(LimitLine::limits));
        let funds = reference::read_funds(&mut db, day).await?;
        if self.basis.as_ref().is_none_or(|b| b.day != day) {
            // those of the day before have to be in the database before they are ended there
            if let Some(before) = &self.basis {
                write(&mut db, before.day, &mut self.to_store).await?;
            }
            database::end_alerts_before(&mut db, day, now).await?;
            let alerts = database::read_alerts(&mut db, day).await?;
            let open = alerts.into_iter().map(|a| a.alert).filter(|a| a.ended_at.is_none());
            self.tracker = Tracker::resume(open, database::last_alert_number(&mut db).await?);
            self.standing.send_replace(None);
        }
        tracing::info!(event = "limits.in_memory", %day, limits = limits.len(), "the limits are in memory");
        self.basis = Some(Arc::new(Basis { snapshot: Arc::clone(snapshot), day, limits, funds, versions }));
        self.seen = 0;
        Ok(())
    }

    async fn check(&mut self, basis: &Arc<Basis>, now: Timestamp) {
        let (day, positions, seen) = (basis.day, Arc::clone(&self.positions), self.seen);
        let basis = Arc::clone(basis);
        let before = std::mem::take(&mut self.compared);
        let margins = MarginsInUse::new(self.margins.borrow().clone(), day, now);
        self.compared = margins.clone();
        let work = move || positions.read(|live| check_changed(live, &basis, seen, (&before, &margins)));
        // a check that panics must not end quietly
        let Some(round) = spawn_blocking(work).await.expect("the limits can be checked").flatten() else {
            return;
        };
        self.seen = round.changes;
        let held = self.standing.borrow().clone();
        let mut usage = held.map(|h| h.usage.clone()).unwrap_or_default();
        if let Some(everybody) = &round.everybody {
            usage.retain(|who, _| everybody.contains(who));
        }
        let mut news = Vec::new();
        for (who, mut checked) in round.clients {
            let uses = std::mem::take(&mut checked.usage);
            if usage.get(&who).is_none_or(|held| **held != uses) {
                usage.insert(Arc::clone(&who), Arc::new(uses));
            }
            news.extend(self.tracker.see(&who, checked, now));
        }
        if let Some(everybody) = round.everybody {
            // whose code is gone holds nothing any more
            let gone = self.tracker.clients().filter(|who| !everybody.contains(*who)).cloned();
            for who in gone.collect::<Vec<_>>() {
                self.tracker.see(&who, Checked::default(), now);
            }
        }
        news.iter().for_each(tell);
        let changed = self.tracker.settle(now);
        changed.iter().for_each(tell);
        for alert in news.into_iter().chain(changed) {
            self.to_store.insert(alert.number, alert);
        }
        let alerts = self.tracker.open().cloned().collect();
        self.standing.send_replace(Some(Arc::new(Standing { day, usage, alerts })));
    }

    async fn store(&mut self, day: Date) -> Result<(), sqlx::Error> {
        if self.to_store.is_empty() {
            return Ok(());
        }
        let mut db = self.db.acquire().await?;
        write(&mut db, day, &mut self.to_store).await
    }
}

/// By their numbers.
type ToStore = BTreeMap<i64, Alert>;

async fn write(db: &mut sqlx::PgConnection, day: Date, alerts: &mut ToStore) -> Result<(), sqlx::Error> {
    if !alerts.is_empty() {
        let mut tx = db.begin().await?;
        database::store_alerts(&mut tx, day, &alerts.values().cloned().collect::<Vec<_>>()).await?;
        tx.commit().await?;
        alerts.clear();
    }
    Ok(())
}

fn tell(alert: &Alert) {
    let (who, reason, about) = (&alert.subject.who, alert.subject.reason.code(), alert.subject.about.to_string());
    let severity = alert.severity.code();
    match alert.ended_at {
        Some(_) => tracing::info!(event = "alert.ended", client = %who, reason, about, "{}", alert.message),
        None => tracing::info!(event = "alert.changed", client = %who, reason, about, severity, "{}", alert.message),
    }
}
