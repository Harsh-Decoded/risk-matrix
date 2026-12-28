//! Market data module: receives what the exchanges send. Prices, IV and Greeks follow in phase 2.

mod adapters;
mod domain;
mod feeds;
mod ports;

pub use adapters::multicast::Multicast;
pub use domain::feed_address::{AddressError, FeedAddress};
pub use feeds::Feeds;
pub use ports::{FeedNetwork, PacketSource};
