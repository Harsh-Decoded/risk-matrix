//! Reads the finished day for the calculations.

use std::collections::HashMap;

use jiff::civil::Date;
use kernel::Segment;
use rust_decimal::Decimal;
use sqlx::{Connection, PgConnection};

use super::adjusted::in_terms_of;
use super::clients::{read_accounts, read_clients};
use super::codes::{self, Code};
use super::contracts::{ContractRow, read_underlyings};
use super::other_names::read_other_names;
use super::{days, to_date};
use crate::domain::closing::ClosingPrices;
use crate::domain::contract::Terms;
use crate::domain::snapshot::{Contract, DayState, SegmentDay, Snapshot};

/// The columns of a `Row`.
macro_rules! columns {
    () => {
        "c.id, c.kind::text, c.underlying_id, c.symbol, c.series, c.expiry::text, c.strike, c.side::text,
         v.token, v.name, v.lot_size, v.multiplier, v.tick_size, v.units, v.asset_code,
         p.trade_date::text AS closed_on, p.close, p.previous_close, p.settlement, p.underlying_price,
         p.open_interest"
    };
}

pub(super) use columns;

#[derive(sqlx::FromRow)]
pub(super) struct Row {
    #[sqlx(flatten)]
    contract: ContractRow,
    token: i64,
    name: Option<String>,
    lot_size: i64,
    multiplier: Decimal,
    tick_size: Option<Decimal>,
    units: Decimal,
    asset_code: Option<String>,
    closed_on: Option<String>,
    close: Option<Decimal>,
    previous_close: Option<Decimal>,
    settlement: Option<Decimal>,
    underlying_price: Option<Decimal>,
    open_interest: Option<i64>,
}

/// A contract, and the day of its closing prices.
pub(super) struct Closed {
    pub contract: Contract,
    pub on: Option<Date>,
}

impl Row {
    pub fn read(mut self) -> Result<Closed, sqlx::Error> {
        let on = self.closed_on.as_deref().map(to_date).transpose()?;
        let contract = Contract {
            id: self.contract.id,
            underlying_id: self.contract.underlying_id,
            identity: self.contract.identity()?,
            terms: Terms {
                token: self.token,
                name: self.name,
                lot_size: self.lot_size,
                multiplier: self.multiplier,
                tick_size: self.tick_size,
                units: self.units,
                asset_code: self.asset_code,
            },
            closing: on.is_some().then_some(ClosingPrices {
                close: self.close,
                previous_close: self.previous_close,
                settlement: self.settlement,
                underlying: self.underlying_price,
                open_interest: self.open_interest,
            }),
        };
        Ok(Closed { contract, on })
    }

    pub fn contract(self) -> Result<Contract, sqlx::Error> {
        Ok(self.read()?.contract)
    }
}

/// The latest loaded day of each segment, up to `today`. All of it is read at one moment, so a load that ends
/// meanwhile cannot mix two days.
pub async fn read_snapshot(db: &mut PgConnection, today: Date) -> Result<Snapshot, sqlx::Error> {
    let mut tx = db.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY").execute(&mut *tx).await?;
    let version = days::data_version(&mut tx).await?;
    let calendar = days::calendar(&mut tx).await?;
    let latest: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT DISTINCT ON (segment) segment::text, date::text, state::text FROM reference.trading_day
         WHERE state IN ('ready', 'ready_with_gaps') AND date <= $1::date ORDER BY segment, date DESC",
    )
    .bind(today.to_string())
    .fetch_all(&mut *tx)
    .await?;
    let mut segments = HashMap::new();
    for (segment, date, state) in latest {
        let (segment, date, state) = (codes::segment(&segment)?, to_date(&date)?, DayState::from_code(&state)?);
        let closes_of = calendar.previous_trading_day(segment, date);
        segments
            .insert(segment, SegmentDay::new(date, state, read_contracts(&mut tx, segment, date, closes_of).await?));
    }
    let underlyings = read_underlyings(&mut tx).await?.into_iter().collect();
    let clients = read_clients(&mut tx).await?;
    let broker_accounts = read_accounts(&mut tx).await?;
    let other_names = read_other_names(&mut tx).await?;
    tx.commit().await?;
    Ok(Snapshot { version, calendar, days: segments, underlyings, clients, broker_accounts, other_names })
}

async fn read_contracts(
    db: &mut PgConnection,
    segment: Segment,
    date: Date,
    closes_of: Date,
) -> Result<Vec<Contract>, sqlx::Error> {
    // the files of shares have only those that somebody traded, and the others keep their last close
    let of_shares = concat!(
        "SELECT ",
        columns!(),
        " FROM reference.contract_version v
          JOIN reference.contract c ON c.id = v.contract_id
          LEFT JOIN LATERAL (SELECT * FROM reference.daily_close d
                             WHERE d.contract_id = c.id AND d.trade_date BETWEEN $3::date - 30 AND $3::date
                             ORDER BY d.trade_date DESC LIMIT 1) p ON true
          WHERE v.segment = $1::reference.segment AND v.first_day <= $2::date
                AND (v.last_day IS NULL OR v.last_day >= $2::date)"
    );
    let of_derivatives = concat!(
        "SELECT ",
        columns!(),
        " FROM reference.contract_version v
          JOIN reference.contract c ON c.id = v.contract_id
          LEFT JOIN reference.daily_close p ON p.contract_id = c.id AND p.trade_date = $3::date
          WHERE v.segment = $1::reference.segment AND v.first_day <= $2::date
                AND (v.last_day IS NULL OR v.last_day >= $2::date)"
    );
    let has_shares = matches!(segment, Segment::NseCash | Segment::BseCash);
    let rows: Vec<Row> = sqlx::query_as(if has_shares { of_shares } else { of_derivatives })
        .bind(segment.code())
        .bind(date.to_string())
        .bind(closes_of.to_string())
        .fetch_all(&mut *db)
        .await?;
    let mut closed = rows.into_iter().map(Row::read).collect::<Result<Vec<_>, _>>()?;
    in_terms_of(db, segment, date, closes_of, closed.iter_mut()).await?;
    Ok(closed.into_iter().map(|c| c.contract).collect())
}

/// The contracts that expired from `since` to the day before `day`, each with the closing prices of its last day.
pub async fn read_expired(
    db: &mut PgConnection,
    since: Date,
    day: Date,
    other_names: HashMap<(Segment, String), String>,
) -> Result<Snapshot, sqlx::Error> {
    let mut days = HashMap::new();
    for segment in Segment::ALL {
        let rows: Vec<Row> = sqlx::query_as(concat!(
            "SELECT DISTINCT ON (c.id) ",
            columns!(),
            " FROM reference.contract c
              JOIN reference.contract_version v ON v.contract_id = c.id
              LEFT JOIN reference.daily_close p ON p.contract_id = c.id AND p.trade_date = c.expiry
              WHERE c.segment = $1::reference.segment AND c.expiry >= $2::date AND c.expiry < $3::date
              ORDER BY c.id, v.first_day DESC"
        ))
        .bind(segment.code())
        .bind(since.to_string())
        .bind(day.to_string())
        .fetch_all(&mut *db)
        .await?;
        let contracts = rows.into_iter().map(Row::contract).collect::<Result<_, _>>()?;
        days.insert(segment, SegmentDay::new(day, DayState::Closed, contracts));
    }
    Ok(Snapshot { days, other_names, ..Snapshot::default() })
}
