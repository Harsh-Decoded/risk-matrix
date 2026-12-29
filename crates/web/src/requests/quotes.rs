//! The prices of any contracts, whether somebody holds them or not.

use axum::Json;
use axum::extract::State;
use jiff::Timestamp;
use rpc::prices::{Greeks, ListedQuote};
use serde::{Deserialize, Serialize};

use super::{Answer, Asked, Web};
use crate::problem::Problem;

/// More than a list to watch may have.
const ASKED_AT_MOST: usize = 200;

#[derive(Deserialize)]
pub struct Which {
    /// Permanent numbers with commas between them.
    contracts: String,
}

#[derive(Serialize)]
pub struct Quotes {
    /// Without the contracts that the present day does not have.
    pub quotes: Vec<QuoteLine>,
}

/// Prices are decimals as text.
#[derive(Serialize)]
pub struct QuoteLine {
    pub contract: i64,
    pub last: Option<String>,
    /// Otherwise the last price is of an earlier day.
    pub traded_today: bool,
    pub traded_at: Option<Timestamp>,
    /// What the trading day before ended at.
    pub previous: Option<String>,
    /// Today's, once the exchange has announced it.
    pub official_close: Option<String>,
    pub underlying: Option<String>,
    /// Only of options.
    pub greeks: Option<UnitGreeks>,
    /// Why an option has none.
    pub no_greeks: Option<String>,
}

/// Of one unit.
#[derive(Serialize)]
pub struct UnitGreeks {
    /// 0.12 is 12% a year.
    pub volatility: f64,
    pub volatility_from: String,
    /// Otherwise measured against its price at yesterday's close.
    pub underlying_traded_today: bool,
    pub delta: f64,
    pub gamma: f64,
    pub theta: f64,
    pub vega: f64,
    /// A decimal as text.
    pub theoretical: String,
}

impl From<Greeks> for UnitGreeks {
    fn from(of: Greeks) -> Self {
        Self {
            volatility: of.volatility,
            volatility_from: of.volatility_from,
            underlying_traded_today: of.underlying_traded_today,
            delta: of.delta,
            gamma: of.gamma,
            theta: of.theta,
            vega: of.vega,
            theoretical: of.theoretical,
        }
    }
}

impl From<ListedQuote> for QuoteLine {
    fn from(of: ListedQuote) -> Self {
        let quote = of.quote.unwrap_or_default();
        Self {
            contract: of.contract,
            last: quote.last,
            traded_today: quote.traded_today,
            traded_at: of.traded_at.and_then(|at| Timestamp::from_millisecond(at).ok()),
            previous: of.previous,
            official_close: quote.official_close,
            underlying: of.underlying,
            greeks: quote.greeks.map(UnitGreeks::from),
            no_greeks: quote.no_greeks,
        }
    }
}

pub async fn list(State(web): Web, Asked(which): Asked<Which>) -> Answer<Quotes> {
    let ids = which.contracts.split(',').filter(|id| !id.is_empty()).map(str::parse::<i64>);
    let ids: Vec<i64> = ids.collect::<Result<_, _>>().map_err(|_| Problem::not_there("This contract"))?;
    if ids.len() > ASKED_AT_MOST {
        return Err(Problem::unusable("These are too many contracts at once."));
    }
    let quotes = rpc::prices::list_quotes(web.core.clone(), ids).await?;
    Ok(Json(Quotes { quotes: quotes.into_iter().map(QuoteLine::from).collect() }))
}
