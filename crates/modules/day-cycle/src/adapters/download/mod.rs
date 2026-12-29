//! Fetches files from the exchanges.

mod certificates;
mod ftps;
mod http;
#[cfg(test)]
pub mod made_up;
pub mod mcx_members;
pub mod nse_members;
mod secured;
pub mod web;

pub use secured::Secured;

/// Many times the largest file of an exchange, packed.
const LARGEST: u64 = 512 << 20;

/// Why there is no file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Fault {
    /// The other side answered, and does not have it now.
    #[error("{0}")]
    NotThere(String),
    #[error("the sign-in was refused: {why}")]
    Refused {
        why: String,
        /// The login is wrong, so waiting does not help.
        is_wrong: bool,
    },
    /// No answer, or one that makes no sense. It says nothing about the file.
    #[error("{0}")]
    Broken(String),
    /// Something has come, and it is not the file or not a whole one.
    #[error("{0}")]
    Unusable(String),
    /// Its turn did not come, because the connection broke at another file.
    #[error("{0}")]
    NotAsked(String),
}

impl Fault {
    fn broken(what: &str, problem: impl std::fmt::Display) -> Self {
        Self::Broken(format!("{what}: {problem}"))
    }
}
