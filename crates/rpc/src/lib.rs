//! gRPC between the containers, over local sockets in a shared folder. No network port is opened.

mod node;
pub mod prices;
mod transport;

pub use node::{NodeService, StatusSource, ask_status, server as node_server};
pub use transport::{channel, listen};

/// Why another program did not answer, in words that follow its name.
fn problem(e: &tonic::Status) -> String {
    if e.code() == tonic::Code::Unavailable {
        "is not running".into()
    } else {
        format!("does not answer: {}", e.message())
    }
}
