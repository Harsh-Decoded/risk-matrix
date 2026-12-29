//! Reports module: what the days brought, put together from what the other modules keep. It has no tables of its own.

mod application;
mod domain;

pub use application::history::history;
pub use domain::history::{History, HistoryDay, HistoryLine, Results, Short, ShortDays, year_of};
