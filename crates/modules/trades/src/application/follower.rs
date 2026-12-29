//! Follows the file of one source: reads what is new in it, saves it, and says how far it is.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use kernel::{Check, State, ist};
use reference::{Finder, in_words};
use sqlx::PgPool;

use crate::adapters::database::{self, Batch, Counts, How, StoreError, StoredFile};
use crate::adapters::file::{self, Look, Part, Place};
use crate::domain::line::Lines;
use crate::domain::source::Source;

/// A system that writes its file again needs a moment for it. Until then the trades that were read stay.
const SETTLES_IN: SignedDuration = SignedDuration::from_secs(5);
/// An order system that has begun a line ends it at once.
const LINE_ENDS_IN: SignedDuration = SignedDuration::from_secs(10);

#[derive(Debug, thiserror::Error)]
pub(super) enum Problem {
    #[error("the database does not take the trades: {0}")]
    Database(#[from] StoreError),
    #[error("the contracts of the day cannot be read: {0}")]
    Contracts(String),
    #[error("{name} {}", words(.error))]
    File { name: String, error: io::Error },
    /// A file without a date in its name, before the first trade of the day.
    #[error("{name} is still the one of {}", in_words(*.written))]
    Old { name: String, written: Date },
}

impl Problem {
    /// Nobody can expect the file of a day before its segment opens.
    fn is_not_there(&self) -> bool {
        match self {
            Self::Database(_) | Self::Contracts(_) => false,
            Self::File { error, .. } => error.kind() == io::ErrorKind::NotFound,
            Self::Old { .. } => true,
        }
    }
}

impl From<sqlx::Error> for Problem {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e.into())
    }
}

fn words(e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::NotFound => "is not there".into(),
        io::ErrorKind::PermissionDenied => "cannot be opened: this program has no right to read it".into(),
        _ => format!("cannot be read: {e}"),
    }
}

/// What one step came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub check: Check,
    /// Whether the file has more that can be read right away.
    pub more: bool,
}

pub struct Follower {
    pub(super) source: Arc<Source>,
    settings: String,
    shares: PathBuf,
    db: PgPool,
    reading: Option<Reading>,
    /// What core was told: the day, and why its trades cannot be read.
    told: Option<(Date, Option<String>)>,
}

/// How far the file of a day is read.
pub(super) struct Reading {
    day: Date,
    pub(super) file_name: String,
    /// `None` until something of it is saved.
    pub(super) stored: Option<StoredFile>,
    pub(super) counts: Counts,
    /// The version of the loaded day with which the waiting lines were tried.
    pub(super) tried_with: Option<i64>,
    unfinished_since: Option<Timestamp>,
    /// The size of a file that is written again, and since when it has it.
    settling: Option<(u64, Timestamp)>,
}

impl Follower {
    /// `shares` is the folder below which the files of all sources stand.
    pub fn new(source: Source, shares: PathBuf, db: PgPool) -> Self {
        let settings = file::hash(source.settings.as_bytes());
        Self { source: Arc::new(source), settings, shares, db, reading: None, told: None }
    }

    pub fn name(&self) -> String {
        format!("OMS {}", self.source.name)
    }

    /// Reads what is new. `finder` knows the contracts of the newest loaded day.
    pub async fn step(&mut self, finder: Option<&Arc<Finder>>, now: Timestamp) -> Step {
        let segment = self.source.segment;
        let day = finder.and_then(|f| Some((f, f.day().days.get(&segment)?.date)));
        let Some((finder, day)) = day else {
            return self.says(State::Waiting, format!("no trading day of {segment} is loaded yet"));
        };
        if !self.source.is_dated() && day != ist::from_utc(now).date() {
            return self.says(State::Waiting, format!("reads the file of today, and {segment} has {}", in_words(day)));
        }
        match self.follow(finder, day, now).await {
            Ok(step) => self.tell(day, None).await.unwrap_or(step),
            Err(Problem::Database(e)) => {
                // what the database has now decides where reading goes on
                let detail = self.with_counts(Problem::Database(e).to_string());
                self.reading = None;
                self.says(State::Warning, detail)
            }
            Err(problem) => {
                let is_needed = self.needs_its_file(finder, day, now);
                let state = if problem.is_not_there() && !is_needed { State::Waiting } else { State::Warning };
                let step = self.says(state, self.with_counts(problem.to_string()));
                self.tell(day, is_needed.then(|| problem.to_string())).await.unwrap_or(step)
            }
        }
    }

    /// Whether trades are missing without the file: its segment has opened, and has not closed after the file was read.
    fn needs_its_file(&self, finder: &Finder, day: Date, now: Timestamp) -> bool {
        let is_read = self.reading.as_ref().is_some_and(|r| r.stored.is_some());
        let hours = finder.day().calendar.hours(self.source.segment, day);
        hours.is_some_and(|h| h.open <= now && (now < h.close || !is_read))
    }

