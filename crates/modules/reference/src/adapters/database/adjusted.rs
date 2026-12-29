//! Closing prices of the day before in the terms of the day: after a split a share is worth less and nobody lost money.

use std::collections::{HashMap, HashSet};

use jiff::civil::Date;
use jiff::{Span, ToSpan};
use kernel::Segment;
use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::company_actions::company_actions;
use super::snapshot::Closed;
use crate::domain::closing::ClosingPrices;
use crate::domain::overnight::Change;

/// How old the last closing price of a share that nobody trades may be, in days. The queries for them have it too.
const OLDEST_CLOSE: i32 = 30;

/// `closes_of` is the trading day before `day`.
pub(super) async fn in_terms_of<'c>(
    db: &mut PgConnection,
    segment: Segment,
    day: Date,
    closes_of: Date,
    contracts: impl Iterator<Item = &'c mut Closed>,
) -> Result<(), sqlx::Error> {
    match segment {
        Segment::NseCash | Segment::BseCash => shares(db, day, closes_of, contracts).await,
        _ => futures_and_options(db, segment, day, closes_of, contracts).await,
    }
}

async fn shares<'c>(
    db: &mut PgConnection,
    day: Date,
    closes_of: Date,
    contracts: impl Iterator<Item = &'c mut Closed>,
) -> Result<(), sqlx::Error> {
    let oldest: Span = OLDEST_CLOSE.days();
    let mut actions: HashMap<i64, Vec<_>> = HashMap::new();
    for of in company_actions(db, closes_of.saturating_sub(oldest), day).await? {
        let meaning = of.action.meaning();
        if meaning.changes_share() {
            actions.entry(of.underlying).or_default().push((of.action.ex_date, meaning));
        }
    }
    for closed in contracts {
        for (ex_date, meaning) in actions.get(&closed.contract.underlying_id).into_iter().flatten() {
            if closed.on.is_some_and(|on| on < *ex_date) {
                let closing = closed.contract.closing.take();
                closed.contract.closing = closing.map(|c| c.changed(|price| meaning.price(price)));
            }
        }
    }
    Ok(())
}

async fn futures_and_options<'c>(
    db: &mut PgConnection,
    segment: Segment,
    day: Date,
    closes_of: Date,
    contracts: impl Iterator<Item = &'c mut Closed>,
) -> Result<(), sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        contract_id: i64,
        became_id: i64,
        lot_before: i64,
        lot_after: i64,
        lowered: Decimal,
        has_closed: bool,
        close: Option<Decimal>,
        previous_close: Option<Decimal>,
        settlement: Option<Decimal>,
        underlying_price: Option<Decimal>,
        open_interest: Option<i64>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT x.contract_id, x.became_id, x.lot_before, x.lot_after, x.lowered, p.contract_id IS NOT NULL AS has_closed,
                p.close, p.previous_close, p.settlement, p.underlying_price, p.open_interest
         FROM reference.contract_change x
         JOIN reference.contract c ON c.id = x.contract_id
         LEFT JOIN reference.daily_close p ON p.contract_id = x.contract_id AND p.trade_date = $3::date
         WHERE c.segment = $1::reference.segment AND x.date > $3::date AND x.date <= $2::date",
    )
    .bind(segment.code())
    .bind(day.to_string())
    .bind(closes_of.to_string())
    .fetch_all(db)
    .await?;
    let gone: HashSet<i64> = rows.iter().map(|r| r.contract_id).collect();
    let came: HashMap<i64, Row> = rows.into_iter().map(|r| (r.became_id, r)).collect();
    for Closed { contract, .. } in contracts {
        let Some(row) = came.get(&contract.id) else {
            if gone.contains(&contract.id) {
                // it is another option under the same strike, and nobody knows what it would have closed at
                contract.closing = None;
            }
            continue;
        };
        let change = Change {
            contract: row.contract_id,
            became: row.became_id,
            lot_before: row.lot_before,
            lot_after: row.lot_after,
            lowered: row.lowered,
        };
        let closing = ClosingPrices {
            close: row.close,
            previous_close: row.previous_close,
            settlement: row.settlement,
            underlying: row.underlying_price,
            open_interest: row.open_interest,
        };
        contract.closing = row.has_closed.then(|| change.closing(&contract.identity, &closing));
    }
    Ok(())
}
