//! The lines of the two lists: how each is read, shown, written down and stored.

use access::Action;
use reference::files::{FileProblem, Lines, clients as files};
use reference::{BrokerAccount, Client, ClientStatus, Pan, StoreError};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::PgConnection;

use crate::problem::Problem;

/// A client as the pages show it and send it back. Of a PAN they get only the end.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct ClientFields {
    pub code: String,
    pub name: String,
    pub status: String,
    pub pan: Option<String>,
    pub broker_account: Option<String>,
    /// With a space between them, as in the list of the desk.
    pub trade_ids: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct AccountFields {
    pub code: String,
    pub name: String,
    pub pan: String,
    pub cross_margin: bool,
}

/// A line of one of the two lists.
pub trait Listed: Clone + PartialEq + Sized {
    type Fields: PartialEq;
    /// `a client`
    const ONE: &'static str;
    const SAVED: Action;

    fn code(&self) -> &str;
    fn fields(&self) -> Self::Fields;
    /// What was typed. `known` is the line that it takes the place of.
    fn typed(fields: &Self::Fields, known: Option<&Self>) -> Result<Self, Problem>;
    fn for_the_record(&self) -> Value;
    fn list(bytes: &[u8]) -> Result<Lines<Self>, FileProblem>;
    async fn all(db: &mut PgConnection) -> Result<Vec<Self>, sqlx::Error>;
    async fn store(db: &mut PgConnection, lines: &[Self]) -> Result<(), StoreError>;
}

/// The page sends the end of a PAN back as it got it when nobody typed another one.
fn pan_typed<'a>(typed: Option<&'a str>, known: Option<&'a Pan>) -> Option<&'a str> {
    match known {
        Some(pan) if typed == Some(pan.to_string().as_str()) => Some(pan.in_full()),
        _ => typed,
    }
}

impl Listed for Client {
    type Fields = ClientFields;
    const ONE: &'static str = "a client";
    const SAVED: Action = Action::ClientSaved;

    fn code(&self) -> &str {
        &self.code
    }

    fn fields(&self) -> ClientFields {
        ClientFields {
            code: self.code.clone(),
            name: self.name.clone(),
            status: status(self.status).into(),
            pan: self.pan.as_ref().map(ToString::to_string),
            broker_account: self.broker_account.clone(),
            trade_ids: self.trade_ids_as_written(),
        }
    }

    fn typed(f: &ClientFields, known: Option<&Self>) -> Result<Self, Problem> {
        let pan = pan_typed(f.pan.as_deref(), known.and_then(|c| c.pan.as_ref()));
        Ok(Self::read(|name| match name {
            "code" => Some(&f.code),
            "name" => Some(&f.name),
            "status" => Some(&f.status),
            "pan" => pan,
            "broker_account" => f.broker_account.as_deref(),
            _ => Some(&f.trade_ids),
        })?)
    }

    fn for_the_record(&self) -> Value {
        let ids: Vec<String> = self.trade_ids.iter().map(ToString::to_string).collect();
        record(vec![
            ("Name", Some(self.name.clone())),
            ("Status", Some(status(self.status).into())),
            ("PAN", self.pan.as_ref().map(ToString::to_string)),
            ("Broker account", self.broker_account.clone()),
            ("Trade IDs", (!ids.is_empty()).then(|| ids.join(", "))),
        ])
    }

    fn list(bytes: &[u8]) -> Result<Lines<Self>, FileProblem> {
        files::clients(bytes)
    }

    async fn all(db: &mut PgConnection) -> Result<Vec<Self>, sqlx::Error> {
        reference::read_clients(db).await
    }

    async fn store(db: &mut PgConnection, lines: &[Self]) -> Result<(), StoreError> {
        reference::store_clients(db, None, Some(lines)).await.map(|_| ())
    }
}

impl Listed for BrokerAccount {
    type Fields = AccountFields;
    const ONE: &'static str = "a broker account";
    const SAVED: Action = Action::BrokerAccountSaved;

    fn code(&self) -> &str {
        &self.code
    }

    fn fields(&self) -> AccountFields {
        let (code, name) = (self.code.clone(), self.name.clone());
        AccountFields { code, name, pan: self.pan.to_string(), cross_margin: self.has_cross_margin }
    }

    fn typed(f: &AccountFields, known: Option<&Self>) -> Result<Self, Problem> {
        Ok(Self::read(|name| match name {
            "code" => Some(&f.code),
            "name" => Some(&f.name),
            "pan" => pan_typed(Some(&f.pan), known.map(|a| &a.pan)),
            _ => Some(yes_or_no(f.cross_margin)),
        })?)
    }

    fn for_the_record(&self) -> Value {
        record(vec![
            ("Name", Some(self.name.clone())),
            ("PAN", Some(self.pan.to_string())),
            ("Cross margin", Some(yes_or_no(self.has_cross_margin).into())),
        ])
    }

    fn list(bytes: &[u8]) -> Result<Lines<Self>, FileProblem> {
        files::broker_accounts(bytes)
    }

    async fn all(db: &mut PgConnection) -> Result<Vec<Self>, sqlx::Error> {
        reference::read_accounts(db).await
    }

    async fn store(db: &mut PgConnection, lines: &[Self]) -> Result<(), StoreError> {
        reference::store_clients(db, Some(lines), None).await.map(|_| ())
    }
}

fn status(status: ClientStatus) -> &'static str {
    match status {
        ClientStatus::Open => "open",
        ClientStatus::Pending => "pending",
        ClientStatus::Closed => "closed",
    }
}

fn yes_or_no(is: bool) -> &'static str {
    if is { "yes" } else { "no" }
}

fn record(fields: Vec<(&str, Option<String>)>) -> Value {
    fields.into_iter().filter_map(|(name, text)| Some((name.to_string(), text?.into()))).collect::<Map<_, _>>().into()
}
