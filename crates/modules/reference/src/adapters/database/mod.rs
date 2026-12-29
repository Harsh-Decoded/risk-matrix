//! The module's tables in PostgreSQL.

mod adjusted;
mod clients;
mod codes;
mod company_actions;
mod contract_changes;
mod contracts;
mod days;
mod funds;
mod names;
mod other_names;
mod prices;
mod search;
mod snapshot;

pub use clients::{ClientsStored, client_count, read_accounts, read_clients, store_clients};
pub use company_actions::{ActionOf, company_actions, company_actions_reach, store_company_actions};
pub use contract_changes::{
    Changed, ChangesStored, Overnight, changed_overnight, contract_changes, read_changed, store_contract_changes,
};
pub use contracts::{ContractsStored, index_symbols, store_contracts};
pub use days::{
    calendar, change_special_sessions, close_day, data_version, days_with_contracts, finish_day, has_contracts,
    is_untold, loaded_so_far, newest_day, raise_data_version, remove_special_session, save_special_session,
    special_sessions, states_of, store_holidays, store_special_sessions, tell_later,
};
pub use funds::{change_ad_hoc_funds, funds_version, read_ad_hoc_funds, read_funds, set_ad_hoc_funds, store_funds};
pub use names::{
    ContractName, TradedUnderlying, all_client_names, broker_account_names, client_names, contract_names, multipliers,
    traded_underlyings, underlying_names, underlyings_among,
};
pub use other_names::{OtherName, store_other_names};
pub use prices::{
    ClosesStored, closing_prices, closings_of, closings_version, delete_index_closes_before, has_closing_prices,
    has_index_closes, store_closing_prices, store_index_closes,
};
pub use search::{Found, FoundContract, contract_counts, find_contracts, loaded_days};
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
