//! Futures and options that a company action turned into others.

use std::collections::{BTreeMap, HashMap};

use jiff::civil::Date;
use kernel::Segment;
use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::company_actions::{ActionOf, company_actions};
use super::contracts::ContractRow;
use super::days::tell_later;
use super::snapshot::{Row, columns};
use super::{StoreError, to_date};
use crate::domain::contract_changes::ContractChanges;
use crate::domain::overnight::{Change, Listed, overnight};
use crate::domain::snapshot::{DayState, SegmentDay, Snapshot};

/// What happened to the contracts on one share over a night.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overnight {
    /// The symbol the contracts had before.
    pub symbol: String,
    /// `None` when the strikes do not say clearly what happened.
    pub changes: Option<Vec<Change>>,
    /// Whether the list of company actions names anything for the share on this day but a dividend.
    pub is_on_the_list: bool,
}

/// What a comparison of two days has found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangesStored {
    /// The shares with changes, by symbol.
    pub shares: Vec<Overnight>,
    /// Whether it is not what was stored before.
    pub is_new: bool,
}

/// Compares the contracts of `date` with those of the trading day before, and stores what became of them. Doing it again
/// changes nothing as long as the contracts and the company actions are the same.
pub async fn store_contract_changes(
    db: &mut PgConnection,
    segment: Segment,
    date: Date,
) -> Result<ChangesStored, StoreError> {
    let shares = compared(db, segment, date).await?;
    let mut changes: Vec<&Change> = shares.iter().flat_map(|s| s.changes.iter().flatten()).collect();
    changes.sort_by_key(|c| c.contract);
    let before = of_segment(db, segment, date).await?;
    let is_new = !before.iter().eq(changes.iter().copied());
    if is_new {
        delete_changes(db, segment, date).await?;
        store(db, date, &changes).await?;
        tell_later(db).await?;
    }
    Ok(ChangesStored { shares, is_new })
}

async fn compared(db: &mut PgConnection, segment: Segment, date: Date) -> Result<Vec<Overnight>, StoreError> {
    let before: Option<String> = sqlx::query_scalar(
        "SELECT max(date)::text FROM reference.trading_day
         WHERE segment = $1::reference.segment AND state IN ('ready', 'ready_with_gaps') AND date < $2::date",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .fetch_one(&mut *db)
    .await?;
    let Some(before) = before.as_deref().map(to_date).transpose()? else { return Ok(Vec::new()) };
    let mut actions: HashMap<i64, Vec<ActionOf>> = HashMap::new();
    for action in company_actions(db, before, date).await? {
        actions.entry(action.underlying).or_default().push(action);
    }
    // An action takes contracts out of the file. Only a dividend of whole steps can leave every strike in it.
    let pays = |all: &Vec<ActionOf>| all.iter().any(|a| !a.action.meaning().dividend.is_zero());
    let paying: Vec<i64> = actions.iter().filter(|(_, all)| pays(all)).map(|(share, _)| *share).collect();
    let shares: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT c.underlying_id
         FROM reference.contract_version v
         JOIN reference.contract c ON c.id = v.contract_id
         JOIN reference.underlying u ON u.id = c.underlying_id AND u.kind = 'share'
         WHERE v.segment = $1::reference.segment AND v.last_day >= $2::date AND v.last_day < $3::date
               AND c.expiry >= $3::date
               AND NOT EXISTS (SELECT FROM reference.contract_version n
                               WHERE n.contract_id = c.id AND n.first_day = $3::date)
         UNION SELECT unnest($4::bigint[])",
    )
    .bind(segment.code())
    .bind(before.to_string())
    .bind(date.to_string())
    .bind(paying)
    .fetch_all(&mut *db)
    .await?;
    if shares.is_empty() {
        return Ok(Vec::new());
    }
    let mut old = listed(db, segment, before, date, &shares).await?;
    let mut new = listed(db, segment, date, date, &shares).await?;
    let mut out = Vec::new();
    for share in shares {
        let (old, new) = (old.remove(&share).unwrap_or_default(), new.remove(&share).unwrap_or_default());
        let meanings: Vec<_> = actions.get(&share).into_iter().flatten().map(|a| a.action.meaning()).collect();
        let changes = overnight(&old, &new, meanings.iter().map(|m| m.dividend).sum());
        if changes.as_ref().is_some_and(Vec::is_empty) {
            continue;
        }
        let symbol = old.first().map(|c| c.identity.symbol().to_string()).unwrap_or_default();
        out.push(Overnight { symbol, changes, is_on_the_list: meanings.iter().any(|m| m.changes_share()) });
    }
    out.sort_by(|a, b| a.symbol.cmp(&b.symbol));
    Ok(out)
}

pub(super) async fn delete_changes(db: &mut PgConnection, segment: Segment, date: Date) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM reference.contract_change x USING reference.contract c
         WHERE x.date = $2::date AND c.id = x.contract_id AND c.segment = $1::reference.segment",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .execute(db)
    .await?;
    Ok(())
}

/// What is stored for a day, by contract.
async fn of_segment(db: &mut PgConnection, segment: Segment, date: Date) -> Result<Vec<Change>, sqlx::Error> {
    let rows: Vec<ChangeRow> = sqlx::query_as(
        "SELECT x.date::text, x.contract_id, x.became_id, x.lot_before, x.lot_after, x.lowered
         FROM reference.contract_change x JOIN reference.contract c ON c.id = x.contract_id
         WHERE x.date = $2::date AND c.segment = $1::reference.segment ORDER BY x.contract_id",
    )
    .bind(segment.code())
    .bind(date.to_string())
    .fetch_all(db)
    .await?;
    rows.into_iter().map(|row| Ok(dated(row)?.1)).collect()
}

