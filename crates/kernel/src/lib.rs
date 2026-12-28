//! Words every module shares. Pure: no files, no network, no database.

pub mod health;
pub mod ist;
pub mod segment;
pub mod trace;

pub use health::{Check, NodeStatus, State};
pub use segment::{Exchange, Segment};
pub use trace::TraceId;
