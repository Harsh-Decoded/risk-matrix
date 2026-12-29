//! What the exchanges trade: the contracts of any loaded day.

use axum::Json;
use axum::extract::State;
use jiff::civil::Date;
use kernel::Segment;
use reference::{ContractSearch, Found, FoundContract, Identity, Side};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

use super::{Answer, Asked, Web, newest_day};
use crate::problem::Problem;

/// Nobody reads more than these. The answer says how many there are.
const SHOWN_AT_MOST: i64 = 1_000;
/// About a year and a half of trading days.
pub const DAYS_AT_MOST: i64 = 400;

pub fn kind_in_words(identity: &Identity) -> &'static str {
    match identity {
        Identity::Cash { .. } => "Share",
        Identity::Future { .. } => "Future",
        Identity::Option { .. } => "Option",
    }
}

#[derive(Deserialize)]
pub struct WhichDay {
    day: Option<Date>,
}

#[derive(Serialize)]
pub struct ContractDay {
    /// Every day that can be asked for, the newest first.
    pub days: Vec<Date>,
    /// The one that was asked for, or else the present one. Empty when no day is loaded.
    pub day: Option<Date>,
    /// Only those that are loaded for the day.
    pub segments: Vec<SegmentContracts>,
}

#[derive(Serialize)]
pub struct SegmentContracts {
    pub segment: &'static str,
    pub contracts: i64,
}

pub async fn day(State(web): Web, Asked(asked): Asked<WhichDay>) -> Answer<ContractDay> {
    let mut db = web.database.acquire().await?;
    let days = reference::loaded_days(&mut db, DAYS_AT_MOST).await?;
    let day = if asked.day.is_some() { asked.day } else { newest_day(&mut db).await? };
    let counts = match day {
        Some(day) => reference::contract_counts(&mut db, day).await?,
        None => Default::default(),
    };
    let segments =
        counts.into_iter().map(|(segment, contracts)| SegmentContracts { segment: segment.code(), contracts });
    Ok(Json(ContractDay { days, day, segments: segments.collect() }))
}

#[derive(Deserialize)]
pub struct Search {
    day: Date,
    /// Empty: in every segment.
    #[serde(default)]
    segment: String,
    #[serde(default)]
    words: String,
}

#[derive(Serialize)]
pub struct Contracts {
    /// All that were found. The list has only the first of them.
    pub found: i64,
    pub contracts: Vec<ContractFields>,
}

/// Prices and sizes are decimals as text.
#[derive(Clone, Serialize)]
pub struct ContractFields {
    pub id: i64,
    pub segment: &'static str,
    /// In words, such as `INDEX 29 Dec 2026 25000 call`.
    pub contract: String,
    pub kind: &'static str,
    pub symbol: String,
    pub series: Option<String>,
    pub underlying: String,
    pub isin: Option<String>,
    pub name: Option<String>,
    pub token: i64,
    pub expiry: Option<Date>,
    pub strike: Option<String>,
    /// `Call` or `Put`
    pub side: Option<&'static str>,
    pub lot_size: i64,
    pub multiplier: String,
    pub tick_size: Option<String>,
    /// Of the trading day before.
    pub close: Option<String>,
    pub settlement: Option<String>,
    pub open_interest: Option<i64>,
}

impl From<FoundContract> for ContractFields {
    fn from(found: FoundContract) -> Self {
        let text = |number: Decimal| number.normalize().to_string();
        let (identity, terms) = (&found.contract.identity, found.contract.terms.clone());
        let (strike, side) = match identity {
            Identity::Option { strike, side, .. } => (Some(*strike), Some(*side)),
            _ => (None, None),
        };
        let closing = found.contract.closing.unwrap_or_default();
        Self {
            id: found.contract.id,
            segment: found.segment.code(),
            contract: identity.to_string(),
            kind: kind_in_words(identity),
            symbol: identity.symbol().into(),
            series: identity.series().map(String::from),
            underlying: found.underlying,
            isin: found.isin,
            name: terms.name,
            token: terms.token,
            expiry: identity.expiry(),
            strike: strike.map(text),
            side: side.map(|side| match side {
                Side::Call => "Call",
                Side::Put => "Put",
            }),
            lot_size: terms.lot_size,
            multiplier: text(terms.multiplier),
            tick_size: terms.tick_size.map(text),
            close: closing.close.map(text),
            settlement: closing.settlement.map(text),
            open_interest: closing.open_interest,
        }
    }
}

pub async fn find(State(web): Web, Asked(search): Asked<Search>) -> Answer<Contracts> {
    let segments = one_or_all(&search.segment)?;
    let found = search_for(&mut *web.database.acquire().await?, search.day, &segments, &search.words).await?;
    Ok(Json(found))
}

/// The segments that a page asks for: the one with this code, or without a code all of them.
pub fn one_or_all(code: &str) -> Result<Vec<Segment>, Problem> {
    match code {
        "" => Ok(Segment::ALL.to_vec()),
        code => Ok(vec![super::segment(code)?]),
    }
}

pub async fn search_for(
    db: &mut PgConnection,
    day: Date,
    segments: &[Segment],
    words: &str,
) -> Result<Contracts, Problem> {
    let calendar = reference::calendar(db).await?;
    let wanted = ContractSearch::read(words);
    let Found { total, contracts } =
        reference::find_contracts(db, &calendar, day, segments, &wanted, SHOWN_AT_MOST).await?;
    Ok(Contracts { found: total, contracts: contracts.into_iter().map(ContractFields::from).collect() })
}
