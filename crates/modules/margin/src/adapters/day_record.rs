//! What is kept of a day's margins: the peaks, and the margins at the sample moments.

use std::collections::BTreeMap;
use std::str::FromStr;
use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use kernel::Segment;
use rust_decimal::Decimal;
use sqlx::{Connection, PgConnection, PgTransaction};

use crate::domain::live::SampleMargin;
use crate::domain::margin::Parts;
use crate::domain::peak::{Peak, PeakOf, SavedPeaks};
use crate::domain::sample::{Sample, SampleKind};

const EVERYTHING: &str = "ALL";

/// A moment as the database gives it: millionths of a second since 1970.
pub(super) type Micros = i64;

/// Client, segment, margin, when it was reached, whether it is complete, and the name and hash of its file.
type PeakRow = (String, String, Decimal, Micros, bool, Option<String>, Option<String>);

fn unexpected(what: impl std::fmt::Display) -> sqlx::Error {
    sqlx::Error::Decode(format!("the database has {what} in the margins of a day").into())
}

pub(super) fn moment(micros: Micros) -> Result<Timestamp, sqlx::Error> {
    Timestamp::from_microsecond(micros).map_err(unexpected)
}

pub(super) fn code(of: PeakOf) -> &'static str {
    match of {
        PeakOf::Everything => EVERYTHING,
        PeakOf::Segment(segment) => segment.code(),
    }
}

/// For everything that changes rows. It gives up after a few seconds, for instance when somebody holds a row, so that the
/// caller can say so and try again.
async fn begin(db: &mut PgConnection) -> Result<PgTransaction<'_>, sqlx::Error> {
    let mut tx = db.begin().await?;
    sqlx::query("SELECT set_config('lock_timeout', '3s', true), set_config('statement_timeout', '10s', true)")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

pub async fn peaks(db: &mut PgConnection, day: Date) -> Result<Vec<SavedPeaks>, sqlx::Error> {
    let rows: Vec<PeakRow> = sqlx::query_as(
        "SELECT client, segment, margin, (extract(epoch FROM reached_at) * 1000000)::bigint, is_complete, file_name,
             file_hash
         FROM margin.peak WHERE trading_day = $1::date",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    let mut out: BTreeMap<String, Vec<(PeakOf, Peak)>> = BTreeMap::new();
    for (client, segment, margin, at, is_complete, file, file_hash) in rows {
        let of = match segment.as_str() {
            EVERYTHING => PeakOf::Everything,
            code => PeakOf::Segment(Segment::from_str(code).map_err(unexpected)?),
        };
        let (file, file_hash) = (file.map(Arc::from), file_hash.map(Arc::from));
        let peak = Peak { margin, at: moment(at)?, is_complete, file, file_hash };
        out.entry(client).or_default().push((of, peak));
    }
    Ok(out.into_iter().map(|(client, peaks)| (Arc::from(client), peaks)).collect())
}

/// Replaces the peaks of these clients.
pub async fn save_peaks(db: &mut PgConnection, day: Date, peaks: &[SavedPeaks]) -> Result<(), sqlx::Error> {
    let clients: Vec<&str> = peaks.iter().map(|(client, _)| &**client).collect();
    let rows: Vec<(&str, PeakOf, &Peak)> =
        peaks.iter().flat_map(|(client, peaks)| peaks.iter().map(|(of, peak)| (&**client, *of, peak))).collect();
    let mut tx = begin(db).await?;
    sqlx::query("DELETE FROM margin.peak WHERE trading_day = $1::date AND client = ANY($2)")
        .bind(day.to_string())
        .bind(&clients)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO margin.peak (trading_day, client, segment, margin, reached_at, is_complete, file_name, file_hash)
         SELECT $1::date, * FROM unnest($2::text[], $3::text[], $4::numeric[], $5::text[]::timestamptz[], $6::bool[],
             $7::text[], $8::text[])",
    )
    .bind(day.to_string())
    .bind(rows.iter().map(|(client, ..)| *client).collect::<Vec<_>>())
    .bind(rows.iter().map(|(_, of, _)| code(*of)).collect::<Vec<_>>())
    .bind(rows.iter().map(|(.., p)| p.margin).collect::<Vec<_>>())
    .bind(rows.iter().map(|(.., p)| p.at.to_string()).collect::<Vec<_>>())
    .bind(rows.iter().map(|(.., p)| p.is_complete).collect::<Vec<_>>())
    .bind(rows.iter().map(|(.., p)| p.file.as_deref()).collect::<Vec<_>>())
    .bind(rows.iter().map(|(.., p)| p.file_hash.as_deref()).collect::<Vec<_>>())
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// The day's samples. `more` gets those that are planned already and says which ones to add.
pub async fn samples(
    db: &mut PgConnection,
    day: Date,
    more: impl FnOnce(&[Sample]) -> Vec<Sample>,
) -> Result<Vec<Sample>, sqlx::Error> {
    let mut tx = begin(db).await?;
    // two programs that start at once must not mix their plans
    sqlx::query("LOCK TABLE margin.sample IN SHARE ROW EXCLUSIVE MODE").execute(&mut *tx).await?;
    let mut samples = planned(&mut tx, day).await?;
    let more = more(&samples);
    sqlx::query(
        "INSERT INTO margin.sample (trading_day, number, kind, planned_for)
         SELECT $1::date, * FROM unnest($2::smallint[], $3::text[]::margin.sample_kind[], $4::text[]::timestamptz[])",
    )
    .bind(day.to_string())
    .bind(more.iter().map(|s| s.number).collect::<Vec<_>>())
    .bind(more.iter().map(|s| in_the_database(s.kind)).collect::<Vec<_>>())
    .bind(more.iter().map(|s| s.at.to_string()).collect::<Vec<_>>())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    samples.extend(more);
    Ok(samples)
}

pub(super) async fn planned(db: &mut PgConnection, day: Date) -> Result<Vec<Sample>, sqlx::Error> {
    let rows: Vec<(i16, String, Micros, Option<Micros>)> = sqlx::query_as(
        "SELECT number, kind::text, (extract(epoch FROM planned_for) * 1000000)::bigint,
             (extract(epoch FROM taken_at) * 1000000)::bigint
         FROM margin.sample WHERE trading_day = $1::date ORDER BY number",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    let sample = |(number, kind, at, taken_at): (i16, String, Micros, Option<Micros>)| {
        let kind = [SampleKind::Random, SampleKind::Close].into_iter().find(|k| in_the_database(*k) == kind);
        let kind = kind.ok_or_else(|| unexpected("an unknown kind of sample"))?;
        Ok(Sample { number, kind, at: moment(at)?, taken_at: taken_at.map(moment).transpose()? })
    };
    rows.into_iter().map(sample).collect()
}

fn in_the_database(kind: SampleKind) -> &'static str {
    match kind {
        SampleKind::Random => "random",
        SampleKind::Close => "close",
    }
}

