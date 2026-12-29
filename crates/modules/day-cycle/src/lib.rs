//! Day cycle module: loads the files of a trading day, says what became of each, and closes the days that have ended.

mod adapters;
mod application;
mod domain;

pub use application::closing::{SegmentClosing, close_days};
pub use application::load::{LoadError, Places, load_day};
pub use domain::report::{FileReport, Outcome, Report, SegmentReport};
