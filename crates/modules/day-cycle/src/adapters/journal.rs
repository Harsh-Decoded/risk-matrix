//! The record of every file that was loaded or refused.

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::Segment;
use reference::Calendar;
use sqlx::PgConnection;

use crate::domain::acceptance::Size;
use crate::domain::downloads::{REPLACED, Said, Verdict};
use crate::domain::input::Input;

pub struct Entry<'a> {
    pub day: Date,
    pub input: Input,
    pub file_name: &'a str,
    pub hash: &'a str,
    pub size: Size,
    /// How many lines were loaded, or `None` when the file was refused.
    pub loaded: Option<usize>,
    pub remarks: &'a [String],
}

fn unreadable() -> sqlx::Error {
    sqlx::Error::Decode("a date of the database cannot be read".into())
}

fn date(text: &str) -> Result<Date, sqlx::Error> {
    text.parse().map_err(|_| unreadable())
}

fn to_i64(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

pub async fn add(db: &mut PgConnection, e: Entry<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO day_cycle.input_file (trading_day, input, file_name, content_hash, result, lines, loaded, remarks)
         VALUES ($1::date, $2, $3, $4, $5::day_cycle.load_result, $6, $7, $8)",
    )
    .bind(e.day.to_string())
    .bind(e.input.code())
    .bind(e.file_name)
    .bind(e.hash)
    .bind(if e.loaded.is_some() { "loaded" } else { "refused" })
    .bind(to_i64(e.size.lines))
    .bind(to_i64(e.loaded.unwrap_or(0)))
    .bind(e.remarks)
    .execute(db)
    .await?;
    Ok(())
}

/// A file whose content counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InUse {
    pub hash: String,
    /// How many of its lines were stored.
    pub loaded: usize,
    /// Whether that is every line.
    pub is_whole: bool,
}

/// The file that is in use: the last one that was loaded for `day`, or the last one of this name when several are in use
/// beside each other.
pub async fn in_use(
    db: &mut PgConnection,
    input: Input,
    day: Date,
    file_name: &str,
) -> Result<Option<InUse>, sqlx::Error> {
    let row: Option<(String, i64, bool)> = sqlx::query_as(
        "SELECT content_hash, loaded, loaded = lines FROM day_cycle.input_file
         WHERE input = $1 AND result = 'loaded' AND CASE WHEN $2 THEN file_name = $3 ELSE trading_day = $4::date END
         ORDER BY id DESC LIMIT 1",
    )
    .bind(input.code())
    .bind(input.has_several())
    .bind(file_name)
    .bind(day.to_string())
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(hash, loaded, is_whole)| InUse { hash, loaded: usize::try_from(loaded).unwrap_or(0), is_whole }))
}

/// Whether contracts were loaded for `day` after the file of `input` that is in use. They can name what it is about.
pub async fn contracts_came_after(
    db: &mut PgConnection,
    input: Input,
    day: Date,
    segments: &[Segment],
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM day_cycle.input_file
                        WHERE input = ANY($3) AND trading_day = $2::date AND result = 'loaded'
                              AND id > (SELECT max(id) FROM day_cycle.input_file
                                        WHERE input = $1 AND trading_day = $2::date AND result = 'loaded'))",
    )
    .bind(input.code())
    .bind(day.to_string())
    .bind(segments.iter().map(|s| Input::Contracts(*s).code()).collect::<Vec<_>>())
    .fetch_one(db)
    .await
}

/// How many lines the last loaded file had.
pub async fn last_lines(db: &mut PgConnection, input: Input) -> Result<Option<usize>, sqlx::Error> {
    let lines: Option<i64> = sqlx::query_scalar(
        "SELECT lines FROM day_cycle.input_file WHERE input = $1 AND result = 'loaded' ORDER BY id DESC LIMIT 1",
    )
    .bind(input.code())
    .fetch_optional(db)
    .await?;
    Ok(lines.and_then(|l| usize::try_from(l).ok()))
}

