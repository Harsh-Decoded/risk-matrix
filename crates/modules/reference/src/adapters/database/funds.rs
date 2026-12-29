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
    raise_version(db).await?;
    let unknown = sqlx::query_scalar(
        "SELECT n.code FROM unnest($1::text[]) n (code)
         WHERE NOT EXISTS (SELECT FROM reference.client c WHERE c.code = n.code) ORDER BY n.code",
    )
    .bind(&codes)
    .fetch_all(db)
    .await?;
    Ok(unknown)
}

/// What the broker adds for the client on this day, in place of the ad hoc amount of the list. `None` goes back to the
/// list. False when there is no such client.
pub async fn set_ad_hoc_funds(
    db: &mut PgConnection,
    day: Date,
    client: &str,
    amount: Option<Decimal>,
) -> Result<bool, sqlx::Error> {
    let id: Option<i64> = sqlx::query_scalar("SELECT id FROM reference.client WHERE code = $1")
        .bind(client)
        .fetch_optional(&mut *db)
        .await?;
    let Some(id) = id else { return Ok(false) };
    let change = match amount {
        None => sqlx::query("DELETE FROM reference.ad_hoc_funds WHERE trading_day = $1::date AND client_id = $2"),
        Some(_) => sqlx::query(
            "INSERT INTO reference.ad_hoc_funds (trading_day, client_id, amount) VALUES ($1::date, $2, $3)
             ON CONFLICT (trading_day, client_id) DO UPDATE SET amount = excluded.amount, updated_at = now()",
        ),
    };
    let change = change.bind(day.to_string()).bind(id);
    let change = if amount.is_some() { change.bind(amount) } else { change };
    change.execute(&mut *db).await?;
    raise_version(db).await?;
    Ok(true)
}

/// The amounts that were set by hand for a day, by client.
pub async fn read_ad_hoc_funds(db: &mut PgConnection, day: Date) -> Result<Vec<(String, Decimal)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT c.code, a.amount FROM reference.ad_hoc_funds a JOIN reference.client c ON c.id = a.client_id
         WHERE a.trading_day = $1::date",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await
}

/// The same as `set_ad_hoc_funds`, if the amount is still what somebody saw. False when it is not, or when there is no
/// such client.
pub async fn change_ad_hoc_funds(
    db: &mut PgConnection,
    day: Date,
    client: &str,
    was: Option<Decimal>,
    now: Option<Decimal>,
) -> Result<bool, sqlx::Error> {
    // until this one is through, another change waits here
    raise_version(db).await?;
    let amounts = read_ad_hoc_funds(db, day).await?;
    let found = amounts.into_iter().find(|(code, _)| code == client).map(|(_, amount)| amount);
    Ok(found == was && set_ad_hoc_funds(db, day, client, now).await?)
}

async fn raise_version(db: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE reference.funds_version SET version = version + 1, updated_at = now()").execute(db).await?;
    Ok(())
}

/// Rises with every change of the funds.
pub async fn funds_version(db: &mut PgConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT version FROM reference.funds_version").fetch_one(db).await
}

/// The latest list up to `day`, with what was added by hand on that day.
pub async fn read_funds(db: &mut PgConnection, day: Date) -> Result<Funds, sqlx::Error> {
    let of: Option<String> =
        sqlx::query_scalar("SELECT max(trading_day)::text FROM reference.client_funds WHERE trading_day <= $1::date")
            .bind(day.to_string())
            .fetch_one(&mut *db)
            .await?;
    let rows: Vec<(String, Decimal, Decimal)> = sqlx::query_as(
        "SELECT c.code, coalesce(f.ledger, 0), coalesce(a.amount, f.ad_hoc)
         FROM (SELECT client_id, ledger, ad_hoc FROM reference.client_funds WHERE trading_day = $2::date) f
         FULL JOIN (SELECT client_id, amount FROM reference.ad_hoc_funds WHERE trading_day = $1::date) a USING (client_id)
         JOIN reference.client c ON c.id = client_id",
    )
    .bind(day.to_string())
    .bind(&of)
    .fetch_all(db)
    .await?;
    let by_client: HashMap<_, _> =
        rows.into_iter().map(|(code, ledger, ad_hoc)| (code, ClientFunds { ledger, ad_hoc })).collect();
    Ok(Funds { of: of.as_deref().map(to_date).transpose()?, by_client })
}
