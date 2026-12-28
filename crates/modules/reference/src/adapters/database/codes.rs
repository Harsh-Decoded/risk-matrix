//! How the database writes the values of our enums.

use kernel::Segment;

use super::unexpected;
use crate::domain::calendar::Closure;
use crate::domain::client::ClientStatus;
use crate::domain::contract::{Side, UnderlyingKind};
use crate::domain::snapshot::DayState;

pub trait Code: Sized + Copy {
    fn code(self) -> &'static str;
    fn from_code(code: &str) -> Result<Self, sqlx::Error>;
}

macro_rules! codes {
    ($name:ident { $($value:ident = $code:literal),+ }) => {
        impl Code for $name {
            fn code(self) -> &'static str {
                match self { $(Self::$value => $code),+ }
            }

            fn from_code(code: &str) -> Result<Self, sqlx::Error> {
                match code {
                    $($code => Ok(Self::$value),)+
                    _ => Err(unexpected(stringify!($name), code)),
                }
            }
        }
    };
}

codes!(Closure { Full = "full", Morning = "morning", Evening = "evening" });
codes!(DayState { Closed = "closed", NotReady = "not_ready", ReadyWithGaps = "ready_with_gaps", Ready = "ready" });
codes!(UnderlyingKind { Index = "index", Share = "share", Commodity = "commodity", Currency = "currency" });
codes!(Side { Call = "call", Put = "put" });
codes!(ClientStatus { Open = "open", Pending = "pending", Closed = "closed" });

pub fn segment(code: &str) -> Result<Segment, sqlx::Error> {
    code.parse().map_err(|_| unexpected("a segment", code))
}
