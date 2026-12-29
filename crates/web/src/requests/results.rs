//! What was gained on the days that are over.

use access::Right;
use axum::Json;
use axum::extract::State;
use jiff::civil::Date;
use kernel::Segment;
use positions::DayTotal;
use reference::Calendar;
use serde::Serialize;

use super::{Answer, Web, newest_day};
use crate::guard::Asker;

#[derive(Serialize)]
pub struct MonthResults {
    /// The trading days of the present month before the present day, in order.
    pub days: Vec<DayResult>,
}

#[derive(Serialize)]
pub struct DayResult {
    pub day: Date,
    /// The MTM of the day in rupees as text, of all clients that the person sees. Empty when no segment is closed.
    pub mtm: Option<String>,
    /// Codes of the segments that traded and are not closed.
    pub missing: Vec<&'static str>,
    /// Otherwise a price, a trade or an opening position is missing.
    pub is_complete: bool,
}

/// A line for every day on which a segment traded, whether it is closed or not. `closed` is in order.
pub fn days_of(calendar: &Calendar, (first, last): (Date, Date), closed: &[DayTotal]) -> Vec<DayResult> {
    let traded = |day| Segment::ALL.into_iter().filter(move |s| calendar.closed(*s, day).is_none());
    first
        .series(jiff::Span::new().days(1))
        .take_while(|day| *day <= last)
        .filter(|day| traded(*day).next().is_some())
        .map(|day| {
            let total = closed.iter().find(|total| total.day == day);
            let has = |segment: &Segment| total.is_some_and(|total| total.segments.contains(segment));
            DayResult {
                day,
                mtm: total.map(|total| total.mtm.normalize().to_string()),
                missing: traded(day).filter(|s| !has(s)).map(Segment::code).collect(),
                is_complete: total.is_some_and(|total| total.is_complete),
            }
        })
        .collect()
}

pub async fn month(State(web): Web, asker: Asker) -> Answer<MonthResults> {
    let mut db = web.database.acquire().await?;
    let Some(present) = newest_day(&mut db).await? else { return Ok(Json(MonthResults { days: Vec::new() })) };
    let days = (present.first_of_month(), present.yesterday().unwrap_or(present));
    let own = (!asker.person.may(Right::SeeAllClients)).then_some(&asker.person.clients[..]);
    let closed = positions::day_totals(&mut db, days, own).await?;
    let calendar = reference::calendar(&mut db).await?;
    Ok(Json(MonthResults { days: days_of(&calendar, days, &closed) }))
}
