//! The module's tables in PostgreSQL.

mod client_names;
mod clients;
mod codes;
mod contracts;
mod days;
mod funds;
mod other_names;
mod prices;
mod snapshot;

pub use client_names::{all_client_names, client_names};
pub use clients::{ClientsStored, store_clients};
pub use contracts::{ContractsStored, identities, index_symbols, store_contracts};
pub use days::{calendar, close_day, data_version, finish_day, has_contracts, states_of, store_holidays};
pub use funds::{funds_version, read_funds, set_ad_hoc_funds, store_funds};
pub use other_names::{OtherName, store_other_names};
pub use prices::{
    ClosesStored, closing_prices, closings_of, closings_version, has_closing_prices, has_index_closes,
    store_closing_prices, store_index_closes,
};
pub use snapshot::{read_expired, read_snapshot};

use jiff::civil::Date;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("the database did not accept it: {0}")]
    Database(#[from] sqlx::Error),
    /// Days build on each other, so an earlier one cannot change under a later one.
    #[error("{0} is loaded already, and a day before the latest one cannot be loaded again")]
    LaterDayLoaded(String),
    #[error("{}", .0.join("; "))]
    Clients(Vec<String>),
}

/// Something stands in the database that this program cannot have written.
fn unexpected(what: &str, text: &str) -> sqlx::Error {
    sqlx::Error::Decode(format!("the database has {text:?} for {what}").into())
}

fn to_date(text: &str) -> Result<Date, sqlx::Error> {
    text.parse().map_err(|_| unexpected("a date", text))
}
