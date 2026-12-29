//! Whose a live figure is, when a broker account can stand for its clients.

use std::collections::{BTreeSet, HashMap};

use rust_decimal::Decimal;
use serde::Serialize;
use sqlx::PgConnection;

#[derive(Serialize)]
pub struct Holder {
    /// The code of a client, or of a broker account whose clients count as one.
    pub who: String,
    pub is_account: bool,
    pub name: Option<String>,
}

#[derive(Default)]
pub struct Names {
    clients: HashMap<String, String>,
    accounts: HashMap<String, String>,
}

impl Names {
    pub async fn of(db: &mut PgConnection, codes: impl Iterator<Item = &str>) -> Result<Self, sqlx::Error> {
        let codes: BTreeSet<&str> = codes.collect();
        if codes.is_empty() {
            return Ok(Self::default());
        }
        let codes: Vec<String> = codes.into_iter().map(str::to_string).collect();
        Ok(Self {
            clients: reference::client_names(db, &codes).await?.into_iter().collect(),
            accounts: reference::broker_account_names(db).await?.into_iter().collect(),
        })
    }

    pub fn holder(&self, who: String) -> Holder {
        let client = self.clients.get(&who);
        let account = self.accounts.get(&who).filter(|_| client.is_none());
        Holder { is_account: account.is_some(), name: client.or(account).cloned(), who }
    }
}

pub fn rupees(paise: i64) -> Decimal {
    Decimal::new(paise, 2).normalize()
}
