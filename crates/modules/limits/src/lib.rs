//! Limits module: what a client may do, and an alert when it is too much.

mod adapters;
mod application;
mod domain;

pub use adapters::ban_files;
pub use adapters::database::{LimitChange, change_limits};
pub use adapters::database::{acknowledge, read_alerts, read_limits, remove_limits, save_limits, store_limits};
pub use adapters::database::{
    delete_delta_open_interest_before, store_delta_open_interest, store_open_interest, store_volatility,
};
pub use adapters::database::{read_index_limits, remove_index_limits, save_index_limits, store_index_limits};
pub use adapters::database::{read_own_bans, remove_own_ban, save_own_ban, store_ban_list, store_own_bans};
pub use adapters::database::{read_rules, remove_rule, save_rule, store_rules};
pub use adapters::index_files;
pub use adapters::limit_list::read as read_limit_list;
pub use adapters::rule_list::read as read_rule_list;
pub use application::bans::{BanStanding, BannedStock};
pub use application::both_sides::{ReportedTrade, ReportedTrades};
pub use application::index_options::{IndexPosition, IndexUsage};
pub use application::keeper::{Keeper, Sources, Standing};
pub use domain::alert::{About, Acknowledgement, Alert, Area, Reason, Severity, StoredAlert, Subject};
pub use domain::ban::Judgement;
pub use domain::ban_words::BannedBy;
pub use domain::client::Usage;
pub use domain::index_options::limits::{IndexLimitLine, IndexLook, IndexSide};
pub use domain::limit::{Limited, Scope, Unit};
pub use domain::limit_line::{Fault, LimitLine};
pub use domain::open_interest::{DeltaLine, MarketLine, Member};
pub use domain::rule::Rule;
pub use domain::rule::condition::Condition;
pub use domain::rule::figure::{Counted, Figure, Measure, Part};
pub use domain::rule::line::RuleLine;
