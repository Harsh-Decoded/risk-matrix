//! One receiving thread per segment. A thread that ends is started again; the others never notice.

use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use jiff::Timestamp;
use kernel::{Check, Segment, ist};

use crate::application::ports::{FeedNetwork, PacketFormats};
use crate::application::receiving::{Counters, CurrentMarket, Receiving};
use crate::domain::feed_address::FeedAddress;
use crate::domain::feed_health::{FeedReading, judge};

const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(30);

struct Feed {
    segment: Segment,
    address: FeedAddress,
    counters: Arc<Counters>,
    started: Instant,
    thread: Option<JoinHandle<io::Result<()>>>,
    problem: Option<String>,
    opened_at: Instant,
    retry_at: Instant,
    retry_after: Duration,
    /// Lost packets of earlier sources; the system counts from zero for each new one.
    lost_before: u64,
    lost_now: u64,
}

pub struct Feeds {
    network: Arc<dyn FeedNetwork>,
    formats: Arc<dyn PacketFormats>,
    market: CurrentMarket,
    stop: Arc<AtomicBool>,
    feeds: Vec<Feed>,
}

impl Feeds {
    /// The prices go into the newest `market`, from the next packet on when it changes.
    pub fn start(
        network: Arc<dyn FeedNetwork>,
        formats: Arc<dyn PacketFormats>,
        addresses: Vec<(Segment, FeedAddress)>,
        market: CurrentMarket,
    ) -> Self {
        let now = Instant::now();
        let feeds = addresses
            .into_iter()
            .map(|(segment, address)| Feed {
                segment,
                address,
                counters: Arc::default(),
                started: now,
                thread: None,
                problem: None,
                opened_at: now,
                retry_at: now,
                retry_after: FIRST_RETRY,
                lost_before: 0,
                lost_now: 0,
            })
            .collect();
        let mut out = Self { network, formats, market, stop: Arc::default(), feeds };
        out.tend();
        out
    }

    /// Called by the main loop: notices threads that ended and starts them again, each time a little later.
    pub fn tend(&mut self) {
        let lost = self.network.lost_packets();
        for feed in &mut self.feeds {
            if feed.thread.as_ref().is_some_and(JoinHandle::is_finished) {
                feed.ended();
            }
            if feed.thread.is_none() && Instant::now() >= feed.retry_at {
                feed.open(Receiving {
                    segment: feed.segment,
                    address: feed.address,
                    network: Arc::clone(&self.network),
                    formats: Arc::clone(&self.formats),
                    market: self.market.clone(),
                    counters: Arc::clone(&feed.counters),
                    counts_from: feed.started,
                    stop: Arc::clone(&self.stop),
                });
            }
            feed.settle(&lost);
        }
    }

    pub fn checks(&self) -> Vec<Check> {
        let now = Timestamp::now();
        let market = self.market.borrow().clone();
        let trading_since = |segment| {
            let hours = market.as_ref()?.day().calendar.hours(segment, ist::from_utc(now).date())?;
            hours.contain(now).then(|| Duration::try_from(now.duration_since(hours.open)).unwrap_or_default())
        };
        self.feeds.iter().map(|f| judge(f.segment, &f.reading(trading_since(f.segment), market.is_some()))).collect()
    }
}

/// Threads look at the flag twice a second, so this returns quickly.
impl Drop for Feeds {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for thread in self.feeds.iter_mut().filter_map(|f| f.thread.take()) {
            let _ = thread.join();
        }
    }
}

impl Feed {
    fn open(&mut self, receiving: Receiving) {
        let spawned =
            thread::Builder::new().name(format!("feed-{}", self.segment.code())).spawn(move || receiving.run());
        match spawned {
            Ok(thread) => {
                tracing::info!(event = "feed.opening", segment = self.segment.code(), address = %self.address, "opening the feed");
                self.opened_at = Instant::now();
                self.thread = Some(thread);
            }
            Err(e) => self.failed(e.to_string()),
        }
    }

    fn ended(&mut self) {
        let problem = match self.thread.take().map(JoinHandle::join) {
            Some(Err(_)) => "the receiving thread crashed".to_string(),
            Some(Ok(Err(e))) => e.to_string(),
            _ => "the receiving thread ended".to_string(),
        };
        if self.opened_at.elapsed() > LAST_RETRY {
            self.retry_after = FIRST_RETRY;
        }
        self.failed(problem);
    }

    fn failed(&mut self, problem: String) {
        self.lost_before += std::mem::take(&mut self.lost_now);
        self.counters.source_id.store(0, Ordering::Relaxed);
        self.retry_at = Instant::now() + self.retry_after;
        tracing::error!(
            event = "feed.stopped",
            segment = self.segment.code(),
            problem,
            retry_secs = self.retry_after.as_secs(),
            "feed stopped"
        );
        self.retry_after = (self.retry_after * 2).min(LAST_RETRY);
        self.problem = Some(problem);
    }

    /// An earlier problem is over once the source is open.
    fn settle(&mut self, lost: &HashMap<u64, u64>) {
        let id = self.counters.source_id.load(Ordering::Relaxed);
        if self.thread.is_some() && id != 0 {
            self.lost_now = lost.get(&id).copied().unwrap_or(self.lost_now);
            self.problem = None;
        }
    }

