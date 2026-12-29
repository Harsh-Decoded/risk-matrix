use std::fmt;

use tonic::{Code, Status};

/// Why there is no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoAnswer {
    /// Core says so, in words.
    Refused(String),
    /// Core cannot be asked, in words that follow its name.
    Away(String),
}

impl From<Status> for NoAnswer {
    fn from(e: Status) -> Self {
        match e.code() {
            Code::FailedPrecondition => Self::Refused(e.message().into()),
            _ => Self::Away(crate::problem(&e)),
        }
    }
}

impl fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::Refused(reason) | Self::Away(reason)) = self;
        f.write_str(reason)
    }
}
