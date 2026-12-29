//! What ran, how each day stands, and what a person asked for.

use jiff::Timestamp;
use jiff::civil::Date;
use sqlx::PgConnection;

use crate::domain::backup::Newest;
use crate::domain::outlook::Standing;
use crate::domain::report::Report;
use crate::domain::run::{Job, Request, Run, RunResult, Wish};

fn unexpected(what: &str) -> sqlx::Error {
    sqlx::Error::Decode(format!("the database has {what:?} where the day cycle cannot use it").into())
}

fn date(text: &str) -> Result<Date, sqlx::Error> {
    text.parse().map_err(|_| unexpected(text))
}

fn time(microseconds: i64) -> Result<Timestamp, sqlx::Error> {
    Timestamp::from_microsecond(microseconds).map_err(|_| unexpected(&microseconds.to_string()))
}

pub async fn add(db: &mut PgConnection, run: &Run) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO day_cycle.run (job, trading_day, started_at, ended_at, result, summary)
         VALUES ($1::day_cycle.job, $2::date, $3::timestamptz, $4::timestamptz, $5::day_cycle.run_result, $6)",
    )
    .bind(run.job.code())
    .bind(run.day.map(|d| d.to_string()))
    .bind(run.started.to_string())
    .bind(run.ended.to_string())
    .bind(run.result.code())
    .bind(&run.summary)
    .execute(db)
    .await?;
    Ok(())
}

/// Enters a run that failed, and writes it to the log.
pub async fn add_failure(db: &mut PgConnection, job: Job, day: Option<Date>, problem: &str) -> Result<(), sqlx::Error> {
    tracing::error!(event = "day_job.failed", job = job.code(), problem, "a job of the day cycle failed");
    let at = Timestamp::now();
    add(db, &Run { job, day, started: at, ended: at, result: RunResult::Failed, summary: problem.into() }).await
}

/// The columns of a `RunRow`.
macro_rules! run_row {
    () => {
        "job::text, trading_day::text, (extract(epoch FROM started_at) * 1000000)::bigint,
         (extract(epoch FROM ended_at) * 1000000)::bigint, result::text, summary"
    };
}

type RunRow = (String, Option<String>, i64, i64, String, String);

fn run((job, day, started, ended, result, summary): RunRow) -> Result<Run, sqlx::Error> {
    Ok(Run {
        job: Job::ALL.into_iter().find(|j| j.code() == job).ok_or_else(|| unexpected(&job))?,
        day: day.as_deref().map(date).transpose()?,
        started: time(started)?,
        ended: time(ended)?,
        result: RunResult::ALL.into_iter().find(|r| r.code() == result).ok_or_else(|| unexpected(&result))?,
        summary,
    })
}

/// The newest runs, the latest first.
pub async fn runs(db: &mut PgConnection, most: i64) -> Result<Vec<Run>, sqlx::Error> {
    let rows: Vec<RunRow> = sqlx::query_as(concat!(
        "SELECT ",
        run_row!(),
        " FROM day_cycle.run ORDER BY started_at DESC, id DESC LIMIT $1"
    ))
    .bind(most)
    .fetch_all(db)
    .await?;
    rows.into_iter().map(run).collect()
}

pub async fn newest(db: &mut PgConnection, job: Job) -> Result<Newest, sqlx::Error> {
    let last: Option<RunRow> = sqlx::query_as(concat!(
        "SELECT ",
        run_row!(),
        " FROM day_cycle.run WHERE job = $1::day_cycle.job ORDER BY id DESC LIMIT 1"
    ))
    .bind(job.code())
    .fetch_optional(&mut *db)
    .await?;
    let good: Option<RunRow> = sqlx::query_as(concat!(
        "SELECT ",
        run_row!(),
        " FROM day_cycle.run WHERE job = $1::day_cycle.job AND result <> 'failed' ORDER BY id DESC LIMIT 1"
    ))
    .bind(job.code())
    .fetch_optional(db)
    .await?;
    Ok(Newest { good: good.map(run).transpose()?, last: last.map(run).transpose()? })
}

/// Whether the backup is taking every change from the database right now.
pub async fn changes_follow(db: &mut PgConnection) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM pg_catalog.pg_replication_slots WHERE slot_name = 'backup' AND active)",
    )
    .fetch_one(db)
    .await
}

/// How `day` stands after everything that was loaded for it. `None` when nothing was.
pub async fn standing(db: &mut PgConnection, day: Date) -> Result<Option<Standing>, sqlx::Error> {
    let row: Option<(String, i64)> = sqlx::query_as(
        "SELECT report::text, (extract(epoch FROM updated_at) * 1000000)::bigint FROM day_cycle.day_report
         WHERE trading_day = $1::date",
    )
    .bind(day.to_string())
    .fetch_optional(db)
    .await?;
    let Some((report, since)) = row else { return Ok(None) };
    let report = serde_json::from_str(&report).map_err(|e| sqlx::Error::Decode(e.into()))?;
    Ok(Some(Standing { report, since: time(since)? }))
}

