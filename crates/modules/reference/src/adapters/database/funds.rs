//! What clients have with the broker, for each day.

use std::collections::HashMap;

use jiff::civil::Date;
use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::{StoreError, to_date};
use crate::domain::funds::{ClientFunds, Funds, FundsLine};

/// Puts this list in the place of the one that the day had. Says for which codes there is no client.
pub async fn store_funds(db: &mut PgConnection, day: Date, lines: &[FundsLine]) -> Result<Vec<String>, StoreError> {
    sqlx::query("DELETE FROM reference.client_funds WHERE trading_day = $1::date")
        .bind(day.to_string())
        .execute(&mut *db)
        .await?;
    let codes: Vec<&str> = lines.iter().map(|l| l.client.as_str()).collect();
    sqlx::query(
        "INSERT INTO reference.client_funds (trading_day, client_id, ledger, ad_hoc)
         SELECT $1::date, c.id, n.ledger, n.ad_hoc FROM unnest($2::text[], $3::numeric[], $4::numeric[])
              n (code, ledger, ad_hoc)
         JOIN reference.client c ON c.code = n.code",
    )
    .bind(day.to_string())
    .bind(&codes)
    .bind(lines.iter().map(|l| l.funds.ledger).collect::<Vec<_>>())
    .bind(lines.iter().map(|l| l.funds.ad_hoc).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;
    let unknown = sqlx::query_scalar(
        "SELECT n.code FROM unnest($1::text[]) n (code)
         WHERE NOT EXISTS (SELECT FROM reference.client c WHERE c.code = n.code) ORDER BY n.code",
    )
    .bind(&codes)
    .fetch_all(db)
    .await?;
    Ok(unknown)
}

/// The latest list up to `day`.
pub(super) async fn read_funds(db: &mut PgConnection, day: Date) -> Result<Funds, sqlx::Error> {
    let rows: Vec<(String, String, Decimal, Decimal)> = sqlx::query_as(
        "SELECT f.trading_day::text, c.code, f.ledger, f.ad_hoc
         FROM reference.client_funds f JOIN reference.client c ON c.id = f.client_id
         WHERE f.trading_day = (SELECT max(trading_day) FROM reference.client_funds WHERE trading_day <= $1::date)",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    let of = rows.first().map(|(day, ..)| to_date(day)).transpose()?;
    let by_client: HashMap<_, _> =
        rows.into_iter().map(|(_, code, ledger, ad_hoc)| (code, ClientFunds { ledger, ad_hoc })).collect();
    Ok(Funds { of, by_client })
}
