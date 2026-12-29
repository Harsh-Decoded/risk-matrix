//! The day without a person: looks at the folders again and again, and loads, closes and cleans up when it is time.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use kernel::{Check, Segment, State, ist};
use positions::{Closing, Layout, OpenedBy};
use reference::Calendar;
use sqlx::PgConnection;

use crate::adapters::folder::{Marks, marks};
use crate::adapters::runs;
use crate::application::clean_up::clean_up;
use crate::application::closing::{SegmentClosing, close_days};
use crate::application::load::{LoadError, Places, load_days};
use crate::application::own_opening::{open_from_own, out_of_date};
use crate::domain::plan::{Settling, days_to_load, days_to_look_back, is_time_to_clean_up};
use crate::domain::run::{Job, Request, Wish};
use crate::domain::{backup, outlook};

/// After a fault, such as a database that is away.
const TRY_AGAIN_AFTER: SignedDuration = SignedDuration::from_secs(60);
/// Trades can change after a day has been closed, and nothing tells of it.
const CLOSE_EVERY: SignedDuration = SignedDuration::from_secs(60);

/// The files of a day, in the folder for people and in the one for downloads.
type DayMarks = [Marks; 2];

/// Everything that a load depends on. When it is the same as before, there is nothing to load.
#[derive(Debug, Clone, PartialEq)]
struct Scene {
    /// With the segments that trade on them, because a special session can add one.
    days: Vec<(Date, Vec<Segment>)>,
    /// Of the folder for people and of the one for downloads.
    standing: [Marks; 2],
    of_days: Vec<DayMarks>,
    settings: Marks,
    /// How many there are. Whoever is entered on a page may stand in a file of funds that is loaded already.
    clients: i64,
}

impl Scene {
    fn look(folders: &Folders, calendar: &Calendar, days: &[Date], clients: i64) -> io::Result<Self> {
        let trading = |day: &Date| Segment::ALL.into_iter().filter(|s| calendar.closed(*s, *day).is_none()).collect();
        let settings = &folders.opening;
        let name = settings.file_name().unwrap_or_default().to_string_lossy();
        let mut beside = marks(settings.parent().unwrap_or(Path::new(".")))?;
        beside.retain(|(file, ..)| *file == name);
        Ok(Self {
            days: days.iter().map(|day| (*day, trading(day))).collect(),
            standing: folders.standing()?,
            of_days: days.iter().map(|day| folders.of_day(*day)).collect::<io::Result<_>>()?,
            settings: beside,
            clients,
        })
    }
}

/// How the broker writes the opening positions. `None` when the desk has not said it yet.
pub fn read_layout(settings: &Path) -> Result<Option<Layout>, String> {
    let name = settings.display();
    let text = match std::fs::read_to_string(settings) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{name} cannot be read: {e}")),
    };
    Layout::read(&text).map(Some).map_err(|problems| {
        let all: Vec<String> = problems.iter().map(|p| format!("\n  {p}")).collect();
        format!("{name} cannot be used:{}", all.concat())
    })
}

/// The folders and settings of the program, see `Places`.
#[derive(Debug, Clone)]
pub struct Folders {
    pub days: PathBuf,
    pub downloads: PathBuf,
    pub margin_files: PathBuf,
    /// The file that says how the broker writes the opening positions.
    pub opening: PathBuf,
}

impl Folders {
    fn standing(&self) -> io::Result<[Marks; 2]> {
        Ok([marks(&self.days)?, marks(&self.downloads)?])
    }

    fn of_day(&self, day: Date) -> io::Result<DayMarks> {
        let name = day.to_string();
        Ok([marks(&self.days.join(&name))?, marks(&self.downloads.join(&name))?])
    }
}

