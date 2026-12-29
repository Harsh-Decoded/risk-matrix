//! Margin module: what the exchanges ask a client to hold against their positions.

mod adapters;
mod application;
mod domain;

pub use adapters::kept_margins::{
    AtMoments, DayMargin, Highest, KeptMargin, KeptMargins, SampledMargin, day_margins, read as read_kept_margins,
    sampled_days,
};
pub use adapters::position_list::{ListedPosition, position_list};
pub use adapters::{day_files, day_record, rate_files, span_file};
pub use application::bases::{Bases, Choices};
pub use application::keeper::{Keeper, planned_samples, trading_day};
pub use application::margins::Margins;
pub use application::questions::{ClientDelivery, LotMargin, client_deliveries, lot_margins};
pub use domain::account::{AccountMargin, netted};
pub use domain::basis::{Basis, FileInUse, On};
pub use domain::closing::ClosingPrices;
pub use domain::commodity::{BySide, CommodityRate};
pub use domain::cross::{BasketLine, CrossMargin, CrossRules, Offset, OffsetKind, PairLine, cross_margin};
pub use domain::day_file::{DayFile, FileKind, StoredFile, for_the_ban_period, recognise};
pub use domain::delivery::{Delivery, Shares};
pub use domain::explain::{explain, explain_cross, name};
pub use domain::exposure::ExposureRate;
pub use domain::live::{ClientMargin, ClientPositions, Live, SampleMargin};
pub use domain::margin::{Gap, Margin, Missing, Parts, Prices, SegmentMargin, UnderlyingMargin, margin};
pub use domain::peak::{Peak, PeakOf, Peaks, SavedPeaks};
pub use domain::rates::{CashRate, CashRates, Rates, share_rates};
pub use domain::risk_file::{Commodity, ContractRisk, RiskFile};
pub use domain::sample::{Sample, SampleKind, SampleState};
pub use domain::span::Span;
