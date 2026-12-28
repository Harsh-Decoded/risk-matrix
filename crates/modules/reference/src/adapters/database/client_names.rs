//! Names of clients, for screens that show codes.

use sqlx::PgConnection;

/// Code and name of each of these clients that the list has.
pub async fn client_names(db: &mut PgConnection, codes: &[String]) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT code, name FROM reference.client WHERE code = ANY ($1)").bind(codes).fetch_all(db).await
}
