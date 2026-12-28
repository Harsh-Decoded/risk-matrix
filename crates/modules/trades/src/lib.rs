//! Trades module: reads what the order systems write, finds the contract of each line, and counts every trade once.

mod domain;

pub use domain::trade::{Side, Standing, TradeChange};
