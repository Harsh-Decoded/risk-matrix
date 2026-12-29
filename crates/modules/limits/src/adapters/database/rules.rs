//! The rules of the desk.

use sqlx::PgConnection;

use super::{LimitChange, raise_version, unexpected};
use crate::domain::alert::Severity;
use crate::domain::rule::Rule;
use crate::domain::rule::figure::Figure;
use crate::domain::rule::line::RuleLine;

/// Puts this list in the place of the earlier one. A rule that was in it before keeps its number.
pub async fn store_rules(db: &mut PgConnection, lines: &[RuleLine]) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM limits.rule WHERE lower(name) <> ALL (SELECT lower(n) FROM unnest($1::text[]) n)")
        .bind(lines.iter().map(|l| l.name.as_str()).collect::<Vec<_>>())
        .execute(&mut *db)
        .await?;
    for line in lines {
        insert(db, line).await?;
    }
    raise_version(db).await
}

/// Puts this rule in the place of the one with the same name.
pub async fn save_rule(db: &mut PgConnection, line: &RuleLine) -> Result<(), sqlx::Error> {
    insert(db, line).await?;
    raise_version(db).await
}

/// False when there was no rule with this name.
pub async fn remove_rule(db: &mut PgConnection, name: &str) -> Result<bool, sqlx::Error> {
    let was_there = delete(db, name).await?;
    raise_version(db).await?;
    Ok(was_there)
}

/// Puts `now` in the place of `was`, if that is still there as somebody saw it. Without `was` the rule is new, without
/// `now` it goes away. A rule keeps its alerts, also with a new name.
pub async fn change_rule(
    db: &mut PgConnection,
    was: Option<&RuleLine>,
    now: Option<&RuleLine>,
) -> Result<LimitChange, sqlx::Error> {
    // until this one is through, another change waits here
    raise_version(db).await?;
    let lines: Vec<RuleLine> = read_rules(db).await?.into_iter().map(|rule| rule.line).collect();
    let same_name = |a: &RuleLine, b: &RuleLine| a.name.to_lowercase() == b.name.to_lowercase();
    let change = LimitChange::check(&lines, was, now, same_name);
    match (change, was, now) {
        (LimitChange::Done, Some(was), Some(now)) => {
            sqlx::query("UPDATE limits.rule SET name = $2 WHERE lower(name) = lower($1)")
                .bind(&was.name)
                .bind(&now.name)
                .execute(&mut *db)
                .await?;
            insert(db, now).await?;
        }
        (LimitChange::Done, None, Some(now)) => insert(db, now).await?,
        (LimitChange::Done, Some(was), None) => _ = delete(db, &was.name).await?,
        _ => {}
    }
    Ok(change)
}

async fn delete(db: &mut PgConnection, name: &str) -> Result<bool, sqlx::Error> {
    let done = sqlx::query("DELETE FROM limits.rule WHERE lower(name) = lower($1)").bind(name).execute(db).await?;
    Ok(done.rows_affected() > 0)
}

async fn insert(db: &mut PgConnection, line: &RuleLine) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO limits.rule (name, figure, condition, severity, clients, broker_accounts, underlyings, message)
         VALUES ($1, $2, $3, $4::limits.severity, $5, $6, $7, $8)
         ON CONFLICT (lower(name)) DO UPDATE SET
            name = EXCLUDED.name, figure = EXCLUDED.figure, condition = EXCLUDED.condition,
            severity = EXCLUDED.severity, clients = EXCLUDED.clients, broker_accounts = EXCLUDED.broker_accounts,
            underlyings = EXCLUDED.underlyings, message = EXCLUDED.message, updated_at = now()",
    )
    .bind(&line.name)
    .bind(line.figure.code())
    .bind(line.condition.to_string())
    .bind(line.severity.code())
    .bind(&line.clients)
    .bind(&line.broker_accounts)
    .bind(&line.underlyings)
    .bind(&line.message)
    .execute(db)
    .await?;
    Ok(())
}

/// Sorted by name.
pub async fn read_rules(db: &mut PgConnection) -> Result<Vec<Rule>, sqlx::Error> {
    type Row = (i64, [String; 4], Vec<String>, Vec<String>, Vec<String>, String);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, ARRAY[name, figure, condition, severity::text], clients, broker_accounts, underlyings, message
         FROM limits.rule ORDER BY lower(name)",
    )
    .fetch_all(db)
    .await?;
    let rule = |(id, [name, figure, condition, severity], clients, broker_accounts, underlyings, message): Row| {
        let line = RuleLine {
            figure: Figure::from_code(&figure).ok_or_else(|| unexpected("the figure of a rule", &figure))?,
            condition: condition.parse().map_err(|_| unexpected("the condition of a rule", &condition))?,
            severity: Severity::from_code(&severity).ok_or_else(|| unexpected("a severity", &severity))?,
            name,
            clients,
            broker_accounts,
            underlyings,
            message,
        };
        Ok(Rule { id, line })
    };
    rows.into_iter().map(rule).collect()
}
