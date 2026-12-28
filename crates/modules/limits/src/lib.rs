//! Limits module: what a client may do, and an alert when it is too much.

mod adapters;
mod application;
mod domain;

pub use adapters::database::{read_alerts, store_limits};
pub use adapters::limit_list::read as read_limit_list;
pub use application::keeper::Keeper;
pub use domain::alert::{About, Alert, Reason, Severity, Subject};
pub use domain::limit::{Limit, Limited, Scope};
