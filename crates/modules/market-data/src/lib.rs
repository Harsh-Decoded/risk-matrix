//! Market data module: receives what the exchanges send. Prices, IV and Greeks follow in phase 2.

mod adapters;
mod application;
mod domain;

pub use adapters::multicast::Multicast;
pub use application::feeds::Feeds;
pub use application::ports::{FeedNetwork, PacketSource};
pub use domain::feed_address::{AddressError, FeedAddress};
