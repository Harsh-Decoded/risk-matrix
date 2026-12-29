//! The certificate and key for HTTPS, as PEM files.

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use jiff::{SignedDuration, Timestamp};
use kernel::{Check, State, ist};
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::crypto::ring;

pub const CERTIFICATE: &str = "certificate.pem";
pub const KEY: &str = "key.pem";

/// Long enough to have an authority make a new one.
const WARNS_BEFORE: SignedDuration = SignedDuration::from_hours(30 * 24);

#[derive(Clone)]
pub struct Certificate {
    pub(crate) acceptor: TlsAcceptor,
    ends: Option<Timestamp>,
}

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
        let ends = end_of(&chain[0]);
        let key = PrivateKeyDer::from_pem_file(&key).with_context(|| reading(&key))?;
        #[expect(deprecated, reason = "the other library needs a licence that is not on the list, see K-60")]
        let ciphers = ring::default_provider();
        let mut config = ServerConfig::builder_with_provider(Arc::new(ciphers))
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .with_context(|| format!("{CERTIFICATE} and {KEY} in {} do not belong together", folder.display()))?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Some(Self { acceptor: TlsAcceptor::from(Arc::new(config)), ends }))
    }

    /// What the status page says about it.
    pub fn check(&self, now: Timestamp) -> Check {
        let (state, detail) = match self.ends {
            None => (State::Warning, "its last day cannot be read, so nothing will warn before it".to_string()),
            Some(ends) => {
                let day = ist::from_utc(ends).strftime("%d %b %Y");
                if ends <= now {
                    (State::Failed, format!("ended on {day}, browsers refuse the pages: make a new one"))
                } else if ends.duration_since(now) <= WARNS_BEFORE {
                    (State::Warning, format!("ends on {day}, then browsers refuse the pages: make a new one"))
                } else {
                    (State::Ok, format!("ends on {day}"))
                }
            }
        };
        Check::new("Certificate of the pages", state, detail)
    }
}

const SEQUENCE: u8 = 0x30;
const VERSION: u8 = 0xa0;
const TIME_WITH_TWO_DIGITS_OF_THE_YEAR: u8 = 0x17;
const TIME_WITH_WHOLE_YEAR: u8 = 0x18;

/// The end of its validity, RFC 5280 section 4.1. The library checks a certificate and does not tell its dates.
fn end_of(certificate: &[u8]) -> Option<Timestamp> {
    let (whole, _) = expect(certificate, SEQUENCE)?;
    let (mut fields, _) = expect(whole, SEQUENCE)?;
    if fields.first() == Some(&VERSION) {
        fields = element(fields)?.2;
    }
    for _serial_algorithm_issuer in 0..3 {
        fields = element(fields)?.2;
    }
    let (validity, _) = expect(fields, SEQUENCE)?;
    let (_, _, after_start) = element(validity)?;
    let (kind, digits, _) = element(after_start)?;
    let digits = std::str::from_utf8(digits).ok()?;
    let digits = match kind {
        TIME_WITH_WHOLE_YEAR => digits.to_string(),
        TIME_WITH_TWO_DIGITS_OF_THE_YEAR => {
            let century = if digits.get(..2)?.parse::<u8>().ok()? < 50 { "20" } else { "19" };
            format!("{century}{digits}")
        }
        _ => return None,
    };
    Timestamp::strptime("%Y%m%d%H%M%S%z", digits.replace('Z', "+0000")).ok()
}

fn expect(from: &[u8], wanted: u8) -> Option<(&[u8], &[u8])> {
    let (kind, content, rest) = element(from)?;
    (kind == wanted).then_some((content, rest))
}

/// The kind and content of the first element, and what follows it.
fn element(from: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (kind, rest) = from.split_first()?;
    let (first, rest) = rest.split_first()?;
    let (length, rest) = if *first < 0x80 {
        (usize::from(*first), rest)
    } else {
        let (bytes, rest) = rest.split_at_checked(usize::from(first & 0x7f)).filter(|(b, _)| b.len() <= 4)?;
        (bytes.iter().fold(0, |n, b| n << 8 | usize::from(*b)), rest)
    };
    let (content, rest) = rest.split_at_checked(length)?;
    Some((*kind, content, rest))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn r33_it_warns_thirty_days_before_its_end() {
        let made = |year| {
            let mut wanted = rcgen::CertificateParams::new(["localhost".into()]).unwrap();
            wanted.not_after = rcgen::date_time_ymd(year, 3, 31);
            wanted.self_signed(&rcgen::KeyPair::generate().unwrap()).unwrap()
        };
        let utc = |date: jiff::civil::Date| jiff::tz::Offset::UTC.to_timestamp(date.at(0, 0, 0, 0)).unwrap();
        assert_eq!(end_of(made(2027).der()), Some(utc(date(2027, 3, 31))));
        assert_eq!(end_of(made(2061).der()), Some(utc(date(2061, 3, 31))), "written with the whole year");
        for damaged in [&made(2027).der()[..90], b"", b"\x30", b"\x30\x84\xff\xff\xff\xff"] {
            assert_eq!(end_of(damaged), None);
        }

        let folder = std::env::temp_dir().join(format!("certificate-end-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let one = rcgen::generate_simple_self_signed(["localhost".into()]).unwrap();
        std::fs::write(folder.join(CERTIFICATE), one.cert.pem()).unwrap();
        std::fs::write(folder.join(KEY), one.signing_key.serialize_pem()).unwrap();
        let mut one = Certificate::read(&folder).unwrap().unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        one.ends = Some(ist::at(date(2027, 3, 31), 12, 0));
        let at = |day| one.check(ist::at(day, 12, 0));
        assert_eq!(
            (at(date(2027, 2, 28)).state, &at(date(2027, 2, 28)).detail[..]),
            (State::Ok, "ends on 31 Mar 2027")
        );
        assert_eq!(at(date(2027, 3, 1)).state, State::Warning);
        assert_eq!(at(date(2027, 3, 31)).state, State::Failed);
    }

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
