//! What was kept of the margins of any day, for people to read.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use jiff::civil::Date;
use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::day_record::{Micros, code, moment, planned};
use crate::domain::peak::{Peak, PeakOf};
use crate::domain::sample::Sample;

/// The margin of a client at one of the day's moments. There is none when no segment with a position of the client was open
/// then, because the clearing corporations do not look at it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampledMargin {
    /// The number of the moment.
    pub number: i16,
    pub margin: Decimal,
    pub is_complete: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeptMargin {
    pub peak: Option<Peak>,
    pub samples: Vec<SampledMargin>,
}

/// The moments of a day, and the margins of every client who had one.
#[derive(Debug, Clone, Default)]
pub struct KeptMargins {
    pub moments: Vec<Sample>,
    pub clients: BTreeMap<String, KeptMargin>,
}

/// Client, margin, when it was reached, whether it is complete, and its file.
type PeakRow = (String, Decimal, Micros, bool, Option<String>);

/// The margins of one segment, or of all of them together.
pub async fn read(db: &mut PgConnection, day: Date, of: PeakOf) -> Result<KeptMargins, sqlx::Error> {
    let mut out = KeptMargins { moments: planned(db, day).await?, ..KeptMargins::default() };
    let peaks: Vec<PeakRow> = sqlx::query_as(
        "SELECT client, margin, (extract(epoch FROM reached_at) * 1000000)::bigint, is_complete, file_name
         FROM margin.peak WHERE trading_day = $1::date AND segment = $2",
    )
    .bind(day.to_string())
    .bind(code(of))
    .fetch_all(&mut *db)
    .await?;
    for (client, margin, at, is_complete, file) in peaks {
        let peak = Peak { margin, at: moment(at)?, is_complete, file: file.map(Arc::from), file_hash: None };
        out.clients.entry(client).or_default().peak = Some(peak);
    }
    let samples: Vec<(String, i16, Decimal, bool)> = sqlx::query_as(
        // each segment stops at zero for itself, as in every total
        "SELECT client, number, sum(greatest(span, 0) + exposure + additional + tender + cash), bool_and(is_complete)
         FROM margin.sample_margin WHERE trading_day = $1::date AND ($2::text IS NULL OR segment = $2)
         GROUP BY client, number HAVING bool_or(was_open) ORDER BY client, number",
    )
    .bind(day.to_string())
    .bind(matches!(of, PeakOf::Segment(_)).then(|| code(of)))
    .fetch_all(db)
    .await?;
    for (client, number, margin, is_complete) in samples {
        out.clients.entry(client).or_default().samples.push(SampledMargin { number, margin, is_complete });
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Highest {
    pub margin: Decimal,
    /// Otherwise something was missing, and the margin was higher.
    pub is_complete: bool,
}

/// The highest margin of a client at the day's moments, at which the clearing corporations look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtMoments {
    /// Nothing was held that needs a margin.
    Nothing,
    /// No segment with a position of the client traded on the day, so nobody looked.
    NotLookedAt,
    Needed(Highest),
}

/// What a client needed on a day, in all segments together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayMargin {
    pub day: Date,
    pub client: String,
    /// Whenever it was.
    pub peak: Option<Highest>,
    pub at_moments: AtMoments,
}

/// Day, client, and the two margins, each with whether it is complete. The last says whether there was any at a moment.
type DayRow = (String, String, Option<Decimal>, Option<bool>, Option<Decimal>, Option<bool>, bool);

/// From the first to the last day, of these clients or of everybody.
pub async fn day_margins(
    db: &mut PgConnection,
    (first, last): (Date, Date),
    clients: Option<&[String]>,
) -> Result<Vec<DayMargin>, sqlx::Error> {
    let rows: Vec<DayRow> = sqlx::query_as(
        // each segment stops at zero for itself, as in every total
        "WITH peaks AS (
             SELECT trading_day, client, margin, is_complete FROM margin.peak
             WHERE segment = $4 AND trading_day BETWEEN $1::date AND $2::date
                   AND ($3::text[] IS NULL OR client = ANY($3))
         ), moments AS (
             SELECT trading_day, client, number, bool_and(is_complete) AS is_complete, bool_or(was_open) AS counts,
                    sum(greatest(span, 0) + exposure + additional + tender + cash) AS margin
             FROM margin.sample_margin
             WHERE trading_day BETWEEN $1::date AND $2::date AND ($3::text[] IS NULL OR client = ANY($3))
             GROUP BY trading_day, client, number
         ), highest AS (
             SELECT trading_day, client, max(margin) FILTER (WHERE counts) AS margin,
                    bool_and(is_complete) FILTER (WHERE counts) AS is_complete
             FROM moments GROUP BY trading_day, client
         )
         SELECT trading_day::text, client, p.margin, p.is_complete, h.margin, h.is_complete, h.client IS NOT NULL
         FROM peaks p FULL JOIN highest h USING (trading_day, client)",
    )
    .bind(first.to_string())
    .bind(last.to_string())
    .bind(clients)
    .bind(code(PeakOf::Everything))
    .fetch_all(db)
    .await?;
    let highest = |margin: Option<Decimal>, is_complete: Option<bool>| {
        Some(Highest { margin: margin?, is_complete: is_complete? })
    };
    rows.into_iter()
        .map(|(day, client, peak, peak_is_complete, margin, is_complete, was_held)| {
            let peak = highest(peak, peak_is_complete);
            let none = if was_held { AtMoments::NotLookedAt } else { AtMoments::Nothing };
            let at_moments = highest(margin, is_complete).map_or(none, AtMoments::Needed);
            Ok(DayMargin { day: date(&day)?, client, peak, at_moments })
        })
        .collect()
}

/// The days on which the margins were kept at every one of the day's moments.
pub async fn sampled_days(db: &mut PgConnection, (first, last): (Date, Date)) -> Result<BTreeSet<Date>, sqlx::Error> {
    let days: Vec<String> = sqlx::query_scalar(
        "SELECT trading_day::text FROM margin.sample WHERE trading_day BETWEEN $1::date AND $2::date
         GROUP BY trading_day HAVING bool_and(taken_at IS NOT NULL)",
    )
    .bind(first.to_string())
    .bind(last.to_string())
    .fetch_all(db)
    .await?;
    days.iter().map(|day| date(day)).collect()
}

fn date(text: &str) -> Result<Date, sqlx::Error> {
    text.parse().map_err(|_| sqlx::Error::Decode("a date of the database cannot be read".into()))
}
