//! What companies do with their shares.

use jiff::civil::Date;
use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::{StoreError, to_date};
use crate::domain::company_action::CompanyAction;

/// An action with the share it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionOf {
    pub underlying: i64,
    pub action: CompanyAction,
}

/// Puts this list in the place of what is known of the time it covers, and says how many of its actions matter.
pub async fn store_company_actions(db: &mut PgConnection, list: &[CompanyAction]) -> Result<usize, StoreError> {
    let dates = || list.iter().map(|a| a.ex_date);
    let (Some(first), Some(last)) = (dates().min(), dates().max()) else { return Ok(0) };
    sqlx::query("DELETE FROM reference.company_action WHERE ex_date BETWEEN $1::date AND $2::date")
        .bind(first.to_string())
        .bind(last.to_string())
        .execute(&mut *db)
        .await?;
    let all: Vec<&CompanyAction> = list.iter().filter(|a| a.meaning().matters()).collect();
    sqlx::query(
        "INSERT INTO reference.company_action (ex_date, symbol, purpose, face_value)
         SELECT * FROM unnest($1::text[]::date[], $2::text[], $3::text[], $4::numeric[])",
    )
    .bind(all.iter().map(|a| a.ex_date.to_string()).collect::<Vec<_>>())
    .bind(all.iter().map(|a| a.symbol.as_str()).collect::<Vec<_>>())
    .bind(all.iter().map(|a| a.purpose.as_str()).collect::<Vec<_>>())
    .bind(all.iter().map(|a| a.face_value).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(all.len())
}

/// Actions with an ex-date after `after` and up to `until`, the earlier first. One for a share that no contract file
/// has named is not among them.
pub async fn company_actions(db: &mut PgConnection, after: Date, until: Date) -> Result<Vec<ActionOf>, sqlx::Error> {
    let rows: Vec<(i64, String, String, String, Option<Decimal>)> = sqlx::query_as(
        "WITH share AS (
             -- a bond has the symbol of its company, and two shares can have had one symbol, one after the other
             SELECT DISTINCT ON (c.symbol) c.symbol, c.underlying_id
             FROM reference.contract_version v JOIN reference.contract c ON c.id = v.contract_id
             WHERE v.segment = 'NSECM' AND v.first_day <= $2::date AND (v.last_day IS NULL OR v.last_day >= $1::date)
             ORDER BY c.symbol, array_position(ARRAY['EQ', 'BE', 'BZ', 'SM', 'ST'], c.series) NULLS LAST,
                      v.first_day DESC, c.id
         )
         SELECT coalesce(s.underlying_id, c.underlying_id), a.ex_date::text, a.symbol, a.purpose, a.face_value
         FROM reference.company_action a
         LEFT JOIN share s ON s.symbol = a.symbol
         LEFT JOIN reference.former_symbol f ON f.segment = 'NSECM' AND f.symbol = a.symbol
         LEFT JOIN reference.contract c ON c.id = f.contract_id
         WHERE a.ex_date > $1::date AND a.ex_date <= $2::date AND coalesce(s.underlying_id, c.underlying_id) IS NOT NULL
         ORDER BY a.ex_date, a.symbol, a.purpose",
    )
    .bind(after.to_string())
    .bind(until.to_string())
    .fetch_all(db)
    .await?;
    let read = |(underlying, ex_date, symbol, purpose, face_value): (_, String, _, _, _)| {
        let action = CompanyAction { ex_date: to_date(&ex_date)?, symbol, purpose, face_value };
        Ok(ActionOf { underlying, action })
    };
    rows.into_iter().map(read).collect()
}

/// The last ex-date that any list has named.
pub async fn company_actions_reach(db: &mut PgConnection) -> Result<Option<Date>, sqlx::Error> {
    let last: Option<String> =
        sqlx::query_scalar("SELECT max(ex_date)::text FROM reference.company_action").fetch_one(db).await?;
    last.as_deref().map(to_date).transpose()
}
