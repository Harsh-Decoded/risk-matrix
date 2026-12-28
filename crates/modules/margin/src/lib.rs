//! Margin module: what the exchanges ask a client to hold against their positions.

mod adapters;
mod domain;

pub use adapters::span_file;
pub use domain::risk_file::{Commodity, ContractRisk, RiskFile};
pub use domain::span::{Position, Span, span};