    /// Tells core why the trades of the day cannot be read, or that they can. Gives a step only when that fails.
    async fn tell(&mut self, day: Date, problem: Option<String>) -> Option<Step> {
        let news = Some((day, problem));
        if self.told == news {
            return None;
        }
        let problem = news.as_ref().and_then(|(_, problem)| problem.as_deref());
        match self.note(day, problem).await {
            Ok(()) => {
                self.told = news;
                None
            }
            Err(e) => Some(self.says(State::Warning, self.with_counts(e.to_string()))),
        }
    }

    pub(super) async fn note(&self, day: Date, problem: Option<&str>) -> Result<(), Problem> {
        Ok(database::note_source(&self.db, &self.source.name, self.source.segment, day, problem).await?)
    }

    pub(super) fn path_of(&self, reading: &Reading) -> PathBuf {
        self.shares.join(&reading.file_name)
    }

    fn says(&self, state: State, detail: String) -> Step {
        Step { check: Check::new(self.name(), state, detail), more: false }
    }

    fn with_counts(&self, problem: String) -> String {
        match &self.reading {
            Some(r) if r.counts != Counts::default() => format!("{problem}; {}", in_short(&r.counts)),
            _ => problem,
        }
    }

    async fn follow(&mut self, finder: &Arc<Finder>, day: Date, now: Timestamp) -> Result<Step, Problem> {
        let mut reading = match self.reading.take() {
            Some(reading) if reading.day == day => reading,
            _ => self.open(day).await?,
        };
        let result = self.read_on(&mut reading, finder, now).await;
        self.reading = Some(reading);
        result
    }

    pub(super) async fn open(&self, day: Date) -> Result<Reading, Problem> {
        let file_name = self.source.file_of(day);
        let stored = database::find_file(&self.db, day, &file_name).await?;
        let counts = match &stored {
            Some(stored) => database::counts(&self.db, stored.id).await?,
            None => Counts::default(),
        };
        Ok(Reading { day, file_name, stored, counts, tried_with: None, unfinished_since: None, settling: None })
    }

    pub(super) async fn read_on(&self, r: &mut Reading, finder: &Arc<Finder>, now: Timestamp) -> Result<Step, Problem> {
        self.try_waiting_lines(r, finder).await?;
        let failed = |error| Problem::File { name: r.file_name.clone(), error };
        let path = self.path_of(r);
        let has_other_settings = r.stored.as_ref().is_some_and(|s| s.settings != self.settings);
        if has_other_settings {
            return self.read_again(r, finder).await;
        }
        let place = r.stored.as_ref().map(|s| s.place.clone()).unwrap_or_default();
        // without a date in its name, the file can still be the one of the day before
        let since = (!self.source.is_dated()).then(|| ist::at(r.day, 0, 0));
        let (source, with, day) = (Arc::clone(&self.source), Arc::clone(finder), r.day);
        let look = file::on_a_thread(move || {
            let look = file::look(&path, &place, since)?;
            let lines = match &look {
                Look::New { part: Some(part), .. } => source.read_all(&part.text, part.first_line, day, &with),
                _ => Lines::default(),
            };
            Ok((look, lines))
        });
        match look.await.map_err(failed)? {
            (Look::Old { written }, _) => {
                Err(Problem::Old { name: r.file_name.clone(), written: ist::from_utc(written).date() })
            }
            (Look::WrittenAgain { size }, _) => {
                let since = r.settling.filter(|(before, _)| *before == size).map_or(now, |(_, since)| since);
                r.settling = Some((size, since));
                let had = r.stored.as_ref().map_or(0, |s| s.place.bytes);
                if size >= had || now.duration_since(since) >= SETTLES_IN {
                    return self.read_again(r, finder).await;
                }
                let detail = format!("{} is written again; until then {}", r.file_name, in_short(&r.counts));
                Ok(self.says(State::Warning, detail))
            }
            (Look::New { part, unfinished }, lines) => {
                r.settling = None;
                let more = part.as_ref().is_some_and(|p| p.more);
                if let Some(part) = part {
                    self.save(r, How::More, &part.place, &lines).await?;
                }
                r.unfinished_since = unfinished.then(|| r.unfinished_since.unwrap_or(now));
                Ok(Step { more, ..self.is_read(r, now) })
            }
        }
    }

