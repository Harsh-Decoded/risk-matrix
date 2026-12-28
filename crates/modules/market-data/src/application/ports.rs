//! What the feeds need from outside. Tests bring their own.

use std::collections::HashMap;
use std::io;

use kernel::Segment;

use crate::application::market::Kept;
use crate::domain::feed_address::FeedAddress;
use crate::domain::news::Reading;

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

/// Reads the packets of one line. Some exchanges refer to earlier packets, so every line has a reader of its own.
pub trait PacketReader: Send {
    /// Adds what the packet says to `out`. Damage is counted there and never ends the reading of later packets.
    fn read(&mut self, packet: &[u8], out: &mut Reading);
}

/// Holds today's prices over a restart.
pub trait PriceStore: Send + Sync {
    /// Takes the place of what was saved before. When it fails, that is still there.
    fn save(&self, kept: &Kept) -> io::Result<()>;

    /// `None` when nothing was saved yet.
    fn load(&self) -> io::Result<Option<Kept>>;
}

pub trait PacketFormats: Send + Sync {
    /// `Err` holds the reason in words.
    fn reader(&self, segment: Segment) -> Result<Box<dyn PacketReader>, String>;
}
