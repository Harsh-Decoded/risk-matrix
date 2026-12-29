//! What everybody holds in the options of an index, and the limits that the desk sets below those of the exchanges.

use access::{Action, Entry};
use axum::Json;
use axum::extract::State;
use limits::{INDEX_FIGURES, IndexLimitLine};
use rpc::live::{IndexPosition, IndexUsage};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::{Map, Value};

use super::entered::{self, Change, Fields, Lines, field_of, scope_fields, text};
use super::holders::{self, Holder};
use super::{Answer, DONE, Done, Sent, Web};
use crate::guard::Asker;

#[derive(Serialize)]
pub struct IndexOptions {
    /// Otherwise nobody has looked at the positions of the day yet.
    pub is_known: bool,
    pub positions: Vec<Position>,
}

/// What somebody has in the options of one index. Money is in rupees.
#[derive(Serialize)]
pub struct Position {
    #[serde(flatten)]
    pub holder: Holder,
    pub index: String,
    /// Of the index. Empty until it has a value today, and then nothing is known of the limits either.
    pub price: Option<Decimal>,
    /// Calls bought and puts sold, in futures.
    pub long: f64,
    /// Calls sold and puts bought, in futures. Not below zero.
    pub short: f64,
    /// Our own deltas count, because the exchange has no volatility for the index.
    pub is_estimate: bool,
    pub net_use: Option<Use>,
    pub long_use: Option<Use>,
    pub short_use: Option<Use>,
}

/// How much of a limit it uses.
#[derive(Clone, Serialize)]
pub struct Use {
    pub value: Decimal,
    /// At any moment of the day.
    pub limit: Decimal,
    /// Without the options that end today.
    pub value_at_the_end: Decimal,
    pub limit_at_the_end: Decimal,
    /// `warning` or `breach`.
    pub severity: Option<String>,
}

impl From<IndexUsage> for Use {
    fn from(of: IndexUsage) -> Self {
        Self {
            value: holders::rupees(of.value),
            limit: holders::rupees(of.limit),
            value_at_the_end: holders::rupees(of.value_at_the_end),
            limit_at_the_end: holders::rupees(of.limit_at_the_end),
            severity: Some(of.severity).filter(|s| !s.is_empty()),
        }
    }
}

impl Position {
    pub fn new(of: IndexPosition, holder: Holder) -> Self {
        let side = |code: &str| of.sides.iter().find(|s| s.side == code).cloned().map(Use::from);
        Self {
            holder,
            price: of.price.map(|p| Decimal::new(p, 4).normalize()),
            long: of.long,
            short: of.short,
            is_estimate: of.is_estimate,
            net_use: side("net"),
            long_use: side("long"),
            short_use: side("short"),
            index: of.symbol,
        }
    }
}

pub async fn positions(State(web): Web, asker: Asker) -> Answer<IndexOptions> {
    let mut now = web.live.index_options();
    now.all.retain(|p| asker.person.may_see(&p.who));
    let names = holders::Names::of(&mut *web.database.acquire().await?, now.all.iter().map(|p| &*p.who)).await?;
    let position = |p: IndexPosition| {
        let holder = names.holder(p.who.clone());
        Position::new(p, holder)
    };
    Ok(Json(IndexOptions { is_known: now.known, positions: now.all.into_iter().map(position).collect() }))
}

pub fn fields(line: &IndexLimitLine) -> Fields {
    let crores = IndexLimitLine::FIELDS.into_iter().zip(line.crores.map(|c| c.map(text)));
    entered::fields(scope_fields(&line.scope).into_iter().chain([("index", line.index.clone())]).chain(crores))
}

pub async fn limits(State(web): Web) -> Answer<Lines> {
    let mut db = web.database.acquire().await?;
    Ok(Json(Lines { lines: limits::read_index_limits(&mut db).await?.iter().map(fields).collect() }))
}

pub async fn change_limits(State(web): Web, asker: Asker, Sent(change): Sent<Change>) -> Answer<Done> {
    let change = change.read(|fields| IndexLimitLine::read(field_of(fields)))?;
    let action = if change.now.is_some() { Action::IndexLimitsSet } else { Action::IndexLimitsRemoved };
    let whom = whom(change.line());
    let entry = Entry {
        before: change.was.as_ref().map(for_the_record),
        after: change.now.as_ref().map(for_the_record),
        ..Entry::new(action, whom.clone())
    };
    let mut tx = web.database.begin().await?;
    let outcome = limits::change_index_limits(&mut tx, change.was.as_ref(), change.now.as_ref()).await?;
    entered::done(outcome, || format!("There is a line for {whom} already. Change that one."))?;
    access::record(&mut tx, &asker.doer, entry).await?;
    tx.commit().await?;
    Ok(DONE)
}

/// `C001, NIFTY`
fn whom(line: &IndexLimitLine) -> String {
    format!("{}, {}", entered::whom(&line.scope), line.index.as_deref().unwrap_or("every index"))
}

fn for_the_record(line: &IndexLimitLine) -> Value {
    let amount =
        |(name, crore): (&str, Option<Decimal>)| Some((name.to_string(), format!("₹{} crore", text(crore?)).into()));
    let mut out: Map<String, Value> =
        INDEX_FIGURES.iter().map(|f| f.name).zip(line.crores).filter_map(amount).collect();
    out.insert("For".into(), whom(line).into());
    out.into()
}
