//! gRPC between the containers, over local sockets in a shared folder. No network port is opened.

mod node;
mod transport;

pub use node::{NodeService, StatusSource, ask_status, server as node_server};
pub use transport::{channel, listen};
