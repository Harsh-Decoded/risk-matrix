//! What the status page says about the copies of the database.

use jiff::{SignedDuration, Timestamp};
use kernel::{Check, State, ist};

use crate::domain::run::{Run, RunResult};

/// A copy is made every night, so an older one means that a night was missed.
const OLD_AFTER: SignedDuration = SignedDuration::from_hours(26);
/// Once a week, and a day to put right what went wrong.
const TEST_IS_OLD_AFTER: SignedDuration = SignedDuration::from_hours(8 * 24);

/// The newest run of a job that went well, and the newest of all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Newest {
    pub good: Option<Run>,
    pub last: Option<Run>,
}

impl Newest {
    /// The fault that nothing good has followed.
    fn problem(&self) -> Option<&Run> {
        self.last.as_ref().filter(|r| r.result == RunResult::Failed)
    }
}

pub fn copies(now: Timestamp, newest: &Newest, changes_follow: bool) -> Check {
    const NAME: &str = "Backup";
    let problem = newest.problem().map(|r| format!("; {} at {}", r.summary, moment(r.ended))).unwrap_or_default();
    let Some(good) = &newest.good else {
        return Check::new(NAME, State::Warning, format!("there is no copy of the database yet{problem}"));
    };
    let mut state = if good.result == RunResult::Fine { State::Ok } else { State::Warning };
    let mut detail = format!("copied at {}: {}", moment(good.started), good.summary);
    if now.duration_since(good.started) > OLD_AFTER {
        state = State::Warning;
        detail = format!("the newest copy is too old, {detail}");
    }
    if !changes_follow {
        state = State::Warning;
        detail += "; what has changed since is not being copied, see docker compose ps backup";
    }
    if !problem.is_empty() {
        state = State::Warning;
        detail += &problem;
    }
    Check::new(NAME, state, detail)
}

pub fn restore_test(now: Timestamp, newest: &Newest) -> Check {
    const NAME: &str = "Test of the backup";
    if let Some(problem) = newest.problem() {
        return Check::new(NAME, State::Warning, format!("{} at {}", problem.summary, moment(problem.ended)));
    }
    let Some(good) = &newest.good else {
        return Check::new(NAME, State::Waiting, "no copy has been restored to try it yet");
    };
    let when = moment(good.started);
    if now.duration_since(good.started) > TEST_IS_OLD_AFTER {
        return Check::new(
            NAME,
            State::Warning,
            format!("the last one was at {when}, and there should be one every week"),
        );
    }
    Check::new(NAME, State::Ok, format!("at {when}: {}", good.summary))
}

fn moment(at: Timestamp) -> String {
    ist::from_utc(at).strftime("%H:%M on %-d %b").to_string()
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Date, date};

    use super::*;
    use crate::domain::run::Job;

    const TUESDAY: Date = date(2026, 12, 29);

    fn run(day: Date, result: RunResult, summary: &str) -> Run {
        let at = ist::at(day, 2, 0);
        Run { job: Job::Backup, day: None, started: at, ended: at, result, summary: summary.into() }
    }

    fn good(run: Run) -> Newest {
        Newest { good: Some(run.clone()), last: Some(run) }
    }

    #[test]
    fn r32_an_old_copy_a_copy_on_this_server_and_a_fault_are_warnings() {
        let morning = ist::at(TUESDAY, 9, 0);
        let fresh = good(run(TUESDAY, RunResult::Fine, "2.1G"));
        let check = copies(morning, &fresh, true);
        assert_eq!((check.state, &check.detail[..]), (State::Ok, "copied at 02:00 on 29 Dec: 2.1G"));
        assert_eq!(copies(ist::at(date(2026, 12, 30), 4, 1), &fresh, true).state, State::Warning, "after 26 hours");
        assert_eq!(copies(morning, &good(run(TUESDAY, RunResult::Look, "on this server")), true).state, State::Warning);
        assert_eq!(copies(morning, &fresh, false).state, State::Warning, "the changes are not copied");
        assert_eq!(copies(morning, &Newest::default(), true).state, State::Warning);

        let fault = Some(run(TUESDAY, RunResult::Failed, "no copy could be made: the disk is full"));
        let after_it = copies(morning, &Newest { last: fault, ..fresh }, true);
        assert_eq!(after_it.state, State::Warning);
        assert!(
            after_it.detail.ends_with("; no copy could be made: the disk is full at 02:00 on 29 Dec"),
            "{after_it:?}"
        );
    }

    #[test]
    fn r32_a_failed_or_forgotten_restore_is_a_warning() {
        let morning = ist::at(TUESDAY, 9, 0);
        assert_eq!(restore_test(morning, &Newest::default()).state, State::Waiting);
        let week_ago = good(run(date(2026, 12, 22), RunResult::Fine, "all lines were read"));
        assert_eq!(restore_test(morning, &week_ago).state, State::Ok);
        assert_eq!(restore_test(ist::at(date(2026, 12, 30), 3, 0), &week_ago).state, State::Warning, "after 8 days");
        let failed = Newest { last: Some(run(TUESDAY, RunResult::Failed, "it cannot be restored")), ..week_ago };
        assert_eq!(restore_test(morning, &failed).state, State::Warning);
    }
}
