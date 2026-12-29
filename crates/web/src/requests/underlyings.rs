//! Everything that has futures or options now, for the lists that people pick from.

use axum::Json;
use axum::extract::State;
use kernel::Segment;
use reference::{TradedUnderlying, UnderlyingKind};
use serde::Serialize;

use super::{Answer, Web, newest_day};

#[derive(Serialize)]
pub struct Underlyings {
    /// By symbol.
    pub underlyings: Vec<Underlying>,
}

#[derive(Serialize)]
pub struct Underlying {
    pub symbol: String,
    /// `index`, `share`, `commodity` or `currency`.
    pub kind: &'static str,
    pub segments: Vec<&'static str>,
}

impl From<TradedUnderlying> for Underlying {
    fn from(of: TradedUnderlying) -> Self {
        let kind = match of.kind {
            UnderlyingKind::Index => "index",
            UnderlyingKind::Share => "share",
            UnderlyingKind::Commodity => "commodity",
            UnderlyingKind::Currency => "currency",
        };
        Self { symbol: of.symbol, kind, segments: of.segments.into_iter().map(Segment::code).collect() }
    }
}

pub async fn list(State(web): Web) -> Answer<Underlyings> {
    let mut db = web.database.acquire().await?;
    let Some(day) = newest_day(&mut db).await? else { return Ok(Json(Underlyings { underlyings: Vec::new() })) };
    let traded = reference::traded_underlyings(&mut db, day).await?;
    Ok(Json(Underlyings { underlyings: traded.into_iter().map(Underlying::from).collect() }))
}
