//! Whoever changes a day holds this lock, so a person and the program never do it at the same time.

use sqlx::PgConnection;

/// The number only has to differ from other locks of ours.
const LOCK: i64 = 1;

/// Says whether it is ours now.
pub async fn take(db: &mut PgConnection) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT pg_try_advisory_lock($1)").bind(LOCK).fetch_one(db).await
}

pub async fn give_back(db: &mut PgConnection) {
    // a connection that is lost has given the lock back by itself
    let _ = sqlx::query("SELECT pg_advisory_unlock($1)").bind(LOCK).execute(db).await;
}
