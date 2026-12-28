//! The work of one receiving thread: from the packet to the price table.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

use jiff::Timestamp;
use kernel::Segment;
use tokio::sync::watch;

use crate::application::market::{Market, Taken};
use crate::application::ports::{FeedNetwork, PacketFormats};
use crate::domain::feed_address::FeedAddress;
use crate::domain::feed_health::PricesTaken;
use crate::domain::news::Reading;

/// The prices of the day that is loaded now. `None` before there is one.
pub type CurrentMarket = watch::Receiver<Option<Arc<Market>>>;

/// No exchange sends larger packets than one UDP datagram can hold.
const LARGEST_PACKET: usize = 65_536;

/// Written by the receiving thread, read by the main loop.
#[derive(Default)]
pub struct Counters {
    pub packets: AtomicU64,
    /// Milliseconds after the feed's start, plus one, so that zero means never.
    pub last_packet: AtomicU64,
    pub source_id: AtomicU64,
    pub buffer_wanted: AtomicUsize,
    pub buffer_granted: AtomicUsize,
    pub unreadable: AtomicU64,
    /// These three start again with every market.
    taken: AtomicU64,
    unknown_contract: AtomicU64,
    other_day: AtomicU64,
}

impl Counters {
    pub fn prices(&self) -> PricesTaken {
        PricesTaken {
            taken: self.taken.load(Ordering::Relaxed),
            unknown_contract: self.unknown_contract.load(Ordering::Relaxed),
            other_day: self.other_day.load(Ordering::Relaxed),
        }
    }

    fn start_market(&self) {
        for counter in [&self.taken, &self.unknown_contract, &self.other_day] {
            counter.store(0, Ordering::Relaxed);
        }
    }

    fn count(&self, taken: Taken) {
        let counter = match taken {
            Taken::Yes => &self.taken,
            Taken::UnknownContract => &self.unknown_contract,
            Taken::OtherDay => &self.other_day,
        };
        counter.fetch_add(1, Ordering::Relaxed);
    }
}

pub struct Receiving {
    pub segment: Segment,
    pub address: FeedAddress,
    pub network: Arc<dyn FeedNetwork>,
    pub formats: Arc<dyn PacketFormats>,
    pub market: CurrentMarket,
    pub counters: Arc<Counters>,
    pub counts_from: Instant,
    pub stop: Arc<AtomicBool>,
}

impl Receiving {
    /// Ends when it is told to stop, or with the problem that keeps it from receiving.
    pub fn run(mut self) -> io::Result<()> {
        let mut reader = self.formats.reader(self.segment).map_err(io::Error::other)?;
        let mut source = self.network.open(&self.address)?;
        let counters = &self.counters;
        counters.buffer_wanted.store(source.buffer_wanted(), Ordering::Relaxed);
        counters.buffer_granted.store(source.buffer_granted(), Ordering::Relaxed);
        counters.source_id.store(source.id(), Ordering::Relaxed);
        let mut market = self.market.borrow_and_update().clone();
        counters.start_market();
        let mut buffer = vec![0u8; LARGEST_PACKET];
        let mut reading = Reading::default();
        while !self.stop.load(Ordering::Relaxed) {
            let received = source.receive(&mut buffer)?;
            if self.market.has_changed().unwrap_or(false) {
                market = self.market.borrow_and_update().clone();
                counters.start_market();
            }
            let Some(length) = received else { continue };
            counters.packets.fetch_add(1, Ordering::Relaxed);
            counters.last_packet.store(self.counts_from.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);
            reading.clear();
            reader.read(&buffer[..length], &mut reading);
            counters.unreadable.fetch_add(reading.unreadable, Ordering::Relaxed);
            if let Some(market) = &market {
                let now = Timestamp::now();
                for news in &reading.news {
                    counters.count(market.take(self.segment, news, now));
                }
            }
        }
        Ok(())
    }
}
