//! Limits module: what a client may do, and an alert when it is too much.

mod adapters;
mod application;
mod domain;

pub use adapters::database::{acknowledge, read_alerts, read_limits, remove_limits, save_limits, store_limits};
pub use adapters::limit_list::read as read_limit_list;
pub use application::keeper::{Keeper, Standing};
pub use domain::alert::{About, Acknowledgement, Alert, Reason, Severity, StoredAlert, Subject};
pub use domain::client::Usage;
pub use domain::limit::{Limited, Scope, Unit};
pub use domain::limit_line::{Fault, LimitLine};