#[derive(Debug)]
pub struct Automatic {
    folders: Folders,
    settling: Settling<Scene>,
    loaded: Option<Scene>,
    not_before: Option<Timestamp>,
    /// The files of the days that have ended.
    ended: Settling<Vec<(Date, DayMarks)>>,
    ended_not_before: Option<Timestamp>,
    /// What each day was loaded from the last time.
    loaded_from: BTreeMap<Date, DayMarks>,
    /// The number of a request for a load, with the standing lists and the files of its day.
    asked: Settling<(i64, [Marks; 2], DayMarks)>,
    /// Since when somebody else has been changing the days.
    busy_since: Option<Timestamp>,
    closed_at: Option<Timestamp>,
    /// `None` until the days that ended were looked at.
    closings: Option<Vec<SegmentClosing>>,
    cleaned: Option<Date>,
    /// What the status page says about the opening of each day, with the number of the opening and the version of the
    /// data. Working it out reads the whole day before.
    openings: BTreeMap<Date, ((i64, i64), Check)>,
    /// Of the last try of each job, for as long as it has not gone well since.
    problems: Vec<(Job, String)>,
}

impl Automatic {
    pub fn new(folders: Folders) -> Self {
        Self {
            folders,
            settling: Settling::default(),
            loaded: None,
            not_before: None,
            ended: Settling::default(),
            ended_not_before: None,
            loaded_from: BTreeMap::new(),
            asked: Settling::default(),
            busy_since: None,
            closed_at: None,
            closings: None,
            cleaned: None,
            openings: BTreeMap::new(),
            problems: Vec::new(),
        }
    }

    /// One look at everything, with whatever has to be done now. Gives what the status page says about it.
    pub async fn step(&mut self, db: &mut PgConnection, now: Timestamp) -> Result<Vec<Check>, sqlx::Error> {
        self.answer(db, now).await?;
        let calendar = reference::calendar(db).await?;
        let days = days_to_load(&calendar, now);
        let mut checks = Vec::new();
        let clients = reference::client_count(db).await?;
        let (is_next, mut problem) = match self.look_back(&days_to_look_back(&calendar, now)) {
            Ok(ended) => (self.load_ended(db, now, ended).await?, None),
            Err(e) => (true, Some(e)),
        };
        match Scene::look(&self.folders, &calendar, &days, clients) {
            Ok(scene) => self.load_when_new(db, now, scene, is_next).await?,
            Err(e) => problem = Some(e),
        }
        if let Some(e) = problem {
            checks.push(Check::new("Files of the days", State::Failed, format!("cannot be looked at: {e}")));
        }
        if self.closed_at.is_none_or(|at| now.duration_since(at) >= CLOSE_EVERY) {
            self.close(db, now).await?;
        }
        let today = ist::from_utc(now).date();
        if is_time_to_clean_up(now) && self.cleaned != Some(today) {
            let run = clean_up(db, &self.folders.margin_files, &self.folders.downloads, today).await;
            if self.note(db, Job::CleanUp, None, run.as_ref().err()).await? {
                self.cleaned = Some(today);
            }
        }

        let calendar = reference::calendar(db).await?;
        let mut standing = Vec::new();
        for day in &days {
            standing.push((*day, runs::standing(db, *day).await?));
        }
        let files = outlook::files(&calendar, now, &standing);
        let is_new = reference::newest_day(db, today).await?.is_none();
        checks.extend(if is_new { outlook::before_the_first_day(files) } else { files });
        checks.extend(self.openings(db, &calendar, &days, today).await?);
        let closings: Option<Vec<_>> =
            self.closings.as_ref().map(|all| all.iter().map(|c| (c.day, c.segment, c.closing)).collect());
        checks.push(outlook::closings(now, closings.as_deref()));
        checks.extend(self.busy_since.and_then(|since| outlook::busy(since, now)));
        checks.push(outlook::holidays(&calendar, now));
        let copies = runs::newest(db, Job::Backup).await?;
        checks.push(backup::copies(now, &copies, runs::changes_follow(db).await?));
        checks.push(backup::restore_test(now, &runs::newest(db, Job::RestoreTest).await?));
        if let Err(problem) = read_layout(&self.folders.opening) {
            checks.push(Check::new("Settings of the opening file", State::Failed, problem));
        }
        checks.extend(self.problems.iter().map(|(job, problem)| Check::new(job.label(), State::Failed, problem)));
        Ok(checks)
    }

