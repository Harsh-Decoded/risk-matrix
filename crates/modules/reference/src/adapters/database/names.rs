//! Names for screens that show codes and numbers.

use std::collections::HashMap;

use kernel::Segment;
use sqlx::PgConnection;

use super::codes;
use super::contracts::ContractRow;

/// Code and name of each of these clients that the list has, by code.
pub async fn client_names(db: &mut PgConnection, codes: &[String]) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT code, name FROM reference.client WHERE code = ANY ($1) ORDER BY code")
        .bind(codes)
        .fetch_all(db)
        .await
}

/// Code and name of every client, by code.
pub async fn all_client_names(db: &mut PgConnection) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT code, name FROM reference.client ORDER BY code").fetch_all(db).await
}

/// Code and name of every broker account, by code.
pub async fn broker_account_names(db: &mut PgConnection) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT code, name FROM reference.broker_account ORDER BY code").fetch_all(db).await
}

/// Symbols by permanent number.
pub async fn underlying_names(db: &mut PgConnection, ids: &[i64]) -> Result<HashMap<i64, String>, sqlx::Error> {
    let rows: Vec<(i64, String)> = sqlx::query_as("SELECT id, symbol FROM reference.underlying WHERE id = ANY ($1)")
        .bind(ids)
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().collect())
}

/// How a contract is shown, whether it is still traded or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractName {
    pub segment: Segment,
    pub underlying: String,
    pub contract: String,
}

/// By permanent number.
pub async fn contract_names(db: &mut PgConnection, ids: &[i64]) -> Result<HashMap<i64, ContractName>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        contract: ContractRow,
        segment: String,
        underlying: String,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT c.id, c.kind::text, c.underlying_id, c.symbol, c.series, c.expiry::text, c.strike, c.side::text,
                c.segment::text, u.symbol AS underlying
         FROM reference.contract c JOIN reference.underlying u ON u.id = c.underlying_id WHERE c.id = ANY ($1)",
    )
    .bind(ids)
    .fetch_all(db)
    .await?;
    let name = |mut row: Row| {
        let (id, contract) = (row.contract.id, row.contract.identity()?.to_string());
        Ok((id, ContractName { segment: codes::segment(&row.segment)?, underlying: row.underlying, contract }))
    };
    rows.into_iter().map(name).collect()
}
