//! What is loaded of a day and what is missing, a request to load it now, and what ran by itself.

use access::{Action, Entry};
use axum::Json;
use axum::extract::State;
use day_cycle::{FileReport, Outcome, Request, Run, SegmentReport, Standing, Wish};
use jiff::Timestamp;
use jiff::civil::Date;
use reference::{DayState, in_words};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

use super::{Answer, Asked, DONE, Done, Sent, Web};
use crate::guard::Asker;
use crate::problem::Problem;

/// About three months of trading days. Older ones are deleted by then.
const DAYS_AT_MOST: i64 = 60;
/// Requests are few, and only the last ones of a day matter.
const REQUESTS_AT_MOST: i64 = 50;
/// Some weeks.
const RUNS_AT_MOST: i64 = 500;

#[derive(Deserialize)]
pub struct WhichDay {
    /// Without it, the one that people look for first.
    pub day: Option<Date>,
}

#[derive(Serialize)]
pub struct DayLoad {
    /// Those that can be shown, the newest first.
    pub days: Vec<Date>,
    pub day: Date,
    /// Files are loaded for today and for the next trading day. An earlier day stays as it is.
    pub can_load: bool,
    /// Empty until something was loaded for the day.
    pub standing: Option<DayStanding>,
    /// What was last asked for on this day.
    pub request: Option<LoadRequest>,
}

#[derive(Serialize)]
pub struct DayStanding {
    /// When the last load changed something.
    pub since: Timestamp,
    /// In sentences, for somebody who has to see to it.
    pub missing: Vec<String>,
    pub warnings: Vec<String>,
    /// Files in the folder that nothing was done with.
    pub unused: Vec<String>,
    pub segments: Vec<SegmentStanding>,
    pub files: Vec<DayFile>,
}

#[derive(Serialize)]
pub struct SegmentStanding {
    pub segment: &'static str,
    pub state: &'static str,
    /// Why it is closed, or what it lacks.
    pub notes: Vec<String>,
}

#[derive(Serialize)]
pub struct DayFile {
    /// What the file is, in words.
    pub what: String,
    pub file_name: Option<String>,
    pub outcome: &'static str,
    /// Of a file that was loaded: all its lines, and those that count.
    pub lines: Option<usize>,
    pub loaded: Option<usize>,
    pub notes: Vec<String>,
}

#[derive(Serialize)]
pub struct LoadRequest {
    pub asked_at: Timestamp,
    /// What is to be done: `load`, `load_doubtful` to take files that look wrong as well, or `open_from_own`.
    pub wish: &'static str,
    pub started_at: Option<Timestamp>,
    pub ended_at: Option<Timestamp>,
    pub answer: Option<String>,
}

impl From<Standing> for DayStanding {
    fn from(of: Standing) -> Self {
        let missing = of.report.lacks();
        Self {
            since: of.since,
            missing,
            warnings: of.report.warnings,
            unused: of.report.unused,
            segments: of.report.segments.into_iter().map(SegmentStanding::from).collect(),
            files: of.report.files.into_iter().map(DayFile::from).collect(),
        }
    }
}

impl From<SegmentReport> for SegmentStanding {
    fn from(of: SegmentReport) -> Self {
        let state = match of.state {
            DayState::Closed => "closed",
            DayState::NotReady => "not_ready",
            DayState::ReadyWithGaps => "ready_with_gaps",
            DayState::Ready => "ready",
        };
        Self { segment: of.segment.code(), state, notes: of.notes }
    }
}

impl From<FileReport> for DayFile {
    fn from(of: FileReport) -> Self {
        let (outcome, lines, loaded) = match of.outcome {
            Outcome::Loaded { lines, loaded } => ("loaded", Some(lines), Some(loaded)),
            Outcome::Unchanged => ("unchanged", None, None),
            Outcome::Refused => ("refused", None, None),
            Outcome::Missing => ("missing", None, None),
            Outcome::Waiting => ("waiting", None, None),
        };
        let notes = [of.notes, of.changes].concat();
        Self { what: of.what, file_name: of.file_name, outcome, lines, loaded, notes }
    }
}

