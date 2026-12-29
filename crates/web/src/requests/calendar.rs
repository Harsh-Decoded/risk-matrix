//! The days on which the exchanges are closed.

use axum::Json;
use axum::extract::State;
use jiff::civil::Date;
use reference::Closure;
use serde::Serialize;

use super::{Answer, Web};

#[derive(Serialize)]
pub struct Calendar {
    /// By day and segment. A year in which a segment has none has no list yet.
    pub holidays: Vec<Holiday>,
}

#[derive(Serialize)]
pub struct Holiday {
    pub date: Date,
    pub segment: &'static str,
    pub occasion: String,
    /// `full`, or the only session of the day that is left out: `morning` or `evening`.
    pub closure: &'static str,
}

impl From<reference::Holiday> for Holiday {
    fn from(h: reference::Holiday) -> Self {
        let closure = match h.closure {
            Closure::Full => "full",
            Closure::Morning => "morning",
            Closure::Evening => "evening",
        };
        Self { date: h.date, segment: h.segment.code(), occasion: h.occasion, closure }
    }
}

pub async fn holidays(State(web): Web) -> Answer<Calendar> {
    let calendar = reference::calendar(&mut *web.database.acquire().await?).await?;
    Ok(Json(Calendar { holidays: calendar.holidays().into_iter().map(Holiday::from).collect() }))
}
