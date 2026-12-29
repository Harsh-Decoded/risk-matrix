//! Connections on which the other side has shown a certificate that holds.

use std::collections::BTreeSet;
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, ServerName, UnixTime};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::client::WebPkiServerVerifier;
use tokio_rustls::rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use tokio_rustls::rustls::crypto::{CryptoProvider, ring};
use tokio_rustls::rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error, RootCertStore, SignatureScheme,
};

use super::Fault;
use super::http::{self, Request};

const CONNECT_WITHIN: Duration = Duration::from_secs(20);
/// A certificate is a few kilobytes.
const LARGEST_CERTIFICATE: u64 = 64 << 10;
/// Certificates between a server's own and the root.
const LONGEST_CHAIN: usize = 4;

/// Opens connections, and knows whom to believe.
pub struct Secured {
    connector: TlsConnector,
    checks: Arc<Checks>,
    /// Certificates that servers left out, from the last time.
    kept: PathBuf,
    /// Where a connection goes instead of to the host and port that it is for.
    instead: Option<Instead>,
}

pub type Instead = Box<dyn Fn(&str, u16) -> SocketAddr + Send + Sync>;

impl Secured {
    /// `roots` is the list of the system, `own` a folder with certificates that the desk believes besides, and `kept` a
    /// folder of our own.
    pub fn new(roots: &Path, own: &Path, kept: &Path) -> Result<Self, String> {
        let mut store = RootCertStore::empty();
        let system = read(roots).map_err(|e| format!("{}: {e}", roots.display()))?;
        store.add_parsable_certificates(system);
        for (name, certificates) in folder(own)? {
            for certificate in certificates {
                store.add(certificate).map_err(|e| format!("certificate {name}: {e}"))?;
            }
        }
        // one that is damaged is fetched again
        let known = folder(kept).unwrap_or_default().into_iter().flat_map(|(_, all)| all).collect();
        Self::with(store, known, kept, None)
    }

    pub(super) fn with(
        roots: RootCertStore,
        known: Vec<CertificateDer<'static>>,
        kept: &Path,
        instead: Option<Instead>,
    ) -> Result<Self, String> {
        #[expect(deprecated, reason = "the other library needs a licence that is not on the list, see K-60")]
        let provider = Arc::new(ring::default_provider());
        let inner = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), Arc::clone(&provider))
            .build()
            .map_err(|e| format!("the list of certificates cannot be used: {e}"))?;
        let checks = Arc::new(Checks {
            inner,
            provider: Arc::clone(&provider),
            known: Mutex::new(known),
            left_out: Mutex::default(),
        });
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .dangerous()
            // it does everything that the usual one does, see `Checks`
            .with_custom_certificate_verifier(Arc::clone(&checks) as Arc<dyn ServerCertVerifier>)
            .with_no_client_auth();
        Ok(Self { connector: TlsConnector::from(Arc::new(config)), checks, kept: kept.to_path_buf(), instead })
    }

    pub async fn connect(&self, host: &str, port: u16) -> Result<TlsStream<TcpStream>, Fault> {
        for _ in 0..LONGEST_CHAIN {
            let plain = self.plain(host, port).await?;
            match self.over(host, plain).await {
                // one can come from another server, and is asked for without a secured connection
                Err(_) if Box::pin(self.find_left_out(host)).await => {}
                result => return result,
            }
        }
        Err(Fault::broken(host, "its certificate has too many others above it"))
    }

    /// Secures a connection that is open already.
    pub async fn over(&self, host: &str, plain: TcpStream) -> Result<TlsStream<TcpStream>, Fault> {
        let name = ServerName::try_from(host.to_string());
        let name = name.map_err(|_| Fault::broken(host, "this is no name of a server"))?;
        match tokio::time::timeout(CONNECT_WITHIN, self.connector.connect(name, plain)).await {
            Ok(Ok(stream)) => Ok(stream),
            Ok(Err(e)) => Err(Fault::broken(host, in_words(&e))),
            Err(_) => Err(Fault::broken(host, "it does not answer")),
        }
    }

    pub async fn plain(&self, host: &str, port: u16) -> Result<TcpStream, Fault> {
        let connecting = async {
            match &self.instead {
                Some(instead) => TcpStream::connect(instead(host, port)).await,
                None => TcpStream::connect((host, port)).await,
            }
        };
        match tokio::time::timeout(CONNECT_WITHIN, connecting).await {
            Ok(Ok(stream)) => Ok(stream),
            Ok(Err(e)) => Err(Fault::broken(host, format!("no connection: {e}"))),
            Err(_) => Err(Fault::broken(host, "no connection: it does not answer")),
        }
    }

    /// Fetches the certificates that the last check has missed, and says whether there is a new one.
    async fn find_left_out(&self, host: &str) -> bool {
        let mut found = false;
        let addresses = std::mem::take(&mut *lock(&self.checks.left_out));
        for url in addresses {
            let certificate = match self.certificate(&url).await {
                Ok(certificate) => certificate,
                Err(problem) => {
                    tracing::warn!(event = "download.no_certificate", host, url, %problem, "a certificate cannot be fetched");
                    continue;
                }
            };
            if lock(&self.checks.known).contains(&certificate) {
                continue;
            }
            if let Err(problem) = self.keep(&certificate) {
                tracing::warn!(event = "download.certificate_not_kept", host, %problem, "a certificate cannot be kept");
            }
            lock(&self.checks.known).push(certificate);
            found = true;
        }
        found
    }

    /// Without a secured connection, as these addresses are made for. What comes is believed only when it leads to a root.
    async fn certificate(&self, url: &str) -> Result<CertificateDer<'static>, Fault> {
        let answer = http::ask(self, Request::get(url)).await?;
        let bytes = http::read(answer, LARGEST_CERTIFICATE).await?;
        match CertificateDer::from_pem_slice(&bytes) {
            Ok(certificate) => Ok(certificate),
            Err(_) => Ok(CertificateDer::from(bytes)),
        }
    }

    fn keep(&self, certificate: &CertificateDer<'_>) -> io::Result<()> {
        std::fs::create_dir_all(&self.kept)?;
        let name: String = Sha256::digest(certificate).iter().take(8).map(|b| format!("{b:02x}")).collect();
        std::fs::write(self.kept.join(format!("{name}.crt")), certificate)
    }
}

