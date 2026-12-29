//! What opened a day, how the broker's file differs from our own count, and what became of the contracts that ended.

use std::collections::HashMap;

use access::{Action, Entry};
use axum::Json;
use axum::extract::State;
use day_cycle::Wish;
use jiff::ToSpan;
use jiff::civil::Date;
use kernel::Segment;
use positions::{Becomes, Before, Compared, Difference, OpenedBy, Settled, Settlement};
use reference::{ContractName, contract_names, in_words};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

use super::day_load::{WhichDay, days_to_pick};
use super::{Answer, Asked, DONE, Done, Sent, Web};
use crate::guard::Asker;
use crate::problem::Problem;

/// Closed days that can be picked, counted in days of the calendar: about three months.
const CLOSED_DAYS: i64 = 90;

#[derive(Serialize)]
pub struct OpeningCheck {
    pub day: Date,
    /// `broker` or `own`. Empty while nothing has opened the day.
    pub opened_by: Option<&'static str>,
    /// The broker's file is not there, and everything of the day before is closed.
    pub can_open_from_own: bool,
    /// The trading day before, of every segment that is closed.
    pub closed: Vec<SegmentDay>,
    /// Of every segment that is not. What was held in it is not known, so it is not compared.
    pub not_closed: Vec<SegmentDay>,
    /// Lines of the broker's file for which nobody knows the client or the contract. They are not compared.
    pub left_out: usize,
    /// How many positions were compared. Empty when one side is not there.
    pub compared: Option<usize>,
    pub differences: Vec<OpeningDifference>,
}

#[derive(Serialize)]
pub struct SegmentDay {
    pub segment: &'static str,
    pub day: Date,
}

/// One position that is not the same on both sides. Costs are texts, in the currency of the contract.
#[derive(Serialize)]
pub struct OpeningDifference {
    pub client: String,
    pub contract_id: i64,
    /// Empty when nobody knows the contract any more.
    pub contract: Option<String>,
    pub segment: Option<&'static str>,
    pub kind: &'static str,
    pub ours: i64,
    pub brokers: i64,
    pub our_cost: String,
    pub brokers_cost: String,
}

fn segment_days(of: &[(Segment, Date)]) -> Vec<SegmentDay> {
    of.iter().map(|(segment, day)| SegmentDay { segment: segment.code(), day: *day }).collect()
}

pub fn opener_code(of: OpenedBy) -> &'static str {
    match of {
        OpenedBy::Broker => "broker",
        OpenedBy::Own => "own",
    }
}

pub fn difference_code(of: Difference) -> &'static str {
    match of {
        Difference::OnlyOurs => "only_ours",
        Difference::OnlyBroker => "only_brokers",
        Difference::Quantity => "quantity",
        Difference::Cost => "cost",
    }
}

impl OpeningDifference {
    pub fn new(of: Compared, name: Option<&ContractName>) -> Self {
        Self {
            client: of.client,
            contract_id: of.contract,
            contract: name.map(|n| n.identity.to_string()),
            segment: name.map(|n| n.segment.code()),
            kind: difference_code(of.difference),
            ours: of.ours.quantity,
            brokers: of.broker.quantity,
            our_cost: of.ours.cost.normalize().to_string(),
            brokers_cost: of.broker.cost.normalize().to_string(),
        }
    }
}

const fn may_open_from_own(opened_by: Option<OpenedBy>, before: &Before) -> bool {
    !matches!(opened_by, Some(OpenedBy::Broker)) && before.open.is_empty() && !before.closed.is_empty()
}

pub async fn check(State(web): Web, Asked(which): Asked<WhichDay>) -> Answer<OpeningCheck> {
    let mut db = web.database.acquire().await?;
    let picks = days_to_pick(&mut db, which.day).await?;
    let day = picks.day;
    let calendar = reference::calendar(&mut db).await?;
    let before = positions::before(&mut db, &calendar, day).await?;
    let opened_by = positions::opened_by(&mut db, day).await?;
    let seen = match opened_by {
        Some(OpenedBy::Broker) => positions::compare_opening(&mut db, day, &before).await?,
        // our own count does not check itself
        Some(OpenedBy::Own) | None => None,
    };
    let compared = seen.as_ref().map(|s| s.compared);
    let found = seen.map(|s| s.differences).unwrap_or_default();
    let names = contract_names(&mut db, &found.iter().map(|d| d.contract).collect::<Vec<_>>()).await?;
    Ok(Json(OpeningCheck {
        day,
        opened_by: opened_by.map(opener_code),
        can_open_from_own: picks.can_load && may_open_from_own(opened_by, &before),
        closed: segment_days(&before.closed),
        not_closed: segment_days(&before.open),
        left_out: positions::opening_left_out(&mut db, day).await?.len(),
        compared,
        differences: found
            .into_iter()
            .map(|d| (names.get(&d.contract), d))
            .map(|(n, d)| OpeningDifference::new(d, n))
            .collect(),
    }))
}

