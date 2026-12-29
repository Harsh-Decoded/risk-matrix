//! What was kept of the margins of any day, for people to read.

use std::collections::BTreeMap;
use std::sync::Arc;

use jiff::civil::Date;
use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::day_record::{Micros, code, moment, planned};
use crate::domain::peak::{Peak, PeakOf};
use crate::domain::sample::Sample;

/// The margin of a client at one of the day's moments.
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
         GROUP BY client, number ORDER BY client, number",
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