    /// Does what a person asked for on a page.
    async fn answer(&mut self, db: &mut PgConnection, now: Timestamp) -> Result<(), sqlx::Error> {
        let Some(request) = runs::next_request(db).await? else { return Ok(()) };
        let is_load = request.wish != Wish::OpenFromOwn;
        if is_load && self.is_being_written(now, &request) {
            return Ok(());
        }
        runs::start_request(db, request.id).await?;
        let result = match request.wish {
            Wish::Load => self.load(db, &[request.day], false, now).await,
            Wish::LoadDoubtful => self.load(db, &[request.day], true, now).await,
            Wish::OpenFromOwn => open_from_own(db, request.day).await,
        };
        if self.is_busy(now, &result) {
            // the next step does it
            return Ok(());
        }
        let answer = match result {
            Ok(summary) => summary,
            Err(LoadError::Database(e)) => return Err(e),
            Err(problem) => {
                if is_load {
                    runs::add_failure(db, Job::Load, Some(request.day), &problem.to_string()).await?;
                }
                format!("it was not possible: {problem}")
            }
        };
        runs::answer_request(db, request.id, &answer).await?;
        self.close(db, now).await
    }

    /// Whether the files that a person wants to have loaded are still changing.
    fn is_being_written(&mut self, now: Timestamp, request: &Request) -> bool {
        let standing = self.folders.standing();
        match standing.and_then(|standing| Ok((request.id, standing, self.folders.of_day(request.day)?))) {
            Ok(found) => self.asked.look(now, found).is_none(),
            // the load says what is wrong with the folder
            Err(_) => false,
        }
    }

    /// Whether somebody else is changing the days at this moment.
    fn is_busy<T>(&mut self, now: Timestamp, result: &Result<T, LoadError>) -> bool {
        let is_busy = matches!(result, Err(LoadError::Busy));
        self.busy_since = if is_busy { self.busy_since.or(Some(now)) } else { None };
        is_busy
    }

    async fn load(
        &self,
        db: &mut PgConnection,
        days: &[Date],
        accept_doubtful: bool,
        now: Timestamp,
    ) -> Result<String, LoadError> {
        // the status page names a mistake in the settings, and everything but the opening positions can still be loaded
        let layout = read_layout(&self.folders.opening).unwrap_or_default();
        let Folders { days: folder, downloads, margin_files, .. } = &self.folders;
        let places = Places { folder, downloads, margin_files, opening: layout.as_ref() };
        let reports = load_days(db, &places, days, accept_doubtful, now).await?;
        Ok(reports.iter().map(|r| r.in_one_line()).collect::<Vec<_>>().join("; "))
    }

    async fn load_when_new(
        &mut self,
        db: &mut PgConnection,
        now: Timestamp,
        scene: Scene,
        is_next: bool,
    ) -> Result<(), sqlx::Error> {
        // looked at also while it waits, so that it can go on at once
        let Some(scene) = self.settling.look(now, scene).cloned() else { return Ok(()) };
        if !is_next || self.loaded.as_ref() == Some(&scene) || self.not_before.is_some_and(|at| now < at) {
            return Ok(());
        }
        let days: Vec<Date> = scene.days.iter().map(|(day, _)| *day).collect();
        let result = self.load(db, &days, false, now).await;
        self.not_before = Some(now + TRY_AGAIN_AFTER);
        if self.is_busy(now, &result) {
            return Ok(());
        }
        if self.note(db, Job::Load, days.first().copied(), result.as_ref().err()).await? {
            self.loaded_from.extend(days.into_iter().zip(scene.of_days.iter().cloned()));
            (self.loaded, self.not_before) = (Some(scene), None);
            self.closed_at = None;
        }
        Ok(())
    }

    fn look_back(&self, days: &[Date]) -> io::Result<Vec<(Date, DayMarks)>> {
        days.iter().map(|day| Ok((*day, self.folders.of_day(*day)?))).collect()
    }

