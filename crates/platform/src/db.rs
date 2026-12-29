//! PostgreSQL. Three logins: the owner changes the schema, the programs only read and write rows, and the backup copies.

use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use kernel::{Check, State};
use sqlx::migrate::Migrator;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, ConnectOptions, Connection};
pub use sqlx::{PgConnection, postgres::PgPool};
/// One connection out of a pool.
pub type PoolConnection = sqlx::pool::PoolConnection<sqlx::Postgres>;

static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");

const DATABASE: &str = "app";
const OWNER: &str = "app_owner";
const APP: &str = "app";
const BACKUP: &str = "app_backup";

pub struct Login {
    options: PgConnectOptions,
    password: String,
}

/// `host` is a host name, or the folder of the database's local socket.
pub fn owner_login(host: &str, password_file: &Path) -> Result<Login> {
    let mut login = login(host, OWNER, password_file)?;
    // the owner sets the programs' password, and a logged statement would show it
    login.options = login.options.disable_statement_logging();
    Ok(login)
}

pub fn app_login(host: &str, password_file: &Path) -> Result<Login> {
    login(host, APP, password_file)
}

/// Copies the database and says what came of it.
pub fn backup_login(host: &str, password_file: &Path) -> Result<Login> {
    login(host, BACKUP, password_file)
}

fn login(host: &str, user: &str, password_file: &Path) -> Result<Login> {
    let password = std::fs::read_to_string(password_file)
        .with_context(|| format!("reading the password file {}", password_file.display()))?
        .trim()
        .to_string();
    anyhow::ensure!(!password.is_empty(), "the password file {} is empty", password_file.display());
    let options = PgConnectOptions::new_without_pgpass()
        .host(host)
        .username(user)
        .password(&password)
        .database(DATABASE)
        .application_name("app");
    Ok(Login { options, password })
}

/// Connects when first used and again after the database was away, so a program can start before the database.
pub fn pool(login: &Login, size: u32) -> PgPool {
    PgPoolOptions::new()
        .max_connections(size)
        .acquire_timeout(Duration::from_secs(4))
        .connect_lazy_with(login.options.clone())
}

/// Bring the schema up to date and give the other logins their rights. Safe to repeat at every start.
pub async fn migrate(owner: &Login, app: &Login, backup: &Login) -> Result<i64> {
    let mut db = PgConnection::connect_with(&owner.options).await.context("connecting to the database")?;
    MIGRATOR.run(&mut db).await.context("updating the schema")?;
    grant(&mut db, &app.password).await.context("giving the programs their rights")?;
    grant_backup(&mut db, &backup.password).await.context("giving the backup its rights")?;
    db.close().await?;
    Ok(needed_version())
}

/// Rights are given on everything that exists, in every module's schema, at every start. A new table can therefore
/// never lack them. A table that must not be changed protects itself with a trigger, not with a missing right.
async fn grant(db: &mut PgConnection, app_password: &str) -> Result<()> {
    make_role(db, APP, "LOGIN", app_password).await?;
    run(db, format!("GRANT SELECT ON public._sqlx_migrations TO {APP}")).await?;
    let schemas: Vec<String> = sqlx::query_scalar(
        "SELECT quote_ident(nspname) FROM pg_namespace WHERE nspowner = current_user::regrole AND nspname <> 'public'",
    )
    .fetch_all(&mut *db)
    .await?;
    for schema in schemas {
        run(db, format!("GRANT USAGE ON SCHEMA {schema} TO {APP}")).await?;
        run(db, format!("GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA {schema} TO {APP}")).await?;
        run(db, format!("GRANT USAGE ON ALL SEQUENCES IN SCHEMA {schema} TO {APP}")).await?;
    }
    Ok(())
}

/// It copies the files of the database as a whole, so it needs no right on a table but the list of what was done.
async fn grant_backup(db: &mut PgConnection, password: &str) -> Result<()> {
    make_role(db, BACKUP, "LOGIN REPLICATION", password).await?;
    run(db, format!("GRANT USAGE ON SCHEMA day_cycle TO {BACKUP}")).await?;
    run(db, format!("GRANT SELECT, INSERT ON day_cycle.run TO {BACKUP}")).await
}

async fn make_role(db: &mut PgConnection, name: &'static str, rights: &'static str, password: &str) -> Result<()> {
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT FROM pg_roles WHERE rolname = $1)")
        .bind(name)
        .fetch_one(&mut *db)
        .await?;
    if !exists {
        run(db, format!("CREATE ROLE {name} {rights}")).await?;
    }
    let set_password: String = sqlx::query_scalar("SELECT format('ALTER ROLE %I PASSWORD %L', $1::text, $2::text)")
        .bind(name)
        .bind(password)
        .fetch_one(&mut *db)
        .await?;
    run(db, set_password).await?;
    // without a search path, a query that does not name its schema fails at once
    run(db, format!("ALTER ROLE {name} SET search_path = ''")).await
}

/// For statements that cannot take parameters. Every caller builds them from constants and quoted names only.
async fn run(db: &mut PgConnection, sql: String) -> Result<()> {
    sqlx::raw_sql(AssertSqlSafe(sql)).execute(db).await?;
    Ok(())
}

/// Whether trying again can help: the server is away or still starting.
pub fn is_connection_problem(e: &anyhow::Error) -> bool {
    const CANNOT_CONNECT_NOW: &str = "57P03";
    e.chain().filter_map(|c| c.downcast_ref::<sqlx::Error>()).any(|e| match e {
        sqlx::Error::Io(_) => true,
        sqlx::Error::Database(d) => d.code().as_deref() == Some(CANNOT_CONNECT_NOW),
        _ => false,
    })
}

fn needed_version() -> i64 {
    MIGRATOR.iter().map(|m| m.version).max().unwrap_or(0)
}

pub async fn check(pool: &PgPool) -> Check {
    let found: Result<Option<i64>, sqlx::Error> =
        sqlx::query_scalar("SELECT max(version) FROM public._sqlx_migrations WHERE success").fetch_one(pool).await;
    match found {
        Ok(found) => judge(found.unwrap_or(0), needed_version()),
        Err(sqlx::Error::PoolTimedOut) => Check::new("Database", State::Failed, "does not answer"),
        Err(sqlx::Error::Io(e)) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => {
            Check::new("Database", State::Failed, "is not running")
        }
        Err(e) => Check::new("Database", State::Failed, e.to_string()),
    }
}

fn judge(found: i64, needed: i64) -> Check {
    let (state, detail) = match found.cmp(&needed) {
        std::cmp::Ordering::Equal => (State::Ok, format!("connected, schema version {found}")),
        std::cmp::Ordering::Less => {
            (State::Waiting, format!("has schema version {found}, this program needs version {needed}"))
        }
        std::cmp::Ordering::Greater => {
            (State::Failed, format!("has schema version {found}, newer than this program (version {needed})"))
        }
    };
    Check::new("Database", state, detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_older_than_the_schema_is_not_fit_to_run() {
        assert_eq!(judge(3, 3).state, State::Ok);
        assert_eq!(judge(2, 3).state, State::Waiting);
        assert_eq!(judge(4, 3).state, State::Failed);
    }
}
