//! Positions module: who holds what, what it is worth, and what it gained.

mod adapters;
mod application;
mod domain;

pub use adapters::broker_file::read as read_broker_file;
pub use adapters::closings::{
    ClientDay, ClientTotal, DayTotal, client_days, client_totals, closed_positions, closed_segments, count_client_days,
    day_totals, newest_closed, oldest_closed,
};
pub use adapters::database::{
    OpenedBy, delete_left_out_before, opened_by, opening_left_out, opening_load, opening_names, read_opening,
    store_opening,
};
pub use application::closing::{Closing, Due, close_segment, is_due};
pub use application::keeper::{Keeper, Positions};
pub use application::morning::{Before, Settled, before, compare_opening, expected_opening, settlements};
pub use domain::book::{Book, ClientBook, Holding};
pub use domain::broker_file::{BrokerLine, Layout};
pub use domain::closing::{ClosedClient, ClosedPosition, ClosedSegment, Gains, close};
pub use domain::comparison::{Compared, Comparison, Difference, Side};
pub use domain::ending::{Becomes, Settlement};
pub use domain::expected::{Expected, ExpectedLine};
pub use domain::figures::{Basis, Figures, Kind, Mark, Money, Sensitivity, Totals};
pub use domain::live::{HeldContract, Live, PositionView, TotalOf};
pub use domain::matching::{Former, LeftOut, Matching, Opened};
pub use domain::opening::{Booked, Opening, OpeningLine};
pub use domain::price::{PriceSource, ValuationPrice, previous_price, valuation_price};