/// Keeps a sample that was taken. One that has been taken before stays as it is.
pub async fn save_sample(
    db: &mut PgConnection,
    day: Date,
    number: i16,
    taken_at: Timestamp,
    margins: &[SampleMargin],
) -> Result<(), sqlx::Error> {
    let mut tx = begin(db).await?;
    let marked = sqlx::query(
        "UPDATE margin.sample SET taken_at = $3::timestamptz, updated_at = now()
         WHERE trading_day = $1::date AND number = $2 AND taken_at IS NULL",
    )
    .bind(day.to_string())
    .bind(number)
    .bind(taken_at.to_string())
    .execute(&mut *tx)
    .await?;
    if marked.rows_affected() == 0 {
        return Ok(());
    }
    let part = |of: fn(&Parts) -> Decimal| margins.iter().map(|m| of(&m.parts)).collect::<Vec<_>>();
    sqlx::query(
        "INSERT INTO margin.sample_margin (trading_day, number, client, segment, span, exposure, additional, tender,
             cash, delivery, is_complete, was_open, file_name)
         SELECT $1::date, $2, * FROM unnest($3::text[], $4::text[], $5::numeric[], $6::numeric[], $7::numeric[],
             $8::numeric[], $9::numeric[], $10::numeric[], $11::bool[], $12::bool[], $13::text[])",
    )
    .bind(day.to_string())
    .bind(number)
    .bind(margins.iter().map(|m| &*m.client).collect::<Vec<_>>())
    .bind(margins.iter().map(|m| code(m.of)).collect::<Vec<_>>())
    .bind(part(|p| p.span))
    .bind(part(|p| p.exposure))
    .bind(part(|p| p.additional))
    .bind(part(|p| p.tender))
    .bind(part(|p| p.cash))
    .bind(part(|p| p.delivery))
    .bind(margins.iter().map(|m| m.is_complete).collect::<Vec<_>>())
    .bind(margins.iter().map(|m| m.was_open).collect::<Vec<_>>())
    .bind(margins.iter().map(|m| m.file.as_deref()).collect::<Vec<_>>())
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}
