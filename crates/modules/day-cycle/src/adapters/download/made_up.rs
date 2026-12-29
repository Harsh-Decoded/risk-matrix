//! The exchanges on this computer: a web server and a file server with certificates of their own.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aes::Aes256;
use aes::cipher::{Array, BlockCipherDecrypt, KeyInit};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rcgen::{
    BasicConstraints, Certificate, CertificateParams, CertifiedIssuer, CustomExtension, DnType, IsCa, KeyPair,
};
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::crypto::ring;
use tokio_rustls::rustls::{RootCertStore, ServerConfig};

use super::Secured;

/// The names that the made-up servers have certificates for.
const HOSTS: [&str; 5] =
    ["nsearchives.nseindia.com", "www.nseindia.com", "www.bseindia.com", "www.connect2nse.com", "files.example"];
const ISSUER_AT: &str = "http://certificates.example/between.crt";

pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("download-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a server has under an address: status, kind and content.
type Shelf = BTreeMap<String, (u16, &'static str, Vec<u8>)>;

#[derive(Default)]
struct Shared {
    shelf: Mutex<Shelf>,
    /// Every request and every command, in the order in which they came.
    heard: Mutex<Vec<String>>,
    /// Files that the file server stops sending in the middle.
    broken: Mutex<Vec<String>>,
    /// What the file server says to a wrong password instead of the usual. After an empty text it is gone.
    refusal: Mutex<Option<&'static str>>,
    /// What the file server says to any user, before a password comes.
    closed: Mutex<Option<&'static str>>,
    /// Web servers that take a request and never answer.
    silent: Mutex<Vec<String>>,
    /// Web servers that send one byte after the other.
    slow: Mutex<Vec<String>>,
}

pub struct Exchanges {
    shared: Arc<Shared>,
    root: CertificateDer<'static>,
    web: SocketAddr,
    plain: SocketAddr,
    files: SocketAddr,
}

/// How a server shows who it is.
#[derive(Clone, Copy, PartialEq)]
pub enum Shows {
    Everything,
    /// Without the certificate between its own and the root.
    OnlyItsOwn,
    AnEndedOne,
}

impl Exchanges {
    pub async fn open(shows: Shows) -> Self {
        let authority = |name: &str| {
            let mut params = CertificateParams::new([]).unwrap();
            params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
            params.distinguished_name.push(DnType::CommonName, name);
            params
        };
        let root = CertifiedIssuer::self_signed(authority("Root"), KeyPair::generate().unwrap()).unwrap();
        let between = CertifiedIssuer::signed_by(authority("Between"), KeyPair::generate().unwrap(), &root).unwrap();
        let key = KeyPair::generate().unwrap();
        let mut own = CertificateParams::new(HOSTS.map(String::from)).unwrap();
        own.custom_extensions.push(where_the_issuer_is(ISSUER_AT));
        if shows == Shows::AnEndedOne {
            own.not_after = rcgen::date_time_ymd(2020, 1, 1);
        }
        let own: Certificate = own.signed_by(&key, &between).unwrap();
        let mut chain = vec![own.der().clone()];
        if shows != Shows::OnlyItsOwn {
            chain.push(between.der().clone());
        }
        #[expect(deprecated, reason = "the program uses the same")]
        let provider = Arc::new(ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(chain, PrivateKeyDer::try_from(key.serialize_der()).unwrap())
            .unwrap();
        let acceptor = TlsAcceptor::from(Arc::new(config));

        let shared = Arc::new(Shared::default());
        let issuer = (200, "application/pkix-cert", between.der().to_vec());
        shared.shelf.lock().unwrap().insert(ISSUER_AT.trim_start_matches("http://").into(), issuer);
        let listen = async || TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (web, plain, files) = (listen().await, listen().await, listen().await);
        let addresses = [&web, &plain, &files].map(|l| l.local_addr().unwrap());

        let (state, tls) = (Arc::clone(&shared), acceptor.clone());
        tokio::spawn(async move {
            while let Ok((stream, _)) = web.accept().await {
                let (state, tls) = (Arc::clone(&state), tls.clone());
                tokio::spawn(async move {
                    if let Ok(stream) = tls.accept(stream).await {
                        answer(stream, &state).await;
                    }
                });
            }
        });
        let state = Arc::clone(&shared);
        tokio::spawn(async move {
            while let Ok((stream, _)) = plain.accept().await {
                answer(stream, &state).await;
            }
        });
        let state = Arc::clone(&shared);
        tokio::spawn(async move {
            while let Ok((stream, _)) = files.accept().await {
                if let Ok(stream) = acceptor.accept(stream).await {
                    serve_files(stream, &acceptor, &state).await;
                }
            }
        });
        let [web, plain, files] = addresses;
        Self { shared, root: root.der().clone(), web, plain, files }
    }

    /// Puts a file on a server. A web address is written without `https://`, a path on the file server as it is.
    pub fn publish(&self, address: &str, content: impl Into<Vec<u8>>) {
        self.publish_as(address, 200, "application/octet-stream", content);
    }

    pub fn publish_as(&self, address: &str, status: u16, kind: &'static str, content: impl Into<Vec<u8>>) {
        self.shared.shelf.lock().unwrap().insert(address.into(), (status, kind, content.into()));
    }

    /// What lies under a web address.
    pub fn published(&self, address: &str) -> Vec<u8> {
        self.shared.shelf.lock().unwrap()[address].2.clone()
    }

    /// The file server stops in the middle of this file.
    pub fn breaks_off(&self, path: &str) {
        self.shared.broken.lock().unwrap().push(path.into());
    }

    /// What the file server says to a wrong password from now on. After an empty text it is gone.
    pub fn refuses_with(&self, refusal: &'static str) {
        *self.shared.refusal.lock().unwrap() = Some(refusal);
    }

    /// What the file server says to any user from now on, before a password comes.
    pub fn is_closed_with(&self, words: Option<&'static str>) {
        *self.shared.closed.lock().unwrap() = words;
    }

    /// This web server takes a request and never answers.
    pub fn never_answers(&self, host: &str) {
        self.shared.silent.lock().unwrap().push(host.into());
    }

    /// This web server sends ten bytes in a second.
    pub fn is_slow(&self, host: &str) {
        self.shared.slow.lock().unwrap().push(host.into());
    }

    /// What was asked for since the last look.
    pub fn heard(&self) -> Vec<String> {
        std::mem::take(&mut *self.shared.heard.lock().unwrap())
    }

    /// The certificate that everything of these servers leads to, as a file.
    pub fn root(&self) -> String {
        format!("-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n", STANDARD.encode(&self.root))
    }

    /// Connections of a program that believes the root of these servers.
    pub fn secured(&self, kept: &Path) -> Secured {
        let mut roots = RootCertStore::empty();
        roots.add(self.root.clone()).unwrap();
        self.secured_with(roots, vec![], kept)
    }

    pub fn secured_with(&self, roots: RootCertStore, known: Vec<CertificateDer<'static>>, kept: &Path) -> Secured {
        let (web, plain, files) = (self.web, self.plain, self.files);
        let instead = move |_: &str, port: u16| match port {
            443 => web,
            80 => plain,
            990 => files,
            other => SocketAddr::from(([127, 0, 0, 1], other)),
        };
        Secured::with(roots, known, kept, Some(Box::new(instead))).unwrap()
    }
}

/// The extension that names the address of the certificate above, written byte by byte.
fn where_the_issuer_is(url: &str) -> CustomExtension {
    let within = |kind: u8, content: &[u8]| [&[kind, u8::try_from(content.len()).unwrap()], content].concat();
    let method = within(0x06, &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x02]);
    let one = within(0x30, &[method, within(0x86, url.as_bytes())].concat());
    CustomExtension::from_oid_content(&[1, 3, 6, 1, 5, 5, 7, 1, 1], within(0x30, &one))
}

/// Another one in every run, so that nobody takes it for a real one.
fn password() -> String {
    format!("made-up-{}", std::process::id())
}

fn key() -> [u8; 32] {
    std::array::from_fn(|n| n as u8)
}

/// The desk's login at NSE as a person writes it down.
pub fn nse_login() -> String {
    nse_login_with(&password())
}

pub fn nse_login_with(password: &str) -> String {
    format!("member code = 01234\nlogin = desk\npassword = {password}\nkey = {}\n", STANDARD.encode(key()))
}

pub fn mcx_login() -> String {
    mcx_login_with(&password())
}

pub fn mcx_login_with(password: &str) -> String {
    format!("server = files.example\nuser = desk\npassword = {password}\n")
}

fn decrypted(text: &str) -> String {
    let mut bytes = STANDARD.decode(text).unwrap();
    for block in bytes.as_chunks_mut::<16>().0 {
        let mut one = Array::from(*block);
        Aes256::new(&Array::from(key())).decrypt_block(&mut one);
        block.copy_from_slice(&one);
    }
    let fill = usize::from(*bytes.last().unwrap());
    bytes.truncate(bytes.len() - fill);
    String::from_utf8(bytes).unwrap()
}

async fn answer(stream: impl AsyncRead + AsyncWrite + Unpin, shared: &Shared) {
    let mut stream = BufReader::new(stream);
    let (mut path, mut host, mut token, mut length) = (String::new(), String::new(), String::new(), 0);
    let mut line = String::new();
    while stream.read_line(&mut line).await.is_ok_and(|n| n > 2) {
        if path.is_empty() {
            path = line.split(' ').nth(1).unwrap().to_string();
        } else if let Some((name, value)) = line.trim().split_once(": ") {
            match name.to_lowercase().as_str() {
                "host" => host = value.into(),
                "authorization" => token = value.into(),
                "content-length" => length = value.parse().unwrap(),
                _ => {}
            }
        }
        line.clear();
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).await.unwrap();
    let address = format!("{host}{path}");
    shared.heard.lock().unwrap().push(address.clone());

    if shared.silent.lock().unwrap().contains(&host) {
        std::future::pending::<()>().await;
    }

    let json = |text: &str| (200, "application/json", text.as_bytes().to_vec());
    let found = shared.shelf.lock().unwrap().get(&address).cloned();
    let is_sign_in = path.starts_with("/extranet-api/login");
    let (status, kind, content) = if is_sign_in && let Some(found) = found {
        found
    } else if is_sign_in {
        let said: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let is_ours = said["memberCode"] == "01234" && said["loginId"] == "desk";
        let is_right = is_ours && decrypted(said["password"].as_str().unwrap()) == password();
        json(if is_right { r#"{"token":"T1","responseCode":[601]}"# } else { r#"{"responseCode":[701]}"# })
    } else if path.starts_with("/extranet-api/") && token != "Bearer T1" {
        json(r#"{"responseCode":[802]}"#)
    } else if path.starts_with("/extranet-api/") {
        found.unwrap_or_else(|| json(r#"{"reponseCode":["714"]}"#))
    } else {
        found.unwrap_or((404, "text/html", b"<html>not found</html>".to_vec()))
    };
    let mut head = format!("HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n", content.len());
    if status == 302 {
        head += &format!("Location: {}\r\n", String::from_utf8_lossy(&content));
    }
    // a header over two lines, as NSE's site for members sends one
    head += "Content-Security-Policy: default-src 'self';\r\n\tobject-src 'self'\r\nConnection: close\r\n\r\n";
    let _ = stream.write_all(head.as_bytes()).await;
    if shared.slow.lock().unwrap().contains(&host) {
        for byte in &content {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if stream.write_all(&[*byte]).await.is_err() || stream.flush().await.is_err() {
                return;
            }
        }
    }
    let _ = stream.write_all(&content).await;
    let _ = stream.shutdown().await;
}

async fn serve_files(stream: impl AsyncRead + AsyncWrite + Unpin, tls: &TlsAcceptor, shared: &Shared) {
    let mut stream = BufReader::new(stream);
    let mut data = None;
    let mut line = String::new();
    let mut say = "220-Welcome\r\n220 ready".to_string();
    loop {
        if stream.write_all(format!("{say}\r\n").as_bytes()).await.is_err() || stream.flush().await.is_err() {
            return;
        }
        line.clear();
        if !stream.read_line(&mut line).await.is_ok_and(|n| n > 0) {
            return;
        }
        let (command, value) = line.trim_end().split_once(' ').unwrap_or((line.trim_end(), ""));
        if command != "PASS" {
            shared.heard.lock().unwrap().push(line.trim_end().to_string());
        }
        say = match command {
            "USER" => shared.closed.lock().unwrap().unwrap_or("331 password please").into(),
            "PASS" if value == password() => "230 signed in".into(),
            "PASS" => match *shared.refusal.lock().unwrap() {
                Some("") => return,
                refusal => refusal.unwrap_or("530 Login incorrect.").into(),
            },
            "PBSZ" | "PROT" | "TYPE" => "200 ok".into(),
            "EPSV" => {
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let port = listener.local_addr().unwrap().port();
                data = Some(listener);
                format!("229 Entering Extended Passive Mode (|||{port}|)")
            }
            "NLST" | "RETR" => {
                let content = {
                    let shelf = shared.shelf.lock().unwrap();
                    let within = |name: &&String| name.strip_prefix(value).is_some_and(|n| n.starts_with('/'));
                    match command {
                        "NLST" => Some(shelf.keys().filter(within).map(|n| format!("{n}\r\n")).collect::<String>())
                            .filter(|names| !names.is_empty())
                            .map(String::into_bytes),
                        _ => shelf.get(value).map(|(.., content)| content.clone()),
                    }
                };
                match content {
                    None => "550 No such file or directory".into(),
                    Some(content) => {
                        stream.write_all(b"150 here it comes\r\n").await.unwrap();
                        stream.flush().await.unwrap();
                        let (plain, _) = data.take().unwrap().accept().await.unwrap();
                        let mut secured = tls.accept(plain).await.unwrap();
                        let is_broken = shared.broken.lock().unwrap().iter().any(|b| b == value);
                        let part = if is_broken { &content[..content.len() / 2] } else { &content[..] };
                        secured.write_all(part).await.unwrap();
                        secured.shutdown().await.unwrap();
                        if is_broken { "426 connection closed".into() } else { "226 done".into() }
                    }
                }
            }
            _ => return,
        };
    }
}
