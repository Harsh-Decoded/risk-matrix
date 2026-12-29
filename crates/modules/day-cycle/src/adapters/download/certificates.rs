//! Certificates in files, and the addresses at which those that a server leaves out can be fetched.

use std::fs::DirEntry;
use std::io;
use std::net::IpAddr;
use std::path::Path;

use rustls_pki_types::CertificateDer;
use rustls_pki_types::pem::PemObject;
use tokio_rustls::rustls::RootCertStore;

/// The certificates in a file, which can be in either of the two common forms.
pub fn read(path: &Path) -> Result<Vec<CertificateDer<'static>>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("it cannot be read: {e}"))?;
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

/// The certificates in the files of a folder, and what is wrong with the other files. A folder that does not exist has none.
pub fn folder(path: &Path) -> (Vec<CertificateDer<'static>>, Vec<String>) {
    let (mut good, mut problems) = (Vec::new(), Vec::new());
    let name = |entry: io::Result<DirEntry>| Ok(entry?.file_name().to_string_lossy().into_owned());
    let mut names: Vec<String> = match std::fs::read_dir(path).and_then(|entries| entries.map(name).collect()) {
        Ok(names) => names,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (good, problems),
        Err(e) => return (good, vec![format!("the folder {} cannot be read: {e}", path.display())]),
    };
    names.sort();
    for name in names.iter().filter(|n| !n.starts_with('.') && path.join(n).is_file()) {
        match read(&path.join(name)) {
            Ok(all) if all.iter().all(is_one) => good.extend(all),
            Ok(_) => problems.push(format!("certificate {name}: this is no certificate, or an archive of several")),
            Err(problem) => problems.push(format!("certificate {name}: {problem}")),
        }
    }
    (good, problems)
}

/// What a server has sent instead of a certificate would spoil every later check.
pub fn is_one(certificate: &CertificateDer<'_>) -> bool {
    RootCertStore::empty().add(certificate.clone()).is_ok()
}

/// One certificate in either form, or `None` when this is something else.
pub fn one(bytes: Vec<u8>) -> Option<CertificateDer<'static>> {
    let certificate = CertificateDer::from_pem_slice(&bytes).unwrap_or_else(|_| CertificateDer::from(bytes));
    is_one(&certificate).then_some(certificate)
}

/// Where a certificate says that the one above it can be fetched.
pub fn address_of_issuer(certificate: &[u8]) -> Option<String> {
    // the object identifier 1.3.6.1.5.5.7.48.2, and after it a text of the kind "address"
    const ISSUERS: [u8; 11] = [0x06, 0x08, 0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x02, 0x86];
    let at = certificate.windows(ISSUERS.len()).position(|w| w == ISSUERS)? + ISSUERS.len();
    let length = usize::from(*certificate.get(at)?);
    let url = std::str::from_utf8(certificate.get(at + 1..at + 1 + length)?).ok()?;
    is_outside(url).then(|| url.to_string())
}

/// Nobody has checked yet who wrote the address, so it must not lead to a machine in our own network.
fn is_outside(url: &str) -> bool {
    let host = url.strip_prefix("http://").and_then(|rest| rest.split('/').next()).unwrap_or_default();
    host.contains('.')
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        && host.rsplit('.').next().is_some_and(|last| last.len() > 1 && last.bytes().all(|b| b.is_ascii_alphabetic()))
        && !["local", "internal", "localdomain", "lan"].iter().any(|own| host.ends_with(&format!(".{own}")))
}

/// The same for what the name of a server stands for.
pub fn is_outside_address(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(ip) => {
            let [first, second, ..] = ip.octets();
            // the second is what providers use between themselves and their customers
            let is_inside = ip.is_private() || (first == 100 && (64..128).contains(&second));
            !is_inside && !ip.is_loopback() && !ip.is_link_local() && !ip.is_multicast() && first != 0 && first < 240
        }
        // all that is given out for the internet, without 2002, in which an address of the other kind is hidden
        IpAddr::V6(ip) => (0x2000..0x4000).contains(&ip.segments()[0]) && ip.segments()[0] != 0x2002,
    }
}

#[cfg(test)]
mod tests {
    use rcgen::{CertificateParams, KeyPair};

    use super::super::made_up::Folder;
    use super::*;

    #[test]
    fn certificates_are_read_in_both_forms_and_a_bad_file_is_named() {
        let files = Folder::new();
        let one = CertificateParams::new([]).unwrap().self_signed(&KeyPair::generate().unwrap()).unwrap();
        std::fs::write(files.0.join("a.pem"), one.pem().repeat(2)).unwrap();
        std::fs::write(files.0.join("b.crt"), one.der()).unwrap();
        assert_eq!(folder(&files.0), (vec![one.der().clone(); 3], vec![]));
        std::fs::write(files.0.join("c.pem"), "hello").unwrap();
        std::fs::write(files.0.join("d.p7b"), b"\x30\x03abc").unwrap();
        let (good, problems) = folder(&files.0);
        assert_eq!(good.len(), 3, "the others count");
        let expected = [
            "certificate c.pem: there is no certificate in it",
            "certificate d.p7b: this is no certificate, or an archive of several",
        ];
        assert_eq!(problems, expected);
        assert_eq!(folder(&files.0.join("nowhere")), (vec![], vec![]));
    }

    #[test]
    fn an_address_in_a_certificate_cannot_lead_into_our_own_network() {
        assert!(is_outside("http://secure.example.com/cacert/a.crt"));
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
            assert!(!is_outside(url), "{url}");
        }
    }

    #[test]
    fn the_name_of_a_server_cannot_stand_for_a_machine_in_our_own_network() {
        let is_outside = |address: &str| is_outside_address(address.parse().unwrap());
        assert!(is_outside("192.0.2.1") && is_outside("2001:db8::1"));
        for address in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.0.1",
            "100.64.0.1",
            "169.254.0.1",
            "0.0.0.0",
            "233.252.0.1",
            "255.255.255.255",
            "::1",
            "::ffff:10.0.0.1",
            "2002:a00:1::",
            "fe80::1",
            "fd00::1",
        ] {
            assert!(!is_outside(address), "{address}");
        }
    }
}
