use std::time::Duration;

use kernel::{Check, Segment, State};

/// What is known about one feed at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeedReading {
    pub problem: Option<String>,
    pub packets: u64,
    /// Packets the system threw away because they were not read in time.
    pub lost: u64,
    pub since_last_packet: Option<Duration>,
    /// For how long the segment has been trading while the feed listened. `None` outside trading hours.
    pub trading_for: Option<Duration>,
    pub unreadable: u64,
    /// `None` while no trading day is loaded.
    pub prices: Option<PricesTaken>,
    pub buffer_wanted: usize,
    pub buffer_granted: usize,
}

/// How the prices fit the loaded day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PricesTaken {
    pub taken: u64,
    pub unknown_contract: u64,
    pub other_day: u64,
}

const SILENT_AFTER: Duration = Duration::from_secs(30);
/// More unknown contracts than one in so many mean that the loaded day is not the one that is trading.
const FEW: u64 = 20;
/// The first prices of the morning say nothing about the whole.
const ENOUGH_TO_JUDGE: u64 = 1000;

/// The worst finding gives the state, and all of them are told.
pub fn judge(segment: Segment, r: &FeedReading) -> Check {
    let name = format!("{segment} prices");
    if let Some(problem) = &r.problem {
        return Check::new(name, State::Failed, format!("not receiving: {problem}"));
    }
    let mut findings = vec![flow(r)];
    findings.extend(r.prices.as_ref().map_or_else(
        || Some((State::Waiting, "prices are not used before a trading day is loaded".to_string())),
        |prices| fit(prices, r.trading_for.is_some()),
    ));
    if r.unreadable > 0 {
        findings.push((State::Warning, format!("{} messages could not be read", r.unreadable)));
    }
    if r.lost > 0 {
        findings.push((State::Warning, format!("{} packets lost, this server could not keep up", r.lost)));
    }
    if r.buffer_granted < r.buffer_wanted {
        let (granted, wanted) = (r.buffer_granted / 1024, r.buffer_wanted / 1024);
        let text =
            format!("receive buffer is {granted} KB instead of {wanted} KB, raise net.core.rmem_max on the server");
        findings.push((State::Warning, text));
    }
    let state = findings.iter().map(|(state, _)| *state).max().unwrap_or(State::Ok);
    let texts: Vec<String> = findings.into_iter().map(|(_, text)| text).collect();
    Check::new(name, state, texts.join("; "))
}

/// Silence is a failure only while the segment trades.
fn flow(r: &FeedReading) -> (State, String) {
    let silence = r.since_last_packet.unwrap_or(Duration::MAX);
    if let Some(trading_for) = r.trading_for
        && trading_for.min(silence) > SILENT_AFTER
    {
        let seconds = trading_for.min(silence).as_secs();
        return (State::Failed, format!("no packet for {seconds} seconds although the segment is trading"));
    }
    match r.since_last_packet {
        None => (State::Waiting, "listening, no packet yet".into()),
        Some(age) if age > SILENT_AFTER => {
            (State::Waiting, format!("{} packets, none for {} seconds", r.packets, age.as_secs()))
        }
        Some(_) => {
            let prices = r.prices.map(|p| format!(", {} prices", p.taken)).unwrap_or_default();
            (State::Ok, format!("receiving, {} packets{prices}", r.packets))
        }
    }
}

fn fit(p: &PricesTaken, trading: bool) -> Option<(State, String)> {
    if p.other_day > 0 {
        let state = if trading { State::Failed } else { State::Waiting };
        return Some((state, "prices are not used, because today's contracts are not loaded".into()));
    }
    let all = p.taken + p.unknown_contract;
    (all >= ENOUGH_TO_JUDGE && p.unknown_contract * FEW > all).then(|| {
        let text = format!(
            "{} of {all} prices are for contracts that the loaded day does not have, it may be an old one",
            p.unknown_contract
        );
        (State::Warning, text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn seconds(n: u64) -> Option<Duration> {
        Some(Duration::from_secs(n))
    }

    fn good() -> FeedReading {
        FeedReading {
            packets: 10,
            since_last_packet: seconds(1),
            trading_for: seconds(600),
            prices: Some(PricesTaken { taken: 5000, ..PricesTaken::default() }),
            buffer_wanted: 1024,
            buffer_granted: 1024,
            ..FeedReading::default()
        }
    }

    fn state(r: FeedReading) -> State {
        judge(Segment::Mcx, &r).state
    }

    #[test]
    fn each_condition_has_its_state() {
        assert_eq!(state(good()), State::Ok);
        assert_eq!(state(FeedReading { lost: 1, ..good() }), State::Warning);
        assert_eq!(state(FeedReading { unreadable: 1, ..good() }), State::Warning);
        assert_eq!(state(FeedReading { buffer_granted: 512, ..good() }), State::Warning);
        assert_eq!(state(FeedReading { prices: None, ..good() }), State::Waiting);
        assert_eq!(state(FeedReading { problem: Some("x".into()), ..good() }), State::Failed);
    }

    #[test]
    fn silence_for_30_seconds_is_a_failure_only_in_trading_hours() {
        let silent = |last, trading_for| FeedReading { since_last_packet: last, trading_for, ..good() };
        assert_eq!(state(silent(seconds(31), seconds(600))), State::Failed);
        assert_eq!(state(silent(None, seconds(31))), State::Failed);
        assert_eq!(state(silent(seconds(30), seconds(600))), State::Ok);
        assert_eq!(state(silent(seconds(5000), seconds(5))), State::Waiting, "the segment has only just opened");
        assert_eq!(state(silent(seconds(5000), None)), State::Waiting);
        assert_eq!(state(silent(None, None)), State::Waiting);
        let text = judge(Segment::Mcx, &silent(seconds(45), seconds(600))).detail;
        assert!(text.contains("no packet for 45 seconds"), "{text}");
    }

    #[test]
    fn prices_that_do_not_fit_the_loaded_day_are_told() {
        let with = |taken, unknown_contract, other_day| FeedReading {
            prices: Some(PricesTaken { taken, unknown_contract, other_day }),
            ..good()
        };
        assert_eq!(state(with(9_600, 400, 0)), State::Ok, "a few unknown contracts are usual");
        assert_eq!(state(with(9_000, 1_000, 0)), State::Warning);
        assert_eq!(state(with(1, 5, 0)), State::Ok, "too early to say");
        assert_eq!(state(with(0, 0, 1)), State::Failed);
        assert_eq!(state(FeedReading { trading_for: None, ..with(0, 0, 1) }), State::Waiting);
    }
}
