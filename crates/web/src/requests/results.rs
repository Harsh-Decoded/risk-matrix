//! What was gained on the days that are over.

use access::{Person, Right};
use axum::Json;
use axum::extract::State;
use jiff::ToSpan;
use jiff::civil::Date;
use kernel::Segment;
use positions::{ClientDay, ClosedPosition, DayTotal};
use reference::{Calendar, ContractName, contract_names};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

use super::{Answer, Asked, Web, newest_day};
use crate::guard::Asker;
use crate::problem::Problem;

/// More of them would take the browser many seconds.
const RESULTS_AT_MOST: i64 = 100_000;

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
    let closed = positions::day_totals(&mut db, days, whose(&asker.person, None).as_deref()).await?;
    let calendar = reference::calendar(&mut db).await?;
    Ok(Json(MonthResults { days: days_of(&calendar, days, &closed) }))
}

/// The clients whose results a person gets. `None` is everybody.
pub(super) fn whose(person: &Person, picked: Option<String>) -> Option<Vec<String>> {
    match picked {
        Some(client) => Some(if person.may_see(&client) { vec![client] } else { Vec::new() }),
        None => (!person.may(Right::SeeAllClients)).then(|| person.clients.clone()),
    }
}

#[derive(Deserialize)]
pub struct WhichResults {
    /// Without them, the month of the newest day that is over, until that day.
    first: Option<Date>,
    last: Option<Date>,
    /// Without it, all that the person sees.
    pub client: Option<String>,
}

pub(super) struct AskedDays {
    pub first: Date,
    pub last: Date,
    /// Those of them of which something is kept: nobody counted before the first closed day.
    pub kept: (Date, Date),
}

/// `None` while no day is closed.
pub(super) async fn asked_days(
    db: &mut PgConnection,
    calendar: &Calendar,
    which: &WhichResults,
) -> Result<Option<AskedDays>, Problem> {
    let known = positions::oldest_closed(db).await?.zip(positions::newest_closed(db).await?);
    let Some((oldest, newest)) = known else { return Ok(None) };
    let over = newest_over(calendar, newest, newest_day(db).await?);
    let last = which.last.unwrap_or(over);
    let first = which.first.unwrap_or_else(|| last.first_of_month());
    if first > last {
        return Err(Problem::unusable("The first day is after the last one."));
    }
    Ok(Some(AskedDays { first, last, kept: (first.max(oldest), last.min(over)) }))
}

/// The newest trading day that is over. A day that nobody closed is over too as soon as a later one is loaded, and has to
/// show that it is missing.
fn newest_over(calendar: &Calendar, newest_closed: Date, present: Option<Date>) -> Date {
    let is_trading = |day: &Date| Segment::ALL.into_iter().any(|segment| calendar.closed(segment, *day).is_none());
    let before = present.and_then(|day| day.yesterday().ok()).unwrap_or(newest_closed);
    before.series((-1).days()).take_while(|day| *day > newest_closed).find(is_trading).unwrap_or(newest_closed)
}

#[derive(Serialize)]
pub struct DayHistory {
    /// The days that were looked at. Empty while no day is closed.
    pub first: Option<Date>,
    pub last: Option<Date>,
    /// The trading days among them, in order.
    pub days: Vec<DayResult>,
    /// By day, client and segment.
    pub results: Vec<ClientResult>,
}

/// What a client gained on a day in one segment. Amounts are in rupees, as texts.
#[derive(Serialize)]
pub struct ClientResult {
    pub day: Date,
    pub client: String,
    pub segment: &'static str,
    pub mtm: String,
    /// Of the day's own trades alone.
    pub trades_mtm: String,
    /// Since the start of the month.
    pub month_mtm: String,
    /// Otherwise a price, a trade or an opening position is missing.
    pub is_complete: bool,
}

impl From<ClientDay> for ClientResult {
    fn from(of: ClientDay) -> Self {
        let gains = of.result.gains;
        Self {
            day: of.day,
            client: of.result.client,
            segment: of.segment.code(),
            mtm: text(gains.day),
            trades_mtm: text(gains.trades),
            month_mtm: text(gains.month),
            is_complete: of.result.is_complete,
        }
    }
}

pub(super) fn text(amount: Decimal) -> String {
    amount.normalize().to_string()
}