    async fn read_again(&self, r: &mut Reading, finder: &Arc<Finder>) -> Result<Step, Problem> {
        let path = self.path_of(r);
        let (source, with, day) = (Arc::clone(&self.source), Arc::clone(finder), r.day);
        let read = file::on_a_thread(move || {
            let part: Part = file::from_the_start(&path)?;
            let lines = source.read_all(&part.text, part.first_line, day, &with);
            Ok((part.place, lines))
        });
        let (place, lines) = read.await.map_err(|error| Problem::File { name: r.file_name.clone(), error })?;
        self.save(r, How::Again, &place, &lines).await?;
        tracing::info!(
            event = "oms_file.read_again",
            source = self.source.name,
            file = r.file_name,
            "the file was read again from its start"
        );
        (r.settling, r.unfinished_since) = (None, None);
        // what was added meanwhile
        Ok(Step { more: true, ..self.is_read(r, Timestamp::MIN) })
    }

    /// Lines whose contract was not known can become trades with a newer day.
    async fn try_waiting_lines(&self, r: &mut Reading, finder: &Arc<Finder>) -> Result<(), Problem> {
        let version = finder.day().version;
        let Some(stored) = r.stored.as_ref().filter(|_| r.counts.waiting > 0 && r.tried_with != Some(version)) else {
            r.tried_with = Some(version);
            return Ok(());
        };
        let waiting = database::waiting_lines(&self.db, stored.id).await?;
        let lines = waiting.iter().map(|(number, text)| (*number, text.as_str()));
        let lines = self.source.read_lines(lines, r.day, finder);
        let place = stored.place.clone();
        if !lines.trades.is_empty() {
            tracing::info!(
                event = "trades.contracts_found",
                source = self.source.name,
                trades = lines.trades.len(),
                "the contracts of waiting lines are known"
            );
        }
        self.save(r, How::Waited, &place, &lines).await?;
        r.tried_with = Some(version);
        Ok(())
    }

    async fn save(&self, r: &mut Reading, how: How, place: &Place, lines: &Lines) -> Result<(), Problem> {
        let batch = Batch {
            source: &self.source.name,
            day: r.day,
            file_name: &r.file_name,
            settings: &self.settings,
            before: r.stored.as_ref(),
            place,
            how,
            trades: &lines.trades,
            left_out: &lines.left_out,
        };
        let stored = database::store(&self.db, batch).await?;
        r.counts = database::counts(&self.db, stored.id).await?;
        r.stored = Some(stored);
        Ok(())
    }

    fn is_read(&self, r: &Reading, now: Timestamp) -> Step {
        let mut detail = format!("{}: {}", r.file_name, in_short(&r.counts));
        let hangs = r.unfinished_since.is_some_and(|since| now.duration_since(since) >= LINE_ENDS_IN);
        if hangs {
            detail += "; the last line has no end yet";
        }
        let state = if hangs || r.counts.left_out > 0 { State::Warning } else { State::Ok };
        self.says(state, detail)
    }
}

fn in_short(counts: &Counts) -> String {
    let mut out = match (counts.trades, &counts.last_at) {
        (0, _) => "no trade yet".into(),
        (n, Some(at)) => format!("{n} trades, the last at {at}"),
        (n, None) => format!("{n} trades"),
    };
    let more = [
        (counts.repeats, "of them count from another file"),
        (counts.without_time, "have no time"),
        (counts.waiting, "lines wait for their contract"),
        (counts.left_out - counts.waiting, "lines are left out"),
    ];
    for (n, what) in more.into_iter().filter(|(n, _)| *n > 0) {
        out += &format!("; {n} {what}");
    }
    out
}

/// Trades of files that no source names any more stop counting, such as after a wrong file name was corrected. Core waits
/// for no other sources than these.
/// Gives the names of these files.
pub async fn forget_other_files(db: &PgPool, sources: &[Source], finder: &Finder) -> Result<Vec<String>, StoreError> {
    database::keep_sources(db, &sources.iter().map(|s| s.name.as_str()).collect::<Vec<_>>()).await?;
    let days = &finder.day().days;
    let mut dates: Vec<Date> = days.values().map(|d| d.date).collect();
    dates.sort_unstable();
    dates.dedup();
    let mut forgotten = Vec::new();
    for day in dates {
        // the day of a segment without a source is not in use, and neither are the files of it
        let in_use: Vec<String> = sources.iter().map(|s| s.file_of(day)).collect();
        for file_name in database::files_of(db, day).await? {
            if in_use.contains(&file_name) {
                continue;
            }
            let before = database::find_file(db, day, &file_name).await?;
            let batch = Batch {
                source: "none",
                day,
                file_name: &file_name,
                settings: "",
                before: before.as_ref(),
                place: &Place::default(),
                how: How::Again,
                trades: &[],
                left_out: &[],
            };
            database::store(db, batch).await?;
            forgotten.push(file_name);
        }
    }
    Ok(forgotten)
}