    fn reading(&self, trading_since: Option<Duration>, has_day: bool) -> FeedReading {
        let c = &self.counters;
        let since_last_packet = c.last_packet.load(Ordering::Relaxed).checked_sub(1);
        FeedReading {
            problem: self.problem.clone(),
            packets: c.packets.load(Ordering::Relaxed),
            lost: self.lost_before + self.lost_now,
            since_last_packet: since_last_packet
                .map(|at| self.started.elapsed().saturating_sub(Duration::from_millis(at))),
            trading_for: trading_since.map(|open| open.min(self.started.elapsed())),
            unreadable: c.unreadable.load(Ordering::Relaxed),
            prices: has_day.then(|| c.prices()),
            buffer_wanted: c.buffer_wanted.load(Ordering::Relaxed),
            buffer_granted: c.buffer_granted.load(Ordering::Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::atomic::AtomicU64;

    use kernel::State;
    use tokio::sync::watch;

    use super::*;
    use crate::application::market::Market;
    use crate::application::market::tests::day_long_ago;
    use crate::application::ports::{PacketReader, PacketSource};
    use crate::domain::news::{Mark, News, Reading};

    /// Every packet holds one trade of a contract that nobody has loaded, and one damaged message.
    struct OneTrade;

    impl PacketFormats for OneTrade {
        fn reader(&self, segment: Segment) -> Result<Box<dyn PacketReader>, String> {
            if segment == Segment::Mcx { Err("the list of messages is missing".into()) } else { Ok(Box::new(Self)) }
        }
    }

    impl PacketReader for OneTrade {
        fn read(&mut self, _: &[u8], out: &mut Reading) {
            out.news.push(News::Trade { token: 1, price: 1.into(), mark: Mark::Quantity(1) });
            out.unreadable += 1;
        }
    }

    /// The first source of NSE cash fails, or crashes its thread; every other one delivers.
    struct Unsteady {
        opened: AtomicU64,
        crash: bool,
    }

    struct Source {
        id: u64,
        fails: bool,
        crash: bool,
    }

    impl FeedNetwork for Unsteady {
        fn open(&self, address: &FeedAddress) -> io::Result<Box<dyn PacketSource>> {
            let nth = if address.port == 1 { self.opened.fetch_add(1, Ordering::SeqCst) } else { 100 };
            Ok(Box::new(Source { id: nth + 1, fails: nth == 0, crash: self.crash }))
        }

        fn lost_packets(&self) -> HashMap<u64, u64> {
            HashMap::from([(1, 5), (2, 7), (101, 0)])
        }
    }

    impl PacketSource for Source {
        fn receive(&mut self, _: &mut [u8]) -> io::Result<Option<usize>> {
            thread::sleep(Duration::from_millis(50));
            match (self.fails, self.crash) {
                (true, true) => panic!("a decoder bug"),
                (true, false) => Err(io::Error::other("line down")),
                _ => Ok(Some(1)),
            }
        }

        fn id(&self) -> u64 {
            self.id
        }

        fn buffer_wanted(&self) -> usize {
            1
        }

        fn buffer_granted(&self) -> usize {
            1
        }
    }

    fn run(crash: bool, expected: &str) {
        let address = |port| FeedAddress { port, ..FeedAddress::sample() };
        let network = Arc::new(Unsteady { opened: AtomicU64::new(0), crash });
        let lines = vec![(Segment::NseCash, address(1)), (Segment::BseCash, address(2))];
        let (_day, no_day) = watch::channel(None);
        let mut feeds = Feeds::start(network, Arc::new(OneTrade), lines, no_day);
        thread::sleep(Duration::from_millis(20));
        feeds.tend();
        thread::sleep(Duration::from_millis(200));
        feeds.tend();
        let checks = feeds.checks();
        assert_eq!(checks[0].state, State::Failed);
        assert!(checks[0].detail.contains(expected), "{}", checks[0].detail);
        assert!(checks[1].detail.contains("receiving"), "the other feed must not notice: {}", checks[1].detail);

        thread::sleep(FIRST_RETRY);
        feeds.tend();
        thread::sleep(Duration::from_millis(200));
        feeds.tend();
        let back = &feeds.checks()[0];
        assert_eq!(back.state, State::Warning, "{}", back.detail);
        assert!(back.detail.contains("12 packets lost"), "losses of both sources count: {}", back.detail);
    }

    #[test]
    fn a_line_that_cannot_be_read_fails_alone_and_says_why() {
        let network = Arc::new(Unsteady { opened: AtomicU64::new(1), crash: false });
        let lines = vec![(Segment::Mcx, FeedAddress::sample()), (Segment::BseCash, FeedAddress::sample())];
        let (_day, no_day) = watch::channel(None);
        let mut feeds = Feeds::start(network, Arc::new(OneTrade), lines, no_day);
        thread::sleep(Duration::from_millis(200));
        feeds.tend();
        let checks = feeds.checks();
        assert_eq!(checks[0].state, State::Failed);
        assert!(checks[0].detail.contains("the list of messages is missing"), "{}", checks[0].detail);
        assert!(checks[1].detail.contains("messages could not be read"), "{}", checks[1].detail);
    }

    #[test]
    fn prices_go_into_the_newest_day() {
        let network = Arc::new(Unsteady { opened: AtomicU64::new(1), crash: false });
        let (day, newest) = watch::channel(None);
        let feeds = Feeds::start(network, Arc::new(OneTrade), vec![(Segment::NseCash, FeedAddress::sample())], newest);
        thread::sleep(Duration::from_millis(200));
        assert!(feeds.checks()[0].detail.contains("before a trading day is loaded"), "{}", feeds.checks()[0].detail);
        day.send_replace(Some(Arc::new(Market::new(day_long_ago()))));
        thread::sleep(Duration::from_millis(200));
        assert!(feeds.checks()[0].detail.contains("today's contracts are not loaded"), "{}", feeds.checks()[0].detail);
    }

    #[test]
    fn a_line_that_fails_comes_back_alone() {
        run(false, "line down");
    }

    #[test]
    fn a_crash_stays_inside_its_thread() {
        run(true, "crashed");
    }
}
