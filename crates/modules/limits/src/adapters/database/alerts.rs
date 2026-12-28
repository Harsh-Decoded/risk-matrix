//! The alerts and who has seen them.

use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use sqlx::PgConnection;

use super::unexpected;
use crate::domain::alert::{About, Acknowledgement, Alert, Reason, Severity, StoredAlert, Subject};

/// Stores alerts of a day as they stand now, whether they are there already or not.
pub async fn store_alerts(db: &mut PgConnection, day: Date, alerts: &[Alert]) -> Result<(), sqlx::Error> {
    let time = |t: Option<Timestamp>| t.map(|t| t.to_string());
    sqlx::query(
        "INSERT INTO limits.alert (trading_day, number, reason, who, about, severity, message, raised_at, breached_at,
                                   ended_at)
         SELECT $1::date, n.* FROM unnest($2::bigint[], $3::text[], $4::text[], $5::text[],
                $6::text[]::limits.severity[], $7::text[], $8::text[]::timestamptz[], $9::text[]::timestamptz[],
                $10::text[]::timestamptz[]) n
         ON CONFLICT (number) DO UPDATE
         SET severity = excluded.severity, message = excluded.message, breached_at = excluded.breached_at,
             ended_at = excluded.ended_at, updated_at = now()",
    )
    .bind(day.to_string())
    .bind(alerts.iter().map(|a| a.number).collect::<Vec<_>>())
    .bind(alerts.iter().map(|a| a.subject.reason.code()).collect::<Vec<_>>())
    .bind(alerts.iter().map(|a| a.subject.who.to_string()).collect::<Vec<_>>())
    .bind(alerts.iter().map(|a| a.subject.about.to_string()).collect::<Vec<_>>())
    .bind(alerts.iter().map(|a| a.severity.code()).collect::<Vec<_>>())
    .bind(alerts.iter().map(|a| a.message.as_str()).collect::<Vec<_>>())
    .bind(alerts.iter().map(|a| a.raised_at.to_string()).collect::<Vec<_>>())
    .bind(alerts.iter().map(|a| time(a.breached_at)).collect::<Vec<_>>())
    .bind(alerts.iter().map(|a| time(a.ended_at)).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}

/// Ends what an earlier day has left open.
pub async fn end_alerts_before(db: &mut PgConnection, day: Date, at: Timestamp) -> Result<u64, sqlx::Error> {
    let done = sqlx::query(
        "UPDATE limits.alert SET ended_at = $2::timestamptz, updated_at = now()
         WHERE ended_at IS NULL AND trading_day < $1::date",
    )
    .bind(day.to_string())
    .bind(at.to_string())
    .execute(db)
    .await?;
    Ok(done.rows_affected())
}

/// The highest number that an alert has, of any day.
pub async fn last_alert_number(db: &mut PgConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT coalesce(max(number), 0) FROM limits.alert").fetch_one(db).await
}

/// Notes that a user has seen the alert. False when there is no such alert.
pub async fn acknowledge(db: &mut PgConnection, number: i64, seen: &Acknowledgement) -> Result<bool, sqlx::Error> {
    let done = sqlx::query(
        "UPDATE limits.alert SET acknowledged_at = $2::timestamptz, acknowledged_by = $3, acknowledged_comment = $4,
                updated_at = now() WHERE number = $1",
    )
    .bind(number)
    .bind(seen.at.to_string())
    .bind(&seen.by)
    .bind(&seen.comment)
    .execute(db)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// All alerts of a day in the order in which they were raised.
pub async fn read_alerts(db: &mut PgConnection, day: Date) -> Result<Vec<StoredAlert>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        number: i64,
        reason: String,
        who: String,
        about: String,
        severity: String,
        message: String,
        raised_at: i64,
        breached_at: Option<i64>,
        ended_at: Option<i64>,
        acknowledged_at: Option<i64>,
        acknowledged_by: Option<String>,
        acknowledged_comment: Option<String>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT number, reason, who, about, severity::text, message,
                (extract(epoch FROM raised_at) * 1000000)::bigint AS raised_at,
                (extract(epoch FROM breached_at) * 1000000)::bigint AS breached_at,
                (extract(epoch FROM ended_at) * 1000000)::bigint AS ended_at,
                (extract(epoch FROM acknowledged_at) * 1000000)::bigint AS acknowledged_at,
                acknowledged_by, acknowledged_comment
         FROM limits.alert WHERE trading_day = $1::date ORDER BY number",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    let time = |micros: i64| Timestamp::from_microsecond(micros).map_err(|_| unexpected("a time", &micros.to_string()));
    rows.into_iter()
        .map(|r| {
            let acknowledged = match (r.acknowledged_at, r.acknowledged_by, r.acknowledged_comment) {
                (Some(at), Some(by), Some(comment)) => Some(Acknowledgement { at: time(at)?, by, comment }),
                _ => None,
            };
            let alert = Alert {
                number: r.number,
                subject: Subject {
                    who: Arc::from(r.who),
                    reason: Reason::from_code(&r.reason).ok_or_else(|| unexpected("a reason", &r.reason))?,
                    about: About::read(&r.about).ok_or_else(|| unexpected("a part of the positions", &r.about))?,
                },
                severity: Severity::from_code(&r.severity).ok_or_else(|| unexpected("a severity", &r.severity))?,
                message: r.message,
                raised_at: time(r.raised_at)?,
                breached_at: r.breached_at.map(time).transpose()?,
                ended_at: r.ended_at.map(time).transpose()?,
            };
            Ok(StoredAlert { alert, acknowledged })
        })
        .collect()
}
