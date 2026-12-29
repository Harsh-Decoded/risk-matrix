//! Connections on which the other side has shown a certificate that holds.

use std::collections::BTreeSet;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hyper::{StatusCode, Uri};
use rustls_pki_types::{CertificateDer, ServerName, UnixTime};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio::time::{Instant, timeout_at};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::client::WebPkiServerVerifier;
use tokio_rustls::rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use tokio_rustls::rustls::crypto::{CryptoProvider, ring};
use tokio_rustls::rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error, OtherError, RootCertStore, SignatureScheme,
};

use super::certificates::{self, address_of_issuer, is_outside_address};
use super::{Fault, http};

const CONNECT_WITHIN: Duration = Duration::from_secs(20);
const CERTIFICATES_WITHIN: Duration = Duration::from_secs(60);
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
    /// So long a connection waits for all of these together, however slowly they come.
    certificates_within: Duration,
    /// Where a connection goes instead of to the host and port that it is for.
    instead: Option<Instead>,
    problems: Vec<String>,
}

pub type Instead = Box<dyn Fn(&str, u16) -> SocketAddr + Send + Sync>;

impl Secured {
    /// `roots` is the list of the system, `own` a folder with certificates that the desk believes besides, and `kept` a
    /// folder of our own.
    pub fn new(roots: &Path, own: &Path, kept: &Path) -> Result<Self, String> {
        let mut store = RootCertStore::empty();
        let system = certificates::read(roots).map_err(|e| format!("{}: {e}", roots.display()))?;
        store.add_parsable_certificates(system);
        let (own, problems) = certificates::folder(own);
        store.add_parsable_certificates(own);
        // one that is damaged is fetched again
        let (known, _) = certificates::folder(kept);
        Ok(Self { problems, ..Self::with(store, known, kept, None)? })
    }

    /// What is wrong with the certificates of the desk. The others are in use.
    pub fn problems(&self) -> &[String] {
        &self.problems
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
        let checks = Arc::new(Checks { inner, provider: Arc::clone(&provider), known: Mutex::new(known) });
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .dangerous()
            // it does everything that the usual one does, see `Checks`
            .with_custom_certificate_verifier(Arc::clone(&checks) as Arc<dyn ServerCertVerifier>)
            .with_no_client_auth();
        let connector = TlsConnector::from(Arc::new(config));
        let (kept, problems) = (kept.to_path_buf(), Vec::new());
        Ok(Self { connector, checks, kept, certificates_within: CERTIFICATES_WITHIN, instead, problems })
    }

    /// Fetches the certificates that the server leaves out, without a secured connection, as their addresses are made for.
    pub async fn connect(&self, host: &str, port: u16) -> Result<TlsStream<TcpStream>, Fault> {
        let mut asked = BTreeSet::new();
        let until = Instant::now() + self.certificates_within;
        for _ in 0..LONGEST_CHAIN {
            let known = lock(&self.checks.known).len();
            let plain = self.plain(host, port).await?;
            let NotSecured { fault, above } = match self.secure(host, plain).await {
                Ok(stream) => return Ok(stream),
                Err(problem) => problem,
            };
            let fetching = async {
                for url in above {
                    if asked.insert(url.clone()) {
                        self.fetch(host, &url).await;
                    }
                }
            };
            if timeout_at(until, fetching).await.is_err() {
                tracing::warn!(event = "download.no_certificate", host, "a certificate does not come in time");
            }
            // another connection can have found it at the same time
            if lock(&self.checks.known).len() == known {
                return Err(fault);
            }
        }
        Err(Fault::broken(host, "its certificate has too many others above it"))
    }

    /// Secures a connection that is open already.
    pub async fn over(&self, host: &str, plain: TcpStream) -> Result<TlsStream<TcpStream>, Fault> {
        self.secure(host, plain).await.map_err(|problem| problem.fault)
    }

    async fn secure(&self, host: &str, plain: TcpStream) -> Result<TlsStream<TcpStream>, NotSecured> {
        let not = |why: String, above| NotSecured { fault: Fault::broken(host, why), above };
        let name = ServerName::try_from(host.to_string());
        let name = name.map_err(|_| not("this is no name of a server".into(), vec![]))?;
        match tokio::time::timeout(CONNECT_WITHIN, self.connector.connect(name, plain)).await {
            Ok(Ok(stream)) => Ok(stream),
            Ok(Err(e)) => Err(not(in_words(&e), unsigned(&e).map(|u| u.above.clone()).unwrap_or_default())),
            Err(_) => Err(not("it does not answer".into(), vec![])),
        }
    }

    pub async fn plain(&self, host: &str, port: u16) -> Result<TcpStream, Fault> {
        self.reach(host, port, |_| true).await
    }