/// The certificates in a file, which can be in either of the two common forms.
fn read(path: &Path) -> Result<Vec<CertificateDer<'static>>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if !bytes.starts_with(b"\x30") {
        let all: Result<Vec<_>, _> = CertificateDer::pem_slice_iter(&bytes).collect();
        return match all {
            Ok(all) if !all.is_empty() => Ok(all),
            Ok(_) => Err("there is no certificate in it".into()),
            Err(e) => Err(format!("it cannot be read: {e}")),
        };
    }
    Ok(vec![CertificateDer::from(bytes)])
}

type Named = (String, Vec<CertificateDer<'static>>);

/// By file name. A folder that does not exist has none.
fn folder(path: &Path) -> Result<Vec<Named>, String> {
    let entries = match std::fs::read_dir(path) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let mut out = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if !name.starts_with('.') && path.is_file() {
            let certificates = read(&path).map_err(|e| format!("certificate {name}: {e}"))?;
            out.push((name, certificates));
        }
    }
    out.sort_by(|(a, _), (b, _)| a.cmp(b));
    Ok(out)
}

/// The usual check, against the known roots and with the name and the dates. Some servers leave out the certificates
/// between their own and the root. The check then notes where these are, and is asked again when they are there.
#[derive(Debug)]
struct Checks {
    inner: Arc<WebPkiServerVerifier>,
    provider: Arc<CryptoProvider>,
    /// Nobody believes them for being here: they only help to find the way to a root.
    known: Mutex<Vec<CertificateDer<'static>>>,
    /// Addresses of what was missing.
    left_out: Mutex<BTreeSet<String>>,
}

impl ServerCertVerifier for Checks {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let mut between = intermediates.to_vec();
        between.extend(lock(&self.known).iter().cloned());
        let result = self.inner.verify_server_cert(end_entity, &between, server_name, ocsp_response, now);
        if let Err(Error::InvalidCertificate(CertificateError::UnknownIssuer)) = &result {
            let all = std::iter::once(end_entity).chain(&between);
            lock(&self.left_out).extend(all.filter_map(|c| address_of_issuer(c)));
        }
        result
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.inner.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.inner.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

/// Where a certificate says that the one above it can be fetched.
fn address_of_issuer(certificate: &[u8]) -> Option<String> {
    // the object identifier 1.3.6.1.5.5.7.48.2, and after it a text of the kind "address"
    const ISSUERS: [u8; 11] = [0x06, 0x08, 0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x02, 0x86];
    let at = certificate.windows(ISSUERS.len()).position(|w| w == ISSUERS)? + ISSUERS.len();
    let length = usize::from(*certificate.get(at)?);
    let url = std::str::from_utf8(certificate.get(at + 1..at + 1 + length)?).ok()?;
    is_public(url).then(|| url.to_string())
}

/// Nobody has checked yet who wrote the address, so it must not lead to a machine in our own network.
fn is_public(url: &str) -> bool {
    let host = url.strip_prefix("http://").and_then(|rest| rest.split('/').next()).unwrap_or_default();
    host.contains('.')
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        && host.rsplit('.').next().is_some_and(|last| last.len() > 1 && last.bytes().all(|b| b.is_ascii_alphabetic()))
        && !["local", "internal", "localdomain", "lan"].iter().any(|own| host.ends_with(&format!(".{own}")))
}

fn in_words(problem: &io::Error) -> String {
    let certificate = problem.get_ref().and_then(|e| e.downcast_ref::<Error>());
    match certificate {
        Some(Error::InvalidCertificate(CertificateError::UnknownIssuer)) => {
            "nobody we know has signed its certificate".into()
        }
        Some(Error::InvalidCertificate(CertificateError::Expired | CertificateError::ExpiredContext { .. })) => {
            "its certificate has ended".into()
        }
        Some(Error::InvalidCertificate(
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. },
        )) => "its certificate is for another server".into(),
        _ => format!("no secured connection: {problem}"),
    }
}