impl From<Request> for LoadRequest {
    fn from(of: Request) -> Self {
        Self { asked_at: of.asked, wish: of.wish.code(), started_at: of.started, ended_at: of.ended, answer: of.answer }
    }
}

/// The days that a page offers, and the one it shows.
pub struct Picks {
    /// The newest first.
    pub days: Vec<Date>,
    pub day: Date,
    pub can_load: bool,
}

/// Without a wish, the first day that can be loaded now.
pub async fn days_to_pick(db: &mut PgConnection, wanted: Option<Date>) -> Result<Picks, sqlx::Error> {
    let to_load = day_cycle::days_to_load(&reference::calendar(db).await?, Timestamp::now());
    let mut days = day_cycle::reported_days(db, DAYS_AT_MOST).await?;
    days.extend(&to_load);
    days.sort_unstable_by(|a, b| b.cmp(a));
    days.dedup();
    let day = wanted.or(to_load.first().copied()).unwrap_or_else(|| kernel::ist::now().date());
    Ok(Picks { days, day, can_load: to_load.contains(&day) })
}

/// What was last asked for on a day.
pub async fn last_request(db: &mut PgConnection, day: Date) -> Result<Option<LoadRequest>, sqlx::Error> {
    let requests = day_cycle::requests(db, REQUESTS_AT_MOST).await?;
    Ok(requests.into_iter().find(|r| r.day == day).map(LoadRequest::from))
}

pub async fn day(State(web): Web, Asked(which): Asked<WhichDay>) -> Answer<DayLoad> {
    let mut db = web.database.acquire().await?;
    let Picks { days, day, can_load } = days_to_pick(&mut db, which.day).await?;
    Ok(Json(DayLoad {
        days,
        day,
        can_load,
        standing: day_cycle::standing(&mut db, day).await?.map(DayStanding::from),
        request: last_request(&mut db, day).await?,
    }))
}

#[derive(Deserialize)]
pub struct Load {
    day: Date,
    /// Take files that look too short or have too many bad lines as well.
    is_doubtful: bool,
}

pub async fn load(State(web): Web, asker: Asker, Sent(wanted): Sent<Load>) -> Answer<Done> {
    let mut tx = web.database.begin().await?;
    if !days_to_pick(&mut tx, Some(wanted.day)).await?.can_load {
        return Err(Problem::unusable("Files are loaded for today and for the next trading day only."));
    }
    let (wish, action) = match wanted.is_doubtful {
        true => (Wish::LoadDoubtful, Action::DoubtfulLoadAsked),
        false => (Wish::Load, Action::LoadAsked),
    };
    day_cycle::ask(&mut tx, wanted.day, wish).await?;
    access::record(&mut tx, &asker.doer, Entry::new(action, in_words(wanted.day))).await?;
    tx.commit().await?;
    Ok(DONE)
}

#[derive(Serialize)]
pub struct Runs {
    /// The latest first. A run that found nothing to do is not among them.
    pub runs: Vec<RunLine>,
}

#[derive(Serialize)]
pub struct RunLine {
    /// In words.
    pub job: &'static str,
    /// Empty for a job that is not about one day.
    pub day: Option<Date>,
    pub started_at: Timestamp,
    pub ended_at: Timestamp,
    /// `fine`, `look` when it is done and something is missing or was refused, or `failed`.
    pub result: &'static str,
    pub summary: String,
}

impl From<Run> for RunLine {
    fn from(of: Run) -> Self {
        Self {
            job: of.job.label(),
            day: of.day,
            started_at: of.started,
            ended_at: of.ended,
            result: of.result.code(),
            summary: of.summary,
        }
    }
}

pub async fn runs(State(web): Web) -> Answer<Runs> {
    let runs = day_cycle::runs(&mut *web.database.acquire().await?, RUNS_AT_MOST).await?;
    Ok(Json(Runs { runs: runs.into_iter().map(RunLine::from).collect() }))
}