#[derive(Deserialize)]
pub struct OpenFromOwn {
    day: Date,
}

pub async fn open_from_own(State(web): Web, asker: Asker, Sent(wanted): Sent<OpenFromOwn>) -> Answer<Done> {
    let mut tx = web.database.begin().await?;
    let picks = days_to_pick(&mut tx, Some(wanted.day)).await?;
    let calendar = reference::calendar(&mut tx).await?;
    let before = positions::before(&mut tx, &calendar, wanted.day).await?;
    if !picks.can_load || !may_open_from_own(positions::opened_by(&mut tx, wanted.day).await?, &before) {
        return Err(Problem::unusable(
            "Our own positions can open today or the next trading day, when the broker's file is not there and every \
             segment of the day before is closed.",
        ));
    }
    day_cycle::ask(&mut tx, wanted.day, Wish::OpenFromOwn).await?;
    access::record(&mut tx, &asker.doer, Entry::new(Action::OwnOpeningAsked, in_words(wanted.day))).await?;
    tx.commit().await?;
    Ok(DONE)
}

#[derive(Serialize)]
pub struct Endings {
    /// Days of which a segment is closed, the newest first.
    pub days: Vec<Date>,
    /// Empty when no day is closed yet.
    pub day: Option<Date>,
    /// Segments that traded on the day and are not closed, so nobody knows yet what ended in them.
    pub not_closed: Vec<&'static str>,
    pub lines: Vec<EndingLine>,
}

/// A position whose contract ended.
#[derive(Serialize)]
pub struct EndingLine {
    pub client: String,
    pub segment: &'static str,
    pub contract_id: i64,
    pub contract: Option<String>,
    pub quantity: i64,
    /// `money`, `nothing`, `delivery` or `unknown`.
    pub becomes: &'static str,
    /// What is delivered, and how much of it. Below zero when the client gives it.
    pub delivered: Option<String>,
    pub delivered_quantity: Option<i64>,
    /// The final price, or that of the delivery.
    pub price: Option<String>,
    /// Why nobody knows it.
    pub why: Option<&'static str>,
}

impl EndingLine {
    pub fn new(of: Settlement, names: &HashMap<i64, ContractName>) -> Self {
        let name = |id: i64| names.get(&id).map(|n| n.identity.to_string());
        let mut out = Self {
            client: of.client,
            segment: of.segment.code(),
            contract_id: of.contract,
            contract: name(of.contract),
            quantity: of.quantity,
            becomes: "nothing",
            delivered: None,
            delivered_quantity: None,
            price: None,
            why: None,
        };
        match of.becomes {
            Becomes::Nothing => {}
            Becomes::Cash(price) => (out.becomes, out.price) = ("money", Some(price.normalize().to_string())),
            Becomes::Delivery { contract, quantity, price } => {
                (out.becomes, out.price) = ("delivery", Some(price.normalize().to_string()));
                (out.delivered, out.delivered_quantity) = (name(contract), Some(quantity));
            }
            Becomes::Unknown(why) => (out.becomes, out.why) = ("unknown", Some(why)),
        }
        out
    }
}

async fn closed_days(db: &mut PgConnection) -> Result<Vec<Date>, sqlx::Error> {
    let Some(newest) = positions::newest_closed(db).await? else { return Ok(Vec::new()) };
    let oldest = newest.saturating_sub(CLOSED_DAYS.days());
    let totals = positions::day_totals(db, (oldest, newest), Some(&[])).await?;
    Ok(totals.into_iter().rev().map(|t| t.day).collect())
}

pub async fn endings(State(web): Web, Asked(which): Asked<WhichDay>) -> Answer<Endings> {
    let mut db = web.database.acquire().await?;
    let days = closed_days(&mut db).await?;
    let day = which.day.or(days.first().copied());
    let Settled { all, open } = match day {
        Some(day) => positions::settlements(&mut db, day).await?,
        None => Settled::default(),
    };
    let ids = all.iter().flat_map(|s| match s.becomes {
        Becomes::Delivery { contract, .. } => vec![s.contract, contract],
        _ => vec![s.contract],
    });
    let names = contract_names(&mut db, &ids.collect::<Vec<_>>()).await?;
    let not_closed = open.into_iter().map(Segment::code).collect();
    Ok(Json(Endings { days, day, not_closed, lines: all.into_iter().map(|s| EndingLine::new(s, &names)).collect() }))
}
