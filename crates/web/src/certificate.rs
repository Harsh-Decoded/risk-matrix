//! The certificate and key for HTTPS, as PEM files.

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::crypto::ring;

pub const CERTIFICATE: &str = "certificate.pem";
pub const KEY: &str = "key.pem";

#[derive(Clone)]
pub struct Certificate(pub(crate) TlsAcceptor);

impl Certificate {
    /// `None` if the folder has neither file. Only one of them, or two that do not fit, is a mistake.
    pub fn read(folder: &Path) -> Result<Option<Self>> {
        let (certificate, key) = (folder.join(CERTIFICATE), folder.join(KEY));
        if !certificate.exists() && !key.exists() {
            return Ok(None);
        }
        let reading = |file: &Path| format!("reading {} for HTTPS", file.display());
        let chain: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(&certificate)
            .and_then(Iterator::collect)
            .with_context(|| reading(&certificate))?;
        ensure!(!chain.is_empty(), "{} has no certificate", certificate.display());
        let key = PrivateKeyDer::from_pem_file(&key).with_context(|| reading(&key))?;
        #[expect(deprecated, reason = "the other library needs a licence that is not on the list, see K-60")]
        let ciphers = ring::default_provider();
        let mut config = ServerConfig::builder_with_provider(Arc::new(ciphers))
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .with_context(|| format!("{CERTIFICATE} and {KEY} in {} do not belong together", folder.display()))?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Some(Self(TlsAcceptor::from(Arc::new(config)))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn e4_a_missing_or_wrong_file_is_named() {
        let folder = std::env::temp_dir().join(format!("certificate-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let problem = || format!("{:#}", Certificate::read(&folder).err().unwrap());
        assert!(Certificate::read(&folder).unwrap().is_none(), "no HTTPS wanted");

        let one = rcgen::generate_simple_self_signed(["localhost".into()]).unwrap();
        let other = rcgen::generate_simple_self_signed(["localhost".into()]).unwrap();
        std::fs::write(folder.join(CERTIFICATE), one.cert.pem()).unwrap();
        assert!(problem().contains(KEY));
        std::fs::write(folder.join(KEY), other.signing_key.serialize_pem()).unwrap();
        assert!(problem().contains("do not belong together"), "{}", problem());
        std::fs::write(folder.join(KEY), one.signing_key.serialize_pem()).unwrap();
        assert!(Certificate::read(&folder).unwrap().is_some());
        std::fs::write(folder.join(CERTIFICATE), "").unwrap();
        assert!(problem().contains(CERTIFICATE));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
