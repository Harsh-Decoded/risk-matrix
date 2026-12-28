use std::io;
use std::os::unix::net::UnixStream as BlockingStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hyper_util::rt::TokioIo;
use tokio::net::{UnixListener, UnixStream};
use tokio_stream::wrappers::UnixListenerStream;
use tonic::transport::{Channel, Endpoint, Uri};

use crate::traced::Asking;

/// To another program. Questions carry the trace number.
pub type Connection = Asking<Channel>;

/// Open the socket. The file of an earlier run is replaced, but never the socket of a program that still answers: two
/// cores at once would send every alert twice.
pub fn listen(socket: &Path) -> io::Result<UnixListenerStream> {
    if BlockingStream::connect(socket).is_ok() {
        let message = format!("another program already answers on {}", socket.display());
        return Err(io::Error::new(io::ErrorKind::AddrInUse, message));
    }
    match std::fs::remove_file(socket) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    UnixListener::bind(socket).map(UnixListenerStream::new)
}

/// Connects when first used and again after the other side restarted.
pub fn channel(socket: PathBuf) -> Connection {
    // the address is needed by the protocol but never used: the connector goes to the socket
    let endpoint = Endpoint::from_static("http://local").timeout(Duration::from_secs(3));
    Asking(endpoint.connect_with_connector_lazy(tower::service_fn(move |_: Uri| {
        let socket = socket.clone();
        async move { UnixStream::connect(socket).await.map(TokioIo::new) }
    })))
}
