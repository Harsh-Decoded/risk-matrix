//! One receiving thread per segment. A thread that ends is started again; the others never notice.

use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use kernel::{Check, Segment};

use crate::application::ports::FeedNetwork;
use crate::domain::feed_address::FeedAddress;
use crate::domain::feed_health::{FeedReading, judge};

/// No exchange sends larger packets than one UDP datagram can hold.
const LARGEST_PACKET: usize = 65_536;
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(30);

/// Written by the receiving thread, read by the main loop.
#[derive(Default)]
struct Counters {
    packets: AtomicU64,
    /// Milliseconds after the feed's start, plus one, so that zero means never.
    last_packet: AtomicU64,
    source_id: AtomicU64,
    buffer_wanted: AtomicUsize,
    buffer_granted: AtomicUsize,
}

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
    stop: Arc<AtomicBool>,
    feeds: Vec<Feed>,
}

impl Feeds {
    pub fn start(network: Arc<dyn FeedNetwork>, addresses: Vec<(Segment, FeedAddress)>) -> Self {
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
        let mut out = Self { network, stop: Arc::default(), feeds };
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
                feed.open(&self.network, &self.stop);
            }
            feed.settle(&lost);
        }
    }

    pub fn checks(&self) -> Vec<Check> {
        self.feeds.iter().map(|f| judge(f.segment, &f.reading())).collect()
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
    fn open(&mut self, network: &Arc<dyn FeedNetwork>, stop: &Arc<AtomicBool>) {
        let (network, stop, counters) = (Arc::clone(network), Arc::clone(stop), Arc::clone(&self.counters));
        let (address, started) = (self.address, self.started);
        let spawned = thread::Builder::new()
            .name(format!("feed-{}", self.segment.code()))
            .spawn(move || receive(&*network, &address, &counters, started, &stop));
        match spawned {
            Ok(thread) => {
                tracing::info!(segment = self.segment.code(), address = %self.address, "opening the feed");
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

    fn reading(&self) -> FeedReading {
        let c = &self.counters;
        let since_last_packet = c
            .last_packet
            .load(Ordering::Relaxed)
            .checked_sub(1)
            .map(|at| self.started.elapsed().saturating_sub(Duration::from_millis(at)));
        FeedReading {
            problem: self.problem.clone(),
            packets: c.packets.load(Ordering::Relaxed),
            lost: self.lost_before + self.lost_now,
            since_last_packet,
            buffer_wanted: c.buffer_wanted.load(Ordering::Relaxed),
            buffer_granted: c.buffer_granted.load(Ordering::Relaxed),
        }
    }
}

fn receive(
    network: &dyn FeedNetwork,
    address: &FeedAddress,
    counters: &Counters,
    started: Instant,
    stop: &AtomicBool,
) -> io::Result<()> {
    let mut source = network.open(address)?;
    counters.buffer_wanted.store(source.buffer_wanted(), Ordering::Relaxed);
    counters.buffer_granted.store(source.buffer_granted(), Ordering::Relaxed);
    counters.source_id.store(source.id(), Ordering::Relaxed);
    let mut buffer = vec![0u8; LARGEST_PACKET];
    while !stop.load(Ordering::Relaxed) {
        if source.receive(&mut buffer)?.is_some() {
            counters.packets.fetch_add(1, Ordering::Relaxed);
            counters.last_packet.store(started.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::PacketSource;
    use kernel::State;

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
        let mut feeds = Feeds::start(network, vec![(Segment::NseCash, address(1)), (Segment::Mcx, address(2))]);
        thread::sleep(Duration::from_millis(20));
        feeds.tend();
        thread::sleep(Duration::from_millis(200));
        feeds.tend();
        let checks = feeds.checks();
        assert_eq!(checks[0].state, State::Failed);
        assert!(checks[0].detail.contains(expected), "{}", checks[0].detail);
        assert_eq!(checks[1].state, State::Ok, "the other feed must not notice");

        thread::sleep(FIRST_RETRY);
        feeds.tend();
        thread::sleep(Duration::from_millis(200));
        feeds.tend();
        let back = &feeds.checks()[0];
        assert_eq!(back.state, State::Warning, "{}", back.detail);
        assert!(back.detail.contains("12 packets lost"), "losses of both sources count: {}", back.detail);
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
