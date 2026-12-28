//! Market data module: receives what the exchanges send, and holds the newest price, volatility and Greeks of every
//! contract.

mod adapters;
mod application;
mod domain;

pub use adapters::formats::ExchangeFormats;
pub use adapters::multicast::Multicast;
pub use application::feeds::Feeds;
pub use application::market::{GreeksReport, Kept, KeptIndex, KeptPrice, KeptRatio, KeptTrade, Market, Slot, Taken};
pub use application::ports::{FeedNetwork, PacketFormats, PacketReader, PacketSource};
pub use application::receiving::CurrentMarket;
pub use domain::feed_address::{AddressError, FeedAddress};
pub use domain::news::{ContractName, Mark, News, Reading};
pub use domain::quote::{Greeks, NoGreeks, Quote, VolatilityFrom};
