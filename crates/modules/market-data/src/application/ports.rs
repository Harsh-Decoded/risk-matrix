//! What the feeds need from the network. Tests bring their own.

use std::collections::HashMap;
use std::io;

use crate::domain::feed_address::FeedAddress;

pub trait FeedNetwork: Send + Sync {
    fn open(&self, address: &FeedAddress) -> io::Result<Box<dyn PacketSource>>;

    /// Packets thrown away by the system since each source was opened, by [`PacketSource::id`].
    fn lost_packets(&self) -> HashMap<u64, u64>;
}

pub trait PacketSource: Send {
    /// Waits a moment for the next packet. `None` when none came, so that the caller can look whether to stop.
    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<Option<usize>>;

    fn id(&self) -> u64;

    fn buffer_wanted(&self) -> usize;

    fn buffer_granted(&self) -> usize;
}
