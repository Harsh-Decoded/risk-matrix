//! Margin module: what the exchanges ask a client to hold against their positions.

mod adapters;
mod domain;

pub use adapters::{rate_files, span_file};
pub use domain::basis::{Basis, FileInUse, On};
pub use domain::commodity::{BySide, CommodityRate};
pub use domain::exposure::ExposureRate;
pub use domain::margin::{Gap, Margin, Missing, Parts, Prices, SegmentMargin, UnderlyingMargin, margin};
pub use domain::rates::{CashRate, CashRates, Rates, share_rates};
pub use domain::risk_file::{Commodity, ContractRisk, RiskFile};
pub use domain::span::Span;
