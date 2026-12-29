//! The scenarios of the desk.

use rust_decimal::Decimal;
use sqlx::PgConnection;

use super::LimitChange;
use crate::domain::scenario::{Move, SCENARIOS_AT_MOST, Scenario};

/// In the order in which they were made.
pub async fn read_scenarios(db: &mut PgConnection) -> Result<Vec<Scenario>, sqlx::Error> {
    let own: Vec<(i64, String, Decimal, Decimal)> =
        sqlx::query_as("SELECT scenario_id, symbol, price, volatility FROM limits.scenario_move")
            .fetch_all(&mut *db)
            .await?;
    let rows: Vec<(i64, String, Decimal, Decimal, bool)> =
        sqlx::query_as("SELECT id, name, price, volatility, counts FROM limits.scenario ORDER BY id")
            .fetch_all(db)
            .await?;
    let own_of = |id: i64| {
        let mine = own.iter().filter(|(of, ..)| *of == id);
        mine.map(|(_, symbol, price, volatility)| (symbol.clone(), read_move(*price, *volatility))).collect()
    };
    let scenario = |(id, name, price, volatility, counts)| Scenario {
        name,
        usual: read_move(price, volatility),
        own: own_of(id),
        counts,
    };
    Ok(rows.into_iter().map(scenario).collect())
}

/// Puts `now` in the place of `was`, if that is still there as somebody saw it. Without `was` the scenario is new, without
/// `now` it goes away.
pub async fn change_scenario(
    db: &mut PgConnection,
    was: Option<&Scenario>,
    now: Option<&Scenario>,
) -> Result<LimitChange, sqlx::Error> {
    // until this one is through, another change waits here
    sqlx::query("LOCK TABLE limits.scenario IN SHARE ROW EXCLUSIVE MODE").execute(&mut *db).await?;
    let same_name = |a: &Scenario, b: &Scenario| a.name.to_lowercase() == b.name.to_lowercase();
    let all = read_scenarios(db).await?;
    if was.is_none() && all.len() >= SCENARIOS_AT_MOST {
        return Ok(LimitChange::TooMany);
    }
    let change = LimitChange::check(&all, was, now, same_name);
    if change != LimitChange::Done {
        return Ok(change);
    }
    match (was, now) {
        (Some(was), Some(now)) => {
            let id = sqlx::query_scalar(
                "UPDATE limits.scenario SET name = $2, price = $3, volatility = $4, counts = $5, updated_at = now()
                 WHERE lower(name) = lower($1) RETURNING id",
            );
            let id: i64 = bind(id.bind(&was.name), now).fetch_one(&mut *db).await?;
            sqlx::query("DELETE FROM limits.scenario_move WHERE scenario_id = $1").bind(id).execute(&mut *db).await?;
            insert_own(db, id, now).await?;
        }
        (None, Some(now)) => {
            let id = sqlx::query_scalar(
                "INSERT INTO limits.scenario (name, price, volatility, counts) VALUES ($1, $2, $3, $4) RETURNING id",
            );
            let id: i64 = bind(id, now).fetch_one(&mut *db).await?;
            insert_own(db, id, now).await?;
        }
        (Some(was), None) => {
            sqlx::query("DELETE FROM limits.scenario WHERE lower(name) = lower($1)")
                .bind(&was.name)
                .execute(db)
                .await?;
        }
        (None, None) => {}
    }
    Ok(change)
}

type NumberQuery<'q> = sqlx::query::QueryScalar<'q, sqlx::Postgres, i64, sqlx::postgres::PgArguments>;

fn bind<'q>(query: NumberQuery<'q>, of: &Scenario) -> NumberQuery<'q> {
    query.bind(of.name.clone()).bind(of.usual.price).bind(of.usual.volatility).bind(of.counts)
}

async fn insert_own(db: &mut PgConnection, id: i64, of: &Scenario) -> Result<(), sqlx::Error> {
    let numbers = |of_move: fn(&Move) -> Decimal| -> Vec<Decimal> { of.own.values().map(of_move).collect() };
    sqlx::query(
        "INSERT INTO limits.scenario_move (scenario_id, symbol, price, volatility)
         SELECT $1, * FROM unnest($2::text[], $3::numeric[], $4::numeric[])",
    )
    .bind(id)
    .bind(of.own.keys().cloned().collect::<Vec<_>>())
    .bind(numbers(|m| m.price))
    .bind(numbers(|m| m.volatility))
    .execute(db)
    .await?;
    Ok(())
}

fn read_move(price: Decimal, volatility: Decimal) -> Move {
    Move { price: price.normalize(), volatility: volatility.normalize() }
}
