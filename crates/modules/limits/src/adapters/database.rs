//! The module's tables in PostgreSQL.

use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use rust_decimal::Decimal;
use sqlx::PgConnection;

use crate::domain::alert::{About, Alert, Reason, Severity, Subject};
use crate::domain::limit::{Limit, Limited, Limits, Scope};

/// Something stands in the database that this program cannot have written.
fn unexpected(what: &str, text: &str) -> sqlx::Error {
    sqlx::Error::Decode(format!("the database has {text:?} for {what}").into())
}

/// Puts this list in the place of the earlier one.
pub async fn store_limits(db: &mut PgConnection, limits: &[Limit]) -> Result<(), sqlx::Error> {
    let client = |l: &Limit| if let Scope::Client(code) = &l.scope { Some(code.clone()) } else { None };
    let account = |l: &Limit| if let Scope::BrokerAccount(code) = &l.scope { Some(code.clone()) } else { None };
    sqlx::query("DELETE FROM limits.client_limit").execute(&mut *db).await?;
    sqlx::query(
        "INSERT INTO limits.client_limit (client, broker_account, segment, limited, amount, warn_percent)
         SELECT * FROM unnest($1::text[], $2::text[], $3::text[], $4::text[]::limits.limited[], $5::numeric[],
                              $6::numeric[])",
    )
    .bind(limits.iter().map(client).collect::<Vec<_>>())
    .bind(limits.iter().map(account).collect::<Vec<_>>())
    .bind(limits.iter().map(|l| l.segment.map(|s| s.code())).collect::<Vec<_>>())
    .bind(limits.iter().map(|l| l.limited.code()).collect::<Vec<_>>())
    .bind(limits.iter().map(|l| l.amount).collect::<Vec<_>>())
    .bind(limits.iter().map(|l| l.warn_percent).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}

pub async fn read_limits(db: &mut PgConnection) -> Result<Limits, sqlx::Error> {
    type Row = (Option<String>, Option<String>, Option<String>, String, Decimal, Decimal);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT client, broker_account, segment, limited::text, amount, warn_percent FROM limits.client_limit",
    )
    .fetch_all(db)
    .await?;
    let limits = rows.into_iter().map(|(client, account, segment, limited, amount, warn_percent)| {
        let scope = match (client, account) {
            (Some(code), _) => Scope::Client(code),
            (None, Some(code)) => Scope::BrokerAccount(code),
            (None, None) => Scope::Everyone,
        };
        let segment = segment.map(|s| s.parse().map_err(|_| unexpected("a segment", &s))).transpose()?;
        let limited = Limited::from_code(&limited).ok_or_else(|| unexpected("a limited figure", &limited))?;
        Ok(Limit { scope, segment, limited, amount, warn_percent })
    });
    Ok(Limits::new(limits.collect::<Result<Vec<_>, sqlx::Error>>()?))
}

/// Stores alerts of a day as they stand now, whether they are there already or not.
pub async fn store_alerts(db: &mut PgConnection, day: Date, alerts: &[Alert]) -> Result<(), sqlx::Error> {
    let time = |t: Option<Timestamp>| t.map(|t| t.to_string());
    sqlx::query(
        "INSERT INTO limits.alert (trading_day, reason, who, about, severity, message, raised_at, breached_at, ended_at)
         SELECT $1::date, n.* FROM unnest($2::text[], $3::text[], $4::text[], $5::text[]::limits.severity[],
                $6::text[], $7::text[]::timestamptz[], $8::text[]::timestamptz[], $9::text[]::timestamptz[]) n
         ON CONFLICT (trading_day, reason, who, about, raised_at) DO UPDATE
         SET severity = excluded.severity, message = excluded.message, breached_at = excluded.breached_at,
             ended_at = excluded.ended_at, updated_at = now()",
    )
    .bind(day.to_string())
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

/// All alerts of a day in the order in which they were raised.
pub async fn read_alerts(db: &mut PgConnection, day: Date) -> Result<Vec<Alert>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        reason: String,
        who: String,
        about: String,
        severity: String,
        message: String,
        raised_at: i64,
        breached_at: Option<i64>,
        ended_at: Option<i64>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT reason, who, about, severity::text, message,
                (extract(epoch FROM raised_at) * 1000000)::bigint AS raised_at,
                (extract(epoch FROM breached_at) * 1000000)::bigint AS breached_at,
                (extract(epoch FROM ended_at) * 1000000)::bigint AS ended_at
         FROM limits.alert a WHERE trading_day = $1::date ORDER BY a.raised_at, a.id",
    )
    .bind(day.to_string())
    .fetch_all(db)
    .await?;
    let time = |micros: i64| Timestamp::from_microsecond(micros).map_err(|_| unexpected("a time", &micros.to_string()));
    rows.into_iter()
        .map(|r| {
            Ok(Alert {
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
            })
        })
        .collect()
}
