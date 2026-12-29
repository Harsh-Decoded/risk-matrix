//! Clients, their trade IDs, and broker accounts.

use std::collections::HashSet;

use kernel::Segment;
use sqlx::PgConnection;

use super::codes::{self, Code};
use super::{StoreError, unexpected};
use crate::domain::client::{BrokerAccount, Client, ClientStatus, Pan, TradeId, problems};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientsStored {
    /// Codes that are in the database and not in the list. They stay as they are.
    pub not_listed: Vec<String>,
}

/// Stores the lists the desk filled in. `None` when a list was not given. Nothing is stored when they contradict
/// themselves, each other, or a client that is not in the list.
pub async fn store_clients(
    db: &mut PgConnection,
    accounts: Option<&[BrokerAccount]>,
    clients: Option<&[Client]>,
) -> Result<ClientsStored, StoreError> {
    let (accounts, clients) = (accounts.unwrap_or_default(), clients.unwrap_or_default());
    let codes: HashSet<&str> = accounts.iter().map(|a| a.code.as_str()).collect();
    let mut all_accounts = read_accounts(db).await?;
    all_accounts.retain(|a| !codes.contains(a.code.as_str()));
    all_accounts.extend_from_slice(accounts);
    let codes: HashSet<&str> = clients.iter().map(|c| c.code.as_str()).collect();
    let mut all_clients = read_clients(db).await?;
    all_clients.retain(|c| !codes.contains(c.code.as_str()));
    let not_listed = all_clients.iter().map(|c| c.code.clone()).collect();
    all_clients.extend_from_slice(clients);
    let problems = problems(&all_accounts, &all_clients);
    if !problems.is_empty() {
        return Err(StoreError::Clients(problems));
    }
    write_accounts(db, accounts).await?;
    write_clients(db, clients).await?;
    write_trade_ids(db, clients).await?;
    Ok(ClientsStored { not_listed })
}

/// They are closed and never removed, so another number means that somebody is new.
pub async fn client_count(db: &mut PgConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM reference.client").fetch_one(db).await
}

fn to_pan(text: &str) -> Result<Pan, sqlx::Error> {
    // the text itself is personal data and does not belong in a message
    Pan::new(text).ok_or_else(|| unexpected("a PAN", "something else"))
}

/// Every broker account, by code.
pub async fn read_accounts(db: &mut PgConnection) -> Result<Vec<BrokerAccount>, sqlx::Error> {
    let rows: Vec<(String, String, String, bool)> =
        sqlx::query_as("SELECT code, name, pan, has_cross_margin FROM reference.broker_account ORDER BY code")
            .fetch_all(db)
            .await?;
    let account = |(code, name, pan, has_cross_margin): (String, String, String, bool)| {
        Ok(BrokerAccount { code, name, pan: to_pan(&pan)?, has_cross_margin })
    };
    rows.into_iter().map(account).collect()
}

/// Every client with the IDs it trades under, by code.
pub async fn read_clients(db: &mut PgConnection) -> Result<Vec<Client>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        code: String,
        name: String,
        status: String,
        pan: Option<String>,
        broker_account: Option<String>,
        trade_ids: Vec<String>,
        /// Of each trade ID, in the same order.
        segments: Vec<Option<String>>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT c.code, c.name, c.status::text, c.pan, a.code AS broker_account,
                ARRAY(SELECT t.trade_id FROM reference.client_trade_id t WHERE t.client_id = c.id
                      ORDER BY t.trade_id, t.segment) AS trade_ids,
                ARRAY(SELECT t.segment::text FROM reference.client_trade_id t WHERE t.client_id = c.id
                      ORDER BY t.trade_id, t.segment) AS segments
         FROM reference.client c LEFT JOIN reference.broker_account a ON a.id = c.broker_account_id
         ORDER BY c.code",
    )
    .fetch_all(db)
    .await?;
    let trade_id = |(id, segment): (String, Option<String>)| {
        let segment = segment.map(|code| codes::segment(&code)).transpose()?;
        Ok(TradeId { id, segment })
    };
    rows.into_iter()
        .map(|r| {
            Ok(Client {
                code: r.code,
                name: r.name,
                status: ClientStatus::from_code(&r.status)?,
                pan: r.pan.as_deref().map(to_pan).transpose()?,
                broker_account: r.broker_account,
                trade_ids: r.trade_ids.into_iter().zip(r.segments).map(trade_id).collect::<Result<_, sqlx::Error>>()?,
            })
        })
        .collect()
}