/// The days that something was loaded for, the newest first.
pub async fn reported_days(db: &mut PgConnection, most: i64) -> Result<Vec<Date>, sqlx::Error> {
    let days: Vec<String> =
        sqlx::query_scalar("SELECT trading_day::text FROM day_cycle.day_report ORDER BY trading_day DESC LIMIT $1")
            .bind(most)
            .fetch_all(db)
            .await?;
    days.iter().map(|day| date(day)).collect()
}

pub async fn keep_report(db: &mut PgConnection, report: &Report) -> Result<(), sqlx::Error> {
    let text = serde_json::to_string(report).map_err(|e| sqlx::Error::Encode(e.into()))?;
    sqlx::query(
        "INSERT INTO day_cycle.day_report (trading_day, report) VALUES ($1::date, $2::jsonb)
         ON CONFLICT (trading_day) DO UPDATE SET report = excluded.report, updated_at = now()",
    )
    .bind(report.day.to_string())
    .bind(text)
    .execute(db)
    .await?;
    Ok(())
}

/// Asks intake for something about a day, and gives the number of the request. Asking for the same again before it is
/// done changes nothing. It counts once the caller's transaction ends.
pub async fn ask(db: &mut PgConnection, day: Date, wish: Wish) -> Result<i64, sqlx::Error> {
    let open: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM day_cycle.request
         WHERE trading_day = $1::date AND wish = $2::day_cycle.wish AND started_at IS NULL LIMIT 1",
    )
    .bind(day.to_string())
    .bind(wish.code())
    .fetch_optional(&mut *db)
    .await?;
    if let Some(id) = open {
        return Ok(id);
    }
    sqlx::query_scalar(
        "INSERT INTO day_cycle.request (trading_day, wish) VALUES ($1::date, $2::day_cycle.wish) RETURNING id",
    )
    .bind(day.to_string())
    .bind(wish.code())
    .fetch_one(db)
    .await
}

/// The columns of a `RequestRow`.
macro_rules! request_row {
    () => {
        "id, trading_day::text, wish::text, (extract(epoch FROM created_at) * 1000000)::bigint,
         (extract(epoch FROM started_at) * 1000000)::bigint, (extract(epoch FROM ended_at) * 1000000)::bigint, answer"
    };
}

type RequestRow = (i64, String, String, i64, Option<i64>, Option<i64>, Option<String>);

fn request((id, day, wish, asked, started, ended, answer): RequestRow) -> Result<Request, sqlx::Error> {
    Ok(Request {
        id,
        day: date(&day)?,
        wish: Wish::ALL.into_iter().find(|w| w.code() == wish).ok_or_else(|| unexpected(&wish))?,
        asked: time(asked)?,
        started: started.map(time).transpose()?,
        ended: ended.map(time).transpose()?,
        answer,
    })
}

/// The newest requests, the latest first.
pub async fn requests(db: &mut PgConnection, most: i64) -> Result<Vec<Request>, sqlx::Error> {
    let rows: Vec<RequestRow> =
        sqlx::query_as(concat!("SELECT ", request_row!(), " FROM day_cycle.request ORDER BY id DESC LIMIT $1"))
            .bind(most)
            .fetch_all(db)
            .await?;
    rows.into_iter().map(request).collect()
}

/// The oldest request that is not done. One that a stop interrupted comes again.
pub async fn next_request(db: &mut PgConnection) -> Result<Option<Request>, sqlx::Error> {
    let row: Option<RequestRow> = sqlx::query_as(concat!(
        "SELECT ",
        request_row!(),
        " FROM day_cycle.request WHERE ended_at IS NULL ORDER BY id LIMIT 1"
    ))
    .fetch_optional(db)
    .await?;
    row.map(request).transpose()
}

pub async fn start_request(db: &mut PgConnection, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE day_cycle.request SET started_at = now(), updated_at = now() WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn answer_request(db: &mut PgConnection, id: i64, answer: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE day_cycle.request SET ended_at = now(), answer = $2, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(answer)
        .execute(db)
        .await?;
    Ok(())
}

/// Forgets how the days before `day` stood and what was asked for on them. The runs themselves stay.
pub async fn delete_before(db: &mut PgConnection, day: Date) -> Result<u64, sqlx::Error> {
    let reports = sqlx::query("DELETE FROM day_cycle.day_report WHERE trading_day < $1::date")
        .bind(day.to_string())
        .execute(&mut *db)
        .await?;
    let requests = sqlx::query("DELETE FROM day_cycle.request WHERE created_at < $1::date AND ended_at IS NOT NULL")
        .bind(day.to_string())
        .execute(db)
        .await?;
    Ok(reports.rows_affected() + requests.rows_affected())
}