    /// Only when no address of the host is one that `may_be` does not allow.
    async fn reach(&self, host: &str, port: u16, may_be: fn(IpAddr) -> bool) -> Result<TcpStream, Fault> {
        let connecting = async {
            if let Some(instead) = &self.instead {
                return TcpStream::connect(instead(host, port)).await;
            }
            let all: Vec<SocketAddr> = tokio::net::lookup_host((host, port)).await?.collect();
            if !all.iter().all(|address| may_be(address.ip())) {
                return Err(io::Error::other("its address is in our own network"));
            }
            TcpStream::connect(&all[..]).await
        };
        match tokio::time::timeout(CONNECT_WITHIN, connecting).await {
            Ok(Ok(stream)) => Ok(stream),
            Ok(Err(e)) => Err(Fault::broken(host, format!("no connection: {e}"))),
            Err(_) => Err(Fault::broken(host, "no connection: it does not answer")),
        }
    }

    /// Fetches a certificate that `host` has left out. It is believed only when it leads to a root.
    async fn fetch(&self, host: &str, url: &str) {
        let certificate = match self.certificate(url).await {
            Ok(certificate) => certificate,
            Err(problem) => {
                tracing::warn!(event = "download.no_certificate", host, url, %problem, "a certificate cannot be fetched");
                return;
            }
        };
        let is_new = {
            let mut known = lock(&self.checks.known);
            let is_new = !known.contains(&certificate);
            if is_new {
                known.push(certificate.clone());
            }
            is_new
        };
        if is_new && let Err(problem) = self.keep(&certificate) {
            tracing::warn!(event = "download.certificate_not_kept", host, %problem, "a certificate cannot be kept");
        }
    }

    /// Nobody has checked who wrote the address, so it is asked once, and nothing in the answer leads anywhere else.
    async fn certificate(&self, url: &str) -> Result<CertificateDer<'static>, Fault> {
        let url: Uri = url.parse().map_err(|e| Fault::broken(url, e))?;
        let plain = self.reach(url.host().unwrap_or_default(), 80, is_outside_address).await?;
        let answer = http::ask_on(plain, &url).await?;
        if answer.status() != StatusCode::OK {
            return Err(http::no_file(answer.status()));
        }
        let bytes = http::read(answer, LARGEST_CERTIFICATE).await?;
        certificates::one(bytes).ok_or_else(|| Fault::Broken("what comes is no certificate".into()))
    }

    fn keep(&self, certificate: &CertificateDer<'_>) -> io::Result<()> {
        std::fs::create_dir_all(&self.kept)?;
        let name: String = Sha256::digest(certificate).iter().take(8).map(|b| format!("{b:02x}")).collect();
        std::fs::write(self.kept.join(format!("{name}.crt")), certificate)
    }
}

/// Why a connection is not secured.
struct NotSecured {
    fault: Fault,
    /// Where the certificates can be fetched that may have been missing.
    above: Vec<String>,
}

/// Says that no way leads from a certificate to a root, and where those above it can be fetched.
#[derive(Debug, thiserror::Error)]
#[error("nobody we know has signed its certificate")]
struct Unsigned {
    above: Vec<String>,
}

fn unsigned(problem: &io::Error) -> Option<&Unsigned> {
    match problem.get_ref()?.downcast_ref()? {
        Error::InvalidCertificate(CertificateError::Other(OtherError(why))) => why.downcast_ref(),
        _ => None,
    }
}

