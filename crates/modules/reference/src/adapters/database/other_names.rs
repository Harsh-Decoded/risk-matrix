//! What others call a symbol of the exchange.

use std::collections::HashMap;

use kernel::Segment;
use sqlx::PgConnection;

use super::{StoreError, codes};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherName {
    pub segment: Segment,
    pub name: String,
    pub symbol: String,
}

/// Puts this list in the place of the earlier one.
pub async fn store_other_names(db: &mut PgConnection, names: &[OtherName]) -> Result<(), StoreError> {
    sqlx::query("DELETE FROM reference.other_name").execute(&mut *db).await?;
    sqlx::query(
        "INSERT INTO reference.other_name (segment, name, symbol)
         SELECT * FROM unnest($1::text[]::reference.segment[], $2::text[], $3::text[])",
    )
    .bind(names.iter().map(|n| n.segment.code()).collect::<Vec<_>>())
    .bind(names.iter().map(|n| n.name.as_str()).collect::<Vec<_>>())
    .bind(names.iter().map(|n| n.symbol.as_str()).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}

/// Also the symbols that shares had before. What the desk has entered for a name counts more.
pub(super) async fn read_other_names(db: &mut PgConnection) -> Result<HashMap<(Segment, String), String>, sqlx::Error> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT segment::text, name, symbol FROM reference.other_name
         UNION ALL
         SELECT f.segment::text, f.symbol, c.symbol
         FROM reference.former_symbol f JOIN reference.contract c ON c.id = f.contract_id
         WHERE NOT EXISTS (SELECT FROM reference.other_name o WHERE o.segment = f.segment AND o.name = f.symbol)",
    )
    .fetch_all(db)
    .await?;
    rows.into_iter().map(|(segment, name, symbol)| Ok(((codes::segment(&segment)?, name), symbol))).collect()
}
