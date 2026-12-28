use std::time::Duration;

use rmx_kernel::{Check, Segment, State};

/// What is known about one feed at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedReading {
    pub problem: Option<String>,
    pub packets: u64,
    /// Packets the system threw away because they were not read in time.
    pub lost: u64,
    pub since_last_packet: Option<Duration>,
    pub buffer_wanted: usize,
    pub buffer_granted: usize,
}

/// Silence is no failure here: outside trading hours it is normal, and the hours are not known to this rule.
const QUIET_AFTER: Duration = Duration::from_secs(30);

pub fn judge(segment: Segment, r: &FeedReading) -> Check {
    let name = format!("{segment} prices");
    if let Some(problem) = &r.problem {
        return Check::new(name, State::Failed, format!("not receiving: {problem}"));
    }
    let (mut state, mut detail) = match r.since_last_packet {
        None => (State::Waiting, "listening, no packet yet".to_string()),
        Some(age) if age > QUIET_AFTER => {
            (State::Waiting, format!("{} packets, none for {} seconds", r.packets, age.as_secs()))
        }
        Some(_) => (State::Ok, format!("receiving, {} packets", r.packets)),
    };
    if r.lost > 0 {
        state = State::Warning;
        detail += &format!("; {} packets lost, this server could not keep up", r.lost);
    }
    if r.buffer_granted < r.buffer_wanted {
        state = State::Warning;
        detail += &format!(
            "; receive buffer is {} KB instead of {} KB, raise net.core.rmem_max on the server",
            r.buffer_granted / 1024,
            r.buffer_wanted / 1024
        );
    }
    Check::new(name, state, detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading() -> FeedReading {
        FeedReading {
            problem: None,
            packets: 10,
            lost: 0,
            since_last_packet: Some(Duration::from_secs(1)),
            buffer_wanted: 1024,
            buffer_granted: 1024,
        }
    }

    #[test]
    fn each_condition_has_its_state() {
        let state = |r: FeedReading| judge(Segment::Mcx, &r).state;
        assert_eq!(state(reading()), State::Ok);
        assert_eq!(state(FeedReading { since_last_packet: None, ..reading() }), State::Waiting);
        assert_eq!(
            state(FeedReading { since_last_packet: Some(Duration::from_secs(90)), ..reading() }),
            State::Waiting
        );
        assert_eq!(state(FeedReading { lost: 1, ..reading() }), State::Warning);
        assert_eq!(state(FeedReading { buffer_granted: 512, ..reading() }), State::Warning);
        assert_eq!(state(FeedReading { problem: Some("x".into()), ..reading() }), State::Failed);
    }
}