fn lock<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use rcgen::{CertificateParams, KeyPair};

    use super::super::made_up::{Exchanges, Folder, Shows};
    use super::super::web;
    use super::*;

    const FILE: &str = "nsearchives.nseindia.com/content/a.csv";

    async fn fetched(secured: &Secured, folder: &Folder) -> Result<String, Fault> {
        let to = folder.0.join("a.csv");
        web::fetch(secured, &format!("https://{FILE}"), &to).await?;
        Ok(std::fs::read_to_string(to).unwrap())
    }

    #[tokio::test]
    async fn r25_a_certificate_that_nobody_we_know_has_signed_is_refused() {
        let (exchanges, folder) = (Exchanges::open(Shows::Everything).await, Folder::new());
        exchanges.publish(FILE, "x");
        assert_eq!(fetched(&exchanges.secured(&folder.0), &folder).await, Ok("x".into()));
        exchanges.heard();

        let mut others = RootCertStore::empty();
        let stranger = CertificateParams::new([]).unwrap().self_signed(&KeyPair::generate().unwrap()).unwrap();
        others.add(stranger.der().clone()).unwrap();
        let secured = exchanges.secured_with(others, vec![], &folder.0);
        let problem = fetched(&secured, &folder).await.unwrap_err();
        assert_eq!(
            problem,
            Fault::Broken("nsearchives.nseindia.com: nobody we know has signed its certificate".into())
        );
        assert!(!exchanges.heard().iter().any(|h| h == FILE), "nothing was asked for");
    }

    #[tokio::test]
    async fn r25_a_certificate_for_another_server_or_one_that_has_ended_is_refused() {
        let folder = Folder::new();
        let exchanges = Exchanges::open(Shows::Everything).await;
        let problem = exchanges.secured(&folder.0).connect("elsewhere.example", 443).await.unwrap_err();
        assert_eq!(problem.to_string(), "elsewhere.example: its certificate is for another server");
        let exchanges = Exchanges::open(Shows::AnEndedOne).await;
        let problem = fetched(&exchanges.secured(&folder.0), &folder).await.unwrap_err();
        assert_eq!(problem.to_string(), "nsearchives.nseindia.com: its certificate has ended");
    }

    #[tokio::test]
    async fn a_certificate_that_the_server_left_out_is_fetched_once_and_kept() {
        let (exchanges, folder) = (Exchanges::open(Shows::OnlyItsOwn).await, Folder::new());
        exchanges.publish(FILE, "x");
        let kept = folder.0.join("certificates");
        let secured = exchanges.secured(&kept);
        assert_eq!(fetched(&secured, &folder).await, Ok("x".into()));
        assert_eq!(fetched(&secured, &folder).await, Ok("x".into()));
        assert_eq!(exchanges.heard(), ["certificates.example/between.crt", FILE, FILE]);

        // after a new start it is read from the folder
        let known: Vec<_> = super::folder(&kept).unwrap().into_iter().flat_map(|(_, all)| all).collect();
        assert_eq!(known.len(), 1);
        let mut roots = RootCertStore::empty();
        roots.add(known[0].clone()).unwrap();
        let secured = exchanges.secured_with(roots, vec![], &kept);
        assert_eq!(fetched(&secured, &folder).await, Ok("x".into()), "a certificate from the desk's own folder");
        assert_eq!(exchanges.heard(), [FILE]);
    }

    #[test]
    fn certificates_are_read_in_both_forms_and_a_bad_file_is_named() {
        let folder = Folder::new();
        let one = CertificateParams::new([]).unwrap().self_signed(&KeyPair::generate().unwrap()).unwrap();
        std::fs::write(folder.0.join("a.pem"), one.pem().repeat(2)).unwrap();
        std::fs::write(folder.0.join("b.crt"), one.der()).unwrap();
        let all = super::folder(&folder.0).unwrap();
        assert_eq!(all.iter().map(|(name, c)| (&name[..], c.len())).collect::<Vec<_>>(), [("a.pem", 2), ("b.crt", 1)]);
        std::fs::write(folder.0.join("c.pem"), "hello").unwrap();
        assert_eq!(super::folder(&folder.0).unwrap_err(), "certificate c.pem: there is no certificate in it");
        assert_eq!(super::folder(&folder.0.join("nowhere")), Ok(vec![]));
    }

    #[test]
    fn an_address_in_a_certificate_cannot_lead_into_our_own_network() {
        assert!(is_public("http://secure.example.com/cacert/a.crt"));
        for url in [
            "https://a.example/x",
            "http://localhost/x",
            "http://192.0.2.1/x",
            "http://db:5432/x",
            "http://a.example:8080/x",
            "http://printer.local/x",
            "http://me@a.example/x",
            "file:///etc/passwd",
        ] {
            assert!(!is_public(url), "{url}");
        }
    }
}
