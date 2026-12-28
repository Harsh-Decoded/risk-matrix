//! Keeps what is known of the banned stocks up to date while the other checks go on.

use std::path::PathBuf;
use std::sync::Arc;

use jiff::civil::Date;
use kernel::{Check, State};
use reference::Snapshot;
use sqlx::PgPool;
use tokio::task::JoinHandle;

use crate::application::bans::{self, Bans};

/// What the bans were read for.
#[derive(Clone)]
struct For {
    snapshot: Arc<Snapshot>,
    day: Date,
    version: i64,
}

impl For {
    fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.snapshot, &other.snapshot) && (self.day, self.version) == (other.day, other.version)
    }
}

pub struct BanWatch {
    db: PgPool,
    /// Where the SPAN files are.
    folder: PathBuf,
    wanted: Option<For>,
    reading: Option<JoinHandle<Result<Bans, sqlx::Error>>>,
    /// The last ones that could be read.
    bans: Option<Arc<Bans>>,
    /// Why there are no newer ones.
    problem: Option<String>,
}

impl BanWatch {
    pub fn new(db: PgPool, folder: PathBuf) -> Self {
        Self { db, folder, wanted: None, reading: None, bans: None, problem: None }
    }

    /// Starts to read when something is new, and takes in what has been read. The bans of the day in use stay until
    /// then.
    pub async fn follow(&mut self, snapshot: &Arc<Snapshot>, day: Date, version: i64) {
        let new = For { snapshot: Arc::clone(snapshot), day, version };
        if self.wanted.as_ref().is_none_or(|w| !w.is_same(&new)) {
            if let Some(old) = self.reading.take() {
                old.abort();
            }
            self.start(&new);
            self.wanted = Some(new);
        }
        if self.reading.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(reading) = self.reading.take()
        {
            match reading.await {
                Ok(Ok(bans)) => (self.bans, self.problem) = (Some(Arc::new(bans)), None),
                Ok(Err(e)) => self.problem = Some(format!("the database cannot be read: {e}")),
                Err(e) => self.problem = Some(format!("reading stopped in the middle: {e}")),
            }
            if let (Some(_), Some(wanted)) = (&self.problem, self.wanted.clone()) {
                self.start(&wanted);
            }
        }
    }

    fn start(&mut self, of: &For) {
        let reading = bans::read(self.db.clone(), self.folder.clone(), Arc::clone(&of.snapshot), of.day);
        self.reading = Some(tokio::spawn(reading));
    }

    /// Those of `day`. `None` while they are read for the first time.
    pub fn bans(&self, day: Date) -> Option<&Arc<Bans>> {
        self.bans.as_ref().filter(|b| b.day == day)
    }

    pub fn check(&self, day: Date) -> Option<Check> {
        const NAME: &str = "Newer bans";
        if let Some(problem) = &self.problem {
            return Some(Check::new(NAME, State::Warning, problem.as_str()));
        }
        self.bans(day).is_none().then(|| Check::new("Banned stocks", State::Waiting, "they are being read"))
    }
}
