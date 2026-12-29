//! Market data module: receives what the exchanges send, and holds the newest price, volatility and Greeks of every
//! contract.

mod adapters;
mod application;
mod domain;

pub use adapters::formats::ExchangeFormats;
pub use adapters::multicast::Multicast;
pub use adapters::recording::PcapFile;
pub use adapters::saved_prices::SavedPrices;
pub use application::checking::{Agreement, Difference, Packet, Recording, RecordingReport, check_recording};
pub use application::feeds::Feeds;
pub use application::market::{GreeksReport, Kept, KeptIndex, KeptPrice, KeptRatio, KeptTrade, Market, Slot, Taken};
pub use application::ports::{FeedNetwork, PacketFormats, PacketReader, PacketSource, PriceStore};
pub use application::receiving::CurrentMarket;
pub use application::saving::Saving;
pub use domain::feed_address::{AddressError, FeedAddress};
pub use domain::news::{ContractName, Mark, News, Reading};
pub use domain::option_price::{Moment, Moves, Shock};
pub use domain::quote::{Greeks, NoGreeks, Quote, VolatilityFrom};
