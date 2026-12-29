//! Names of clients, for screens that show codes.

use sqlx::PgConnection;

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
