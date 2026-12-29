//! Trades module: reads what the order systems write, finds the contract of each line, and counts every trade once.

mod adapters;
mod application;
mod domain;

pub use adapters::database::{
    StoreError, changes, delete_left_out_before, gaps, gaps_of, last_change, trades_of, version_of,
};
pub use adapters::listing::{
    Disagreement, FileState, LineLeftOut, ListedTrade, SourceState, TradedUnder, disagreements, left_out, read_sources,
    read_trades, traded_under,
};
pub use application::follower::{Follower, Step, forget_other_files};
pub use application::late::LateReader;
pub use application::own_trades::OwnTrades;
pub use domain::source::{Source, sources};
pub use domain::trade::{Gaps, OwnTrade, Side, Standing, TradeChange, WaitingLine};

/// How the settings of the desk name the columns of a file. The broker's opening file is described with the same words.
pub mod settings {
    pub use crate::domain::columns::{Amount, Columns, When, number};
    pub use crate::domain::entries::{Entries, Problem};
    pub use crate::domain::source::{OptionColumns, Unit, Word};
}
