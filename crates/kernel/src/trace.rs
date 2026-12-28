//! One number for everything that belongs to one request or command, across all programs. Log lines carry it.

use std::cell::Cell;
use std::fmt;
use std::hash::{BuildHasher, RandomState};
use std::pin::pin;
use std::str::FromStr;
use std::sync::LazyLock;
use std::task::Poll;

/// Written as in the header `traceparent` of the W3C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraceId(u128);

#[derive(Debug, PartialEq, thiserror::Error)]
#[error("not a trace number")]
pub struct NoTraceId;

/// For work that no request started, such as receiving prices.
static OF_THIS_RUN: LazyLock<TraceId> = LazyLock::new(TraceId::new);

thread_local! {
    static CURRENT: Cell<Option<TraceId>> = const { Cell::new(None) };
}

impl TraceId {
    /// Different from every other one, but not secret.
    #[expect(clippy::new_without_default, reason = "a default is the same every time")]
    pub fn new() -> Self {
        // the standard library starts each of these with other random numbers
        let half = || u128::from(RandomState::new().hash_one(std::process::id()));
        Self((half() << 64 | half()).max(1))
    }

    pub fn current() -> Self {
        CURRENT.get().unwrap_or_else(|| *OF_THIS_RUN)
    }
}

impl fmt::Display for TraceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

impl FromStr for TraceId {
    type Err = NoTraceId;

    fn from_str(text: &str) -> Result<Self, NoTraceId> {
        let is_one = text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit());
        let number = u128::from_str_radix(text, 16).ok().filter(|n| is_one && *n != 0);
        number.map(Self).ok_or(NoTraceId)
    }
}

/// Puts the number back that was current before, also when the work crashes.
struct Restore(Option<TraceId>);

impl Drop for Restore {
    fn drop(&mut self) {
        CURRENT.set(self.0);
    }
}

/// Does the work with `id` as the current number, whichever threads it moves through. Tasks and threads that it starts do
/// not get the number.
pub async fn within<F: Future>(id: TraceId, work: F) -> F::Output {
    let mut work = pin!(work);
    std::future::poll_fn(|context| -> Poll<F::Output> {
        let _restore = Restore(CURRENT.replace(Some(id)));
        work.as_mut().poll(context)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::task::{Context, Waker};

    use super::*;

    #[test]
    fn only_the_work_itself_sees_its_number() {
        let (of_this_run, id) = (TraceId::current(), TraceId::new());
        let mut waited = false;
        let mut work = pin!(within(id, async {
            assert_eq!(TraceId::current(), id);
            std::future::poll_fn(
                |_| if std::mem::replace(&mut waited, true) { Poll::Ready(()) } else { Poll::Pending },
            )
            .await;
            TraceId::current()
        }));
        let mut context = Context::from_waker(Waker::noop());
        assert!(work.as_mut().poll(&mut context).is_pending());
        assert_eq!(TraceId::current(), of_this_run, "while the work waits");
        assert_eq!(work.as_mut().poll(&mut context), Poll::Ready(id));
        assert_eq!(TraceId::current(), of_this_run);
    }

    #[test]
    fn numbers_are_written_as_the_standard_says_and_read_again() {
        let id = TraceId::new();
        assert_ne!(id, TraceId::new());
        assert_eq!((id.to_string().len(), id.to_string().parse()), (32, Ok(id)));
        for bad in ["", "0", &"0".repeat(32), &"g".repeat(32), &format!("+{}", "1".repeat(31))] {
            assert_eq!(bad.parse::<TraceId>(), Err(NoTraceId), "{bad}");
        }
    }
}
