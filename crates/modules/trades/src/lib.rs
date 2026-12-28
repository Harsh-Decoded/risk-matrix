//! Trades module: reads what the order systems write, finds the contract of each line, and counts every trade once.

mod adapters;
mod application;
mod domain;

pub use adapters::database::{
    Disagreement, LineLeftOut, StoreError, changes, disagreements, last_change, left_out, waiting,
};
pub use application::follower::{Follower, Step, forget_other_files};
pub use domain::source::{Problem, Source, sources};
pub use domain::trade::{Side, Standing, TradeChange};
