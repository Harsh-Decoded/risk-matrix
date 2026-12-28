//! Day cycle module: loads the files of a trading day and says what became of each.

mod adapters;
mod application;
mod domain;

pub use application::load::{LoadError, load_day};
pub use domain::report::{FileReport, Outcome, Report, SegmentReport};
