//! Day cycle module: loads the files of a trading day, says what became of each, closes the days that have ended, and
//! deletes what is no longer needed. `Automatic` does all of it without a person.

mod adapters;
mod application;
mod domain;

pub use adapters::download::Secured;
pub use adapters::journal::verdicts;
pub use adapters::runs::{ask, reported_days, requests, runs, standing};
pub use application::automatic::{Automatic, Folders, read_layout};
pub use application::closing::{SegmentClosing, close_days};
pub use application::downloads::{DownloadPlaces, Downloads};
pub use application::load::{LoadError, Places, load_day, load_day_at};
pub use application::own_opening::open_from_own;
pub use domain::downloads::{Said, Verdict};
pub use domain::outlook::Standing;
pub use domain::plan::days_to_load;
pub use domain::report::{FileReport, Outcome, Report, SegmentReport};
pub use domain::run::{Job, Request, Run, RunResult, Wish};
