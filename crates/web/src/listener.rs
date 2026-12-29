//! Connections of browsers, with and without HTTPS.

use std::net::SocketAddr;
use std::time::Duration;

use axum::extract::connect_info::Connected;
use axum::serve::{IncomingStream, Listener};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_rustls::server::TlsStream;

use crate::certificate::Certificate;

const HANDSHAKE_WITHIN: Duration = Duration::from_secs(10);

/// Gives out connections that are encrypted already. Each one is prepared in a task of its own, so a slow browser does
/// not hold up the others.
pub struct SafeListener {
    ready: mpsc::Receiver<(TlsStream<TcpStream>, SocketAddr)>,
    address: std::io::Result<SocketAddr>,
}

impl SafeListener {
    pub fn new(mut tcp: TcpListener, certificate: Certificate) -> Self {
        let address = Listener::local_addr(&tcp);
        let (give, ready) = mpsc::channel(256);
        tokio::spawn(async move {
            loop {
                // waits by itself after an error such as too many open files
                let (stream, peer) = Listener::accept(&mut tcp).await;
                let (certificate, give) = (certificate.clone(), give.clone());
                if give.is_closed() {
                    return;
                }
                tokio::spawn(async move {
                    match tokio::time::timeout(HANDSHAKE_WITHIN, certificate.acceptor.accept(stream)).await {
                        Ok(Ok(stream)) => {
                            // nobody takes it when the program is stopping
                            let _ = give.send((stream, peer)).await;
                        }
                        Ok(Err(problem)) => {
                            tracing::debug!(event = "browser.not_connected", %peer, %problem, "no safe connection")
                        }
                        Err(_) => tracing::debug!(event = "browser.not_connected", %peer, "took too long"),
                    }
                });
            }
        });
        Self { ready, address }
    }
}

impl Listener for SafeListener {
    type Io = TlsStream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        match self.ready.recv().await {
            Some(connection) => connection,
            // the task that fills the channel ends only with the program
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.address.as_ref().copied().map_err(|e| e.kind().into())
    }
}

/// Where the browser is.
#[derive(Clone, Copy, Debug)]
pub struct Peer(pub SocketAddr);

impl Connected<IncomingStream<'_, TcpListener>> for Peer {
    fn connect_info(stream: IncomingStream<'_, TcpListener>) -> Self {
        Self(*stream.remote_addr())
    }
}

impl Connected<IncomingStream<'_, SafeListener>> for Peer {
    fn connect_info(stream: IncomingStream<'_, SafeListener>) -> Self {
        Self(*stream.remote_addr())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::Router;
    use axum::extract::ConnectInfo;
    use axum::routing::get;
    use rustls_pki_types::ServerName;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_rustls::TlsConnector;
    use tokio_rustls::rustls::{ClientConfig, RootCertStore};

    use super::*;
    use crate::certificate::{CERTIFICATE, KEY};

    #[tokio::test]
    async fn c7_with_a_certificate_the_pages_are_encrypted() {
        let folder = std::env::temp_dir().join(format!("listener-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let made = rcgen::generate_simple_self_signed(["localhost".into()]).unwrap();
        std::fs::write(folder.join(CERTIFICATE), made.cert.pem()).unwrap();
        std::fs::write(folder.join(KEY), made.signing_key.serialize_pem()).unwrap();
        let certificate = Certificate::read(&folder).unwrap().unwrap();
        std::fs::remove_dir_all(&folder).unwrap();

        let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = tcp.local_addr().unwrap();
        let tell = async |ConnectInfo(Peer(from)): ConnectInfo<Peer>| from.ip().to_string();
        let service = Router::new().route("/", get(tell)).into_make_service_with_connect_info::<Peer>();
        tokio::spawn(axum::serve(SafeListener::new(tcp, certificate.clone()), service).into_future());

        // one that never says anything must not hold up the next one
        let _silent = TcpStream::connect(address).await.unwrap();
        let mut trusted = RootCertStore::empty();
        trusted.add(made.cert.der().clone()).unwrap();
        let provider = certificate.acceptor.config().crypto_provider().clone();
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(trusted)
            .with_no_client_auth();
        let stream = TcpStream::connect(address).await.unwrap();
        let name = ServerName::try_from("localhost").unwrap();
        let mut browser = TlsConnector::from(Arc::new(config)).connect(name, stream).await.unwrap();
        browser.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").await.unwrap();
        let mut answer = String::new();
        // the server may close without saying goodbye
        let _ = browser.read_to_string(&mut answer).await;
        assert!(answer.starts_with("HTTP/1.1 200") && answer.ends_with("127.0.0.1"), "{answer}");
    }
}
