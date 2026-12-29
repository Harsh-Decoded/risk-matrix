//! What every client gained and needed, day by day, over all segments.

use axum::Json;
use axum::extract::State;
use jiff::civil::Date;
use reports::Short;
use rust_decimal::Decimal;
use serde::Serialize;

use super::results::{AskedDays, DayResult, WhichResults, asked_days, days_of, text, whose};
use super::{Answer, Asked, Web};
use crate::guard::Asker;
use crate::problem::Problem;

/// Every client on every day of a year would keep the database busy for many seconds.
const DAYS_FOR_ALL: i32 = 31;
const DAYS_FOR_A_FEW: i32 = 366;
const A_FEW: usize = 10;

#[derive(Serialize)]
pub struct ClientHistory {
    /// The days that were looked at. Empty while no day is closed.
    pub first: Option<Date>,
    pub last: Option<Date>,
    /// The first day that was ever closed, when the sums would reach further back. They have nothing from before it.
    pub since: Option<Date>,
    /// The trading days among them, in order.
    pub days: Vec<DayResult>,
    /// By day and client.
    pub lines: Vec<HistoryLine>,
}

/// A day of a client who held something or needed a margin. Amounts are in rupees, as texts.
#[derive(Serialize)]
pub struct HistoryLine {
    pub day: Date,
    pub client: String,
    /// Empty when the day was not closed.
    pub results: Option<HistoryResults>,
    /// The highest margin of the day. Empty when there was none.
    pub peak: Option<HighestMargin>,
    /// Empty when nobody has entered them.
    pub funds: Option<String>,
    /// Whether they are those of an earlier day, because the day has no list of its own.
    pub funds_are_old: bool,
    /// What the funds did not cover at a moment at which the clearing corporations look. Empty when it is not known, and
    /// when nobody looked.
    pub not_covered: Option<String>,
    /// No segment in which the client held something traded, so the day is in none of the counts.
    pub nobody_looked: bool,
    /// Trading days in a row that were short of funds, up to this one.
    pub short_in_a_row: u32,
    pub short_in_month: u32,
    /// Days of the month of which nobody knows. They are in neither count.
    pub unknown_in_month: u32,
}

#[derive(Serialize)]
pub struct HistoryResults {
    pub mtm: String,
    /// Of the day's own trades alone.
    pub trades_mtm: String,
    /// Since the first of the month.
    pub month_mtm: String,
    /// Since the 1st of April.
    pub year_mtm: String,
    /// Otherwise a segment is not closed, or a price, a trade or an opening position is missing.
    pub is_complete: bool,
    pub month_is_complete: bool,
    pub year_is_complete: bool,
}

#[derive(Serialize)]
pub struct HighestMargin {
    pub margin: String,
    /// Otherwise something was missing, and the margin was higher.
    pub is_complete: bool,
}

impl From<reports::HistoryLine> for HistoryLine {
    fn from(of: reports::HistoryLine) -> Self {
        Self {
            day: of.day,
            client: of.client,
            results: of.results.map(HistoryResults::from),
            peak: of.peak.map(|p| HighestMargin { margin: text(p.margin), is_complete: p.is_complete }),
            funds: of.funds.map(text),
            not_covered: match of.short {
                Short::No => Some(text(Decimal::ZERO)),
                Short::By(amount) => Some(text(amount)),
                Short::Unknown | Short::NotLookedAt => None,
            },
            nobody_looked: of.short == Short::NotLookedAt,
            funds_are_old: of.funds_are_old,
            short_in_a_row: of.short_days.in_a_row,
            short_in_month: of.short_days.in_month,
            unknown_in_month: of.short_days.unknown_in_month,
        }
    }
}

impl From<reports::Results> for HistoryResults {
    fn from(of: reports::Results) -> Self {
        Self {
            mtm: text(of.day),
            trades_mtm: text(of.trades),
            month_mtm: text(of.month),
            year_mtm: text(of.year),
            is_complete: of.day_is_complete,
            month_is_complete: of.month_is_complete,
            year_is_complete: of.year_is_complete,
        }
    }
}

pub async fn history(State(web): Web, asker: Asker, Asked(which): Asked<WhichResults>) -> Answer<ClientHistory> {
    let mut db = web.database.acquire().await?;
    let calendar = reference::calendar(&mut db).await?;
    let Some(AskedDays { first, last, kept }) = asked_days(&mut db, &calendar, &which).await? else {
        return Ok(Json(ClientHistory { first: None, last: None, since: None, days: Vec::new(), lines: Vec::new() }));
    };
    let clients = whose(&asker.person, which.client);
    let is_few = clients.as_ref().is_some_and(|clients| clients.len() <= A_FEW);
    if (kept.1 - kept.0).get_days() >= if is_few { DAYS_FOR_A_FEW } else { DAYS_FOR_ALL } {
        return Err(Problem::unusable(format!(
            "These are too many days. Choose at most {DAYS_FOR_ALL} days for all clients, or {DAYS_FOR_A_FEW} for one."
        )));
    }
    // all of the picked days are still to come
    let is_too_early = kept.0 > kept.1;
    let history = match is_too_early {
        true => reports::History::default(),
        false => reports::history(&mut db, kept, clients.as_deref()).await?,
    };
    let closed = positions::day_totals(&mut db, kept, clients.as_deref()).await?;
    Ok(Json(ClientHistory {
        first: Some(first),
        last: Some(last),
        since: history.since.filter(|since| *since > reports::year_of(first)),
        days: days_of(&calendar, kept, &closed),
        lines: history.lines.into_iter().map(HistoryLine::from).collect(),
    }))
}