/// The usual check, against the known roots and with the name and the dates. Some servers leave out the certificates
/// between their own and the root. The check then says where these are, and is asked again when they are there.
#[derive(Debug)]
struct Checks {
    inner: Arc<WebPkiServerVerifier>,
    provider: Arc<CryptoProvider>,
    /// Nobody believes them for being here: they only help to find the way to a root.
    known: Mutex<Vec<CertificateDer<'static>>>,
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
        match self.inner.verify_server_cert(end_entity, &between, server_name, ocsp_response, now) {
            Err(Error::InvalidCertificate(CertificateError::UnknownIssuer)) => {
                let all = std::iter::once(end_entity).chain(&between);
                let above = all.filter_map(|c| address_of_issuer(c)).collect();
                Err(CertificateError::Other(OtherError(Arc::new(Unsigned { above }))).into())
            }
            result => result,
        }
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

fn in_words(problem: &io::Error) -> String {
    if let Some(unsigned) = unsigned(problem) {
        return unsigned.to_string();
    }
    let certificate = problem.get_ref().and_then(|e| e.downcast_ref::<Error>());
    match certificate {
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
        let (known, _) = certificates::folder(&kept);
        assert_eq!(known.len(), 1);
        let mut roots = RootCertStore::empty();
        roots.add(known[0].clone()).unwrap();
        let secured = exchanges.secured_with(roots, vec![], &kept);
        assert_eq!(fetched(&secured, &folder).await, Ok("x".into()), "a certificate from the desk's own folder");
        assert_eq!(exchanges.heard(), [FILE]);
    }

    const BETWEEN: &str = "certificates.example/between.crt";

    /// How often the certificate that the server leaves out was asked for.
    fn times(heard: &[String]) -> usize {
        heard.iter().filter(|h| *h == BETWEEN).count()
    }

    #[tokio::test]
    async fn r25_a_certificate_that_lies_somewhere_else_is_not_looked_for_there() {
        for to in ["https://gateway.example/", "http://192.0.2.1/reboot"] {
            let (exchanges, folder) = (Exchanges::open(Shows::OnlyItsOwn).await, Folder::new());
            exchanges.publish_as(BETWEEN, 302, "", to);
            let secured = exchanges.secured(&folder.0);
            let connecting = secured.connect("nsearchives.nseindia.com", 443);
            let result = tokio::time::timeout(Duration::from_secs(5), connecting).await.expect("it ends");
            assert!(result.is_err());
            assert_eq!(exchanges.heard(), [BETWEEN], "{to}");
        }
    }

    #[tokio::test]
    async fn r25_what_is_no_certificate_is_not_kept_and_the_real_one_is_asked_for_again() {
        let (exchanges, folder) = (Exchanges::open(Shows::OnlyItsOwn).await, Folder::new());
        exchanges.publish(FILE, "x");
        let kept = folder.0.join("certificates");
        let secured = exchanges.secured(&kept);
        let real = exchanges.published(BETWEEN);
        // an error, a page of the office's gateway, and an archive of certificates, which begins like a single one
        let archive = [&b"\x30\x82"[..], b"more than one"].concat();
        for (status, content) in [(503, real.clone()), (200, b"<html>".to_vec()), (200, archive)] {
            exchanges.publish_as(BETWEEN, status, "", content);
            let problem = fetched(&secured, &folder).await.unwrap_err();
            let why = "nsearchives.nseindia.com: nobody we know has signed its certificate";
            assert_eq!(problem, Fault::Broken(why.into()), "{status}");
            assert_eq!(times(&exchanges.heard()), 1, "{status}");
            assert!(!kept.exists(), "nothing is kept");
        }
        exchanges.publish(BETWEEN, real);
        assert_eq!(fetched(&secured, &folder).await, Ok("x".into()));
    }

    #[tokio::test]
    async fn r25_two_connections_at_once_both_find_what_was_left_out() {
        let (exchanges, folder) = (Exchanges::open(Shows::OnlyItsOwn).await, Folder::new());
        let secured = exchanges.secured(&folder.0);
        let both = ["nsearchives.nseindia.com", "www.bseindia.com"].map(|host| secured.connect(host, 443));
        let [one, other] = both;
        let (one, other) = tokio::join!(one, other);
        assert_eq!((one.err(), other.err()), (None, None));
    }

    #[tokio::test]
    async fn an_address_that_nobody_has_checked_leads_to_no_machine_of_our_own() {
        let (exchanges, folder) = (Exchanges::open(Shows::Everything).await, Folder::new());
        let inside = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = inside.local_addr().unwrap().port();
        // the name stands for this computer everywhere
        let secured = Secured { instead: None, ..exchanges.secured(&folder.0) };
        assert!(secured.plain("localhost", port).await.is_ok());
        let problem = secured.reach("localhost", port, is_outside_address).await.unwrap_err();
        assert_eq!(problem.to_string(), "localhost: no connection: its address is in our own network");
    }

    #[tokio::test]
    async fn the_place_of_a_certificate_is_checked_and_what_it_sends_has_a_limit() {
        let (exchanges, folder) = (Exchanges::open(Shows::Everything).await, Folder::new());
        let secured = Secured { instead: None, ..exchanges.secured(&folder.0) };
        let problem = secured.certificate("http://localhost/a.crt").await.unwrap_err();
        assert_eq!(problem.to_string(), "localhost: no connection: its address is in our own network");

        exchanges.publish(BETWEEN, vec![0x30; (64 << 10) + 1]);
        let secured = exchanges.secured(&folder.0);
        let problem = secured.certificate(&format!("http://{BETWEEN}")).await.unwrap_err();
        assert_eq!(problem.to_string(), "the answer is far too long");
    }

    #[tokio::test]
    async fn r25_a_certificate_that_comes_byte_by_byte_keeps_no_file_of_the_site_away() {
        let (exchanges, folder) = (Exchanges::open(Shows::OnlyItsOwn).await, Folder::new());
        exchanges.is_slow("certificates.example");
        let secured = Secured { certificates_within: Duration::from_secs(1), ..exchanges.secured(&folder.0) };
        let connecting = secured.connect("nsearchives.nseindia.com", 443);
        let result = tokio::time::timeout(Duration::from_secs(5), connecting).await.expect("it ends");
        let why = "nsearchives.nseindia.com: nobody we know has signed its certificate";
        assert_eq!(result.err(), Some(Fault::Broken(why.into())));
        assert_eq!(exchanges.heard(), [BETWEEN]);
    }

    #[test]
    fn a_file_of_the_desk_that_is_no_certificate_is_named_and_the_rest_goes_on() {
        let folder = Folder::new();
        let place = |name: &str| folder.0.join(name);
        std::fs::create_dir_all(place("own")).unwrap();
        let root = CertificateParams::new([]).unwrap().self_signed(&KeyPair::generate().unwrap()).unwrap();
        std::fs::write(place("roots"), root.pem()).unwrap();
        std::fs::write(place("own/page.crt"), "<html>").unwrap();
        let secured = Secured::new(&place("roots"), &place("own"), &place("kept")).unwrap();
        assert_eq!(secured.problems(), ["certificate page.crt: there is no certificate in it"]);
    }
}