/// The futures and options on `shares` in the file of `day` that have not expired by `until`.
async fn listed(
    db: &mut PgConnection,
    segment: Segment,
    day: Date,
    until: Date,
    shares: &[i64],
) -> Result<BTreeMap<i64, Vec<Listed>>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct WithLot {
        #[sqlx(flatten)]
        contract: ContractRow,
        lot_size: i64,
    }
    let rows: Vec<WithLot> = sqlx::query_as(
        "SELECT c.id, c.kind::text, c.underlying_id, c.symbol, c.series, c.expiry::text, c.strike, c.side::text,
                v.lot_size
         FROM reference.contract c
         JOIN reference.contract_version v ON v.contract_id = c.id
         WHERE c.underlying_id = ANY($4) AND c.segment = $1::reference.segment AND c.expiry >= $3::date
               AND v.first_day <= $2::date AND (v.last_day IS NULL OR v.last_day >= $2::date)
         ORDER BY c.id",
    )
    .bind(segment.code())
    .bind(day.to_string())
    .bind(until.to_string())
    .bind(shares)
    .fetch_all(db)
    .await?;
    let mut out: BTreeMap<i64, Vec<Listed>> = BTreeMap::new();
    for mut row in rows {
        let contract = Listed { id: row.contract.id, identity: row.contract.identity()?, lot: row.lot_size };
        out.entry(row.contract.underlying_id).or_default().push(contract);
    }
    Ok(out)
}

async fn store(db: &mut PgConnection, date: Date, changes: &[&Change]) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO reference.contract_change (date, contract_id, became_id, lot_before, lot_after, lowered)
         SELECT $1::date, n.* FROM unnest($2::bigint[], $3::bigint[], $4::bigint[], $5::bigint[], $6::numeric[]) n",
    )
    .bind(date.to_string())
    .bind(changes.iter().map(|c| c.contract).collect::<Vec<_>>())
    .bind(changes.iter().map(|c| c.became).collect::<Vec<_>>())
    .bind(changes.iter().map(|c| c.lot_before).collect::<Vec<_>>())
    .bind(changes.iter().map(|c| c.lot_after).collect::<Vec<_>>())
    .bind(changes.iter().map(|c| c.lowered).collect::<Vec<Decimal>>())
    .execute(db)
    .await?;
    Ok(())
}

/// Contracts under the names that they had before a company action, and what they are now.
#[derive(Debug, Default)]
pub struct Changed {
    /// In the terms of their last day.
    pub formerly: Snapshot,
    pub changes: ContractChanges,
}

/// Everything that changed up to `day` and has not expired before it.
pub async fn read_changed(
    db: &mut PgConnection,
    day: Date,
    other_names: HashMap<(Segment, String), String>,
) -> Result<Changed, sqlx::Error> {
    let changes = contract_changes(db, day).await?;
    let mut days = HashMap::new();
    for segment in [Segment::NseFo, Segment::BseFo] {
        let rows: Vec<Row> = sqlx::query_as(concat!(
            "SELECT DISTINCT ON (c.id) ",
            columns!(),
            " FROM reference.contract_change x
              JOIN reference.contract c ON c.id = x.contract_id
              JOIN reference.contract_version v ON v.contract_id = c.id AND v.first_day < x.date
              LEFT JOIN reference.daily_close p ON false
              WHERE c.segment = $1::reference.segment AND x.date <= $2::date AND c.expiry >= $2::date
              ORDER BY c.id, x.date DESC, v.first_day DESC"
        ))
        .bind(segment.code())
        .bind(day.to_string())
        .fetch_all(&mut *db)
        .await?;
        let contracts = rows.into_iter().map(Row::contract).collect::<Result<_, _>>()?;
        days.insert(segment, SegmentDay::new(day, DayState::Closed, contracts));
    }
    Ok(Changed { formerly: Snapshot { days, other_names, ..Snapshot::default() }, changes })
}

/// The changes up to `day` of all contracts that have not expired before it.
pub async fn contract_changes(db: &mut PgConnection, day: Date) -> Result<ContractChanges, sqlx::Error> {
    let rows: Vec<ChangeRow> = sqlx::query_as(
        "SELECT x.date::text, x.contract_id, x.became_id, x.lot_before, x.lot_after,
                -- the price of an option stays when its strike falls
                CASE c.kind WHEN 'future' THEN x.lowered ELSE 0 END
         FROM reference.contract_change x JOIN reference.contract c ON c.id = x.contract_id
         WHERE x.date <= $1::date AND c.expiry >= $1::date",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    rows.into_iter().map(dated).collect()
}

/// What became of contracts over the nights before the days from `first` to `last`, for a person to look at.
pub async fn changed_overnight(
    db: &mut PgConnection,
    (first, last): (Date, Date),
) -> Result<Vec<(Date, Change)>, sqlx::Error> {
    let rows: Vec<ChangeRow> = sqlx::query_as(
        "SELECT x.date::text, x.contract_id, x.became_id, x.lot_before, x.lot_after, x.lowered
         FROM reference.contract_change x JOIN reference.contract c ON c.id = x.contract_id
         WHERE x.date BETWEEN $1::date AND $2::date
         ORDER BY x.date, c.segment, c.symbol, c.expiry, c.strike NULLS FIRST, c.side, c.id",
    )
    .bind(first.to_string())
    .bind(last.to_string())
    .fetch_all(db)
    .await?;
    rows.into_iter().map(dated).collect()
}

type ChangeRow = (String, i64, i64, i64, i64, Decimal);

fn dated((date, contract, became, lot_before, lot_after, lowered): ChangeRow) -> Result<(Date, Change), sqlx::Error> {
    Ok((to_date(&date)?, Change { contract, became, lot_before, lot_after, lowered }))
}
