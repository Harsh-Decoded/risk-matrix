//! gRPC between the containers, over local sockets in a shared folder. No network port is opened.

pub mod live;
pub mod margins;
mod no_answer;
mod node;
pub mod positions;
pub mod prices;
pub mod scenarios;
mod traced;
mod transport;

pub use no_answer::NoAnswer;
pub use node::{NodeService, StatusSource, ask_status, server as node_server};
pub use traced::Traced;
pub use transport::{Connection, channel, listen};

/// Why another program did not answer, in words that follow its name.
fn problem(e: &tonic::Status) -> String {
    if e.code() == tonic::Code::Unavailable {
        "is not running".into()
    } else {
        format!("does not answer: {}", e.message())
    }
}
