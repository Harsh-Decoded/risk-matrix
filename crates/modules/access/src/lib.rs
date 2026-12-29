//! Access module: who may use the system and see what, what they saved for themselves, and the record of every change.

mod adapters;
mod application;
mod domain;

pub use adapters::audit::{choices as audit_choices, read as read_audit, record};
pub use adapters::secrets::Token;
pub use application::{Access, NewUser, Problem, SignInProblem};
pub use domain::audit::{Action, Doer, Entry, Recorded, Wanted};
pub use domain::right::{Right, Role, UnknownRole};
pub use domain::rules::Refused;
pub use domain::saved::{Layout, NewLayout};
pub use domain::user::{Person, User, UserChange};
