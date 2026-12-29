//! Finds contracts of a loaded day.

use std::collections::BTreeMap;

use jiff::civil::Date;
use kernel::Segment;
use sqlx::PgConnection;

use super::adjusted::in_terms_of;
use super::codes::{self, Code};
use super::snapshot::{Row, columns};
use super::to_date;
use crate::domain::calendar::Calendar;
use crate::domain::search::{ContractSearch, Only};
use crate::domain::snapshot::Contract;

/// The days with contracts, the newest first.
pub async fn loaded_days(db: &mut PgConnection, at_most: i64) -> Result<Vec<Date>, sqlx::Error> {
    let days: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT date::text FROM reference.trading_day WHERE state IN ('ready', 'ready_with_gaps')
         ORDER BY 1 DESC LIMIT $1",
    )
    .bind(at_most)
    .fetch_all(db)
    .await?;
    days.iter().map(|day| to_date(day)).collect()
}

/// How many contracts each segment had on that day. A segment that is not loaded for it is left out.
pub async fn contract_counts(db: &mut PgConnection, day: Date) -> Result<BTreeMap<Segment, i64>, sqlx::Error> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT d.segment::text, (SELECT count(*) FROM reference.contract_version v
                                  WHERE v.segment = d.segment AND v.first_day <= d.date
                                        AND (v.last_day IS NULL OR v.last_day >= d.date))
         FROM reference.trading_day d WHERE d.date = $1::date AND d.state IN ('ready', 'ready_with_gaps')",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    rows.into_iter().map(|(segment, count)| Ok((codes::segment(&segment)?, count))).collect()
}

/// A contract as it was on one day, with the closing prices of the trading day before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundContract {
    pub segment: Segment,
    pub underlying: String,
    pub isin: Option<String>,
    pub contract: Contract,
}

#[derive(Debug, Default)]
pub struct Found {
    /// All of them, also those that are not in the list.
    pub total: i64,
    pub contracts: Vec<FoundContract>,
}

#[derive(sqlx::FromRow)]
struct FoundRow {
    #[sqlx(flatten)]
    row: Row,
    segment: String,
    underlying: String,
    isin: Option<String>,
    total: i64,
}

/// The first `at_most` of those that `search` describes. A symbol that is exactly the first word comes first.
pub async fn find_contracts(
    db: &mut PgConnection,
    calendar: &Calendar,
    day: Date,
    segments: &[Segment],
    search: &ContractSearch,
    at_most: i64,
) -> Result<Found, sqlx::Error> {
    let (kind, side) = match search.only {
        None => (None, None),
        Some(Only::Futures) => (Some("future"), None),
        Some(Only::Options) => (Some("option"), None),
        Some(Only::Side(side)) => (Some("option"), Some(side.code())),
    };
    let rows: Vec<FoundRow> = sqlx::query_as(concat!(
        "WITH day AS (SELECT * FROM unnest($2::text[]::reference.segment[], $3::text[]::date[]) AS d(segment, closes_of)),
         found AS (
             SELECT v.contract_id, v.first_day, count(*) OVER () AS total,
                    row_number() OVER (ORDER BY c.symbol <> coalesce(($5::text[])[1], ''), c.symbol, c.segment, c.kind,
                                                c.expiry, c.strike, c.side, c.id) AS place
             FROM reference.contract_version v
             JOIN reference.contract c ON c.id = v.contract_id
             JOIN reference.underlying u ON u.id = c.underlying_id
             WHERE v.segment IN (SELECT segment FROM day) AND v.first_day <= $1::date
                   AND (v.last_day IS NULL OR v.last_day >= $1::date)
                   AND NOT EXISTS (SELECT FROM unnest($5::text[]) AS w(word)
                                   WHERE NOT (starts_with(c.symbol, word) OR starts_with(coalesce(u.isin, ''), word)
                                              OR strpos(upper(coalesce(v.name, '')), word) > 0))
                   AND NOT EXISTS (SELECT FROM unnest($6::numeric[]) AS n(number)
                                   WHERE NOT (coalesce(c.strike = number, false) OR v.token = number))
                   AND ($7::text IS NULL OR c.kind::text = $7) AND ($8::text IS NULL OR c.side::text = $8)
                   AND ($9::int IS NULL OR extract(day FROM c.expiry) = $9)
                   AND ($10::int IS NULL OR extract(month FROM c.expiry) = $10)
                   AND ($11::int IS NULL OR extract(year FROM c.expiry) = $11)
             ORDER BY place LIMIT $4)
         SELECT ",
        columns!(),
        ", c.segment::text, u.symbol AS underlying, u.isin, found.total
         FROM found
         JOIN reference.contract_version v USING (contract_id, first_day)
         JOIN reference.contract c ON c.id = v.contract_id
         JOIN reference.underlying u ON u.id = c.underlying_id
         JOIN day ON day.segment = c.segment
         LEFT JOIN reference.daily_close p ON p.contract_id = c.id AND p.trade_date = day.closes_of
         ORDER BY found.place"
    ))
    .bind(day.to_string())
    .bind(segments.iter().map(|s| s.code()).collect::<Vec<_>>())
    .bind(segments.iter().map(|s| calendar.previous_trading_day(*s, day).to_string()).collect::<Vec<_>>())
    .bind(at_most)
    .bind(&search.words)
    .bind(&search.numbers)
    .bind(kind)
    .bind(side)
    .bind(search.day.map(i32::from))
    .bind(search.month.map(i32::from))
    .bind(search.year.map(i32::from))
    .fetch_all(&mut *db)
    .await?;
    let total = rows.first().map_or(0, |row| row.total);
    let read = |r: FoundRow| Ok((codes::segment(&r.segment)?, r.underlying, r.isin, r.row.read()?));
    let mut found = rows.into_iter().map(read).collect::<Result<Vec<_>, sqlx::Error>>()?;
    for segment in segments {
        let closes_of = calendar.previous_trading_day(*segment, day);
        let of_segment = found.iter_mut().filter(|(s, ..)| s == segment).map(|(.., closed)| closed);
        in_terms_of(db, *segment, day, closes_of, of_segment).await?;
    }
    let contracts = found.into_iter().map(|(segment, underlying, isin, closed)| FoundContract {
        segment,
        underlying,
        isin,
        contract: closed.contract,
    });
    Ok(Found { total, contracts: contracts.collect() })
}