async fn write_accounts(db: &mut PgConnection, accounts: &[BrokerAccount]) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO reference.broker_account AS a (code, name, pan, has_cross_margin)
         SELECT * FROM unnest($1::text[], $2::text[], $3::text[], $4::boolean[])
         ON CONFLICT (code) DO UPDATE
         SET name = excluded.name, pan = excluded.pan, has_cross_margin = excluded.has_cross_margin, updated_at = now()
         WHERE (a.name, a.pan, a.has_cross_margin)
               IS DISTINCT FROM (excluded.name, excluded.pan, excluded.has_cross_margin)",
    )
    .bind(accounts.iter().map(|a| a.code.as_str()).collect::<Vec<_>>())
    .bind(accounts.iter().map(|a| a.name.as_str()).collect::<Vec<_>>())
    .bind(accounts.iter().map(|a| a.pan.in_full()).collect::<Vec<_>>())
    .bind(accounts.iter().map(|a| a.has_cross_margin).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}

async fn write_clients(db: &mut PgConnection, clients: &[Client]) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO reference.client AS c (code, name, status, pan, broker_account_id)
         SELECT n.code, n.name, n.status, n.pan, a.id
         FROM unnest($1::text[], $2::text[], $3::text[]::reference.client_status[], $4::text[], $5::text[])
              n (code, name, status, pan, broker_account)
         LEFT JOIN reference.broker_account a ON a.code = n.broker_account
         ON CONFLICT (code) DO UPDATE
         SET name = excluded.name, status = excluded.status, pan = excluded.pan,
             broker_account_id = excluded.broker_account_id, updated_at = now()
         WHERE (c.name, c.status, c.pan, c.broker_account_id)
               IS DISTINCT FROM (excluded.name, excluded.status, excluded.pan, excluded.broker_account_id)",
    )
    .bind(clients.iter().map(|c| c.code.as_str()).collect::<Vec<_>>())
    .bind(clients.iter().map(|c| c.name.as_str()).collect::<Vec<_>>())
    .bind(clients.iter().map(|c| c.status.code()).collect::<Vec<_>>())
    .bind(clients.iter().map(|c| c.pan.as_ref().map(Pan::in_full)).collect::<Vec<_>>())
    .bind(clients.iter().map(|c| c.broker_account.as_deref()).collect::<Vec<_>>())
    .execute(db)
    .await?;
    Ok(())
}

async fn write_trade_ids(db: &mut PgConnection, clients: &[Client]) -> Result<(), sqlx::Error> {
    let all = || clients.iter().flat_map(|c| c.trade_ids.iter().map(move |t| (c, t)));
    let ids: Vec<&str> = all().map(|(_, t)| t.id.as_str()).collect();
    let segments: Vec<Option<&str>> = all().map(|(_, t)| t.segment.map(Segment::code)).collect();
    sqlx::query(
        "DELETE FROM reference.client_trade_id t USING reference.client c
         WHERE c.id = t.client_id AND c.code = ANY ($1) AND NOT EXISTS (
             SELECT 1 FROM unnest($2::text[], $3::text[]) n (trade_id, segment)
             WHERE n.trade_id = t.trade_id AND n.segment IS NOT DISTINCT FROM t.segment::text)",
    )
    .bind(clients.iter().map(|c| c.code.as_str()).collect::<Vec<_>>())
    .bind(&ids)
    .bind(&segments)
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "INSERT INTO reference.client_trade_id AS t (trade_id, segment, client_id)
         SELECT n.trade_id, n.segment, c.id
         FROM unnest($1::text[], $2::text[]::reference.segment[], $3::text[]) n (trade_id, segment, code)
         JOIN reference.client c ON c.code = n.code
         ON CONFLICT (trade_id, segment) DO UPDATE SET client_id = excluded.client_id, updated_at = now()
         WHERE t.client_id <> excluded.client_id",
    )
    .bind(&ids)
    .bind(&segments)
    .bind(all().map(|(c, _)| c.code.as_str()).collect::<Vec<_>>())
    .execute(&mut *db)
    .await?;
    Ok(())
}