/// The latest earlier day for which the very same file was loaded.
pub async fn earlier_day_of(
    db: &mut PgConnection,
    input: Input,
    day: Date,
    hash: &str,
) -> Result<Option<Date>, sqlx::Error> {
    let found: Option<String> = sqlx::query_scalar(
        "SELECT max(trading_day)::text FROM day_cycle.input_file
         WHERE input = $1 AND result = 'loaded' AND content_hash = $2 AND trading_day < $3::date",
    )
    .bind(input.code())
    .bind(hash)
    .bind(day.to_string())
    .fetch_one(db)
    .await?;
    found.as_deref().map(date).transpose()
}

/// What the load has said last about each file of these days.
pub async fn verdicts(db: &mut PgConnection, calendar: &Calendar, days: &[Date]) -> Result<Vec<Verdict>, sqlx::Error> {
    let before = |segment, day: Date| calendar.previous_trading_day(segment, day);
    let earlier = REPLACED.into_iter().flat_map(|segment| days.iter().map(move |day| before(segment, *day)));
    let entries = last_entries(db, &days.iter().copied().chain(earlier).collect::<Vec<_>>()).await?;
    let has_its_own =
        |input: &str, day| entries.iter().any(|e| e.input == input && e.day == day && !e.is_refused && !e.is_old);
    let said = |e: &LastEntry| match REPLACED.into_iter().find(|s| Input::Contracts(*s).code() == e.input) {
        _ if e.is_refused => Said::Refused,
        _ if e.is_old => Said::Old,
        Some(segment) if !has_its_own(&e.input, before(segment, e.day)) => Said::Unsure,
        _ => Said::New,
    };
    let verdict = |e: &LastEntry| {
        let (file_name, hash) = (e.file_name.clone(), e.hash.clone());
        Verdict { day: e.day, file_name, hash, said: said(e), at: e.at }
    };
    Ok(entries.iter().filter(|e| days.contains(&e.day)).map(verdict).collect())
}

/// The last entry about one content of a file.
struct LastEntry {
    day: Date,
    input: String,
    file_name: String,
    hash: String,
    is_refused: bool,
    /// The same was loaded for an earlier day.
    is_old: bool,
    at: Timestamp,
}

async fn last_entries(db: &mut PgConnection, days: &[Date]) -> Result<Vec<LastEntry>, sqlx::Error> {
    let days: Vec<String> = days.iter().map(Date::to_string).collect();
    let rows: Vec<(String, String, String, String, bool, bool, i64)> = sqlx::query_as(
        "SELECT DISTINCT ON (trading_day, file_name, content_hash) trading_day::text, input, file_name, content_hash,
             result = 'refused',
             EXISTS (SELECT FROM day_cycle.input_file e WHERE e.input = f.input AND e.trading_day < f.trading_day
                     AND e.result = 'loaded' AND e.content_hash = f.content_hash),
             (extract(epoch FROM created_at) * 1000000)::bigint
         FROM day_cycle.input_file f WHERE trading_day = ANY ($1::text[]::date[])
         ORDER BY trading_day, file_name, content_hash, id DESC",
    )
    .bind(days)
    .fetch_all(db)
    .await?;
    let read =
        |(day, input, file_name, hash, is_refused, is_old, at): (String, String, String, String, bool, bool, i64)| {
            let at = Timestamp::from_microsecond(at).map_err(|_| unreadable())?;
            Ok(LastEntry { day: date(&day)?, input, file_name, hash, is_refused, is_old, at })
        };
    rows.into_iter().map(read).collect()
}

/// Forgets the entries of the days before `day`, and says how many they were. The last file that was loaded stays: for a
/// standing list it says that the list is in use, and for the others how long a file usually is.
pub async fn delete_before(db: &mut PgConnection, day: Date, standing: &[String]) -> Result<u64, sqlx::Error> {
    let gone = sqlx::query(
        "DELETE FROM day_cycle.input_file WHERE trading_day < $1::date AND id NOT IN (
             SELECT max(id) FROM day_cycle.input_file WHERE result = 'loaded'
             GROUP BY input, CASE WHEN input = ANY ($2) THEN file_name END)",
    )
    .bind(day.to_string())
    .bind(standing)
    .execute(db)
    .await?;
    Ok(gone.rows_affected())
}