pub async fn history(State(web): Web, asker: Asker, Asked(which): Asked<WhichResults>) -> Answer<DayHistory> {
    let mut db = web.database.acquire().await?;
    let calendar = reference::calendar(&mut db).await?;
    let Some(AskedDays { first, last, kept }) = asked_days(&mut db, &calendar, &which).await? else {
        return Ok(Json(DayHistory { first: None, last: None, days: Vec::new(), results: Vec::new() }));
    };
    let clients = whose(&asker.person, which.client);
    let count = positions::count_client_days(&mut db, kept, clients.as_deref()).await?;
    if count > RESULTS_AT_MOST {
        return Err(Problem::unusable("These days have too many results to show. Choose fewer days or one client."));
    }
    let results = positions::client_days(&mut db, kept, clients.as_deref()).await?;
    let closed = positions::day_totals(&mut db, kept, clients.as_deref()).await?;
    Ok(Json(DayHistory {
        first: Some(first),
        last: Some(last),
        days: days_of(&calendar, kept, &closed),
        results: results.into_iter().map(ClientResult::from).collect(),
    }))
}

#[derive(Deserialize)]
pub struct WhichHeld {
    /// Without it, the newest closed one.
    day: Option<Date>,
    client: Option<String>,
}

#[derive(Serialize)]
pub struct HeldAtClose {
    /// Empty while no day is closed.
    pub day: Option<Date>,
    /// Empty when nothing traded on the day.
    pub result: Option<DayResult>,
    /// By client and contract.
    pub positions: Vec<HeldPosition>,
}

/// One contract of a client at the end of a day. Prices are in the currency of the contract, amounts in rupees.
#[derive(Serialize)]
pub struct HeldPosition {
    pub client: String,
    pub segment: &'static str,
    pub contract_id: i64,
    /// Empty when nobody knows the contract any more.
    pub contract: Option<String>,
    pub underlying: Option<String>,
    /// From the day before.
    pub carried: i64,
    pub bought: i64,
    pub sold: i64,
    /// At the end. Below zero when sold.
    pub quantity: i64,
    pub price: Option<String>,
    /// Empty when a price or the rate of a currency was missing.
    pub mtm: Option<String>,
    pub trades_mtm: Option<String>,
    pub month_mtm: Option<String>,
}

impl HeldPosition {
    pub fn new(segment: Segment, of: ClosedPosition, name: Option<&ContractName>) -> Self {
        Self {
            client: of.client,
            segment: segment.code(),
            contract_id: of.contract,
            contract: name.map(|n| n.identity.to_string()),
            underlying: name.map(|n| n.underlying.clone()),
            carried: of.quantity - of.bought + of.sold,
            bought: of.bought,
            sold: of.sold,
            quantity: of.quantity,
            price: of.price.map(text),
            mtm: of.gains.map(|g| text(g.day)),
            trades_mtm: of.gains.map(|g| text(g.trades)),
            month_mtm: of.gains.map(|g| text(g.month)),
        }
    }
}

pub async fn held(State(web): Web, asker: Asker, Asked(which): Asked<WhichHeld>) -> Answer<HeldAtClose> {
    let mut db = web.database.acquire().await?;
    let day = match which.day {
        Some(day) => Some(day),
        None => positions::newest_closed(&mut db).await?,
    };
    let Some(day) = day else { return Ok(Json(HeldAtClose { day: None, result: None, positions: Vec::new() })) };
    let clients = whose(&asker.person, which.client);
    let closed = positions::day_totals(&mut db, (day, day), clients.as_deref()).await?;
    let calendar = reference::calendar(&mut db).await?;
    let held = positions::closed_positions(&mut db, day, clients.as_deref()).await?;
    let names = contract_names(&mut db, &held.iter().map(|(_, p)| p.contract).collect::<Vec<_>>()).await?;
    let line = |(segment, p): (Segment, ClosedPosition)| {
        let name = names.get(&p.contract);
        HeldPosition::new(segment, p, name)
    };
    Ok(Json(HeldAtClose {
        day: Some(day),
        result: days_of(&calendar, (day, day), &closed).pop(),
        positions: held.into_iter().map(line).collect(),
    }))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn e2_a_trading_day_that_nobody_closed_is_over_as_soon_as_a_later_one_is_loaded() {
        let calendar = Calendar::default();
        let (friday, monday, tuesday) = (date(2026, 12, 4), date(2026, 12, 7), date(2026, 12, 8));
        assert_eq!(newest_over(&calendar, friday, Some(monday)), friday, "nothing trades on a weekend");
        assert_eq!(newest_over(&calendar, friday, Some(tuesday)), monday);
        assert_eq!(newest_over(&calendar, tuesday, Some(tuesday)), tuesday, "closed in the evening");
        assert_eq!(newest_over(&calendar, friday, None), friday);
    }
}