    /// Loads a day that has ended once more when its files are different, and one that was missed when it has files. When
    /// only a standing list has changed, every day stays as it is. Gives whether the days after them can be loaded now:
    /// contracts cannot be loaded for a day before the latest one, so the earlier days come first.
    async fn load_ended(
        &mut self,
        db: &mut PgConnection,
        now: Timestamp,
        ended: Vec<(Date, DayMarks)>,
    ) -> Result<bool, sqlx::Error> {
        if let Some((first, _)) = ended.first() {
            self.loaded_from.retain(|day, _| day >= first);
        }
        // a day can only have been missed while the program did not run
        let Some(ended) = self.ended.look(now, ended).cloned() else { return Ok(self.loaded.is_some()) };
        for (day, files) in ended {
            if self.loaded_from.get(&day) == Some(&files) || self.ended_not_before.is_some_and(|at| now < at) {
                continue;
            }
            if runs::standing(db, day).await?.is_some() || Self::can_be_made_up_for(db, day, &files).await? {
                let result = self.load(db, &[day], false, now).await;
                if self.is_busy(now, &result) {
                    return Ok(false);
                }
                // one that cannot be loaded holds up no later one
                if !self.note(db, Job::Load, Some(day), result.as_ref().err()).await? {
                    self.ended_not_before = Some(now + TRY_AGAIN_AFTER);
                    continue;
                }
                self.closed_at = None;
            }
            self.loaded_from.insert(day, files);
        }
        Ok(true)
    }

    /// Whether a day that was never loaded has files, and comes after everything that is loaded. Before the first day of
    /// all, nothing was missed.
    async fn can_be_made_up_for(db: &mut PgConnection, day: Date, files: &DayMarks) -> Result<bool, sqlx::Error> {
        if files.iter().all(Vec::is_empty) {
            return Ok(false);
        }
        Ok(reference::newest_day(db, Date::MAX).await?.is_some_and(|newest| newest < day))
    }

    async fn close(&mut self, db: &mut PgConnection, now: Timestamp) -> Result<(), sqlx::Error> {
        self.closed_at = Some(now);
        let result = close_days(db, ist::from_utc(now).date()).await;
        if self.is_busy(now, &result) {
            return Ok(());
        }
        self.note(db, Job::Close, None, result.as_ref().err()).await?;
        if let Ok(closings) = result {
            if closings.iter().any(|c| matches!(c.closing, Closing::Done { .. })) {
                self.openings.clear();
            }
            self.closings = Some(closings);
        }
        Ok(())
    }

    /// About each of `days` that something has opened.
    async fn openings(
        &mut self,
        db: &mut PgConnection,
        calendar: &Calendar,
        days: &[Date],
        today: Date,
    ) -> Result<Vec<Check>, sqlx::Error> {
        let data = reference::data_version(db).await?;
        self.openings.retain(|day, _| days.contains(day));
        for day in days {
            let Some(load) = positions::opening_load(db, *day).await? else { continue };
            if self.openings.get(day).is_some_and(|(made_from, _)| *made_from == (load, data)) {
                continue;
            }
            let Some(by) = positions::opened_by(db, *day).await? else { continue };
            let before = positions::before(db, calendar, *day).await?;
            let check = match by {
                OpenedBy::Own => outlook::own_opening(*day, out_of_date(db, *day, &before).await?),
                OpenedBy::Broker => {
                    let seen = positions::compare_opening(db, *day, &before).await?;
                    outlook::brokers_opening(*day, seen.as_ref(), &before.open)
                }
            };
            self.openings.insert(*day, ((load, data), check));
        }
        let named = |(day, (_, check)): (&Date, &(_, Check))| Check {
            name: outlook::opening_name(*day, today),
            ..check.clone()
        };
        Ok(self.openings.iter().map(named).collect())
    }

    /// Whether a job went well. A new fault gets an entry among the runs, and the same one again does not.
    async fn note(
        &mut self,
        db: &mut PgConnection,
        job: Job,
        day: Option<Date>,
        problem: Option<&LoadError>,
    ) -> Result<bool, sqlx::Error> {
        let before = self.problems.iter().position(|(of, _)| *of == job).map(|at| self.problems.remove(at).1);
        let Some(problem) = problem else { return Ok(true) };
        let problem = problem.to_string();
        let is_new = before.as_ref() != Some(&problem);
        self.problems.push((job, problem.clone()));
        if is_new {
            runs::add_failure(db, job, day, &problem).await?;
        }
        Ok(false)
    }
}
