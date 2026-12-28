//! Day cycle module: loads the files of a trading day and says what became of each.

mod adapters;
mod domain;
mod load;

pub use domain::report::{FileReport, Outcome, Report, SegmentReport};
pub use load::{LoadError, load_day};
